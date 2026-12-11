"""Builds the office test fixtures (run from the repo root):
    python3 office/tests/fixtures/make_fixtures.py
sample.xlsx comes from openpyxl, sample.ods from LibreOffice converting it."""
import pathlib, subprocess, datetime
from openpyxl import Workbook
from openpyxl.styles import Font, Alignment, PatternFill

here = pathlib.Path(__file__).parent
wb = Workbook()
ws = wb.active
ws.title = "Kiadások"
ws["A1"] = "Tétel"; ws["B1"] = "Összeg"; ws["C1"] = "Dátum"
for c in ("A1", "B1", "C1"):
    ws[c].font = Font(bold=True)
rows = [("Könyvek", 12500.5, datetime.date(2026, 12, 1)), ("Papír", 3200, datetime.date(2026, 12, 3)), ("Toner", 18990, datetime.date(2026, 12, 9))]
for i, (a, b, c) in enumerate(rows, start=2):
    ws[f"A{i}"] = a; ws[f"B{i}"] = b; ws[f"C{i}"] = c
    ws[f"C{i}"].number_format = "yyyy-mm-dd"
ws["A5"] = "Összesen"; ws["A5"].font = Font(italic=True)
ws["B5"] = "=SUM(B2:B4)"
ws["B6"] = '=IF(B5>30000,"sok","kevés")'
ws["B7"] = "=B5/0"
ws["B2"].number_format = "#,##0.00"
ws["B5"].alignment = Alignment(horizontal="right")
ws["A1"].fill = PatternFill("solid", fgColor="FFDDEEFF")
ws.column_dimensions["A"].width = 18
ws2 = wb.create_sheet("Munka2")
ws2["A1"] = "=Kiadások!B5*2"
ws2["A2"] = True
wb.save(here / "sample.xlsx")
subprocess.run(["soffice", "--headless", "--convert-to", "ods", "--outdir", str(here), str(here / "sample.xlsx")],
               check=True, capture_output=True, timeout=120)
print("ok", sorted(p.name for p in here.iterdir()))

# rich.ods: what the Táblázat does not keep (merged cells, a comment) plus
# percent, currency, multi-line text and identical neighbouring values.
from openpyxl.comments import Comment
wb = Workbook()
ws = wb.active
ws.title = "Összetett"
ws["A1"] = "Egyesített fejléc"; ws.merge_cells("A1:C1")
ws["A2"] = 0.125; ws["A2"].number_format = "0.0%"
ws["B2"] = 12500; ws["B2"].number_format = '#,##0 "Ft"'
ws["C2"] = "első sor\nmásodik sor"
for c in "ABCD":
    ws[f"{c}3"] = 7
ws["A4"] = "megjegyzéssel"; ws["A4"].comment = Comment("Ez egy megjegyzés", "Zsolt")
ws["B4"] = "=SUM(A3:D3)"
wb.save(here / "rich.xlsx")
subprocess.run(["soffice", "--headless", "--convert-to", "ods", "--outdir", str(here), str(here / "rich.xlsx")],
               check=True, capture_output=True, timeout=120)
(here / "rich.xlsx").unlink()
print("ok rich.ods")

# sample.docx (python-docx): styles, lists, character formats, a table, a header.
import docx
from docx.shared import Pt, RGBColor
from docx.enum.text import WD_ALIGN_PARAGRAPH
d = docx.Document()
d.add_heading("Könyvtári beszámoló", 0)
d.add_heading("Összefoglaló", 1)
p = d.add_paragraph("Szöveg ")
p.add_run("félkövér").bold = True
p.add_run(" és ")
p.add_run("dőlt").italic = True
p.add_run(", valamint ")
r = p.add_run("piros"); r.font.color.rgb = RGBColor(0xC0, 0, 0); r.font.size = Pt(14)
p.add_run(" részekkel.")
d.add_paragraph("Kölcsönzés", style="List Bullet")
d.add_paragraph("Beiratkozás", style="List Bullet")
d.add_paragraph("Első lépés", style="List Number")
d.add_paragraph("Második lépés", style="List Number")
h = d.add_heading("Középre zárt alcím", 2); h.alignment = WD_ALIGN_PARAGRAPH.CENTER
t = d.add_table(rows=2, cols=2)
t.cell(0, 0).text = "Fiók"; t.cell(0, 1).text = "Látogatók"
t.cell(1, 0).text = "Diósd"; t.cell(1, 1).text = "1204"
d.sections[0].header.paragraphs[0].text = "FluxOS — fejléc"
# A small picture (a blue square with a white stripe), 3 × 2 cm.
import struct, zlib
def png_bytes(w, h):
    rows = b"".join(b"\0" + b"".join((b"\xff\xff\xff\xff" if h // 3 <= y < h // 3 + 4 else b"\x5f\xa8\xd3\xff") for _ in range(w)) for y in range(h))
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xffffffff)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")
import io
from docx.shared import Cm
pic = d.add_paragraph("Kép: ")
pic.add_run().add_picture(io.BytesIO(png_bytes(60, 40)), width=Cm(3), height=Cm(2))
d.add_paragraph("Vége.")
d.save(here / "sample.docx")
print("ok sample.docx")
# sample.odt: LibreOffice's conversion of sample.docx (adds a list, a table and the picture in ODF form).
subprocess.run(["soffice", "--headless", "--convert-to", "odt", "--outdir", str(here), str(here / "sample.docx")],
               check=True, capture_output=True, timeout=120)
print("ok sample.odt")
