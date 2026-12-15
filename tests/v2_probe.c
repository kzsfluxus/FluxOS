// ABI v2 probe in C, driven by pasted commands (one per paste):
//   U                      utc_offset_min          → "UTC <n>"
//   Y <path>               system_read             → "SYS <len> <data>"
//   R|L|S|M|T <path>       read/list/stat/mkdir/trash
//   E                      empty trash (host asks first)
//   Q / H                  attach / detach the computer's Downloads folder (@downloads)
//   W <path> <text…>       write
//   C|V <from> <to>        copy/move
//   O <filter|-> <multi>   dialog_open
//   D <name> <filter|->    dialog_save
//   X <path>               open_with                → "OW <status>"
//   G <key> <json value>   settings_set             → "SET <status>"
//   K <path|path…>         file_export (| between paths) → "EXP <status>"
//   a <id> <when> <title> <body…>  alarm_set (when: YYYY-MM-DDTHH:MM, local) → "ALARM <status>"
//   c <id|->               alarm_clear (- clears all) → "CLEAR <status>"
//   v <op>                 files_request op with no arguments (vault 15–19) → REQ, then DONE
//   l <app id> <text…>     app_launch: the text arrives in that app as if pasted → "LAUNCH <status>"
//   B <mime> <0|1> <text>  browser_show (1 = print)  → "SHOW <status>"
//   g <offset> <len> <path> files_request RANGE_READ (20) → REQ, then DONE
//   z <op> <number> <text…>  audio_cmd (number may have a fraction: 0.5) → "AUD <status>"
//   k <text…>              clipboard_secret (the host wipes it after a while) → "KEPT"
//   y                      random_bytes(16) → "RND <status> <32 hex digits>"
//   n <url>                net_fetch → REQ, then DONE ("HTTP <code>|<url>|<type>||<body>")
//   u <url>                open_url → "OU <status>"
//   P                      logs a PANIC line, then traps
// Results arrive as "DONE <id> <status> <data, newlines as |>"; FILES_CHANGED
// logs "CHANGED"; SETTINGS_CHANGED logs "SETTINGS <settings.json>"; fx_open logs "OPEN <path>";
// the audio event (13) logs "AUDIO <a> <b> <c>", and the first frame after it "WOKE".
// Build: clang --target=wasm32 -O2 -nostdlib -Wl,--no-entry -Wl,--export-dynamic -Wl,--allow-undefined -o v2.wasm v2_probe.c
#include <stdint.h>

#define IMPORT(name) __attribute__((import_module("fx"), import_name(#name)))
#define EXPORT __attribute__((visibility("default")))

IMPORT(log) void fx_log(const char *p, uint32_t n);
IMPORT(utc_offset_min) int32_t utc_offset_min(void);
IMPORT(system_read) int32_t system_read(const char *p, uint32_t n, uint8_t *dst, uint32_t cap);
IMPORT(files_request) uint32_t files_request(uint32_t op, const char *a, uint32_t an, const char *b, uint32_t bn);
IMPORT(files_take) int32_t files_take(uint32_t id, uint8_t *dst, uint32_t cap);
IMPORT(dialog_open) uint32_t dialog_open(const char *f, uint32_t fn, uint32_t multi);
IMPORT(dialog_save) uint32_t dialog_save(const char *n, uint32_t nn, const char *f, uint32_t fn);
IMPORT(open_with) int32_t open_with(const char *p, uint32_t n);
IMPORT(notify) void notify(const char *t, uint32_t tn, const char *b, uint32_t bn);
IMPORT(settings_set) int32_t settings_set(const char *k, uint32_t kn, const char *v, uint32_t vn);
IMPORT(file_export) int32_t file_export(const char *p, uint32_t n);
IMPORT(alarm_set) int32_t alarm_set(const char *i, uint32_t in, const char *w, uint32_t wn, const char *t, uint32_t tn, const char *b, uint32_t bn);
IMPORT(alarm_clear) int32_t alarm_clear(const char *i, uint32_t in);
IMPORT(app_launch) int32_t app_launch(const char *i, uint32_t in, const char *t, uint32_t tn);
IMPORT(browser_show) int32_t browser_show(const char *b, uint32_t bn, const char *m, uint32_t mn, uint32_t print);
IMPORT(now_ms) double now_ms(void);
IMPORT(clipboard_secret) void clipboard_secret(const char *p, uint32_t n);
IMPORT(random_bytes) int32_t random_bytes(uint8_t *dst, uint32_t n);
IMPORT(net_fetch) uint32_t net_fetch(const char *p, uint32_t n);
IMPORT(open_url) int32_t open_url(const char *p, uint32_t n);
IMPORT(audio_cmd) int32_t audio_cmd(uint32_t op, double num, const char *p, uint32_t n);
static int woke_pending = 0;
static double tick_at = 0; // 'A': log TICK on the first frame after this time

