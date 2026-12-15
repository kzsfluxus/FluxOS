//! egui on the FluxOS ABI v2 (exports `fx_*`), in two render modes (ARCHITECTURE.md, D7):
//! - **mesh:** egui's triangles go to the host, which draws them with WebGL2;
//! - **framebuffer:** a software rasterizer, the fallback without WebGL2.
//!
//! ```ignore
//! struct Hello;
//! impl fluxos_egui::EguiApp for Hello {
//!     fn new(_ctx: &egui::Context) -> Self { Hello }
//!     fn ui(&mut self, ui: &mut egui::Ui) { ui.label("Szia!"); }
//! }
//! fluxos_egui::egui_app!(Hello);
//! ```

pub mod fonts;
pub mod i18n;
pub mod locale;
pub mod mesh;
pub mod pdf;
pub mod raster;
pub mod theme;

pub use fluxos_sdk::alarms;
pub use fluxos_sdk::audio;
pub use fluxos_sdk::net;
pub use fluxos_sdk::files;
/// The app's own data folder (`data/<id>/`, synchronous).
pub use fluxos_sdk::fs as data;
pub use fluxos_sdk::time;
pub use fonts::new_context;
pub use i18n::{t, tf, FileErrorText};

/// Applies the system settings to a context: the interface language and zoom.
pub fn apply_settings(ctx: &egui::Context) {
    i18n::reload();
    let zoom = fluxos_sdk::settings::read()
        .into_iter()
        .find_map(|(k, v)| match (k.as_str(), v) {
            ("zoom", fluxos_sdk::settings::Value::Num(z)) => Some(z.clamp(fluxos_sdk::settings::ZOOM_MIN, fluxos_sdk::settings::ZOOM_MAX) as f32),
            _ => None,
        })
        .unwrap_or(1.0);
    ctx.set_zoom_factor(zoom);
}

use egui::epaint::ClippedPrimitive;
use egui::{pos2, vec2, Color32, Event, Key, Modifiers, PointerButton, RawInput, Rect, TexturesDelta, ViewportId};
pub use fluxos_sdk::sys;
use raster::Raster;

pub const MODE_FRAMEBUFFER: u32 = 1;
pub const MODE_MESH: u32 = 2;
const CLEAR: Color32 = Color32::from_gray(27);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BenchKind {
    /// Software rasterizer, offscreen, at fixed sizes (no host involved).
    Offscreen,
    /// The real window in its current mode, scrolled for a number of frames.
    Live,
}

pub trait EguiApp: Sized {
    fn new(ctx: &egui::Context) -> Self;
    fn ui(&mut self, ui: &mut egui::Ui);
    /// Return a kind once to have the runtime run that benchmark.
    fn take_benchmark_request(&mut self) -> Option<BenchKind> {
        None
    }
    fn benchmark_done(&mut self, _report: Vec<BenchResult>) {}
    fn live_benchmark_done(&mut self, _result: LiveResult) {}
    /// Timings of the latest live frame, for display.
    fn frame_stats(&mut self, _stats: FrameStats) {}
    /// The host asks the app to open a file (relative to files/), e.g. from
    /// "open with". The file is already readable and writable for this app.
    fn open_file(&mut self, _path: String) {}
    /// The system settings changed (language, zoom). The SDK has already
    /// switched [`i18n::lang`] and the zoom; apps with language-dependent data
    /// (e.g. number formats) update them here.
    fn settings_changed(&mut self) {}
}

/// Time spent in each stage of one frame, in milliseconds.
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameStats {
    pub ui_ms: f64,
    pub tessellate_ms: f64,
    /// Software rasterizing (framebuffer mode) or encoding (mesh mode).
    pub output_ms: f64,
    pub triangles: usize,
    /// Device pixels.
    pub width: usize,
    pub height: usize,
    pub mode: u32,
}

impl FrameStats {
    pub fn total(&self) -> f64 {
        self.ui_ms + self.tessellate_ms + self.output_ms
    }
}

#[derive(Clone, Debug)]
pub struct BenchResult {
    pub label: String,
    pub frames: usize,
    /// Averages per frame.
    pub avg: FrameStats,
    pub worst_ms: f64,
}

