# FluxOS

<img src="host/logo.svg" alt="FluxOS logó" width="64">

**[Magyar](#magyar) · [English](#english) · [Deutsch](#deutsch) · [Français](#francais)**

<a id="magyar"></a>

## Magyar

Hordozható mini-oprendszer pendrive-ra. Egy `index.html` és egy `apps/`
mappa: minden bemásolt app egy Rustból fordított `.wasm` fájl, saját
ablakkal és saját adatmappával. A böngésző a futtatókörnyezet, telepíteni
semmit nem kell.

Appok: **Jegyzet** (szövegszerkesztő), **Naptár** (emlékeztetők bezárt Naptárral is), **Fotó** (képszerkesztő), **Számológép**, **Fájlkezelő** (letöltés a gépre, megnyitás a böngészőben, a gép Letöltések mappája csak olvasásra, titkosított széf), **Táblázat** (.xlsx, .ods, .csv, exportálás PDF-be), **Dokumentum** (.docx, .odt, exportálás PDF-be), **Keresés** (fájlnevek és a dokumentumok szövege, ékezetfüggetlenül), **Teendők** (listák, határidők, emlékeztetők, exportálás .md-be), **Archívumkezelő** (zip-fájlok böngészése és biztonságos kibontása; a Fájlkezelőben „Tömörítés zip-be”), **Zenelejátszó** (zenetár a Dokumentumok/Zene mappából, címkék és borító, lejátszási sor, keverés, ismétlés, médiabillentyűk, háttérben is szól), **E-könyv-olvasó** (EPUB 2/3 DRM nélkül, könyvespolc a Dokumentumok/Könyvek mappából, tartalomjegyzék, könyvjelzők, betűméret, sorköz, világos/szépia/sötét háttér), **Jelszókezelő** (a titkosított széfben, mappák, keresés, jelszógenerátor, erősségjelzés, a másolt jelszó 30 s után törlődik, CSV import és export), **Hírolvasó** (RSS- és Atom-hírcsatornák, elég a webhely címe; mappák, olvasatlanok, csillagozás, OPML import és export, 30 napos megőrzés; a képek hírforrásonként kapcsolhatók be; az eredeti cikk új böngészőlapon; webhelyenkénti engedéllyel, opcionális saját továbbítóval), **Beállítások** (nyelv: magyar, angol, német, francia; felület mérete; értesítések; a széf automatikus zárása; biztonsági mentés zip-be és visszaállítás; az internetet használó appok webhelyei és egy saját továbbító; névjegy).
Az asztal csoportokba rendezve mutatja az appokat: Iroda, Szervezés, Fájlok, Olvasás és média, Rendszer.
Az architektúrát és az ABI-t az [ARCHITECTURE.md](ARCHITECTURE.md) írja le.

Felhasználói kézikönyv négy nyelven a `handbook/` mappában: magyar, angol, német és francia PDF.

### Fordítás

```bash
rustup target add wasm32-unknown-unknown
./build.sh                       # → dist/FluxOS
./build.sh /media/$USER/USB/FluxOS   # egyenesen a pendrive-ra
```

Opcionális: ha a `wasm-opt` (binaryen) telepítve van, a szkript automatikusan
kisebbre optimalizálja az appokat.

Az appok WebAssembly SIMD-del fordulnak (`.cargo/config.toml`), ezért legalább
Chrome/Edge 91, Firefox 89 vagy Safari 16.4 kell hozzájuk.

### Használat

1. Nyisd meg a `FluxOS/index.html`-t Chrome-ban, Edge-ben, Chromiumban vagy más
   Chromium-alapú böngészőben (a Brave-ben a mappaelérés csak kapcsolóval kapcsolható be).
2. „Mappa megnyitása” → válaszd ki a `FluxOS` mappát → engedélyezd az írást.
3. Dupla kattintás egy ikonra.

Legközelebb elég a „Folytatás” gomb. Firefoxban és Safariban az appok
csak olvasható módban futnak (a változások nem mentődnek). Ubuntun a snap-es
Chromium alapból nem látja a pendrive-okat: `sudo snap connect chromium:removable-media`.

### Saját app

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

Ezután: `manifest.json` az app mappájába (minta: `apps/editor/manifest.json`;
az opcionális `category` mezője adja meg, melyik asztali csoportba kerül),
az app hozzáadása a gyökér `Cargo.toml` `members` listájához és a
`build.sh` `APPS` tömbjéhez.

### Tesztek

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

### Felépítés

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

---

<a id="english"></a>

## English

A portable mini operating system for a USB stick. An `index.html` and an `apps/`
folder: every app copied in is a `.wasm` file compiled from Rust, with its own
window and its own data folder. The browser is the runtime; nothing needs to be
installed.

Apps: **Notes** (text editor), **Calendar** (reminders even with the Calendar closed), **Photo** (image editor), **Calculator**, **Files** (download to the computer, open in the browser, the computer's Downloads folder read-only, encrypted vault), **Spreadsheet** (.xlsx, .ods, .csv, export to PDF), **Document** (.docx, .odt, export to PDF), **Search** (file names and the text of documents, accent-insensitive), **To-do** (lists, due dates, reminders, export to .md), **Archives** (browsing zip files and extracting them safely; “Compress to zip” in Files), **Music** (music library from the Documents/Zene folder, tags and cover art, play queue, shuffle, repeat, media keys, keeps playing in the background), **Books** (EPUB 2/3 without DRM, bookshelf from the Documents/Könyvek folder, table of contents, bookmarks, font size, line spacing, light/sepia/dark background), **Passwords** (in the encrypted vault, folders, search, password generator, strength meter, a copied password is wiped after 30 s, CSV import and export), **News** (RSS and Atom feeds, the website's address is enough; folders, unread articles, stars, OPML import and export, kept for 30 days; pictures can be turned on per source; the original article in a new browser tab; with permission per website and an optional proxy of your own), **Settings** (language: Hungarian, English, German, French; interface size; notifications; automatic locking of the vault; backup to zip and restore; the websites of apps that use the internet, and a proxy of your own; about).
The desktop shows the apps in groups: Office, Organising, Files, Reading and media, System.
The architecture and the ABI are described in [ARCHITECTURE.md](ARCHITECTURE.md) (in Hungarian).

User manual in four languages in the `handbook/` folder: Hungarian, English, German and French PDF.

### Building

```bash
rustup target add wasm32-unknown-unknown
./build.sh                       # → dist/FluxOS
./build.sh /media/$USER/USB/FluxOS   # straight onto the USB stick
```

Optional: if `wasm-opt` (binaryen) is installed, the script optimises the apps
for size automatically.

The apps are compiled with WebAssembly SIMD (`.cargo/config.toml`), so they need
at least Chrome/Edge 91, Firefox 89 or Safari 16.4.

### Usage

1. Open `FluxOS/index.html` in Chrome, Edge, Chromium or another Chromium-based
   browser (in Brave, folder access has to be turned on with a switch first).
2. “Open folder” → choose the `FluxOS` folder → allow editing.
3. Double-click an icon.

Next time the “Continue” button is enough. In Firefox and Safari the apps run
read-only (changes are not saved). On Ubuntu the snap version of Chromium does
not see USB sticks by default: `sudo snap connect chromium:removable-media`.

### Your own app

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
        if ui::button(ctx, Rect::new(20, 20, 140, 32), "Click me") {
            self.clicks += 1;
        }
        let msg = format!("{} clicks", self.clicks);
        ctx.canvas.text(20, 70, &msg, theme::FONT_LARGE, theme::FG);
    }
}

