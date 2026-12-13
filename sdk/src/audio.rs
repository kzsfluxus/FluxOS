//! Sound (ABI v2, Z3c): each window has one player in the host. The browser
//! decodes (MP3, AAC/M4A, Ogg Vorbis/Opus, FLAC, WAV); the host opens the file
//! itself, so the data does not pass through the app. Playing needs no
//! permission beyond reading the file.
//!
//! Commands return at once; what happens arrives later as events (kind 13),
//! collected here: call [`take_events`] every frame. The host wakes the app
//! with a frame for every event but `Time`, even when the window is minimized
//! or the tab is in the background, so a playlist can go on.
//!
//! The media keys (keyboard, the system's media panel, headphones) act on the
//! window that played last; they arrive as [`Event::Key`]. When the window
//! closes, the sound stops. Sound from the vault stops when the vault locks
//! (`Error(Locked)`).

use crate::files::Error;
use std::cell::RefCell;

mod op {
    pub const LOAD: u32 = 1;
    pub const PLAY: u32 = 2;
    pub const PAUSE: u32 = 3;
    pub const STOP: u32 = 4;
    pub const SEEK: u32 = 5;
    pub const VOLUME: u32 = 6;
    pub const META: u32 = 7;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKey {
    Play,
    Pause,
    Next,
    Previous,
    /// Jump to this position (ms).
    Seek(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// The track can play; its length (0 if unknown, e.g. a stream).
    Loaded { duration_ms: u32 },
    Playing,
    Paused,
    /// About four times a second while playing, and after a seek.
    Time { position_ms: u32, duration_ms: u32 },
    Ended,
    /// NotFound, Denied, Locked; InvalidPath when the browser cannot decode it
    /// (or refused to start playing without a click first: Denied).
    Error(Error),
    Key(MediaKey),
}

thread_local! {
    static EVENTS: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
}

/// Called by the runtime for event kind 13.
pub fn on_event(kind: i32, b: i32, c: i32) {
    let ms = |v: i32| v.max(0) as u32;
    let ev = match kind {
        1 => Event::Loaded { duration_ms: ms(b) },
        2 => Event::Playing,
        3 => Event::Paused,
        4 => Event::Time { position_ms: ms(b), duration_ms: ms(c) },
        5 => Event::Ended,
        6 => Event::Error(Error::from_status(b)),
        7 => Event::Key(match b {
            1 => MediaKey::Play,
            2 => MediaKey::Pause,
            3 => MediaKey::Next,
            4 => MediaKey::Previous,
            5 => MediaKey::Seek(ms(c)),
            _ => return,
        }),
        _ => return,
    };
    EVENTS.with(|e| e.borrow_mut().push(ev));
}

/// The events since the last call, oldest first.
pub fn take_events() -> Vec<Event> {
    EVENTS.with(|e| std::mem::take(&mut *e.borrow_mut()))
}

fn cmd(op: u32, num: f64, text: &str) -> Result<(), Error> {
    match crate::sys::audio_cmd(op, num, text) {
        0 => Ok(()),
        s => Err(Error::from_status(s)),
    }
}

/// Opens a file of the shared space for playing (replaces the current track,
/// stopped). `Loaded` or `Error` follows.
pub fn load(path: &str) -> Result<(), Error> {
    cmd(op::LOAD, 0.0, path)
}

pub fn play() {
    let _ = cmd(op::PLAY, 0.0, "");
}

pub fn pause() {
    let _ = cmd(op::PAUSE, 0.0, "");
}

/// Stops and lets go of the track.
pub fn stop() {
    let _ = cmd(op::STOP, 0.0, "");
}

pub fn seek(seconds: f64) {
    let _ = cmd(op::SEEK, seconds.max(0.0), "");
}

/// 0.0 – 1.0.
pub fn set_volume(volume: f32) {
    let _ = cmd(op::VOLUME, volume.clamp(0.0, 1.0) as f64, "");
}

/// What the system's media panel shows for this window's track.
pub fn set_metadata(title: &str, artist: &str, album: &str) {
    let clean = |s: &str| s.replace('\n', " ");
    let _ = cmd(op::META, 0.0, &format!("{}\n{}\n{}", clean(title), clean(artist), clean(album)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_and_commands() {
        on_event(1, 183_000, 0);
        on_event(4, 1500, 183_000);
        on_event(6, -8, 0);
        on_event(7, 5, 42_000);
        on_event(7, 9, 0); // unknown key: dropped
        assert_eq!(
            take_events(),
            vec![
                Event::Loaded { duration_ms: 183_000 },
                Event::Time { position_ms: 1500, duration_ms: 183_000 },
                Event::Error(Error::Locked),
                Event::Key(MediaKey::Seek(42_000)),
            ]
        );
        assert!(take_events().is_empty());
        load("Zene/dal.mp3").unwrap();
        set_volume(1.5);
        set_metadata("Cím\nmásik sor", "Előadó", "");
        assert_eq!(
            crate::sys::test_take_audio(),
            vec![(1, 0.0, "Zene/dal.mp3".into()), (6, 1.0, String::new()), (7, 0.0, "Cím másik sor\nElőadó\n".into())]
        );
    }

    #[test]
    fn range_reads() {
        crate::sys::test_put_shared("r.bin", b"0123456789");
        let get = |off: i64, len: u32| {
            let mut p = crate::files::read_range("r.bin", off, len);
            p.poll().expect("the stub answers at once")
        };
        assert_eq!(get(2, 3).unwrap(), b"234");
        assert_eq!(get(-3, 100).unwrap(), b"789");
        assert_eq!(get(8, 100).unwrap(), b"89");
        assert_eq!(get(50, 4).unwrap(), b"");
        assert_eq!(get(0, 17 * 1024 * 1024), Err(Error::InvalidPath));
        assert_eq!(crate::files::read_range("nincs.bin", 0, 4).poll().unwrap(), Err(Error::NotFound));
    }
}
