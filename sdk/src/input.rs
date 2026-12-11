//! Input state collected from ABI events between two frames.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyCode {
    /// Printable character; see [`Key::ch`].
    Char,
    Backspace,
    Tab,
    Enter,
    Escape,
    PageUp,
    PageDown,
    End,
    Home,
    Left,
    Up,
    Right,
    Down,
    Delete,
}

impl KeyCode {
    pub(crate) fn from_abi(code: i32) -> Option<Self> {
        Some(match code {
            0 => KeyCode::Char,
            8 => KeyCode::Backspace,
            9 => KeyCode::Tab,
            13 => KeyCode::Enter,
            27 => KeyCode::Escape,
            33 => KeyCode::PageUp,
            34 => KeyCode::PageDown,
            35 => KeyCode::End,
            36 => KeyCode::Home,
            37 => KeyCode::Left,
            38 => KeyCode::Up,
            39 => KeyCode::Right,
            40 => KeyCode::Down,
            46 => KeyCode::Delete,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub code: KeyCode,
    pub ch: Option<char>,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

impl Key {
    /// True for Ctrl+<letter> (case-insensitive).
    pub fn is_ctrl(&self, letter: char) -> bool {
        self.ctrl && self.ch.map(|c| c.to_ascii_lowercase()) == Some(letter)
    }
    /// A character that should be inserted as text.
    ///
    /// Ctrl+letter is a shortcut, not text. But AltGr arrives as Ctrl+Alt on
    /// Windows (Hungarian layout: `@ { } [ ] \\ |` …), and macOS Option
    /// combinations arrive as Alt with a non-ASCII-alphanumeric character:
    /// both are real text.
    pub fn text(&self) -> Option<char> {
        let ch = self.ch.filter(|c| !c.is_control())?;
        let alt_gr = self.ctrl && self.alt;
        let option_char = self.alt && !self.ctrl && !ch.is_ascii_alphanumeric();
        let plain = !self.ctrl && !self.alt;
        (plain || alt_gr || option_char).then_some(ch)
    }
}

#[derive(Debug)]
pub struct Input {
    /// Current mouse position in window pixels.
    pub mouse: (i32, i32),
    pub mouse_inside: bool,
    /// Left button currently held.
    pub mouse_down: bool,
    /// Left button went down during this frame.
    pub pressed: bool,
    /// Left button went up during this frame.
    pub released: bool,
    /// Right button went down during this frame.
    pub right_pressed: bool,
    /// Where the last left press happened.
    pub press_pos: (i32, i32),
    /// The last press was a double click.
    pub double_click: bool,
    /// Accumulated wheel delta in pixels.
    pub wheel: (i32, i32),
    pub keys: Vec<Key>,
    /// Text pasted by the user during this frame.
    pub pasted: String,
    pub focused: bool,
    /// Files in the data folder changed from outside (e.g. drag & drop).
    pub fs_changed: bool,
    last_click: (f64, (i32, i32)),
}

impl Default for Input {
    fn default() -> Self {
        Input {
            mouse: (-1, -1),
            mouse_inside: false,
            mouse_down: false,
            pressed: false,
            released: false,
            right_pressed: false,
            press_pos: (-1, -1),
            double_click: false,
            wheel: (0, 0),
            keys: Vec::new(),
            pasted: String::new(),
            focused: true,
            fs_changed: false,
            last_click: (f64::NEG_INFINITY, (0, 0)),
        }
    }
}

impl Input {
    /// Applies one ABI event. `now` is in ms, used for double-click detection.
    pub fn apply(&mut self, kind: u32, a: i32, b: i32, c: i32, now: f64) {
        match kind {
            1 => {
                if let Some(code) = KeyCode::from_abi(a) {
                    let ch = if b > 0 { char::from_u32(b as u32) } else { None };
                    self.keys.push(Key { code, ch, ctrl: c & 1 != 0, shift: c & 2 != 0, alt: c & 4 != 0 });
                }
            }
            2 => {
                self.mouse = (a, b);
                self.mouse_inside = true;
                match c {
                    0 => {
                        let (t, (lx, ly)) = self.last_click;
                        self.double_click = now - t < 400.0 && (lx - a).abs() < 5 && (ly - b).abs() < 5;
                        self.last_click = if self.double_click { (f64::NEG_INFINITY, (a, b)) } else { (now, (a, b)) };
                        self.mouse_down = true;
                        self.pressed = true;
                        self.press_pos = (a, b);
                    }
                    2 => self.right_pressed = true,
                    _ => {}
                }
            }
            3 => {
                self.mouse = (a, b);
                if c == 0 {
                    self.mouse_down = false;
                    self.released = true;
                }
            }
            4 => {
                self.mouse = (a, b);
                self.mouse_inside = true;
                self.mouse_down = c & 1 != 0;
            }
            5 => {
                self.wheel.0 += a;
                self.wheel.1 += b;
            }
            6 => self.focused = a != 0,
            7 => self.fs_changed = true,
            8 => self.mouse_inside = false,
            _ => {}
        }
    }

    /// Clears per-frame state; keeps positions and held buttons.
    pub fn end_frame(&mut self) {
        self.pressed = false;
        self.released = false;
        self.right_pressed = false;
        self.double_click = false;
        self.wheel = (0, 0);
        self.keys.clear();
        self.pasted.clear();
        self.fs_changed = false;
    }

    pub fn hovered(&self, r: &crate::Rect) -> bool {
        self.mouse_inside && r.contains(self.mouse)
    }

    /// A full left click (press and release) happened inside `r` this frame.
    pub fn clicked(&self, r: &crate::Rect) -> bool {
        self.released && r.contains(self.mouse) && r.contains(self.press_pos)
    }

    /// Left button pressed inside `r` this frame (fires on mouse down).
    pub fn pressed_in(&self, r: &crate::Rect) -> bool {
        self.pressed && r.contains(self.press_pos)
    }

    /// Removes and returns all key events (so one widget can consume them).
    pub fn take_keys(&mut self) -> Vec<Key> {
        std::mem::take(&mut self.keys)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rect;

    #[test]
    fn click_and_double_click() {
        let mut i = Input::default();
        let r = Rect::new(0, 0, 10, 10);
        i.apply(2, 5, 5, 0, 1000.0);
        i.apply(3, 5, 5, 0, 1050.0);
        assert!(i.clicked(&r) && !i.double_click);
        i.end_frame();
        i.apply(2, 6, 5, 0, 1200.0);
        assert!(i.double_click);
        i.end_frame();
        i.apply(2, 6, 5, 0, 1300.0); // third press is not a double click again
        assert!(!i.double_click);
    }

    #[test]
    fn drag_out_is_not_click() {
        let mut i = Input::default();
        i.apply(2, 5, 5, 0, 0.0);
        i.apply(3, 50, 50, 0, 10.0);
        assert!(!i.clicked(&Rect::new(0, 0, 10, 10)));
    }

    #[test]
    fn keys() {
        let mut i = Input::default();
        i.apply(1, 0, 'ő' as i32, 0, 0.0);
        i.apply(1, 0, 'S' as i32, 1 | 2, 0.0);
        i.apply(1, 37, 0, 2, 0.0);
        assert_eq!(i.keys[0].text(), Some('ő'));
        assert!(i.keys[1].is_ctrl('s') && i.keys[1].text().is_none());
        assert_eq!(i.keys[2].code, KeyCode::Left);
        assert!(i.keys[2].shift);
    }

    #[test]
    fn alt_gr_and_option_are_text() {
        let key = |ch: char, mods: i32| {
            let mut i = Input::default();
            i.apply(1, 0, ch as i32, mods, 0.0);
            i.keys[0]
        };
        // Windows AltGr (Ctrl+Alt) on a Hungarian keyboard.
        for ch in ['@', '{', '}', '[', ']', '\\', '|', '€'] {
            assert_eq!(key(ch, 1 | 4).text(), Some(ch), "AltGr {ch}");
        }
        // macOS Option produces symbols.
        assert_eq!(key('@', 4).text(), Some('@'));
        // Shortcuts stay shortcuts.
        assert_eq!(key('s', 1).text(), None);
        assert!(key('s', 1).is_ctrl('s'));
        assert_eq!(key('f', 4).text(), None); // Alt+F (menu accelerator on Windows)
    }
}