#[derive(Clone, Debug, Default)]
pub struct LiveResult {
    pub mode: u32,
    pub scale: f32,
    pub width: usize,
    pub height: usize,
    pub frames: usize,
    /// App time per frame (egui + tessellation + encode/raster).
    pub app_ms: f64,
    /// Host CPU time per frame (WebGL submit or putImageData).
    pub host_ms: f64,
    /// Time between frames as the browser delivered them.
    pub interval_ms: f64,
    pub p95_interval_ms: f64,
}

impl LiveResult {
    pub fn fps(&self) -> f64 {
        if self.interval_ms > 0.0 {
            1000.0 / self.interval_ms
        } else {
            0.0
        }
    }
}

/// One egui pass: UI + tessellation, before any output.
pub struct Pass {
    pub prims: Vec<ClippedPrimitive>,
    pub textures: TexturesDelta,
    pub ppp: f32,
    pub output: egui::FullOutput,
    pub ui_ms: f64,
    pub tessellate_ms: f64,
}

/// Runs one egui pass for a window of `css` logical pixels at scale `ppp`.
pub fn run_pass<A: EguiApp>(
    ctx: &egui::Context,
    app: &mut A,
    css: (f32, f32),
    ppp: f32,
    time_s: f64,
    events: Vec<Event>,
    focused: bool,
) -> Pass {
    // The interface zoom (settings) makes points bigger: fewer of them fit.
    let zoom = ctx.zoom_factor();
    let mut raw = RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(css.0 / zoom, css.1 / zoom))),
        time: Some(time_s),
        events,
        focused,
        ..Default::default()
    };
    raw.viewports.entry(ViewportId::ROOT).or_default().native_pixels_per_point = Some(ppp);
    let t0 = sys::now_ms();
    let mut output = ctx.run_ui(raw, |ui| app.ui(ui));
    let t1 = sys::now_ms();
    let shapes = std::mem::take(&mut output.shapes);
    let ppp = output.pixels_per_point;
    let prims = ctx.tessellate(shapes, ppp);
    let textures = std::mem::take(&mut output.textures_delta);
    let t2 = sys::now_ms();
    Pass { prims, textures, ppp, output, ui_ms: t1 - t0, tessellate_ms: t2 - t1 }
}

/// Software path: renders frames of one egui context into a [`Raster`].
pub struct Renderer {
    pub ctx: egui::Context,
    pub raster: Raster,
    pub ppp: f32,
}

impl Renderer {
    pub fn new(ctx: egui::Context, ppp: f32) -> Self {
        Renderer { ctx, raster: Raster::default(), ppp }
    }

    /// Runs one egui pass and rasterizes it. `size` is in device pixels.
    pub fn render<A: EguiApp>(
        &mut self,
        app: &mut A,
        size: (usize, usize),
        time_s: f64,
        events: Vec<Event>,
        focused: bool,
    ) -> (FrameStats, egui::FullOutput) {
        let css = (size.0 as f32 / self.ppp, size.1 as f32 / self.ppp);
        let mut pass = run_pass(&self.ctx, app, css, self.ppp, time_s, events, focused);
        let t0 = sys::now_ms();
        self.raster.resize(size.0, size.1);
        self.raster.set_textures(&pass.textures);
        self.raster.clear(CLEAR);
        self.raster.draw(&pass.prims, pass.ppp);
        self.raster.free_textures(&pass.textures);
        pass.textures.clear(); // handled
        let stats = FrameStats {
            ui_ms: pass.ui_ms,
            tessellate_ms: pass.tessellate_ms,
            output_ms: sys::now_ms() - t0,
            triangles: self.raster.triangles,
            width: size.0,
            height: size.1,
            mode: MODE_FRAMEBUFFER,
        };
        (stats, pass.output)
    }
}

fn wheel(dy: f32, mods: Modifiers) -> Event {
    Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, dy),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: mods,
    }
}

