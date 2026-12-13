// FluxOS encrypted vault (Z2c): files under vault/ on the drive, readable only
// with the password or the recovery code. WebCrypto only, no outside code.
//
//   vault/vault.json     plain header: version, KDF (PBKDF2-SHA256, salt, iterations),
//                        the master key wrapped twice (password, recovery code)
//   vault/index.bin      encrypted index: folders and files → random ids, sizes, dates
//   vault/data/<id>.bin  encrypted files, padded to whole 4 KiB blocks
//
// A random 256-bit master key encrypts everything (AES-GCM, a new random IV per
// write). It is wrapped with a key derived from the password (PBKDF2-SHA256,
// 600 000 iterations) and with one derived from the recovery code (HKDF-SHA256,
// the code has 120 random bits). Changing the password only rewraps the key.
// While open, the master key is a non-extractable CryptoKey held in memory only.
// Every ciphertext is bound to its place (additional data: "index" or the file's
// id), so changed or swapped files fail to decrypt instead of reading wrong.
'use strict';
(() => {
  const enc = new TextEncoder();
  const dec = new TextDecoder();
  const subtle = crypto.subtle;
  const ITERATIONS = 600000;
  const BLOCK = 4096;
  const MAX_FILE = 256 * 1024 * 1024;
  const HEADER = 'vault/vault.json';
  const INDEX = 'vault/index.bin';
  const DATA = 'vault/data';
  const MAGIC_INDEX = [0x46, 0x58, 0x56, 0x49, 1]; // "FXVI", version 1
  const MAGIC_FILE = [0x46, 0x58, 0x56, 0x44, 1]; // "FXVD", version 1
  const CROCKFORD = '0123456789ABCDEFGHJKMNPQRSTVWXYZ';

  /** Errors the caller tells apart: wrong password/code, damaged or changed data, too big, not found. */
  class VaultError extends Error {
    constructor(kind, message) { super(message || kind); this.name = 'VaultError'; this.kind = kind; }
  }

  const b64 = (u8) => btoa(String.fromCharCode(...u8));
  const unb64 = (s) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));
  const random = (n) => crypto.getRandomValues(new Uint8Array(n));
  const hex = (u8) => [...u8].map((x) => x.toString(16).padStart(2, '0')).join('');

  /** The recovery code: 15 random bytes as 24 Crockford base32 characters, in groups of four. */
  function codeText(bytes) {
    let bits = 0, value = 0, out = '';
    for (const b of bytes) {
      value = (value << 8) | b;
      bits += 8;
      while (bits >= 5) { out += CROCKFORD[(value >>> (bits - 5)) & 31]; bits -= 5; }
    }
    return out.match(/.{1,4}/g).join('-');
  }

  /** The code's bytes; forgiving: lower case, spaces, O for 0, I and L for 1. Null if it is not a code. */
  function codeBytes(text) {
    const s = (text || '').toUpperCase().replace(/[\s-]/g, '').replace(/O/g, '0').replace(/[IL]/g, '1');
    if (s.length !== 24) return null;
    let bits = 0, value = 0;
    const out = [];
    for (const ch of s) {
      const v = CROCKFORD.indexOf(ch);
      if (v < 0) return null;
      value = ((value << 5) | v) & 0xffff;
      bits += 5;
      if (bits >= 8) { out.push((value >>> (bits - 8)) & 255); bits -= 8; }
    }
    return new Uint8Array(out);
  }

  /** Passwords are compared as Unicode NFC, so the same password typed elsewhere gives the same key. */
  async function passwordKey(password, salt, iterations) {
    const base = await subtle.importKey('raw', enc.encode(password.normalize('NFC')), 'PBKDF2', false, ['deriveKey']);
    return subtle.deriveKey({ name: 'PBKDF2', hash: 'SHA-256', salt, iterations }, base,
      { name: 'AES-GCM', length: 256 }, false, ['wrapKey', 'unwrapKey']);
  }

  async function recoveryKey(code, salt) {
    const base = await subtle.importKey('raw', code, 'HKDF', false, ['deriveKey']);
    return subtle.deriveKey({ name: 'HKDF', hash: 'SHA-256', salt, info: enc.encode('fluxos-vault-recovery') }, base,
      { name: 'AES-GCM', length: 256 }, false, ['wrapKey', 'unwrapKey']);
  }

  async function wrap(master, kek) {
    const iv = random(12);
    const data = new Uint8Array(await subtle.wrapKey('raw', master, kek, { name: 'AES-GCM', iv, additionalData: enc.encode('fluxos-vault-key') }));
    return { iv: b64(iv), data: b64(data) };
  }

  async function unwrap(w, kek, extractable) {
    try {
      return await subtle.unwrapKey('raw', unb64(w.data), kek, { name: 'AES-GCM', iv: unb64(w.iv), additionalData: enc.encode('fluxos-vault-key') },
        { name: 'AES-GCM', length: 256 }, extractable, ['encrypt', 'decrypt']);
    } catch {
      throw new VaultError('wrong');
    }
  }

  async function seal(key, plain, aad, magic) {
    const iv = random(12);
    const ct = new Uint8Array(await subtle.encrypt({ name: 'AES-GCM', iv, additionalData: enc.encode(aad) }, key, plain));
    const out = new Uint8Array(magic.length + 12 + ct.length);
    out.set(magic, 0);
    out.set(iv, magic.length);
    out.set(ct, magic.length + 12);
    return out;
  }

  async function open(key, bytes, aad, magic) {
    if (bytes.length < magic.length + 12 + 16 || magic.some((m, i) => bytes[i] !== m)) throw new VaultError('damaged');
    try {
      return new Uint8Array(await subtle.decrypt({ name: 'AES-GCM', iv: bytes.subarray(magic.length, magic.length + 12), additionalData: enc.encode(aad) },
        key, bytes.subarray(magic.length + 12)));
    } catch {
      throw new VaultError('damaged');
    }
  }

  const parentOf = (p) => (p.includes('/') ? p.slice(0, p.lastIndexOf('/')) : '');
  const notFound = () => Object.assign(new Error('not found'), { name: 'NotFoundError' });

  /**
   * An open vault. Its methods mirror the drive backends (readFile, writeFile,
   * entries, stat, mkdir, remove) with paths inside the vault ("" is its root).
   */
  class Vault {
    constructor(drive, header, master, index) {
      this.drive = drive;
      this.header = header;
      this.key = master;
      this.index = index; // { v: 1, entries: { path: { k: 'f'|'d', id?, size, mtime } } }
      this.writable = drive.writable;
      this.chain = Promise.resolve();
    }

    static async exists(drive) {
      try { await drive.stat(HEADER); return true; } catch { return false; }
    }

    /** Makes a new vault; answers { vault, code } (the recovery code, shown once). */
    static async create(drive, password) {
      if (await Vault.exists(drive)) throw new VaultError('exists');
      const salt = random(16);
      const master = await subtle.generateKey({ name: 'AES-GCM', length: 256 }, true, ['encrypt', 'decrypt']);
      const code = random(15);
      const header = {
        v: 1,
        kdf: { name: 'PBKDF2', hash: 'SHA-256', iterations: ITERATIONS, salt: b64(salt) },
        password: await wrap(master, await passwordKey(password, salt, ITERATIONS)),
        recovery: await wrap(master, await recoveryKey(code, salt)),
        created: new Date().toISOString(),
      };
      // Kept in memory as a key that cannot be read out again.
      const raw = new Uint8Array(await subtle.exportKey('raw', master));
      const inner = await subtle.importKey('raw', raw, { name: 'AES-GCM' }, false, ['encrypt', 'decrypt']);
      raw.fill(0);
      const v = new Vault(drive, header, inner, { v: 1, entries: {} });
      await v.saveIndex();
      await drive.writeFile(HEADER, enc.encode(JSON.stringify(header, null, 1) + '\n'));
      return { vault: v, code: codeText(code) };
    }

    static async readHeader(drive) {
      let h;
      try { h = JSON.parse(dec.decode(await drive.readFile(HEADER))); } catch { throw new VaultError('damaged'); }
      if (!h || h.v !== 1 || !h.kdf || !h.password || !h.recovery) throw new VaultError('damaged');
      return h;
    }

    static async load(drive, header, master) {
      let index = { v: 1, entries: {} };
      try {
        index = JSON.parse(dec.decode(await open(master, await drive.readFile(INDEX), 'index', MAGIC_INDEX)));
      } catch (e) {
        if (e instanceof VaultError) throw e;
        throw new VaultError('damaged');
      }
      const v = new Vault(drive, header, master, index);
      await v.sweep();
      return v;
    }

    /** Opens with the password; VaultError 'wrong' if it is not right. */
    static async unlock(drive, password) {
      const h = await Vault.readHeader(drive);
      const master = await unwrap(h.password, await passwordKey(password, unb64(h.kdf.salt), h.kdf.iterations), false);
      return Vault.load(drive, h, master);
    }

    /** Opens with the recovery code and sets a new password. */
    static async recover(drive, codeTextIn, newPassword) {
      const code = codeBytes(codeTextIn);
      if (!code) throw new VaultError('wrong');
      const h = await Vault.readHeader(drive);
      const salt = unb64(h.kdf.salt);
      const master = await unwrap(h.recovery, await recoveryKey(code, salt), true);
      h.password = await wrap(master, await passwordKey(newPassword, salt, h.kdf.iterations));
      await drive.writeFile(HEADER, enc.encode(JSON.stringify(h, null, 1) + '\n'));
      const raw = new Uint8Array(await subtle.exportKey('raw', master));
      const inner = await subtle.importKey('raw', raw, { name: 'AES-GCM' }, false, ['encrypt', 'decrypt']);
      raw.fill(0);
      return Vault.load(drive, h, inner);
    }

    /** New password: the master key is rewrapped (with the old password), the files stay as they are. */
    async changePassword(oldPassword, newPassword) {
      const h = this.header;
      const salt = unb64(h.kdf.salt);
      const master = await unwrap(h.password, await passwordKey(oldPassword, salt, h.kdf.iterations), true);
      h.password = await wrap(master, await passwordKey(newPassword, salt, h.kdf.iterations));
      await this.drive.writeFile(HEADER, enc.encode(JSON.stringify(h, null, 1) + '\n'));
    }

    lock() {
      this.key = null;
      this.index = null;
    }

    /** One change at a time: the index is read and written in order. */
    serial(fn) {
      const p = this.chain.then(fn);
      this.chain = p.catch(() => {});
      return p;
    }

    async saveIndex() {
      await this.drive.writeFile(INDEX, await seal(this.key, enc.encode(JSON.stringify(this.index)), 'index', MAGIC_INDEX));
    }

    /** Removes data files the index does not know (left over if a write was cut short). */
    async sweep() {
      if (!this.drive.writable) return;
      const known = new Set(Object.values(this.index.entries).filter((e) => e.k === 'f').map((e) => `${e.id}.bin`));
      for (const e of await this.drive.entries(DATA).catch(() => [])) {
        if (e.kind === 'file' && !known.has(e.name)) await this.drive.deleteFile(`${DATA}/${e.name}`).catch(() => {});
      }
    }

    need() {
      if (!this.key) throw new VaultError('locked');
    }

    entry(p) {
      this.need();
      return p === '' ? { k: 'd', size: 0, mtime: 0 } : this.index.entries[p];
    }

    async stat(p) {
      const e = this.entry(p);
      if (!e) throw notFound();
      return { kind: e.k === 'd' ? 'directory' : 'file', size: e.size || 0, mtime: e.mtime || 0 };
    }

    async entries(p) {
      const e = this.entry(p);
      if (!e || e.k !== 'd') throw notFound();
      const pre = p ? p + '/' : '';
      const out = [];
      for (const [q, x] of Object.entries(this.index.entries)) {
        if (q.startsWith(pre) && !q.slice(pre.length).includes('/')) {
          out.push({ name: q.slice(pre.length), kind: x.k === 'd' ? 'directory' : 'file', size: x.size || 0, mtime: x.mtime || 0 });
        }
      }
      return out;
    }

    async list(p) {
      return (await this.entries(p).catch(() => [])).map(({ name, kind }) => ({ name, kind }));
    }

    async readFile(p) {
      const e = this.entry(p);
      if (!e || e.k !== 'f') throw notFound();
      const plain = await open(this.key, await this.drive.readFile(`${DATA}/${e.id}.bin`), `file:${e.id}`, MAGIC_FILE);
      const n = new DataView(plain.buffer, plain.byteOffset).getUint32(0, true);
      if (n > plain.length - 4) throw new VaultError('damaged');
      return plain.slice(4, 4 + n);
    }

    /** Folders on the way are made too (as on the drive). */
    addParents(p) {
      for (let d = parentOf(p); d; d = parentOf(d)) {
        const e = this.index.entries[d];
        if (e && e.k === 'f') throw Object.assign(new Error('a file is in the way'), { name: 'InvalidModificationError' });
        if (!e) this.index.entries[d] = { k: 'd', size: 0, mtime: Date.now() };
      }
    }

    writeFile(p, bytes) {
      return this.serial(async () => {
        this.need();
        if (bytes.length > MAX_FILE) throw new VaultError('too-big');
        const old = this.index.entries[p];
        if (old && old.k === 'd') throw Object.assign(new Error('a folder'), { name: 'InvalidModificationError' });
        // Padded to whole blocks, so sizes outside show only roughly.
        const plain = new Uint8Array(Math.ceil((bytes.length + 4) / BLOCK) * BLOCK);
        new DataView(plain.buffer).setUint32(0, bytes.length, true);
        plain.set(bytes, 4);
        const id = hex(random(16));
        await this.drive.writeFile(`${DATA}/${id}.bin`, await seal(this.key, plain, `file:${id}`, MAGIC_FILE));
        this.addParents(p);
        this.index.entries[p] = { k: 'f', id, size: bytes.length, mtime: Date.now() };
        await this.saveIndex();
        if (old) await this.drive.deleteFile(`${DATA}/${old.id}.bin`).catch(() => {});
      });
    }

    mkdir(p) {
      return this.serial(async () => {
        this.need();
        if (this.index.entries[p]) throw Object.assign(new Error('exists'), { name: 'InvalidModificationError' });
        this.addParents(p);
        this.index.entries[p] = { k: 'd', size: 0, mtime: Date.now() };
        await this.saveIndex();
      });
    }

    /** Removes a file or a folder with all in it, for good (the vault has no bin). */
    remove(p) {
      return this.serial(async () => {
        this.need();
        if (!this.index.entries[p]) throw notFound();
        const gone = Object.entries(this.index.entries).filter(([q]) => q === p || q.startsWith(p + '/'));
        for (const [q] of gone) delete this.index.entries[q];
        await this.saveIndex();
        for (const [, e] of gone) if (e.k === 'f') await this.drive.deleteFile(`${DATA}/${e.id}.bin`).catch(() => {});
      });
    }
  }

  window.FluxVault = { Vault, VaultError, codeText, codeBytes, MAX_FILE };
})();
