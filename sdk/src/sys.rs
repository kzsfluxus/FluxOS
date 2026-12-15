//! Raw host imports plus safe wrappers.
//!
//! ABI v1 apps import from module `"tz"`; with the `abi-v2` feature the same
//! functions come from `"fx"` (and `tz_offset_min` is called `utc_offset_min`),
//! plus the v2-only imports (system files, shared files, dialogs).
//!
//! On non-wasm targets the imports are replaced by in-memory stubs so app
//! logic can be unit-tested with plain `cargo test`.

// `fluxos_wasm_check` type-checks the wasm path natively (cargo check only).
#[cfg(any(target_arch = "wasm32", fluxos_wasm_check))]
mod raw {
    #[cfg_attr(feature = "abi-v2", link(wasm_import_module = "fx"))]
    #[cfg_attr(not(feature = "abi-v2"), link(wasm_import_module = "tz"))]
    extern "C" {
        pub fn log(p: *const u8, n: usize);
        pub fn now_ms() -> f64;
        #[cfg_attr(feature = "abi-v2", link_name = "utc_offset_min")]
        pub fn tz_offset_min() -> i32;
        pub fn set_title(p: *const u8, n: usize);
        pub fn clipboard_set(p: *const u8, n: usize);
        pub fn fs_list(dst: *mut u8, cap: usize) -> i32;
        pub fn fs_size(p: *const u8, n: usize) -> i32;
        pub fn fs_read(p: *const u8, n: usize, dst: *mut u8, cap: usize) -> i32;
        pub fn fs_write(p: *const u8, n: usize, src: *const u8, len: usize) -> i32;
        pub fn fs_delete(p: *const u8, n: usize) -> i32;
        pub fn quit();
        pub fn host_frame_ms() -> f64;
    }

    #[cfg(feature = "abi-v2")]
    #[link(wasm_import_module = "fx")]
    extern "C" {
        pub fn system_size(p: *const u8, n: usize) -> i32;
        pub fn system_read(p: *const u8, n: usize, dst: *mut u8, cap: usize) -> i32;
        pub fn system_list(dst: *mut u8, cap: usize) -> i32;
        pub fn files_request(op: u32, a: *const u8, an: usize, b: *const u8, bn: usize) -> u32;
        pub fn files_take(id: u32, dst: *mut u8, cap: usize) -> i32;
        pub fn dialog_open(f: *const u8, fn_: usize, multi: u32) -> u32;
        pub fn dialog_save(n: *const u8, nn: usize, f: *const u8, fn_: usize) -> u32;
        pub fn open_with(p: *const u8, n: usize) -> i32;
        pub fn notify(t: *const u8, tn: usize, b: *const u8, bn: usize);
        pub fn alarm_set(i: *const u8, in_: usize, w: *const u8, wn: usize, t: *const u8, tn: usize, b: *const u8, bn: usize) -> i32;
        pub fn alarm_clear(i: *const u8, in_: usize) -> i32;
        pub fn app_launch(i: *const u8, in_: usize, t: *const u8, tn: usize) -> i32;
        pub fn settings_set(k: *const u8, kn: usize, v: *const u8, vn: usize) -> i32;
        pub fn file_export(p: *const u8, n: usize) -> i32;
        pub fn browser_show(b: *const u8, bn: usize, m: *const u8, mn: usize, print: u32) -> i32;
        pub fn audio_cmd(op: u32, num: f64, p: *const u8, n: usize) -> i32;
        pub fn clipboard_secret(p: *const u8, n: usize);
        pub fn random_bytes(dst: *mut u8, n: usize) -> i32;
        pub fn net_fetch(p: *const u8, n: usize) -> u32;
        pub fn open_url(p: *const u8, n: usize) -> i32;
    }
}

#[cfg(any(target_arch = "wasm32", fluxos_wasm_check))]
mod imp {
    use super::raw;

    pub fn log(s: &str) { unsafe { raw::log(s.as_ptr(), s.len()) } }
    pub fn now_ms() -> f64 { unsafe { raw::now_ms() } }
    pub fn tz_offset_min() -> i32 { unsafe { raw::tz_offset_min() } }
    pub fn set_title(s: &str) { unsafe { raw::set_title(s.as_ptr(), s.len()) } }
    pub fn clipboard_set(s: &str) { unsafe { raw::clipboard_set(s.as_ptr(), s.len()) } }
    pub fn quit() { unsafe { raw::quit() } }
    /// Host CPU time spent presenting the previous frame (for measurements).
    pub fn host_frame_ms() -> f64 { unsafe { raw::host_frame_ms() } }

    /// Calls a "fill this buffer, return the full length" import until it fits.
    fn grow(mut f: impl FnMut(*mut u8, usize) -> i32) -> Vec<u8> {
        let mut buf = vec![0u8; 4096];
        loop {
            let n = f(buf.as_mut_ptr(), buf.len()).max(0) as usize;
            if n <= buf.len() {
                buf.truncate(n);
                return buf;
            }
            buf.resize(n, 0);
        }
    }

