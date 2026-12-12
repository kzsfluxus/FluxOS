//! Számológép — the first FluxOS app on the egui SDK.
//!
//! Type an expression (or use the keypad) and press Enter. Results use the
//! decimal mark of the interface language (both `,` and `.` are read); the previous result is available as `ans`.
//! History is kept in the app's data folder (`data/calculator/history.txt`).

pub mod expr;

use egui::{Align, FontFamily, FontId, Key, Layout, RichText, Sense, TextEdit, Vec2};
use expr::{eval, format, format_grouped, Angle, Error};
use fluxos_egui::theme::palette;
use fluxos_egui::i18n::{self, Catalog, Lang};
use fluxos_egui::{data, sys, t, EguiApp};

pub const CATALOGS: [Catalog; 3] = [
    Catalog { lang: Lang::En, text: include_str!("../lang/en.txt") },
    Catalog { lang: Lang::De, text: include_str!("../lang/de.txt") },
    Catalog { lang: Lang::Fr, text: include_str!("../lang/fr.txt") },
];

const HISTORY_FILE: &str = "history.txt";
const HISTORY_MAX: usize = 50;
const GAP: f32 = 6.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub expr: String,
    /// Formatted for re-entry (the language's decimal mark, no grouping).
    pub result: String,
}

pub struct Calculator {
    pub input: String,
    pub angle: Angle,
    pub scientific: bool,
    pub ans: f64,
    pub history: Vec<Entry>,
    pub error: Option<Error>,
    /// The window title last sent (it follows the language).
    title: &'static str,
    /// After "=", typing a number starts over; an operator continues the result.
    just_evaluated: bool,
    move_cursor_to_end: bool,
}

/// What a keypad key does.
enum Key2 {
    Insert(&'static str),
    Clear,
    Back,
    Equals,
    Reciprocal,
}

/// (label, action). Labels are what users know; inserted text is what the parser reads.
const BASIC: [[(&str, &str); 4]; 5] = [
    [("C", "\u{1}C"), ("←", "\u{1}B"), ("%", "%"), ("÷", "÷")],
    [("7", "7"), ("8", "8"), ("9", "9"), ("×", "×")],
    [("4", "4"), ("5", "5"), ("6", "6"), ("−", "−")],
    [("1", "1"), ("2", "2"), ("3", "3"), ("+", "+")],
    [("(", "("), ("0", "0"), (",", ","), (")", ")")],
];
const SCIENTIFIC: [[(&str, &str); 4]; 4] = [
    [("sin", "sin("), ("cos", "cos("), ("tan", "tan("), ("√", "√")],
    [("asin", "asin("), ("acos", "acos("), ("atan", "atan("), ("x²", "^2")],
    [("ln", "ln("), ("log", "log("), ("π", "π"), ("e", "e")],
    [("n!", "!"), ("abs", "abs("), ("1/x", "\u{1}R"), ("exp", "exp(")],
];

fn action(code: &'static str) -> Key2 {
    match code {
        "\u{1}C" => Key2::Clear,
        "\u{1}B" => Key2::Back,
        "\u{1}R" => Key2::Reciprocal,
        "=" => Key2::Equals,
        s => Key2::Insert(s),
    }
}

/// Text that continues an expression (an operator) rather than starting a new one.
fn continues(s: &str) -> bool {
    matches!(s.chars().next(), Some('+' | '−' | '-' | '×' | '÷' | '%' | '^' | '!'))
}

impl Calculator {
    pub fn new_state() -> Self {
        let mut c = Calculator {
            input: String::new(),
            angle: Angle::Deg,
            scientific: false,
            ans: 0.0,
            history: Vec::new(),
            error: None,
            just_evaluated: false,
            move_cursor_to_end: true,
            title: "",
        };
        c.load_history();
        c
    }

    fn load_history(&mut self) {
        let Some(text) = data::read_string(HISTORY_FILE) else { return };
        self.history = text
            .lines()
            .filter_map(|l| l.split_once('\t'))
            .map(|(e, r)| Entry { expr: e.to_string(), result: r.to_string() })
            .collect();
        if let Some(last) = self.history.last() {
            self.ans = eval(&last.result, Angle::Rad, 0.0).unwrap_or(0.0);
        }
    }

    fn save_history(&self) {
        let text: String = self.history.iter().map(|e| format!("{}\t{}\n", e.expr, e.result)).collect();
        if let Err(e) = data::write(HISTORY_FILE, text.as_bytes()) {
            sys::log(&format!("history save failed: {e:?}"));
        }
    }

