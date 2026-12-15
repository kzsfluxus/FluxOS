# FluxOS

<img src="host/logo.svg" alt="FluxOS logó" width="64">

Hordozható mini-oprendszer pendrive-ra. Egy `index.html` és egy `apps/`
mappa: minden bemásolt app egy Rustból fordított `.wasm` fájl, saját
ablakkal és saját adatmappával. A böngésző a futtatókörnyezet, telepíteni
semmit nem kell.

Appok: **Jegyzet** (szövegszerkesztő), **Naptár** (emlékeztetők bezárt Naptárral is), **Fotó** (képszerkesztő), **Számológép**, **Fájlkezelő** (letöltés a gépre, megnyitás a böngészőben, a gép Letöltések mappája csak olvasásra, titkosított széf), **Táblázat** (.xlsx, .ods, .csv, exportálás PDF-be), **Dokumentum** (.docx, .odt, exportálás PDF-be), **Keresés** (fájlnevek és a dokumentumok szövege, ékezetfüggetlenül), **Teendők** (listák, határidők, emlékeztetők, exportálás .md-be), **Archívumkezelő** (zip-fájlok böngészése és biztonságos kibontása; a Fájlkezelőben „Tömörítés zip-be”), **Zenelejátszó** (zenetár a Dokumentumok/Zene mappából, címkék és borító, lejátszási sor, keverés, ismétlés, médiabillentyűk, háttérben is szól), **E-könyv-olvasó** (EPUB 2/3 DRM nélkül, könyvespolc a Dokumentumok/Könyvek mappából, tartalomjegyzék, könyvjelzők, betűméret, sorköz, világos/szépia/sötét háttér), **Jelszókezelő** (a titkosított széfben, mappák, keresés, jelszógenerátor, erősségjelzés, a másolt jelszó 30 s után törlődik, CSV import és export), **Hírolvasó** (RSS- és Atom-hírcsatornák, elég a webhely címe; mappák, olvasatlanok, csillagozás, OPML import és export, 30 napos megőrzés; a képek hírforrásonként kapcsolhatók be; az eredeti cikk új böngészőlapon; webhelyenkénti engedéllyel, opcionális saját továbbítóval), **Beállítások** (nyelv: magyar, angol, német, francia; felület mérete; értesítések; a széf automatikus zárása; biztonsági mentés zip-be és visszaállítás; az internetet használó appok webhelyei és egy saját továbbító; névjegy).
Az architektúrát és az ABI-t az [ARCHITECTURE.md](ARCHITECTURE.md) írja le.

Felhasználói kézikönyv négy nyelven a `handbook/` mappában: magyar, angol, német és francia PDF.

## Fordítás

```bash
rustup target add wasm32-unknown-unknown
./build.sh                       # → dist/FluxOS
./build.sh /media/$USER/USB/FluxOS   # egyenesen a pendrive-ra
```

Opcionális: ha a `wasm-opt` (binaryen) telepítve van, a szkript automatikusan
kisebbre optimalizálja az appokat.

Az appok WebAssembly SIMD-del fordulnak (`.cargo/config.toml`), ezért legalább
Chrome/Edge 91, Firefox 89 vagy Safari 16.4 kell hozzájuk.

## Használat

1. Nyisd meg a `FluxOS/index.html`-t Chrome-ban, Edge-ben, Chromiumban vagy más
   Chromium-alapú böngészőben (a Brave-ben a mappaelérés csak kapcsolóval kapcsolható be).
2. „Mappa megnyitása” → válaszd ki a `FluxOS` mappát → engedélyezd az írást.
3. Dupla kattintás egy ikonra.

Legközelebb elég a „Folytatás” gomb. Firefoxban és Safariban az appok
csak olvasható módban futnak (a változások nem mentődnek). Ubuntun a snap-es
Chromium alapból nem látja a pendrive-okat: `sudo snap connect chromium:removable-media`.

## Saját app

```bash
cargo new --lib apps/hello
```

`apps/hello/Cargo.toml`:
```toml
[lib]
crate-type = ["cdylib", "rlib"]

[dependencies]
fluxos-sdk = { path = "../../sdk" }
```

`apps/hello/src/lib.rs`:
```rust
use fluxos_sdk::prelude::*;

struct Hello { clicks: u32 }

impl App for Hello {
    fn new(_ctx: &mut Ctx) -> Self { Hello { clicks: 0 } }
    fn frame(&mut self, ctx: &mut Ctx) {
        ctx.canvas.clear(theme::BG);
        if ui::button(ctx, Rect::new(20, 20, 140, 32), "Kattints") {
            self.clicks += 1;
        }
        let msg = format!("{} kattintás", self.clicks);
        ctx.canvas.text(20, 70, &msg, theme::FONT_LARGE, theme::FG);
    }
}

fluxos_sdk::app!(Hello);
```

