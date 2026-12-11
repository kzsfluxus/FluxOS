//! The FluxOS look for egui apps: the host's palette (host.css), larger type
//! and more breathing room than egui's defaults. Applied by [`crate::new_context`].

use egui::{Color32, CornerRadius, FontFamily, FontId, Margin, Stroke, TextStyle, Theme, Vec2};

/// The host palette (keep in sync with `host/host.css`).
pub mod palette {
    use egui::Color32;
    pub const BG: Color32 = Color32::from_rgb(0x1e, 0x21, 0x27);
    pub const PANEL: Color32 = Color32::from_rgb(0x2a, 0x2e, 0x36);
    pub const PANEL_2: Color32 = Color32::from_rgb(0x35, 0x3a, 0x44);
    pub const BORDER: Color32 = Color32::from_rgb(0x44, 0x4a, 0x55);
    pub const FG: Color32 = Color32::from_rgb(0xe6, 0xe6, 0xe6);
    pub const MUTED: Color32 = Color32::from_rgb(0x9a, 0xa3, 0xae);
    pub const ACCENT: Color32 = Color32::from_rgb(0x5f, 0xa8, 0xd3);
    pub const ACCENT_LIGHT: Color32 = Color32::from_rgb(0x9a, 0xd1, 0xee);
    pub const ACCENT_DIM: Color32 = Color32::from_rgb(0x2f, 0x55, 0x6e);
    /// Text on an ACCENT fill.
    pub const ON_ACCENT: Color32 = Color32::from_rgb(0x0b, 0x1a, 0x24);
    pub const DANGER: Color32 = Color32::from_rgb(0xd9, 0x53, 0x4f);
    pub const WARN: Color32 = Color32::from_rgb(0xf0, 0xad, 0x4e);
}

use palette::*;

/// Type sizes in points.
pub const BODY: f32 = 15.0;
pub const SMALL: f32 = 12.5;
pub const HEADING: f32 = 20.0;
pub const MONO: f32 = 14.0;

const RADIUS: u8 = 6;

/// Applies the FluxOS style (always dark, like the host).
pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(Theme::Dark);
    ctx.style_mut_of(Theme::Dark, style);
}

/// Mutates an egui `Style` into the FluxOS style.
pub fn style(s: &mut egui::Style) {
    s.text_styles = [
        (TextStyle::Small, FontId::new(SMALL, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(BODY, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(BODY, FontFamily::Proportional)),
        (TextStyle::Heading, FontId::new(HEADING, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(MONO, FontFamily::Monospace)),
    ]
    .into();

    let sp = &mut s.spacing;
    sp.item_spacing = Vec2::new(8.0, 7.0);
    sp.button_padding = Vec2::new(12.0, 6.0);
    sp.interact_size = Vec2::new(40.0, 28.0);
    sp.window_margin = Margin::same(12);
    sp.menu_margin = Margin::same(8);
    sp.indent = 20.0;
    sp.combo_height = 260.0;

    let v = &mut s.visuals;
    v.dark_mode = true;
    v.override_text_color = None;
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    v.extreme_bg_color = Color32::from_rgb(0x16, 0x18, 0x1d); // text fields, scroll troughs
    v.faint_bg_color = Color32::from_rgb(0x23, 0x27, 0x2e); // table stripes
    v.hyperlink_color = ACCENT_LIGHT;
    v.warn_fg_color = WARN;
    v.error_fg_color = DANGER;
    v.selection.bg_fill = ACCENT_DIM;
    v.selection.stroke = Stroke::new(1.0, ACCENT_LIGHT);
    v.text_cursor.stroke = Stroke::new(2.0, ACCENT);

    let r = CornerRadius::same(RADIUS);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = BG;
    w.noninteractive.weak_bg_fill = BG;
    w.noninteractive.bg_stroke = Stroke::new(1.0, PANEL_2); // separators, frames
    w.noninteractive.fg_stroke = Stroke::new(1.0, FG);
    w.noninteractive.corner_radius = r;

    w.inactive.bg_fill = PANEL_2;
    w.inactive.weak_bg_fill = PANEL_2;
    w.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    w.inactive.fg_stroke = Stroke::new(1.0, FG);
    w.inactive.corner_radius = r;

    w.hovered.bg_fill = BORDER;
    w.hovered.weak_bg_fill = BORDER;
    w.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
    w.hovered.fg_stroke = Stroke::new(1.5, Color32::WHITE);
    w.hovered.corner_radius = r;
    w.hovered.expansion = 0.0;

    w.active.bg_fill = ACCENT_DIM;
    w.active.weak_bg_fill = ACCENT_DIM;
    w.active.bg_stroke = Stroke::new(1.0, ACCENT_LIGHT);
    w.active.fg_stroke = Stroke::new(1.5, Color32::WHITE);
    w.active.corner_radius = r;
    w.active.expansion = 0.0;

    w.open.bg_fill = PANEL_2;
    w.open.weak_bg_fill = PANEL_2;
    w.open.bg_stroke = Stroke::new(1.0, ACCENT);
    w.open.fg_stroke = Stroke::new(1.0, FG);
    w.open.corner_radius = r;

    v.table.header_fill = PANEL;
    v.table.stripe_fill = Some(v.faint_bg_color);
    v.table.selected_row_fill = Some(ACCENT_DIM);
}

/// A button filled with the accent color, for the one main action of a view.
pub fn primary_button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text.into()).color(ON_ACCENT).strong()).fill(ACCENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applies_to_the_dark_style() {
        let ctx = egui::Context::default();
        apply(&ctx);
        let s = ctx.style_of(Theme::Dark);
        assert_eq!(s.visuals.panel_fill, BG);
        assert_eq!(s.text_styles[&TextStyle::Body].size, BODY);
        assert_eq!(ctx.theme(), Theme::Dark);
    }
}