    /// Evaluates the input; on success it becomes the result and goes to the history.
    pub fn evaluate(&mut self) {
        match eval(&self.input, self.angle, self.ans) {
            Ok(v) => {
                let result = format(v);
                let expr = self.input.trim().to_string();
                if expr != result {
                    self.history.push(Entry { expr, result: result.clone() });
                    let extra = self.history.len().saturating_sub(HISTORY_MAX);
                    self.history.drain(..extra);
                    self.save_history();
                }
                self.ans = v;
                self.input = result;
                self.error = None;
                self.just_evaluated = true;
            }
            Err(Error::Empty) => {}
            Err(e) => self.error = Some(e),
        }
        self.move_cursor_to_end = true;
    }

    fn press(&mut self, code: &'static str) {
        match action(code) {
            Key2::Clear => {
                self.input.clear();
                self.error = None;
            }
            Key2::Back => {
                self.input.pop();
                self.error = None;
            }
            Key2::Equals => {
                self.evaluate(); // sets just_evaluated itself
                return;
            }
            Key2::Reciprocal => {
                if !self.input.trim().is_empty() {
                    self.input = format!("1/({})", self.input.trim());
                }
                self.evaluate();
                return;
            }
            Key2::Insert(s) => {
                if self.just_evaluated && !continues(s) {
                    self.input.clear();
                }
                self.input.push_str(s);
                self.error = None;
            }
        }
        self.just_evaluated = false;
        self.move_cursor_to_end = true;
    }

    /// Empties the history (and its file).
    pub fn clear_history(&mut self) {
        self.history.clear();
        self.save_history();
    }

