// FluxOS host dialogs: permission prompts, file picker, app chooser.
// Pure UI: callers pass data and callbacks, dialogs resolve Promises.
// Only one dialog is shown at a time; later ones wait in a queue.
'use strict';
(() => {
  const T = (s, ...a) => (window.FluxI18n ? window.FluxI18n.t(s, ...a) : s);
  let queue = Promise.resolve();

  /** Runs `show` once every earlier dialog has closed. */
  function enqueue(show) {
    const p = queue.then(show);
    queue = p.catch(() => {});
    return p;
  }

  function el(tag, cls, text) {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text != null) e.textContent = text;
    return e;
  }

  function overlay(title) {
    const ov = el('div', 'dlg-overlay');
    const card = el('div', 'dlg');
    card.setAttribute('role', 'dialog');
    card.setAttribute('aria-modal', 'true');
    card.append(el('h2', 'dlg-title', title));
    ov.append(card);
    document.body.append(ov);
    return { ov, card, close: () => ov.remove() };
  }

  function buttonRow(buttons, onPick) {
    const row = el('div', 'dlg-buttons');
    for (const b of buttons) {
      const btn = el('button', 'dlg-btn' + (b.primary ? ' primary' : ''), b.label);
      btn.dataset.value = b.value;
      btn.addEventListener('click', () => onPick(b.value));
      row.append(btn);
    }
    return row;
  }

  /** A message with buttons; resolves to the chosen button's value (Escape → cancelValue). */
  function confirm({ title, message, buttons, cancelValue = null }) {
    return enqueue(() => new Promise((resolve) => {
      const d = overlay(title);
      d.card.append(el('p', 'dlg-msg', message));
      const done = (v) => { d.close(); resolve(v); };
      d.card.append(buttonRow(buttons, done));
      d.ov.addEventListener('keydown', (e) => { if (e.key === 'Escape') done(cancelValue); });
      d.card.querySelector('.dlg-btn.primary, .dlg-btn')?.focus();
    }));
  }

  /** Lets the user pick one app; resolves to { id, always } or null. */
  function chooseApp({ title, apps, rememberLabel }) {
    return enqueue(() => new Promise((resolve) => {
      const d = overlay(title);
      const list = el('div', 'dlg-apps');
      let chosen = apps[0]?.id;
      for (const a of apps) {
        const row = el('button', 'dlg-app');
        row.dataset.id = a.id;
        row.append(a.icon(), el('span', '', a.name));
        row.addEventListener('click', () => {
          chosen = a.id;
          list.querySelectorAll('.dlg-app').forEach((r) => r.classList.toggle('selected', r === row));
        });
        row.addEventListener('dblclick', () => done(true));
        list.append(row);
      }
      list.firstChild?.classList.add('selected');
      const lab = el('label', 'dlg-check');
      const box = document.createElement('input');
      box.type = 'checkbox';
      box.className = 'dlg-always';
      lab.append(box, document.createTextNode(' ' + rememberLabel));
      const done = (ok) => { d.close(); resolve(ok ? { id: chosen, always: box.checked } : null); };
      d.card.append(list, lab, buttonRow([
        { label: T('Mégse'), value: 'cancel' },
        { label: T('Megnyitás'), value: 'ok', primary: true },
      ], (v) => done(v === 'ok')));
      d.ov.addEventListener('keydown', (e) => { if (e.key === 'Escape') done(false); });
    }));
  }

  const fmtSize = (n) => n < 1024 ? `${n} B` : n < 1048576 ? `${(n / 1024).toFixed(0)} KB` : `${(n / 1048576).toFixed(1)} MB`;
  const fmtDate = (ms) => ms ? new Date(ms).toLocaleString('hu-HU', { year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit' }) : '';
  const extOf = (name) => { const i = name.lastIndexOf('.'); return i > 0 ? name.slice(i + 1).toLowerCase() : ''; };

  /**
   * File picker over the shared documents.
   * @param {object} o
   * @param {'open'|'save'} o.mode
   * @param {string[]} o.filter   lower-case extensions; empty = all
   * @param {boolean} o.multi     open mode: allow several files
   * @param {string} o.suggested  save mode: initial file name
   * @param {(dir: string) => Promise<{name, kind, size, mtime}[]>} o.list
   * @param {(path: string) => Promise<void>} o.mkdir
   * @param {(path: string) => Promise<boolean>} o.exists
   * @param {{label: string, path: string}[]} [o.roots] places to start from (default: the documents, path '')
   * @returns {Promise<string[]|null>} chosen paths (relative to files/), or null
   */
  function pickFile(o) {
    return enqueue(() => new Promise((resolve) => {
      const d = overlay(o.title);
      d.card.classList.add('dlg-files');
      const crumbs = el('div', 'dlg-crumbs');
      const tools = el('div', 'dlg-tools');
      const listEl = el('div', 'dlg-list');
      listEl.tabIndex = 0;
      const err = el('p', 'dlg-error');
      let dir = '';
      let entries = [];
      const roots = o.roots && o.roots.length ? o.roots : [{ label: T('Dokumentumok'), path: '' }];
      /** The place `d` is in: the longest root path that contains it (the documents, '', contain everything else). */
      const rootOf = (d) => roots.filter((r) => r.path && (d === r.path || d.startsWith(r.path + '/')))[0] || roots[0];
      let selected = new Set();
      const join = (a, b) => (a ? `${a}/${b}` : b);

      const nameInput = document.createElement('input');
      nameInput.className = 'dlg-name';
      nameInput.value = o.suggested || '';
      nameInput.placeholder = T('Fájlnév');

      const newFolder = el('button', 'dlg-btn dlg-mkdir', T('Új mappa'));
      newFolder.addEventListener('click', async () => {
        const name = (window.prompt(T('Az új mappa neve:')) || '').trim();
        if (!name) return;
        if (/[\\/]/.test(name) || name === '.' || name === '..') { err.textContent = T('Érvénytelen mappanév.'); return; }
        try { await o.mkdir(join(dir, name)); await go(dir); } catch (e) { err.textContent = T('Nem sikerült: {0}', e.message || e); }
      });
      tools.append(newFolder);
      const placeBtns = roots.length > 1 ? roots.map((r) => {
        const b = el('button', 'dlg-btn dlg-place', r.label);
        b.dataset.path = r.path;
        b.addEventListener('click', () => go(r.path));
        return b;
      }) : [];
      tools.prepend(...placeBtns);

      const finish = (v) => { d.close(); resolve(v); };

      async function go(to) {
        err.textContent = '';
        dir = to;
        selected = new Set();
        try {
          entries = (await o.list(dir)).filter((e) => e.kind === 'directory' || !o.filter.length || o.filter.includes(extOf(e.name)));
        } catch (e) {
          entries = [];
          err.textContent = T('Nem olvasható: {0}', e.message || e);
        }
        entries.sort((a, b) => (a.kind === b.kind ? a.name.localeCompare(b.name, 'hu') : a.kind === 'directory' ? -1 : 1));
        render();
      }

      function render() {
        crumbs.replaceChildren();
        const place = rootOf(dir);
        const rel = place.path ? dir.slice(place.path.length).replace(/^\//, '') : dir;
        const parts = rel ? rel.split('/') : [];
        const root = el('button', 'dlg-crumb', place.label);
        root.dataset.path = place.path;
        root.addEventListener('click', () => go(place.path));
        crumbs.append(root);
        for (const b of placeBtns) b.classList.toggle('selected', b.dataset.path === place.path);
        newFolder.hidden = !!place.path; // other places are read-only
        parts.forEach((p, i) => {
          crumbs.append(el('span', 'dlg-sep', '›'));
          const b = el('button', 'dlg-crumb', p);
          b.dataset.path = join(place.path, parts.slice(0, i + 1).join('/'));
          b.addEventListener('click', () => go(b.dataset.path));
          crumbs.append(b);
        });
        listEl.replaceChildren();
        if (!entries.length) listEl.append(el('p', 'dlg-empty', T('Ez a mappa üres.')));
        for (const e of entries) {
          const row = el('div', 'dlg-row' + (selected.has(e.name) ? ' selected' : ''));
          row.dataset.name = e.name;
          row.dataset.kind = e.kind;
          row.append(
            el('span', 'dlg-ico', e.kind === 'directory' ? '📁' : '📄'),
            el('span', 'dlg-fname', e.name),
            el('span', 'dlg-size', e.kind === 'directory' ? '' : fmtSize(e.size)),
            el('span', 'dlg-date', fmtDate(e.mtime)),
          );
          row.addEventListener('click', (ev) => {
            if (e.kind === 'directory') { selected = new Set(); render(); return; }
            if (o.mode === 'open' && o.multi && (ev.ctrlKey || ev.metaKey)) {
              selected.has(e.name) ? selected.delete(e.name) : selected.add(e.name);
            } else {
              selected = new Set([e.name]);
            }
            if (o.mode === 'save') nameInput.value = e.name;
            render();
          });
          row.addEventListener('dblclick', () => {
            if (e.kind === 'directory') go(join(dir, e.name));
            else { selected = new Set([e.name]); if (o.mode === 'save') nameInput.value = e.name; confirmChoice(); }
          });
          listEl.append(row);
        }
      }

      async function confirmChoice() {
        err.textContent = '';
        if (o.mode === 'open') {
          if (!selected.size) { err.textContent = T('Válassz ki egy fájlt.'); return; }
          finish([...selected].map((n) => join(dir, n)));
          return;
        }
        const name = nameInput.value.trim();
        if (!name || /[\\/]/.test(name) || name === '.' || name === '..') { err.textContent = T('Adj meg egy érvényes fájlnevet.'); return; }
        let finalName = name;
        if (o.filter.length && !o.filter.includes(extOf(name))) finalName = `${name}.${o.filter[0]}`;
        const path = join(dir, finalName);
        if (await o.exists(path)) {
          const ok = window.confirm(T('A(z) „{0}” már létezik. Felülírod?', finalName));
          if (!ok) return;
        }
        finish([path]);
      }

      const okLabel = o.mode === 'open' ? T('Megnyitás') : T('Mentés');
      d.card.append(crumbs, tools, listEl);
      if (o.mode === 'save') d.card.append(nameInput);
      d.card.append(err, buttonRow([
        { label: T('Mégse'), value: 'cancel' },
        { label: okLabel, value: 'ok', primary: true },
      ], (v) => (v === 'ok' ? confirmChoice() : finish(null))));
      d.card.querySelector('.dlg-btn[data-value="ok"]').classList.add('dlg-ok');
      d.card.querySelector('.dlg-btn[data-value="cancel"]').classList.add('dlg-cancel');
      d.ov.addEventListener('keydown', (e) => {
        if (e.key === 'Escape') finish(null);
        else if (e.key === 'Enter' && e.target.tagName !== 'BUTTON') confirmChoice();
      });
      go('').then(() => (o.mode === 'save' ? nameInput : listEl).focus());
    }));
  }

  /** A rough strength for a password: 0 weak, 1 fair, 2 strong (length and kinds of characters). */
  function strength(pw) {
    let kinds = 0;
    if (/[a-zà-ÿőű]/.test(pw)) kinds += 26;
    if (/[A-ZÀ-ÞŐŰ]/.test(pw)) kinds += 26;
    if (/[0-9]/.test(pw)) kinds += 10;
    if (/[^a-zA-Z0-9à-ÿÀ-ÞőűŐŰ]/.test(pw)) kinds += 20;
    const bits = [...pw].length * Math.log2(Math.max(kinds, 2));
    return bits >= 75 ? 2 : bits >= 50 ? 1 : 0;
  }

  /**
   * A form (e.g. passwords). `fields`: [{ name, label, type, strength?, autocomplete? }].
   * A button with `check: true` runs `validate(value, values)` first: it answers an error
   * text (the dialog stays open and shows it) or null. Resolves to { value, values }.
   * Escape → cancelValue (values empty).
   */
  function form({ title, message, fields, buttons, cancelValue = null, validate = async () => null, note }) {
    return enqueue(() => new Promise((resolve) => {
      const d = overlay(title);
      d.card.classList.add('dlg-form');
      if (message) d.card.append(el('p', 'dlg-msg', message));
      const inputs = {};
      for (const f of fields) {
        const lab = el('label', 'dlg-field', f.label);
        const input = document.createElement('input');
        input.type = f.type || 'text';
        input.name = f.name;
        input.className = 'dlg-name';
        input.autocomplete = f.autocomplete || 'off';
        input.spellcheck = false;
        lab.append(input);
        if (f.strength) {
          const meter = el('span', 'dlg-strength');
          const names = [T('gyenge'), T('közepes'), T('erős')];
          input.addEventListener('input', () => {
            const sc = input.value ? strength(input.value) : -1;
            meter.dataset.level = sc;
            meter.textContent = sc < 0 ? '' : T('Erősség: {0}', names[sc]);
          });
          lab.append(meter);
        }
        inputs[f.name] = input;
        d.card.append(lab);
      }
      if (note) d.card.append(el('p', 'dlg-check', note));
      const err = el('p', 'dlg-error');
      d.card.append(err);
      const values = () => Object.fromEntries(Object.entries(inputs).map(([k, i]) => [k, i.value]));
      let busy = false;
      const row = buttonRow(buttons, async (v) => {
        if (busy) return;
        const b = buttons.find((x) => x.value === v);
        if (b && b.check) {
          busy = true;
          row.querySelectorAll('button').forEach((x) => { x.disabled = true; });
          err.textContent = b.busyText || '';
          let problem;
          try { problem = await validate(v, values()); } catch (e) { problem = String(e.message || e); }
          busy = false;
          row.querySelectorAll('button').forEach((x) => { x.disabled = false; });
          if (problem) { err.textContent = problem; return; }
        }
        const vals = values();
        Object.values(inputs).forEach((i) => { i.value = ''; });
        d.close();
        resolve({ value: v, values: vals });
      });
      d.card.append(row);
      d.ov.addEventListener('keydown', (e) => {
        if (e.key === 'Escape' && !busy) { d.close(); resolve({ value: cancelValue, values: {} }); }
        if (e.key === 'Enter' && e.target.tagName === 'INPUT') row.querySelector('.dlg-btn.primary')?.click();
      });
      inputs[fields[0].name]?.focus();
    }));
  }

  /** Shows a code to keep (the vault's recovery code): print button, and "done" only once confirmed. */
  function showCode({ title, message, code, printLabel, checkLabel, doneLabel, printTitle }) {
    return enqueue(() => new Promise((resolve) => {
      const d = overlay(title);
      d.card.append(el('p', 'dlg-msg', message));
      d.card.append(el('p', 'dlg-code', code));
      const lab = el('label', 'dlg-check');
      const box = document.createElement('input');
      box.type = 'checkbox';
      box.className = 'dlg-kept';
      lab.append(box, document.createTextNode(' ' + checkLabel));
      d.card.append(lab);
      const row = buttonRow([{ label: printLabel, value: 'print' }, { label: doneLabel, value: 'done', primary: true }], (v) => {
        if (v === 'print') {
          const f = document.createElement('iframe');
          f.className = 'print-frame';
          document.body.append(f);
          const doc = f.contentDocument;
          doc.open();
          doc.write('<!doctype html><meta charset="utf-8"><title></title><body style="font:14px sans-serif;padding:40px">');
          doc.close();
          doc.body.append(Object.assign(doc.createElement('h2'), { textContent: printTitle }));
          doc.body.append(Object.assign(doc.createElement('p'), { textContent: message }));
          doc.body.append(Object.assign(doc.createElement('p'), { textContent: code, style: 'font:22px monospace;letter-spacing:2px' }));
          doc.body.append(Object.assign(doc.createElement('p'), { textContent: new Date().toLocaleDateString() }));
          f.contentWindow.focus();
          f.contentWindow.print();
          setTimeout(() => f.remove(), 60000);
          return;
        }
        d.close();
        resolve(true);
      });
      const doneBtn = row.querySelector('[data-value="done"]');
      doneBtn.disabled = true;
      box.addEventListener('change', () => { doneBtn.disabled = !box.checked; });
      d.card.append(row);
      box.focus();
    }));
  }

  window.FluxDialogs = { confirm, chooseApp, pickFile, form, showCode, strength };
})();
