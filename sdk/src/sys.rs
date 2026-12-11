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
    pub fn clipboard_set(s: &str) { CLIPBOARD.with(|c| *c.borrow_mut() = s.to_string()) }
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

    /// Full access, no dialogs: enough to test app logic against the files API.
    pub fn files_request(op: u32, a: &str, b: &[u8]) -> u32 {
        let is_dir = |p: &str| p.is_empty() || DIRS.with(|d| d.borrow().contains(p))
            || SHARED.with(|s| s.borrow().keys().any(|k| k.starts_with(&format!("{p}/"))));
        let exists = |p: &str| SHARED.with(|s| s.borrow().contains_key(p)) || is_dir(p);
        match op {
            1 => match SHARED.with(|s| s.borrow().get(a).cloned()) {
                Some(d) => complete(0, d),
                None => complete(-1, vec![]),
            },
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
    /// No UI natively: dialogs are cancelled.
    pub fn dialog_open(_filter: &str, _multi: bool) -> u32 { complete(-6, vec![]) }
    pub fn dialog_save(_name: &str, _filter: &str) -> u32 { complete(-6, vec![]) }
    pub fn open_with(path: &str) -> i32 { if SHARED.with(|s| s.borrow().contains_key(path)) { 0 } else { -1 } }

    thread_local! {
        static NOTIFIED: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
    }
    pub fn notify(title: &str, body: &str) { NOTIFIED.with(|n| n.borrow_mut().push((title.to_string(), body.to_string()))) }
    /// Notifications shown so far (and forgets them).
    pub fn test_take_notifications() -> Vec<(String, String)> { NOTIFIED.with(|n| std::mem::take(&mut *n.borrow_mut())) }
}

pub use imp::*;
