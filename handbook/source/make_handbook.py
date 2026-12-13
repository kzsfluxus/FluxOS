"""FluxOS handbook (PDF) in every language, with reportlab.

The text of each language is in content_<lang>.py as a list of blocks; this file
only lays them out. All languages must have the same blocks in the same order
(checked before building), so a change is made in all four files.

Usage (from the project root):
    python3 handbook/source/make_handbook.py            # all languages
    python3 handbook/source/make_handbook.py en de      # some of them
Screenshots: the app shots come from build/<lang>/ (each app's `shot` example,
run with FLUXOS_LANG=<lang>), the host shots from img/<lang>/ (host_shots.py).
"""
import importlib, io, pathlib, sys
from reportlab.pdfgen import canvas

from PIL import Image as PILImage
from reportlab.lib import colors
from reportlab.lib.enums import TA_CENTER
from reportlab.lib.fonts import addMapping
from reportlab.lib.pagesizes import A4
from reportlab.lib.styles import ParagraphStyle
from reportlab.lib.units import cm
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
from reportlab.platypus import (BaseDocTemplate, CondPageBreak, Frame, Image, KeepTogether, PageBreak, PageTemplate,
                                Paragraph, Spacer, Table, TableStyle)
from reportlab.platypus.doctemplate import NextPageTemplate
from reportlab.platypus.tableofcontents import TableOfContents

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parents[1]
LANGS = ["hu", "en", "de", "fr"]

LIB = "/usr/share/fonts/truetype/liberation/"
for name, file in [("Sans", "LiberationSans-Regular.ttf"), ("Sans-Bold", "LiberationSans-Bold.ttf"),
                   ("Sans-Italic", "LiberationSans-Italic.ttf"), ("Sans-BoldItalic", "LiberationSans-BoldItalic.ttf"),
                   ("Mono", "LiberationMono-Regular.ttf")]:
    pdfmetrics.registerFont(TTFont(name, LIB + file))
