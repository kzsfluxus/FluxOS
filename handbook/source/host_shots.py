"""Host screenshots for the handbook, in every language: start screen, desktop, a permission prompt.

Usage (from the project root, after build.sh has made build/testsite):
    python3 handbook/source/host_shots.py
Writes handbook/source/img/<lang>/{start,desktop,permission}.png.
"""
import json, pathlib, sys, threading, http.server, socketserver, functools

ROOT = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tests"))
from playwright.sync_api import sync_playwright  # noqa: E402
import host_test as ht  # noqa: E402

OUT = pathlib.Path(__file__).resolve().parent / "img"
LOCALES = {"hu": "hu-HU", "en": "en-GB", "de": "de-DE", "fr": "fr-FR"}
SITE = str(ROOT / "build" / "testsite")


class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *a):
        pass


socketserver.TCPServer.allow_reuse_address = True
httpd = socketserver.TCPServer(("127.0.0.1", 8811), functools.partial(Quiet, directory=SITE))
threading.Thread(target=httpd.serve_forever, daemon=True).start()


def drive(lang):
    entries = [{"path": "system/settings.json", "text": json.dumps({"lang": lang})}]
    for app in ["files", "editor", "calendar", "photo", "calculator", "sheet", "writer", "settings", "search", "todo", "archive", "music", "books", "passwords", "news"]:
        d = ROOT / "apps" / app
        m = json.loads((d / "manifest.json").read_text())
        entries.append({"path": f"apps/{app}/manifest.json", "text": (d / "manifest.json").read_text()})
        if m.get("icon", "").endswith(".svg"):
            entries.append({"path": f"apps/{app}/{m['icon']}", "text": (d / m["icon"]).read_text()})
        entries.append({"path": f"apps/{app}/app.wasm", "text": "x"})
    return entries


def pad_clip(box, pad=40):
    return {"x": max(0, box["x"] - pad), "y": max(0, box["y"] - pad), "width": box["width"] + 2 * pad, "height": box["height"] + 2 * pad}


with sync_playwright() as p:
    b = p.chromium.launch(executable_path="/usr/bin/google-chrome", args=["--no-sandbox"])
    for lang, locale in LOCALES.items():
        (OUT / lang).mkdir(parents=True, exist_ok=True)
        ctx = b.new_context(viewport={"width": 1280, "height": 760}, device_scale_factor=1.5, locale=locale)
        page = ctx.new_page()
        page.goto("http://127.0.0.1:8811/index.html")
        page.wait_for_timeout(500)
        page.screenshot(path=str(OUT / lang / "start.png"), clip=pad_clip(page.locator("#mount .card").bounding_box()))
        page.evaluate(ht.MOUNT_JS, drive(lang))
        page.wait_for_timeout(600)
        page.set_viewport_size({"width": 1280, "height": 200})
        page.wait_for_timeout(300)
        page.screenshot(path=str(OUT / lang / "desktop.png"))
        page.set_viewport_size({"width": 1280, "height": 760})
        page.evaluate("(id) => { window.FluxOS.launch(id); }", "writer")
        page.wait_for_selector(".dlg-overlay .dlg-btn[data-value='always']")
        page.wait_for_timeout(300)
        page.screenshot(path=str(OUT / lang / "permission.png"), clip=pad_clip(page.locator(".dlg").bounding_box(), 28))
        ctx.close()
        print("wrote", lang)
    b.close()
httpd.shutdown()
