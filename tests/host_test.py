"""End-to-end test of the browser host with Playwright + real Chrome.

Serves build/testsite over localhost, fills an OPFS directory with a fake
FluxOS layout (apps/<id>/..., data/<id>/...), mounts it through the same
code path as showDirectoryPicker, then drives the app.

Usage: python3 tests/host_test.py [app-id ...]
  With no args, runs the ABI probe checks. With app ids, it just launches
  each app found in build/testsite/assets/apps and takes a screenshot.
"""
import http.server
import json
import zipfile
import os
import pathlib
import socketserver
import sys
import threading

from playwright.sync_api import sync_playwright

ROOT = pathlib.Path(__file__).resolve().parent.parent
SITE = ROOT / "build" / "testsite"
PORT = 8765
NET_PORT = 8766    # a "news site" that lets other pages read it (CORS)
PLAIN_PORT = 8767  # one that does not


FEED = b'<?xml version="1.0"?><rss version="2.0"><channel><title>Pr\xc3\xb3ba</title><item><title>H\xc3\xadr</title></item></channel></rss>'


class NetHandler(http.server.BaseHTTPRequestHandler):
    """Test sites for the network ABI (H1)."""
    cors = True

    def log_message(self, *a):
        pass

    def send(self, code, ctype, body):
        self.send_response(code)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(body)))
        if self.cors:
            self.send_header("Access-Control-Allow-Origin", "*")
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        import time
        from urllib.parse import unquote
        if self.path.startswith("/feed.xml"):
            self.send(200, "application/rss+xml; charset=utf-8", FEED)
        elif self.path.startswith("/missing"):
            self.send(404, "text/html", b"nincs")
        elif self.path.startswith("/bin"):
            self.send(200, "application/octet-stream", b"\x00\x01....")
        elif self.path.startswith("/pic"):
            self.send(200, "image/png", b"\x89PNG....")
        elif self.path.startswith("/big"):
            self.send(200, "text/plain", b"x" * (6 * 1024 * 1024))
        elif self.path.startswith("/slow"):
            time.sleep(3)
            self.send(200, "text/plain", b"late")
        elif self.path.startswith("/proxy?url="):
            self.send(200, "text/plain", b"PROXY " + unquote(self.path[len("/proxy?url="):]).encode())
        else:
            self.send(404, "text/plain", b"?")


class PlainHandler(NetHandler):
    cors = False


def serve_net():
    servers = []
    for port, h in [(NET_PORT, NetHandler), (PLAIN_PORT, PlainHandler)]:
        srv = socketserver.ThreadingTCPServer(("127.0.0.1", port), h)
        srv.daemon_threads = True
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        servers.append(srv)
    return servers


def serve():
    handler = lambda *a, **k: http.server.SimpleHTTPRequestHandler(*a, directory=str(SITE), **k)
    socketserver.TCPServer.allow_reuse_address = True
    httpd = socketserver.TCPServer(("127.0.0.1", PORT), handler)
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    return httpd


# Copies a list of {path, url | text} entries into a fresh OPFS dir and mounts it.
MOUNT_JS = """
async (entries) => {
  const opfs = await navigator.storage.getDirectory();
  for await (const [name] of opfs.entries()) await opfs.removeEntry(name, { recursive: true });
  const root = await opfs.getDirectoryHandle('FluxOS', { create: true });
  for (const e of entries) {
    const parts = e.path.split('/');
    const name = parts.pop();
    let d = root;
    for (const p of parts) d = await d.getDirectoryHandle(p, { create: true });
    const w = await (await d.getFileHandle(name, { create: true })).createWritable();
    if (e.url) await w.write(await (await fetch(e.url)).arrayBuffer());
    else await w.write(e.text);
    await w.close();
  }
  await window.FluxOS.mountHandle(root, false);
  return window.FluxOS.state.apps.map(a => a.manifest.id + (a.error ? ':' + a.error : ''));
}
"""

READ_OPFS_JS = """
async (path) => {
  let d = await (await navigator.storage.getDirectory()).getDirectoryHandle('FluxOS');
  const parts = path.split('/'); const name = parts.pop();
  try {
    for (const p of parts) d = await d.getDirectoryHandle(p);
    return await (await (await d.getFileHandle(name)).getFile()).text();
  } catch { return null; }
}
"""

PIXEL_JS = """
([x, y]) => {
  const c = document.querySelector('.win canvas');
  const d = c.getContext('2d').getImageData(x, y, 1, 1).data;
  return Array.from(d);
}
"""


def check(cond, msg):
    print(("  OK   " if cond else "  FAIL ") + msg)
    if not cond:
        check.failed = True


check.failed = False


def run_probe(page, logs, runtime="worker"):
    manifest = {"id": "probe", "name": "Probe", "icon": "🧪", "abi": 1, "entry": "app.wasm",
                "window": {"width": 300, "height": 200}}
    broken = {"id": "broken", "name": "Broken", "abi": 99}
    apps = page.evaluate(MOUNT_JS, [
        {"path": "apps/probe/manifest.json", "text": json.dumps(manifest)},
        {"path": "apps/probe/app.wasm", "url": "/assets/probe.wasm"},
        {"path": "apps/broken/manifest.json", "text": json.dumps(broken)},
        {"path": "data/probe/seed.txt", "text": "magocska"},
    ])
    check(apps[0].startswith("broken:") and apps[1] == "probe", f"app discovery: {apps}")

    page.dblclick("button.icon[title='Probe']")
    page.wait_for_selector(".win canvas")
    page.wait_for_timeout(300)
    check("probe: seed found" in " ".join(logs), "seed.txt read through VFS at init")
    check("stubbed import __wbindgen_placeholder__.__wbindgen_describe" in " ".join(logs),
          "foreign import stubbed, app still loads")
    check(page.inner_text(".win .t") == "ABI probe", "set_title")
    kind = page.evaluate("() => window.FluxOS.state.windows[0].proc.kind")
    check(kind == runtime, f"app runs in: {kind}")
    px = page.evaluate(PIXEL_JS, [5, 5]); check(px == [0x10, 0x20, 0x40, 255], f"framebuffer blit (RGBA order) {px}")

    box = page.locator(".win canvas").bounding_box()
    page.mouse.click(box["x"] + 50, box["y"] + 60)
    page.wait_for_timeout(100)
    check(page.evaluate(PIXEL_JS, [50, 60]) == [0, 255, 0, 255], "mouse event coordinates")

    page.keyboard.press("r")
    page.wait_for_timeout(100)
    check(page.evaluate(PIXEL_JS, [5, 5]) == [255, 0, 0, 255], "key event with codepoint")

    page.keyboard.press("Control+s")
    page.wait_for_timeout(800)
    check(page.evaluate(READ_OPFS_JS, "data/probe/out/saved.txt") == "mentve-ok",
          "fs_write flushed to disk (nested dir)")
    check(page.inner_text("#sync") == "Mentve", "sync indicator")
    now = page.evaluate("() => performance.timeOrigin + performance.now() - Date.now()")
    check(abs(now) < 50, f"now_ms clock is Unix time ({now:.1f} ms off)")

    page.evaluate("""() => {
      const dt = new DataTransfer(); dt.setData('text/plain', 'árvíztűrő tükörfúrógép');
      document.querySelector('.win canvas').dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true }));
    }""")
    page.wait_for_timeout(800)
    check(page.evaluate(READ_OPFS_JS, "data/probe/pasted.txt") == "árvíztűrő tükörfúrógép",
          "paste → tz_alloc/tz_text UTF-8 round-trip")

    # Resize the window and make sure the app keeps drawing at the new size.
    page.evaluate("() => { const w = document.querySelector('.win'); w.style.width = '500px'; w.style.height = '330px'; }")
    page.wait_for_timeout(300)
    check(page.evaluate(PIXEL_JS, [480, 280]) == [255, 0, 0, 255], "resize → tz_resize + redraw")

    page.click(".win .close")
    page.wait_for_timeout(200)
    check(page.locator(".win").count() == 0, "close window")


GL_PIXEL_JS = """
([x, y]) => {
  const c = document.querySelector('.win canvas');
  const t = document.createElement('canvas');
  t.width = c.width; t.height = c.height;
  const g = t.getContext('2d');
  g.drawImage(c, 0, 0);
  return Array.from(g.getImageData(x, y, 1, 1).data);
}
"""


def mount_mesh(page):
    manifest = {"id": "mesh", "name": "Mesh", "icon": "🔺", "abi": 1, "entry": "app.wasm",
                "window": {"width": 200, "height": 150}}
    page.evaluate(MOUNT_JS, [
        {"path": "apps/mesh/manifest.json", "text": json.dumps(manifest)},
        {"path": "apps/mesh/app.wasm", "url": "/assets/mesh.wasm"},
    ])
    page.dblclick("button.icon[title='Mesh']")
    page.wait_for_selector(".win canvas")
    page.wait_for_timeout(400)