    pub fn fs_list() -> String {
        String::from_utf8_lossy(&grow(|p, n| unsafe { raw::fs_list(p, n) })).into_owned()
    }

    pub fn fs_read(path: &str) -> Option<Vec<u8>> {
        let size = unsafe { raw::fs_size(path.as_ptr(), path.len()) };
        if size < 0 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        let n = unsafe { raw::fs_read(path.as_ptr(), path.len(), buf.as_mut_ptr(), buf.len()) };
        if n < 0 {
            return None;
        }
        buf.truncate(n as usize);
        Some(buf)
    }

    pub fn fs_write(path: &str, data: &[u8]) -> i32 {
        unsafe { raw::fs_write(path.as_ptr(), path.len(), data.as_ptr(), data.len()) }
    }

    pub fn fs_delete(path: &str) -> i32 { unsafe { raw::fs_delete(path.as_ptr(), path.len()) } }

    #[cfg(feature = "abi-v2")]
    pub use v2::*;

    #[cfg(feature = "abi-v2")]
    mod v2 {
        use super::{grow, raw};

        pub fn system_read(path: &str) -> Option<Vec<u8>> {
            let size = unsafe { raw::system_size(path.as_ptr(), path.len()) };
            if size < 0 {
                return None;
            }
            let mut buf = vec![0u8; size as usize];
            let n = unsafe { raw::system_read(path.as_ptr(), path.len(), buf.as_mut_ptr(), buf.len()) };
            (n >= 0).then(|| {
                buf.truncate(n as usize);
                buf
            })
        }

        pub fn system_list() -> String {
            String::from_utf8_lossy(&grow(|p, n| unsafe { raw::system_list(p, n) })).into_owned()
        }

        pub fn files_request(op: u32, a: &str, b: &[u8]) -> u32 {
            unsafe { raw::files_request(op, a.as_ptr(), a.len(), b.as_ptr(), b.len()) }
        }

        pub fn files_take(id: u32) -> Vec<u8> {
            grow(|p, n| unsafe { raw::files_take(id, p, n) })
        }

        pub fn dialog_open(filter: &str, multi: bool) -> u32 {
            unsafe { raw::dialog_open(filter.as_ptr(), filter.len(), multi as u32) }
        }

        pub fn dialog_save(name: &str, filter: &str) -> u32 {
            unsafe { raw::dialog_save(name.as_ptr(), name.len(), filter.as_ptr(), filter.len()) }
        }

        pub fn open_with(path: &str) -> i32 {
            unsafe { raw::open_with(path.as_ptr(), path.len()) }
        }

        /// Shows a notification on the FluxOS desktop (even if the window is minimized).
        pub fn notify(title: &str, body: &str) {
            unsafe { raw::notify(title.as_ptr(), title.len(), body.as_ptr(), body.len()) }
        }

        /// Sets an alarm: `when` is local time "YYYY-MM-DDTHH:MM" (see `alarms`).
        pub fn alarm_set(id: &str, when: &str, title: &str, body: &str) -> i32 {
            unsafe {
                raw::alarm_set(id.as_ptr(), id.len(), when.as_ptr(), when.len(), title.as_ptr(), title.len(), body.as_ptr(), body.len())
            }
        }

        /// Starts (or brings forward) another app; `text` arrives in it as if pasted.
        pub fn app_launch(id: &str, text: &str) -> i32 {
            unsafe { raw::app_launch(id.as_ptr(), id.len(), text.as_ptr(), text.len()) }
        }

        /// Copies a secret (a password): the host wipes it from the clipboard after 30 s.
        pub fn clipboard_secret(s: &str) {
            unsafe { raw::clipboard_secret(s.as_ptr(), s.len()) }
        }

        /// Fills `buf` with cryptographically secure random bytes (the browser's
        /// `crypto.getRandomValues`), 64 KiB at a time.
        pub fn random_bytes(buf: &mut [u8]) {
            for chunk in buf.chunks_mut(65536) {
                unsafe { raw::random_bytes(chunk.as_mut_ptr(), chunk.len()) };
            }
        }

        /// Starts a network read through the host (see `net`); 0 if the URL is refused at once.
        pub fn net_fetch(url: &str) -> u32 {
            unsafe { raw::net_fetch(url.as_ptr(), url.len()) }
        }

        /// Opens a web page in a new browser tab (see `net`).
        pub fn open_url(url: &str) -> i32 {
            unsafe { raw::open_url(url.as_ptr(), url.len()) }
        }

        /// A command to the window's sound player (see `audio`).
        pub fn audio_cmd(op: u32, num: f64, text: &str) -> i32 {
            unsafe { raw::audio_cmd(op, num, text.as_ptr(), text.len()) }
        }

