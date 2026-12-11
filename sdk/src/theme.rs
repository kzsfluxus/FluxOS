//! Shared colors and sizes so apps look like one system.

use crate::Color;

pub const BG: Color = Color::rgb(0x1e, 0x21, 0x27);
pub const PANEL: Color = Color::rgb(0x2a, 0x2e, 0x36);
pub const PANEL_2: Color = Color::rgb(0x35, 0x3a, 0x44);
pub const BORDER: Color = Color::rgb(0x44, 0x4a, 0x55);
pub const FG: Color = Color::rgb(0xe6, 0xe6, 0xe6);
pub const MUTED: Color = Color::rgb(0x9a, 0xa3, 0xae);
pub const ACCENT: Color = Color::rgb(0x5f, 0xa8, 0xd3);
pub const ACCENT_DIM: Color = Color::rgb(0x2f, 0x55, 0x6e);
pub const SELECTION: Color = Color::rgba(0x5f, 0xa8, 0xd3, 0x60);
pub const DANGER: Color = Color::rgb(0xd9, 0x53, 0x4f);

pub const FONT: f32 = 14.0;
pub const FONT_SMALL: f32 = 12.0;
pub const FONT_LARGE: f32 = 18.0;
pub const ROW: i32 = 26;
pub const PAD: i32 = 8;