    /// The live result while typing, when it differs from the input itself.
    pub fn preview(&self) -> Option<String> {
        let v = eval(&self.input, self.angle, self.ans).ok()?;
        let shown = format_grouped(v);
        (format(v) != self.input.trim()).then_some(shown)
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.angle, Angle::Deg, t("FOK")).on_hover_text(t("Szögek fokban"));
            ui.selectable_value(&mut self.angle, Angle::Rad, "RAD").on_hover_text(t("Szögek radiánban"));
            ui.separator();
            ui.toggle_value(&mut self.scientific, t("Tudományos"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(t("Másolás")).on_hover_text(t("Az eredmény másolása")).clicked() {
                    let text = eval(&self.input, self.angle, self.ans).map(format).unwrap_or_else(|_| self.input.clone());
                    ui.ctx().copy_text(text);
                }
            });
        });
    }

    fn history_view(&mut self, ui: &mut egui::Ui, height: f32) {
        let mut reuse = None;
        egui::ScrollArea::vertical()
            .max_height(height)
            .min_scrolled_height(height)
            .stick_to_bottom(true)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.with_layout(Layout::top_down(Align::Max), |ui| {
                    if self.history.is_empty() {
                        ui.add_space((height - 40.0).max(0.0));
                        ui.label(RichText::new(t("Az előzmények itt jelennek meg.")).color(palette::MUTED));
                    }
                    for (i, e) in self.history.iter().enumerate() {
                        let r = ui
                            .add(egui::Label::new(RichText::new(&e.expr).color(palette::MUTED)).sense(Sense::click()))
                            .on_hover_text(t("Kattints a kifejezés újrahasználatához"));
                        if r.clicked() {
                            reuse = Some((i, false));
                        }
                        let r = ui
                            .add(egui::Label::new(RichText::new(format!("= {}", group_text(&e.result))).size(17.0)).sense(Sense::click()))
                            .on_hover_text(t("Kattints az eredmény beillesztéséhez"));
                        if r.clicked() {
                            reuse = Some((i, true));
                        }
                        ui.add_space(4.0);
                    }
                });
            });
        if let Some((i, result)) = reuse {
            let e = &self.history[i];
            let text = if result { e.result.clone() } else { e.expr.clone() };
            if self.just_evaluated || self.input.is_empty() || !result {
                self.input = text;
            } else {
                self.input.push_str(&text);
            }
            self.just_evaluated = false;
            self.error = None;
            self.move_cursor_to_end = true;
        }
    }

    fn input_view(&mut self, ui: &mut egui::Ui) {
        let id = ui.make_persistent_id("calc-input");
        let edit = TextEdit::singleline(&mut self.input)
            .id(id)
            .font(FontId::new(28.0, FontFamily::Proportional))
            .align(egui::Align2::RIGHT_CENTER)
            .desired_width(f32::INFINITY)
            .hint_text("0")
            .margin(Vec2::new(10.0, 8.0));
        let out = edit.show(ui);
        let r = out.response;
        if r.changed() {
            self.error = None;
            if self.just_evaluated {
                // Typing a digit after "=" starts over; an operator continues.
                let typed: String = self.input.chars().rev().take(1).collect();
                if !continues(&typed) {
                    if let Some(c) = typed.chars().next() {
                        self.input = c.to_string();
                        self.move_cursor_to_end = true;
                    }
                }
                self.just_evaluated = false;
            }
        }
        let enter = ui.input(|i| i.key_pressed(Key::Enter));
        if enter && (r.has_focus() || r.lost_focus()) {
            self.evaluate();
        }
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            self.press("\u{1}C");
        }
        // The input keeps the keyboard focus, also after keypad clicks.
        r.request_focus();
        if std::mem::take(&mut self.move_cursor_to_end) {
            let mut state = out.state;
            let end = egui::text::CCursor::new(self.input.chars().count());
            state.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
            state.store(ui.ctx(), id);
        }

        let (text, color) = match (&self.error, self.preview()) {
            (Some(e), _) => (e.message(), palette::DANGER),
            (None, Some(p)) => (format!("= {p}"), palette::MUTED),
            (None, None) => (String::new(), palette::MUTED),
        };
        // A fixed-height row: a bare right_to_left layout would take all remaining height.
        ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 24.0), Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(text).color(color).size(16.0));
        });
    }

    fn keypad(&mut self, ui: &mut egui::Ui, rows: &[[(&'static str, &'static str); 4]], key_h: f32) {
        let w = ((ui.available_width() - 3.0 * GAP) / 4.0).floor();
        for row in rows {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                let dec: &'static str = if fluxos_egui::locale::decimal(i18n::lang()) == '.' { "." } else { "," };
                for &(label, code) in row {
                    // The decimal key shows and types the interface language's mark.
                    let (label, code) = if label == "," { (dec, dec) } else { (label, code) };
                    let is_op = matches!(label, "÷" | "×" | "−" | "+" | "%");
                    let mut text = RichText::new(label).size(19.0);
                    if label == "C" {
                        text = text.color(palette::DANGER);
                    } else if is_op {
                        text = text.color(palette::ACCENT_LIGHT);
                    }
                    let mut b = egui::Button::new(text);
                    if label.chars().all(|c| c.is_ascii_digit()) || label == dec {
                        b = b.fill(palette::PANEL);
                    }
                    if ui.add_sized([w, key_h], b).clicked() {
                        self.press(code);
                    }
                }
            });
            ui.add_space(GAP - ui.spacing().item_spacing.y);
        }
    }

    /// The bottom row: ans, ^ and a double-width "=".
    fn last_row(&mut self, ui: &mut egui::Ui, key_h: f32) {
        let w = ((ui.available_width() - 3.0 * GAP) / 4.0).floor();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            if ui.add_sized([w, key_h], egui::Button::new(RichText::new("ans").size(17.0))).on_hover_text(t("Az előző eredmény")).clicked() {
                self.press("ans");
            }
            if ui.add_sized([w, key_h], egui::Button::new(RichText::new("^").size(19.0))).clicked() {
                self.press("^");
            }
            let eq = egui::Button::new(RichText::new("=").size(24.0).color(palette::ON_ACCENT).strong()).fill(palette::ACCENT);
            if ui.add_sized([2.0 * w + GAP, key_h], eq).clicked() {
                self.press("=");
            }
        });
    }
}


/// Groups the integer part of an already formatted result for display.
fn group_text(result: &str) -> String {
    eval(result, Angle::Rad, 0.0).map(format_grouped).unwrap_or_else(|_| result.to_string())
}