def run_mesh(page, logs):
    """Mesh mode at devicePixelRatio 2."""
    mount_mesh(page)
    win = page.evaluate("() => { const w = window.FluxOS.state.windows[0]; return [w.mode, w.dpr, w.w, w.h, w.canvas.width, w.canvas.height]; }")
    check("probe: mesh" in " ".join(logs) and win[0] == 2, f"mesh mode chosen {win}")
    check(win[4] == win[2] * 2 and win[5] == win[3] * 2, "canvas at device resolution (2×)")
    px = lambda x, y: page.evaluate(GL_PIXEL_JS, [x * 2 + 1, y * 2 + 1])  # css → device px
    check(px(5, 5) == [0x20, 0x30, 0x40, 255], f"clear color {px(5, 5)}")
    check(px(20, 20) == [255, 0, 0, 255], f"solid quad {px(20, 20)}")
    check(px(80, 20) == [255, 0, 0, 255] and px(115, 20) == [0, 255, 0, 255]
          and px(80, 60) == [0, 0, 255, 255] and px(115, 60) == [255, 255, 255, 255],
          "textured quad, nearest filtering")
    # Half-transparent white over clear color, only inside the clip rect.
    got, outside = px(20, 100), px(60, 100)
    want = [0x20 // 2 + 128, 0x30 // 2 + 128, 0x40 // 2 + 128]
    check(all(abs(a - b) <= 1 for a, b in zip(got[:3], want)), f"premultiplied blend {got} ≈ {want}")
    check(outside == [0x20, 0x30, 0x40, 255], f"clip rect {outside}")
    host_ms = page.evaluate("() => window.FluxOS.state.windows[0].hostMs")
    check(host_ms > 0, f"host_frame_ms measured ({host_ms:.2f} ms)")

    page.click(".win canvas")
    page.keyboard.press("p")
    page.wait_for_timeout(200)
    check(px(115, 60) == [0, 0, 0, 255] and px(80, 60) == [0, 0, 255, 255], "texture patch")

    page.evaluate("() => { const w = document.querySelector('.win'); w.style.width = '320px'; w.style.height = '240px'; }")
    page.wait_for_timeout(300)
    win = page.evaluate("() => { const w = window.FluxOS.state.windows[0]; return [w.w, w.canvas.width]; }")
    check(win[1] == win[0] * 2 and px(115, 60) == [0, 0, 0, 255], f"resize keeps textures {win}")

    # Context loss: the host restores textures from its CPU copies.
    page.evaluate("() => { window.__lose = document.querySelector('.win canvas').getContext('webgl2').getExtension('WEBGL_lose_context'); window.__lose.loseContext(); }")
    page.wait_for_timeout(200)
    page.evaluate("() => window.__lose.restoreContext()")
    page.wait_for_timeout(400)
    check(px(115, 60) == [0, 0, 0, 255] and px(20, 20) == [255, 0, 0, 255], "context loss → textures restored")


def run_mesh_fallback(page, logs):
    """?render=fb: the same app falls back to its framebuffer."""
    mount_mesh(page)
    mode = page.evaluate("() => window.FluxOS.state.windows[0].mode")
    check(mode == 1 and "probe: fb" in " ".join(logs), "forced framebuffer fallback")
    check(page.evaluate(PIXEL_JS, [10, 10]) == [90, 90, 90, 255], "fallback framebuffer drawn at 1×")


def shot(page, name):
    """Screenshots for visual review when SHOTS=1."""
    if os.environ.get("SHOTS"):
        page.screenshot(path=str(ROOT / "build" / f"shot-{name}.png"))


def v2_manifest(app_id, perms, exts):
    m = {"id": app_id, "name": app_id.upper(), "icon": "icon.svg", "abi": 2, "entry": "app.wasm",
         "window": {"width": 220, "height": 120}, "permissions": perms,
         "handles": [{"ext": exts, "name": "teszt"}] if exts else []}
    if app_id == "v2s":
        m["names"] = {"en": "Settings probe", "de": "Einstellungsprobe", "fr": "Sonde"}
    # Desktop groups: two probes name theirs, one names an unknown group, the rest none.
    m["category"] = {"v2s": "system", "v2m": "files", "v2n": "bogus"}.get(app_id)
    if m["category"] is None:
        del m["category"]
    return json.dumps(m)


ICON_SVG = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 10 10'><circle cx='5' cy='5' r='4' fill='#5fa8d3'/></svg>"


def run_v2(page, logs):
    """ABI v2: fx names, system files, permissions, files API, dialogs, open-with."""
    entries = [{"path": "system/fonts/test.ttf", "text": "FONTDATA"},
               {"path": "files/docs/a.txt", "text": "alma"},
               {"path": "files/b.md", "text": "# cím"}]
    for app_id, perms, exts in [("v2", ["files:write"], ["txt"]), ("v2b", [], ["md"]),
                                ("v2c", [], ["txt"]), ("v2m", ["files:manage"], []), ("v2s", ["system:settings"], []),
                                ("v2e", ["files:read", "files:export"], []), ("v2k", ["system:backup"], []),
                                ("v2p", ["vault:data"], []), ("v2n", ["net:fetch"], [])]:
        entries += [{"path": f"apps/{app_id}/manifest.json", "text": v2_manifest(app_id, perms, exts)},
                    {"path": f"apps/{app_id}/app.wasm", "url": "/assets/v2.wasm"},
                    {"path": f"apps/{app_id}/icon.svg", "text": ICON_SVG}]
    apps = page.evaluate(MOUNT_JS, entries)
    check(apps == ["v2", "v2b", "v2c", "v2e", "v2k", "v2m", "v2n", "v2p", "v2s"], f"v2 apps discovered {apps}")
    check(page.locator("button.icon img.glyph").count() == 9, "manifest icon files shown")
    groups = page.evaluate("""() => [...document.querySelectorAll('#desktop .group')].map((g) =>
        [g.dataset.category, g.querySelector('h2').textContent, [...g.querySelectorAll('button.icon')].map((b) => b.textContent.trim())])""")
    check([g[0] for g in groups] == ["files", "system", "other"], f"desktop groups in their order, empty ones left out {groups}")
    check(groups[0][2] == ["V2M"] and groups[1][2] == ["V2S"] and "V2N" in groups[2][2] and len(groups[2][2]) == 7, f"an app in its group; unknown or none → other {groups}")
    wm = page.evaluate("""() => { const w = document.getElementById('watermark'); const s = getComputedStyle(w);
        const r = w.getBoundingClientRect(); return [w.textContent, s.pointerEvents, s.color, Math.round(innerWidth - r.right), r.bottom < innerHeight - 40]; }""")
    check(wm[0] == "FluxOS" and wm[1] == "none" and wm[2] == "rgba(255, 255, 255, 0.055)" and wm[3] < 60 and wm[4], f"the name in the bottom right corner, faint and not in the way {wm}")

    def log_of(app_id, prefix, after, timeout=3000):
        tag = f"[{app_id}] {prefix}"
        for _ in range(timeout // 50):
            for line in logs[after:]:
                if line.startswith(tag):
                    return line[len(f"[{app_id}] "):]
            page.wait_for_timeout(50)
        return None

    def cmd(app_id, text, expect="DONE"):
        n = len(logs)
        page.evaluate("""([id, text]) => {
          const w = window.FluxOS.state.windows.find((w) => w.app.manifest.id === id);
          w.canvas.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));
          const dt = new DataTransfer(); dt.setData('text/plain', text);
          w.canvas.dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true }));
        }""", [app_id, text])
        return log_of(app_id, expect, n)

    def opfs(path):
        return page.evaluate(READ_OPFS_JS, path)

    # --- permission prompt + persisted grant
    n = len(logs)
    page.dblclick("button.icon[title='V2']")
    page.wait_for_selector(".dlg-overlay .dlg-btn[data-value='always']")
    check("olvasását és módosítását" in page.inner_text(".dlg-msg"), "permission prompt explains the level")
    shot(page, "permission")
    page.click(".dlg-btn[data-value='always']")
    check(log_of("v2", "INIT abi2", n) is not None, "v2 module recognised by fx_ exports")
    page.wait_for_timeout(300)
    grants = json.loads(opfs("system/grants.json") or "{}")
    check(grants.get("apps", {}).get("v2") == ["files:write"], f"grant persisted to system/grants.json {grants}")
    check(page.locator(".win .titlebar img.ico").count() == 1, "icon file in the title bar")

    check(cmd("v2", "U", "UTC") is not None, "utc_offset_min import")
    check(cmd("v2", "Y fonts/test.ttf", "SYS") == "SYS 8 FONTDATA", "system_read")
    check(cmd("v2", "Y grants.json", "SYS") == "SYS -1 ", "grants.json hidden from system_read")

    # --- files API with files:write
    check(cmd("v2", "R docs/a.txt") == "DONE 1 0 alma", "READ")
    root = cmd("v2", "L ")
    check(root and "d\t0\t0\tdocs|" in root and "\tb.md|" in root and ".lomtar" not in root, f"LIST root {root!r}")
    n = len(logs)
    check(cmd("v2", "W docs/új.txt szia világ").endswith(" 0 "), "WRITE (UTF-8 path and content)")
    check(log_of("v2", "CHANGED", n) is not None, "FILES_CHANGED event")
    check(opfs("files/docs/új.txt") == "szia világ", "written to disk")
    check(cmd("v2", "M docs/sub").split()[2] == "0", "MKDIR")
    check(cmd("v2", "M docs/sub").split()[2] == "-4", "MKDIR existing → EXISTS")
    check(cmd("v2", "C docs/új.txt docs/sub/másolat.txt").split()[2] == "0", "COPY")
    check(cmd("v2", "V docs/sub/másolat.txt docs/áthelyezett.txt").split()[2] == "0", "MOVE")
    check(opfs("files/docs/áthelyezett.txt") == "szia világ" and opfs("files/docs/sub/másolat.txt") is None,
          "MOVE result on disk")
    check(cmd("v2", "C docs/a.txt docs/új.txt").split()[2] == "-4", "COPY onto existing → EXISTS")
    st = cmd("v2", "S docs/a.txt")
    check(st and st.split("\t")[0].endswith(" 0 f") and st.split("\t")[1] == "4", f"STAT {st!r}")
    check(cmd("v2", "T docs/a.txt").split()[2] == "-3", "TRASH needs files:manage → DENIED")
    check(cmd("v2", "R ../titok").split()[2] == "-2", "path escape → INVALID")
    check(cmd("v2", "R nincs.txt").split()[2] == "-1", "missing → NOT_FOUND")

    # --- no permissions: only what the user picks
    n = len(logs)
    page.evaluate("(id) => { window.FluxOS.launch(id); }", "v2b")  # windows now cover the icons
    check(log_of("v2b", "INIT", n) is not None and page.locator(".dlg-overlay").count() == 0,
          "no prompt for an app without permissions")
    check(cmd("v2b", "R docs/a.txt").split()[2] == "-3", "no permission → DENIED")
    check(cmd("v2b", "L ").split()[2] == "-3", "LIST needs files:read")
    n = len(logs)
    cmd("v2b", "O txt 0", "REQ")
    page.wait_for_selector(".dlg-files .dlg-row[data-name='docs']")
    check(page.locator(".dlg-row[data-name='b.md']").count() == 0, "open dialog filters by extension")
    page.dblclick(".dlg-row[data-name='docs']")
    page.click(".dlg-row[data-name='a.txt']")
    shot(page, "open-dialog")
    page.click(".dlg-ok")
    check(log_of("v2b", "DONE", n) == "DONE 3 0 docs/a.txt", "dialog_open returns the chosen path")
    check(cmd("v2b", "R docs/a.txt") == "DONE 4 0 alma", "chosen file readable without permission")
    n = len(logs)
    cmd("v2b", "O - 0", "REQ")
    page.wait_for_selector(".dlg-files")
    page.click(".dlg-cancel")
    check((log_of("v2b", "DONE", n) or "").split()[2] == "-6", "dialog cancel → CANCELLED")
    n = len(logs)
    cmd("v2b", "D jegyzet md", "REQ")
    page.wait_for_selector(".dlg-files .dlg-name")
    check(page.input_value(".dlg-name") == "jegyzet", "save dialog suggests the name")
    page.click(".dlg-ok")
    done = (log_of("v2b", "DONE", n) or "").split()
    check(done[2:] == ["0", "jegyzet.md"], f"dialog_save adds the extension {done}")
    check(cmd("v2b", "W jegyzet.md hello").split()[2] == "0", "saved file writable")
    check(cmd("v2b", "W más.md x").split()[2] == "-3", "other files still DENIED")

    # --- open with: two apps handle .txt → chooser, remembered
    check(cmd("v2b", "X b.md", "OW") == "OW -3", "open_with needs access to the file")
    n = len(logs)
    check(cmd("v2b", "X docs/a.txt", "OW") == "OW 0", "open_with accepted")
    page.wait_for_selector(".dlg-app[data-id='v2c']")
    shot(page, "chooser")
    page.click(".dlg-app[data-id='v2c']")
    page.check(".dlg-always")
    page.click(".dlg-btn[data-value='ok']")
    check(log_of("v2c", "OPEN docs/a.txt", n) is not None, "fx_open delivered to the chosen app")
    check(cmd("v2c", "R docs/a.txt") == "DONE 1 0 alma", "opened file readable by that app")
    page.wait_for_timeout(300)
    grants = json.loads(opfs("system/grants.json") or "{}")
    check(grants.get("associations", {}).get("txt") == "v2c", f"association remembered {grants}")

    # --- files:manage: trash, and the trash becomes visible
    page.evaluate("(id) => { window.FluxOS.launch(id); }", "v2m")
    page.click(".dlg-btn[data-value='once']")
    page.wait_for_timeout(300)
    grants = json.loads(opfs("system/grants.json") or "{}")
    check("v2m" not in grants.get("apps", {}), "'Csak most' is not persisted")
    tr = cmd("v2m", "T docs/áthelyezett.txt")
    check(tr and tr.split()[2] == "0" and tr.split()[3].startswith(".lomtar/"), f"TRASH {tr!r}")
    check(opfs("files/docs/áthelyezett.txt") is None, "trashed file left its folder")
    check(".lomtar" in (cmd("v2m", "L ") or ""), "manage sees .lomtar")
    check(cmd("v2", "E").split()[2] == "-3", "EMPTY_TRASH needs files:manage")
    n = len(logs)
    cmd("v2m", "E", "REQ")
    page.wait_for_selector(".dlg-btn[data-value='yes']")
    check("2 elem" in page.inner_text(".dlg-msg") or "1 elem" in page.inner_text(".dlg-msg"), "host asks before emptying the trash")
    page.click(".dlg-btn[data-value='no']")
    check((log_of("v2m", "DONE", n) or "").split()[2] == "-6", "declined → CANCELLED, nothing deleted")
    check(".lomtar" in (cmd("v2m", "L ") or ""), "trash kept after declining")
    n = len(logs)
    cmd("v2m", "E", "REQ")
    page.click(".dlg-btn[data-value='yes']")
    check((log_of("v2m", "DONE", n) or "").split()[2] == "0", "EMPTY_TRASH after confirming")
    check(".lomtar" not in (cmd("v2m", "L ") or "x.lomtar"), "trash gone")

    # --- drop from the computer: staged by the host, imported where the app says
    n = len(logs)
    page.evaluate("""() => {
      const w = window.FluxOS.state.windows.find((w) => w.app.manifest.id === 'v2');
      const dt = new DataTransfer();
      dt.items.add(new File(['behúzott'], 'be.txt'));
      dt.items.add(new File(['másik'], 'a.txt'));
      w.el.dispatchEvent(new DragEvent('drop', { dataTransfer: dt, bubbles: true, cancelable: true }));
    }""")
    drop = log_of("v2", "DROP", n)
    check(drop is not None and drop.split()[2] == "2", f"DROP event with the item count {drop!r}")
    res = cmd("v2", f"I docs {drop.split()[1]}") if drop else None
    check(res is not None and res.split()[2] == "0" and "docs/be.txt" in res and "docs/a (2).txt" in res, f"IMPORT writes, taken names get (2) {res!r}")
    check(opfs("files/docs/be.txt") == "behúzott" and opfs("files/docs/a (2).txt") == "másik", "dropped files on disk")
    check(opfs("files/docs/a.txt") == "alma", "existing file untouched")
    check(cmd("v2", f"I docs {drop.split()[1]}").split()[2] == "-1" if drop else False, "a drop is imported once")

    # --- notify: a toast on the desktop; minimized apps still get frames
    check(cmd("v2", "N Emlékeztető 09:00 Fogorvos (15 perc múlva)", "NOTIFIED") is not None, "notify import")
    page.wait_for_selector("#toasts .toast", timeout=2000)
    check(page.inner_text("#toasts .toast .toast-title") == "Emlékeztető", "toast title")
    check("09:00 Fogorvos" in page.inner_text("#toasts .toast .toast-body"), "toast body")
    check("V2" in page.inner_text("#toasts .toast .toast-app"), "toast names the app")
    page.click("#toasts .toast .toast-x")
    check(page.locator("#toasts .toast").count() == 0, "toast can be closed")
    check(cmd("v2", "A", "ARMED") is not None, "timer armed")
    n = len(logs)
    page.evaluate("""() => { const w = window.FluxOS.state.windows.find((w) => w.app.manifest.id === 'v2'); w.el.querySelector('.min').click(); }""")
    check(log_of("v2", "TICK", n, timeout=4000) is not None, "minimized app still gets frames (timers run)")

    # --- system settings: only with system:settings; every app hears about the change
    page.evaluate("(id) => { window.FluxOS.launch(id); }", "v2s")
    page.wait_for_selector(".dlg-btn[data-value='always']")
    check("beállításainak" in page.inner_text(".dlg-msg"), "host asks for system:settings")
    page.click(".dlg-btn[data-value='always']")
    page.wait_for_timeout(300)
    n = len(logs)
    check(cmd("v2s", 'G lang "en"', "SET") == "SET 0", "settings_set with the permission")
    seen = log_of("v2", "SETTINGS", n)
    check(seen is not None and '"lang": "en"' in seen, f"other apps get SETTINGS_CHANGED and the new file {seen!r}")
    page.wait_for_timeout(300)
    check('"lang": "en"' in (opfs("system/settings.json") or ""), "settings.json written to the drive")
    grants = json.loads(opfs("system/grants.json") or "{}")
    check("system:settings" in grants.get("apps", {}).get("v2s", []), f"system:settings remembered {grants}")
    check(cmd("v2", 'G lang "de"', "SET") == "SET -3", "no permission → DENIED")
    check(cmd("v2s", 'G lang "xx"', "SET") == "SET -2", "unknown language → INVALID")
    check(cmd("v2s", "G zoom 3", "SET") == "SET -2", "zoom out of range → INVALID")
    check(cmd("v2s", "G theme 1", "SET") == "SET -2", "unknown key → INVALID")
    n = len(logs)
    check(cmd("v2s", "G zoom 1.25", "SET") == "SET 0", "zoom set")
    seen = log_of("v2", "SETTINGS", n)
    check(seen is not None and '"zoom": 1.25' in seen and '"lang": "en"' in seen, f"both values kept {seen!r}")
    check(page.evaluate("() => document.documentElement.lang") == "en", "the host's own UI follows the language")
    names = page.evaluate("() => [...document.querySelectorAll('button.icon')].map((b) => b.textContent.trim())")
    check(any("Settings probe" in n for n in names) and any(n.endswith("V2") for n in names), f"desktop names from the manifest's names {names}")
    heads = page.evaluate("() => [...document.querySelectorAll('#desktop .group h2')].map((h) => h.textContent)")
    check(heads == ["Files", "System", "Other"], f"group titles translated {heads}")
    check(page.get_attribute("#btn-home", "title") == "Desktop", "static host text translated")
    titles = page.evaluate("() => window.FluxOS.state.windows.map((w) => w.el.querySelector('.close').title)")
    check(titles and all(t == "Close" for t in titles), f"open windows' buttons translated {titles}")

    # --- the computer's Downloads folder (Z1b): attached read-only as @downloads
    page.evaluate("""async () => {
      const opfs = await navigator.storage.getDirectory();
      const dl = await opfs.getDirectoryHandle('Letoltesek', { create: true });
      const w = await (await dl.getFileHandle('minta.txt', { create: true })).createWritable();
      await w.write('letöltve'); await w.close();
      // The browser's folder picker cannot be driven from a test: it answers with this folder.
      window.showDirectoryPicker = async () => dl;
    }""")
    def done_of(app_id, text):
        """Sends a command that opens a host dialog; returns the line count before it."""
        n = len(logs)
        cmd(app_id, text, "REQ")
        return n
    def done_line(app_id, n):
        return log_of(app_id, "DONE", n)
    check(cmd("v2", "L @downloads").split()[2] == "-1", "nothing attached → NOT_FOUND")
    n = done_of("v2", "Q")
    page.wait_for_selector(".dlg-btn[data-value='no']")
    msg = page.inner_text(".dlg-msg")  # the UI is in English by now (settings test)
    check("Downloads folder" in msg or "Letöltések mappáját" in msg, f"host explains before the folder picker {msg!r}")
    page.click(".dlg-btn[data-value='no']")
    check(done_line("v2", n).split()[2] == "-6", "cancelled → CANCELLED")
    n = done_of("v2", "Q")
    page.wait_for_selector(".dlg-btn[data-value='pick']")
    page.click(".dlg-btn[data-value='pick']")
    res = done_line("v2", n)
    check(res is not None and res.split()[2] == "0" and "Letoltesek" in res, f"attached, answers the folder's name {res!r}")
    res = cmd("v2", "L @downloads")
    check(res.split()[2] == "0" and "minta.txt" in res, f"its files are listed {res!r}")
    res = cmd("v2", "R @downloads/minta.txt")
    check(res.split()[2] == "0" and "letöltve" in res, f"and read {res!r}")
    check(cmd("v2", "W @downloads/új.txt x").split()[2] == "-7", "writing into it → READ_ONLY")
    check(cmd("v2", "M @downloads/mappa").split()[2] == "-7", "mkdir in it → READ_ONLY")
    check(cmd("v2", "V @downloads/minta.txt docs/m2.txt").split()[2] == "-7", "moving out of it → READ_ONLY")
    check(cmd("v2", "C docs/a.txt @downloads/a.txt").split()[2] == "-7", "copying into it → READ_ONLY")
    check(cmd("v2", "C @downloads/minta.txt docs/minta.txt").split()[2] == "0", "copying out of it")
    page.wait_for_timeout(200)
    check(opfs("files/docs/minta.txt") == "letöltve", "the copy is in files/")
    check(page.evaluate("""async () => { const d = await (await navigator.storage.getDirectory()).getDirectoryHandle('Letoltesek');
      for await (const [n] of d.entries()) if (n !== 'minta.txt') return false; return true; }"""), "nothing changed in the Downloads folder")
    n = len(logs)
    cmd("v2", "O - 0", "REQ")
    page.wait_for_selector(".dlg-place")
    places = page.eval_on_selector_all(".dlg-place", "(bs) => bs.map((b) => [b.dataset.path, b.textContent])")
    check([p for p, _ in places] == ["", "@downloads"] and places[1][1] in ("Downloads", "Letöltések"), f"the open dialog offers the Downloads folder {places}")
    page.click(".dlg-place[data-path='@downloads']")
    page.wait_for_selector(".dlg-row[data-name='minta.txt']")
    check(page.locator(".dlg-mkdir").is_hidden(), "no new folder in the read-only place")
    page.dblclick(".dlg-row[data-name='minta.txt']")
    res = log_of("v2", "DONE", n)
    check(res is not None and "@downloads/minta.txt" in res, f"a file picked there {res!r}")
    n = done_of("v2", "H")
    check(done_line("v2", n).split()[2] == "0", "detached")
    check(cmd("v2", "L @downloads").split()[2] == "-1", "after detaching → NOT_FOUND")

    # --- files:export: downloads (one file as it is, more in a zip), browser tabs, printing
    page.evaluate("(id) => { window.FluxOS.launch(id); }", "v2e")
    for _ in range(2):  # files:read, then files:export
        page.wait_for_selector(".dlg-btn[data-value='always']")
        if "kiadni a gépre" in page.inner_text(".dlg-msg"):
            check(True, "host asks for files:export")
        page.click(".dlg-btn[data-value='always']")
        page.wait_for_timeout(200)
    page.wait_for_timeout(300)
    grants = json.loads(opfs("system/grants.json") or "{}")
    check("files:export" in grants.get("apps", {}).get("v2e", []), f"files:export remembered {grants}")
    with page.expect_download() as dl:
        check(cmd("v2e", "K docs/a.txt", "EXP") == "EXP 0", "file_export with the permission")
    d = dl.value
    check(d.suggested_filename == "a.txt" and open(d.path(), encoding="utf-8").read() == "alma", f"one file downloads as it is ({d.suggested_filename})")
    with page.expect_download() as dl:
        check(cmd("v2e", "K docs|b.md", "EXP") == "EXP 0", "several items")
    d = dl.value
    with zipfile.ZipFile(d.path()) as z:
        names = sorted(z.namelist())
        # docs/ holds what the earlier steps wrote too; every entry is under docs/ or is b.md.
        ok = "b.md" in names and "docs/a.txt" in names and all(n == "b.md" or n.startswith("docs/") for n in names) \
            and z.read("docs/a.txt") == b"alma" and z.read("b.md").decode() == "# cím" and z.testzip() is None
    check(d.suggested_filename.startswith("FluxOS-") and d.suggested_filename.endswith(".zip") and ok, f"several items in a zip {d.suggested_filename} {names}")
    with page.expect_download() as dl:
        cmd("v2e", "K docs", "EXP")
    check(dl.value.suggested_filename == "docs.zip", "a folder downloads as <name>.zip")
    check(cmd("v2", "K docs/a.txt", "EXP") == "EXP -3", "no files:export → DENIED")
    check(cmd("v2e", "K ../x", "EXP") == "EXP -2", "bad path → INVALID")
    check(cmd("v2e", "B text/html 0 <b>x</b>", "SHOW") == "SHOW -2", "only PDF, pictures and text are shown")
    check(cmd("v2", "B text/plain 0 x", "SHOW") == "SHOW -3", "browser_show needs files:export too")
    popup_text = None
    try:
        with page.context.expect_page(timeout=3000) as pg:
            check(cmd("v2e", "B text/plain 0 helló böngésző", "SHOW") == "SHOW 0", "browser_show with the permission")
        tab = pg.value
        tab.wait_for_load_state()
        popup_text = tab.inner_text("body")
        tab.close()
    except Exception:
        popup_text = page.inner_text("#toasts") if page.locator("#toasts").count() else None
    check(popup_text is not None and ("helló böngésző" in popup_text or "letiltotta" in popup_text), f"a new tab with the text, or a notice when blocked ({popup_text!r})")
    check(cmd("v2e", "B application/pdf 1 %PDF-1.4", "SHOW") == "SHOW 0", "printing asked")
    page.wait_for_timeout(300)
    check(page.locator("iframe.print-frame").count() == 1, "the print frame is in the page")

    # --- system:backup (Z1c): the whole drive into a zip; restore into a new folder, overwriting nothing
    page.evaluate("""async () => {
      const opfs = await navigator.storage.getDirectory();
      const root = await opfs.getDirectoryHandle('FluxOS');
      const put = async (path, text) => {
        let d = root; const parts = path.split('/'); const name = parts.pop();
        for (const p of parts) d = await d.getDirectoryHandle(p, { create: true });
        const w = await (await d.getFileHandle(name, { create: true })).createWritable(); await w.write(text); await w.close();
      };
      await put('data/zz/state.json', '{"n":1}');
      await put('data/yy/state.json', '{"régi":true}');
      await put('files/.lomtar/kidobott.txt', 'szemét');
      // The browser's save and open pickers cannot be driven from a test: they answer with OPFS files.
      window.showSaveFilePicker = async () => opfs.getFileHandle('mentes.zip', { create: true });
      window.__openZip = 'mentes.zip';
      window.showOpenFilePicker = async () => [await opfs.getFileHandle(window.__openZip)];
    }""")
    page.evaluate("(id) => { window.FluxOS.launch(id); }", "v2k")
    page.wait_for_selector(".dlg-btn[data-value='always']")
    check("backup" in page.inner_text(".dlg-msg") or "mentést" in page.inner_text(".dlg-msg"), "host asks for system:backup")
    page.click(".dlg-btn[data-value='always']")
    page.wait_for_timeout(400)
    check(cmd("v2", "J").split()[2] == "-3", "backup without system:backup → DENIED")
    n = done_of("v2k", "J")
    page.wait_for_selector(".dlg-btn[data-value='go']")
    page.click(".dlg-btn[data-value='no']")
    check(done_line("v2k", n).split()[2] == "-6", "backup cancelled → CANCELLED")
    n = done_of("v2k", "J")
    page.wait_for_selector(".dlg-btn[data-value='go']")
    page.click(".dlg-btn[data-value='go']")
    res = done_line("v2k", n)
    check(res is not None and res.split()[2] == "0" and res.split()[3].startswith("mentes.zip|"), f"backup written {res!r}")
    raw = page.evaluate("""async () => { const f = await (await (await navigator.storage.getDirectory()).getFileHandle('mentes.zip')).getFile();
      const b = new Uint8Array(await f.arrayBuffer()); let s = ''; for (const x of b) s += String.fromCharCode(x); return btoa(s); }""")
    zpath = "/tmp/fluxos-backup-test.zip"
    open(zpath, "wb").write(__import__("base64").b64decode(raw))
    with zipfile.ZipFile(zpath) as z:
        names = z.namelist()
        ok = z.testzip() is None and "files/docs/a.txt" in names and "data/zz/state.json" in names \
            and "FluxOS-backup.txt" in names and not any(".lomtar" in x for x in names) and z.read("files/docs/a.txt") == b"alma"
        count = len([x for x in names if x != "FluxOS-backup.txt"])
    check(ok, f"the zip holds files/ and data/, not the bin {sorted(names)[:12]}")
    check(res.split()[3].split("|")[1] == str(count), f"the answer counts the files ({count})")
    # Restore: zz's data is gone by then (so it comes back), yy still has data (left alone).
    page.evaluate("""async () => { const d = await (await (await navigator.storage.getDirectory()).getDirectoryHandle('FluxOS')).getDirectoryHandle('data');
      await d.removeEntry('zz', { recursive: true });
      const w = await (await (await d.getDirectoryHandle('yy')).getFileHandle('state.json')).createWritable(); await w.write('{"új":true}'); await w.close(); }""")
    n = done_of("v2k", "Z")
    page.wait_for_selector(".dlg-btn[data-value='go']")
    msg = page.inner_text(".dlg-msg")
    page.click(".dlg-btn[data-value='go']")
    res = done_line("v2k", n)
    parts = res.split(" ", 3)[3].split("|") if res else []
    check(res is not None and res.split()[2] == "0" and len(parts) == 5 and parts[4] == "none", f"restored {res!r}")
    folder = parts[0] if parts else ""
    check(folder in msg, f"the dialog names the new folder {folder!r}")
    check(opfs(f"files/{folder}/docs/a.txt") == "alma" and opfs("files/docs/a.txt") == "alma", "documents went into the new folder, the originals stay")
    check(opfs("data/zz/state.json") == '{"n":1}' and "zz" in parts[2].split(","), "an app without data gets its data back")
    check(opfs("data/yy/state.json") == '{"új":true}' and "yy" in parts[3].split(","), "an app with data is left alone")
    # A deflated zip (made elsewhere) restores too, into "… (2)".
    import io
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("files/levél.txt", "tömörítve " * 50)
    page.evaluate("""async (b64) => { const opfs = await navigator.storage.getDirectory();
      const w = await (await opfs.getFileHandle('deflate.zip', { create: true })).createWritable();
      await w.write(Uint8Array.from(atob(b64), (c) => c.charCodeAt(0))); await w.close(); window.__openZip = 'deflate.zip'; }""",
                  __import__("base64").b64encode(buf.getvalue()).decode())
    n = done_of("v2k", "Z")
    page.wait_for_selector(".dlg-btn[data-value='go']")
    page.click(".dlg-btn[data-value='go']")
    res = done_line("v2k", n)
    folder2 = res.split(" ", 3)[3].split("|")[0] if res and res.split()[2] == "0" else ""
    check(folder2 == f"{folder} (2)" and opfs(f"files/{folder2}/levél.txt") == "tömörítve " * 50, f"deflated entries, a second folder {res!r}")
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w") as z:
        z.writestr("valami.txt", "x")
    page.evaluate("""async (b64) => { const opfs = await navigator.storage.getDirectory();
      const w = await (await opfs.getFileHandle('idegen.zip', { create: true })).createWritable();
      await w.write(Uint8Array.from(atob(b64), (c) => c.charCodeAt(0))); await w.close(); window.__openZip = 'idegen.zip'; }""",
                  __import__("base64").b64encode(buf.getvalue()).decode())
    n = done_of("v2k", "Z")
    page.wait_for_selector(".dlg-btn[data-value='go']")
    page.click(".dlg-btn[data-value='go']")
    check(done_line("v2k", n).split()[2] == "-2", "not a FluxOS backup → INVALID")

    # --- the encrypted vault (Z2c): real WebCrypto, files on the drive, access rules
    def form(values, button="go"):
        page.wait_for_selector(".dlg-form")
        for k, v in values.items():
            page.fill(f".dlg-form input[name='{k}']", v)
        page.click(f".dlg-form .dlg-btn[data-value='{button}']")
    def form_error():
        page.wait_for_function("() => (document.querySelector('.dlg-form .dlg-error') || {}).textContent")
        return page.inner_text(".dlg-form .dlg-error")
    def vreq(app, op):
        n = done_of(app, f"v {op}")
        return n
    def vdone(app, n):
        line = done_line(app, n) or ""
        parts = line.split(" ", 3)
        return (parts[2] if len(parts) > 2 else None, parts[3] if len(parts) > 3 else "")
    VAULT_FILES_JS = """async () => { const out = {}; const root = await (await navigator.storage.getDirectory()).getDirectoryHandle('FluxOS');
      const walk = async (d, pre) => { for await (const [n, h] of d.entries()) { if (h.kind === 'directory') await walk(h, pre + n + '/');
        else { const b = new Uint8Array(await (await h.getFile()).arrayBuffer()); let s = ''; for (const x of b) s += String.fromCharCode(x); out[pre + n] = btoa(s); } } };
      try { await walk(await root.getDirectoryHandle('vault'), 'vault/'); } catch {} return out; }"""
    import base64
    def vault_files():
        return {k: base64.b64decode(v) for k, v in page.evaluate(VAULT_FILES_JS).items()}

    n = vreq("v2m", 15)
    check(vdone("v2m", n) == ("0", "none"), "no vault yet")
    check(cmd("v2m", "R @vault/x.txt").split()[2] == "-1", "no vault → NOT_FOUND")
    check(cmd("v2", "v 15", "DONE").split()[2] == "-3", "vault requests need files:manage")
    n = vreq("v2m", 16)
    form({"pw": "rövid", "pw2": "rövid"})
    check(form_error() != "", "a short password is refused")
    form({"pw": "Hosszú jelszó a széfhez", "pw2": "Hosszú jelszó a szefhez"})
    page.wait_for_timeout(200)
    check("match" in form_error() or "egyezik" in form_error(), "the two passwords must match")
    PW = "Hosszú jelszó a széfhez"
    form({"pw": PW, "pw2": PW})
    page.wait_for_selector(".dlg-code", timeout=20000)
    code = page.inner_text(".dlg-code")
    check(len(code.replace("-", "")) == 24 and code.count("-") == 5, f"a recovery code is shown {code!r}")
    check(page.is_disabled(".dlg-btn[data-value='done']"), "'Done' only after confirming the code is kept")
    page.check(".dlg-kept")
    page.click(".dlg-btn[data-value='done']")
    check(vdone("v2m", n)[0] == "0", "vault created")
    n = vreq("v2m", 15)
    check(vdone("v2m", n) == ("0", "unlocked"), "and open")
    check(page.is_visible("#vault-lock"), "the taskbar shows the open vault")
    check(cmd("v2m", "W @vault/Titkok/jelszavak.txt nagyon titkos szöveg").split()[2] == "0", "write into the vault")
    check((cmd("v2m", "R @vault/Titkok/jelszavak.txt") or "").endswith("nagyon titkos szöveg"), "read it back")
    check("Titkok" in (cmd("v2m", "L @vault") or ""), "list the vault")
    vf = vault_files()
    blob = b"".join(vf.values())
    check("vault/vault.json" in vf and "vault/index.bin" in vf, f"files on the drive {sorted(vf)}")
    check(b"titkos" not in blob and b"Titkok" not in blob and b"jelszavak" not in blob and "titkos".encode() not in blob,
          "no plain text on the drive: neither the content nor the names")
    data = [k for k in vf if k.startswith("vault/data/")]
    check(len(data) == 1 and len(vf[data[0]]) == 5 + 12 + 4096 + 16, f"one data file, padded to a 4 KiB block {[len(vf[k]) for k in data]}")
    # Access: other apps only what the user picks.
    check(cmd("v2", "R @vault/Titkok/jelszavak.txt").split()[2] == "-3", "an app without files:manage cannot read the vault")
    check(cmd("v2", "L @vault").split()[2] == "-3", "nor list it")
    check(cmd("v2", "W @vault/x.txt y").split()[2] == "-3", "nor write into it")
    check("@vault" not in (cmd("v2", "L ") or ""), "the vault is not inside the documents")
    n = len(logs)
    cmd("v2", "O - 0", "REQ")
    page.wait_for_selector(".dlg-place[data-path='@vault']")
    page.click(".dlg-place[data-path='@vault']")
    page.dblclick(".dlg-row[data-name='Titkok']")
    page.dblclick(".dlg-row[data-name='jelszavak.txt']")
    res = log_of("v2", "DONE", n)
    check(res is not None and "@vault/Titkok/jelszavak.txt" in res, f"picked in the open dialog {res!r}")
    check((cmd("v2", "R @vault/Titkok/jelszavak.txt") or "").endswith("nagyon titkos szöveg"), "the picked file is readable for that app")
    check(cmd("v2", "W @vault/Titkok/jelszavak.txt új titok").split()[2] == "0", "and writable")
    check(cmd("v2", "R @vault/Titkok/más.txt").split()[2] == "-3", "but nothing else in the vault")
    # Closed: an app's access asks for the password; wrong, then right; or cancelled → LOCKED.
    n = vreq("v2m", 18)
    check(vdone("v2m", n)[0] == "0" and page.evaluate("() => window.FluxOS.state.vault === null"), "locked")
    check(not page.is_visible("#vault-lock"), "the padlock goes from the taskbar")
    n = done_of("v2", "R @vault/Titkok/jelszavak.txt")
    form({"pw": "nem ez a jelszó"})
    check(form_error() != "", "a wrong password is refused")
    form({"pw": PW})
    check((done_line("v2", n) or "").endswith("új titok"), "opened for the app's access, which then goes on")
    page.evaluate("() => window.FluxOS.lockVault()")
    n = done_of("v2", "R @vault/Titkok/jelszavak.txt")
    page.wait_for_selector(".dlg-form")
    page.click(".dlg-form .dlg-btn[data-value='no']")
    check(done_line("v2", n).split()[2] == "-8", "not opened → LOCKED")
    # The recovery code (typed loosely) sets a new password.
    n = vreq("v2m", 17)
    page.wait_for_selector(".dlg-form")
    page.click(".dlg-form .dlg-btn[data-value='forgot']")
    PW2 = "Új jelszó, mert elfelejtettem"
    form({"code": "AAAA-BBBB-CCCC-DDDD-EEEE-FFFF", "pw": PW2, "pw2": PW2})
    check(form_error() != "", "a wrong recovery code is refused")
    form({"code": code.lower().replace("-", " "), "pw": PW2, "pw2": PW2})
    check(vdone("v2m", n)[0] == "0" and (cmd("v2m", "R @vault/Titkok/jelszavak.txt") or "").endswith("új titok"), "opened with the recovery code")
    page.click("#vault-lock")
    check(page.evaluate("() => window.FluxOS.state.vault === null"), "clicking the taskbar padlock locks the vault")
    n = vreq("v2m", 17)
    form({"pw": PW2})
    vdone("v2m", n)
    # A new password: the old one no longer opens it.
    PW3 = "Harmadik jelszó, végleges"
    n = vreq("v2m", 19)
    form({"old": PW, "pw": PW3, "pw2": PW3})
    check(form_error() != "", "changing needs the current password")
    form({"old": PW2, "pw": PW3, "pw2": PW3})
    check(vdone("v2m", n)[0] == "0", "password changed")
    page.evaluate("() => window.FluxOS.lockVault()")
    n = vreq("v2m", 17)
    form({"pw": PW2})
    check(form_error() != "", "the previous password no longer opens it")
    form({"pw": PW3})
    check(vdone("v2m", n)[0] == "0" and (cmd("v2m", "R @vault/Titkok/jelszavak.txt") or "").endswith("új titok"), "the new one does; the files are unchanged")
    # Damage and swaps are found, not read as wrong data.
    cmd("v2m", "W @vault/másik.txt egy másik titok")
    vf = vault_files()
    idx = page.evaluate("() => window.FluxOS.state.vault.index.entries")
    id_a, id_b = idx["Titkok/jelszavak.txt"]["id"], idx["másik.txt"]["id"]
    page.evaluate("""async ([from, to]) => { const d = await (await (await (await navigator.storage.getDirectory()).getDirectoryHandle('FluxOS')).getDirectoryHandle('vault')).getDirectoryHandle('data');
      const b = await (await (await d.getFileHandle(from + '.bin')).getFile()).arrayBuffer();
      const w = await (await d.getFileHandle(to + '.bin')).createWritable(); await w.write(b); await w.close(); }""", [id_a, id_b])
    check(cmd("v2m", "R @vault/másik.txt").split()[2] == "-5", "a file swapped for another one fails (IO), not read as the other")
    page.evaluate("""async (id) => { const d = await (await (await (await navigator.storage.getDirectory()).getDirectoryHandle('FluxOS')).getDirectoryHandle('vault')).getDirectoryHandle('data');
      const f = await d.getFileHandle(id + '.bin'); const b = new Uint8Array(await (await f.getFile()).arrayBuffer()); b[40] ^= 1;
      const w = await f.createWritable(); await w.write(b); await w.close(); }""", id_a)
    check(cmd("v2m", "R @vault/Titkok/jelszavak.txt").split()[2] == "-5", "one changed bit fails (IO)")
    # Deleting in the vault is for good (no bin outside the encryption).
    check(cmd("v2m", "T @vault/másik.txt").split()[2] == "0" and cmd("v2m", "R @vault/másik.txt").split()[2] == "-1", "deleted")
    check(not any("másik" in x for x in (cmd("v2m", "L .lomtar") or "").split("|")), "and not in the bin")
    check(len([k for k in vault_files() if k.startswith("vault/data/")]) == 1, "its encrypted file is gone too")
    check(cmd("v2m", "T @vault").split()[2] == "-2", "the vault itself cannot be deleted")
    # Backup: the vault goes in encrypted; restoring onto a drive with a vault leaves it alone.
    n = done_of("v2k", "J")
    page.wait_for_selector(".dlg-btn[data-value='go']")
    page.click(".dlg-btn[data-value='go']")
    check(done_line("v2k", n).split()[2] == "0", "backup with a vault")
    raw = page.evaluate("""async () => { const f = await (await (await navigator.storage.getDirectory()).getFileHandle('mentes.zip')).getFile();
      const b = new Uint8Array(await f.arrayBuffer()); let s = ''; for (const x of b) s += String.fromCharCode(x); return btoa(s); }""")
    zb = base64.b64decode(raw)
    with zipfile.ZipFile(io.BytesIO(zb)) as z:
        vnames = [x for x in z.namelist() if x.startswith("vault/")]
    check("vault/vault.json" in vnames and "vault/index.bin" in vnames and b"titok" not in zb and b"Titkok" not in zb,
          f"the backup has the vault, encrypted {vnames[:4]}")
    page.evaluate("() => { window.__openZip = 'mentes.zip'; }")
    n = done_of("v2k", "Z")
    page.wait_for_selector(".dlg-btn[data-value='go']")
    page.click(".dlg-btn[data-value='go']")
    res = done_line("v2k", n) or ""
    check(res.split()[2] == "0" and res.endswith("|skipped"), f"restore keeps the drive's own vault {res[-40:]!r}")
    # Closes by itself after a while without use.
    page.evaluate("() => window.FluxOS.vaultLockAfter(1500)")
    page.wait_for_timeout(3500)
    check(page.evaluate("() => window.FluxOS.state.vault === null"), "locked by itself after a while without use")
    page.evaluate("() => window.FluxOS.vaultLockAfter(null)")


    # --- network reads (H1): net:fetch, the host asks once per site; limits; the proxy; open_url
    feed = f"http://127.0.0.1:{NET_PORT}"
    plain = f"http://localhost:{PLAIN_PORT}"
    check(cmd("v2", f"n {feed}/feed.xml").split()[2] == "-3", "no net:fetch → DENIED")
    n = len(logs)
    cmd("v2", "l v2n U", "LAUNCH")
    check(log_of("v2n", "INIT abi2", n, 6000) is not None, "a net:fetch app starts (no question at launch)")
    n = done_of("v2n", f"n {feed}/feed.xml")
    page.wait_for_selector(".dlg-overlay .dlg-btn[data-value='always']")
    msg = page.inner_text(".dlg-msg")
    check("127.0.0.1" in msg and "http" in msg, f"the host asks for the site, and warns about http {msg!r}")
    page.click(".dlg-btn[data-value='always']")
    res = done_line("v2n", n) or ""
    check(res.split()[2] == "0" and f"HTTP 200|{feed}/feed.xml|application/rss+xml||<?xml" in res and "Próba" in res, f"the answer with its status, address and type {res[:120]!r}")
    page.wait_for_timeout(300)
    check('"net_sites": "v2n=127.0.0.1"' in (opfs("system/settings.json") or ""), "the allowed site is kept in the settings")
    check(cmd("v2n", f"n {feed}/missing").split(" ", 3)[3].startswith("HTTP 404"), "an HTTP error is an answer too (no new question)")
    check(cmd("v2n", f"n {feed}/bin").split()[2] == "-2", "neither text nor a picture → INVALID")
    check("|image/png||" in (cmd("v2n", f"n {feed}/pic") or ""), "a picture is read (for articles)")
    check(cmd("v2n", f"n {feed}/big").split()[2] == "-2", "over 5 MB → INVALID")
    check(cmd("v2n", f"n {feed}/slow", "DONE").split()[2] == "-9", "too slow → NET_ERROR (-9)")
    check(cmd("v2n", "n ftp://x/y", "REQ") == "REQ 0", "not http(s) → refused at once")
    n = done_of("v2n", f"n {plain}/feed.xml")
    page.wait_for_selector(".dlg-overlay .dlg-btn[data-value='once']")
    page.click(".dlg-btn[data-value='once']")
    check(done_line("v2n", n).split()[2] == "-9", "a site that does not allow reading (no CORS) → NET_ERROR")
    n = done_of("v2n", f"http://127.0.0.2:{NET_PORT}/feed.xml".join(["n ", ""]))
    page.wait_for_selector(".dlg-overlay .dlg-btn[data-value='no']")
    page.click(".dlg-btn[data-value='no']")
    check(done_line("v2n", n).split()[2] == "-3", "a refused site → DENIED")
    check(cmd("v2n", f"n http://127.0.0.2:{NET_PORT}/feed.xml").split()[2] == "-3" and not page.is_visible(".dlg-overlay"), "and not asked again in this window")
    # Through a proxy (set directly here: the setting itself only takes https).
    check(cmd("v2s", 'G net_proxy "http://nem-titkos.hu/?u="', "SET").startswith("SET") and '"net_proxy"' not in (opfs("system/settings.json") or ""), "an http proxy is not taken")
    page.evaluate(f"() => {{ window.FluxOS.state.settings.net_proxy = '{feed}/proxy?url='; }}")
    res = cmd("v2n", f"n {plain}/feed.xml") or ""
    check(f"|{plain}/feed.xml|" in res and f"PROXY {plain}/feed.xml" in res, f"with a proxy the site is read through it {res[:120]!r}")
    page.evaluate("() => { window.FluxOS.state.settings.net_proxy = ''; }")
    # Settings can only take sites away.
    cmd("v2s", 'G net_sites "v2n=127.0.0.1,gonosz.hu"', "SET")
    page.wait_for_timeout(300)
    check("gonosz.hu" not in (opfs("system/settings.json") or ""), "a site cannot be added through the settings")
    cmd("v2s", 'G net_sites ""', "SET")
    page.wait_for_timeout(300)
    check('"net_sites": ""' in (opfs("system/settings.json") or ""), "but taken away")
    n = done_of("v2n", f"n {feed}/feed.xml")
    page.wait_for_selector(".dlg-overlay .dlg-btn[data-value='no']")
    page.click(".dlg-btn[data-value='no']")
    check(done_line("v2n", n).split()[2] == "-3", "after revoking, the host asks again")
    # A page in a new tab (after the user's click in the app).
    page.evaluate("""() => { window.__opened = []; window.__realOpen = window.open;
        window.open = () => { const w = { opener: 1, location: { replace: (u) => window.__opened.push([w.opener, u]) } }; return w; }; }""")
    check(cmd("v2n", "u https://pelda.hu/cikk?id=1", "OU") == "OU 0", "open_url")
    cmd("v2", "u https://pelda.hu/masik", "OU")
    page.wait_for_timeout(200)
    check(page.evaluate("() => window.__opened") == [[None, "https://pelda.hu/cikk?id=1"]], "opened in a new tab, cut from FluxOS, only for a net:fetch app")
    check(page.locator(".toast").filter(has_text="pelda.hu").count() == 0, "no 'blocked' notice when it opened")
    page.evaluate("() => { window.open = () => null; }")
    cmd("v2n", "u https://pelda.hu/blokkolt", "OU")
    page.wait_for_selector(".toast:has-text('pelda.hu')", timeout=3000)
    page.evaluate("""() => { window.open = () => { const w = { opener: 1, location: { replace: (u) => window.__opened.push([w.opener, u]) } }; return w; }; }""")
    page.locator(".toast").filter(has_text="pelda.hu").first.click()
    page.wait_for_timeout(200)
    check(page.evaluate("() => window.__opened.length") == 2 and page.evaluate("() => window.__opened[1][1]") == "https://pelda.hu/blokkolt", "a blocked tab opens from the notice")
    page.evaluate("() => { window.open = window.__realOpen; }")

    # --- an app's own data in the vault (J1): "@secret/…", vault:data permission, hidden from everyone else
    n = len(logs)
    cmd("v2", "l v2p U", "LAUNCH")
    page.wait_for_selector(".dlg-overlay .dlg-btn[data-value='always']")
    msg = page.inner_text(".dlg-msg")
    check("széfben" in msg or "vault" in msg, f"the vault:data permission is asked for, explained {msg[:60]!r}")
    page.click(".dlg-btn[data-value='always']")
    check(log_of("v2p", "INIT abi2", n, 6000) is not None, "the app starts")
    n = done_of("v2p", "W @secret/jelszavak.tsv titok1")
    form({"pw": PW3})
    check(done_line("v2p", n).split()[2] == "0", "writing its own vault data opens the vault first")
    check((cmd("v2p", "R @secret/jelszavak.tsv") or "").endswith("titok1"), "read back")
    check("jelszavak.tsv" in (cmd("v2p", "L @secret") or ""), "listed")
    check(cmd("v2p", "M @secret/régi").split()[2] == "0" and cmd("v2p", "C @secret/jelszavak.tsv @secret/régi/másolat.tsv").split()[2] == "0", "folders and copies inside it")
    check(".apps" not in (cmd("v2m", "L @vault") or "x"), "Files does not see the apps' vault data")
    check(cmd("v2m", "R @vault/.apps/v2p/jelszavak.tsv").split()[2] == "-3", "nor read it by its real path")
    check(cmd("v2m", "C @vault/.apps/v2p/jelszavak.tsv kint.txt").split()[2] == "-3", "nor copy it out")
    check(cmd("v2m", "W @vault/.apps/v2p/x.tsv y").split()[2] == "-3", "nor write into it")
    check(cmd("v2m", "R @secret/jelszavak.tsv").split()[2] == "-3" and cmd("v2", "L @secret").split()[2] == "-3", "other apps have no @secret without the permission")
    check(cmd("v2p", "R @vault/.apps/v2p/jelszavak.tsv").split()[2] == "-3", "the app itself only through @secret")
    check(cmd("v2p", "R @secret/../x").split()[2] == "-2" and cmd("v2p", "C @secret/jelszavak.tsv kint.txt").split()[2] == "-2", "no way out of it")
    check(cmd("v2p", "T @secret/régi/másolat.tsv").split()[2] == "0" and cmd("v2p", "R @secret/régi/másolat.tsv").split()[2] == "-1", "deleted (for good)")
    page.evaluate("() => window.FluxOS.lockVault()")
    n = done_of("v2p", "R @secret/jelszavak.tsv")
    page.wait_for_selector(".dlg-form")
    page.click(".dlg-form .dlg-btn[data-value='no']")
    check(done_line("v2p", n).split()[2] == "-8", "vault left closed → LOCKED")
    # J2: an app with its own vault data may ask whether the vault is open, open and lock it; not make one.
    check(cmd("v2p", "v 15", "DONE").endswith(" 0 locked"), "vault status for an app with vault:data")
    check(cmd("v2p", "v 16", "DONE").split()[2] == "-3", "but it cannot make a vault")
    r1, r2 = cmd("v2p", "y", "RND"), cmd("v2p", "y", "RND")
    check(r1 and r1.startswith("RND 0 ") and len(r1.split()[2]) == 32 and r1 != r2, f"secure random bytes {r1} {r2}")
    # A copied password is wiped from the clipboard after a while (?clip=700 here).
    page.evaluate("() => { window.__clips = []; navigator.clipboard.writeText = async (t) => { window.__clips.push(t); }; }")
    cmd("v2p", "k jelszó-123", "KEPT")
    page.wait_for_timeout(200)
    check(page.evaluate("() => window.__clips") == ["jelszó-123"], "copied")
    page.wait_for_timeout(1000)
    check(page.evaluate("() => window.__clips") == ["jelszó-123", ""], "and wiped a little later")

    # --- a crash shows the app's last PANIC message
    cmd("v2m", "P", "PANIC")
    page.wait_for_selector(".win .crash")
    check("szándékos teszt-leállás" in page.inner_text(".win .crash"), "crash overlay shows the PANIC text")

    # --- app_launch (Z2b): another app starts (or comes forward) and gets the text as if pasted
    page.evaluate("""() => { const w = window.FluxOS.state.windows.find((w) => w.app.manifest.id === 'v2c');
      if (w) w.el.querySelector('.close').click(); }""")
    page.wait_for_timeout(300)
    n = len(logs)
    check(cmd("v2", "l v2c U", "LAUNCH") == "LAUNCH 0", "app_launch")
    check(log_of("v2c", "UTC", n, 6000) is not None, "the other app started and got the text")
    n = len(logs)
    cmd("v2", "l v2c U", "LAUNCH")
    check(log_of("v2c", "UTC", n) is not None and sum(1 for w in page.evaluate("() => window.FluxOS.state.windows.map((w) => w.app.manifest.id)") if w == "v2c") == 1,
          "a running app comes forward and gets it; no second window")
    check(cmd("v2", "l ../x U", "LAUNCH") == "LAUNCH -2", "a bad app id → INVALID")
    check(cmd("v2", "l nincsilyen U", "LAUNCH") == "LAUNCH 0", "an unknown app: nothing happens")

    # --- RANGE_READ (Z3c): part of a file; a negative offset counts from the end
    cmd("v2", "W docs/tartomány.txt 0123456789")
    check(cmd("v2", "g 2 3 docs/tartomány.txt").endswith(" 0 234"), "RANGE_READ from an offset")
    check(cmd("v2", "g -3 100 docs/tartomány.txt").endswith(" 0 789"), "RANGE_READ from the end, shorter near the end")
    check(cmd("v2", "g 0 99999999 docs/tartomány.txt").split()[2] == "-2", "RANGE_READ over 16 MiB → INVALID")
    check(cmd("v2c", "g 0 4 docs/tartomány.txt").split()[2] == "-3", "RANGE_READ without permission → DENIED")

    # --- audio (Z3c): the host plays files with an <audio> element; events come back as kind 13
    page.evaluate("""async () => {
      const wav = (secs) => { const rate = 8000, n = Math.round(rate * secs), b = new ArrayBuffer(44 + n * 2), v = new DataView(b);
        const w = (o, s) => { for (let i = 0; i < s.length; i++) v.setUint8(o + i, s.charCodeAt(i)); };
        w(0, 'RIFF'); v.setUint32(4, 36 + n * 2, true); w(8, 'WAVE'); w(12, 'fmt '); v.setUint32(16, 16, true);
        v.setUint16(20, 1, true); v.setUint16(22, 1, true); v.setUint32(24, rate, true); v.setUint32(28, rate * 2, true);
        v.setUint16(32, 2, true); v.setUint16(34, 16, true); w(36, 'data'); v.setUint32(40, n * 2, true);
        for (let i = 0; i < n; i++) v.setInt16(44 + i * 2, Math.round(3000 * Math.sin(i / 8)), true);
        return new Uint8Array(b); };
      const root = await (await navigator.storage.getDirectory()).getDirectoryHandle('FluxOS');
      const dir = await (await root.getDirectoryHandle('files')).getDirectoryHandle('zene', { create: true });
      const put = async (name, bytes) => { const w = await (await dir.getFileHandle(name, { create: true })).createWritable(); await w.write(bytes); await w.close(); };
      await put('dal.wav', wav(2)); await put('rövid.wav', wav(1.5)); await put('hosszú.wav', wav(30));
      await put('nem.mp3', new TextEncoder().encode('ez nem hang'));
    }""")
    audio_el = "() => window.FluxOS.state.windows.find((w) => w.app.manifest.id === 'v2').audio?.el"
    n = len(logs)
    check(cmd("v2", "z 1 0 zene/dal.wav", "AUD") == "AUD 0", "audio_cmd LOAD")
    loaded = log_of("v2", "AUDIO 1", n)
    check(loaded is not None and 1900 <= int(loaded.split()[2]) <= 2100, f"LOADED with the length in ms {loaded}")
    cmd("v2", "z 6 0.5", "AUD")
    check(page.evaluate(audio_el.replace("?.el", "?.el.volume")) == 0.5, "VOLUME")
    n = len(logs)
    cmd("v2", "z 2 0", "AUD")
    check(log_of("v2", "AUDIO 2", n) is not None, "PLAY → PLAYING")
    t = log_of("v2", "AUDIO 4", n)
    check(t is not None and int(t.split()[3]) > 1900, f"TIME events with position and length {t}")
    n = len(logs)
    cmd("v2", "z 5 1.7", "AUD")
    check(log_of("v2", "AUDIO 5", n, 3000) is not None, "SEEK near the end, then ENDED")
    cmd("v2", "z 7 0 Próbadal\nElőadó\nAlbum", "AUD")
    page.wait_for_timeout(200)
    check(page.evaluate("() => navigator.mediaSession.metadata && navigator.mediaSession.metadata.title") == "Próbadal",
          "META goes to the system's media panel")
    # Minimized: an ended track wakes the app right away (not on the once-a-second frame).
    # (Commands are pasted, which brings the window forward: so play first, then minimize.)
    n = len(logs)
    cmd("v2", "z 1 0 zene/rövid.wav", "AUD")
    log_of("v2", "AUDIO 1", n)
    n = len(logs)
    cmd("v2", "z 2 0", "AUD")
    page.evaluate("() => window.FluxOS.state.windows.find((w) => w.app.manifest.id === 'v2').el.querySelector('.min').click()")
    ended = log_of("v2", "AUDIO 5", n, 4000)
    i = next((k for k in range(n, len(logs)) if logs[k].startswith("[v2] AUDIO 5")), None)
    woke = None
    for _ in range(6):
        woke = next((k for k in range(i or n, len(logs)) if logs[k] == "[v2] WOKE"), None)
        if woke:
            break
        page.wait_for_timeout(50)
    check(ended is not None and woke is not None, "ENDED while minimized, and a frame came within 300 ms")
    page.evaluate("() => window.FluxOS.state.windows.find((w) => w.app.manifest.id === 'v2').taskBtn.click()")
    page.wait_for_timeout(300)
    # Errors arrive as events; bad requests are refused at once.
    n = len(logs)
    cmd("v2", "z 1 0 zene/nem.mp3", "AUD")
    check(log_of("v2", "AUDIO 6", n) == "AUDIO 6 -2 0", "a file the browser cannot decode → ERROR INVALID")
    n = len(logs)
    cmd("v2", "z 1 0 zene/nincs.wav", "AUD")
    check(log_of("v2", "AUDIO 6", n) == "AUDIO 6 -1 0", "a missing file → ERROR NOT_FOUND")
    n = len(logs)
    cmd("v2", "z 1 0 @vault/titok.wav", "AUD")
    check(log_of("v2", "AUDIO 6", n) == "AUDIO 6 -3 0", "the vault without a pick → ERROR DENIED (the host checks)")
    check(cmd("v2c", "z 1 0 zene/dal.wav", "AUD") == "AUD -3", "no files: permission → DENIED at once")
    check(cmd("v2", "z 9 0", "AUD") == "AUD -2" and cmd("v2", "z 1 0 ../x.wav", "AUD") == "AUD -2", "bad op or path → INVALID")
    # Closing the window stops the sound and frees the file.
    n = len(logs)
    cmd("v2", "z 1 0 zene/hosszú.wav", "AUD")
    log_of("v2", "AUDIO 1", n)
    cmd("v2", "z 2 0", "AUD")
    log_of("v2", "AUDIO 2", n)
    page.evaluate(f"() => {{ window.__el = ({audio_el})(); }}")
    check(page.evaluate("() => !window.__el.paused"), "playing")
    page.evaluate("() => window.FluxOS.state.windows.find((w) => w.app.manifest.id === 'v2').el.querySelector('.close').click()")
    page.wait_for_timeout(800)
    check(page.evaluate("() => window.__el.paused && !window.__el.getAttribute('src')"), "closing the window stops the sound")
    check(page.evaluate("() => navigator.mediaSession.playbackState") == "none", "and the media panel forgets it")
    n = len(logs)
    # (Another window may cover the desktop icon.)
    page.evaluate("() => document.querySelector(\"button.icon[title='V2']\").dispatchEvent(new MouseEvent('dblclick', { bubbles: true }))")
    check(log_of("v2", "INIT abi2", n, 6000) is not None, "v2 opened again")

    # --- alarms (Z2a): notifications at a local time, even with the app closed; missed ones at the next start
    local = """(min) => { const d = new Date(Date.now() + min * 60000); const p = (x) => String(x).padStart(2, '0');
      return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}`; }"""
    def alarms_file():
        page.wait_for_timeout(600)  # the host writes alarms.json a moment later
        return json.loads(opfs("system/alarms.json") or "{}")
    future = page.evaluate(local, 2 * 1440)
    check(cmd("v2", f"a holnap {future} Fogorvos 9:00", "ALARM") == "ALARM 0", "alarm_set")
    check(cmd("v2", "a rossz tegnap Fogorvos x", "ALARM") == "ALARM -2", "a bad time → INVALID")
    a = alarms_file().get("v2", {})
    check("holnap" in a and a["holnap"]["title"] == "Fogorvos", f"kept in system/alarms.json {a}")
    cmd("v2", f"a most {page.evaluate(local, -1)} Esedékes részletek", "ALARM")
    page.wait_for_selector(".toast-title:text('Esedékes')", timeout=6000)
    check("most" not in alarms_file().get("v2", {}), "a due alarm is shown once and forgotten")
    check(cmd("v2", "c holnap", "CLEAR") == "CLEAR 0" and "v2" not in alarms_file(), "alarm_clear")
    # An alarm of a closed app: clicking the notification opens the app.
    page.evaluate("""() => { const w = window.FluxOS.state.windows.find((w) => w.app.manifest.id === 'v2b');
      if (w) w.el.querySelector('.close').click(); }""")
    page.wait_for_timeout(300)
    page.evaluate("""() => { window.FluxOS.state.alarms.v2b = { z: { at: Date.now() - 1000, title: 'Zárt app', body: 'b' } }; }""")
    page.wait_for_selector(".toast-title:text('Zárt app')", timeout=6000)
    check(not page.evaluate("() => window.FluxOS.state.windows.some((w) => w.app.manifest.id === 'v2b')"), "the app is closed")
    page.click(".toast:has(.toast-title:text('Zárt app'))")
    page.wait_for_timeout(800)
    check(page.evaluate("() => window.FluxOS.state.windows.some((w) => w.app.manifest.id === 'v2b')"), "clicking the notification opens the app")
    # The computer's notification area: only after the browser allows it, and only when the tab is not in view.
    page.evaluate("""() => { window.__notes = [];
      window.Notification = class { constructor(t, o) { window.__notes.push(t + ' | ' + o.body); } };
      window.Notification.permission = 'denied';
      window.Notification.requestPermission = async () => window.Notification.permission; }""")
    check(cmd("v2s", "G notify_system true", "SET") == "SET 0", "settings_set notify_system")
    page.wait_for_timeout(500)
    check('"notify_system": false' in (opfs("system/settings.json") or ""), "the browser refused: the setting stays off")
    page.evaluate("() => { window.Notification.permission = 'default'; window.Notification.requestPermission = async () => (window.Notification.permission = 'granted'); }")
    cmd("v2s", "G notify_system true", "SET")
    page.wait_for_timeout(500)
    check('"notify_system": true' in (opfs("system/settings.json") or ""), "the browser allowed it: on")
    page.evaluate("() => Object.defineProperty(document, 'visibilityState', { get: () => 'hidden', configurable: true })")
    cmd("v2", f"a rendszer {page.evaluate(local, -1)} Rendszerértesítés szöveg", "ALARM")
    page.wait_for_timeout(3000)
    notes = page.evaluate("() => window.__notes")
    check(any("Rendszerértesítés" in n for n in notes), f"also in the computer's notification area {notes}")
    page.evaluate("() => { delete document.visibilityState; }")
    # Missed while FluxOS was closed: a summary at the next start (only from the last day).
    page.evaluate("""async () => {
      const h = Date.now() - 3600000;
      const a = { v2: { m1: { at: h, title: 'Elmulasztott egy', body: '1' }, m2: { at: h + 60000, title: 'Elmulasztott kettő', body: '2' },
                        old: { at: Date.now() - 3 * 86400000, title: 'Régi', body: '3' } } };
      const root = await (await navigator.storage.getDirectory()).getDirectoryHandle('FluxOS');
      const sys = await root.getDirectoryHandle('system');
      const w = await (await sys.getFileHandle('alarms.json', { create: true })).createWritable();
      await w.write(JSON.stringify(a)); await w.close();
      await window.FluxOS.mountHandle(root, false);
    }""")
    page.wait_for_timeout(800)
    toasts = page.inner_text("#toasts")
    check(("2 missed reminders" in toasts or "2 elmulasztott" in toasts) and "Elmulasztott kettő" in toasts and "Régi" not in toasts,
          f"missed reminders in one summary, old ones dropped {toasts[-300:]!r}")
    check(alarms_file() == {}, "and forgotten")


WIN_PIXEL_JS = """
([id, x, y]) => {
  const w = window.FluxOS.state.windows.find((w) => w.app.manifest.id === id);
  return Array.from(w.canvas.getContext('2d').getImageData(x, y, 1, 1).data);
}
"""


def run_hang(page, logs):
    """Worker isolation: a hanging app does not stop the others; the watchdog closes it."""
    def manifest(app_id, name, wasm):
        return [{"path": f"apps/{app_id}/manifest.json", "text": json.dumps(
                    {"id": app_id, "name": name, "icon": "⏳", "abi": 1, "entry": "app.wasm",
                     "window": {"width": 260, "height": 160}})},
                {"path": f"apps/{app_id}/app.wasm", "url": f"/assets/{wasm}"}]
    page.evaluate(MOUNT_JS, manifest("probe", "Probe", "probe.wasm") + manifest("hang", "Hang", "hang.wasm")
                  + [{"path": "data/probe/seed.txt", "text": "x"}])
    page.evaluate("window.FluxOS.launch('probe')")
    page.wait_for_timeout(300)
    page.evaluate("window.FluxOS.launch('hang')")
    page.wait_for_timeout(400)
    win = lambda i: page.locator(".win").nth(i)
    page.evaluate("""() => { const ws = document.querySelectorAll('.win'); ws[1].style.left = '420px'; }""")
    check(page.evaluate(WIN_PIXEL_JS, ["hang", 5, 5]) == [0x20, 0x40, 0x80, 255], "hang probe draws")

    win(1).locator("canvas").click()
    page.keyboard.press("w")
    page.wait_for_timeout(100)
    page.keyboard.press("h")
    page.wait_for_selector(".win .hang", timeout=4000)
    check("nem válaszol" in page.inner_text(".win .hang"), "watchdog: \"nem válaszol\" shown")

    # The other app keeps working while this one spins.
    win(0).locator("canvas").click(position={"x": 30, "y": 30})
    page.keyboard.press("r")
    page.wait_for_timeout(200)
    check(page.evaluate(WIN_PIXEL_JS, ["probe", 5, 5]) == [255, 0, 0, 255], "other app still answers while one hangs")
    check(page.evaluate(WIN_PIXEL_JS, ["probe", 30, 30]) == [0, 255, 0, 255], "other app still gets mouse events")

    page.click(".win .hang .wait")
    check(page.locator(".win .hang").count() == 0, "Várok hides the notice")
    page.wait_for_timeout(2500)
    check(page.locator(".win .hang").count() == 1, "notice comes back while it still hangs")
    page.click(".win .hang .kill")
    page.wait_for_timeout(600)
    check(page.evaluate("() => window.FluxOS.state.windows.map(w => w.app.manifest.id).join()") == "probe",
          "Bezárás stops the hanging app, the other stays")
    check(page.evaluate(READ_OPFS_JS, "data/hang/before.txt") == "elotte", "data written before the hang is on disk")


def run_file_url(browser):
    """Workers start from a Blob URL even when the host is opened via file://."""
    page = browser.new_page()
    page.goto((SITE / "index.html").as_uri())
    kind = page.evaluate("() => window.FluxOS.probeRuntime()")
    check(kind == "worker", f"file:// → runtime in {kind}")
    page.close()


def run_apps(page, ids):
    assets = SITE / "assets" / "apps"
    entries = []
    for d in sorted(assets.iterdir()):
        for f in d.rglob("*"):
            if f.is_file():
                entries.append({"path": f"apps/{d.name}/{f.relative_to(d)}", "url": f"/assets/apps/{d.name}/{f.relative_to(d)}"})
    print(page.evaluate(MOUNT_JS, entries))
    for app_id in ids:
        page.evaluate(f"window.FluxOS.launch('{app_id}')")
        page.wait_for_timeout(800)
        page.screenshot(path=str(ROOT / "build" / f"shot-{app_id}.png"))


def main():
    httpd = serve()
    net_servers = serve_net()
    with sync_playwright() as p:
        # A real click in the window allows sound; the tests paste commands, so the policy is relaxed.
        browser = p.chromium.launch(executable_path="/usr/bin/google-chrome",
                                    args=["--no-sandbox", "--autoplay-policy=no-user-gesture-required"])

        def session(name, fn, query="", scale=1):
            logs = []
            page = browser.new_page(viewport={"width": 1100, "height": 720}, device_scale_factor=scale)
            page.on("console", lambda m: logs.append(m.text))
            page.on("pageerror", lambda e: logs.append("PAGEERROR " + str(e)))
            page.goto(f"http://127.0.0.1:{PORT}/index.html{query}")
            print(f"[{name}]")
            fn(page, logs)
            errors = [l for l in logs if "PAGEERROR" in l or ("crashed" in l and "[v2m]" not in l)]
            check(not errors, f"no page errors {errors}")
            page.close()

        if len(sys.argv) > 1:
            session("apps", lambda page, logs: run_apps(page, sys.argv[1:]))
        else:
            session("framebuffer ABI", run_probe)
            session("mesh mode, 2×", run_mesh, "?debug=gl", 2)
            session("mesh fallback", run_mesh_fallback, "?render=fb")
            session("ABI v2", run_v2, "?clip=700&netms=1500")
            session("Worker: lefagyó app", run_hang, "?hang=1500")
            session("tartalék: főszál", lambda page, logs: run_probe(page, logs, "thread"), "?worker=off")
            print("[file://]")
            run_file_url(browser)
        browser.close()
    httpd.shutdown()
    for srv in net_servers:
        srv.shutdown()
    sys.exit(1 if check.failed else 0)


if __name__ == "__main__":
    main()
