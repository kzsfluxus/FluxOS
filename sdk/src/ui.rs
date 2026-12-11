//! Small immediate-mode widgets. Call them every frame while drawing.

use crate::input::KeyCode;
use crate::{theme, Ctx, Rect};

/// A push button. Returns true when clicked this frame.
pub fn button(ctx: &mut Ctx, r: Rect, label: &str) -> bool {
    button_ex(ctx, r, label, false)
}

/// Like [`button`], drawn highlighted when `active` (e.g. a toggled tool).
pub fn button_ex(ctx: &mut Ctx, r: Rect, label: &str, active: bool) -> bool {
    let hovered = ctx.input.hovered(&r);
    let held = hovered && ctx.input.mouse_down && r.contains(ctx.input.press_pos);
    let bg = if held || active {
        theme::ACCENT_DIM
    } else if hovered {
        theme::BORDER
    } else {
        theme::PANEL_2
    };
    ctx.canvas.fill_rect(r, bg);
    ctx.canvas.stroke_rect(r, if active { theme::ACCENT } else { theme::BORDER });
    let saved = ctx.canvas.clip();
    ctx.canvas.set_clip(r.intersect(&saved));
    ctx.canvas.text_centered(r, label, theme::FONT, theme::FG);
    ctx.canvas.set_clip(saved);
    ctx.input.clicked(&r)
}

/// Width a button needs for `label`.
pub fn button_width(ctx: &mut Ctx, label: &str) -> i32 {
    ctx.canvas.text_width(label, theme::FONT) + 2 * theme::PAD + 4
}