impl EguiApp for Calculator {
    fn new(_ctx: &egui::Context) -> Self {
        i18n::register(&CATALOGS);
        Calculator::new_state()
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        if self.title != t("Számológép") {
            self.title = t("Számológép");
            sys::set_title(self.title);
        }
        egui::Panel::top("calc-top").show(ui, |ui| {
            ui.add_space(2.0);
            self.top_bar(ui);
        });
        // Keys shrink to fit the window; the history takes what is left.
        let rows = 6.0 + if self.scientific { 4.0 } else { 0.0 };
        let key_h = ((ui.available_height() - 210.0) / rows - GAP).clamp(30.0, 48.0);
        egui::Panel::bottom("calc-keys").show(ui, |ui| {
            ui.add_space(6.0);
            self.input_view(ui);
            ui.add_space(2.0);
            if self.scientific {
                self.keypad(ui, &SCIENTIFIC, key_h);
            }
            self.keypad(ui, &BASIC, key_h);
            self.last_row(ui, key_h);
            ui.add_space(6.0);
        });
        egui::CentralPanel::default_margins().show(ui, |ui| {
            let clear_row = if self.history.is_empty() { 0.0 } else { 26.0 };
            let h = (ui.available_height() - clear_row).max(20.0);
            self.history_view(ui, h);
            if !self.history.is_empty() {
                ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 22.0), Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button(t("Előzmények törlése")).clicked() {
                        self.clear_history();
                    }
                });
            }
        });
    }
}

fluxos_egui::egui_app!(Calculator);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_is_translated() {
        let problems = i18n::check(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")), &CATALOGS);
        assert!(problems.is_empty(), "{problems:#?}");
    }

    #[test]
    fn errors_follow_the_language() {
        i18n::register(&CATALOGS);
        let e = eval("√(-4)", Angle::Deg, 0.0).unwrap_err();
        assert_eq!(e.message(), "Értelmezési tartományon kívül: négyzetgyök");
        i18n::set_lang(Lang::En);
        assert_eq!(e.message(), "Outside the domain: square root");
        i18n::set_lang(Lang::Fr);
        assert_eq!(eval("1÷0", Angle::Deg, 0.0).unwrap_err().message(), "Division par zéro impossible");
        i18n::set_lang(Lang::Hu);
    }

    fn calc() -> Calculator {
        let mut c = Calculator::new_state();
        c.history.clear();
        c
    }

    fn keys(c: &mut Calculator, seq: &[&'static str]) {
        for k in seq {
            c.press(k);
        }
    }

    #[test]
    fn keypad_flow() {
        let mut c = calc();
        keys(&mut c, &["1", "2", "×", "3", "="]);
        assert_eq!(c.input, "36");
        assert_eq!(c.history.last().unwrap(), &Entry { expr: "12×3".into(), result: "36".into() });
        // An operator continues the result, a digit starts over.
        keys(&mut c, &["+", "4", "="]);
        assert_eq!(c.input, "40");
        keys(&mut c, &["7"]);
        assert_eq!(c.input, "7");
        keys(&mut c, &["\u{1}B", "\u{1}B"]);
        assert_eq!(c.input, "");
    }

    #[test]
    fn ans_reciprocal_and_errors() {
        let mut c = calc();
        keys(&mut c, &["8", "="]);
        keys(&mut c, &["\u{1}R"]);
        assert_eq!(c.input, "0,125");
        keys(&mut c, &["\u{1}C", "ans", "×", "8", "="]);
        assert_eq!(c.input, "1");
        keys(&mut c, &["\u{1}C", "1", "÷", "0", "="]);
        assert!(c.error.as_ref().unwrap().message().contains("Nullával"));
        assert_eq!(c.input, "1÷0", "a failed evaluation keeps the input for fixing");
    }

    #[test]
    fn history_persists() {
        let mut c = calc();
        keys(&mut c, &["2", "^", "1", "0", "="]);
        let c2 = Calculator::new_state();
        assert_eq!(c2.history.last().unwrap().result, "1024");
        assert_eq!(c2.ans, 1024.0, "ans survives a restart");
    }

    #[test]
    fn preview_only_when_it_adds_something() {
        let mut c = calc();
        c.input = "2+2".into();
        assert_eq!(c.preview().as_deref(), Some("4"));
        c.input = "4".into();
        assert_eq!(c.preview(), None);
        c.input = "2+".into();
        assert_eq!(c.preview(), None);
    }

    #[test]
    fn renders_with_the_theme() {
        let ctx = fluxos_egui::new_context();
        let mut app = Calculator::new(&ctx);
        app.scientific = true;
        let mut r = fluxos_egui::Renderer::new(ctx, 1.0);
        let (stats, _) = r.render(&mut app, (360, 640), 0.0, vec![], true);
        assert!(stats.triangles > 100);
    }
}
