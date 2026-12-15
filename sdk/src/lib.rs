//! FluxOS SDK — write an app once, run it from any FluxOS drive.
//!
//! ```ignore
//! use fluxos_sdk::prelude::*;
//!
//! struct Hello;
//! impl App for Hello {
//!     fn new(_ctx: &mut Ctx) -> Self { Hello }
//!     fn frame(&mut self, ctx: &mut Ctx) {
//!         ctx.canvas.clear(theme::BG);
//!         ctx.canvas.text(20, 20, "Szia, FluxOS!", 18.0, theme::FG);
//!     }
//! }
//! fluxos_sdk::app!(Hello);
//! ```
//!
//! The model is immediate-mode: `frame` redraws the whole window whenever
//! something happened (input, resize, or `ctx.request_redraw()`).

#[cfg(any(feature = "abi-v2", not(any(target_arch = "wasm32", fluxos_wasm_check))))]
pub mod alarms;
#[cfg(any(feature = "abi-v2", not(any(target_arch = "wasm32", fluxos_wasm_check))))]
pub mod audio;
#[cfg(any(feature = "abi-v2", not(any(target_arch = "wasm32", fluxos_wasm_check))))]
pub mod net;
pub mod canvas;
#[cfg(any(feature = "abi-v2", not(any(target_arch = "wasm32", fluxos_wasm_check))))]
pub mod files;
pub mod fs;
pub mod input;
pub mod settings;
pub mod sys;
pub mod theme;
pub mod time;
pub mod ui;

pub use canvas::{Canvas, Color, Rect};
pub use input::{Input, Key, KeyCode};

pub const ABI_VERSION: u32 = 1;

pub mod prelude {
    pub use crate::canvas::{Canvas, Color, Rect};
    pub use crate::input::{Input, Key, KeyCode};
    pub use crate::{fs, theme, time, ui, App, Ctx};
}

/// Per-window context passed to the app every frame.
pub struct Ctx {
    pub canvas: Canvas,
    pub input: Input,
    /// Host time in ms (monotonic, from requestAnimationFrame).
    pub time_ms: f64,
    redraw: bool,
}

impl Ctx {
    fn new(w: u32, h: u32) -> Self {
        Ctx { canvas: Canvas::new(w, h), input: Input::default(), time_ms: 0.0, redraw: true }
    }

    #[doc(hidden)]
    pub fn new_for_test(w: u32, h: u32) -> Self {
        Self::new(w, h)
    }

    /// Ask for another frame even without input (for animations).
    pub fn request_redraw(&mut self) {
        self.redraw = true;
    }

    pub fn set_title(&self, title: &str) {
        sys::set_title(title);
    }

    pub fn copy_to_clipboard(&self, text: &str) {
        sys::clipboard_set(text);
    }

    /// Closes this app's window.
    pub fn quit(&self) {
        sys::quit();
    }

    pub fn log(&self, msg: &str) {
        sys::log(msg);
    }
}

/// Implement this for your app and export it with [`app!`].
pub trait App: Sized {
    fn new(ctx: &mut Ctx) -> Self;
    /// Draw the whole window. Read `ctx.input` for this frame's events.
    fn frame(&mut self, ctx: &mut Ctx);
}

/// Glue between the ABI exports and an [`App`]. Used by [`app!`].
#[doc(hidden)]
pub struct Runtime<A: App> {
    pub ctx: Ctx,
    pub app: A,
    scratch: Vec<u8>,
    dirty: bool,
}

impl<A: App> Runtime<A> {
    pub fn new(w: u32, h: u32) -> Self {
        #[cfg(target_arch = "wasm32")]
        std::panic::set_hook(Box::new(|info| sys::log(&format!("PANIC: {info}"))));
        let mut ctx = Ctx::new(w, h);
        let app = A::new(&mut ctx);
        Runtime { ctx, app, scratch: Vec::new(), dirty: true }
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        self.ctx.canvas.resize(w, h);
        // ABI: the framebuffer must be valid at the new size right away.
        self.render();
    }

    pub fn event(&mut self, kind: u32, a: i32, b: i32, c: i32) {
        self.ctx.input.apply(kind, a, b, c, sys::now_ms());
        self.dirty = true;
    }

    pub fn alloc(&mut self, len: u32) -> *mut u8 {
        self.scratch.clear();
        self.scratch.resize(len as usize, 0);
        self.scratch.as_mut_ptr()
    }

    /// # Safety
    /// `ptr..ptr+len` must be the buffer returned by the last `alloc`.
    pub fn text(&mut self, len: u32) {
        let n = (len as usize).min(self.scratch.len());
        let s = String::from_utf8_lossy(&self.scratch[..n]).into_owned();
        self.ctx.input.pasted.push_str(&s);
        self.dirty = true;
    }

    /// Returns 1 if the framebuffer changed.
    pub fn frame(&mut self, t: f64) -> u32 {
        self.ctx.time_ms = t;
        if !(self.dirty || self.ctx.redraw) {
            return 0;
        }
        self.render();
        1
    }

    fn render(&mut self) {
        self.dirty = false;
        self.ctx.redraw = false;
        self.ctx.canvas.reset_clip();
        self.app.frame(&mut self.ctx);
        self.ctx.input.end_frame();
    }

    pub fn fb_ptr(&self) -> *const u32 {
        self.ctx.canvas.pixels.as_ptr()
    }
}

/// Exports the ABI v1 functions for an [`App`] type.
///
/// The exports only exist on wasm32, so several apps can be linked into one
/// native binary (tests, the preview tool) without symbol clashes.
#[macro_export]
macro_rules! app {
    ($t:ty) => {
        // `tz_check_exports` lets `cargo check` verify the exports natively.
        #[cfg(any(target_arch = "wasm32", tz_check_exports))]
        mod __tz_exports {
            #[allow(unused_imports)]
            use super::*;

            static mut RT: Option<$crate::Runtime<$t>> = None;

            fn rt() -> &'static mut $crate::Runtime<$t> {
                // SAFETY: wasm apps are single-threaded; the host calls tz_init first.
                unsafe { (*core::ptr::addr_of_mut!(RT)).as_mut().expect("tz_init must be called first") }
            }

            #[no_mangle]
            pub extern "C" fn tz_abi_version() -> u32 {
                $crate::ABI_VERSION
            }

            #[no_mangle]
            pub extern "C" fn tz_init(w: u32, h: u32) {
                let r = $crate::Runtime::<$t>::new(w, h);
                unsafe { *core::ptr::addr_of_mut!(RT) = Some(r) };
            }

            #[no_mangle]
            pub extern "C" fn tz_resize(w: u32, h: u32) {
                rt().resize(w, h)
            }

            #[no_mangle]
            pub extern "C" fn tz_frame(t: f64) -> u32 {
                rt().frame(t)
            }

            #[no_mangle]
            pub extern "C" fn tz_fb_ptr() -> *const u32 {
                rt().fb_ptr()
            }

            #[no_mangle]
            pub extern "C" fn tz_event(kind: u32, a: i32, b: i32, c: i32) {
                rt().event(kind, a, b, c)
            }

            #[no_mangle]
            pub extern "C" fn tz_alloc(len: u32) -> *mut u8 {
                rt().alloc(len)
            }

            #[no_mangle]
            pub extern "C" fn tz_text(_ptr: *const u8, len: u32) {
                rt().text(len)
            }
        }
    };
}