        /// Removes an alarm of this app ("" removes all).
        pub fn alarm_clear(id: &str) -> i32 {
            unsafe { raw::alarm_clear(id.as_ptr(), id.len()) }
        }

        /// Changes a system setting (`system:settings`); `value` is a JSON string or number.
        pub fn settings_set(key: &str, value: &str) -> i32 {
            unsafe { raw::settings_set(key.as_ptr(), key.len(), value.as_ptr(), value.len()) }
        }

        /// Hands files of files/ to the computer as a download (`files:export`); paths one per line.
        pub fn file_export(paths: &str) -> i32 {
            unsafe { raw::file_export(paths.as_ptr(), paths.len()) }
        }

        /// Opens bytes in a browser tab, or in the print dialog (`files:export`).
        pub fn browser_show(bytes: &[u8], mime: &str, print: bool) -> i32 {
            unsafe { raw::browser_show(bytes.as_ptr(), bytes.len(), mime.as_ptr(), mime.len(), print as u32) }
        }
    }
}

#[cfg(not(any(target_arch = "wasm32", fluxos_wasm_check)))]
mod imp {
    //! Native stubs: in-memory, thread-local data folder and shared files.
    use std::cell::RefCell;
    use std::collections::{BTreeMap, BTreeSet};

    thread_local! {
        static FILES: RefCell<BTreeMap<String, Vec<u8>>> = const { RefCell::new(BTreeMap::new()) };
        static CLIPBOARD: RefCell<String> = const { RefCell::new(String::new()) };
        static TITLE: RefCell<String> = const { RefCell::new(String::new()) };
    }

