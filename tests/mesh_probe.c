// Mesh-mode ABI probe in C: exercises textures, patches, clip rects and the
// framebuffer fallback without needing Rust's wasm target.
// Build: clang --target=wasm32 -O2 -nostdlib -Wl,--no-entry -Wl,--export-dynamic -Wl,--allow-undefined -o mesh.wasm mesh_probe.c
#include <stdint.h>

#define IMPORT(name) __attribute__((import_module("tz"), import_name(#name)))
#define EXPORT __attribute__((visibility("default")))

IMPORT(log) void tz_log(const char *p, uint32_t n);

static uint32_t W, H, mode = 1;
static float scale = 1.0f;
static int dirty = 1, patched = 0, sent_textures = 0;
static uint32_t fb[1024 * 768];
static uint8_t cmd[1 << 16];
static uint32_t cmd_len;
static uint8_t scratch[256];

static uint32_t slen(const char *s) { uint32_t n = 0; while (s[n]) n++; return n; }
static void say(const char *s) { tz_log(s, slen(s)); }

EXPORT uint32_t tz_abi_version(void) { return 1; }
EXPORT uint32_t tz_render_modes(void) { return 1 | 2; }
EXPORT void tz_set_mode(uint32_t m) { mode = m; dirty = 1; say(m == 2 ? "probe: mesh" : "probe: fb"); }
EXPORT void tz_set_scale(float s) { scale = s; dirty = 1; }
EXPORT uint32_t tz_fb_ptr(void) { return (uint32_t)(uintptr_t)fb; }
EXPORT uint32_t tz_cmd_ptr(void) { return (uint32_t)(uintptr_t)cmd; }
EXPORT uint32_t tz_cmd_len(void) { return cmd_len; }
EXPORT uint32_t tz_alloc(uint32_t len) { (void)len; return (uint32_t)(uintptr_t)scratch; }
EXPORT void tz_text(uint32_t p, uint32_t n) { (void)p; (void)n; }
EXPORT void tz_init(uint32_t w, uint32_t h) { W = w; H = h; }

// --- frame writer -------------------------------------------------------------
static uint32_t at;
static void u32(uint32_t v) { *(uint32_t *)(cmd + at) = v; at += 4; }
static void f32(float v) { *(float *)(cmd + at) = v; at += 4; }
static uint32_t rgba(uint8_t r, uint8_t g, uint8_t b, uint8_t a) {
  return r | (uint32_t)g << 8 | (uint32_t)b << 16 | (uint32_t)a << 24;
}

// 4 vertices + 6 indices for an axis-aligned quad.
static void quad(float x0, float y0, float x1, float y1, float u0, float v0, float u1, float v1, uint32_t c) {
  f32(x0); f32(y0); f32(u0); f32(v0); u32(c);
  f32(x1); f32(y0); f32(u1); f32(v0); u32(c);
  f32(x1); f32(y1); f32(u1); f32(v1); u32(c);
  f32(x0); f32(y1); f32(u0); f32(v1); u32(c);
}

static void build_frame(void) {
  at = 0;
  int ntex = (!sent_textures ? 2 : 0) + (patched == 1 ? 1 : 0);
  u32(0x314D5846);        // magic
  u32(ntex);
  u32(3);                 // draws
  u32(12);                // vertices
  u32(18);                // indices
  u32(rgba(0x20, 0x30, 0x40, 255));
  if (!sent_textures) {
    // id 1: 1×1 white (solid fills)
    u32(1); u32(1); u32(0); u32(0); u32(1); u32(1); u32(0);
    u32(rgba(255, 255, 255, 255));
    // id 7: 2×2 red green / blue white, nearest
    u32(1); u32(7); u32(0); u32(0); u32(2); u32(2); u32(0);
    u32(rgba(255, 0, 0, 255)); u32(rgba(0, 255, 0, 255));
    u32(rgba(0, 0, 255, 255)); u32(rgba(255, 255, 255, 255));
    sent_textures = 1;
  }
  if (patched == 1) {
    // patch texel (1,1) of id 7 to black
    u32(1); u32(7); u32(1); u32(1); u32(1); u32(1); u32(1);
    u32(rgba(0, 0, 0, 255));
    patched = 2;
  }
  // draws: clip, tex, first index, count
  f32(0); f32(0); f32((float)W); f32((float)H); u32(1); u32(0); u32(6);
  f32(0); f32(0); f32((float)W); f32((float)H); u32(7); u32(6); u32(6);
  f32(0); f32(80); f32(40); f32(120); u32(1); u32(12); u32(6);
  // vertices
  quad(10, 10, 60, 40, 0, 0, 0, 0, rgba(255, 0, 0, 255));
  quad(70, 10, 130, 70, 0, 0, 1, 1, rgba(255, 255, 255, 255));
  quad(0, 0, (float)W, (float)H, 0, 0, 0, 0, rgba(128, 128, 128, 128));
  // indices
  for (uint32_t q = 0; q < 3; q++) {
    uint32_t b = q * 4;
    u32(b); u32(b + 1); u32(b + 2); u32(b); u32(b + 2); u32(b + 3);
  }
  cmd_len = at;
}

static void build_fb(void) {
  uint32_t n = W * H; if (n > sizeof fb / 4) n = sizeof fb / 4;
  for (uint32_t i = 0; i < n; i++) fb[i] = rgba(90, 90, 90, 255);
}

static void render(void) {
  if (mode == 2) build_frame(); else build_fb();
}

EXPORT void tz_resize(uint32_t w, uint32_t h) { W = w; H = h; render(); }

EXPORT void tz_event(uint32_t kind, int32_t a, int32_t b, int32_t c) {
  (void)a; (void)c;
  if (kind == 1 && b == 'p' && patched == 0) { patched = 1; dirty = 1; }
}

EXPORT uint32_t tz_frame(double t) {
  (void)t;
  if (!dirty) return 0;
  dirty = 0;
  render();
  return 1;
}