/// Lays out buttons left-to-right inside `bar`; returns the index clicked.
pub fn toolbar(ctx: &mut Ctx, bar: Rect, labels: &[&str]) -> Option<usize> {
    ctx.canvas.fill_rect(bar, theme::PANEL);
    let mut x = bar.x + 4;
    let mut hit = None;
    for (i, l) in labels.iter().enumerate() {
        let w = button_width(ctx, l);
        if button(ctx, Rect::new(x, bar.y + 3, w, bar.h - 6), l) {
            hit = Some(i);
        }
        x += w + 4;
    }
    hit
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListEvent {
    Select(usize),
    Activate(usize), // double click
}

/// A scrollable list of rows. `scroll` is in pixels and owned by the caller.
pub fn list(
    ctx: &mut Ctx,
    r: Rect,
    items: &[String],
    selected: Option<usize>,
    scroll: &mut i32,
) -> Option<ListEvent> {
    let row = theme::ROW;
    let content = items.len() as i32 * row;
    if ctx.input.hovered(&r) {
        *scroll += ctx.input.wheel.1;
    }
    *scroll = (*scroll).clamp(0, (content - r.h).max(0));

    ctx.canvas.fill_rect(r, theme::PANEL);
    let saved = ctx.canvas.clip();
    ctx.canvas.set_clip(r.intersect(&saved));
    let mut ev = None;
    let first = (*scroll / row).max(0) as usize;
    for (i, item) in items.iter().enumerate().skip(first) {
        let y = r.y + i as i32 * row - *scroll;
        if y > r.bottom() {
            break;
        }
        let rr = Rect::new(r.x, y, r.w, row);
        if Some(i) == selected {
            ctx.canvas.fill_rect(rr, theme::ACCENT_DIM);
        } else if ctx.input.hovered(&rr) {
            ctx.canvas.fill_rect(rr, theme::PANEL_2);
        }
        let th = ctx.canvas.line_height(theme::FONT);
        ctx.canvas.text_fit(rr.x + theme::PAD, y + (row - th) / 2, item, rr.w - 2 * theme::PAD, theme::FONT, theme::FG);
        if ctx.input.pressed_in(&rr) && r.contains(ctx.input.press_pos) {
            ev = Some(if ctx.input.double_click { ListEvent::Activate(i) } else { ListEvent::Select(i) });
        }
    }
    ctx.canvas.set_clip(saved);
    ev
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldEvent {
    None,
    Changed,
    Submit,
    Cancel,
}

/// Single-line text input.
#[derive(Debug, Default, Clone)]
pub struct TextField {
    chars: Vec<char>,
    cursor: usize,
    scroll: usize,
}

impl TextField {
    pub fn new(initial: &str) -> Self {
        let chars: Vec<char> = initial.chars().collect();
        let cursor = chars.len();
        TextField { chars, cursor, scroll: 0 }
    }

    pub fn text(&self) -> String {
        self.chars.iter().collect()
    }

    pub fn set_text(&mut self, s: &str) {
        *self = TextField::new(s);
    }

    /// Consumes key events and pasted text from the frame's input.
    pub fn handle(&mut self, ctx: &mut Ctx) -> FieldEvent {
        let mut ev = FieldEvent::None;
        let pasted = std::mem::take(&mut ctx.input.pasted);
        for c in pasted.chars().filter(|c| !c.is_control()) {
            self.chars.insert(self.cursor, c);
            self.cursor += 1;
            ev = FieldEvent::Changed;
        }
        for k in ctx.input.take_keys() {
            match k.code {
                KeyCode::Enter => return FieldEvent::Submit,
                KeyCode::Escape => return FieldEvent::Cancel,
                KeyCode::Backspace if self.cursor > 0 => {
                    self.cursor -= 1;
                    self.chars.remove(self.cursor);
                    ev = FieldEvent::Changed;
                }
                KeyCode::Delete if self.cursor < self.chars.len() => {
                    self.chars.remove(self.cursor);
                    ev = FieldEvent::Changed;
                }
                KeyCode::Left => self.cursor = self.cursor.saturating_sub(1),
                KeyCode::Right => self.cursor = (self.cursor + 1).min(self.chars.len()),
                KeyCode::Home => self.cursor = 0,
                KeyCode::End => self.cursor = self.chars.len(),
                KeyCode::Char => {
                    if let Some(c) = k.text() {
                        self.chars.insert(self.cursor, c);
                        self.cursor += 1;
                        ev = FieldEvent::Changed;
                    }
                }
                _ => {}
            }
        }
        ev
    }

    pub fn draw(&mut self, ctx: &mut Ctx, r: Rect, focused: bool) {
        ctx.canvas.fill_rect(r, theme::BG);
        ctx.canvas.stroke_rect(r, if focused { theme::ACCENT } else { theme::BORDER });
        let cw = ctx.canvas.char_width(theme::FONT);
        let visible = (((r.w - 2 * theme::PAD) as f32 / cw).floor() as usize).max(1);
        if self.cursor < self.scroll {
            self.scroll = self.cursor;
        } else if self.cursor >= self.scroll + visible {
            self.scroll = self.cursor + 1 - visible;
        }
        let shown: String = self.chars.iter().skip(self.scroll).take(visible).collect();
        let th = ctx.canvas.line_height(theme::FONT);
        let ty = r.y + (r.h - th) / 2;
        ctx.canvas.text(r.x + theme::PAD, ty, &shown, theme::FONT, theme::FG);
        if focused {
            let cx = r.x + theme::PAD + ((self.cursor - self.scroll) as f32 * cw).round() as i32;
            ctx.canvas.fill_rect(Rect::new(cx, ty, 2, th), theme::ACCENT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_field_editing() {
        let mut ctx = Ctx::new_for_test(200, 100);
        let mut f = TextField::new("ab");
        ctx.input.apply(1, 37, 0, 0, 0.0); // Left
        ctx.input.apply(1, 0, 'ő' as i32, 0, 0.0);
        assert_eq!(f.handle(&mut ctx), FieldEvent::Changed);
        assert_eq!(f.text(), "aőb");
        ctx.input.apply(1, 8, 0, 0, 0.0); // Backspace
        ctx.input.apply(1, 13, 0, 0, 0.0); // Enter
        assert_eq!(f.handle(&mut ctx), FieldEvent::Submit);
        assert_eq!(f.text(), "ab");
    }

    #[test]
    fn button_click() {
        let mut ctx = Ctx::new_for_test(200, 100);
        let r = Rect::new(10, 10, 50, 20);
        ctx.input.apply(2, 20, 20, 0, 0.0);
        ctx.input.apply(3, 20, 20, 0, 1.0);
        assert!(button(&mut ctx, r, "OK"));
    }
}