/// Runs an app offscreen with the software rasterizer at a given size and scale,
/// scrolling under the pointer every frame so content changes like real use.
pub fn benchmark<A: EguiApp>(app: &mut A, label: &str, css: (f32, f32), ppp: f32, frames: usize) -> BenchResult {
    let mut r = Renderer::new(new_context(), ppp);
    let size = ((css.0 * ppp) as usize, (css.1 * ppp) as usize);
    let center = pos2(css.0 * 0.6, css.1 * 0.5);
    // Warm-up frames build the font atlas and layout caches.
    for i in 0..3 {
        r.render(app, size, i as f64 * 0.016, vec![Event::PointerMoved(center)], true);
    }
    let mut sum = FrameStats::default();
    let mut worst: f64 = 0.0;
    for i in 0..frames {
        let delta = if (i / 15) % 2 == 0 { -120.0 } else { 120.0 };
        let ev = vec![Event::PointerMoved(center + vec2(0.0, (i % 7) as f32)), wheel(delta, Modifiers::NONE)];
        let (s, _) = r.render(app, size, 1.0 + i as f64 * 0.016, ev, true);
        sum.ui_ms += s.ui_ms;
        sum.tessellate_ms += s.tessellate_ms;
        sum.output_ms += s.output_ms;
        sum.triangles += s.triangles;
        worst = worst.max(s.total());
    }
    let n = frames.max(1) as f64;
    BenchResult {
        label: label.to_string(),
        frames,
        avg: FrameStats {
            ui_ms: sum.ui_ms / n,
            tessellate_ms: sum.tessellate_ms / n,
            output_ms: sum.output_ms / n,
            triangles: sum.triangles / frames.max(1),
            width: size.0,
            height: size.1,
            mode: MODE_FRAMEBUFFER,
        },
        worst_ms: worst,
    }
}

/// The standard offscreen benchmark set: CSS size × device pixel ratio.
pub fn standard_benchmark<A: EguiApp>(app: &mut A) -> Vec<BenchResult> {
    [
        ("1280×720 @1×", (1280.0, 720.0), 1.0),
        ("1920×1080 @1×", (1920.0, 1080.0), 1.0),
        ("1440×900 @2×", (1440.0, 900.0), 2.0),
        ("1920×1080 @2×", (1920.0, 1080.0), 2.0),
    ]
    .iter()
    .map(|(l, s, p)| benchmark(app, l, *s, *p, 30))
    .collect()
}

// ---------------------------------------------------------------------------
// ABI v1 glue
// ---------------------------------------------------------------------------

fn named_key(code: i32) -> Option<Key> {
    Some(match code {
        8 => Key::Backspace,
        9 => Key::Tab,
        13 => Key::Enter,
        27 => Key::Escape,
        33 => Key::PageUp,
        34 => Key::PageDown,
        35 => Key::End,
        36 => Key::Home,
        37 => Key::ArrowLeft,
        38 => Key::ArrowUp,
        39 => Key::ArrowRight,
        40 => Key::ArrowDown,
        46 => Key::Delete,
        _ => return None,
    })
}

fn modifiers(bits: i32) -> Modifiers {
    let ctrl = bits & 1 != 0;
    Modifiers { alt: bits & 4 != 0, ctrl, shift: bits & 2 != 0, mac_cmd: false, command: ctrl }
}

/// Translates one ABI v1 key event into egui events.
pub fn key_events(code: i32, codepoint: i32, mods: i32) -> Vec<Event> {
    let m = modifiers(mods);
    let key = |k: Key| {
        vec![
            Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: m },
            Event::Key { key: k, physical_key: None, pressed: false, repeat: false, modifiers: m },
        ]
    };
    if let Some(k) = named_key(code) {
        return key(k);
    }
    let Some(ch) = char::from_u32(codepoint.max(0) as u32).filter(|c| *c != '\0') else {
        return Vec::new();
    };
    // AltGr arrives as Ctrl+Alt on Windows (Hungarian layout: @ { } [ ] ...).
    let alt_gr = m.ctrl && m.alt;
    if m.ctrl && !alt_gr {
        return match ch.to_ascii_lowercase() {
            'c' => vec![Event::Copy],
            'x' => vec![Event::Cut],
            'v' => Vec::new(), // the host delivers the paste via tz_text
            c => Key::from_name(&c.to_ascii_uppercase().to_string()).map(key).unwrap_or_default(),
        };
    }
    // Plain Alt+letter is a menu accelerator on Windows, not text; macOS Option
    // symbols (non-ASCII-alphanumeric) are text.
    if ch.is_control() || (m.alt && !m.ctrl && ch.is_ascii_alphanumeric()) {
        return Vec::new();
    }
    vec![Event::Text(ch.to_string())]
}