pdfmetrics.registerFont(TTFont("Sym", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"))
addMapping("Sans", 0, 0, "Sans")
addMapping("Sans", 1, 0, "Sans-Bold")
addMapping("Sans", 0, 1, "Sans-Italic")
addMapping("Sans", 1, 1, "Sans-BoldItalic")

ACCENT = colors.HexColor("#2f6f9a")
INK = colors.HexColor("#1e1e1e")
MUTED = colors.HexColor("#5a6270")

body = ParagraphStyle("body", fontName="Sans", fontSize=10.5, leading=14.5, textColor=INK, spaceAfter=6)
small = ParagraphStyle("small", parent=body, fontSize=9, leading=12, textColor=MUTED)
caption = ParagraphStyle("caption", parent=small, alignment=TA_CENTER, spaceBefore=3, spaceAfter=12)
h1 = ParagraphStyle("h1", fontName="Sans-Bold", fontSize=20, leading=24, textColor=ACCENT, spaceBefore=4, spaceAfter=10)
h1.keepWithNext = 1
h1toc = ParagraphStyle("h1toc", parent=h1)  # the contents page's own title: not listed in the contents
h2 = ParagraphStyle("h2", fontName="Sans-Bold", fontSize=13.5, leading=17, textColor=INK, spaceBefore=12, spaceAfter=5,
                    keepWithNext=1)
h3 = ParagraphStyle("h3", parent=body, fontName="Sans-Bold", spaceBefore=6, keepWithNext=1)
question = ParagraphStyle("q", parent=body, fontName="Sans-Bold", spaceAfter=2)
bullet = ParagraphStyle("bullet", parent=body, leftIndent=14, bulletIndent=3, spaceAfter=3)
cell = ParagraphStyle("cell", parent=body, fontSize=9.5, leading=12.5, spaceAfter=0)
cellb = ParagraphStyle("cellb", parent=cell, fontName="Sans-Bold")
note = ParagraphStyle("note", parent=body, fontSize=9.5, leading=13, backColor=colors.HexColor("#eef4f9"),
                      borderColor=colors.HexColor("#c7dbea"), borderWidth=0.6, borderPadding=6, spaceBefore=6, spaceAfter=12)
toc1 = ParagraphStyle("toc1", fontName="Sans", fontSize=11, leading=17, leftIndent=0)
toc2 = ParagraphStyle("toc2", fontName="Sans", fontSize=10, leading=14, leftIndent=16, textColor=MUTED)

SYMBOLS = "▾◀▶↑"


def sym(t):
    """Characters Liberation Sans lacks, in DejaVu Sans."""
    for ch in SYMBOLS:
        t = t.replace(ch, f"<font face='Sym'>{ch}</font>")
    return t


def P(t, s=body):
    return Paragraph(sym(t), s)


class Doc(BaseDocTemplate):
    def __init__(self, path, meta):
        super().__init__(str(path), pagesize=A4, leftMargin=2.2 * cm, rightMargin=2.2 * cm, topMargin=2 * cm,
                         bottomMargin=2 * cm, title=meta["title"], author="FluxOS", subject=meta["subtitle"],
                         lang=meta["lang"])
        self.meta = meta
        frame = Frame(self.leftMargin, self.bottomMargin, self.width, self.height, id="f")
        self.addPageTemplates([PageTemplate("cover", frames=[frame]),
                               PageTemplate("normal", frames=[frame], onPage=self.footer)])

    def footer(self, c, doc):
        c.saveState()
        c.setFont("Sans", 8.5)
        c.setFillColor(MUTED)
        c.drawString(self.leftMargin, 1.2 * cm, self.meta["footer"])
        c.drawRightString(A4[0] - self.rightMargin, 1.2 * cm, str(doc.page))
        c.setStrokeColor(colors.HexColor("#d5d9df"))
        c.line(self.leftMargin, 1.55 * cm, A4[0] - self.rightMargin, 1.55 * cm)
        c.restoreState()

    def afterFlowable(self, f):
        if isinstance(f, Paragraph) and f.style.name in ("h1", "h2"):
            level = 0 if f.style.name == "h1" else 1
            text = f.getPlainText()
            key = f"h{id(f)}"
            self.canv.bookmarkPage(key)
            self.canv.addOutlineEntry(text, key, level=level, closed=level > 0)
            self.notify("TOCEntry", (level, text, self.page, key))


class Builder:
    def __init__(self, lang, meta):
        self.lang = lang
        self.meta = meta
        self.figure = 0

    def path(self, ref):
        """app:<file> is an app shot in build/<lang>/, host:<file> a host shot in img/<lang>/."""
        kind, name = ref.split(":", 1)
        return str(ROOT / "build" / self.lang / name) if kind == "app" else str(HERE / "img" / self.lang / name)

    def caption(self, text):
        self.figure += 1
        return P(self.meta["figure"].format(n=self.figure, text=text), caption)

    def shot(self, ref, text, width=16.6, max_h=10.5):
        path = self.path(ref)
        w, h = PILImage.open(path).size
        dw = width * cm
        dh = dw * h / w
        if dh > max_h * cm:
            dh = max_h * cm
            dw = dh * w / h
        img = Image(path, width=dw, height=dh)
        img.hAlign = "CENTER"
        frame = Table([[img]], style=[("BOX", (0, 0), (-1, -1), 0.6, colors.HexColor("#9aa3ae")),
                                      ("LEFTPADDING", (0, 0), (-1, -1), 0), ("RIGHTPADDING", (0, 0), (-1, -1), 0),
                                      ("TOPPADDING", (0, 0), (-1, -1), 0), ("BOTTOMPADDING", (0, 0), (-1, -1), 0)])
        return [KeepTogether([frame, self.caption(text)])]

    def pair(self, refs, text):
        imgs = []
        for ref in refs:
            path = self.path(ref)
            w, h = PILImage.open(path).size
            imgs.append(Image(path, width=5.2 * cm, height=5.2 * cm * h / w))
        return [KeepTogether([Table([imgs], colWidths=[6 * cm] * len(imgs)), self.caption(text)])]

    @staticmethod
    def keys(rows, widths=(4.6, 12)):
        t = Table([[P(a, cellb), P(b, cell)] for a, b in rows], colWidths=[w * cm for w in widths])
        t.setStyle(TableStyle([("VALIGN", (0, 0), (-1, -1), "TOP"),
                               ("LINEBELOW", (0, 0), (-1, -2), 0.4, colors.HexColor("#d5d9df")),
                               ("BACKGROUND", (0, 0), (0, -1), colors.HexColor("#f3f5f8")),
                               ("TOPPADDING", (0, 0), (-1, -1), 4), ("BOTTOMPADDING", (0, 0), (-1, -1), 4)]))
        # Short tables stay on one page; long ones may break between rows.
        return [KeepTogether([t]) if len(rows) <= 6 else t, Spacer(1, 10)]

    def cover(self):
        m = self.meta
        return [Spacer(1, 5 * cm), Image(str(HERE / "img" / "logo.png"), width=3 * cm, height=3 * cm), Spacer(1, 0.8 * cm),
                P("FluxOS", ParagraphStyle("t", fontName="Sans-Bold", fontSize=40, leading=46, alignment=TA_CENTER, textColor=INK)),
                P(m["subtitle"], ParagraphStyle("st", fontName="Sans", fontSize=18, leading=24, alignment=TA_CENTER, textColor=ACCENT)),
                Spacer(1, 0.5 * cm),
                P(m["tagline"], ParagraphStyle("st2", parent=body, alignment=TA_CENTER, textColor=MUTED, fontSize=11.5)),
                Spacer(1, 7 * cm),
                P(m["status"], ParagraphStyle("d", parent=small, alignment=TA_CENTER)),
                NextPageTemplate("normal"), PageBreak()]

    def toc(self):
        t = TableOfContents()
        t.levelStyles = [toc1, toc2]
        t.dotsMinLevel = 0
        return [P(self.meta["contents"], h1toc), t, PageBreak()]

    def block(self, b):
        kind, *a = b
        if kind == "cover":
            return self.cover()
        if kind == "toc":
            return self.toc()
        if kind in ("h1", "h2", "h3", "p", "note"):
            return [P(a[0], {"h1": h1, "h2": h2, "h3": h3, "p": body, "note": note}[kind])]
        if kind == "bullets":
            return [Paragraph(sym(i), bullet, bulletText="•") for i in a[0]]
        if kind == "keys":
            return self.keys(*a)
        if kind == "shot":
            return self.shot(a[0], a[1], **(a[2] if len(a) > 2 else {}))
        if kind == "pair":
            return self.pair(a[0], a[1])
        if kind == "app":
            what = P(a[1])
            what.keepWithNext = 1
            return [CondPageBreak(9 * cm), P(a[0], h2), what]
        if kind == "qa":
            return [KeepTogether([P(q, question), P(ans)]) for q, ans in a[0]]
        if kind == "pb":
            return [PageBreak()]
        if kind == "cpb":
            return [CondPageBreak(a[0] * cm)]
        if kind == "space":
            return [Spacer(1, a[0])]
        raise ValueError(kind)


def shape(doc):
    """What must match between languages: block kinds, list lengths, pictures."""
    out = []
    for kind, *a in doc:
        if kind in ("bullets", "keys", "qa"):
            out.append((kind, len(a[0])))
        elif kind in ("shot", "pair"):
            out.append((kind, a[0], a[2] if len(a) > 2 else None))
        elif kind in ("cpb", "space"):
            out.append((kind, a[0]))
        else:
            out.append((kind,))
    return out


def load(lang):
    return importlib.import_module(f"content_{lang}")


def main(langs):
    sys.path.insert(0, str(HERE))
    ref = shape(load("hu").DOC)
    for lang in LANGS:
        got = shape(load(lang).DOC)
        if got != ref:
            bad = next(i for i, (x, y) in enumerate(zip(ref + [None] * 9, got + [None] * 9)) if x != y)
            sys.exit(f"content_{lang}.py differs from content_hu.py at block {bad}: {got[bad] if bad < len(got) else None} != {ref[bad] if bad < len(ref) else None}")
    for lang in langs:
        c = load(lang)
        b = Builder(lang, c.META)
        flow = []
        for i, blk in enumerate(c.DOC):
            got = b.block(blk)
            nxt = c.DOC[i + 1] if i + 1 < len(c.DOC) else None
            if blk[0] == "app" and nxt and nxt[0] == "shot":
                # Room for the heading, its line and the whole first picture, so the heading is never left alone.
                c0 = canvas.Canvas(io.BytesIO())
                need = sum(f.wrapOn(c0, 17 * cm, 30 * cm)[1] + f.getSpaceBefore() + f.getSpaceAfter()
                           for f in b.block(nxt)[0]._content)
                got[0] = CondPageBreak(need + 3.2 * cm)
            flow += got
        out = ROOT / "handbook" / c.META["file"]
        Doc(out, c.META).multiBuild(flow)
        print("wrote", out.relative_to(ROOT))


if __name__ == "__main__":
    main(sys.argv[1:] or LANGS)
