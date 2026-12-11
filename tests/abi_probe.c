// Minimal ABI v1 app in C, used to validate the browser host without Rust.
// Build: clang --target=wasm32 -O2 -nostdlib -Wl,--no-entry -Wl,--export-dynamic -o app.wasm abi_probe.c
#include <stdint.h>

#define IMPORT(name) __attribute__((import_module("tz"), import_name(#name)))
#define EXPORT __attribute__((visibility("default")))

IMPORT(log) void tz_log(const char *p, uint32_t n);
IMPORT(fs_size) int32_t fs_size(const char *p, uint32_t n);
IMPORT(fs_read) int32_t fs_read(const char *p, uint32_t n, uint8_t *dst, uint32_t cap);
IMPORT(fs_write) int32_t fs_write(const char *p, uint32_t n, const uint8_t *src, uint32_t len);
IMPORT(set_title) void set_title(const char *p, uint32_t n);
// Referenced but never called: mimics stray wasm-bindgen glue from a dependency.
__attribute__((import_module("__wbindgen_placeholder__"), import_name("__wbindgen_describe")))
void wbg_unused(uint32_t);

#define MAXPX (1600 * 1200)
static uint32_t fb[MAXPX];
static uint8_t scratch[4096];
static uint32_t W, H, color = 0xFF402010; // ABGR in memory → RGBA bytes 10 20 40 FF
static int32_t mx = -100, my = -100;
static int dirty = 1;
static uint8_t seed[64];
static int32_t seed_len = -1;

static uint32_t slen(const char *s) { uint32_t n = 0; while (s[n]) n++; return n; }

EXPORT uint32_t tz_abi_version(void) { return 1; }
EXPORT uint32_t tz_fb_ptr(void) { return (uint32_t)(uintptr_t)fb; }
EXPORT uint32_t tz_alloc(uint32_t len) { (void)len; return (uint32_t)(uintptr_t)scratch; }

EXPORT void tz_init(uint32_t w, uint32_t h) {
  W = w; H = h;
  seed_len = fs_read("seed.txt", 8, seed, sizeof seed);
  const char *m = seed_len >= 0 ? "probe: seed found" : "probe: no seed";
  tz_log(m, slen(m));
  set_title("ABI probe", 9);
}

EXPORT void tz_resize(uint32_t w, uint32_t h) { W = w; H = h; dirty = 1; }

EXPORT void tz_event(uint32_t kind, int32_t a, int32_t b, int32_t c) {
  if (kind == 1 && b == 'r') color = 0xFF0000FF;        // pure red
  if (kind == 1 && b == 's' && (c & 1)) {               // Ctrl+S → write file
    fs_write("out/saved.txt", 13, (const uint8_t *)"mentve-ok", 9);
  }
  if (kind == 2) { mx = a; my = b; }
  if (kind == 9999) wbg_unused((uint32_t)c);
  dirty = 1;
}

EXPORT void tz_text(uint32_t ptr, uint32_t len) {
  // Echo pasted text into a file so the test can check UTF-8 round-trip.
  fs_write("pasted.txt", 10, (const uint8_t *)(uintptr_t)ptr, len);
  dirty = 1;
}

EXPORT uint32_t tz_frame(double t) {
  (void)t;
  if (!dirty) return 0;
  dirty = 0;
  uint32_t n = W * H; if (n > MAXPX) n = MAXPX;
  uint32_t bg = seed_len >= 0 ? color : 0xFF000000;
  for (uint32_t i = 0; i < n; i++) fb[i] = bg;
  for (int32_t y = my - 5; y < my + 5; y++)
    for (int32_t x = mx - 5; x < mx + 5; x++)
      if (x >= 0 && y >= 0 && (uint32_t)x < W && (uint32_t)y < H) fb[y * W + x] = 0xFF00FF00;
  return 1;
}