/// Scripted scrolling of the real window, measuring what the user would see.
struct LiveBench {
    frame: usize,
    frames: usize,
    app_ms: Vec<f64>,
    host_ms: Vec<f64>,
    intervals: Vec<f64>,
}

/// Glue between the ABI exports and an [`EguiApp`]. Used by [`egui_app!`].
#[doc(hidden)]
pub struct Runtime<A: EguiApp> {
    ctx: egui::Context,
    app: A,
    mode: u32,
    scale: f32,
    /// Logical (CSS) size.
    css: (u32, u32),
    raster: Raster,
    encoder: mesh::Encoder,
    rendered: bool,
    events: Vec<Event>,
    focused: bool,
    mods: Modifiers,
    pointer: egui::Pos2,
    repaint_at: f64,
    dirty: bool,
    scratch: Vec<u8>,
    live: Option<LiveBench>,
    last_t: f64,
}

impl<A: EguiApp> Runtime<A> {
    pub fn new(w: u32, h: u32) -> Self {
        #[cfg(target_arch = "wasm32")]
        std::panic::set_hook(Box::new(|info| sys::log(&format!("PANIC: {info}"))));
        let ctx = new_context();
        let app = A::new(&ctx);
        Runtime {
            ctx,
            app,
            mode: MODE_FRAMEBUFFER,
            scale: 1.0,
            css: (w.max(1), h.max(1)),
            raster: Raster::default(),
            encoder: mesh::Encoder::default(),
            rendered: false,
            events: Vec::new(),
            focused: true,
            mods: Modifiers::NONE,
            pointer: pos2(0.0, 0.0),
            repaint_at: f64::INFINITY,
            dirty: true,
            scratch: Vec::new(),
            live: None,
            last_t: 0.0,
        }
    }

    pub fn render_modes(&self) -> u32 {
        MODE_FRAMEBUFFER | MODE_MESH
    }

    pub fn set_mode(&mut self, mode: u32) {
        let mode = if mode == MODE_MESH { MODE_MESH } else { MODE_FRAMEBUFFER };
        if mode != self.mode && self.rendered {
            // Textures were sent to the other output; a fresh context re-sends them.
            self.ctx = new_context();
            self.encoder = mesh::Encoder::default();
            self.raster = Raster::default();
        }
        self.mode = mode;
        self.dirty = true;
    }

    pub fn set_scale(&mut self, scale: f32) {
        self.scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
        self.dirty = true;
    }

    /// Scale used for output: the framebuffer is always 1×.
    fn ppp(&self) -> f32 {
        if self.mode == MODE_MESH {
            self.scale
        } else {
            1.0
        }
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        self.css = (w.max(1), h.max(1));
        // ABI: the output must have the new size when tz_resize returns.
        self.render(sys::now_ms());
    }