    pub fn log(s: &str) { eprintln!("[app] {s}") }
    pub fn now_ms() -> f64 {
        use std::time::{SystemTime, UNIX_EPOCH};
        SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
    }
    pub fn tz_offset_min() -> i32 { 60 }
    pub fn set_title(s: &str) { TITLE.with(|t| *t.borrow_mut() = s.to_string()) }
    pub fn clipboard_set(s: &str) {
        CLIPBOARD.with(|c| *c.borrow_mut() = s.to_string());
        CLIP_SECRET.with(|c| *c.borrow_mut() = false);
    }
    thread_local! {
        static CLIP_SECRET: RefCell<bool> = const { RefCell::new(false) };
    }
    pub fn clipboard_secret(s: &str) {
        CLIPBOARD.with(|c| *c.borrow_mut() = s.to_string());
        CLIP_SECRET.with(|c| *c.borrow_mut() = true);
    }
    /// Native builds (tests, screenshots): the operating system's randomness, via the
    /// standard library's randomly seeded hasher (no extra dependency).
    pub fn random_bytes(buf: &mut [u8]) {
        use std::hash::{BuildHasher, Hasher};
        for chunk in buf.chunks_mut(8) {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u64(now_ms().to_bits());
            let v = h.finish().to_le_bytes();
            chunk.copy_from_slice(&v[..chunk.len()]);
        }
    }
    thread_local! {
        /// URL prefix → (status, answer as the host sends it).
        static NET: RefCell<Vec<(String, i32, Vec<u8>)>> = const { RefCell::new(Vec::new()) };
        static OPENED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }
    /// A network answer for URLs starting with `prefix` (tests): HTTP code, content type, body.
    pub fn test_net_put(prefix: &str, http: u16, content_type: &str, body: &[u8]) {
        let mut a = format!("HTTP {http}\n{prefix}\n{content_type}\n\n").into_bytes();
        a.extend_from_slice(body);
        NET.with(|n| n.borrow_mut().push((prefix.to_string(), 0, a)));
    }
    /// A network failure (status, e.g. -9) for URLs starting with `prefix` (tests).
    pub fn test_net_fail(prefix: &str, status: i32) {
        NET.with(|n| n.borrow_mut().push((prefix.to_string(), status, vec![])));
    }
    pub fn net_fetch(url: &str) -> u32 {
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            return 0;
        }
        // The longest matching prefix answers; nothing registered: no answer reached (-9).
        let hit = NET.with(|n| n.borrow().iter().filter(|(p, _, _)| url.starts_with(p.as_str())).max_by_key(|(p, _, _)| p.len()).map(|(_, s, a)| (*s, a.clone())));
        match hit {
            Some((st, a)) => complete(st, a),
            None => complete(-9, vec![]),
        }
    }
    pub fn open_url(url: &str) -> i32 {
        OPENED.with(|o| o.borrow_mut().push(url.to_string()));
        0
    }
    /// Pages opened in a new tab so far (and forgets them).
    pub fn test_take_opened_urls() -> Vec<String> { OPENED.with(|o| std::mem::take(&mut *o.borrow_mut())) }
    /// Whether the last copy was a secret one (the host would wipe it).
    pub fn test_clipboard_secret() -> bool { CLIP_SECRET.with(|c| *c.borrow()) }
    pub fn quit() {}
    pub fn host_frame_ms() -> f64 { 0.0 }

    pub fn fs_list() -> String { FILES.with(|f| f.borrow().keys().cloned().collect::<Vec<_>>().join("\n")) }
    pub fn fs_read(path: &str) -> Option<Vec<u8>> { FILES.with(|f| f.borrow().get(path).cloned()) }
    pub fn fs_write(path: &str, data: &[u8]) -> i32 {
        FILES.with(|f| f.borrow_mut().insert(path.to_string(), data.to_vec()));
        0
    }
    pub fn fs_delete(path: &str) -> i32 {
        FILES.with(|f| if f.borrow_mut().remove(path).is_some() { 0 } else { -1 })
    }

    /// Test helpers.
    pub fn test_clipboard() -> String { CLIPBOARD.with(|c| c.borrow().clone()) }
    pub fn test_title() -> String { TITLE.with(|t| t.borrow().clone()) }

    // --- ABI v2 stubs ----------------------------------------------------------

    thread_local! {
        /// system/ files: loaded from `$FLUXOS_SYSTEM_DIR`, else the repo's `assets/system`.
        static SYSTEM: RefCell<Option<BTreeMap<String, Vec<u8>>>> = const { RefCell::new(None) };
        static SHARED: RefCell<BTreeMap<String, Vec<u8>>> = const { RefCell::new(BTreeMap::new()) };
        static DIRS: RefCell<BTreeSet<String>> = const { RefCell::new(BTreeSet::new()) };
        static COMPLETED: RefCell<Vec<(u32, i32, Vec<u8>)>> = const { RefCell::new(Vec::new()) };
        static NEXT_ID: RefCell<u32> = const { RefCell::new(1) };
    }

    fn system_map<R>(f: impl FnOnce(&mut BTreeMap<String, Vec<u8>>) -> R) -> R {
        SYSTEM.with(|s| {
            let mut s = s.borrow_mut();
            let map = s.get_or_insert_with(|| {
                let dir = std::env::var("FLUXOS_SYSTEM_DIR")
                    .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/system").to_string());
                let mut m = BTreeMap::new();
                load_dir(std::path::Path::new(&dir), "", &mut m);
                m
            });
            f(map)
        })
    }

    fn load_dir(base: &std::path::Path, rel: &str, out: &mut BTreeMap<String, Vec<u8>>) {
        let Ok(rd) = std::fs::read_dir(base.join(rel)) else { return };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let r = if rel.is_empty() { name } else { format!("{rel}/{name}") };
            if e.path().is_dir() {
                load_dir(base, &r, out);
            } else if r != "grants.json" {
                if let Ok(b) = std::fs::read(e.path()) {
                    out.insert(r, b);
                }
            }
        }
    }

    pub fn system_read(path: &str) -> Option<Vec<u8>> { system_map(|m| m.get(path).cloned()) }
    pub fn system_list() -> String { system_map(|m| m.keys().cloned().collect::<Vec<_>>().join("\n")) }
    /// Replaces the stub's system/ contents (tests).
    pub fn test_set_system(files: &[(&str, &[u8])]) {
        system_map(|m| {
            m.clear();
            for (p, b) in files {
                m.insert(p.to_string(), b.to_vec());
            }
        })
    }

    thread_local! {
        static SETTINGS_DENIED: RefCell<bool> = const { RefCell::new(false) };
    }

    /// Like the host: checks the permission, then rewrites settings.json.
    pub fn settings_set(key: &str, value: &str) -> i32 {
        if SETTINGS_DENIED.with(|d| *d.borrow()) {
            return -3;
        }
        let parsed = crate::settings::parse(&format!("{{\"v\": {value}}}"));
        let Some((_, v)) = parsed.into_iter().next().filter(|(_, v)| crate::settings::valid(key, v)) else { return -2 };
        system_map(|m| {
            let cur = m.get("settings.json").map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_else(|| "{}".into());
            m.insert("settings.json".into(), crate::settings::with(&cur, key, v).into_bytes());
        });
        0
    }

    thread_local! {
        static EXPORT_DENIED: RefCell<bool> = const { RefCell::new(false) };
        static EXPORTED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        static SHOWN: RefCell<Vec<(String, bool, usize)>> = const { RefCell::new(Vec::new()) };
    }

    /// Like the host: permission, then each path must exist among the shared files (or be a folder of them).
    pub fn file_export(paths: &str) -> i32 {
        if EXPORT_DENIED.with(|d| *d.borrow()) {
            return -3;
        }
        let list: Vec<&str> = paths.lines().filter(|p| !p.is_empty()).collect();
        if list.is_empty() {
            return -2;
        }
        let known = |p: &str| SHARED.with(|s| s.borrow().keys().any(|k| k == p || k.starts_with(&format!("{p}/"))));
        if !list.iter().all(|p| known(p)) {
            return -1;
        }
        EXPORTED.with(|e| e.borrow_mut().extend(list.iter().map(|p| p.to_string())));
        0
    }

    pub fn browser_show(bytes: &[u8], mime: &str, print: bool) -> i32 {
        if EXPORT_DENIED.with(|d| *d.borrow()) {
            return -3;
        }
        if !["application/pdf", "image/png", "image/jpeg", "text/plain"].contains(&mime) {
            return -2;
        }
        SHOWN.with(|s| s.borrow_mut().push((mime.to_string(), print, bytes.len())));
        0
    }

    /// Makes `file_export` and `browser_show` answer DENIED, as without `files:export` (tests).
    pub fn test_export_denied(denied: bool) {
        EXPORT_DENIED.with(|d| *d.borrow_mut() = denied);
    }

    /// Paths handed to the computer so far (and forgets them).
    pub fn test_exported() -> Vec<String> {
        EXPORTED.with(|e| std::mem::take(&mut *e.borrow_mut()))
    }

    /// What was shown in the browser so far: (type, print, size) (and forgets it).
    pub fn test_shown() -> Vec<(String, bool, usize)> {
        SHOWN.with(|s| std::mem::take(&mut *s.borrow_mut()))
    }

    /// Makes `settings_set` answer DENIED, as for an app without `system:settings` (tests).
    pub fn test_settings_denied(denied: bool) {
        SETTINGS_DENIED.with(|d| *d.borrow_mut() = denied);
    }

    /// Puts one file into the stub's system/ (`None` removes it), keeping the rest (tests).
    pub fn test_put_system(path: &str, data: Option<&[u8]>) {
        system_map(|m| match data {
            Some(b) => {
                m.insert(path.to_string(), b.to_vec());
            }
            None => {
                m.remove(path);
            }
        })
    }

    /// Seeds the stub's shared files/ space (tests).
    pub fn test_put_shared(path: &str, data: &[u8]) {
        SHARED.with(|s| s.borrow_mut().insert(path.to_string(), data.to_vec()));
    }
    pub fn test_get_shared(path: &str) -> Option<Vec<u8>> { SHARED.with(|s| s.borrow().get(path).cloned()) }

    /// Results the stub produced; the files module delivers them like host events.
    pub fn take_completed() -> Vec<(u32, i32, Vec<u8>)> { COMPLETED.with(|c| std::mem::take(&mut *c.borrow_mut())) }

    fn complete(status: i32, data: Vec<u8>) -> u32 {
        let id = NEXT_ID.with(|n| {
            let mut n = n.borrow_mut();
            let id = *n;
            *n += 1;
            id
        });
        COMPLETED.with(|c| c.borrow_mut().push((id, status, data)));
        id
    }

    thread_local! {
        /// The stub's "@downloads" folder: attached or not, and how the next attach request is answered.
        static DOWNLOADS_ATTACHED: RefCell<bool> = const { RefCell::new(false) };
        static DOWNLOADS_ANSWER: RefCell<i32> = const { RefCell::new(0) };
    }

    thread_local! {
        /// system:backup in the stub: denied or not, and what a restore answers (None: the user cancels).
        static BACKUP_DENIED: RefCell<bool> = const { RefCell::new(false) };
        static RESTORE_ANSWER: RefCell<Option<String>> = const { RefCell::new(None) };
    }

    /// Makes backup and restore answer DENIED, as without `system:backup` (tests).
    pub fn test_backup_denied(denied: bool) {
        BACKUP_DENIED.with(|d| *d.borrow_mut() = denied);
    }

    /// What the next restore answers ("folder\nfiles\napps\nskipped"); None: cancelled (tests).
    pub fn test_restore_answer(answer: Option<&str>) {
        RESTORE_ANSWER.with(|r| *r.borrow_mut() = answer.map(str::to_string));
    }

    /// Attaches (or detaches) the stub's Downloads folder; its files are the shared ones under "@downloads/" (tests).
    pub fn test_downloads_attached(on: bool) {
        DOWNLOADS_ATTACHED.with(|d| *d.borrow_mut() = on);
    }

    /// How the next attach request ends: 0 attached, -6 cancelled by the user (tests).
    pub fn test_downloads_answer(status: i32) {
        DOWNLOADS_ANSWER.with(|d| *d.borrow_mut() = status);
    }

    thread_local! {
        /// The stub's vault: 0 none, 1 locked, 2 open; and how its dialogs end (0 done, -6 cancelled).
        static VAULT: RefCell<u8> = const { RefCell::new(0) };
        static VAULT_ANSWER: RefCell<i32> = const { RefCell::new(0) };
    }

    /// Sets the stub's vault: 0 none (its files are forgotten), 1 locked, 2 open (tests).
    pub fn test_vault(state: u8) {
        VAULT.with(|v| *v.borrow_mut() = state);
        if state == 0 {
            SHARED.with(|s| s.borrow_mut().retain(|k, _| !k.starts_with("@vault/")));
        }
    }

    /// How the next vault dialog ends: 0 done, -6 cancelled, -3 wrong password… (tests).
    pub fn test_vault_answer(status: i32) {
        VAULT_ANSWER.with(|v| *v.borrow_mut() = status);
    }

    /// Full access, no dialogs: enough to test app logic against the files API.
    pub fn files_request(op: u32, a: &str, b: &[u8]) -> u32 {
        // The vault: requests 15–19, and "@vault/…" paths only while it is open.
        let vault = VAULT.with(|v| *v.borrow());
        let answer = VAULT_ANSWER.with(|v| *v.borrow());
        let set_vault = |s: u8| VAULT.with(|v| *v.borrow_mut() = s);
        match op {
            15 => return complete(0, [&b"none"[..], b"locked", b"unlocked"][vault as usize].to_vec()),
            16 if vault != 0 => return complete(-4, vec![]),
            16 | 17 | 19 if answer != 0 => return complete(answer, vec![]),
            16 | 17 => {
                set_vault(2);
                return complete(0, vec![]);
            }
            18 => {
                if vault == 2 {
                    set_vault(1);
                }
                return complete(0, vec![]);
            }
            19 => return complete(if vault == 0 { -1 } else { 0 }, vec![]),
            _ => {}
        }
        // "@secret/…" (an app's own data in the vault) needs the open vault like "@vault/…".
        let in_v = |p: &str| p == "@vault" || p.starts_with("@vault/") || p == "@secret" || p.starts_with("@secret/");
        let to_path = if matches!(op, 6 | 7) { String::from_utf8_lossy(b).into_owned() } else { String::new() };
        if in_v(a) || in_v(&to_path) {
            match vault {
                0 => return complete(-1, vec![]),
                1 => return complete(-8, vec![]),
                _ => {}
            }
        }
        // The app's own vault folder lists (empty) before anything is written in it, like the host.
        if op == 3 && a == "@secret" && !SHARED.with(|s| s.borrow().keys().any(|k| k.starts_with("@secret/"))) {
            return complete(0, vec![]);
        }
        // The Downloads folder: missing until attached, and read-only (things can be copied out of it).
        let in_dl = |p: &str| p == "@downloads" || p.starts_with("@downloads/");
        match op {
            11 => {
                let st = DOWNLOADS_ANSWER.with(|d| *d.borrow());
                if st == 0 {
                    DOWNLOADS_ATTACHED.with(|d| *d.borrow_mut() = true);
                    return complete(0, b"Downloads".to_vec());
                }
                return complete(st, vec![]);
            }
            12 => {
                DOWNLOADS_ATTACHED.with(|d| *d.borrow_mut() = false);
                return complete(0, vec![]);
            }
            13 | 14 if BACKUP_DENIED.with(|d| *d.borrow()) => return complete(-3, vec![]),
            13 => {
                // Like the host: every shared file but the bin's.
                let (n, bytes) = SHARED.with(|s| {
                    let s = s.borrow();
                    let kept: Vec<_> = s.iter().filter(|(k, _)| !k.starts_with(".lomtar/") && !k.starts_with("@downloads/")).collect();
                    (kept.len(), kept.iter().map(|(_, v)| v.len()).sum::<usize>())
                });
                return complete(0, format!("FluxOS-mentés.zip\n{n}\n{bytes}").into_bytes());
            }
            14 => {
                return match RESTORE_ANSWER.with(|r| r.borrow().clone()) {
                    Some(a) => complete(0, a.into_bytes()),
                    None => complete(-6, vec![]),
                };
            }
            _ => {}
        }
        let to = if matches!(op, 6 | 7) { String::from_utf8_lossy(b).into_owned() } else { String::new() };
        if (in_dl(a) || in_dl(&to)) && !DOWNLOADS_ATTACHED.with(|d| *d.borrow()) {
            return complete(-1, vec![]);
        }
        if (matches!(op, 2 | 5 | 6 | 8) && in_dl(a)) || in_dl(&to) {
            return complete(-7, vec![]);
        }
        let is_dir = |p: &str| p.is_empty() || DIRS.with(|d| d.borrow().contains(p))
            || SHARED.with(|s| s.borrow().keys().any(|k| k.starts_with(&format!("{p}/"))));
        let exists = |p: &str| SHARED.with(|s| s.borrow().contains_key(p)) || is_dir(p);
        match op {
            1 => match SHARED.with(|s| s.borrow().get(a).cloned()) {
                Some(d) => complete(0, d),
                None => complete(-1, vec![]),
            },
            20 => {
                let spec = String::from_utf8_lossy(b).into_owned();
                let parsed = spec.split_once(':').and_then(|(o, l)| Some((o.parse::<i64>().ok()?, l.parse::<usize>().ok()?)));
                match (parsed, SHARED.with(|s| s.borrow().get(a).cloned())) {
                    (Some((_, len)), _) if len > 16 * 1024 * 1024 => complete(-2, vec![]),
                    (None, _) => complete(-2, vec![]),
                    (_, None) => complete(-1, vec![]),
                    (Some((off, len)), Some(d)) => {
                        let start = if off < 0 { d.len().saturating_sub(off.unsigned_abs() as usize) } else { (off as usize).min(d.len()) };
                        complete(0, d[start..(start + len).min(d.len())].to_vec())
                    }
                }
            }
            2 => {
                SHARED.with(|s| s.borrow_mut().insert(a.to_string(), b.to_vec()));
                complete(0, vec![])
            }
            3 | 4 => {
                if op == 4 && !exists(a) || op == 3 && !is_dir(a) {
                    return complete(-1, vec![]);
                }
                let line = |kind: char, size: usize, name: &str| format!("{kind}\t{size}\t0\t{name}\n");
                if op == 4 {
                    let name = a.rsplit('/').next().unwrap_or(a);
                    let out = match SHARED.with(|s| s.borrow().get(a).map(|d| d.len())) {
                        Some(n) => line('f', n, name),
                        None => line('d', 0, name),
                    };
                    return complete(0, out.into_bytes());
                }
                let pre = if a.is_empty() { String::new() } else { format!("{a}/") };
                let mut dirs = BTreeSet::new();
                let mut files = Vec::new();
                SHARED.with(|s| {
                    for (k, v) in s.borrow().iter() {
                        if let Some(rest) = k.strip_prefix(&pre) {
                            match rest.split_once('/') {
                                Some((d, _)) => { dirs.insert(d.to_string()); }
                                None => files.push(line('f', v.len(), rest)),
                            }
                        }
                    }
                });
                DIRS.with(|d| {
                    for p in d.borrow().iter() {
                        if let Some(rest) = p.strip_prefix(&pre) {
                            dirs.insert(rest.split('/').next().unwrap_or(rest).to_string());
                        }
                    }
                });
                let mut out: String = dirs.iter().map(|d| line('d', 0, d)).collect();
                out.extend(files);
                complete(0, out.into_bytes())
            }
            5 => {
                if exists(a) {
                    return complete(-4, vec![]);
                }
                DIRS.with(|d| d.borrow_mut().insert(a.to_string()));
                complete(0, vec![])
            }
            6 | 7 => {
                let to = String::from_utf8_lossy(b).into_owned();
                let Some(data) = SHARED.with(|s| s.borrow().get(a).cloned()) else { return complete(-1, vec![]) };
                if exists(&to) {
                    return complete(-4, vec![]);
                }
                SHARED.with(|s| {
                    let mut s = s.borrow_mut();
                    s.insert(to, data);
                    if op == 6 {
                        s.remove(a);
                    }
                });
                complete(0, vec![])
            }
            8 => {
                let Some(data) = SHARED.with(|s| s.borrow_mut().remove(a)) else { return complete(-1, vec![]) };
                let dest = format!(".lomtar/0-{}", a.rsplit('/').next().unwrap_or(a));
                SHARED.with(|s| s.borrow_mut().insert(dest.clone(), data));
                complete(0, dest.into_bytes())
            }
            9 => {
                SHARED.with(|s| s.borrow_mut().retain(|k, _| !k.starts_with(".lomtar/")));
                complete(0, vec![])
            }
            10 => {
                let id: u32 = std::str::from_utf8(b).ok().and_then(|t| t.parse().ok()).unwrap_or(0);
                let Some(items) = STAGED.with(|st| st.borrow_mut().remove(&id)) else { return complete(-1, vec![]) };
                let mut written: Vec<String> = Vec::new();
                let mut renamed: BTreeMap<String, String> = BTreeMap::new();
                for (rel, data) in items {
                    let (top, rest) = rel.split_once('/').map_or((rel.as_str(), ""), |(t, r)| (t, r));
                    let target_top = renamed.entry(top.to_string()).or_insert_with(|| {
                        let join = |n: &str| if a.is_empty() { n.to_string() } else { format!("{a}/{n}") };
                        let (stem, ext) = top.rsplit_once('.').map_or((top.to_string(), String::new()), |(s, e)| (s.to_string(), format!(".{e}")));
                        let mut cand = join(top);
                        let mut k = 2;
                        while exists(&cand) {
                            cand = join(&format!("{stem} ({k}){ext}"));
                            k += 1;
                        }
                        written.push(cand.clone());
                        cand
                    }).clone();
                    let full = if rest.is_empty() { target_top } else { format!("{target_top}/{rest}") };
                    match data {
                        Some(d) => { SHARED.with(|s| s.borrow_mut().insert(full, d)); }
                        None => { DIRS.with(|dd| dd.borrow_mut().insert(full)); }
                    }
                }
                complete(0, written.join("\n").into_bytes())
            }
            _ => complete(-2, vec![]),
        }
    }

    pub fn files_take(_id: u32) -> Vec<u8> { Vec::new() }

    /// A staged drop: relative paths with contents (`None` = a folder).
    type Staged = Vec<(String, Option<Vec<u8>>)>;
    thread_local! {
        static STAGED: RefCell<BTreeMap<u32, Staged>> = const { RefCell::new(BTreeMap::new()) };
    }
    /// Test helper: drops files onto the window (`None` data = an empty folder).
    /// Delivers the DROP event like the host and returns the drop id.
    pub fn test_drop(items: &[(&str, Option<&[u8]>)]) -> u32 {
        let id = STAGED.with(|st| st.borrow().keys().max().copied().unwrap_or(0) + 1);
        STAGED.with(|st| st.borrow_mut().insert(id, items.iter().map(|(p, d)| (p.to_string(), d.map(|d| d.to_vec()))).collect()));
        crate::files::on_drop(id, items.len() as u32);
        id
    }
    // No UI natively: dialogs answer what a test set, or are cancelled.
    thread_local! {
        /// The path the next open or save dialog answers (once); None: the user cancels.
        static DIALOG_ANSWER: RefCell<Option<String>> = const { RefCell::new(None) };
    }
    /// Makes the next open or save dialog answer this path, as if the user chose it (tests).
    pub fn test_dialog_answer(path: Option<&str>) {
        DIALOG_ANSWER.with(|d| *d.borrow_mut() = path.map(str::to_string));
    }
    fn dialog_answer() -> u32 {
        match DIALOG_ANSWER.with(|d| d.borrow_mut().take()) {
            Some(p) => complete(0, p.into_bytes()),
            None => complete(-6, vec![]),
        }
    }
    pub fn dialog_open(_filter: &str, _multi: bool) -> u32 { dialog_answer() }
    pub fn dialog_save(_name: &str, _filter: &str) -> u32 { dialog_answer() }
    pub fn open_with(path: &str) -> i32 { if SHARED.with(|s| s.borrow().contains_key(path)) { 0 } else { -1 } }

    thread_local! {
        static NOTIFIED: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
    }
    pub fn notify(title: &str, body: &str) { NOTIFIED.with(|n| n.borrow_mut().push((title.to_string(), body.to_string()))) }
    /// Notifications shown so far (and forgets them).
    pub fn test_take_notifications() -> Vec<(String, String)> { NOTIFIED.with(|n| std::mem::take(&mut *n.borrow_mut())) }

    thread_local! {
        /// The stub's alarms, in the order they were first set: (id, when, title, body).
        static ALARMS: RefCell<Vec<(String, String, String, String)>> = const { RefCell::new(Vec::new()) };
    }
    pub fn alarm_set(id: &str, when: &str, title: &str, body: &str) -> i32 {
        if id.is_empty() || id.len() > 200 || title.is_empty() || when.len() != 16 {
            return -2;
        }
        ALARMS.with(|a| {
            let mut a = a.borrow_mut();
            let item = (id.to_string(), when.to_string(), title.to_string(), body.to_string());
            match a.iter_mut().find(|x| x.0 == id) {
                Some(x) => *x = item,
                None => a.push(item),
            }
        });
        0
    }
    pub fn alarm_clear(id: &str) -> i32 {
        ALARMS.with(|a| a.borrow_mut().retain(|x| !id.is_empty() && x.0 != id));
        0
    }
    thread_local! {
        static LAUNCHED: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
    }
    pub fn app_launch(id: &str, text: &str) -> i32 {
        if id.is_empty() || id.len() > 64 || text.len() > 1000 {
            return -2;
        }
        LAUNCHED.with(|l| l.borrow_mut().push((id.to_string(), text.to_string())));
        0
    }
    thread_local! {
        static AUDIO: RefCell<Vec<(u32, f64, String)>> = const { RefCell::new(Vec::new()) };
    }
    pub fn audio_cmd(op: u32, num: f64, text: &str) -> i32 {
        if !(1..=7).contains(&op) || text.len() > 2000 {
            return -2;
        }
        AUDIO.with(|a| a.borrow_mut().push((op, num, text.to_string())));
        0
    }
    /// Sound commands sent so far: (op, number, text), and forgets them.
    pub fn test_take_audio() -> Vec<(u32, f64, String)> { AUDIO.with(|a| std::mem::take(&mut *a.borrow_mut())) }

    /// Apps launched so far, with their text (and forgets them).
    pub fn test_take_launched() -> Vec<(String, String)> { LAUNCHED.with(|l| std::mem::take(&mut *l.borrow_mut())) }
    /// The alarms set so far (tests).
    pub fn test_alarms() -> Vec<(String, String, String, String)> { ALARMS.with(|a| a.borrow().clone()) }
}

pub use imp::*;
