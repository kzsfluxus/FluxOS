// FluxOS host — loads ABI v1/v2 wasm apps from a mounted folder.
// Classic script (not an ES module) so it also works when opened via file://.
'use strict';
(() => {
  const ABI_VERSIONS = [1, 2];
  const MODE_FB = 1;
  const MODE_MESH = 2;
  // Debug switches: ?render=fb forces the software path, ?debug=gl keeps the
  // WebGL drawing buffer readable (for tests).
  const params = new URLSearchParams(location.search);
  const FORCE_FB = params.get('render') === 'fb';
  const GL_PRESERVE = params.get('debug') === 'gl';
  // ?worker=off runs apps on the main thread (the fallback path); ?hang=ms sets the watchdog.
  const USE_WORKER = params.get('worker') !== 'off';
  const HANG_MS = Number(params.get('hang')) || 5000;
  const MINIMIZED_FRAME_MS = 1000;
  const FLUSH_DELAY_MS = 300;
  const enc = new TextEncoder();
  const dec = new TextDecoder('utf-8');
  const $ = (id) => document.getElementById(id);
  /** The host's text in the interface language (host/i18n.js). */
  const T = (s, ...a) => (window.FluxI18n ? window.FluxI18n.t(s, ...a) : s);
  const appName = (m) => (window.FluxI18n ? window.FluxI18n.appName(m) : m.name || m.id);

  const state = {
    fs: null,          // HandleFS | FileListFS
    downloads: null,   // the computer's Downloads folder (HandleFS, read-only), when attached
    downloadsSaved: null, // its remembered handle, waiting for the user to allow it again
    system: new Map(), // system/ files (read-only for apps), path → bytes
    grants: { apps: {}, associations: {} }, // system/grants.json
    settings: {},      // system/settings.json (language, zoom…)
    apps: [],          // { manifest, dir, iconUrl?, error? }
    alarms: {},        // system/alarms.json: app id → alarm id → { at, title, body }
    vault: null,       // the open vault (FluxVault.Vault) or null
    vaultExists: false,
    windows: [],       // Win[]
    focused: null,
    z: 10,
    nextId: 1,
  };

  // ---------------------------------------------------------------------------
  // Path helpers
  // ---------------------------------------------------------------------------
  /** Validates an app-relative path. Returns normalized string or null. */
  function safePath(p) {
    if (typeof p !== 'string' || p.length === 0 || p.length > 512) return null;
    if (p.includes('\\') || p.startsWith('/')) return null;
    const parts = p.split('/');
    for (const s of parts) {
      if (s === '' || s === '.' || s === '..') return null;
    }
    return parts.join('/');
  }

  // ---------------------------------------------------------------------------
  // Filesystem backends. Both expose the same async interface.
  // ---------------------------------------------------------------------------
  class HandleFS {
    constructor(root) { this.root = root; this.writable = true; this.name = root.name; }

    async dir(parts, create = false) {
      let d = this.root;
      for (const p of parts) d = await d.getDirectoryHandle(p, { create });
      return d;
    }

    /** Lists direct children: [{ name, kind }]. Missing dir → []. */
    async list(path) {
      let d;
      try { d = await this.dir(path ? path.split('/') : []); } catch { return []; }
      const out = [];
      for await (const [name, h] of d.entries()) out.push({ name, kind: h.kind });
      return out;
    }

    async readFile(path) {
      return new Uint8Array(await (await this.file(path)).arrayBuffer());
    }

    /** The file as a File (a Blob): played and read in parts without copying it. */
    async file(path) {
      const parts = path.split('/');
      const name = parts.pop();
      const d = await this.dir(parts);
      return (await d.getFileHandle(name)).getFile();
    }

    async writeFile(path, bytes) {
      const parts = path.split('/');
      const name = parts.pop();
      const d = await this.dir(parts, true);
      const fh = await d.getFileHandle(name, { create: true });
      const w = await fh.createWritable();
      await w.write(bytes);
      await w.close();
    }

    async deleteFile(path) {
      const parts = path.split('/');
      const name = parts.pop();
      const d = await this.dir(parts);
      await d.removeEntry(name);
    }

    /** Children with metadata: [{ name, kind, size, mtime }]. Missing dir → NotFoundError. */
    async entries(path) {
      const d = await this.dir(path ? path.split('/') : []);
      const out = [];
      for await (const [name, h] of d.entries()) {
        if (h.kind === 'file') {
          const f = await h.getFile();
          out.push({ name, kind: 'file', size: f.size, mtime: f.lastModified });
        } else {
          out.push({ name, kind: 'directory', size: 0, mtime: 0 });
        }
      }
      return out;
    }

    /** { kind, size, mtime }; throws NotFoundError. '' is the root. */
    async stat(path) {
      if (!path) return { kind: 'directory', size: 0, mtime: 0 };
      const parts = path.split('/');
      const name = parts.pop();
      const d = await this.dir(parts);
      try {
        const f = await (await d.getFileHandle(name)).getFile();
        return { kind: 'file', size: f.size, mtime: f.lastModified };
      } catch (e) {
        if (e.name !== 'TypeMismatchError' && e.name !== 'NotFoundError') throw e;
        await d.getDirectoryHandle(name); // throws NotFoundError if neither
        return { kind: 'directory', size: 0, mtime: 0 };
      }
    }

    async mkdir(path) {
      await this.dir(path.split('/'), true);
    }

    async remove(path) {
      const parts = path.split('/');
      const name = parts.pop();
      const d = await this.dir(parts);
      await d.removeEntry(name, { recursive: true });
    }

    /** Recursively reads every file under `prefix` → Map(relPath → bytes). */
    async readTree(prefix) {
      const out = new Map();
      const walk = async (rel) => {
        const full = rel ? `${prefix}/${rel}` : prefix;
        for (const e of await this.list(full)) {
          const r = rel ? `${rel}/${e.name}` : e.name;
          if (e.kind === 'directory') await walk(r);
          else out.set(r, await this.readFile(`${prefix}/${r}`));
        }
      };
      await walk('');
      return out;
    }
  }

  /** Read-only backend built from <input webkitdirectory>. */
  class FileListFS {
    constructor(fileList) {
      this.writable = false;
      this.files = new Map();
      for (const f of fileList) {
        const parts = f.webkitRelativePath.split('/');
        this.name = parts.shift();
        this.files.set(parts.join('/'), f);
      }
    }

    async list(path) {
      const pre = path ? path + '/' : '';
      const seen = new Map();
      for (const p of this.files.keys()) {
        if (!p.startsWith(pre)) continue;
        const rest = p.slice(pre.length).split('/');
        seen.set(rest[0], rest.length > 1 ? 'directory' : 'file');
      }
      return [...seen].map(([name, kind]) => ({ name, kind }));
    }

    async readFile(path) {
      return new Uint8Array(await (await this.file(path)).arrayBuffer());
    }

    async file(path) {
      const f = this.files.get(path);
      if (!f) throw Object.assign(new Error('not found: ' + path), { name: 'NotFoundError' });
      return f;
    }

    async writeFile() { throw new Error('read-only'); }
    async deleteFile() { throw new Error('read-only'); }
    async mkdir() { throw new Error('read-only'); }
    async remove() { throw new Error('read-only'); }

    async entries(path) {
      const pre = path ? path + '/' : '';
      const seen = new Map();
      for (const [p, f] of this.files) {
        if (!p.startsWith(pre)) continue;
        const rest = p.slice(pre.length).split('/');
        if (rest.length > 1) seen.set(rest[0], { name: rest[0], kind: 'directory', size: 0, mtime: 0 });
        else seen.set(rest[0], { name: rest[0], kind: 'file', size: f.size, mtime: f.lastModified });
      }
      if (path && !seen.size) throw Object.assign(new Error('not found'), { name: 'NotFoundError' });
      return [...seen.values()];
    }

    async stat(path) {
      if (!path) return { kind: 'directory', size: 0, mtime: 0 };
      const f = this.files.get(path);
      if (f) return { kind: 'file', size: f.size, mtime: f.lastModified };
      for (const p of this.files.keys()) {
        if (p.startsWith(path + '/')) return { kind: 'directory', size: 0, mtime: 0 };
      }
      throw Object.assign(new Error('not found'), { name: 'NotFoundError' });
    }

    async readTree(prefix) {
      const out = new Map();
      const pre = prefix + '/';
      for (const [p, f] of this.files) {
        if (p.startsWith(pre)) out.set(p.slice(pre.length), new Uint8Array(await f.arrayBuffer()));
      }
      return out;
    }
  }

  // ---------------------------------------------------------------------------
  // Per-app in-memory VFS with write-behind to disk (decision D4)
  // ---------------------------------------------------------------------------
  class AppVfs {
    constructor(appId, files) {
      this.base = `data/${appId}`;
      this.files = files;            // Map(relPath → Uint8Array)
      this.dirty = new Map();        // relPath → 'write' | 'delete'
      this.timer = null;
      this.flushing = null;
    }

    list() { return [...this.files.keys()].sort(); }
    get(p) { return this.files.get(p); }

    set(p, bytes) {
      this.files.set(p, bytes);
      this.mark(p, 'write');
    }

    delete(p) {
      if (!this.files.delete(p)) return false;
      this.mark(p, 'delete');
      return true;
    }

    mark(p, op) {
      this.dirty.set(p, op);
      if (!state.fs.writable) { updateSync(); return; }
      clearTimeout(this.timer);
      this.timer = setTimeout(() => this.flush(), FLUSH_DELAY_MS);
      updateSync();
    }

    async flush() {
      if (!state.fs.writable) return;
      if (this.flushing) { await this.flushing; }
      clearTimeout(this.timer);
      const batch = [...this.dirty];
      this.dirty.clear();
      this.flushing = (async () => {
        for (const [p, op] of batch) {
          try {
            if (op === 'write') await state.fs.writeFile(`${this.base}/${p}`, this.files.get(p) ?? new Uint8Array());
            else await state.fs.deleteFile(`${this.base}/${p}`);
          } catch (e) {
            console.error('[fluxos] flush failed', p, e);
            this.dirty.set(p, op); // retry on next flush
          }
        }
      })();
      await this.flushing;
      this.flushing = null;
      updateSync();
    }
  }

  function pendingWrites() {
    return state.windows.reduce((n, w) => n + (w.vfs ? w.vfs.dirty.size : 0), 0);
  }

  function updateSync() {
    const el = $('sync');
    if (!state.fs) { el.textContent = ''; return; }
    if (!state.fs.writable) {
      el.textContent = T('Csak olvasható');
      el.className = 'warn';
      el.title = T('A változtatások nem kerülnek lemezre.');
      return;
    }
    const n = pendingWrites();
    el.textContent = n ? T('Mentés…') : T('Mentve');
    el.className = '';
  }

  // ---------------------------------------------------------------------------
  // App discovery
  // ---------------------------------------------------------------------------
  async function discoverApps() {
    const apps = [];
    for (const e of await state.fs.list('apps')) {
      if (e.kind !== 'directory') continue;
      const dir = `apps/${e.name}`;
      try {
        const m = JSON.parse(dec.decode(await state.fs.readFile(`${dir}/manifest.json`)));
        if (!ABI_VERSIONS.includes(m.abi)) throw new Error(T('nem támogatott ABI: {0}', m.abi));
        if (!m.id || !/^[a-z0-9][a-z0-9_-]*$/.test(m.id)) throw new Error(T('érvénytelen id'));
        m.entry = safePath(m.entry || 'app.wasm');
        if (!m.entry) throw new Error(T('érvénytelen entry'));
        m.level = permissionLevel(m.permissions || []);
        m.settings = (m.permissions || []).includes(PERM_SETTINGS);
        m.export = (m.permissions || []).includes(PERM_EXPORT);
        m.backup = (m.permissions || []).includes(PERM_BACKUP);
        m.secret = (m.permissions || []).includes(PERM_SECRET);
        m.net = (m.permissions || []).includes(PERM_NET);
        m.exts = handledExtensions(m.handles || []);
        const app = { manifest: m, dir };
        if (typeof m.icon === 'string' && /\.(svg|png)$/i.test(m.icon)) {
          const iconPath = safePath(m.icon);
          if (!iconPath) throw new Error(T('érvénytelen ikon'));
          const bytes = await state.fs.readFile(`${dir}/${iconPath}`);
          const type = iconPath.toLowerCase().endsWith('.svg') ? 'image/svg+xml' : 'image/png';
          app.iconUrl = URL.createObjectURL(new Blob([bytes], { type }));
        }
        apps.push(app);
      } catch (err) {
        apps.push({ manifest: { id: e.name, name: e.name, icon: '⚠️' }, dir, error: String(err.message || err) });
      }
    }
    apps.sort((a, b) => (a.manifest.name || '').localeCompare(b.manifest.name || '', 'hu'));
    for (const old of state.apps) if (old.iconUrl) URL.revokeObjectURL(old.iconUrl);
    state.apps = apps;
    renderDesktop();
  }

  /** The app's icon as a DOM node: an <img> for icon files, otherwise the emoji. */
  function iconNode(app, cls = 'glyph') {
    if (app.iconUrl) {
      const img = document.createElement('img');
      img.src = app.iconUrl;
      img.alt = '';
      img.className = cls;
      return img;
    }
    const span = document.createElement('span');
    span.className = cls;
    span.textContent = app.error ? '⚠️' : (app.manifest.icon || '🧩');
    return span;
  }

  /**
   * Desktop groups, in order. An app names its group in the manifest ("category");
   * an unknown or missing one goes to "Egyéb" (other), which comes last.
   */
  const CATEGORIES = [
    ['office', 'Iroda'],
    ['organize', 'Szervezés'],
    ['files', 'Fájlok'],
    ['media', 'Olvasás és média'],
    ['system', 'Rendszer'],
  ];
  const OTHER = 'other';

  function categoryOf(m) {
    const c = typeof m.category === 'string' ? m.category : '';
    return CATEGORIES.some(([id]) => id === c) ? c : OTHER;
  }

  function renderDesktop() {
    const desk = $('desktop');
    desk.replaceChildren();
    const groups = new Map([...CATEGORIES.map(([id]) => [id, []]), [OTHER, []]]);
    for (const app of state.apps) groups.get(categoryOf(app.manifest)).push(app);
    const names = new Map([...CATEGORIES, [OTHER, 'Egyéb']]);
    for (const [id, apps] of groups) {
      if (apps.length === 0) continue;
      apps.sort((a, b) => appName(a.manifest).localeCompare(appName(b.manifest), window.FluxI18n ? window.FluxI18n.locale : 'hu'));
      const g = document.createElement('section');
      g.className = 'group';
      g.dataset.category = id;
      const h = document.createElement('h2');
      h.textContent = T(names.get(id));
      const row = document.createElement('div');
      row.className = 'group-icons';
      for (const app of apps) row.append(desktopIcon(app));
      g.append(h, row);
      desk.append(g);
    }
    if (state.apps.length === 0) {
      const p = document.createElement('p');
      p.style.cssText = 'color: var(--muted)';
      p.textContent = T('Nincs app az apps/ mappában.');
      desk.append(p);
    }
  }

  function desktopIcon(app) {
    {
      const b = document.createElement('button');
      b.className = 'icon' + (app.error ? ' broken' : '');
      b.title = app.error ? T('Hibás app: {0}', app.error) : appName(app.manifest);
      const n = document.createElement('span');
      n.textContent = appName(app.manifest);
      b.append(iconNode(app), n);
      b.addEventListener('dblclick', () => launch(app));
      b.addEventListener('keydown', (e) => { if (e.key === 'Enter') launch(app); });
      return b;
    }
  }

  // ---------------------------------------------------------------------------
  // Windows
  // ---------------------------------------------------------------------------
  /**
   * Starts an app, or focuses it when it already runs.
   * @param {{ openPath?: string }} opts  a file (relative to files/) to hand to the app
   */
  async function launch(app, opts = {}) {
    if (app.error) { alert(T('Ez az app nem indítható:\n{0}', app.error)); return; }
    const existing = state.windows.find((w) => w.app === app);
    if (existing) {
      focusWin(existing);
      if (opts.openPath) deliverOpen(existing, opts.openPath);
      if (opts.text) sendText(existing, opts.text);
      return;
    }

    const m = app.manifest;
    const { level, settings, exportOk, backupOk, secretOk } = await resolvePermissions(app);
    let module, files;
    try {
      const bytes = await state.fs.readFile(`${app.dir}/${m.entry}`);
      module = await WebAssembly.compile(bytes);
      files = await state.fs.readTree(`data/${m.id}`);
    } catch (err) {
      alert(T('Nem sikerült betölteni: {0}\n{1}', appName(m), err.message || err));
      return;
    }
    const win = createWindow(app);
    win.vfs = new AppVfs(m.id, files);
    win.level = level;
    win.settings = settings;
    win.export = exportOk;
    win.backup = backupOk;
    win.secret = secretOk;
    startProcess(win, module, files);
    if (opts.openPath) deliverOpen(win, opts.openPath);
    if (opts.text) win.pendingText = opts.text; // typed into the app once it is ready
  }

  function createWindow(app) {
    const m = app.manifest;
    const desk = $('desktop').getBoundingClientRect();
    const n = state.windows.length;
    const ww = Math.min(m.window?.width || 640, desk.width - 40);
    const wh = Math.min((m.window?.height || 420) + 30, desk.height - 40);

    const el = document.createElement('div');
    el.className = 'win';
    el.style.left = `${40 + (n % 6) * 28}px`;
    el.style.top = `${30 + (n % 6) * 28}px`;
    el.style.width = `${ww}px`;
    el.style.height = `${wh}px`;
    el.innerHTML = `
      <div class="titlebar"><span class="i"></span><span class="t"></span>
        <button class="min" data-i18n-title="Kis méret">–</button>
        <button class="close" data-i18n-title="Bezárás">×</button></div>
      <div class="body"><canvas tabindex="0"></canvas></div>`;
    el.querySelector('.i').append(iconNode(app, 'ico'));
    el.querySelector('.t').textContent = appName(m);
    document.body.append(el);
    if (window.FluxI18n) window.FluxI18n.apply(el);

    const taskBtn = document.createElement('button');
    const taskLabel = document.createElement('span');
    taskLabel.textContent = ` ${appName(m)}`;
    taskBtn.append(iconNode(app, 'ico'), taskLabel);
    $('tasks').append(taskBtn);

    const win = {
      id: state.nextId++, app, el, taskBtn, taskLabel,
      level: 0,                 // granted files: level (0 none, 1 read, 2 write, 3 manage)
      fileGrants: new Set(),    // per-file access from dialogs / open-with
      canvas: el.querySelector('canvas'),
      body: el.querySelector('.body'),
      ctx2d: null, gl: null, vfs: null,
      proc: null,               // the app's Worker (or main-thread channel), see startProcess
      info: null,               // what the app offers, from its 'ready' message
      mode: MODE_FB, dpr: 1, hostMs: 0,
      w: 0, h: 0,               // size the app was last asked to lay out for
      alive: false, needsBlit: false,
      last: null,               // latest picture from the app, redrawn when needed
      inflight: false,          // a frame/resize request is waiting for its answer
      sentAt: 0,
      pendingResize: false,
      pendingOpen: [],          // files to open once the app is ready
      drops: new Map(),         // dropped files waiting for IMPORT: id → [{ path, bytes | dir }]
      hangEl: null,
    };
    // The drawing context (2d or webgl2) is created once the render mode is known.
    state.windows.push(win);

    taskBtn.addEventListener('click', () => {
      if (state.focused === win && !el.classList.contains('minimized')) minimize(win);
      else focusWin(win);
    });
    el.querySelector('.close').addEventListener('click', () => closeWin(win));
    el.querySelector('.min').addEventListener('click', () => minimize(win));
    el.addEventListener('mousedown', () => focusWin(win), true);
    wireDrag(win, el.querySelector('.titlebar'));
    wireInput(win);
    wireDrop(win);

    new ResizeObserver(() => resizeWin(win)).observe(win.body);
    measure(win);
    focusWin(win);
    return win;
  }

  /**
   * Measures the window body. Returns true if the size the app should lay out
   * for changed. The canvas itself only changes with the first frame of the
   * new size (see present), so resizing never shows an empty canvas.
   */
  function measure(win) {
    const w = Math.max(1, Math.floor(win.body.clientWidth));
    const h = Math.max(1, Math.floor(win.body.clientHeight));
    // Only mesh mode renders at device resolution; framebuffers stay at 1×.
    const dpr = win.mode === MODE_MESH ? (window.devicePixelRatio || 1) : 1;
    if (w === win.w && h === win.h && dpr === win.dpr) return false;
    const scaleChanged = dpr !== win.dpr;
    win.w = w;
    win.h = h;
    win.dpr = dpr;
    if (scaleChanged && win.alive && win.info.scale) post(win, { t: 'scale', dpr });
    return true;
  }

  function resizeWin(win) {
    if (!measure(win) || !win.alive) return;
    requestResize(win);
  }

  /** Asks for a frame at the new size; while a request is out, the latest size waits for it. */
  function requestResize(win) {
    if (win.inflight) { win.pendingResize = true; return; }
    win.pendingResize = false;
    send(win, { t: 'resize', w: win.w, h: win.h });
  }

  /** A frame or resize request; at most one is out per window (backpressure). */
  function send(win, msg) {
    win.inflight = true;
    win.sentAt = performance.now();
    post(win, msg);
  }

  /** Puts the app's latest picture on screen. */
  function present(win) {
    const o = win.last;
    win.needsBlit = false;
    if (!o || !win.alive) return;
    try {
      const t0 = performance.now();
      const cw = Math.round(o.w * o.dpr), ch = Math.round(o.h * o.dpr);
      if (win.canvas.width !== cw || win.canvas.height !== ch) {
        win.canvas.width = cw;
        win.canvas.height = ch;
        win.canvas.style.width = `${o.w}px`;
        win.canvas.style.height = `${o.h}px`;
      }
      if (win.mode === MODE_MESH) {
        win.gl.draw(o.buf, 0, o.len, o.w, o.h, o.dpr);
      } else {
        win.ctx2d.putImageData(new ImageData(new Uint8ClampedArray(o.buf, 0, o.w * o.h * 4), o.w, o.h), 0, 0);
      }
      win.hostMs = performance.now() - t0;
    } catch (err) {
      crash(win, err);
    }
  }

  function focusWin(win) {
    win.el.classList.remove('minimized');
    win.el.style.zIndex = ++state.z;
    if (state.focused !== win) {
      if (state.focused) {
        state.focused.el.classList.remove('focused');
        state.focused.taskBtn.classList.remove('active');
        sendEvent(state.focused, 6, 0, 0, 0);
      }
      state.focused = win;
      win.el.classList.add('focused');
      win.taskBtn.classList.add('active');
      sendEvent(win, 6, 1, 0, 0);
    }
    win.canvas.focus({ preventScroll: true });
  }

  function minimize(win) {
    win.el.classList.add('minimized');
    if (state.focused === win) {
      win.el.classList.remove('focused');
      win.taskBtn.classList.remove('active');
      sendEvent(win, 6, 0, 0, 0);
      state.focused = null;
    }
  }

  async function closeWin(win, force = false) {
    if (win.closing) return;
    win.closing = true;
    // A responsive app answers 'close' after everything it sent before, so its
    // last data/ writes are in the VFS before the worker stops.
    if (win.proc && win.alive && !force) {
      await new Promise((res) => {
        win.onClosed = res;
        post(win, { t: 'close' });
        setTimeout(res, 500);
      });
    }
    win.alive = false;
    stopProcess(win);
    win.fileGrants.clear();
    if (win.vfs) await win.vfs.flush();
    win.el.remove();
    win.taskBtn.remove();
    state.windows = state.windows.filter((w) => w !== win);
    if (state.focused === win) state.focused = null;
    updateSync();
  }

  function wireDrag(win, bar) {
    bar.addEventListener('pointerdown', (e) => {
      if (e.target.closest('button')) return;
      const sx = e.clientX, sy = e.clientY;
      const ox = win.el.offsetLeft, oy = win.el.offsetTop;
      bar.setPointerCapture(e.pointerId);
      const move = (ev) => {
        win.el.style.left = `${Math.max(-win.el.offsetWidth + 80, ox + ev.clientX - sx)}px`;
        win.el.style.top = `${Math.max(0, oy + ev.clientY - sy)}px`;
      };
      const up = () => { bar.removeEventListener('pointermove', move); bar.removeEventListener('pointerup', up); };
      bar.addEventListener('pointermove', move);
      bar.addEventListener('pointerup', up);
    });
  }

  // ---------------------------------------------------------------------------
  // Input → ABI events
  // ---------------------------------------------------------------------------
  const NAMED_KEYS = {
    Backspace: 8, Tab: 9, Enter: 13, Escape: 27, PageUp: 33, PageDown: 34,
    End: 35, Home: 36, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40, Delete: 46,
  };

  function mods(e) { return (e.ctrlKey || e.metaKey ? 1 : 0) | (e.shiftKey ? 2 : 0) | (e.altKey ? 4 : 0); }

  function wireInput(win) {
    const c = win.canvas;
    const pos = (e) => {
      const r = c.getBoundingClientRect();
      return [Math.round(e.clientX - r.left), Math.round(e.clientY - r.top)];
    };
    c.addEventListener('mousedown', (e) => { const [x, y] = pos(e); sendEvent(win, 2, x, y, e.button); e.preventDefault(); c.focus(); });
    c.addEventListener('mouseup', (e) => { const [x, y] = pos(e); sendEvent(win, 3, x, y, e.button); });
    c.addEventListener('mousemove', (e) => { const [x, y] = pos(e); sendEvent(win, 4, x, y, e.buttons); });
    c.addEventListener('mouseleave', () => sendEvent(win, 8, 0, 0, 0));
    c.addEventListener('contextmenu', (e) => e.preventDefault());
    c.addEventListener('wheel', (e) => {
      const k = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? win.h : 1;
      sendEvent(win, 5, Math.round(e.deltaX * k), Math.round(e.deltaY * k), 0);
      e.preventDefault();
    }, { passive: false });
    c.addEventListener('keydown', (e) => {
      if (e.isComposing) return;
      const m = mods(e);
      // Let the browser turn Ctrl+V into a paste event; keep F5/F12 working.
      const isPaste = (m & 1) && e.key.toLowerCase() === 'v';
      if (e.key === 'F5' || e.key === 'F12') return;
      const named = NAMED_KEYS[e.key];
      if (named) sendEvent(win, 1, named, 0, m);
      else if ([...e.key].length === 1) sendEvent(win, 1, 0, e.key.codePointAt(0), m);
      else return;
      if (!isPaste) e.preventDefault();
    });
  }

  document.addEventListener('paste', (e) => {
    const win = state.focused;
    if (!win || document.activeElement !== win.canvas) return;
    const text = e.clipboardData?.getData('text/plain');
    if (text) { sendText(win, text); e.preventDefault(); }
  });

  function wireDrop(win) {
    const el = win.el;
    el.addEventListener('dragover', (e) => { e.preventDefault(); el.classList.add('dragover'); });
    el.addEventListener('dragleave', () => el.classList.remove('dragover'));
    el.addEventListener('drop', async (e) => {
      e.preventDefault();
      el.classList.remove('dragover');
      if (win.alive && win.info.prefix === 'fx_') {
        // ABI v2: the app decides where the drop goes (files_request IMPORT).
        const entries = [...e.dataTransfer.items].map((i) => i.webkitGetAsEntry && i.webkitGetAsEntry()).filter(Boolean);
        const plain = [...e.dataTransfer.files];
        const items = await collectDrop(entries, plain);
        if (!items.length || !win.alive) return;
        const id = nextDrop++;
        win.drops.set(id, items);
        setTimeout(() => win.drops.delete(id), DROP_KEEP_MS);
        sendEvent(win, EV_DROP, id, items.length, 0);
        return;
      }
      const files = [];
      for (const f of e.dataTransfer.files) {
        const p = safePath(f.name);
        if (!p) continue;
        const bytes = new Uint8Array(await f.arrayBuffer());
        win.vfs.set(p, bytes);
        files.push([p, bytes]);
      }
      if (files.length && win.alive) post(win, { t: 'data', files });
    });
  }
  /**
   * Reads dropped files and folders (all levels) into [{ path, bytes }] with
   * relative paths; folders are { path, dir: true }. The entries must be taken
   * from the event synchronously, before this runs.
   */
  async function collectDrop(entries, plainFiles) {
    const out = [];
    if (!entries.length) {
      for (const f of plainFiles) out.push({ path: f.name, bytes: new Uint8Array(await f.arrayBuffer()) });
      return out.filter((x) => safePath(x.path));
    }
    async function walk(entry, prefix) {
      const path = prefix + entry.name;
      if (!safePath(path)) return;
      if (entry.isFile) {
        const f = await new Promise((res, rej) => entry.file(res, rej));
        out.push({ path, bytes: new Uint8Array(await f.arrayBuffer()) });
      } else if (entry.isDirectory) {
        out.push({ path, dir: true });
        const reader = entry.createReader();
        for (;;) {
          const batch = await new Promise((res, rej) => reader.readEntries(res, rej));
          if (!batch.length) break;
          for (const child of batch) await walk(child, path + '/');
        }
      }
    }
    for (const entry of entries) await walk(entry, '');
    return out;
  }

  // Never let the browser navigate away to a dropped file.
  window.addEventListener('dragover', (e) => e.preventDefault());
  window.addEventListener('drop', (e) => e.preventDefault());

  function sendEvent(win, kind, a, b, c) {
    if (win.alive) post(win, { t: 'event', kind, a: a | 0, b: b | 0, c: c | 0 });
  }

  function sendText(win, text) {
    if (win.alive) post(win, { t: 'text', text });
  }

  // ---------------------------------------------------------------------------
  // App processes (decision D10): each app runs in its own Worker and talks to
  // the host with messages (ARCHITECTURE.md 3.1). The runtime is worker.js.
  // ---------------------------------------------------------------------------
  let workerUrl = null;
  function runtimeUrl() {
    if (!workerUrl) {
      const src = `'use strict';(${window.FluxRuntime.toString()})(self);`;
      workerUrl = URL.createObjectURL(new Blob([src], { type: 'text/javascript' }));
    }
    return workerUrl;
  }

  /** A Worker, or the same runtime on the main thread over a MessageChannel. */
  function spawn() {
    if (USE_WORKER && typeof Worker === 'function') {
      try {
        const w = new Worker(runtimeUrl());
        return { kind: 'worker', post: (m, t) => w.postMessage(m, t), set onmessage(f) { w.onmessage = f; },
          set onerror(f) { w.onerror = f; }, stop: () => w.terminate() };
      } catch (err) {
        console.warn('[fluxos] Worker nem indítható, az appok a főszálon futnak', err);
      }
    }
    const ch = new MessageChannel();
    window.FluxRuntime(ch.port2);
    return { kind: 'thread', post: (m, t) => ch.port1.postMessage(m, t), set onmessage(f) { ch.port1.onmessage = f; },
      set onerror(f) { /* errors arrive as 'crash' messages */ },
      stop: () => { ch.port1.close(); ch.port2.close(); } };
  }

  function post(win, msg, transfer) {
    if (win.proc) win.proc.post(msg, transfer || []);
  }

  function startProcess(win, module, files) {
    const m = win.app.manifest;
    const proc = spawn();
    win.proc = proc;
    proc.onmessage = (e) => onMessage(win, e.data);
    proc.onerror = (e) => { e.preventDefault?.(); crash(win, e.message || T('A Worker hibával leállt')); };
    measure(win);
    post(win, {
      t: 'init', id: m.id, module, abi: m.abi, w: win.w, h: win.h, level: win.level, settings: !!win.settings, export: !!win.export,
      data: [...files], system: [...state.system], grants: [...win.fileGrants],
      exts: [...new Set(state.apps.filter((a) => !a.error && a.manifest.exts).flatMap((a) => [...a.manifest.exts]))],
    });
  }

  function stopProcess(win) {
    audioRelease(win);
    if (!win.proc) return;
    win.proc.stop();
    win.proc = null;
    win.inflight = false;
    hideHang(win);
  }

  function onMessage(win, m) {
    if (!win.proc) return;
    const id = win.app.manifest.id;
    switch (m.t) {
      case 'ready':
        win.info = m;
        win.alive = true;
        chooseMode(win);
        requestResize(win);
        for (const p of win.pendingOpen.splice(0)) deliverOpen(win, p);
        if (win.pendingText) { sendText(win, win.pendingText); win.pendingText = null; }
        break;
      case 'output':
        win.inflight = false;
        hideHang(win);
        if (m.buf) {
          win.last = m;
          present(win); // right away: a mesh frame may carry texture uploads
        }
        if (win.pendingResize && win.alive) requestResize(win);
        break;
      case 'log':
        if (m.text.startsWith('PANIC')) win.panic = m.text;
        (m.level === 'warn' ? console.warn : console.log)(`[${id}]`, m.text);
        break;
      case 'title':
        win.appTitle = true;
        win.el.querySelector('.t').textContent = m.text;
        win.taskLabel.textContent = ` ${m.text}`;
        break;
      case 'clipboard': copyClip(m.text, !!m.secret); break;
      case 'notify': toast(win, m.title, m.body); break;
      case 'app_launch': {
        const target = state.apps.find((a) => a.manifest.id === m.id && !a.error);
        if (target) launch(target, { text: m.text });
        break;
      }
      case 'alarm_set': setAlarm(win.app, m.id, m.when, m.title, m.body); break;
      case 'alarm_clear': clearAlarms(win.app, m.id); break;
      case 'audio': audioCmd(win, m.op, m.num, m.text); break;
      case 'quit': closeWin(win); break;
      case 'write': win.vfs.set(m.path, m.bytes); break;
      case 'delete': win.vfs.delete(m.path); break;
      case 'request':
        if (m.kind === 'net') netRequest(win, m.id, m.url);
        else if (m.kind === 'files') filesRequest(win, m.id, m.op, m.a, m.b);
        else if (m.kind === 'open') openDialog(win, m.id, parseFilter(m.filter), m.multi);
        else saveDialog(win, m.id, m.name, parseFilter(m.filter));
        break;
      case 'open_with': openWith(m.path); break;
      case 'open_url': openUrl(win, m.url); break;
      case 'settings': if (win.settings) applySetting(m.key, m.value); break;
      case 'export': if (win.export) exportFiles(win, m.paths); break;
      case 'show': if (win.export) showInBrowser(win, m.mime, m.bytes, m.print); break;
      case 'closed': if (win.onClosed) win.onClosed(); break;
      case 'fail':
      case 'crash':
        if (m.panic) win.panic = m.panic;
        crash(win, m.message);
        break;
      default:
        console.warn(`[${id}] unknown message`, m);
    }
  }

  /** Mesh mode when the app offers it and WebGL2 works; otherwise the framebuffer. */
  function chooseMode(win) {
    const info = win.info;
    let mode = MODE_FB;
    if ((info.modes & MODE_MESH) && !FORCE_FB && info.mesh) {
      try {
        win.gl = new window.FluxGL.MeshRenderer(win.canvas, { preserve: GL_PRESERVE });
        win.gl.onRestore = () => { win.needsBlit = true; };
        mode = MODE_MESH;
      } catch (err) {
        console.warn(`[${win.app.manifest.id}] WebGL2 nem elérhető, szoftveres renderelés`, err);
      }
    } else if (!(info.modes & MODE_FB)) {
      crash(win, T('Az app csak mesh módot ismer, de ez a host vagy böngésző nem tudja'));
      return;
    }
    if (mode === MODE_FB) win.ctx2d = win.canvas.getContext('2d');
    win.mode = mode;
    win.dpr = 0; // force measure to apply the mode's scale
    measure(win);
    post(win, { t: 'mode', mode, dpr: win.dpr });
    console.info(`[${win.app.manifest.id}] render mode: ${mode === MODE_MESH ? `mesh (WebGL2, ${win.dpr}×)` : 'framebuffer'}, ${win.proc.kind === 'worker' ? 'Worker' : 'főszál'}`);
  }

  function crash(win, err) {
    if (win.crashed) return;
    win.crashed = true;
    console.error(`[${win.app.manifest.id}] crashed`, err);
    win.alive = false;
    stopProcess(win);
    const d = document.createElement('div');
    d.className = 'crash';
    const detail = win.panic ? win.panic.replace(/^PANIC:\s*/, '') : (err && err.message ? err.message : err);
    d.textContent = T('Az app leállt.\n\n{0}', detail);
    win.body.append(d);
  }

  // --- Notifications (ABI v2 notify): toasts on the desktop -----------------
  const TOAST_MS = 12000;
  function toast(win, title, body, link, onClick) {
    let box = $('toasts');
    if (!box) {
      box = document.createElement('div');
      box.id = 'toasts';
      document.body.append(box);
    }
    const t = document.createElement('div');
    t.className = 'toast';
    const head = document.createElement('div');
    head.className = 'toast-app';
    head.append(iconNode(win.app, 'ico'), document.createTextNode(` ${win.app.manifest.name || win.app.manifest.id}`));
    const close = document.createElement('button');
    close.className = 'toast-x';
    close.title = T('Bezárás');
    close.textContent = '×';
    head.append(close);
    const h = document.createElement('div');
    h.className = 'toast-title';
    h.textContent = title.slice(0, 200);
    const p = document.createElement('div');
    p.className = 'toast-body';
    if (link) {
      const a = document.createElement('a');
      a.href = link;
      a.target = '_blank';
      a.textContent = body.slice(0, 500);
      p.append(a);
    } else {
      p.textContent = body.slice(0, 500);
    }
    t.append(head, h, p);
    box.append(t);
    while (box.children.length > 5) box.firstChild.remove();
    const remove = () => t.remove();
    close.addEventListener('click', (e) => { e.stopPropagation(); remove(); });
    t.addEventListener('click', () => { remove(); if (onClick) onClick(); else if (win.proc) focusWin(win); });
    setTimeout(remove, TOAST_MS);
  }

  // --- Network (H1): reads through the host, a site at a time with consent ---
  // An app with "net:fetch" asks for a URL; the host asks the user once per site
  // ("Engedélyezem" is kept in settings.json net_sites, which the Settings app
  // can only shrink). GET only, no cookies or referrer, at most NET_MAX bytes and
  // NET_MS; text formats only. With net_proxy set, the request goes through that
  // server (for sites that do not let a page from file:// read them). The answer
  // is "HTTP <code>\n<final URL>\n<content type>\n\n" + body; NET_ERROR (-9) when
  // the request did not reach an answer (offline, refused, or not allowed by the site).
  const NET_MAX = 5 * 1024 * 1024;
  const NET_MS = Number(params.get('netms')) || 20_000;
  const NET_ERROR = -9;
  // Text formats, and pictures (H2: a news article's pictures, when the user turns them on).
  const NET_TYPES = /^(text\/|application\/(rss\+xml|atom\+xml|rdf\+xml|xml|xhtml\+xml|json|feed\+json)$|image\/(png|jpeg|webp|gif)$)/i;

  /** settings.json net_sites: "app=host,host;app=host" (the settings file is flat). */
  function parseSites(text) {
    const out = {};
    for (const part of String(text || '').split(';')) {
      const [app, hosts] = part.split('=');
      if (app && hosts) out[app.trim()] = hosts.split(',').map((h) => h.trim()).filter(Boolean);
    }
    return out;
  }
  function sitesText(map) {
    return Object.keys(map).sort().filter((a) => map[a].length).map((a) => `${a}=${map[a].join(',')}`).join(';');
  }

  function netSite(url) {
    let u;
    try { u = new URL(url); } catch { return null; }
    if (u.protocol !== 'https:' && u.protocol !== 'http:') return null;
    if (u.username || u.password) return null;
    return u;
  }

  /** Whether the app may read from this host: asked once (Nem / Csak most / Engedélyezem). */
  async function netAllowed(win, u) {
    const m = win.app.manifest;
    const host = u.hostname.toLowerCase();
    const sites = parseSites(state.settings.net_sites)[m.id] || [];
    if (sites.includes(host) || (win.netOnce && win.netOnce.has(host))) return true;
    // One question at a time per window (a refresh asks for many feeds at once).
    win.netAsking = (win.netAsking || Promise.resolve()).then(async () => {
      const again = parseSites(state.settings.net_sites)[m.id] || [];
      if (again.includes(host) || (win.netOnce && win.netOnce.has(host))) return true;
      if (win.netRefused && win.netRefused.has(host)) return false;
      const plain = u.protocol === 'http:' ? ' ' + T('A kapcsolat titkosítatlan (http).') : '';
      const answer = await window.FluxDialogs.confirm({
        title: T('{0} — internet', appName(m)),
        message: T('A(z) „{0}” app adatokat szeretne letölteni erről a webhelyről: {1}', appName(m), host) + plain,
        buttons: [
          { label: T('Nem'), value: 'no' },
          { label: T('Csak most'), value: 'once' },
          { label: T('Engedélyezem'), value: 'always', primary: true },
        ],
        cancelValue: 'no',
      });
      if (answer === 'always') {
        const all = parseSites(state.settings.net_sites);
        all[m.id] = [...new Set([...(all[m.id] || []), host])].sort();
        // Straight into the settings (validSetting only lets apps shrink the list).
        const text = sitesText(all);
        state.settings = { ...state.settings, net_sites: text };
        await applySetting('net_sites', text);
      } else if (answer === 'once') {
        (win.netOnce = win.netOnce || new Set()).add(host);
      } else {
        (win.netRefused = win.netRefused || new Set()).add(host);
      }
      return answer !== 'no';
    });
    return win.netAsking;
  }

  function netRequest(win, id, url) {
    later(async () => {
      try {
        if (!win.app.manifest.net) throw new FsError(ST.DENIED);
        const u = netSite(url);
        if (!u || url.length > 2000) throw new FsError(ST.INVALID);
        if (!(await netAllowed(win, u))) throw new FsError(ST.DENIED);
        done(win, id, ST.OK, await netFetch(u));
      } catch (err) {
        if (!(err instanceof FsError)) console.warn(`[${win.app.manifest.id}] net`, err);
        done(win, id, err instanceof FsError ? err.status : NET_ERROR);
      }
    });
  }

  async function netFetch(u) {
    const proxy = state.settings.net_proxy || '';
    const target = proxy ? proxy + encodeURIComponent(u.href) : u.href;
    const ctl = new AbortController();
    const timer = setTimeout(() => ctl.abort(), NET_MS);
    try {
      let r;
      try {
        r = await fetch(target, { method: 'GET', credentials: 'omit', referrerPolicy: 'no-referrer', cache: 'no-store', redirect: 'follow', signal: ctl.signal });
      } catch {
        throw new FsError(NET_ERROR);
      }
      const type = (r.headers.get('content-type') || '').split(';')[0].trim();
      if (type && !NET_TYPES.test(type)) throw new FsError(ST.INVALID);
      const declared = Number(r.headers.get('content-length') || 0);
      if (declared > NET_MAX) throw new FsError(ST.INVALID);
      const parts = [];
      let n = 0;
      const reader = r.body.getReader();
      for (;;) {
        const { done: end, value } = await reader.read();
        if (end) break;
        n += value.length;
        if (n > NET_MAX) { ctl.abort(); throw new FsError(ST.INVALID); }
        parts.push(value);
      }
      const head = enc.encode(`HTTP ${r.status}\n${proxy ? u.href : r.url || u.href}\n${type}\n\n`);
      const out = new Uint8Array(head.length + n);
      out.set(head, 0);
      let at = head.length;
      for (const p of parts) { out.set(p, at); at += p.length; }
      return out;
    } catch (err) {
      if (err instanceof FsError) throw err;
      throw new FsError(NET_ERROR); // timeout or a broken connection
    } finally {
      clearTimeout(timer);
    }
  }

  /** Opens a web page in a new browser tab (user-initiated, e.g. "the original article"). */
  function openUrl(win, url) {
    const u = netSite(url);
    if (!u || !win.app.manifest.net) return;
    // With 'noopener' window.open always returns null, so a blocked pop-up could not be
    // told apart. Instead: an empty tab, cut from this page, then sent on (the page's
    // referrer policy is no-referrer, so the site does not learn where it came from).
    const go = () => {
      const w = window.open('about:blank', '_blank');
      if (!w) return false;
      try { w.opener = null; w.location.replace(u.href); } catch { try { w.close(); } catch {} return false; }
      return true;
    };
    // Blocked as a pop-up: one click on the notice opens it.
    if (!go()) toast(win, T('Megnyitás új lapon'), u.hostname, null, go);
  }

  // --- Audio (Z3c): one <audio> element per window, the browser decodes ---
  // The app sends commands (audio_cmd) with a path; the host opens the file
  // itself (the drive's File, or the vault's decrypted bytes), so the data never
  // passes through the worker. Event 13 reports back: a = kind (AEV), b and c
  // as listed there. Playing needs no permission beyond reading the file.
  const EV_AUDIO = 13;
  const AOP = { LOAD: 1, PLAY: 2, PAUSE: 3, STOP: 4, SEEK: 5, VOLUME: 6, META: 7 };
  /** LOADED b=duration ms · PLAYING · PAUSED · TIME b=position ms c=duration ms · ENDED · ERROR b=status · KEY b=AKEY (c=position ms for SEEK) */
  const AEV = { LOADED: 1, PLAYING: 2, PAUSED: 3, TIME: 4, ENDED: 5, ERROR: 6, KEY: 7 };
  const AKEY = { PLAY: 1, PAUSE: 2, NEXT: 3, PREVIOUS: 4, SEEK: 5 };
  /** The window whose sound the media keys control (the last one that played). */
  let audioOwner = null;

  /**
   * An event that the app must act on soon (e.g. "ended": start the next track).
   * A minimized window gets a frame only once a second, and a hidden tab gets
   * none at all (requestAnimationFrame stops), so it gets one right away.
   */
  function audioEvent(win, kind, b = 0, c = 0, wake = true) {
    if (!win.alive) return;
    sendEvent(win, EV_AUDIO, kind, b, c);
    if (wake && !win.inflight) send(win, { t: 'frame', time: performance.now(), hostMs: win.hostMs });
  }

  const ms = (sec) => (Number.isFinite(sec) ? Math.round(sec * 1000) : 0);

  function audioOf(win) {
    if (win.audio) return win.audio;
    const el = new Audio();
    el.preload = 'auto';
    const a = { el, url: null, gen: 0 };
    // Events of a track that was replaced meanwhile are dropped.
    const on = (name, fn) => el.addEventListener(name, () => { if (win.audio === a && a.url) fn(); });
    on('loadedmetadata', () => audioEvent(win, AEV.LOADED, ms(el.duration)));
    on('playing', () => { audioEvent(win, AEV.PLAYING); mediaState(win); });
    on('pause', () => { if (!el.ended) audioEvent(win, AEV.PAUSED); mediaState(win); });
    on('timeupdate', () => audioEvent(win, AEV.TIME, ms(el.currentTime), ms(el.duration), false));
    on('ended', () => { audioEvent(win, AEV.ENDED); mediaState(win); });
    // MEDIA_ERR_SRC_NOT_SUPPORTED (4) and DECODE (3): not a sound the browser can play.
    on('error', () => audioEvent(win, AEV.ERROR, el.error && el.error.code >= 3 ? ST.INVALID : ST.IO));
    win.audio = a;
    return a;
  }

  function audioUnload(a) {
    a.el.pause();
    a.el.removeAttribute('src');
    a.el.load();
    if (a.url) URL.revokeObjectURL(a.url);
    a.url = null;
  }

  /** Stops the sound and frees the file (on close, crash or STOP). */
  function audioRelease(win) {
    if (!win.audio) return;
    audioUnload(win.audio);
    win.audio = null;
    if (audioOwner === win) {
      audioOwner = null;
      if ('mediaSession' in navigator) {
        navigator.mediaSession.metadata = null;
        navigator.mediaSession.playbackState = 'none';
      }
    }
  }

  async function audioLoad(win, rawPath) {
    const p = sharedPath(rawPath);
    const a = audioOf(win);
    const gen = ++a.gen;
    try {
      if (p === null) throw new FsError(ST.INVALID);
      if (!canRead(win, p)) throw new FsError(ST.DENIED);
      if (isVault(p) && state.vaultExists && !state.vault) await unlockVault(win, true);
      if (isVault(p)) vaultTouched();
      const blob = await blobOf(p);
      if (gen !== a.gen || win.audio !== a) return; // another track was asked for meanwhile
      audioUnload(a);
      a.path = p;
      a.url = URL.createObjectURL(blob);
      a.el.src = a.url;
    } catch (err) {
      if (gen === a.gen) audioEvent(win, AEV.ERROR, statusOf(err));
    }
  }

  function audioCmd(win, op, num, text) {
    if (!win.alive) return;
    const a = audioOf(win);
    switch (op) {
      case AOP.LOAD: audioLoad(win, text); break;
      case AOP.PLAY:
        if (!a.url) break;
        audioOwner = win;
        a.el.play().catch((err) => {
          // A newer load or pause interrupts play(): not an error.
          if (err && err.name === 'AbortError') return;
          audioEvent(win, AEV.ERROR, err && err.name === 'NotAllowedError' ? ST.DENIED : ST.INVALID);
        });
        break;
      case AOP.PAUSE: a.el.pause(); break;
      case AOP.STOP: a.gen++; audioUnload(a); audioEvent(win, AEV.PAUSED); mediaState(win); break;
      case AOP.SEEK:
        if (a.url && Number.isFinite(num)) a.el.currentTime = Math.max(0, num);
        break;
      case AOP.VOLUME:
        if (Number.isFinite(num)) a.el.volume = Math.min(1, Math.max(0, num));
        break;
      case AOP.META: {
        const [title = '', artist = '', album = ''] = String(text).split('\n');
        a.meta = { title: title.slice(0, 300), artist: artist.slice(0, 300), album: album.slice(0, 300) };
        mediaState(win);
        break;
      }
      default: break;
    }
  }

  /** The browser's media controls (keys, the system's media panel) follow the owner window. */
  function mediaState(win) {
    if (!('mediaSession' in navigator) || audioOwner !== win || !win.audio) return;
    const a = win.audio;
    const ms_ = navigator.mediaSession;
    try {
      ms_.metadata = a.meta && window.MediaMetadata ? new MediaMetadata(a.meta) : null;
    } catch { /* an old browser */ }
    ms_.playbackState = !a.url ? 'none' : a.el.paused ? 'paused' : 'playing';
  }

  function wireMediaKeys() {
    if (!('mediaSession' in navigator)) return;
    const key = (k, c = 0) => () => { if (audioOwner && audioOwner.alive) audioEvent(audioOwner, AEV.KEY, k, c); };
    const set = (action, fn) => { try { navigator.mediaSession.setActionHandler(action, fn); } catch { /* not supported here */ } };
    set('play', key(AKEY.PLAY));
    set('pause', key(AKEY.PAUSE));
    set('nexttrack', key(AKEY.NEXT));
    set('previoustrack', key(AKEY.PREVIOUS));
    set('seekto', (d) => { if (audioOwner && audioOwner.alive) audioEvent(audioOwner, AEV.KEY, AKEY.SEEK, ms(d.seekTime)); });
  }
  wireMediaKeys();

  // --- Alarms (Z2a): notifications at a set time, even with the app closed --
  // system/alarms.json: { "<app id>": { "<alarm id>": { at: UTC ms, title, body } } }
  const ALARMS_MAX = 500;            // per app; the latest ones are dropped beyond this
  const ALARM_MISSED_MS = 24 * 3600_000; // missed while FluxOS was closed: shown if this recent
  const ALARM_TICK_MS = 2000;
  let alarmsTimer = null;
  let alarmsSaveTimer = null;

  /** "YYYY-MM-DDTHH:MM" local wall-clock time → UTC ms (the browser applies summer time), or null. */
  function localToUtc(when) {
    const m = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})$/.exec(when || '');
    if (!m) return null;
    const [y, mo, d, h, mi] = m.slice(1).map(Number);
    const t = new Date(y, mo - 1, d, h, mi);
    return t.getMonth() === mo - 1 && t.getDate() === d && h < 24 && mi < 60 ? t.getTime() : null;
  }

  function setAlarm(app, id, when, title, body) {
    const at = localToUtc(when);
    if (at === null || !id || id.length > 200 || !title) return;
    const mine = state.alarms[app.manifest.id] || (state.alarms[app.manifest.id] = {});
    mine[id] = { at, title: title.slice(0, 200), body: (body || '').slice(0, 500) };
    const ids = Object.keys(mine);
    if (ids.length > ALARMS_MAX) {
      ids.sort((a, b) => mine[a].at - mine[b].at).slice(ALARMS_MAX).forEach((x) => delete mine[x]);
    }
    saveAlarms();
  }

  /** Clears one alarm of the app, or all of them (id ""). */
  function clearAlarms(app, id) {
    const mine = state.alarms[app.manifest.id];
    if (!mine) return;
    if (id) delete mine[id];
    if (!id || Object.keys(mine).length === 0) delete state.alarms[app.manifest.id];
    saveAlarms();
  }

  function saveAlarms() {
    if (!state.fs || !state.fs.writable) return; // read-only folder: for this session only
    clearTimeout(alarmsSaveTimer);
    alarmsSaveTimer = setTimeout(async () => {
      try {
        await state.fs.writeFile('system/alarms.json', enc.encode(JSON.stringify(state.alarms, null, 1) + '\n'));
      } catch (e) {
        console.error('[fluxos] alarms.json write failed', e);
      }
    }, 300);
  }

  /** Opens (or brings forward) the app an alarm belongs to. */
  function openAlarmApp(app) {
    window.focus();
    launch(app);
  }

  /** A pseudo-window for toasts of an app that may not be running. */
  const appWin = (app) => state.windows.find((w) => w.app === app) || { app, proc: null };

  function fireAlarm(app, a) {
    toast(appWin(app), a.title, a.body, null, () => openAlarmApp(app));
    if (state.settings.notify_system && 'Notification' in window && Notification.permission === 'granted'
        && document.visibilityState !== 'visible') {
      try {
        const n = new Notification(`${appName(app.manifest)}: ${a.title}`, { body: a.body, tag: `${app.manifest.id}:${a.at}` });
        n.onclick = () => { n.close(); openAlarmApp(app); };
      } catch (e) {
        console.warn('[fluxos] system notification failed', e);
      }
    }
  }

  /** Shows the due alarms; with `missed`, the ones that passed while FluxOS was closed, in one summary per app. */
  function checkAlarms(missed = false) {
    const now = Date.now();
    let changed = false;
    for (const [appId, mine] of Object.entries(state.alarms)) {
      const app = state.apps.find((a) => a.manifest.id === appId && !a.error);
      if (!app) continue; // not installed (now): kept, in case it comes back
      const due = Object.entries(mine).filter(([, a]) => a.at <= now).sort((x, y) => x[1].at - y[1].at);
      if (due.length === 0) continue;
      for (const [id] of due) delete mine[id];
      if (Object.keys(mine).length === 0) delete state.alarms[appId];
      changed = true;
      if (missed) {
        const recent = due.filter(([, a]) => now - a.at <= ALARM_MISSED_MS).map(([, a]) => a);
        if (recent.length === 1) fireAlarm(app, recent[0]);
        else if (recent.length > 1) {
          const lines = recent.slice(0, 5).map((a) => `${a.title} — ${a.body}`);
          if (recent.length > 5) lines.push('…');
          toast(appWin(app), T('{0} elmulasztott emlékeztető', recent.length), lines.join('\n'), null, () => openAlarmApp(app));
        }
      } else {
        for (const [, a] of due) fireAlarm(app, a);
      }
    }
    if (changed) saveAlarms();
  }

  function startAlarms() {
    checkAlarms(true);
    clearInterval(alarmsTimer);
    alarmsTimer = setInterval(() => checkAlarms(false), ALARM_TICK_MS);
  }

  /** Asks the browser for system notifications; the setting stays on only if it allows them. */
  async function allowSystemNotifications() {
    if (!('Notification' in window)) {
      toast(appWin(state.apps.find((a) => a.manifest.id === 'settings') || state.apps[0]), T('Értesítések'),
        T('Ez a böngésző nem tud értesítést küldeni a gép értesítési sávjába.'));
      return false;
    }
    let perm = Notification.permission;
    if (perm === 'default') {
      try { perm = await Notification.requestPermission(); } catch { perm = 'denied'; }
    }
    if (perm !== 'granted') {
      toast(appWin(state.apps.find((a) => a.manifest.id === 'settings') || state.apps[0]), T('Értesítések'),
        T('A böngésző nem engedélyezte az értesítéseket. A böngésző webhelybeállításaiban engedélyezheted.'));
      return false;
    }
    return true;
  }

  // --- files:export: downloads, opening and printing in the browser ---------
  const SHOW_KEEP_MS = 10 * 60_000; // blob URLs live this long (the tab or print dialog has them by then)

  /** Hands bytes to the browser as a download (it saves them to the computer). */
  function download(name, blob) {
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = name;
    a.style.display = 'none';
    document.body.append(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), SHOW_KEEP_MS);
  }

  /** One file as it is; a folder or several items in a zip (folders with their contents). */
  function exportFiles(win, paths) {
    later(async () => {
      try {
        if (!paths.every((p) => canRead(win, p))) throw new FsError(ST.DENIED);
        // From any place: files/, the Downloads folder or the open vault (decrypted: the user asked).
        if (paths.some(isVault) && state.vaultExists && !state.vault) await unlockVault(win, true);
        const first = paths[0];
        const [fs0, fp0] = vol(first);
        const st = await fs0.stat(fp0);
        if (paths.length === 1 && st.kind === 'file') {
          download(baseName(first), new Blob([await fs0.readFile(fp0)]));
          return;
        }
        const entries = [];
        const walk = async (p, rel) => {
          const [fs, fp] = vol(p);
          if ((await fs.stat(fp)).kind === 'file') { entries.push([rel, await fs.readFile(fp)]); return; }
          for (const e of await fs.entries(fp)) await walk(`${p}/${e.name}`, `${rel}/${e.name}`);
        };
        for (const p of paths) await walk(p, baseName(p));
        const name = paths.length === 1 ? `${baseName(first)}.zip` : `FluxOS-${new Date().toISOString().slice(0, 10)}.zip`;
        download(name, await makeZip(entries));
      } catch (err) {
        console.warn(`[${win.app.manifest.id}] export failed`, err);
        toast(win, T('A letöltés nem sikerült'), T('{0}: {1}', paths[0], err.message || err));
      }
    });
  }

  const CRC_TABLE = (() => {
    const t = new Uint32Array(256);
    for (let n = 0; n < 256; n++) {
      let c = n;
      for (let k = 0; k < 8; k++) c = c & 1 ? 0xEDB88320 ^ (c >>> 1) : c >>> 1;
      t[n] = c >>> 0;
    }
    return t;
  })();
  function crc32(bytes) {
    let c = 0xFFFFFFFF;
    for (let i = 0; i < bytes.length; i++) c = CRC_TABLE[(c ^ bytes[i]) & 0xFF] ^ (c >>> 8);
    return (c ^ 0xFFFFFFFF) >>> 0;
  }

  /**
   * Writes a zip (stored, UTF-8 names) entry by entry into `sink(parts)`, so a large
   * backup never has to be in memory at once. Up to 4 GB and 65 535 entries (no ZIP64):
   * beyond that, add() throws an error named 'ZipLimit'.
   */
  class ZipWriter {
    constructor(sink) {
      this.sink = sink;
      this.central = [];
      this.offset = 0;
      const now = new Date();
      this.time = (now.getHours() << 11) | (now.getMinutes() << 5) | (now.getSeconds() >> 1);
      this.date = ((now.getFullYear() - 1980) << 9) | ((now.getMonth() + 1) << 5) | now.getDate();
    }

    async add(name, bytes) {
      const nameBytes = enc.encode(name);
      if (this.central.length >= 0xFFFF || this.offset + 30 + nameBytes.length + bytes.length > 0xFFFFFFFF) {
        const e = new Error('zip limit');
        e.name = 'ZipLimit';
        throw e;
      }
      const crc = crc32(bytes);
      const head = new DataView(new ArrayBuffer(30));
      head.setUint32(0, 0x04034b50, true);
      head.setUint16(4, 20, true);
      head.setUint16(6, 0x0800, true); // UTF-8 names
      head.setUint16(8, 0, true); // stored
      head.setUint16(10, this.time, true);
      head.setUint16(12, this.date, true);
      head.setUint32(14, crc, true);
      head.setUint32(18, bytes.length, true);
      head.setUint32(22, bytes.length, true);
      head.setUint16(26, nameBytes.length, true);
      await this.sink([head.buffer, nameBytes, bytes]);
      const c = new DataView(new ArrayBuffer(46));
      c.setUint32(0, 0x02014b50, true);
      c.setUint16(4, 20, true);
      c.setUint16(6, 20, true);
      c.setUint16(8, 0x0800, true);
      c.setUint16(10, 0, true);
      c.setUint16(12, this.time, true);
      c.setUint16(14, this.date, true);
      c.setUint32(16, crc, true);
      c.setUint32(20, bytes.length, true);
      c.setUint32(24, bytes.length, true);
      c.setUint16(28, nameBytes.length, true);
      c.setUint32(42, this.offset, true);
      this.central.push(c.buffer, nameBytes);
      this.offset += 30 + nameBytes.length + bytes.length;
    }

    async finish() {
      const count = this.central.length / 2;
      const size = this.central.reduce((n, b) => n + b.byteLength, 0);
      const end = new DataView(new ArrayBuffer(22));
      end.setUint32(0, 0x06054b50, true);
      end.setUint16(8, count, true);
      end.setUint16(10, count, true);
      end.setUint32(12, size, true);
      end.setUint32(16, this.offset, true);
      await this.sink([...this.central, end.buffer]);
    }
  }

  /** A zip of [name, bytes] pairs, as a Blob (in memory). */
  async function makeZip(entries) {
    const parts = [];
    const z = new ZipWriter(async (p) => { parts.push(...p); });
    for (const [name, bytes] of entries) await z.add(name, bytes);
    await z.finish();
    return new Blob(parts, { type: 'application/zip' });
  }

  /** Opens bytes in a new browser tab, or straight in the print dialog. */
  function showInBrowser(win, mime, bytes, print) {
    const type = mime === 'text/plain' ? 'text/plain;charset=utf-8' : mime;
    const url = URL.createObjectURL(new Blob([bytes], { type }));
    setTimeout(() => URL.revokeObjectURL(url), SHOW_KEEP_MS);
    if (print) {
      const frame = document.createElement('iframe');
      frame.className = 'print-frame';
      frame.src = url;
      frame.addEventListener('load', () => {
        try {
          frame.contentWindow.focus();
          frame.contentWindow.print();
        } catch (err) {
          console.warn('[fluxos] print failed, opening in a tab', err);
          openTab(win, url);
        }
      });
      document.body.append(frame);
      setTimeout(() => frame.remove(), SHOW_KEEP_MS);
      return;
    }
    openTab(win, url);
  }

  /** A new tab; when the browser blocks it, a notice with a link (clicking it is allowed). */
  function openTab(win, url) {
    if (window.open(url, '_blank')) return;
    toast(win, T('A böngésző letiltotta az új lapot'), T('Kattints ide a megnyitáshoz.'), url);
  }

  // --- Watchdog: a visible window that does not answer a frame request ------
  function showHang(win) {
    if (win.hangEl) return;
    const d = document.createElement('div');
    d.className = 'crash hang';
    const name = win.app.manifest.name || win.app.manifest.id;
    d.innerHTML = '<p></p><div class="hang-btns"><button class="wait"></button><button class="kill"></button></div>';
    d.querySelector('.wait').textContent = T('Várok');
    d.querySelector('.kill').textContent = T('Bezárás');
    d.querySelector('p').textContent = T('A(z) „{0}” nem válaszol.', name);
    d.querySelector('.wait').addEventListener('click', () => { hideHang(win); win.sentAt = performance.now(); });
    d.querySelector('.kill').addEventListener('click', () => closeWin(win, true));
    win.body.append(d);
    win.hangEl = d;
  }

  function hideHang(win) {
    if (win.hangEl) { win.hangEl.remove(); win.hangEl = null; }
  }

  /** A copy from an app; a secret one (a password) is wiped after a while (J1). */
  const CLIP_MS = Number(params.get('clip')) || 30_000;
  let clipToken = 0;
  let clipWipe = null;
  function copyClip(text, secret) {
    const token = ++clipToken;
    clipWipe = null;
    copyText(text);
    if (!secret) return;
    setTimeout(() => {
      if (clipToken !== token) return; // something else was copied from FluxOS since
      clipWipe = token;
      wipeClip();
    }, CLIP_MS);
  }
  /** The browser lets a page write the clipboard only while it has the focus: else on the next focus. */
  async function wipeClip() {
    if (clipWipe === null || clipWipe !== clipToken) return;
    try {
      await navigator.clipboard.writeText('');
      clipWipe = null;
    } catch { /* not focused now: tried again on focus */ }
  }
  window.addEventListener('focus', () => { wipeClip(); });

  async function copyText(text) {
    try { await navigator.clipboard.writeText(text); return; } catch { /* fall back */ }
    const ta = document.createElement('textarea');
    ta.value = text;
    ta.style.cssText = 'position:fixed;opacity:0';
    document.body.append(ta);
    ta.select();
    try { document.execCommand('copy'); } finally {
      ta.remove();
      state.focused?.canvas.focus();
    }
  }

  // ---------------------------------------------------------------------------
  // ABI v2: shared documents (files/), permissions, dialogs, open-with
  // ---------------------------------------------------------------------------
  const ST = { OK: 0, NOT_FOUND: -1, INVALID: -2, DENIED: -3, EXISTS: -4, IO: -5, CANCELLED: -6, READ_ONLY: -7, LOCKED: -8 };
  const OP = { READ: 1, WRITE: 2, LIST: 3, STAT: 4, MKDIR: 5, MOVE: 6, COPY: 7, TRASH: 8, EMPTY_TRASH: 9, IMPORT: 10,
    ATTACH_DOWNLOADS: 11, DETACH_DOWNLOADS: 12, BACKUP: 13, RESTORE: 14,
    VAULT_STATUS: 15, VAULT_CREATE: 16, VAULT_UNLOCK: 17, VAULT_LOCK: 18, VAULT_PASSWORD: 19, RANGE_READ: 20 };
  /** Most a RANGE_READ returns at once. */
  const RANGE_MAX = 16 * 1024 * 1024;
  const LEVELS = ['files:read', 'files:write', 'files:manage']; // index + 1 = level
  const PERM_SETTINGS = 'system:settings';
  const PERM_EXPORT = 'files:export';
  const PERM_BACKUP = 'system:backup';
  /** An app's own data inside the vault (J1): "@secret/…" paths, see vaultOwnPath. */
  const PERM_SECRET = 'vault:data';
  /** Network reads through the host, one site at a time with the user's consent (H1). */
  const PERM_NET = 'net:fetch';
  const SECRET = '@secret';
  /** The vault folder that holds the apps' own data; hidden from everyone else. */
  const APPS_DIR = '.apps';
  const EV_SETTINGS_CHANGED = 12;
  const TRASH_DIR = '.lomtar';
  const EV_FILES_DONE = 9;
  const EV_FILES_CHANGED = 10;
  const EV_DROP = 11;
  const DROP_KEEP_MS = 120_000;
  let nextDrop = 1;

  /** Runs `fn` after the current call returns: never re-enter wasm from an import. */
  const later = (fn) => { Promise.resolve().then(fn).catch((e) => console.error('[fluxos]', e)); };

  function permissionLevel(perms) {
    if (!Array.isArray(perms)) throw new Error(T('a permissions lista kell legyen'));
    let lvl = 0;
    for (const p of perms) {
      if (p === PERM_SETTINGS || p === PERM_EXPORT || p === PERM_BACKUP || p === PERM_SECRET || p === PERM_NET) continue;
      const i = LEVELS.indexOf(p);
      if (i < 0) throw new Error(T('ismeretlen engedély: {0}', p));
      lvl = Math.max(lvl, i + 1);
    }
    return lvl;
  }

  function handledExtensions(handles) {
    const out = new Set();
    for (const h of handles) for (const e of h.ext || []) out.add(String(e).toLowerCase().replace(/^\./, ''));
    return out;
  }

  const LEVEL_TEXT = ['', 'A(z) „{0}” app a dokumentumaid olvasását kéri a files/ mappában.',
    'A(z) „{0}” app a dokumentumaid olvasását és módosítását kéri a files/ mappában.',
    'A(z) „{0}” app a dokumentumaid kezelését (áthelyezést a lomtárba is) kéri a files/ mappában.'];

  /** Asks for missing permissions before launch; returns { level, settings, exportOk }. */
  async function resolvePermissions(app) {
    const level = await resolveLevel(app);
    const m = app.manifest;
    const settings = m.settings && await resolveExtra(m, PERM_SETTINGS,
      T('A(z) „{0}” app a FluxOS beállításainak (nyelv, felület mérete) módosítását kéri.', appName(m)));
    const exportOk = m.export && await resolveExtra(m, PERM_EXPORT,
      T('A(z) „{0}” app fájlokat szeretne kiadni a gépre: letöltésként, vagy megnyitva és nyomtatva a böngészőben.', appName(m)));
    const backupOk = m.backup && await resolveExtra(m, PERM_BACKUP,
      T('A(z) „{0}” app biztonsági mentést szeretne készíteni a teljes FluxOS-mappáról (dokumentumok és appadatok), és vissza is állíthatna egy mentést új mappába.', appName(m)));
    const secretOk = m.secret && await resolveExtra(m, PERM_SECRET,
      T('A(z) „{0}” app a széfben szeretné tárolni a saját adatait (például jelszavakat). Ezeket csak ez az app látja, és csak nyitott széf mellett.', appName(m)));
    return { level, settings: !!settings, exportOk: !!exportOk, backupOk: !!backupOk, secretOk: !!secretOk };
  }

  /** A permission beyond the files: level (asked once, remembered on "Engedélyezem"). */
  async function resolveExtra(m, perm, message) {
    const stored = state.grants.apps[m.id] || [];
    if (stored.includes(perm)) return true;
    const answer = await window.FluxDialogs.confirm({
      title: T('{0} — engedély', appName(m)),
      message,
      buttons: [
        { label: T('Nem'), value: 'no' },
        { label: T('Csak most'), value: 'once' },
        { label: T('Engedélyezem'), value: 'always', primary: true },
      ],
      cancelValue: 'no',
    });
    if (answer === 'always') {
      state.grants.apps[m.id] = [...new Set([...(state.grants.apps[m.id] || []), perm])];
      await saveGrants();
    }
    return answer !== 'no';
  }

  /** The files: level: asks if the app wants more than it was given. */
  async function resolveLevel(app) {
    const m = app.manifest;
    const stored = permissionLevel(state.grants.apps[m.id] || []);
    if (m.level <= stored) return m.level;
    const answer = await window.FluxDialogs.confirm({
      title: T('{0} — engedély', appName(m)),
      message: T(LEVEL_TEXT[m.level], appName(m)),
      buttons: [
        { label: T('Nem'), value: 'no' },
        { label: T('Csak most'), value: 'once' },
        { label: T('Engedélyezem'), value: 'always', primary: true },
      ],
      cancelValue: 'no',
    });
    if (answer === 'always') {
      const extra = (state.grants.apps[m.id] || []).filter((p) => !LEVELS.includes(p));
      state.grants.apps[m.id] = [LEVELS[m.level - 1], ...extra];
      await saveGrants();
      return m.level;
    }
    return answer === 'once' ? m.level : stored;
  }

  async function saveGrants() {
    if (!state.fs.writable) return;
    try {
      await state.fs.writeFile('system/grants.json', enc.encode(JSON.stringify(state.grants, null, 2) + '\n'));
    } catch (e) {
      console.error('[fluxos] grants.json write failed', e);
    }
  }

  // --- System settings (system/settings.json) --------------------------------
  /** The settings the host accepts (the worker checks the same). */
  function validSetting(key, value) {
    if (key === 'lang') return ['hu', 'en', 'de', 'fr'].includes(value);
    if (key === 'zoom') return typeof value === 'number' && value >= 0.75 && value <= 2;
    if (key === 'notify_system') return typeof value === 'boolean';
    if (key === 'vault_lock_minutes') return [5, 10, 30].includes(value);
    if (key === 'net_proxy') return value === '' || (typeof value === 'string' && value.length <= 300 && /^https:\/\/[^\s]+$/.test(value));
    if (key === 'net_sites') {
      // Only taking sites away: a site is added only by the user's answer to the host's own question.
      if (typeof value !== 'string' || value.length > 20000) return false;
      const now = parseSites(state.settings.net_sites);
      return Object.entries(parseSites(value)).every(([app, list]) => list.every((h) => (now[app] || []).includes(h)));
    }
    return false;
  }

  /** Stores a setting, tells every app (SETTINGS_CHANGED) and the host's own UI. */
  async function applySetting(key, value) {
    if (!validSetting(key, value)) return;
    if (key === 'notify_system' && value) value = await allowSystemNotifications();
    state.settings = { ...state.settings, [key]: value };
    const bytes = enc.encode(JSON.stringify(state.settings, null, 2) + '\n');
    state.system.set('settings.json', bytes);
    for (const w of state.windows) {
      if (w.alive) post(w, { t: 'settings_changed', bytes });
    }
    onSettingsChanged();
    if (!state.fs.writable) return; // read-only folder: for this session only
    try {
      await state.fs.writeFile('system/settings.json', bytes);
    } catch (e) {
      console.error('[fluxos] settings.json write failed', e);
    }
  }

  /** The host's own reaction to new settings (its UI language). */
  function onSettingsChanged() {
    if (window.FluxI18n) window.FluxI18n.setLang(state.settings.lang || 'hu');
  }

  /** Path in the shared space (relative to files/); '' (the root) only if allowed. */
  function sharedPath(p, allowRoot = false) {
    if (p === '' && allowRoot) return '';
    return safePath(p);
  }
  const inTrash = (p) => p === TRASH_DIR || p.startsWith(TRASH_DIR + '/');
  const full = (p) => (p ? `files/${p}` : 'files');
  /** The computer's Downloads folder, attached read-only (Z1b): "@downloads/…" paths. */
  const DOWNLOADS = '@downloads';
  const isDownloads = (p) => p === DOWNLOADS || p.startsWith(DOWNLOADS + '/');
  /** The encrypted vault (Z2c): "@vault/…" paths; see vault.js. */
  const VAULT = '@vault';
  const isVault = (p) => p === VAULT || p.startsWith(VAULT + '/');
  /** Names at the root that are places, not folders in files/. */
  const isPlace = (p) => isDownloads(p) || isVault(p);
  /** [backend, path in it] for a shared path: files/ on the drive, the attached Downloads folder, or the open vault. */
  function vol(p) {
    if (isVault(p)) {
      if (!state.vaultExists) throw new FsError(ST.NOT_FOUND);
      if (!state.vault) throw new FsError(ST.LOCKED);
      return [state.vault, p === VAULT ? '' : p.slice(VAULT.length + 1)];
    }
    if (!isDownloads(p)) return [state.fs, full(p)];
    if (!state.downloads) throw new FsError(ST.NOT_FOUND);
    return [state.downloads, p.slice(DOWNLOADS.length + 1)];
  }
  const baseName = (p) => p.slice(p.lastIndexOf('/') + 1);
  const extOf = (p) => { const n = baseName(p); const i = n.lastIndexOf('.'); return i > 0 ? n.slice(i + 1).toLowerCase() : ''; };

  // The vault: apps that manage files see all of it; the others only the files the user picked for them.
  function canRead(win, p) {
    if (isVault(p)) return win.level >= 3 || win.fileGrants.has(p);
    return (win.level >= 1 && (!inTrash(p) || win.level >= 3)) || win.fileGrants.has(p);
  }
  function canWrite(win, p) {
    if (isVault(p)) return win.level >= 3 || win.fileGrants.has(p);
    return (win.level >= 2 && (!inTrash(p) || win.level >= 3)) || win.fileGrants.has(p);
  }

  class FsError extends Error {
    constructor(status) { super(`status ${status}`); this.status = status; }
  }

  function statusOf(err) {
    if (err instanceof FsError) return err.status;
    if (err && err.name === 'VaultError') {
      return { locked: ST.LOCKED, 'too-big': ST.INVALID, wrong: ST.DENIED, exists: ST.EXISTS }[err.kind] ?? ST.IO;
    }
    switch (err && err.name) {
      case 'NotFoundError': return ST.NOT_FOUND;
      case 'TypeMismatchError': return ST.NOT_FOUND;
      case 'InvalidModificationError': return ST.EXISTS;
      case 'NoModificationAllowedError': return ST.READ_ONLY;
      default: return err && err.message === 'read-only' ? ST.READ_ONLY : ST.IO;
    }
  }

  async function exists(p) {
    try { const [fs, fp] = vol(p); await fs.stat(fp); return true; } catch { return false; }
  }

  /** A shared file as a Blob: the drive's own File where there is one, the decrypted bytes from the vault. */
  async function blobOf(p) {
    const [fs, fp] = vol(p);
    if (typeof fs.file === 'function') return fs.file(fp);
    if ((await fs.stat(fp)).kind !== 'file') throw new FsError(ST.NOT_FOUND);
    return new Blob([await fs.readFile(fp)]);
  }

  /** Copies a file or folder between any of the places (files/, Downloads, vault). */
  async function copyTree(from, to) {
    const [fs, fp] = vol(from);
    const [tfs, tp] = vol(to);
    const st = await fs.stat(fp);
    if (st.kind === 'file') {
      await tfs.writeFile(tp, await fs.readFile(fp));
      return;
    }
    await tfs.mkdir(tp);
    for (const e of await fs.entries(fp)) await copyTree(`${from}/${e.name}`, `${to}/${e.name}`);
  }

  function listing(entries) {
    entries.sort((a, b) => (a.kind === b.kind ? a.name.localeCompare(b.name, 'hu') : a.kind === 'directory' ? -1 : 1));
    return entries.map((e) => `${e.kind === 'directory' ? 'd' : 'f'}\t${e.size}\t${Math.round(e.mtime)}\t${e.name}\n`).join('');
  }

  /** Answers a request the app started (the id comes from the app's runtime). */
  function done(win, id, status, bytes = new Uint8Array(), grant = []) {
    if (win.alive) post(win, { t: 'done', id, status, bytes, grant });
  }

  /** The app's runtime mirrors this window's file grants (for open_with). */
  function syncGrants(win) {
    if (win.alive) post(win, { t: 'grants', list: [...win.fileGrants] });
  }

  /** Runs an async files/ operation for the app. */
  function filesRequest(win, id, op, rawA, b) {
    const finish = (status, bytes = new Uint8Array()) => done(win, id, status, bytes);
    later(async () => {
      try {
        finish(ST.OK, await runOp(win, op, rawA, b));
      } catch (err) {
        if (!(err instanceof FsError)) console.warn(`[${win.app.manifest.id}] files op ${op} failed`, err);
        finish(statusOf(err));
      }
    });
  }

  async function runOp(win, op, rawA, b) {
    if (op === OP.EMPTY_TRASH) return emptyTrash(win);
    if (op === OP.IMPORT) return importDrop(win, rawA, b);
    if (op === OP.ATTACH_DOWNLOADS) return attachDownloads(win);
    if (op === OP.DETACH_DOWNLOADS) return detachDownloads(win);
    if (op === OP.BACKUP) return createBackup(win);
    if (op === OP.RESTORE) return restoreBackup(win);
    if (op >= OP.VAULT_STATUS && op <= OP.VAULT_PASSWORD) return vaultOp(win, op);
    // "@secret/…": the app's own folder in the vault. Only that app reaches it, and
    // nothing else reaches it (Files included): see the APPS_DIR checks below.
    const isSecret = (p) => p === SECRET || p.startsWith(SECRET + '/');
    let own = false;
    let ownRoot = false;
    if (isSecret(rawA)) {
      if (!win.secret) throw new FsError(ST.DENIED);
      if (![OP.READ, OP.RANGE_READ, OP.WRITE, OP.LIST, OP.STAT, OP.MKDIR, OP.MOVE, OP.COPY, OP.TRASH].includes(op)) throw new FsError(ST.INVALID);
      const rest = rawA === SECRET ? '' : rawA.slice(SECRET.length + 1);
      if (rest && safePath(rest) === null) throw new FsError(ST.INVALID);
      rawA = `${VAULT}/${APPS_DIR}/${win.app.manifest.id}${rest ? '/' + rest : ''}`;
      own = true;
      ownRoot = !rest;
      if (op === OP.MOVE || op === OP.COPY) {
        const t = dec.decode(b);
        if (!isSecret(t) || t === SECRET || safePath(t.slice(SECRET.length + 1)) === null) throw new FsError(ST.INVALID);
        b = enc.encode(`${VAULT}/${APPS_DIR}/${win.app.manifest.id}/${t.slice(SECRET.length + 1)}`);
      }
    } else if ((op === OP.MOVE || op === OP.COPY) && isSecret(dec.decode(b))) {
      throw new FsError(ST.INVALID);
    }
    const a = sharedPath(rawA, op === OP.LIST);
    if (a === null) throw new FsError(ST.INVALID);
    const appsArea = (p) => p !== null && (p === `${VAULT}/${APPS_DIR}` || p.startsWith(`${VAULT}/${APPS_DIR}/`));
    const mutating = [OP.WRITE, OP.MKDIR, OP.MOVE, OP.COPY, OP.TRASH].includes(op);
    const need = (ok) => { if (!ok) throw new FsError(ST.DENIED); };
    let to = null;
    if (op === OP.MOVE || op === OP.COPY) {
      to = sharedPath(dec.decode(b));
      if (to === null) throw new FsError(ST.INVALID);
    }

    // The apps' vault area: only through "@secret/", never by its real path.
    if (!own && (appsArea(a) || appsArea(to))) throw new FsError(ST.DENIED);
    if (own) {
      // Its own folder: everything allowed there (the vault is opened on access as usual).
    } else switch (op) {
      case OP.READ: need(canRead(win, a)); break;
      case OP.RANGE_READ: need(canRead(win, a)); break;
      case OP.STAT: need(canRead(win, a)); break;
      case OP.LIST: need(win.level >= 1 && (!inTrash(a) || win.level >= 3) && (!isVault(a) || win.level >= 3)); break;
      case OP.WRITE: need(canWrite(win, a)); break;
      case OP.MKDIR: need(win.level >= 2 && !inTrash(a) && (!isVault(a) || win.level >= 3)); break;
      case OP.MOVE:
      case OP.COPY: need(win.level >= 2 && ((!inTrash(a) && !inTrash(to)) || win.level >= 3) && ((!isVault(a) && !isVault(to)) || win.level >= 3)); break;
      case OP.TRASH: need(win.level >= 3 && !inTrash(a)); break;
      default: throw new FsError(ST.INVALID);
    }
    if (mutating && !state.fs.writable) throw new FsError(ST.READ_ONLY);
    // The Downloads folder is read-only: things can be copied out of it, nothing else.
    if (mutating && ((op !== OP.COPY && isDownloads(a)) || (to !== null && isDownloads(to)))) throw new FsError(ST.READ_ONLY);
    if (op === OP.COPY && a === DOWNLOADS) throw new FsError(ST.INVALID);
    if ((a === VAULT && op !== OP.LIST && op !== OP.STAT) || to === VAULT) throw new FsError(ST.INVALID);
    // A closed vault: the user may open it now (the app waits); otherwise LOCKED.
    if ((isVault(a) || (to !== null && isVault(to))) && state.vaultExists && !state.vault) await unlockVault(win, true);
    if (isVault(a) || (to !== null && isVault(to))) vaultTouched();

    let out = new Uint8Array();
    switch (op) {
      case OP.READ: {
        const [fs, fp] = vol(a);
        out = await fs.readFile(fp);
        break;
      }
      case OP.RANGE_READ: {
        // b: "<offset>:<length>"; a negative offset counts from the end (e.g. "-128:128" for an ID3v1 tag).
        const m = /^(-?\d{1,15}):(\d{1,9})$/.exec(dec.decode(b));
        if (!m || Number(m[2]) > RANGE_MAX) throw new FsError(ST.INVALID);
        const blob = await blobOf(a);
        const off = Number(m[1]);
        const start = off < 0 ? Math.max(0, blob.size + off) : Math.min(off, blob.size);
        out = new Uint8Array(await blob.slice(start, Math.min(blob.size, start + Number(m[2]))).arrayBuffer());
        break;
      }
      case OP.STAT: {
        const [fs, fp] = vol(a);
        const st = await fs.stat(fp);
        out = enc.encode(listing([{ name: baseName(a), ...st }]));
        break;
      }
      case OP.LIST: {
        let entries;
        try {
          const [fs, fp] = vol(a);
          entries = await fs.entries(fp);
        } catch (e) {
          // files/ (or an app's vault folder) does not exist yet: an empty root.
          if ((a && !(ownRoot && state.vaultExists)) || statusOf(e) !== ST.NOT_FOUND) throw e;
          entries = [];
        }
        if (!a && win.level < 3) entries = entries.filter((e) => e.name !== TRASH_DIR);
        if (a === VAULT) entries = entries.filter((e) => e.name !== APPS_DIR);
        out = enc.encode(listing(entries));
        break;
      }
      case OP.WRITE: {
        const [fs, fp] = vol(a);
        if (await exists(a) && (await fs.stat(fp)).kind === 'directory') throw new FsError(ST.EXISTS);
        await fs.writeFile(fp, b);
        break;
      }
      case OP.MKDIR: {
        if (await exists(a)) throw new FsError(ST.EXISTS);
        const [fs, fp] = vol(a);
        await fs.mkdir(fp);
        break;
      }
      case OP.MOVE:
      case OP.COPY:
        if (!(await exists(a))) throw new FsError(ST.NOT_FOUND);
        if (await exists(to)) throw new FsError(ST.EXISTS);
        if (to === a || to.startsWith(a + '/')) throw new FsError(ST.INVALID);
        await copyTree(a, to);
        if (op === OP.MOVE) {
          const [fs, fp] = vol(a);
          await fs.remove(fp);
          if (win.fileGrants.delete(a)) { win.fileGrants.add(to); syncGrants(win); }
        }
        break;
      case OP.TRASH: {
        if (!(await exists(a))) throw new FsError(ST.NOT_FOUND);
        if (isVault(a)) {
          // The vault has no bin (a copy there would not be encrypted): removed for good.
          await state.vault.remove(a.slice(VAULT.length + 1));
          win.fileGrants.delete(a);
          break;
        }
        const dest = `${TRASH_DIR}/${Date.now()}-${baseName(a)}`;
        await copyTree(a, dest);
        await state.fs.remove(full(a));
        out = enc.encode(dest);
        break;
      }
    }
    if (mutating) notifyFilesChanged();
    return out;
  }

  /** Asks the user to attach the computer's Downloads folder (read-only); answers with its name. */
  async function attachDownloads(win) {
    if (win.level < 1) throw new FsError(ST.DENIED);
    if (!('showDirectoryPicker' in window)) throw new FsError(ST.IO);
    const saved = state.downloadsSaved;
    const answer = await window.FluxDialogs.confirm({
      title: T('Letöltések mappa'),
      message: saved
        ? T('A FluxOS újra hozzáférést kér a(z) „{0}” mappához. Csak olvassa, nem módosít benne semmit.', saved.name)
        : T('A böngésző mappaválasztója nyílik meg: válaszd a gép Letöltések mappáját. A FluxOS csak olvassa, nem módosít benne semmit.'),
      buttons: [
        { label: T('Mégse'), value: 'no' },
        ...(saved ? [{ label: T('Másik mappa…'), value: 'pick' }] : []),
        { label: saved ? T('Engedélyezem') : T('Kiválasztás…'), value: saved ? 'again' : 'pick', primary: true },
      ],
      cancelValue: 'no',
    });
    if (answer === 'no') throw new FsError(ST.CANCELLED);
    let handle = null;
    try {
      if (answer === 'again' && (await saved.requestPermission({ mode: 'read' })) === 'granted') handle = saved;
      if (!handle) handle = await window.showDirectoryPicker({ id: 'fluxos-downloads', startIn: 'downloads', mode: 'read' });
    } catch (e) {
      if (e && e.name === 'AbortError') throw new FsError(ST.CANCELLED);
      throw e;
    }
    useDownloads(handle);
    await idb.set('downloads', handle).catch(() => {});
    notifyFilesChanged();
    return enc.encode(handle.name);
  }

  async function detachDownloads(win) {
    if (win.level < 1) throw new FsError(ST.DENIED);
    state.downloads = null;
    state.downloadsSaved = null;
    await idb.set('downloads', null).catch(() => {});
    notifyFilesChanged();
    return new Uint8Array();
  }

  function useDownloads(handle) {
    const fs = new HandleFS(handle);
    fs.writable = false;
    state.downloads = fs;
    state.downloadsSaved = null;
  }

  /** At start: the remembered Downloads folder, if the browser still allows reading it. */
  async function restoreDownloads() {
    try {
      const h = await idb.get('downloads');
      if (!h || !h.queryPermission) return;
      if ((await h.queryPermission({ mode: 'read' })) === 'granted') useDownloads(h);
      else state.downloadsSaved = h;
    } catch (e) {
      console.warn('[fluxos] Downloads folder not restored', e);
    }
  }

  // --- The encrypted vault (Z2c): create, open, close, change the password ----
  // The password is only ever typed into the host's own dialogs; apps never see it.
  const VAULT_MIN_PASSWORD = 10;
  const VAULT_LOCK_MINUTES = [5, 10, 30];
  let vaultTimer = null;
  let vaultLastUse = 0;
  let vaultFailures = 0;
  let vaultLockMs = null; // tests may shorten the auto-lock

  function vaultLockAfterMs() {
    if (vaultLockMs !== null) return vaultLockMs;
    const m = state.settings.vault_lock_minutes;
    return (VAULT_LOCK_MINUTES.includes(m) ? m : 10) * 60000;
  }

  /** Any use of the vault, or input in FluxOS, keeps it open a while longer. */
  function vaultTouched() {
    vaultLastUse = Date.now();
  }

  function lockVault() {
    if (state.vault) state.vault.lock();
    const was = !!state.vault;
    state.vault = null;
    clearInterval(vaultTimer);
    vaultTimer = null;
    $('vault-lock').hidden = true;
    // Sound from the vault stops: its decrypted bytes do not outlive the lock.
    for (const w of state.windows) {
      if (w.audio && w.audio.url && isVault(w.audio.path || '')) {
        w.audio.gen++;
        audioUnload(w.audio);
        audioEvent(w, AEV.ERROR, ST.LOCKED);
      }
    }
    // Files picked from the vault stay granted, but cannot be read until it is opened again.
    if (was) notifyFilesChanged();
    return was;
  }

  function useVault(v) {
    state.vault = v;
    $('vault-lock').hidden = false;
    state.vaultExists = true;
    vaultFailures = 0;
    vaultTouched();
    clearInterval(vaultTimer);
    vaultTimer = setInterval(() => {
      if (state.vault && Date.now() - vaultLastUse >= vaultLockAfterMs()) lockVault();
    }, 1000);
    notifyFilesChanged();
  }

  $('vault-lock').addEventListener('click', () => lockVault());
  for (const ev of ['pointerdown', 'keydown']) window.addEventListener(ev, () => { if (state.vault) vaultTouched(); }, true);

  /** The problem with a new password, or null. */
  function passwordProblem(pw, again) {
    if ([...pw].length < VAULT_MIN_PASSWORD) return T('A jelszó legalább {0} karakter legyen.', VAULT_MIN_PASSWORD);
    if (pw !== again) return T('A két jelszó nem egyezik.');
    return null;
  }

  /** After 5 wrong tries, waits longer and longer (2, 4, 8 … at most 60 seconds). */
  async function vaultBackoff() {
    if (vaultFailures < 5) return;
    await new Promise((r) => setTimeout(r, Math.min(60000, 1000 * 2 ** (vaultFailures - 4))));
  }

  /**
   * Asks for the password (or the recovery code). `onAccess`: an app is reading or
   * writing a vault file. Throws LOCKED if the user does not open it.
   */
  async function unlockVault(win, onAccess = false) {
    if (state.vault) return;
    if (!state.vaultExists) throw new FsError(ST.NOT_FOUND);
    const who = appName(win.app.manifest);
    for (;;) {
      const r = await window.FluxDialogs.form({
        title: T('Széf'),
        message: onAccess ? T('A(z) „{0}” app a széfben lévő fájlt szeretné használni. Add meg a széf jelszavát.', who)
          : T('Add meg a széf jelszavát.'),
        fields: [{ name: 'pw', label: T('Jelszó'), type: 'password', autocomplete: 'current-password' }],
        buttons: [
          { label: T('Mégse'), value: 'no' },
          { label: T('Elfelejtett jelszó…'), value: 'forgot' },
          { label: T('Kinyitás'), value: 'go', primary: true, check: true, busyText: T('Ellenőrzés…') },
        ],
        cancelValue: 'no',
        validate: async (_v, vals) => {
          await vaultBackoff();
          try {
            useVault(await window.FluxVault.Vault.unlock(state.fs, vals.pw));
            return null;
          } catch (e) {
            if (e.name === 'VaultError' && e.kind === 'wrong') {
              vaultFailures += 1;
              return vaultFailures >= 5 ? T('Hibás jelszó. Túl sok próbálkozás: a következő előtt várni kell.') : T('Hibás jelszó.');
            }
            return T('A széf nem olvasható: sérült vagy megváltozott.');
          }
        },
      });
      if (r.value === 'go') return;
      if (r.value === 'forgot') {
        if (await recoverVault()) return;
        continue;
      }
      throw new FsError(onAccess ? ST.LOCKED : ST.CANCELLED);
    }
  }

  /** The recovery code opens the vault and sets a new password; false if the user goes back. */
  async function recoverVault() {
    const r = await window.FluxDialogs.form({
      title: T('Elfelejtett jelszó'),
      message: T('Add meg a széf létrehozásakor kapott helyreállítási kódot, és válassz új jelszót.'),
      fields: [
        { name: 'code', label: T('Helyreállítási kód') },
        { name: 'pw', label: T('Új jelszó'), type: 'password', strength: true, autocomplete: 'new-password' },
        { name: 'pw2', label: T('Új jelszó még egyszer'), type: 'password', autocomplete: 'new-password' },
      ],
      buttons: [
        { label: T('Vissza'), value: 'back' },
        { label: T('Kinyitás'), value: 'go', primary: true, check: true, busyText: T('Ellenőrzés…') },
      ],
      cancelValue: 'back',
      validate: async (_v, vals) => {
        const problem = passwordProblem(vals.pw, vals.pw2);
        if (problem) return problem;
        if (!window.FluxVault.codeBytes(vals.code)) return T('Ez nem helyreállítási kód (24 karakter, például ABCD-EFGH-…).');
        await vaultBackoff();
        try {
          useVault(await window.FluxVault.Vault.recover(state.fs, vals.code, vals.pw));
          return null;
        } catch (e) {
          if (e.name === 'VaultError' && e.kind === 'wrong') {
            vaultFailures += 1;
            return T('Ez a kód nem nyitja ezt a széfet.');
          }
          return T('A széf nem olvasható: sérült vagy megváltozott.');
        }
      },
    });
    return r.value === 'go';
  }

  async function createVault(win) {
    if (state.vaultExists) throw new FsError(ST.EXISTS);
    if (!state.fs.writable) throw new FsError(ST.READ_ONLY);
    let made = null;
    const r = await window.FluxDialogs.form({
      title: T('Széf létrehozása'),
      message: T('A széfben lévő fájlokat (a nevüket is) titkosítva tárolja a FluxOS; csak a jelszóval vagy a helyreállítási kóddal lehet kinyitni. Ha mindkettő elvész, a tartalma végleg elvész.'),
      fields: [
        { name: 'pw', label: T('Jelszó (legalább {0} karakter; jól megjegyezhető mondat a legjobb)', VAULT_MIN_PASSWORD), type: 'password', strength: true, autocomplete: 'new-password' },
        { name: 'pw2', label: T('Jelszó még egyszer'), type: 'password', autocomplete: 'new-password' },
      ],
      buttons: [
        { label: T('Mégse'), value: 'no' },
        { label: T('Létrehozás'), value: 'go', primary: true, check: true, busyText: T('Létrehozás…') },
      ],
      cancelValue: 'no',
      validate: async (_v, vals) => {
        const problem = passwordProblem(vals.pw, vals.pw2);
        if (problem) return problem;
        made = await window.FluxVault.Vault.create(state.fs, vals.pw);
        return null;
      },
    });
    if (r.value !== 'go' || !made) throw new FsError(ST.CANCELLED);
    useVault(made.vault);
    await window.FluxDialogs.showCode({
      title: T('Helyreállítási kód'),
      message: T('Ha elfelejted a jelszót, ezzel a kóddal nyithatod ki a széfet. Írd le vagy nyomtasd ki, és tartsd a pendrive-tól külön helyen. A FluxOS többé nem mutatja meg.'),
      code: made.code,
      printLabel: T('Nyomtatás…'),
      checkLabel: T('Leírtam vagy kinyomtattam a kódot'),
      doneLabel: T('Kész'),
      printTitle: T('FluxOS széf – helyreállítási kód'),
    });
    return new Uint8Array();
  }

  async function changeVaultPassword(win) {
    if (!state.vaultExists) throw new FsError(ST.NOT_FOUND);
    if (!state.fs.writable) throw new FsError(ST.READ_ONLY);
    const r = await window.FluxDialogs.form({
      title: T('A széf jelszavának módosítása'),
      message: T('A fájlokat nem kell újra titkosítani, csak a kulcsukat zárja az új jelszó. A helyreállítási kód ugyanaz marad.'),
      fields: [
        { name: 'old', label: T('Jelenlegi jelszó'), type: 'password', autocomplete: 'current-password' },
        { name: 'pw', label: T('Új jelszó'), type: 'password', strength: true, autocomplete: 'new-password' },
        { name: 'pw2', label: T('Új jelszó még egyszer'), type: 'password', autocomplete: 'new-password' },
      ],
      buttons: [
        { label: T('Mégse'), value: 'no' },
        { label: T('Módosítás'), value: 'go', primary: true, check: true, busyText: T('Ellenőrzés…') },
      ],
      cancelValue: 'no',
      validate: async (_v, vals) => {
        const problem = passwordProblem(vals.pw, vals.pw2);
        if (problem) return problem;
        await vaultBackoff();
        try {
          const v = state.vault || await window.FluxVault.Vault.unlock(state.fs, vals.old);
          await v.changePassword(vals.old, vals.pw);
          if (!state.vault) useVault(v);
          return null;
        } catch (e) {
          if (e.name === 'VaultError' && e.kind === 'wrong') {
            vaultFailures += 1;
            return T('Hibás jelszó.');
          }
          return T('A széf nem olvasható: sérült vagy megváltozott.');
        }
      },
    });
    if (r.value !== 'go') throw new FsError(ST.CANCELLED);
    return new Uint8Array();
  }

  /** VAULT_* requests: only for apps that manage files (the Files app). */
  async function vaultOp(win, op) {
    // Apps with their own vault data (J2) may ask whether it is open, open it and lock it;
    // making a vault and changing its password stay with Files.
    const own = win.secret && [OP.VAULT_STATUS, OP.VAULT_UNLOCK, OP.VAULT_LOCK].includes(op);
    if (win.level < 3 && !own) throw new FsError(ST.DENIED);
    switch (op) {
      case OP.VAULT_STATUS:
        return enc.encode(!state.vaultExists ? 'none' : state.vault ? 'unlocked' : 'locked');
      case OP.VAULT_CREATE: return createVault(win);
      case OP.VAULT_UNLOCK:
        await unlockVault(win, false);
        return new Uint8Array();
      case OP.VAULT_LOCK:
        lockVault();
        return new Uint8Array();
      case OP.VAULT_PASSWORD: return changeVaultPassword(win);
      default: throw new FsError(ST.INVALID);
    }
  }

  // --- Backup and restore (system:backup, Z1c) --------------------------------
  const BACKUP_INFO = 'FluxOS-backup.txt';

  /** Every file under a drive folder, as paths from the drive's root (`skip` leaves out a top folder). */
  async function driveFiles(root, skip = null) {
    const out = [];
    const walk = async (dir) => {
      for (const e of await state.fs.list(dir).catch(() => [])) {
        const p = `${dir}/${e.name}`;
        if (skip && p === `${root}/${skip}`) continue;
        if (e.kind === 'directory') await walk(p);
        else out.push(p);
      }
    };
    await walk(root);
    return out;
  }

  /** Asks where to save, then streams files/ (without the bin) and data/ into a zip there. */
  async function createBackup(win) {
    if (!win.backup) throw new FsError(ST.DENIED);
    const day = new Date().toISOString().slice(0, 10);
    const name = `FluxOS-${T('mentés')}-${day}.zip`;
    const answer = await window.FluxDialogs.confirm({
      title: T('Biztonsági mentés'),
      message: T('A FluxOS a dokumentumaidat és az appok adatait egy zip-fájlba menti a gépre (a lomtár nélkül). A következő ablakban válaszd ki, hová kerüljön.'),
      buttons: [{ label: T('Mégse'), value: 'no' }, { label: T('Mentés helye…'), value: 'go', primary: true }],
      cancelValue: 'no',
    });
    if (answer !== 'go') throw new FsError(ST.CANCELLED);
    let sink, close, savedAs = name;
    const parts = [];
    if ('showSaveFilePicker' in window) {
      let handle;
      try {
        handle = await window.showSaveFilePicker({ suggestedName: name, types: [{ description: 'ZIP', accept: { 'application/zip': ['.zip'] } }] });
      } catch (e) {
        if (e && e.name === 'AbortError') throw new FsError(ST.CANCELLED);
        throw e;
      }
      const w = await handle.createWritable();
      savedAs = handle.name;
      sink = async (p) => { for (const x of p) await w.write(x); };
      close = async (ok) => { if (ok) await w.close(); else await w.abort(); };
    } else {
      sink = async (p) => { parts.push(...p); };
      close = async (ok) => { if (ok) download(name, new Blob(parts, { type: 'application/zip' })); };
    }
    const z = new ZipWriter(sink);
    let count = 0;
    let bytes = 0;
    try {
      await z.add(BACKUP_INFO, enc.encode(`FluxOS backup
date: ${new Date().toISOString()}
folder: ${state.fs.name || ''}
`));
      // The vault goes in as it is on the drive: encrypted.
      const paths = [...await driveFiles('files', TRASH_DIR), ...await driveFiles('data'), ...await driveFiles('vault')];
      for (const p of paths) {
        const b = await state.fs.readFile(p);
        await z.add(p, b);
        count += 1;
        bytes += b.length;
      }
      await z.finish();
      await close(true);
    } catch (e) {
      await close(false).catch(() => {});
      if (e && e.name === 'ZipLimit') {
        toast(win, T('A mentés nem sikerült'), T('A mentés legfeljebb 4 GB és 65 535 fájl lehet.'));
        throw new FsError(ST.IO);
      }
      throw e;
    }
    return enc.encode(`${savedAs}\n${count}\n${bytes}`);
  }

  /** The user picks a zip file: the browser's file picker, or a file input where that is missing. */
  async function pickZip() {
    if ('showOpenFilePicker' in window) {
      try {
        const [h] = await window.showOpenFilePicker({ types: [{ description: 'ZIP', accept: { 'application/zip': ['.zip'] } }] });
        return await h.getFile();
      } catch (e) {
        if (e && e.name === 'AbortError') return null;
        throw e;
      }
    }
    return new Promise((resolve) => {
      const input = document.createElement('input');
      input.type = 'file';
      input.accept = '.zip,application/zip';
      input.addEventListener('change', () => resolve(input.files[0] || null));
      input.addEventListener('cancel', () => resolve(null));
      input.click();
    });
  }

  /** The entries of a zip file (read from its central directory, without loading the whole file). */
  async function zipEntries(file) {
    const tailStart = Math.max(0, file.size - 65557);
    const tail = new DataView(await file.slice(tailStart).arrayBuffer());
    let eocd = -1;
    for (let i = tail.byteLength - 22; i >= 0; i--) if (tail.getUint32(i, true) === 0x06054b50) { eocd = i; break; }
    if (eocd < 0) throw new FsError(ST.INVALID);
    const count = tail.getUint16(eocd + 10, true);
    const cdSize = tail.getUint32(eocd + 12, true);
    const cdOffset = tail.getUint32(eocd + 16, true);
    if (cdOffset === 0xFFFFFFFF || count === 0xFFFF) throw new FsError(ST.INVALID); // ZIP64
    const cd = new DataView(await file.slice(cdOffset, cdOffset + cdSize).arrayBuffer());
    const out = [];
    let i = 0;
    for (let k = 0; k < count && i + 46 <= cd.byteLength; k++) {
      if (cd.getUint32(i, true) !== 0x02014b50) throw new FsError(ST.INVALID);
      const method = cd.getUint16(i + 10, true);
      const csize = cd.getUint32(i + 20, true);
      const n = cd.getUint16(i + 28, true);
      const extra = cd.getUint16(i + 30, true);
      const comment = cd.getUint16(i + 32, true);
      const offset = cd.getUint32(i + 42, true);
      const name = dec.decode(new Uint8Array(cd.buffer, cd.byteOffset + i + 46, n));
      out.push({ name, method, csize, offset });
      i += 46 + n + extra + comment;
    }
    return out;
  }

  /** One entry's bytes (stored or deflated); null for other compression methods. */
  async function zipEntryBytes(file, e) {
    const h = new DataView(await file.slice(e.offset, e.offset + 30).arrayBuffer());
    if (h.getUint32(0, true) !== 0x04034b50) throw new FsError(ST.INVALID);
    const start = e.offset + 30 + h.getUint16(26, true) + h.getUint16(28, true);
    const data = file.slice(start, start + e.csize);
    if (e.method === 0) return new Uint8Array(await data.arrayBuffer());
    if (e.method === 8 && 'DecompressionStream' in window) {
      return new Uint8Array(await new Response(data.stream().pipeThrough(new DecompressionStream('deflate-raw'))).arrayBuffer());
    }
    return null;
  }

  /**
   * Restores a backup without overwriting anything: its documents go into a new folder
   * ("Visszaállítás <date>"); an app's data only where that app has none yet and is not
   * running. Answers "folder\nfiles\nrestored apps\nskipped apps" (apps comma-separated).
   */
  async function restoreBackup(win) {
    if (!win.backup) throw new FsError(ST.DENIED);
    if (!state.fs.writable) throw new FsError(ST.READ_ONLY);
    const day = new Date().toISOString().slice(0, 10);
    const taken = new Set((await state.fs.list('files')).map((e) => e.name));
    let folder = T('Visszaállítás {0}', day);
    for (let k = 2; taken.has(folder); k++) folder = `${T('Visszaállítás {0}', day)} (${k})`;
    const answer = await window.FluxDialogs.confirm({
      title: T('Visszaállítás mentésből'),
      message: T('Válaszd ki a mentés zip-fájlját. A FluxOS semmit sem ír felül: a dokumentumok egy új, „{0}” nevű mappába kerülnek, az appok adatai pedig csak azoknál az appoknál töltődnek vissza, amelyeknek még nincsenek adataik.', folder),
      buttons: [{ label: T('Mégse'), value: 'no' }, { label: T('Fájl kiválasztása…'), value: 'go', primary: true }],
      cancelValue: 'no',
    });
    if (answer !== 'go') throw new FsError(ST.CANCELLED);
    const file = await pickZip();
    if (!file) throw new FsError(ST.CANCELLED);
    const entries = (await zipEntries(file)).filter((e) => !e.name.endsWith('/'));
    const ok = (p) => p.split('/').every((x) => x !== '' && x !== '.' && x !== '..') && !p.includes('\\');
    const docs = entries.filter((e) => e.name.startsWith('files/') && ok(e.name));
    const data = entries.filter((e) => /^data\/[a-z0-9][a-z0-9_-]*\//.test(e.name) && ok(e.name));
    const vaultFiles = entries.filter((e) => e.name.startsWith('vault/') && ok(e.name));
    if (!docs.length && !data.length && !vaultFiles.length) {
      toast(win, T('A visszaállítás nem sikerült'), T('Ez nem FluxOS-mentés: nincs benne files/ vagy data/ mappa.'));
      throw new FsError(ST.INVALID);
    }
    let files = 0;
    for (const e of docs) {
      const b = await zipEntryBytes(file, e);
      if (!b) continue;
      await state.fs.writeFile(`files/${folder}/${e.name.slice('files/'.length)}`, b);
      files += 1;
    }
    const apps = [...new Set(data.map((e) => e.name.split('/')[1]))];
    const restored = [];
    const skipped = [];
    for (const app of apps) {
      const running = state.windows.some((w) => w.app.manifest.id === app);
      const existing = await state.fs.list(`data/${app}`).catch(() => []);
      if (running || existing.length) { skipped.push(app); continue; }
      for (const e of data.filter((x) => x.name.split('/')[1] === app)) {
        const b = await zipEntryBytes(file, e);
        if (b) await state.fs.writeFile(e.name, b);
      }
      restored.push(app);
    }
    // The vault only onto a drive that has none (there is one vault per drive).
    let vaultResult = 'none';
    if (vaultFiles.length) {
      if (state.vaultExists) vaultResult = 'skipped';
      else {
        for (const e of vaultFiles) {
          const b = await zipEntryBytes(file, e);
          if (b) await state.fs.writeFile(e.name, b);
        }
        state.vaultExists = await window.FluxVault.Vault.exists(state.fs);
        vaultResult = state.vaultExists ? 'restored' : 'none';
      }
    }
    notifyFilesChanged();
    return enc.encode(`${folder}\n${files}\n${restored.join(',')}\n${skipped.join(',')}\n${vaultResult}`);
  }

  /** Writes a drop into a files/ folder; taken names get " (2)", " (3)"… */
  async function importDrop(win, rawDir, b) {
    const dir = sharedPath(rawDir, true);
    if (dir === null) throw new FsError(ST.INVALID);
    if (!(win.level >= 2 && !inTrash(dir) && (!isVault(dir) || win.level >= 3))) throw new FsError(ST.DENIED);
    if (!state.fs.writable || isDownloads(dir)) throw new FsError(ST.READ_ONLY);
    if (isVault(dir) && state.vaultExists && !state.vault) await unlockVault(win, true);
    const id = Number(dec.decode(b));
    const items = win.drops.get(id);
    if (!items) throw new FsError(ST.NOT_FOUND);
    win.drops.delete(id);
    if (dir && !(await exists(dir))) throw new FsError(ST.NOT_FOUND);
    const join = (n) => (dir ? `${dir}/${n}` : n);
    const renamed = new Map(); // top-level name → path it got
    const written = [];
    for (const it of items) {
      const slash = it.path.indexOf('/');
      const top = slash < 0 ? it.path : it.path.slice(0, slash);
      const rest = slash < 0 ? '' : it.path.slice(slash);
      if (!renamed.has(top)) {
        const dot = top.lastIndexOf('.');
        const [stem, ext] = dot > 0 ? [top.slice(0, dot), top.slice(dot)] : [top, ''];
        let cand = join(top);
        // "@downloads" and "@vault" at the root are places: a dropped folder called so gets "(2)".
        for (let k = 2; (!dir && isPlace(cand)) || await exists(cand); k++) cand = join(`${stem} (${k})${ext}`);
        renamed.set(top, cand);
        written.push(cand);
      }
      const target = renamed.get(top) + rest;
      const [fs, fp] = vol(target); // files/ or the open vault (encrypted there)
      if (it.dir) {
        if (!(await exists(target))) await fs.mkdir(fp);
      } else {
        await fs.writeFile(fp, it.bytes);
      }
    }
    notifyFilesChanged();
    return enc.encode(written.join('\n'));
  }

  /** The only permanent deletion: emptying the trash, after the user confirms it in the host's own dialog. */
  async function emptyTrash(win) {
    if (win.level < 3) throw new FsError(ST.DENIED);
    if (!state.fs.writable) throw new FsError(ST.READ_ONLY);
    let items = [];
    try { items = await state.fs.entries(full(TRASH_DIR)); } catch (e) { if (statusOf(e) !== ST.NOT_FOUND) throw e; }
    if (!items.length) return new Uint8Array();
    const name = win.app.manifest.name || win.app.manifest.id;
    const answer = await window.FluxDialogs.confirm({
      title: T('Lomtár ürítése'),
      message: T('A(z) „{0}” app a lomtár végleges ürítését kéri ({1} elem). Ez nem vonható vissza.', name, items.length),
      buttons: [{ label: T('Mégse'), value: 'no' }, { label: T('Végleges törlés'), value: 'yes', primary: true }],
      cancelValue: 'no',
    });
    if (answer !== 'yes') throw new FsError(ST.CANCELLED);
    await state.fs.remove(full(TRASH_DIR));
    notifyFilesChanged();
    return new Uint8Array();
  }

  function notifyFilesChanged() {
    for (const w of state.windows) {
      if (w.alive && w.level >= 1) sendEvent(w, EV_FILES_CHANGED, 0, 0, 0);
    }
  }

  function parseFilter(s) {
    return s.split(',').map((x) => x.trim().toLowerCase().replace(/^\./, '')).filter(Boolean);
  }

  /** Lists a folder for the host's own file dialogs (trash hidden). */
  async function dialogList(dir) {
    if (isPlace(dir)) {
      const [fs, fp] = vol(dir);
      return fs.entries(fp);
    }
    const entries = await state.fs.entries(full(dir)).catch((e) => {
      if (!dir && statusOf(e) === ST.NOT_FOUND) return []; // no files/ yet
      throw e;
    });
    return dir ? entries : entries.filter((e) => e.name !== TRASH_DIR);
  }

  function dialogOptions(win, extra) {
    const name = win.app.manifest.name || win.app.manifest.id;
    return {
      list: dialogList,
      exists,
      // Places to pick from: the Downloads folder too when attached (only for opening: it is read-only).
      roots: [{ label: T('Dokumentumok'), path: '' },
        ...(state.downloads && extra.mode === 'open' ? [{ label: T('Letöltések'), path: DOWNLOADS }] : []),
        // The open vault: what the user picks there becomes accessible to the app (only that).
        ...(state.vault ? [{ label: T('Széf'), path: VAULT }] : [])],
      mkdir: async (p) => {
        if (!state.fs.writable || isDownloads(p) || p === VAULT) throw new Error(T('csak olvasható mód'));
        const [fs, fp] = vol(p);
        await fs.mkdir(fp);
        notifyFilesChanged();
      },
      ...extra,
      title: `${name} — ${extra.title}`,
    };
  }

  /** The user's choice is the permission: chosen files become accessible to this window. */
  function openDialog(win, id, filter, multi) {
    later(async () => {
      const paths = await window.FluxDialogs.pickFile(dialogOptions(win, { title: T('Megnyitás'), mode: 'open', filter, multi }));
      if (!win.alive) return;
      if (!paths) { done(win, id, ST.CANCELLED); return; }
      for (const p of paths) win.fileGrants.add(p);
      done(win, id, ST.OK, enc.encode(paths.join('\n')), paths);
      focusWin(win);
    });
  }

  function saveDialog(win, id, suggested, filter) {
    later(async () => {
      const paths = await window.FluxDialogs.pickFile(dialogOptions(win, { title: T('Mentés'), mode: 'save', filter, suggested }));
      if (!win.alive) return;
      if (!paths) { done(win, id, ST.CANCELLED); return; }
      win.fileGrants.add(paths[0]);
      done(win, id, ST.OK, enc.encode(paths[0]), [paths[0]]);
      focusWin(win);
    });
  }

  /** Apps whose manifest handles this file's extension. */
  function appsFor(p) {
    const ext = extOf(p);
    return ext ? state.apps.filter((a) => !a.error && a.manifest.exts && a.manifest.exts.has(ext)) : [];
  }

  /** Opens a shared file in its associated app (asks when several apps could). */
  async function openWith(p) {
    const ext = extOf(p);
    const handlers = appsFor(p);
    if (!handlers.length) return;
    let app = handlers.find((a) => a.manifest.id === state.grants.associations[ext]);
    if (!app && handlers.length === 1) app = handlers[0];
    if (!app) {
      const r = await window.FluxDialogs.chooseApp({
        title: T('Megnyitás ezzel: {0}', baseName(p)),
        apps: handlers.map((a) => ({ id: a.manifest.id, name: appName(a.manifest), icon: () => iconNode(a) })),
        rememberLabel: T('Mindig ezzel nyissa meg a .{0} fájlokat', ext),
      });
      if (!r) return;
      app = handlers.find((a) => a.manifest.id === r.id);
      if (r.always) {
        state.grants.associations[ext] = r.id;
        await saveGrants();
      }
    }
    await launch(app, { openPath: p });
  }

  /** Grants the file to the window and calls its fx_open, if it has one. */
  function deliverOpen(win, p) {
    win.fileGrants.add(p);
    if (!win.alive) {
      if (!win.crashed) win.pendingOpen.push(p); // delivered once the app is ready
      return;
    }
    if (!win.info.open) {
      console.warn(`[${win.app.manifest.id}] has no ${win.info.prefix}open export; file not delivered: ${p}`);
      syncGrants(win);
      return;
    }
    post(win, { t: 'open', path: p });
  }

  /** Loads system/ (read-only for apps) and the grants record at mount time. */
  async function loadSystem() {
    state.system = new Map();
    state.grants = { apps: {}, associations: {} };
    state.settings = {};
    state.alarms = {};
    let tree;
    try { tree = await state.fs.readTree('system'); } catch { tree = new Map(); }
    for (const [p, bytes] of tree) {
      if (p === 'alarms.json') {
        try {
          const a = JSON.parse(dec.decode(bytes));
          state.alarms = a && typeof a === 'object' && !Array.isArray(a) ? a : {};
        } catch (e) {
          console.warn('[fluxos] system/alarms.json is not valid JSON; ignoring it', e);
        }
      } else if (p === 'grants.json') {
        try {
          const g = JSON.parse(dec.decode(bytes));
          state.grants = { apps: g.apps || {}, associations: g.associations || {} };
        } catch (e) {
          console.warn('[fluxos] system/grants.json is not valid JSON; ignoring it', e);
        }
      } else {
        state.system.set(p, bytes);
        if (p === 'settings.json') {
          try {
            const s = JSON.parse(dec.decode(bytes));
            state.settings = Object.fromEntries(Object.entries(s).filter(([k, v]) => validSetting(k, v)));
          } catch (e) {
            console.warn('[fluxos] system/settings.json is not valid JSON; ignoring it', e);
          }
        }
      }
    }
    onSettingsChanged();
  }

  // ---------------------------------------------------------------------------
  // Render loop
  // ---------------------------------------------------------------------------
  function tick(t) {
    const now = performance.now();
    for (const win of state.windows) {
      if (!win.alive) continue;
      if (win.el.classList.contains('minimized')) {
        // Minimized apps still get a frame once a second, so their timers
        // (e.g. reminders) run; no watchdog while nobody can see them.
        if (!win.inflight && now - win.sentAt >= MINIMIZED_FRAME_MS) send(win, { t: 'frame', time: t, hostMs: win.hostMs });
        continue;
      }
      if (win.needsBlit) present(win); // e.g. the WebGL context came back
      if (win.inflight) {
        if (now - win.sentAt > HANG_MS) showHang(win);
        continue;
      }
      // A moved-to-another-monitor window may change its pixel ratio.
      if (win.mode === MODE_MESH && (window.devicePixelRatio || 1) !== win.dpr) measure(win) && (win.pendingResize = true);
      if (win.pendingResize) requestResize(win);
      else send(win, { t: 'frame', time: t, hostMs: win.hostMs });
    }
    requestAnimationFrame(tick);
  }

  function clock() {
    const d = new Date();
    $('clock').textContent = d.toLocaleString(window.FluxI18n ? window.FluxI18n.locale : 'hu-HU', { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
  }

  // ---------------------------------------------------------------------------
  // Mounting (decision D6)
  // ---------------------------------------------------------------------------
  const idb = {
    open() {
      return new Promise((res, rej) => {
        const r = indexedDB.open('fluxos', 1);
        r.onupgradeneeded = () => r.result.createObjectStore('kv');
        r.onsuccess = () => res(r.result);
        r.onerror = () => rej(r.error);
      });
    },
    async get(k) {
      const db = await this.open();
      return new Promise((res) => {
        const r = db.transaction('kv').objectStore('kv').get(k);
        r.onsuccess = () => res(r.result);
        r.onerror = () => res(undefined);
      });
    },
    async set(k, v) {
      const db = await this.open();
      return new Promise((res) => {
        const tx = db.transaction('kv', 'readwrite');
        tx.objectStore('kv').put(v, k);
        tx.oncomplete = () => res();
        tx.onerror = () => res();
      });
    },
  };

  async function mount(fs) {
    state.fs = fs;
    await restoreDownloads();
    lockVault();
    // Without vault.js (an incomplete copy of FluxOS) everything else still works, only the vault is missing.
    if (!window.FluxVault) console.error('[fluxos] vault.js is missing: the vault is not available');
    state.vaultExists = window.FluxVault ? await window.FluxVault.Vault.exists(state.fs) : false;
    $('mount').hidden = true;
    document.title = `FluxOS — ${fs.name}`;
    updateSync();
    await loadSystem();
    await discoverApps();
    startAlarms();
  }

  async function mountHandle(handle, remember = true) {
    if (remember) await idb.set('root', handle).catch(() => {});
    await mount(new HandleFS(handle));
  }

  async function initMount() {
    const note = $('mount-note');
    if (!('showDirectoryPicker' in window)) {
      $('btn-open').hidden = true;
      note.textContent = T('Ez a böngésző nem tud mappát írásra megnyitni, ezért csak olvasható módban fut (a változások nem mentődnek). Írható módhoz Chrome, Edge, Chromium vagy más Chromium-alapú böngésző kell (a Brave-ben ez külön kapcsolóval kapcsolható be).');
    }

    $('btn-open').addEventListener('click', async () => {
      try {
        const h = await window.showDirectoryPicker({ id: 'fluxos', mode: 'readwrite' });
        await mountHandle(h);
      } catch (err) {
        if (err.name !== 'AbortError') note.textContent = T('Hiba: {0}', err.message);
      }
    });

    $('inp-readonly').addEventListener('change', (e) => {
      if (e.target.files.length) mount(new FileListFS(e.target.files));
    });

    const saved = await idb.get('root').catch(() => undefined);
    if (saved && saved.queryPermission) {
      const resume = $('btn-resume');
      resume.textContent = T('Folytatás: {0}', saved.name);
      resume.hidden = false;
      resume.addEventListener('click', async () => {
        const opts = { mode: 'readwrite' };
        let perm = await saved.queryPermission(opts);
        if (perm !== 'granted') perm = await saved.requestPermission(opts);
        if (perm === 'granted') await mountHandle(saved, false);
        else note.textContent = T('Nincs engedély a mappához. Nyisd meg újra.');
      });
    }
  }

  $('btn-home').addEventListener('click', () => {
    for (const w of state.windows) minimize(w);
  });

  window.addEventListener('beforeunload', (e) => {
    if (state.fs?.writable && pendingWrites() > 0) {
      for (const w of state.windows) w.vfs?.flush();
      e.preventDefault();
      e.returnValue = '';
    }
  });

  // Exposed for debugging and automated tests.
  window.FluxOS = {
    vaultLockAfter: (ms) => { vaultLockMs = ms; },
    lockVault: () => lockVault(),
    state, mountHandle,
    launch: (id, opts) => launch(state.apps.find((a) => a.manifest.id === id), opts),
    /** Starts a runtime with no app and reports how it runs ('worker' or 'thread'). */
    probeRuntime: () => new Promise((res) => {
      const p = spawn();
      p.onmessage = (e) => { p.stop(); res(e.data.t === 'closed' ? p.kind : 'error'); };
      p.post({ t: 'close' });
    }),
  };

  initMount();
  clock();
  setInterval(clock, 10_000);
  // A new interface language: redraw what the host wrote itself.
  if (window.FluxI18n) {
    window.FluxI18n.onChange(() => {
      if (state.fs) renderDesktop();
      updateSync();
      clock();
      for (const w of state.windows) {
        if (w.appTitle) continue; // the app set its own title
        w.el.querySelector('.t').textContent = appName(w.app.manifest);
        w.taskLabel.textContent = ` ${appName(w.app.manifest)}`;
      }
    });
  }
  requestAnimationFrame(tick);
})();