    pub fn event(&mut self, kind: u32, a: i32, b: i32, c: i32) {
        // Coordinates are logical pixels in both modes; egui wants points (zoom).
        let zoom = self.ctx.zoom_factor();
        let pos = pos2(a as f32 / zoom, b as f32 / zoom);
        match kind {
            1 => {
                self.mods = modifiers(c);
                let evs = key_events(a, b, c);
                self.events.extend(evs);
            }
            2 | 3 => {
                let button = match c {
                    1 => PointerButton::Middle,
                    2 => PointerButton::Secondary,
                    _ => PointerButton::Primary,
                };
                self.pointer = pos;
                self.events.push(Event::PointerMoved(pos));
                self.events.push(Event::PointerButton { pos, button, pressed: kind == 2, modifiers: self.mods });
            }
            4 => {
                self.pointer = pos;
                self.events.push(Event::PointerMoved(pos));
            }
            5 => self.events.push(Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(-a as f32, -b as f32),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: self.mods,
            }),
            6 => {
                self.focused = a != 0;
                self.events.push(Event::WindowFocused(self.focused));
            }
            8 => self.events.push(Event::PointerGone),
            9 => files::on_done(a as u32, b, c.max(0) as u32),
            10 => files::on_changed(),
            11 => files::on_drop(a as u32, b.max(0) as u32),
            13 => audio::on_event(a, b, c),
            12 => {
                apply_settings(&self.ctx);
                self.app.settings_changed();
                self.dirty = true;
            }
            _ => {}
        }
        self.dirty = true;
    }

    /// fx_open: the path was written into the fx_alloc scratch buffer.
    pub fn open(&mut self, len: u32) {
        let n = (len as usize).min(self.scratch.len());
        let path = String::from_utf8_lossy(&self.scratch[..n]).into_owned();
        self.app.open_file(path);
        self.dirty = true;
    }

    pub fn alloc(&mut self, len: u32) -> *mut u8 {
        self.scratch.clear();
        self.scratch.resize(len as usize, 0);
        self.scratch.as_mut_ptr()
    }

    pub fn text(&mut self, len: u32) {
        let n = (len as usize).min(self.scratch.len());
        let s = String::from_utf8_lossy(&self.scratch[..n]).into_owned();
        self.events.push(Event::Paste(s));
        self.dirty = true;
    }

    pub fn frame(&mut self, t: f64) -> u32 {
        if !self.dirty && self.live.is_none() && t < self.repaint_at {
            self.last_t = t;
            return 0;
        }
        self.render(t);
        1
    }

    fn render(&mut self, t: f64) {
        self.dirty = false;
        let mut events = std::mem::take(&mut self.events);
        let css = (self.css.0 as f32, self.css.1 as f32);
        if let Some(lb) = &self.live {
            // Scroll under the middle of the window, changing direction now and then.
            let center = pos2(css.0 * 0.6, css.1 * 0.5);
            let dy = if (lb.frame / 30) % 2 == 0 { -60.0 } else { 60.0 };
            events.push(Event::PointerMoved(center));
            events.push(wheel(dy, Modifiers::NONE));
        }
        let ppp = self.ppp();
        let mut pass = run_pass(&self.ctx, &mut self.app, css, ppp, t / 1000.0, events, self.focused);
        let t0 = sys::now_ms();
        let size = ((css.0 * ppp).round() as usize, (css.1 * ppp).round() as usize);
        let triangles = pass.prims.iter().map(|p| match &p.primitive {
            egui::epaint::Primitive::Mesh(m) => m.indices.len() / 3,
            _ => 0,
        }).sum();
        if self.mode == MODE_MESH {
            self.encoder.encode(&pass.textures, &pass.prims, CLEAR);
        } else {
            self.raster.resize(size.0, size.1);
            self.raster.set_textures(&pass.textures);
            self.raster.clear(CLEAR);
            self.raster.draw(&pass.prims, pass.ppp);
            self.raster.free_textures(&pass.textures);
        }
        pass.textures.clear(); // handled
        self.rendered = true;
        let stats = FrameStats {
            ui_ms: pass.ui_ms,
            tessellate_ms: pass.tessellate_ms,
            output_ms: sys::now_ms() - t0,
            triangles,
            width: size.0,
            height: size.1,
            mode: self.mode,
        };
        self.app.frame_stats(stats);

        for cmd in &pass.output.platform_output.commands {
            if let egui::OutputCommand::CopyText(s) = cmd {
                sys::clipboard_set(s);
            }
        }
        let delay = pass.output.viewport_output.get(&ViewportId::ROOT).map(|v| v.repaint_delay);
        self.repaint_at = match delay {
            Some(d) if d.is_zero() => t, // next frame
            Some(d) if d.as_secs_f64() < 3600.0 => t + d.as_secs_f64() * 1000.0,
            _ => f64::INFINITY,
        };

        self.record_live(t, &stats);
        match self.app.take_benchmark_request() {
            Some(BenchKind::Offscreen) => {
                let report = standard_benchmark(&mut self.app);
                for r in &report {
                    sys::log(&format!(
                        "bench {}: {}×{} px, {:.1} ms/frame (ui {:.1}, tess {:.1}, raster {:.1}), worst {:.1} ms, {} tris",
                        r.label, r.avg.width, r.avg.height, r.avg.total(), r.avg.ui_ms,
                        r.avg.tessellate_ms, r.avg.output_ms, r.worst_ms, r.avg.triangles
                    ));
                }
                self.app.benchmark_done(report);
                self.dirty = true;
            }
            Some(BenchKind::Live) => {
                self.live = Some(LiveBench { frame: 0, frames: 120, app_ms: vec![], host_ms: vec![], intervals: vec![] });
            }
            None => {}
        }
        self.last_t = t;
    }

    fn record_live(&mut self, t: f64, stats: &FrameStats) {
        let Some(lb) = &mut self.live else { return };
        if lb.frame > 0 {
            lb.app_ms.push(stats.total());
            lb.host_ms.push(sys::host_frame_ms()); // previous frame's presentation
            lb.intervals.push(t - self.last_t);
        }
        lb.frame += 1;
        if lb.frame <= lb.frames {
            return;
        }
        let lb = self.live.take().expect("live bench");
        let avg = |v: &[f64]| v.iter().sum::<f64>() / v.len().max(1) as f64;
        let mut sorted = lb.intervals.clone();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let p95 = sorted.get(sorted.len() * 95 / 100).copied().unwrap_or(0.0);
        let r = LiveResult {
            mode: self.mode,
            scale: self.ppp(),
            width: stats.width,
            height: stats.height,
            frames: lb.app_ms.len(),
            app_ms: avg(&lb.app_ms),
            host_ms: avg(&lb.host_ms),
            interval_ms: avg(&lb.intervals),
            p95_interval_ms: p95,
        };
        sys::log(&format!(
            "live bench [{}] {}×{} px @{}×: app {:.1} ms, host {:.1} ms, frame interval {:.1} ms (p95 {:.1}) ≈ {:.0} fps",
            if r.mode == MODE_MESH { "mesh" } else { "framebuffer" },
            r.width, r.height, r.scale, r.app_ms, r.host_ms, r.interval_ms, r.p95_interval_ms, r.fps()
        ));
        self.app.live_benchmark_done(r);
        self.dirty = true;
    }

    pub fn fb_ptr(&self) -> *const u32 {
        self.raster.pixels.as_ptr()
    }

    pub fn cmd_ptr(&self) -> *const u8 {
        self.encoder.buf.as_ptr()
    }

    pub fn cmd_len(&self) -> u32 {
        self.encoder.buf.len() as u32
    }
}