fluxos_sdk::app!(Hello);
```

Then: a `manifest.json` in the app's folder (example: `apps/editor/manifest.json`;
its optional `category` puts the app in a desktop group), and the app added to
the `members` list of the root `Cargo.toml` and to the `APPS` array of `build.sh`.

### Tests

```bash
cargo test                                   # SDK + app logic, natively
cargo run -p fluxos-calendar --example shot -- build   # screenshot without wasm (every app has a shot example)
FLUXOS_LANG=de cargo run -p fluxos-calendar --example shot -- build/de   # the same in German (en, de, fr)
python3 tests/host_test.py                   # the browser host, Playwright + Chrome
python3 tests/golden_test.py                 # WebGL vs software rendering (see SPIKE.md)
cargo test -p fluxos-sheet --test libreoffice -- --ignored   # does LibreOffice calculate Spreadsheet's .xlsx the same way
cargo run --release -p fluxos-sheet --example bench         # 100,000-cell workbook: load, save, sort times
cargo test -p fluxos-writer --test libreoffice -- --ignored  # does LibreOffice read Document's .docx the same way
cargo run --release -p fluxos-writer --example bench        # 160+ page document: load, layout, typing times
```

Every app runs in its own Worker (ARCHITECTURE.md, D10). For debugging:
`index.html?worker=off` runs the apps on the main thread (the fallback path),
and `?hang=1500` sets the hang watchdog to 1.5 seconds (5 s by default).

`host_test.py` checks the ABI with mini-apps compiled from C (`tests/*_probe.c`),
so it runs without the Rust wasm target:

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

### Layout

```
host/          the browser host (index.html, host.js, worker.js, gl.js, dialogs.js, i18n.js, host.css, logo.svg)
assets/system/ the drive's system/ folder (shared fonts and fonts.conf)
sdk/           Rust SDK: ABI bindings (v1 and v2), canvas, font, input, ui, fs, files, time
sdk-egui/      egui integration: ABI v2, WebGL mesh mode, software fallback, system fonts, translation (i18n), zoom
apps/          editor, calendar, photo, calculator, files, sheet, writer, settings, search, todo, archive, music, books, passwords, news, egui-spike (all egui SDK, ABI v2);
               their translations: apps/<id>/lang/{en,de,fr}.txt
office/        shared office layer: ZIP (reading, writing, old code pages, safe paths), XML, text encodings, text extraction for search (.xlsx, .ods, .docx, .odt)
media/         shared picture layer: PNG/JPEG encoding and decoding, EXIF orientation (Photo, Document)
pdf/           shared PDF writer: pages, embedded (subset) fonts, lines, pictures (Document, Spreadsheet)
richtext/      shared rich text: (X)HTML into blocks, lenient HTML reader, layout on pages or one long page (Books, News)
tests/         host end-to-end test + C ABI probe
sample-files/  sample documents for the files/ folder (for the first start)
handbook/      user manual (PDF, 4 languages); source: handbook/source/ (make_handbook.py, content_<lang>.py, host_shots.py)
```

The embedded font is DejaVu Sans Mono (licence: `sdk/assets/DejaVu-LICENSE.txt`).

---

<a id="deutsch"></a>

## Deutsch

Ein tragbares Mini-Betriebssystem für den USB-Stick. Eine `index.html` und ein
Ordner `apps/`: Jede hineinkopierte App ist eine aus Rust kompilierte `.wasm`-Datei
mit eigenem Fenster und eigenem Datenordner. Der Browser ist die Laufzeitumgebung;
installiert werden muss nichts.

Apps: **Notizen** (Texteditor), **Kalender** (Erinnerungen auch bei geschlossenem Kalender), **Foto** (Bildbearbeitung), **Rechner**, **Dateien** (Download auf den Computer, Öffnen im Browser, der Download-Ordner des Computers schreibgeschützt, verschlüsselter Tresor), **Tabelle** (.xlsx, .ods, .csv, Export als PDF), **Dokument** (.docx, .odt, Export als PDF), **Suche** (Dateinamen und Text der Dokumente, unabhängig von Akzenten), **Aufgaben** (Listen, Fälligkeiten, Erinnerungen, Export als .md), **Archive** (ZIP-Dateien durchsuchen und sicher entpacken; „Als ZIP komprimieren“ in Dateien), **Musik** (Musiksammlung aus dem Ordner Dokumente/Zene, Tags und Cover, Warteschlange, Zufallswiedergabe, Wiederholung, Medientasten, spielt auch im Hintergrund), **Bücher** (EPUB 2/3 ohne DRM, Bücherregal aus dem Ordner Dokumente/Könyvek, Inhaltsverzeichnis, Lesezeichen, Schriftgröße, Zeilenabstand, heller/Sepia-/dunkler Hintergrund), **Passwörter** (im verschlüsselten Tresor, Ordner, Suche, Passwortgenerator, Stärkeanzeige, ein kopiertes Passwort wird nach 30 s gelöscht, CSV-Import und -Export), **Nachrichten** (RSS- und Atom-Feeds, die Adresse der Website genügt; Ordner, ungelesene Artikel, Sterne, OPML-Import und -Export, 30 Tage Aufbewahrung; Bilder je Quelle einschaltbar; der Originalartikel in einem neuen Browser-Tab; mit Erlaubnis je Website und optionalem eigenem Proxy), **Einstellungen** (Sprache: Ungarisch, Englisch, Deutsch, Französisch; Größe der Oberfläche; Benachrichtigungen; automatisches Sperren des Tresors; Sicherung als ZIP und Wiederherstellung; die Websites der Apps, die das Internet nutzen, und ein eigener Proxy; Info).
Der Desktop zeigt die Apps in Gruppen: Büro, Organisation, Dateien, Lesen und Medien, System.
Architektur und ABI beschreibt [ARCHITECTURE.md](ARCHITECTURE.md) (auf Ungarisch).

Benutzerhandbuch in vier Sprachen im Ordner `handbook/`: Ungarisch, Englisch, Deutsch und Französisch als PDF.

### Kompilieren

```bash
rustup target add wasm32-unknown-unknown
./build.sh                       # → dist/FluxOS
./build.sh /media/$USER/USB/FluxOS   # direkt auf den USB-Stick
```

Optional: Ist `wasm-opt` (binaryen) installiert, optimiert das Skript die Apps
automatisch auf geringe Größe.

Die Apps werden mit WebAssembly-SIMD kompiliert (`.cargo/config.toml`); sie
brauchen daher mindestens Chrome/Edge 91, Firefox 89 oder Safari 16.4.

### Verwendung

1. Öffnen Sie `FluxOS/index.html` in Chrome, Edge, Chromium oder einem anderen
   Chromium-basierten Browser (in Brave muss der Ordnerzugriff erst mit einem Schalter aktiviert werden).
2. „Ordner öffnen“ → den Ordner `FluxOS` wählen → Bearbeiten erlauben.
3. Doppelklick auf ein Symbol.

Beim nächsten Mal genügt die Schaltfläche „Fortsetzen“. In Firefox und Safari
laufen die Apps schreibgeschützt (Änderungen werden nicht gespeichert). Unter
Ubuntu sieht das Snap-Chromium USB-Sticks standardmäßig nicht:
`sudo snap connect chromium:removable-media`.

### Eigene App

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
        if ui::button(ctx, Rect::new(20, 20, 140, 32), "Klick mich") {
            self.clicks += 1;
        }
        let msg = format!("{} Klicks", self.clicks);
        ctx.canvas.text(20, 70, &msg, theme::FONT_LARGE, theme::FG);
    }
}

fluxos_sdk::app!(Hello);
```

Danach: eine `manifest.json` in den Ordner der App (Vorlage: `apps/editor/manifest.json`;
das optionale Feld `category` legt die Gruppe auf dem Desktop fest), und die App
in die Liste `members` der `Cargo.toml` im Wurzelordner und in das Array `APPS`
von `build.sh` aufnehmen.

### Tests

```bash
cargo test                                   # SDK + Logik der Apps, nativ
cargo run -p fluxos-calendar --example shot -- build   # Bildschirmfoto ohne wasm (jede App hat ein shot-Beispiel)
FLUXOS_LANG=de cargo run -p fluxos-calendar --example shot -- build/de   # dasselbe auf Deutsch (en, de, fr)
python3 tests/host_test.py                   # der Browser-Host, Playwright + Chrome
python3 tests/golden_test.py                 # WebGL gegen Software-Rendering (siehe SPIKE.md)
cargo test -p fluxos-sheet --test libreoffice -- --ignored   # rechnet LibreOffice die .xlsx der Tabelle genauso
cargo run --release -p fluxos-sheet --example bench         # Arbeitsmappe mit 100.000 Zellen: Laden, Speichern, Sortieren
cargo test -p fluxos-writer --test libreoffice -- --ignored  # liest LibreOffice die .docx des Dokuments genauso
cargo run --release -p fluxos-writer --example bench        # Dokument mit über 160 Seiten: Laden, Umbruch, Tippen
```

Jede App läuft in einem eigenen Worker (ARCHITECTURE.md, D10). Zur Fehlersuche:
`index.html?worker=off` führt die Apps im Hauptthread aus (der Ausweichweg),
und `?hang=1500` stellt den Hänger-Wächter auf 1,5 Sekunden (standardmäßig 5 s).

`host_test.py` prüft die ABI mit aus C kompilierten Mini-Apps (`tests/*_probe.c`)
und läuft daher auch ohne das Rust-wasm-Ziel:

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

### Aufbau

```
host/          der Browser-Host (index.html, host.js, worker.js, gl.js, dialogs.js, i18n.js, host.css, logo.svg)
assets/system/ der Ordner system/ des Laufwerks (gemeinsame Schriften und fonts.conf)
sdk/           Rust-SDK: ABI-Bindungen (v1 und v2), canvas, font, input, ui, fs, files, time
sdk-egui/      egui-Integration: ABI v2, WebGL-Mesh-Modus, Software-Ausweichlösung, Systemschriften, Übersetzung (i18n), Zoom
apps/          editor, calendar, photo, calculator, files, sheet, writer, settings, search, todo, archive, music, books, passwords, news, egui-spike (alle egui-SDK, ABI v2);
               ihre Übersetzungen: apps/<id>/lang/{en,de,fr}.txt
office/        gemeinsame Office-Schicht: ZIP (Lesen, Schreiben, alte Codepages, sichere Pfade), XML, Textkodierungen, Textextraktion für die Suche (.xlsx, .ods, .docx, .odt)
media/         gemeinsame Bildschicht: PNG/JPEG kodieren und dekodieren, EXIF-Ausrichtung (Foto, Dokument)
pdf/           gemeinsamer PDF-Schreiber: Seiten, eingebettete (Teilmengen-)Schriften, Linien, Bilder (Dokument, Tabelle)
richtext/      gemeinsame Textdarstellung: (X)HTML in Blöcke, toleranter HTML-Leser, Umbruch auf Seiten oder eine lange Seite (Bücher, Nachrichten)
tests/         End-to-End-Test des Hosts + C-ABI-Sonde
sample-files/  Beispieldokumente für den Ordner files/ (für den ersten Start)
handbook/      Benutzerhandbuch (PDF, 4 Sprachen); Quelle: handbook/source/ (make_handbook.py, content_<sprache>.py, host_shots.py)
```

Die eingebettete Schrift ist DejaVu Sans Mono (Lizenz: `sdk/assets/DejaVu-LICENSE.txt`).

---

<a id="francais"></a>

## Français

Un mini-système d’exploitation portable pour clé USB. Un `index.html` et un dossier
`apps/` : chaque application copiée dedans est un fichier `.wasm` compilé depuis Rust,
avec sa propre fenêtre et son propre dossier de données. Le navigateur sert
d’environnement d’exécution ; rien à installer.

Applications : **Notes** (éditeur de texte), **Calendrier** (rappels même Calendrier fermé), **Photo** (retouche d’images), **Calculatrice**, **Fichiers** (téléchargement vers l’ordinateur, ouverture dans le navigateur, le dossier Téléchargements de l’ordinateur en lecture seule, coffre chiffré), **Tableur** (.xlsx, .ods, .csv, export en PDF), **Document** (.docx, .odt, export en PDF), **Recherche** (noms de fichiers et texte des documents, sans tenir compte des accents), **Tâches** (listes, échéances, rappels, export en .md), **Archives** (parcourir les fichiers zip et les extraire en toute sécurité ; « Compresser en zip » dans Fichiers), **Musique** (bibliothèque musicale du dossier Documents/Zene, tags et pochettes, file de lecture, lecture aléatoire, répétition, touches multimédia, joue aussi en arrière-plan), **Livres** (EPUB 2/3 sans DRM, bibliothèque du dossier Documents/Könyvek, table des matières, signets, taille du texte, interligne, fond clair/sépia/sombre), **Mots de passe** (dans le coffre chiffré, dossiers, recherche, générateur de mots de passe, indicateur de robustesse, un mot de passe copié est effacé au bout de 30 s, import et export CSV), **Actualités** (flux RSS et Atom, l’adresse du site suffit ; dossiers, articles non lus, favoris, import et export OPML, conservation 30 jours ; images activables par source ; l’article original dans un nouvel onglet ; avec autorisation par site et un relais à vous facultatif), **Paramètres** (langue : hongrois, anglais, allemand, français ; taille de l’interface ; notifications ; verrouillage automatique du coffre ; sauvegarde en zip et restauration ; les sites des applications qui utilisent Internet, et un relais à vous ; à propos).
Le bureau présente les applications par groupes : Bureautique, Organisation, Fichiers, Lecture et médias, Système.
L’architecture et l’ABI sont décrites dans [ARCHITECTURE.md](ARCHITECTURE.md) (en hongrois).

Manuel d’utilisation en quatre langues dans le dossier `handbook/` : PDF en hongrois, anglais, allemand et français.

### Compilation

```bash
rustup target add wasm32-unknown-unknown
./build.sh                       # → dist/FluxOS
./build.sh /media/$USER/USB/FluxOS   # directement sur la clé USB
```

Facultatif : si `wasm-opt` (binaryen) est installé, le script réduit
automatiquement la taille des applications.

Les applications sont compilées avec le SIMD de WebAssembly (`.cargo/config.toml`) ;
il leur faut donc au moins Chrome/Edge 91, Firefox 89 ou Safari 16.4.

### Utilisation

1. Ouvrez `FluxOS/index.html` dans Chrome, Edge, Chromium ou un autre navigateur
   basé sur Chromium (dans Brave, l’accès aux dossiers doit d’abord être activé par une option).
2. « Ouvrir le dossier » → choisissez le dossier `FluxOS` → autorisez la modification.
3. Double-cliquez sur une icône.

La fois suivante, le bouton « Continuer » suffit. Dans Firefox et Safari, les
applications fonctionnent en lecture seule (les modifications ne sont pas
enregistrées). Sous Ubuntu, le Chromium en snap ne voit pas les clés USB par
défaut : `sudo snap connect chromium:removable-media`.

### Votre propre application

```bash
cargo new --lib apps/hello
```

`apps/hello/Cargo.toml` :
```toml
[lib]
crate-type = ["cdylib", "rlib"]

[dependencies]
fluxos-sdk = { path = "../../sdk" }
```

`apps/hello/src/lib.rs` :
```rust
use fluxos_sdk::prelude::*;

struct Hello { clicks: u32 }

impl App for Hello {
    fn new(_ctx: &mut Ctx) -> Self { Hello { clicks: 0 } }
    fn frame(&mut self, ctx: &mut Ctx) {
        ctx.canvas.clear(theme::BG);
        if ui::button(ctx, Rect::new(20, 20, 140, 32), "Cliquez") {
            self.clicks += 1;
        }
        let msg = format!("{} clics", self.clicks);
        ctx.canvas.text(20, 70, &msg, theme::FONT_LARGE, theme::FG);
    }
}

fluxos_sdk::app!(Hello);
```

Ensuite : un `manifest.json` dans le dossier de l’application (modèle :
`apps/editor/manifest.json` ; son champ facultatif `category` place l’application
dans un groupe du bureau), et l’ajout de l’application à la liste `members` du
`Cargo.toml` racine et au tableau `APPS` de `build.sh`.

### Tests

```bash
cargo test                                   # SDK + logique des applications, en natif
cargo run -p fluxos-calendar --example shot -- build   # capture d’écran sans wasm (chaque application a un exemple shot)
FLUXOS_LANG=de cargo run -p fluxos-calendar --example shot -- build/de   # la même en allemand (en, de, fr)
python3 tests/host_test.py                   # l’hôte dans le navigateur, Playwright + Chrome
python3 tests/golden_test.py                 # rendu WebGL contre rendu logiciel (voir SPIKE.md)
cargo test -p fluxos-sheet --test libreoffice -- --ignored   # LibreOffice calcule-t-il le .xlsx du Tableur de la même façon
cargo run --release -p fluxos-sheet --example bench         # classeur de 100 000 cellules : temps de chargement, d’enregistrement, de tri
cargo test -p fluxos-writer --test libreoffice -- --ignored  # LibreOffice lit-il le .docx de Document de la même façon
cargo run --release -p fluxos-writer --example bench        # document de plus de 160 pages : temps de chargement, de mise en page, de frappe
```

Chaque application s’exécute dans son propre Worker (ARCHITECTURE.md, D10). Pour
le débogage : `index.html?worker=off` exécute les applications sur le fil principal
(la solution de repli), et `?hang=1500` règle la surveillance des blocages sur
1,5 seconde (5 s par défaut).

`host_test.py` vérifie l’ABI avec de mini-applications compilées depuis C
(`tests/*_probe.c`) ; il fonctionne donc sans la cible wasm de Rust :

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

### Organisation

```
host/          l’hôte dans le navigateur (index.html, host.js, worker.js, gl.js, dialogs.js, i18n.js, host.css, logo.svg)
assets/system/ le dossier system/ du lecteur (polices partagées et fonts.conf)
sdk/           SDK Rust : liaisons de l’ABI (v1 et v2), canvas, font, input, ui, fs, files, time
sdk-egui/      intégration egui : ABI v2, mode maillage WebGL, repli logiciel, polices du système, traduction (i18n), zoom
apps/          editor, calendar, photo, calculator, files, sheet, writer, settings, search, todo, archive, music, books, passwords, news, egui-spike (toutes SDK egui, ABI v2) ;
               leurs traductions : apps/<id>/lang/{en,de,fr}.txt
office/        couche bureautique partagée : ZIP (lecture, écriture, anciennes pages de code, chemins sûrs), XML, encodages de texte, extraction de texte pour la recherche (.xlsx, .ods, .docx, .odt)
media/         couche image partagée : codage et décodage PNG/JPEG, orientation EXIF (Photo, Document)
pdf/           rédacteur PDF partagé : pages, polices incorporées (sous-ensembles), lignes, images (Document, Tableur)
richtext/      affichage de texte partagé : (X)HTML en blocs, lecteur HTML tolérant, mise en page sur des pages ou une seule longue page (Livres, Actualités)
tests/         test de bout en bout de l’hôte + sonde ABI en C
sample-files/  documents d’exemple pour le dossier files/ (premier lancement)
handbook/      manuel d’utilisation (PDF, 4 langues) ; source : handbook/source/ (make_handbook.py, content_<langue>.py, host_shots.py)
```

La police incorporée est DejaVu Sans Mono (licence : `sdk/assets/DejaVu-LICENSE.txt`).
