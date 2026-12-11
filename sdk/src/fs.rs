//! Access to the app's own data folder (`data/<app-id>/` on the drive).
//! Paths are relative, `/`-separated; `..` and absolute paths are rejected by the host.

use crate::sys;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FsError {
    InvalidPath,
    Io,
}

/// All file paths in the app's data folder, sorted.
pub fn list() -> Vec<String> {
    let s = sys::fs_list();
    let mut v: Vec<String> = s.split('\n').filter(|l| !l.is_empty()).map(str::to_string).collect();
    v.sort();
    v
}

pub fn read(path: &str) -> Option<Vec<u8>> {
    sys::fs_read(path)
}

pub fn read_string(path: &str) -> Option<String> {
    read(path).map(|b| String::from_utf8_lossy(&b).into_owned())
}

pub fn exists(path: &str) -> bool {
    read(path).is_some()
}

pub fn write(path: &str, data: &[u8]) -> Result<(), FsError> {
    match sys::fs_write(path, data) {
        0 => Ok(()),
        -2 => Err(FsError::InvalidPath),
        _ => Err(FsError::Io),
    }
}

pub fn delete(path: &str) -> bool {
    sys::fs_delete(path) == 0
}

/// File name part of a path (`"a/b.txt"` → `"b.txt"`).
pub fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Lower-cased extension without the dot, if any.
pub fn extension(path: &str) -> Option<String> {
    let name = file_name(path);
    let i = name.rfind('.')?;
    if i == 0 {
        return None;
    }
    Some(name[i + 1..].to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_list() {
        write("b.txt", b"2").unwrap();
        write("a/c.txt", "ő".as_bytes()).unwrap();
        assert_eq!(list(), vec!["a/c.txt", "b.txt"]);
        assert_eq!(read_string("a/c.txt").as_deref(), Some("ő"));
        assert!(delete("b.txt"));
        assert!(!delete("b.txt"));
        assert_eq!(read("b.txt"), None);
    }

    #[test]
    fn names() {
        assert_eq!(file_name("x/y/Kép.JPG"), "Kép.JPG");
        assert_eq!(extension("x/y/Kép.JPG").as_deref(), Some("jpg"));
        assert_eq!(extension(".rejtett"), None);
        assert_eq!(extension("nincs"), None);
    }
}
