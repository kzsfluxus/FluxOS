// FluxOS app runtime — runs one wasm app and talks to the host by messages
// (ARCHITECTURE.md 3.1, decision D10).
//
// Loaded as a classic script; the host starts it inside a Worker from a Blob
// URL (file:// pages cannot start a Worker from a file). If no Worker can be
// started, the host runs the same function on the main thread over a
// MessageChannel, so there is only one code path.
//
// The function must stay self-contained: it is serialized with toString().
'use strict';
window.FluxRuntime = function fluxRuntime(port) {
  'use strict';
  const MODE_FB = 1;
  const MODE_MESH = 2;
  const ABI_VERSIONS = [1, 2];
  const ST = { OK: 0, NOT_FOUND: -1, INVALID: -2, DENIED: -3 };
  const EV_DATA_CHANGED = 7;
  const EV_FILES_DONE = 9;
  const EV_SETTINGS_CHANGED = 12;
  /** What browser_show opens: PDF, pictures, plain text; at most 64 MB. */
  const SHOW_TYPES = ['application/pdf', 'image/png', 'image/jpeg', 'text/plain'];
  const SHOW_MAX = 64 * 1024 * 1024;
  const TRASH_DIR = '.lomtar';
  const REQUIRED = ['memory', 'tz_abi_version', 'tz_init', 'tz_resize', 'tz_frame', 'tz_fb_ptr', 'tz_event', 'tz_alloc', 'tz_text'];
  const enc = new TextEncoder();
  const dec = new TextDecoder('utf-8');

  let ex = null;            // exports, normalized to tz_* names
  let id = '?';             // app id, for log lines
  let dead = false;
  let panic = null;         // last PANIC: log line
  let mode = MODE_FB;
  let dpr = 1;
  let w = 0, h = 0;
  let hostMs = 0;
  let level = 0;            // files: permission level
  let canSettings = false;  // system:settings permission
  let canExport = false;    // files:export permission
  let exts = new Set();     // extensions some app handles (open_with)
  let nextReq = 1;
  const data = new Map();   // data/<id>/ copy: path → bytes
  const system = new Map(); // system/ copy (read-only)
  const grants = new Set(); // files picked by the user or opened with this app
  const results = new Map(); // finished files requests: id → bytes

  const post = (m, transfer) => port.postMessage(m, transfer || []);
  const mem = () => new Uint8Array(ex.memory.buffer);
  const str = (p, n) => dec.decode(mem().subarray(p, p + n));

  /** The settings the host accepts (the host checks again). */
  function validSetting(key, value) {
    if (key === 'lang') return ['hu', 'en', 'de', 'fr'].includes(value);
    if (key === 'zoom') return typeof value === 'number' && value >= 0.75 && value <= 2;
    if (key === 'notify_system') return typeof value === 'boolean';
    if (key === 'vault_lock_minutes') return [5, 10, 30].includes(value);
    if (key === 'net_proxy') return value === '' || (typeof value === 'string' && value.length <= 300 && /^https:\/\/[^\s]+$/.test(value));
    if (key === 'net_sites') return typeof value === 'string' && value.length <= 20000;
    return false;
  }

  function safePath(p) {
    if (typeof p !== 'string' || p.length === 0 || p.length > 512) return null;
    if (p.includes('\\') || p.startsWith('/')) return null;
    const parts = p.split('/');
    for (const s of parts) if (s === '' || s === '.' || s === '..') return null;
    return parts.join('/');
  }
  const path = (p, n) => safePath(str(p, n));
  const inTrash = (p) => p === TRASH_DIR || p.startsWith(TRASH_DIR + '/');
  const extOf = (p) => {
    const n = p.slice(p.lastIndexOf('/') + 1);
    const i = n.lastIndexOf('.');
    return i > 0 ? n.slice(i + 1).toLowerCase() : '';
  };
  const canRead = (p) => (level >= 1 && (!inTrash(p) || level >= 3)) || grants.has(p);

  function copyOut(bytes, dst, cap) {
    mem().set(bytes.subarray(0, Math.min(cap, bytes.length)), dst);
    return bytes.length;
  }

  function putBytes(bytes) {
    const ptr = ex.tz_alloc(bytes.length);
    mem().set(bytes, ptr);
    return ptr;
  }

  const tz = {
    log: (p, n) => {
      const text = str(p, n);
      if (text.startsWith('PANIC')) panic = text;
      post({ t: 'log', text });
    },
    // Unix time in ms with sub-ms precision; timeOrigin is per worker, the sum is not.
    now_ms: () => performance.timeOrigin + performance.now(),
    tz_offset_min: () => -new Date().getTimezoneOffset(),
    utc_offset_min: () => -new Date().getTimezoneOffset(),
    set_title: (p, n) => post({ t: 'title', text: str(p, n) }),
    clipboard_set: (p, n) => post({ t: 'clipboard', text: str(p, n) }),
    // Cryptographically secure random bytes (J2: password generator), at most 64 KiB a call.
    random_bytes: (dst, n) => {
      if (n > 65536) return ST.INVALID;
      crypto.getRandomValues(new Uint8Array(ex.memory.buffer, dst, n));
      return ST.OK;
    },
    // A password: the host wipes it from the clipboard after a while (J1).
    clipboard_secret: (p, n) => post({ t: 'clipboard', text: str(p, n), secret: true }),
    quit: () => post({ t: 'quit' }),
    notify: (tp, tn, bp, bn) => post({ t: 'notify', title: str(tp, tn), body: str(bp, bn) }),
    // Alarms (Z2a): the host shows them at a local wall-clock time, even if the app is closed.
    alarm_set: (ip, in_, wp, wn, tp, tn, bp, bn) => {
      const id = str(ip, in_);
      const when = str(wp, wn);
      if (!id || id.length > 200 || tn === 0 || !/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}$/.test(when)) return ST.INVALID;
      post({ t: 'alarm_set', id, when, title: str(tp, tn), body: str(bp, bn) });
      return ST.OK;
    },
    // Starts (or brings forward) another app; `text` arrives in it as if pasted (Z2b).
    app_launch: (ip, in_, tp, tn) => {
      const id = str(ip, in_);
      if (!/^[a-z0-9][a-z0-9_-]{0,63}$/.test(id) || tn > 1000) return ST.INVALID;
      post({ t: 'app_launch', id, text: str(tp, tn) });
      return ST.OK;
    },
    // Sound (Z3c): the host plays files through an <audio> element; events come back as kind 13.
    audio_cmd: (op, num, p, n) => {
      if (!(op >= 1 && op <= 7) || n > 2000) return ST.INVALID;
      const text = str(p, n);
      if (op === 1) {
        const rel = safePath(text);
        if (rel === null) return ST.INVALID;
        if (!rel.startsWith('@vault/') && !canRead(rel)) return ST.DENIED; // the host checks the vault
      }
      post({ t: 'audio', op, num: Number(num), text });
      return ST.OK;
    },
    alarm_clear: (ip, in_) => {
      post({ t: 'alarm_clear', id: str(ip, in_) });
      return ST.OK;
    },
    host_frame_ms: () => hostMs,

    fs_list: (dst, cap) => copyOut(enc.encode([...data.keys()].sort().join('\n')), dst, cap),
    fs_size: (p, n) => {
      const f = data.get(path(p, n));
      return f ? f.length : -1;
    },
    fs_read: (p, n, dst, cap) => {
      const f = data.get(path(p, n));
      if (!f) return -1;
      const len = Math.min(cap, f.length);
      mem().set(f.subarray(0, len), dst);
      return len;
    },
    fs_write: (p, n, src, len) => {
      const rel = path(p, n);
      if (!rel) return -2;
      const bytes = mem().slice(src, src + len);
      data.set(rel, bytes);
      post({ t: 'write', path: rel, bytes: bytes.slice() });
      return 0;
    },
    fs_delete: (p, n) => {
      const rel = path(p, n);
      if (!rel) return -2;
      if (!data.delete(rel)) return -1;
      post({ t: 'delete', path: rel });
      return 0;
    },

    system_size: (p, n) => {
      const f = system.get(path(p, n));
      return f ? f.length : -1;
    },
    system_read: (p, n, dst, cap) => {
      const f = system.get(path(p, n));
      if (!f) return -1;
      const len = Math.min(cap, f.length);
      mem().set(f.subarray(0, len), dst);
      return len;
    },
    system_list: (dst, cap) => copyOut(enc.encode([...system.keys()].sort().join('\n')), dst, cap),

    // Network (H1): a GET through the host; the answer arrives like a files request.
    net_fetch: (p, n) => {
      const url = str(p, n);
      if (!/^https?:\/\//i.test(url) || url.length > 2000) return 0;
      const rid = nextReq++;
      post({ t: 'request', kind: 'net', id: rid, url });
      return rid;
    },
    open_url: (p, n) => {
      const url = str(p, n);
      if (!/^https?:\/\//i.test(url) || url.length > 2000) return ST.INVALID;
      post({ t: 'open_url', url });
      return ST.OK;
    },
    // Requests get their id here, synchronously; the host runs them and answers with 'done'.
    files_request: (op, ap, an, bp, bn) => {
      const rid = nextReq++;
      post({ t: 'request', kind: 'files', id: rid, op, a: str(ap, an), b: mem().slice(bp, bp + bn) });
      return rid;
    },
    files_take: (rid, dst, cap) => {
      const r = results.get(rid);
      if (!r) return -1;
      mem().set(r.subarray(0, Math.min(cap, r.length)), dst);
      if (r.length <= cap) results.delete(rid);
      return r.length;
    },
    dialog_open: (fp, fn, multi) => {
      const rid = nextReq++;
      post({ t: 'request', kind: 'open', id: rid, filter: str(fp, fn), multi: multi !== 0 });
      return rid;
    },
    dialog_save: (np, nn, fp, fn) => {
      const rid = nextReq++;
      post({ t: 'request', kind: 'save', id: rid, name: str(np, nn), filter: str(fp, fn) });
      return rid;
    },
    settings_set: (kp, kn, vp, vn) => {
      if (!canSettings) return ST.DENIED;
      const key = str(kp, kn);
      let value;
      try { value = JSON.parse(str(vp, vn)); } catch { return ST.INVALID; }
      if (!validSetting(key, value)) return ST.INVALID;
      post({ t: 'settings', key, value });
      return ST.OK;
    },
    // files:export — out of the drive onto the computer (the host does it).
    file_export: (p, n) => {
      if (!canExport) return ST.DENIED;
      const list = str(p, n).split('\n').filter((x) => x !== '').map(safePath);
      if (list.length === 0 || list.length > 1000 || list.some((x) => x === null)) return ST.INVALID;
      if (!list.every(canRead)) return ST.DENIED;
      post({ t: 'export', paths: list });
      return ST.OK;
    },
    browser_show: (bp, bn, mp, mn, print) => {
      if (!canExport) return ST.DENIED;
      const mime = str(mp, mn);
      if (!SHOW_TYPES.includes(mime) || bn > SHOW_MAX) return ST.INVALID;
      const bytes = mem().slice(bp, bp + bn);
      post({ t: 'show', mime, print: print !== 0, bytes }, [bytes.buffer]);
      return ST.OK;
    },
    open_with: (p, n) => {
      const rel = safePath(str(p, n));
      if (rel === null) return ST.INVALID;
      if (!canRead(rel)) return ST.DENIED;
      if (!exts.has(extOf(rel))) return ST.NOT_FOUND;
      post({ t: 'open_with', path: rel });
      return ST.OK;
    },
  };

  function instantiate(m) {
    // Imports from other modules (e.g. unused wasm-bindgen glue pulled in by a
    // dependency) get stubs that throw if called, so the app still loads.
    const imports = { tz, fx: tz };
    for (const imp of WebAssembly.Module.imports(m.module)) {
      if (imp.module === 'tz' || imp.module === 'fx' || imp.kind !== 'function') continue;
      imports[imp.module] = imports[imp.module] || {};
      imports[imp.module][imp.name] = () => { throw new Error(`Nem támogatott import: ${imp.module}.${imp.name}`); };
      post({ t: 'log', level: 'warn', text: `stubbed import ${imp.module}.${imp.name}` });
    }
    const raw = new WebAssembly.Instance(m.module, imports).exports;
    // v2 modules export fx_*, v1 modules tz_*; work with tz_* names inside.
    const prefix = typeof raw.fx_abi_version === 'function' ? 'fx_' : 'tz_';
    ex = { memory: raw.memory, prefix };
    for (const [k, v] of Object.entries(raw)) if (k.startsWith(prefix)) ex['tz_' + k.slice(3)] = v;
    for (const name of REQUIRED) {
      if (!(name in ex)) throw new Error(`Hiányzó export: ${name.replace('tz_', prefix)}`);
    }
    const v = ex.tz_abi_version();
    if (!ABI_VERSIONS.includes(v)) throw new Error(`Az app ABI verziója ${v}, a host ezeket ismeri: ${ABI_VERSIONS.join(', ')}`);
    if (v !== m.abi) throw new Error(`A manifest ABI ${m.abi}-t ír, a modul ${v}-et`);
  }

  /** Sends the current picture (or "unchanged") as the answer to frame/resize. */
  function output(changed) {
    if (!changed) { post({ t: 'output', buf: null }); return; }
    let bytes;
    if (mode === MODE_MESH) {
      const ptr = ex.tz_cmd_ptr();
      bytes = new Uint8Array(ex.memory.buffer, ptr, ex.tz_cmd_len()).slice();
    } else {
      bytes = new Uint8Array(ex.memory.buffer, ex.tz_fb_ptr(), w * h * 4).slice();
    }
    post({ t: 'output', buf: bytes.buffer, len: bytes.length, w, h, dpr: mode === MODE_MESH ? dpr : 1 }, [bytes.buffer]);
  }

  function handle(m) {
    switch (m.t) {
      case 'init': {
        id = m.id;
        level = m.level;
        canSettings = !!m.settings;
        canExport = !!m.export;
        exts = new Set(m.exts);
        for (const [p, b] of m.data) data.set(p, b);
        for (const [p, b] of m.system) system.set(p, b);
        for (const p of m.grants) grants.add(p);
        w = m.w; h = m.h;
        instantiate(m);
        ex.tz_init(w, h);
        post({
          t: 'ready',
          prefix: ex.prefix,
          modes: ex.tz_render_modes ? ex.tz_render_modes() : MODE_FB,
          mesh: !!(ex.tz_cmd_ptr && ex.tz_cmd_len && ex.tz_set_mode),
          scale: !!ex.tz_set_scale,
          open: !!ex.tz_open,
        });
        break;
      }
      case 'mode':
        mode = m.mode;
        dpr = m.dpr;
        if (ex.tz_set_scale) ex.tz_set_scale(dpr);
        if (ex.tz_set_mode) ex.tz_set_mode(mode);
        break;
      case 'scale':
        dpr = m.dpr;
        if (ex.tz_set_scale) ex.tz_set_scale(dpr);
        break;
      case 'resize':
        w = m.w; h = m.h;
        ex.tz_resize(w, h);
        output(true); // ABI: the new size is presented right away
        break;
      case 'frame':
        hostMs = m.hostMs;
        output(ex.tz_frame(m.time));
        break;
      case 'event':
        ex.tz_event(m.kind, m.a | 0, m.b | 0, m.c | 0);
        break;
      case 'text': {
        const bytes = enc.encode(m.text);
        ex.tz_text(putBytes(bytes), bytes.length);
        break;
      }
      case 'open': {
        grants.add(m.path);
        const bytes = enc.encode(m.path);
        ex.tz_open(putBytes(bytes), bytes.length);
        break;
      }
      case 'done':
        for (const p of m.grant || []) grants.add(p);
        results.set(m.id, m.bytes);
        ex.tz_event(EV_FILES_DONE, m.id, m.status, m.bytes.length);
        break;
      case 'settings_changed':
        system.set('settings.json', m.bytes);
        ex.tz_event(EV_SETTINGS_CHANGED, 0, 0, 0);
        break;
      case 'grants':
        grants.clear();
        for (const p of m.list) grants.add(p);
        break;
      case 'data':
        for (const [p, b] of m.files) data.set(p, b);
        ex.tz_event(EV_DATA_CHANGED, 0, 0, 0);
        break;
      case 'close':
        post({ t: 'closed' }); // everything sent before this has arrived
        break;
      default:
        throw new Error(`ismeretlen üzenet: ${m.t}`);
    }
  }

  port.onmessage = (e) => {
    if (dead) return;
    const m = e.data;
    try {
      handle(m);
    } catch (err) {
      dead = true;
      const message = err && err.message ? err.message : String(err);
      post({ t: m.t === 'init' && !ex ? 'fail' : 'crash', message, panic });
    }
  };
};
