//! The archive as a folder tree, and what to do to extract part of it.
//!
//! Every entry is placed by its safe path (`zip::safe_path`): names that would
//! climb out of the target folder, symbolic links and entries we cannot unpack
//! are kept aside and reported, never extracted.

use fluxos_office::zip::{safe_path, Info};
use std::collections::BTreeMap;

/// Most we unpack in one go (declared sizes; each entry is also checked while inflating).
pub const MAX_TOTAL: u64 = 2 * 1024 * 1024 * 1024;

/// Why an entry is left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    /// Its path leaves the target folder ("../", nothing usable left).
    UnsafePath,
    SymbolicLink,
    /// A compression method other than stored or deflated.
    Unsupported,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub name: String,
    /// Path inside the archive (safe form, "/"-separated).
    pub path: String,
    pub is_dir: bool,
    /// For a folder: everything in it.
    pub size: u64,
    pub compressed: u64,
    pub modified: Option<(i32, u32, u32, u32, u32)>,
    /// For a folder: files in it, recursively.
    pub files: usize,
}

/// One step of an extraction, relative to the target folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Task {
    Dir(String),
    /// Entry index in the archive, and where it goes.
    File(usize, String),
}

#[derive(Default)]
pub struct Tree {
    /// Safe path → entry index, for files.
    files: BTreeMap<String, usize>,
    /// Every folder, explicit or implied by a file's path.
    dirs: BTreeMap<String, Option<usize>>,
    pub entries: Vec<Info>,
    /// Left out: original name and why.
    pub skipped: Vec<(String, Skip)>,
}

fn parent(path: &str) -> &str {
    path.rfind('/').map(|i| &path[..i]).unwrap_or("")
}

fn base(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

impl Tree {
    pub fn new(entries: Vec<Info>) -> Self {
        let mut t = Tree::default();
        for (i, e) in entries.iter().enumerate() {
            let skip = if e.symlink {
                Some(Skip::SymbolicLink)
            } else if !e.supported && !e.is_dir {
                Some(Skip::Unsupported)
            } else {
                None
            };
            let path = safe_path(&e.name);
            match (skip, path) {
                (Some(why), _) => t.skipped.push((e.name.clone(), why)),
                (None, None) => t.skipped.push((e.name.clone(), Skip::UnsafePath)),
                (None, Some(p)) => {
                    // A file and a folder with the same name: the first one wins.
                    if t.files.contains_key(&p) || (!e.is_dir && t.dirs.contains_key(&p)) {
                        t.skipped.push((e.name.clone(), Skip::UnsafePath));
                        continue;
                    }
                    let mut d = parent(&p).to_string();
                    while !d.is_empty() {
                        t.dirs.entry(d.clone()).or_insert(None);
                        d = parent(&d).to_string();
                    }
                    if e.is_dir {
                        t.dirs.insert(p, Some(i));
                    } else {
                        t.files.insert(p, i);
                    }
                }
            }
        }
        // A file that later turned out to be a folder's name too: keep the folder.
        let clash: Vec<String> = t.files.keys().filter(|f| t.dirs.contains_key(*f)).cloned().collect();
        for f in clash {
            let i = t.files.remove(&f).unwrap();
            t.skipped.push((entries[i].name.clone(), Skip::UnsafePath));
        }
        t.entries = entries;
        t
    }

    pub fn is_dir(&self, path: &str) -> bool {
        path.is_empty() || self.dirs.contains_key(path)
    }

    fn under<'a, V>(map: &'a BTreeMap<String, V>, dir: &str) -> impl Iterator<Item = (&'a String, &'a V)> {
        let prefix = if dir.is_empty() { String::new() } else { format!("{dir}/") };
        map.range(prefix.clone()..).take_while(move |(k, _)| k.starts_with(&prefix))
    }

    /// Files in `dir`, recursively: (count, size, compressed).
    fn totals(&self, dir: &str) -> (usize, u64, u64) {
        Self::under(&self.files, dir).fold((0, 0, 0), |(n, s, c), (_, &i)| {
            (n + 1, s + self.entries[i].size as u64, c + self.entries[i].compressed as u64)
        })
    }

    /// The archive as a whole: (folders, files, size, compressed).
    pub fn summary(&self) -> (usize, usize, u64, u64) {
        let (n, s, c) = self.totals("");
        (self.dirs.len(), n, s, c)
    }

    /// What is directly in `dir`: folders first, then files, by name.
    pub fn children(&self, dir: &str) -> Vec<Row> {
        let mut rows: Vec<Row> = Self::under(&self.dirs, dir)
            .filter(|(k, _)| parent(k) == dir)
            .map(|(k, &i)| {
                let (files, size, compressed) = self.totals(k);
                Row {
                    name: base(k).to_string(),
                    path: k.clone(),
                    is_dir: true,
                    size,
                    compressed,
                    modified: i.and_then(|i| self.entries[i].modified),
                    files,
                }
            })
            .collect();
        let mut files: Vec<Row> = Self::under(&self.files, dir)
            .filter(|(k, _)| parent(k) == dir)
            .map(|(k, &i)| {
                let e = &self.entries[i];
                Row {
                    name: base(k).to_string(),
                    path: k.clone(),
                    is_dir: false,
                    size: e.size as u64,
                    compressed: e.compressed as u64,
                    modified: e.modified,
                    files: 1,
                }
            })
            .collect();
        let key = |r: &Row| r.name.to_lowercase();
        rows.sort_by_key(key);
        files.sort_by_key(key);
        rows.extend(files);
        rows
    }

    /// The steps to extract `paths` (files or folders), keeping their place
    /// relative to `from` (the folder shown). Folders come before their content.
    pub fn plan(&self, paths: &[String], from: &str) -> Vec<Task> {
        let rel = |p: &str| -> String {
            if from.is_empty() {
                p.to_string()
            } else {
                p.strip_prefix(&format!("{from}/")).unwrap_or(p).to_string()
            }
        };
        let mut tasks = Vec::new();
        for p in paths {
            if self.is_dir(p) {
                if !p.is_empty() {
                    tasks.push(Task::Dir(rel(p)));
                }
                tasks.extend(Self::under(&self.dirs, p).map(|(k, _)| Task::Dir(rel(k))));
                tasks.extend(Self::under(&self.files, p).map(|(k, &i)| Task::File(i, rel(k))));
            } else if let Some(&i) = self.files.get(p) {
                tasks.push(Task::File(i, rel(p)));
            }
        }
        tasks.dedup();
        tasks
    }

    /// Declared size of the files a plan writes.
    pub fn plan_size(&self, tasks: &[Task]) -> u64 {
        tasks.iter().map(|t| if let Task::File(i, _) = t { self.entries[*i].size as u64 } else { 0 }).sum()
    }
}

