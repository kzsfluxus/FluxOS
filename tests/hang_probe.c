// ABI v1 app that can be made to hang, for the Worker watchdog test.
// Keys: 'w' writes data/hang/before.txt, 'h' spins forever.
#include <stdint.h>

#define IMPORT(name) __attribute__((import_module("tz"), import_name(#name)))
#define EXPORT __attribute__((visibility("default")))

IMPORT(log) void tz_log(const char *p, uint32_t n);
IMPORT(fs_write) int32_t fs_write(const char *p, uint32_t n, const uint8_t *src, uint32_t len);

#define MAXPX (1600 * 1200)
static uint32_t fb[MAXPX];
static uint8_t scratch[1024];
static uint32_t W, H;
static volatile uint32_t spin;
static int dirty = 1;

EXPORT uint32_t tz_abi_version(void) { return 1; }
EXPORT uint32_t tz_fb_ptr(void) { return (uint32_t)(uintptr_t)fb; }
EXPORT uint32_t tz_alloc(uint32_t len) { (void)len; return (uint32_t)(uintptr_t)scratch; }
EXPORT void tz_init(uint32_t w, uint32_t h) { W = w; H = h; }
EXPORT void tz_resize(uint32_t w, uint32_t h) { W = w; H = h; dirty = 1; }
EXPORT void tz_text(uint32_t p, uint32_t n) { (void)p; (void)n; }

EXPORT void tz_event(uint32_t kind, int32_t a, int32_t b, int32_t c) {
  (void)a; (void)c;
  if (kind == 1 && b == 'w') {
    fs_write("before.txt", 10, (const uint8_t *)"elotte", 6);
    tz_log("hang: wrote", 11);
  }
  if (kind == 1 && b == 'h') {
    tz_log("hang: spinning", 14);
    for (;;) spin++;
  }
}

EXPORT uint32_t tz_frame(double t) {
  (void)t;
  if (!dirty) return 0;
  dirty = 0;
  uint32_t n = W * H; if (n > MAXPX) n = MAXPX;
  for (uint32_t i = 0; i < n; i++) fb[i] = 0xFF804020;
  return 1;
}