static uint32_t W, H;
static int dirty = 1;
static uint32_t fb[512 * 512];
static char scratch[4096];
static uint8_t data[65536];
static char line[70000];
static uint32_t at;

static void put(const char *s, uint32_t n) { for (uint32_t i = 0; i < n && at < sizeof line - 1; i++) line[at++] = s[i] == '\n' ? '|' : s[i]; }
static void puts_(const char *s) { while (*s && at < sizeof line - 1) line[at++] = *s++; }
static void puti(int32_t v) {
  char b[12]; int i = 0; uint32_t u = v < 0 ? (uint32_t)(-v) : (uint32_t)v;
  if (v < 0) line[at++] = '-';
  do { b[i++] = (char)('0' + u % 10); u /= 10; } while (u);
  while (i) line[at++] = b[--i];
}
static void flush(void) { fx_log(line, at); at = 0; }

EXPORT uint32_t fx_abi_version(void) { return 2; }
EXPORT uint32_t fx_fb_ptr(void) { return (uint32_t)(uintptr_t)fb; }
EXPORT uint32_t fx_alloc(uint32_t len) { (void)len; return (uint32_t)(uintptr_t)scratch; }
EXPORT void fx_init(uint32_t w, uint32_t h) { W = w; H = h; puts_("INIT abi2"); flush(); }
EXPORT void fx_resize(uint32_t w, uint32_t h) { W = w; H = h; dirty = 1; }

EXPORT uint32_t fx_frame(double t) {
  if (tick_at > 0 && now_ms() >= tick_at) { tick_at = 0; puts_("TICK"); flush(); }
  if (woke_pending) { woke_pending = 0; puts_("WOKE"); flush(); }
  (void)t;
  if (!dirty) return 0;
  dirty = 0;
  uint32_t n = W * H; if (n > sizeof fb / 4) n = sizeof fb / 4;
  for (uint32_t i = 0; i < n; i++) fb[i] = 0xFF604020;
  return 1;
}

EXPORT void fx_open(uint32_t p, uint32_t n) {
  puts_("OPEN "); put((const char *)(uintptr_t)p, n); flush();
}

EXPORT void fx_event(uint32_t kind, int32_t a, int32_t b, int32_t c) {
  if (kind == 9) {
    int32_t len = files_take((uint32_t)a, data, sizeof data);
    puts_("DONE "); puti(a); puts_(" "); puti(b); puts_(" ");
    if (len > 0) put((const char *)data, (uint32_t)len);
    flush();
  } else if (kind == 10) {
    puts_("CHANGED"); flush();
  } else if (kind == 11) {
    puts_("DROP "); puti(a); puts_(" "); puti(b); flush();
  } else if (kind == 13) {
    puts_("AUDIO "); puti(a); puts_(" "); puti(b); puts_(" "); puti(c); flush();
    if (a != 4) woke_pending = 1;
  } else if (kind == 12) {
    int32_t len = system_read("settings.json", 13, data, sizeof data);
    puts_("SETTINGS ");
    if (len > 0) put((const char *)data, (uint32_t)len);
    flush();
  }
  (void)c;
  dirty = 1;
}

// --- command parsing ------------------------------------------------------------
static const char *cur, *end;
static uint32_t token(const char **s) {
  while (cur < end && *cur == ' ') cur++;
  *s = cur;
  while (cur < end && *cur != ' ') cur++;
  return (uint32_t)(cur - *s);
}
static uint32_t rest(const char **s) {
  if (cur < end && *cur == ' ') cur++;
  *s = cur;
  return (uint32_t)(end - cur);
}
static void req(uint32_t id) { puts_("REQ "); puti((int32_t)id); flush(); }

