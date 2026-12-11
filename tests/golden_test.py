"""Golden test: WebGL mesh renderer (host/gl.js) vs software rasterizer.

Both draw the same egui passes of the spike app. Run:
  cargo run -p fluxos-egui-spike --example golden -- build/testsite/golden
  python3 tests/golden_test.py
"""
import base64
import http.server
import json
import pathlib
import socketserver
import sys
import threading

from playwright.sync_api import sync_playwright

ROOT = pathlib.Path(__file__).resolve().parent.parent
SITE = ROOT / "build" / "testsite"
PORT = 8766

# Thresholds, per pixel max channel difference.
MEAN_MAX = 1.0       # average difference over the whole image
OVER32_MAX = 0.001   # share of clearly wrong pixels (> 32 levels)


def main():
    (SITE / "golden" / "golden.html").write_text((ROOT / "tests" / "golden.html").read_text())
    handler = lambda *a, **k: http.server.SimpleHTTPRequestHandler(*a, directory=str(SITE), **k)
    socketserver.TCPServer.allow_reuse_address = True
    httpd = socketserver.TCPServer(("127.0.0.1", PORT), handler)
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    entries = json.loads((SITE / "golden" / "golden.json").read_text())
    failed = False
    with sync_playwright() as p:
        browser = p.chromium.launch(executable_path="/usr/bin/google-chrome", args=["--no-sandbox"])
        page = browser.new_page()
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.goto(f"http://127.0.0.1:{PORT}/golden/golden.html")
        for e in entries:
            r = page.evaluate("(e) => window.compare(e)", e)
            ok = r["mean"] <= MEAN_MAX and r["over32"] <= OVER32_MAX
            failed |= not ok
            print(f"  {'OK  ' if ok else 'FAIL'} {r['ppp']}× {r['W']}×{r['H']}: mean {r['mean']:.3f}, "
                  f"max {r['max']}, >8: {r['over8']*100:.3f}%, >32: {r['over32']*100:.4f}%")
            png = base64.b64decode(r["diffPng"].split(",", 1)[1])
            (ROOT / "build" / f"golden-diff-{r['ppp']}x.png").write_bytes(png)
        if errors:
            print("  FAIL page errors:", errors)
            failed = True
        browser.close()
    httpd.shutdown()
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