Ezután: `manifest.json` az app mappájába (minta: `apps/editor/manifest.json`),
az app hozzáadása a gyökér `Cargo.toml` `members` listájához és a
`build.sh` `APPS` tömbjéhez.

## Tesztek

```bash
cargo test                                   # SDK + appok logikája, natívan
cargo run -p fluxos-calendar --example shot -- build   # képernyőkép wasm nélkül (minden appnak van shot példája)
FLUXOS_LANG=de cargo run -p fluxos-calendar --example shot -- build/de   # ugyanez németül (en, de, fr)
python3 tests/host_test.py                   # böngészős host, Playwright + Chrome
python3 tests/golden_test.py                 # WebGL vs szoftveres renderelés (lásd SPIKE.md)
cargo test -p fluxos-sheet --test libreoffice -- --ignored   # a Táblázat .xlsx-ét a LibreOffice is így számolja-e
cargo run --release -p fluxos-sheet --example bench         # 100 000 cellás munkafüzet: betöltés, mentés, rendezés ideje
cargo test -p fluxos-writer --test libreoffice -- --ignored  # a Dokumentum .docx-ét a LibreOffice is így olvassa-e
cargo run --release -p fluxos-writer --example bench        # 160+ oldalas dokumentum: betöltés, tördelés, gépelés ideje
```

Minden app saját Workerben fut (ARCHITECTURE.md, D10). Hibakereséshez:
`index.html?worker=off` a főszálon futtatja az appokat (a tartalék út),
`?hang=1500` pedig 1,5 másodpercre állítja a lefagyásfigyelőt (alapból 5 s).

A `host_test.py` C-ből fordított mini-appokkal (`tests/*_probe.c`)
ellenőrzi az ABI-t, így Rust wasm-célplatform nélkül is fut:

```bash
mkdir -p build/testsite/assets && cp host/* build/testsite/
clang --target=wasm32 -O2 -nostdlib -Wl,--no-entry -Wl,--export-dynamic \
  -Wl,--allow-undefined -o build/testsite/assets/probe.wasm tests/abi_probe.c
clang --target=wasm32 -O2 -nostdlib -Wl,--no-entry -Wl,--export-dynamic \
  -Wl,--allow-undefined -o build/testsite/assets/mesh.wasm tests/mesh_probe.c
clang --target=wasm32 -O2 -nostdlib -Wl,--no-entry -Wl,--export-dynamic \
  -Wl,--allow-undefined -o build/testsite/assets/v2.wasm tests/v2_probe.c
clang --target=wasm32 -O2 -nostdlib -Wl,--no-entry -Wl,--export-dynamic \
  -Wl,--allow-undefined -o build/testsite/assets/hang.wasm tests/hang_probe.c
cargo run -p fluxos-egui-spike --example golden -- build/testsite/golden
```

## Felépítés

```
host/          böngészős host (index.html, host.js, worker.js, gl.js, dialogs.js, i18n.js, host.css, logo.svg)
assets/system/ a meghajtó system/ mappája (közös fontok és fonts.conf)
sdk/           Rust SDK: ABI-kötések (v1 és v2), canvas, font, input, ui, fs, files, time
sdk-egui/      egui-integráció: ABI v2, WebGL-es mesh mód, szoftveres tartalék, rendszerfontok, fordítás (i18n), nagyítás
apps/          editor, calendar, photo, calculator, files, sheet, writer, settings, search, todo, archive, music, books, passwords, news, egui-spike (mind egui SDK, ABI v2);
               fordításaik: apps/<id>/lang/{en,de,fr}.txt
office/        közös office-réteg: ZIP (olvasás, írás, régi kódlapok, biztonságos útvonalak), XML, szövegkódolás, szövegkinyerés kereséshez (.xlsx, .ods, .docx, .odt)
media/         közös képréteg: PNG/JPEG kódolás és dekódolás, EXIF-tájolás (Fotó, Dokumentum)
pdf/           közös PDF-író: oldalak, beágyazott (részhalmaz) fontok, vonalak, képek (Dokumentum, Táblázat)
richtext/      közös szövegmegjelenítés: (X)HTML blokkokká, toleráns HTML-olvasó, tördelés oldalakra vagy egy hosszú oldalra (E-könyv-olvasó, Hírolvasó)
tests/         host end-to-end teszt + C ABI-szonda
sample-files/  mintadokumentumok a files/ mappába (első indításhoz)
handbook/      felhasználói kézikönyv (PDF, 4 nyelv); forrása: handbook/source/ (make_handbook.py, content_<nyelv>.py, host_shots.py)
```

A beágyazott betűkészlet a DejaVu Sans Mono (licenc: `sdk/assets/DejaVu-LICENSE.txt`).