/// "name", "name (2)", "name (3)"… for the n-th try (n from 1).
pub fn numbered(name: &str, n: u32) -> String {
    if n <= 1 {
        name.to_string()
    } else {
        format!("{name} ({n})")
    }
}

/// The archive's name without ".zip" (the folder it is extracted into).
pub fn stem(path: &str) -> String {
    let b = base(path);
    let s = match b.rfind('.') {
        Some(i) if i > 0 => &b[..i],
        _ => b,
    };
    safe_path(s).map(|p| p.replace('/', "_")).unwrap_or_else(|| "zip".into())
}

/// Joins a folder ("" for the documents' root) and a relative path.
pub fn join(dir: &str, rel: &str) -> String {
    match (dir.is_empty(), rel.is_empty()) {
        (true, _) => rel.to_string(),
        (_, true) => dir.to_string(),
        _ => format!("{dir}/{rel}"),
    }
}

pub fn parent_of(path: &str) -> &str {
    parent(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fluxos_office::zip::{Archive, Writer};

    fn tree() -> Tree {
        let mut w = Writer::new();
        w.add("Könyvtár/éves jelentés.txt", b"jelentes jelentes jelentes", true);
        w.add("Könyvtár/Képek/borító.png", b"png", false);
        w.add("Könyvtár/Képek/", b"", false);
        w.add("olvass el.txt", b"hello", false);
        w.add("../../kifelé.txt", b"x", false);
        w.add("/abszolút.txt", b"y", false);
        Tree::new(Archive::open(w.finish()).unwrap().entries())
    }

    #[test]
    fn folders_come_first_and_implied_folders_exist() {
        let t = tree();
        let root = t.children("");
        let names: Vec<_> = root.iter().map(|r| (r.name.as_str(), r.is_dir)).collect();
        assert_eq!(names, vec![("Könyvtár", true), ("abszolút.txt", false), ("olvass el.txt", false)]);
        assert_eq!((root[0].files, root[0].size), (2, 26 + 3));
        let inner: Vec<_> = t.children("Könyvtár").into_iter().map(|r| r.path).collect();
        assert_eq!(inner, vec!["Könyvtár/Képek", "Könyvtár/éves jelentés.txt"]);
        assert_eq!(t.skipped, vec![("../../kifelé.txt".to_string(), Skip::UnsafePath)]);
        let (dirs, files, size, _) = t.summary();
        assert_eq!((dirs, files, size), (2, 4, 26 + 3 + 5 + 1));
    }

    #[test]
    fn plans_keep_places_relative_to_the_folder_shown() {
        let t = tree();
        let all = t.plan(&[String::new()], "");
        assert_eq!(all.iter().filter(|x| matches!(x, Task::File(..))).count(), 4);
        assert!(all.contains(&Task::Dir("Könyvtár/Képek".into())));
        let p = t.plan(&["Könyvtár/Képek".to_string(), "Könyvtár/éves jelentés.txt".to_string()], "Könyvtár");
        assert_eq!(p[0], Task::Dir("Képek".into()));
        assert!(matches!(&p[1], Task::File(_, r) if r == "Képek/borító.png"));
        assert!(matches!(&p[2], Task::File(_, r) if r == "éves jelentés.txt"));
        assert_eq!(t.plan_size(&p), 29);
    }

    #[test]
    fn names() {
        assert_eq!(numbered("Képek", 1), "Képek");
        assert_eq!(numbered("Képek", 3), "Képek (3)");
        assert_eq!(stem("@downloads/fotók 2026.zip"), "fotók 2026");
        assert_eq!(stem("x.tar.zip"), "x.tar");
        assert_eq!(stem(".zip"), ".zip");
        assert_eq!(join("", "a"), "a");
        assert_eq!(join("Dok", "a/b"), "Dok/a/b");
    }

    #[test]
    fn a_file_and_a_folder_of_the_same_name() {
        let mut w = Writer::new();
        w.add("a", b"file", false);
        w.add("a/b.txt", b"in folder", false);
        let t = Tree::new(Archive::open(w.finish()).unwrap().entries());
        assert!(t.is_dir("a"));
        assert_eq!(t.skipped, vec![("a".to_string(), Skip::UnsafePath)]);
    }
}