EXPORT void fx_text(uint32_t p, uint32_t n) {
  cur = (const char *)(uintptr_t)p;
  end = cur + n;
  char cmd = n ? *cur++ : 0;
  const char *a, *b;
  uint32_t an, bn;
  switch (cmd) {
    case 'U': puts_("UTC "); puti(utc_offset_min()); flush(); break;
    case 'Y': {
      an = token(&a);
      int32_t len = system_read(a, an, data, sizeof data);
      puts_("SYS "); puti(len); puts_(" ");
      if (len > 0) put((const char *)data, (uint32_t)len);
      flush();
      break;
    }
    case 'R': an = token(&a); req(files_request(1, a, an, 0, 0)); break;
    case 'L': an = token(&a); req(files_request(3, a, an, 0, 0)); break;
    case 'S': an = token(&a); req(files_request(4, a, an, 0, 0)); break;
    case 'M': an = token(&a); req(files_request(5, a, an, 0, 0)); break;
    case 'T': an = token(&a); req(files_request(8, a, an, 0, 0)); break;
    case 'E': req(files_request(9, 0, 0, 0, 0)); break;
    case 'Q': req(files_request(11, 0, 0, 0, 0)); break;
    case 'H': req(files_request(12, 0, 0, 0, 0)); break;
    case 'J': req(files_request(13, 0, 0, 0, 0)); break;
    case 'Z': req(files_request(14, 0, 0, 0, 0)); break;
    case 'W': an = token(&a); bn = rest(&b); req(files_request(2, a, an, b, bn)); break;
    case 'C': an = token(&a); bn = token(&b); req(files_request(7, a, an, b, bn)); break;
    case 'V': an = token(&a); bn = token(&b); req(files_request(6, a, an, b, bn)); break;
    case 'O': {
      an = token(&a); bn = token(&b);
      if (an == 1 && *a == '-') an = 0;
      req(dialog_open(a, an, bn && *b == '1'));
      break;
    }
    case 'D': {
      an = token(&a); bn = token(&b);
      if (bn == 1 && *b == '-') bn = 0;
      req(dialog_save(a, an, b, bn));
      break;
    }
    case 'a': {
      const char *w, *t, *bd;
      an = token(&a);
      uint32_t wn = token(&w), tn = token(&t), bdn = rest(&bd);
      puts_("ALARM "); puti(alarm_set(a, an, w, wn, t, tn, bd, bdn)); flush();
      break;
    }
    case 'l': an = token(&a); bn = rest(&b); puts_("LAUNCH "); puti(app_launch(a, an, b, bn)); flush(); break;
    case 'v': {  // v <op>: a request with no arguments (the vault's 15–19)
      uint32_t op = 0;
      an = token(&a);
      for (uint32_t i = 0; i < an; i++) op = op * 10 + (uint32_t)(a[i] - '0');
      req(files_request(op, 0, 0, 0, 0));
      break;
    }
    case 'c': an = token(&a); if (an == 1 && *a == '-') an = 0; puts_("CLEAR "); puti(alarm_clear(a, an)); flush(); break;
    case 'X': an = token(&a); puts_("OW "); puti(open_with(a, an)); flush(); break;
    case 'N': an = token(&a); bn = rest(&b); notify(a, an, b, bn); puts_("NOTIFIED"); flush(); break;
    case 'I': an = token(&a); bn = rest(&b); req(files_request(10, a, an, b, bn)); break;
    case 'G': an = token(&a); bn = rest(&b); puts_("SET "); puti(settings_set(a, an, b, bn)); flush(); break;
    case 'K': {
      an = rest(&a);
      if (an > sizeof scratch) an = sizeof scratch;
      for (uint32_t i = 0; i < an; i++) scratch[i] = a[i] == '|' ? '\n' : a[i];
      puts_("EXP "); puti(file_export(scratch, an)); flush();
      break;
    }
    case 'B': {
      an = token(&a);
      const char *pr; uint32_t pn = token(&pr);
      bn = rest(&b);
      puts_("SHOW "); puti(browser_show(b, bn, a, an, pn && *pr == '1')); flush();
      break;
    }
    case 'g': {
      const char *o, *l; uint32_t on = token(&o), ln = token(&l);
      an = token(&a);
      // b = "<offset>:<len>"
      uint32_t k = 0;
      for (uint32_t i = 0; i < on; i++) scratch[k++] = o[i];
      scratch[k++] = ':';
      for (uint32_t i = 0; i < ln; i++) scratch[k++] = l[i];
      req(files_request(20, a, an, scratch, k));
      break;
    }
    case 'z': {
      const char *o, *nm; uint32_t on = token(&o), nn = token(&nm);
      bn = rest(&b);
      uint32_t op = 0;
      for (uint32_t i = 0; i < on; i++) op = op * 10 + (uint32_t)(o[i] - '0');
      double num = 0, scale = 0; int neg = 0;
      for (uint32_t i = 0; i < nn; i++) {
        if (nm[i] == '-') neg = 1;
        else if (nm[i] == '.') scale = 1;
        else { num = num * 10 + (nm[i] - '0'); if (scale) scale *= 10; }
      }
      if (scale) num /= scale;
      if (neg) num = -num;
      puts_("AUD "); puti(audio_cmd(op, num, b, bn)); flush();
      break;
    }
    case 'k': bn = rest(&b); clipboard_secret(b, bn); puts_("KEPT"); flush(); break;
    case 'y': {
      uint8_t r[16];
      int32_t st = random_bytes(r, 16);
      puts_("RND "); puti(st); puts_(" ");
      for (int i = 0; i < 16; i++) { line[at++] = "0123456789abcdef"[r[i] >> 4]; line[at++] = "0123456789abcdef"[r[i] & 15]; }
      flush();
      break;
    }
    case 'n': an = token(&a); req(net_fetch(a, an)); break;
    case 'u': an = token(&a); puts_("OU "); puti(open_url(a, an)); flush(); break;
    case 'A': an = token(&a); tick_at = now_ms() + 1500; puts_("ARMED"); flush(); break;
    case 'P': puts_("PANIC: szándékos teszt-leállás"); flush(); __builtin_trap();
    default: puts_("UNKNOWN"); flush();
  }
}