/// Exports the ABI v2 functions (`fx_*`, with mesh mode) for an [`EguiApp`] type (wasm32 only).
#[macro_export]
macro_rules! egui_app {
    ($t:ty) => {
        #[cfg(any(target_arch = "wasm32", tz_check_exports))]
        mod __tz_exports {
            #[allow(unused_imports)]
            use super::*;

            static mut RT: Option<$crate::Runtime<$t>> = None;

            fn rt() -> &'static mut $crate::Runtime<$t> {
                // SAFETY: wasm apps are single-threaded; the host calls fx_init first.
                unsafe { (*core::ptr::addr_of_mut!(RT)).as_mut().expect("fx_init must be called first") }
            }

            #[no_mangle]
            pub extern "C" fn fx_abi_version() -> u32 {
                2
            }

            #[no_mangle]
            pub extern "C" fn fx_init(w: u32, h: u32) {
                let r = $crate::Runtime::<$t>::new(w, h);
                unsafe { *core::ptr::addr_of_mut!(RT) = Some(r) };
            }

            #[no_mangle]
            pub extern "C" fn fx_render_modes() -> u32 {
                rt().render_modes()
            }

            #[no_mangle]
            pub extern "C" fn fx_set_mode(mode: u32) {
                rt().set_mode(mode)
            }

            #[no_mangle]
            pub extern "C" fn fx_set_scale(dpr: f32) {
                rt().set_scale(dpr)
            }

            #[no_mangle]
            pub extern "C" fn fx_resize(w: u32, h: u32) {
                rt().resize(w, h)
            }

            #[no_mangle]
            pub extern "C" fn fx_frame(t: f64) -> u32 {
                rt().frame(t)
            }

            #[no_mangle]
            pub extern "C" fn fx_fb_ptr() -> *const u32 {
                rt().fb_ptr()
            }

            #[no_mangle]
            pub extern "C" fn fx_cmd_ptr() -> *const u8 {
                rt().cmd_ptr()
            }

            #[no_mangle]
            pub extern "C" fn fx_cmd_len() -> u32 {
                rt().cmd_len()
            }

            #[no_mangle]
            pub extern "C" fn fx_event(kind: u32, a: i32, b: i32, c: i32) {
                rt().event(kind, a, b, c)
            }

            #[no_mangle]
            pub extern "C" fn fx_alloc(len: u32) -> *mut u8 {
                rt().alloc(len)
            }

            #[no_mangle]
            pub extern "C" fn fx_text(_ptr: *const u8, len: u32) {
                rt().text(len)
            }

            #[no_mangle]
            pub extern "C" fn fx_open(_ptr: *const u8, len: u32) {
                rt().open(len)
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Hello {
        want: Option<BenchKind>,
        live: Option<LiveResult>,
        opened: Option<String>,
        settings_seen: usize,
        width: f32,
        label: String,
        clicked: bool,
    }
    impl EguiApp for Hello {
        fn new(_ctx: &egui::Context) -> Self {
            Hello::default()
        }
        fn ui(&mut self, ui: &mut egui::Ui) {
            egui::CentralPanel::default_margins().show(ui, |ui| {
                ui.label("Árvíztűrő tükörfúrógép");
                self.clicked |= ui.button("OK").clicked();
            });
            self.width = ui.max_rect().width();
            self.label = t("Mégse").to_string();
        }
        fn take_benchmark_request(&mut self) -> Option<BenchKind> {
            self.want.take()
        }
        fn live_benchmark_done(&mut self, r: LiveResult) {
            self.live = Some(r);
        }
        fn open_file(&mut self, path: String) {
            self.opened = Some(path);
        }
        fn settings_changed(&mut self) {
            self.settings_seen += 1;
        }
    }

    #[test]
    fn settings_change_language_and_zoom_while_running() {
        fluxos_sdk::sys::test_put_system("settings.json", None);
        let mut rt = Runtime::<Hello>::new(300, 200);
        rt.frame(0.0);
        assert_eq!((rt.app.width, rt.app.label.as_str()), (300.0, "Mégse"));
        fluxos_sdk::sys::test_put_system("settings.json", Some(b"{\"lang\": \"en\", \"zoom\": 1.5}"));
        rt.event(12, 0, 0, 0);
        assert_eq!(rt.app.settings_seen, 1);
        rt.frame(16.0);
        assert_eq!((rt.app.width, rt.app.label.as_str()), (200.0, "Cancel"), "points: 300 / 1.5; English");
        // A click in window pixels lands on the zoomed button: find it by scanning.
        let mut hit = false;
        for y in (0..200).step_by(4) {
            for x in (0..300).step_by(6) {
                rt.event(4, x, y, 0);
                rt.event(2, x, y, 0);
                rt.event(3, x, y, 0);
                rt.frame(32.0);
                if rt.app.clicked {
                    hit = true;
                    // The button is below the label: at 1.5× it starts lower than at 1×.
                    assert!(y > 30, "click at {x},{y}");
                    break;
                }
            }
            if hit {
                break;
            }
        }
        assert!(hit, "the zoomed button can be clicked");
        fluxos_sdk::sys::test_put_system("settings.json", None);
        crate::i18n::set_lang(crate::i18n::Lang::Hu);
    }

    #[test]
    fn fx_open_reaches_the_app() {
        let mut rt = Runtime::<Hello>::new(200, 100);
        let path = "docs/levél.txt".as_bytes();
        let ptr = rt.alloc(path.len() as u32);
        unsafe { std::ptr::copy_nonoverlapping(path.as_ptr(), ptr, path.len()) };
        rt.open(path.len() as u32);
        assert_eq!(rt.app.opened.as_deref(), Some("docs/levél.txt"));
        assert_eq!(rt.frame(0.0), 1, "opening a file asks for a frame");
    }

    #[test]
    fn files_changed_event_sets_flag() {
        let mut rt = Runtime::<Hello>::new(200, 100);
        rt.event(10, 0, 0, 0);
        assert!(files::take_changed());
    }

    fn word(b: &[u8], i: usize) -> u32 {
        u32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap())
    }

    #[test]
    fn mesh_mode_frame() {
        let mut rt = Runtime::<Hello>::new(200, 100);
        rt.set_scale(2.0);
        rt.set_mode(MODE_MESH);
        assert_eq!(rt.frame(0.0), 1);
        let b = &rt.encoder.buf;
        assert_eq!(word(b, 0), mesh::MAGIC);
        assert!(word(b, 1) >= 1, "font atlas uploaded");
        assert!(word(b, 2) >= 1 && word(b, 3) > 0 && word(b, 4) > 0);
        assert_eq!(rt.cmd_len() as usize, b.len());
        // Without input it settles within a few frames (egui may ask for a couple of repaints).
        let settled = (1..10).any(|i| rt.frame(16.0 * i as f64) == 0);
        assert!(settled, "keeps repainting without input");
        // Input → new frame, atlas not re-sent.
        rt.event(4, 10, 10, 0);
        assert_eq!(rt.frame(32.0), 1);
        assert_eq!(rt.raster.width, 0, "mesh mode never rasterizes");
    }

    #[test]
    fn mesh_vertices_are_logical_pixels() {
        let mut rt = Runtime::<Hello>::new(200, 100);
        rt.set_scale(2.0);
        rt.set_mode(MODE_MESH);
        rt.frame(0.0);
        let b = &rt.encoder.buf;
        let (n_tex, n_draws, n_v) = (word(b, 1), word(b, 2) as usize, word(b, 3) as usize);
        // Skip texture commands to find the vertex block.
        let mut o = 24;
        for _ in 0..n_tex {
            let kind = word(b, o / 4);
            if kind == 1 {
                let (w, h) = (word(b, o / 4 + 4), word(b, o / 4 + 5));
                o += 28 + (w * h * 4) as usize;
            } else {
                o += 8;
            }
        }
        let verts = o + n_draws * 28;
        let max_x = (0..n_v).map(|i| f32::from_bits(word(b, (verts + i * 20) / 4))).fold(0.0f32, f32::max);
        assert!(max_x <= 200.5 && max_x > 100.0, "max x {max_x}");
    }

    #[test]
    fn framebuffer_mode_stays_1x() {
        let mut rt = Runtime::<Hello>::new(200, 100);
        rt.set_scale(2.0);
        rt.set_mode(MODE_FRAMEBUFFER);
        rt.frame(0.0);
        assert_eq!((rt.raster.width, rt.raster.height), (200, 100));
        rt.resize(300, 120);
        assert_eq!((rt.raster.width, rt.raster.height), (300, 120));
    }

    #[test]
    fn mode_switch_resends_textures() {
        let mut rt = Runtime::<Hello>::new(200, 100);
        rt.frame(0.0); // framebuffer mode
        rt.set_mode(MODE_MESH);
        rt.frame(16.0);
        assert!(word(&rt.encoder.buf, 1) >= 1, "atlas must be sent to the new output");
    }

    #[test]
    fn live_benchmark_reports() {
        let mut rt = Runtime::<Hello>::new(200, 100);
        rt.set_mode(MODE_MESH);
        rt.app.want = Some(BenchKind::Live);
        let mut t = 0.0;
        for _ in 0..130 {
            t += 16.0;
            rt.frame(t);
        }
        let r = rt.app.live.clone().expect("live result");
        assert_eq!((r.mode, r.frames), (MODE_MESH, 120));
        assert!((r.interval_ms - 16.0).abs() < 0.01, "{}", r.interval_ms);
        assert!(rt.live.is_none());
    }

    #[test]
    fn keys_translate() {
        assert!(matches!(key_events(0, 'ő' as i32, 0)[0], Event::Text(ref s) if s == "ő"));
        assert!(matches!(key_events(0, 'c' as i32, 1)[0], Event::Copy));
        assert!(key_events(0, 'v' as i32, 1).is_empty());
        // AltGr+V on a Hungarian keyboard gives '@' with Ctrl+Alt set.
        assert!(matches!(key_events(0, '@' as i32, 1 | 4)[0], Event::Text(ref s) if s == "@"));
        assert!(matches!(key_events(0, 'a' as i32, 1)[0], Event::Key { key: Key::A, pressed: true, .. }));
        assert!(matches!(key_events(0, '@' as i32, 4)[0], Event::Text(ref s) if s == "@"));
        assert!(key_events(0, 'f' as i32, 4).is_empty());
        assert!(matches!(key_events(37, 0, 2)[0], Event::Key { key: Key::ArrowLeft, modifiers, .. } if modifiers.shift));
    }
}
