# FluxOS — architektúra

Hordozható, böngészőben futó „mini-oprendszer”. Az USB-n egy `index.html` és egy
`apps/` mappa van; minden bemásolt app egy WebAssembly modul, saját ablakkal és
saját, elszigetelt adatmappával.

## 1. Döntések és indoklásuk

### D1. A host JS, az appok wasm
A böngészőben a DOM, a canvas, a billentyűzet és a fájlrendszer csak JS-ből
érhető el, így a host egy vékony JS-réteg (`host.js`, kb. 600 sor). Minden, ami
„alkalmazás”, wasm. A host szándékosan buta: betölt, ablakot ad, eseményt
továbbít, fájlt olvas/ír. Semmi app-specifikus logika nincs benne.

### D2. Saját, minimális ABI a WASI és a wasm-bindgen helyett
- **wasm-bindgen:** az appot a böngészőhöz és egy generált JS-ragasztóhoz kötné.
  Egy app így nem egyetlen `.wasm` fájl lenne, és natív hoston nem futna.
- **WASI preview1:** nincs benne grafika és input, így azt amúgy is nekünk
  kellene hozzátenni. A fájlkezelése POSIX-szerű, ami a böngészőben
  aszinkron API fölött nehézkes.
- **WASI 0.2 / Component Model:** hosszú távon ez a jó irány, de a böngészőben
  ma még transzpilálás (`jco`) kell hozzá, ami ellentmond a „bemásolod és
  fut” elvnek.

Ezért az ABI v1 kb. 15 függvényből áll, csak egész számok és pointerek
mennek át rajta. Bármilyen nyelv tudja célozni (Rust, C, Zig), és később
egy natív host (`wasmtime` + `softbuffer`) változtatás nélkül futtathatja
ugyanazt a `.wasm` fájlt.

### D3. Framebuffer-alapú grafika
Az app a saját memóriájában tart egy RGBA puffert, a host ezt teszi ki
`putImageData`-val. Előnyei:
- az app teljesen platformfüggetlen, a hostnak nem kell rajz-API-t ismernie;
- natív hoston triviálisan átvihető;
- immediate-mode UI-val (minden eseményre újrarajzolás) egyszerű a logika.

Ára: nincs GPU-gyorsítás, a szövegrenderelést az SDK végzi (fontdue +
beágyazott DejaVu Sans Mono). Szerkesztő-, naptár- és fotóapphoz bőven elég.

### D4. Szinkron fájl-API memóriabeli VFS-sel
A File System Access API aszinkron, egy wasm-hívás viszont nem tud várni.
Megoldás: az app indításakor a host beolvassa az app teljes adatmappáját
memóriába (`data/<app-id>/`). Az olvasás innen szinkron, az írás azonnal
frissíti a memóriát, és a háttérben lemezre ürül. Ennek feltétele, hogy egy
app adatmappája beférjen a memóriába (néhányszor 10 MB-ig ez rendben van).

### D5. Elszigetelés
- Minden app külön `WebAssembly.Instance`, saját lineáris memóriával.
- Egy app csak a saját `data/<id>/` mappáját látja; a `..` és az abszolút
  útvonal tiltott.
- Ha egy app trap-pel elszáll, csak az ő ablaka áll le.
- Minden app saját Workerben fut (D10), így egy végtelen ciklus vagy egy hosszú
  számítás csak a saját ablakát fagyasztja meg, és a host le tudja állítani.

### D6. Mappa-hozzáférési módok
1. **Írható (Chrome/Edge):** `showDirectoryPicker()`. A host a mappa handle-jét
   eltárolja IndexedDB-ben, így legközelebb elég egy kattintás.
2. **Csak olvasható (minden böngésző):** `<input webkitdirectory>`. Az appok
   futnak, a változtatások csak memóriában élnek (a host ezt jelzi).

### D7. Mesh mód: renderelés a hostban, WebGL2-vel
Az egui-próba mérése szerint a szoftveres raszterizálás 2×-es HiDPI-n,
teljes képernyőn ~41 ms/képkocka (cél: 16 ms), pedig maga az egui csak
1–2 ms. Ezért az egui-appok háromszögeket adnak át, és a host rajzolja ki
őket GPU-n. A framebuffer-mód megmarad: a meglévő appok változatlanul futnak,
és WebGL2 nélküli gépen az egui-appok is visszaállnak a szoftveres útra.

### D8. Engedélyek és közös dokumentumtér (ABI v2)
Lásd [ABI-v2.md](ABI-v2.md): három egymásra épülő engedélyszint, a jóváhagyás
a meghajtón utazik, és a felhasználó fájlválasztása maga is engedély.

### D9. Közös rendszerfontok
Az egui saját fontjai (Hack, Ubuntu-Light, egui-icons) appokként kb. 0,67 MB-ot
tennének ki. Ezért egyszer, a meghajtó `system/fonts/` mappájában vannak, és
minden egui-app onnan tölti be őket. Font nélkül az egui nem tud futni; a
beágyazott tartalék (DejaVu, 0,34 MB) a megtakarítás felét elvinné, ezért nincs
alapból: a `build.sh` gondoskodik róla, hogy a fontok a meghajtón legyenek.
A dokumentumfontok (Liberation, 2,2 MB) is itt vannak, de csak a kérő app
tölti be őket (lásd 5.2, Dokumentumfontok).

### D10. Appok Workerben
Ma minden app a fő szálon fut: egy lefagyó app (vagy egy nagy fénykép
szűrése) az egész lapot megállítja, és csak újratöltéssel lehet kilépni
belőle. Ezért minden app saját Dedicated Workerben fut. A részleteket és az
üzenetprotokollt a [3.1](#31-futtatás-workerben-d10) fejezet írja le.

- **Az ABI nem változik.** A szinkron importok (a `data/` és a `system/`
  olvasása) a Worker saját másolatából szolgálnak ki, az írások üzenetben
  mennek a főszálra, ahol a mostani VFS üríti őket lemezre (D4 marad). A
  `files/` API már most is aszinkron, a kérés-azonosítót a Worker osztja ki.
  A Rust appokat nem kell újrafordítani.
- **A WebGL a főszálon marad.** A Worker képkockánként átadja a mesh-puffert
  (vagy framebuffer-módban a képpontokat) másolás nélkül, transferable
  `ArrayBuffer`-ként, és a főszál rajzol, ahogy eddig. Az eredeti terv
  `OffscreenCanvas` volt; azért nem az lett, mert WebGL2-vel Workerben a Safari
  csak a 17-es verziótól tudja, és a `gl.js`-t, a kontextusvesztés kezelését és
  a framebuffer-utat is át kellene vinni. A puffer átadásának ára mérhető: ha
  szűk keresztmetszet lesz, akkor jöhet az `OffscreenCanvas`.
- **`file://` alól is működik.** A Chrome `file://` oldalról nem indít Workert
  külön `.js` fájlból, ezért a Worker kódja a hostban van (`worker.js`, klasszikus
  szkriptként betöltve), és a host Blob URL-ből indítja. A lefordított
  `WebAssembly.Module` üzenetben átküldhető, így a modult egyszer fordítjuk.
- **Egy kódút, tartalékkal.** Ha a Worker nem indul (régi vagy korlátozott
  böngésző), ugyanaz a futtatókód a főszálon fut, egy üzenetsort utánzó
  átjárón keresztül. Így nincs két külön implementáció: a tartalék
  ugyanazt a protokollt beszéli, csak a lefagyás elleni védelem hiányzik.
- **Lefagyásfigyelő.** Ha egy látható ablak 5 másodpercig nem válaszol egy
  képkocka-kérésre, a host ráteszi: „Az app nem válaszol” – *Várok* /
  *Bezárás*. A Bezárás leállítja a Workert (`terminate()`); a lemezre még ki
  nem írt, de már elküldött `data/` írások megmaradnak.

### D11. Táblázatkezelő (office, 1. app)
Részletek: [5.1](#51-táblázat-terv). Röviden:
- **App:** „Táblázat” (`sheet`), egui, ABI v2, `files:write`, kezeli az
  `.xlsx`, `.ods` és `.csv` fájlokat.
- **Formátumok:** `.xlsx` és `.ods` olvasása, `.xlsx` írása (ez a saját
  formátum), `.csv` be és ki. Az `.ods` írása később jöhet, a közös réteg
  ugyanaz.
- **Közös office-réteg** (`office/`, `fluxos-office`): ZIP olvasás/írás a már
  meglévő `miniz_oxide`-dal, XML a `quick-xml`-lel. A Szövegszerkesztő is erre
  épül majd.
- **Hűség:** a formátumok részhalmaza (lásd 5.1). Ha egy fájlban olyan elem van,
  amit a Táblázat nem kezel (diagram, kép, makró, feltételes formázás…),
  megnyitáskor sáv jelzi, és a mentés nem írja felül az eredetit: „Mentés
  másként” új néven ajánlja fel.
- **Képletek a felület nyelvén** (magyarul SZUM, HA, FKERES…, tizedesvesszővel
  és `;` elválasztóval, mint a magyar Excelben); beíráskor az angol nevek is
  működnek. A fájlba az Excel szabványos angol alakja kerül, így más program
  is érti.
- **Nyelvi tábla:** a függvénynevek, a hibakódok, a tizedesjel és az
  elválasztó nyelvenként egy táblázatból jönnek (magyar, angol, német,
  francia: `formula::for_lang`, lásd 5.3).

### D12. Szövegszerkesztő (office, 2. app)
Részletek: [5.2](#52-dokumentum). Röviden:
- **Külön app:** „Dokumentum” (`writer`), egui, ABI v2, `files:write`. A
  Jegyzet sima szöveges marad: a formázott szöveg más adatmodellt kíván, a
  kettő összevonása mindkettőt rontaná.
- **Saját szerkesztőnézet** az egui `TextEdit` helyett: az csak egy sima
  szöveget szerkeszt, vegyes formázást, táblázatot, képet nem. Bekezdésenként
  egy egui galley tördel; kurzor, kijelölés, gépelés saját kód. Ugyanerre a
  tördelésre épül majd az oldaltörés és a PDF-export.
- **Formátumok:** `.docx` olvasás és írás (ez a saját formátum), `.odt`
  olvasás (D2). Közös office-réteg, mint a Táblázatnál. A nem kezelt elemekről
  sáv szól, és a mentés új nevet ajánl.
- **Betűk:** a fájl fontnevei a Liberation dokumentumfontokra képeződnek le
  (Sans, Serif, Mono, normál és félkövér; méretük az Arialéval, a Times New
  Romanéval és a Courier Newéval azonos); a név a fájlban megmarad. Ha a
  dokumentumfontok hiányoznak, a rendszerfontok és a kétszer rajzolt félkövér
  a tartalék.

### D13. Nyelvesítés és Beállítások app
Részletek: [5.3](#53-nyelvesítés). Röviden:
- **Beállítások app** (`settings`, egui) a host-panel helyett: ugyanúgy néz ki és
  ugyanúgy fordítható, mint a többi app, és bővíthető. Az appok továbbra sem
  írhatnak a `system/`-be: a `system:settings` engedélyű app a `settings_set`
  hívással kér módosítást, a host ellenőrzi, beírja a `settings.json`-ba, és
  minden appnak szól (`SETTINGS_CHANGED`, 12-es esemény). Mindhárom ABI-elem
  bővítés, a régi appokat nem érinti.
- **Azonnali váltás:** az egui minden képkockát újrarajzol, így a katalógus
  cseréje a következő képkockában látszik, a nyitott appokban is.
- **Gettext-stílus, a magyar szöveg a kulcs:** `t("Mentés")`, `tf("Mentve: {0}", …)`.
  A felület magyarul készült, így a kód olvasható marad; hiányzó fordításnál a
  magyar szöveg jelenik meg, nem üres hely. A fordítások appokként
  `lang/{en,de,fr}.txt` fájlokban vannak (`magyar = fordítás`), fordításkor
  beépülnek; a közös szavakat az SDK adja. Egy teszt minden appban jelzi a
  hiányzó és a fölösleges sorokat.
- **Nyelvváltozatok:** brit angol (nap/hó/év, a hét hétfővel kezdődik); a
  németben „Sie”, a franciában „vous” (nyilvános, intézményi szoftver), a
  magyar tegező marad. A német és a francia szöveget kiadás előtt érdemes
  anyanyelvi lektorral átnézetni.

### D14. PDF-export
- **Saját PDF-írás**, nem a böngésző nyomtatása: az appok maguk rajzolnak, így a
  böngésző nem tördelné úgy, ahogy a képernyő mutatja, és a nyomtatási ablak
  gépenként más. A `fluxos-pdf` csomag (`pdf/`) a `pdf-writer` és a `subsetter`
  csomagra épül (a Typst fejlesztőié, MIT/Apache, wasm-ban is fut).
- **A hívó tördel:** a csomag csak leírja, amit kap: oldalak (pontban, bal felső
  sarokból), egyenként elhelyezett karakterek (`Pen`: font, méret, szín, dőlés),
  vonalak, téglalapok, képek. A Dokumentum a képernyőn látott elrendezést adja
  át (ugyanazok a sorok, törések, pozíciók; 96 dpi → 72 dpi).
- **Fontok:** a meghajtó fontjai (`fonts::definitions`), csak a használt
  karakterekkel, CID-fontként, `ToUnicode` táblával (a szöveg kereshető,
  másolható). Ha egy karakter nincs az elsődleges fontban, a család
  következő fontja adja, ahogy a képernyőn. A dőlt betű döntött álló betű,
  mint a képernyőn.
- **Képek:** a JPEG változatlanul (ha nem kell EXIF szerint forgatni), a többi
  tömörített RGB-ként, az átlátszóság külön maszkként.
- **Közös egui-réteg:** `fluxos_egui::pdf::PdfText` egy egui-galley karaktereit
  teszi a PDF-be (a fontokat a család sorrendjében választja, az aláhúzást és
  az áthúzást egy vonalként húzza); a Dokumentum és a Táblázat is ezt használja.
- **Táblázat:** az aktív munkalap kitöltött része, A4-en. Álló lap, ha az
  oszlopok kiférnek, különben fekvő; ha így sem, kicsinyítés legfeljebb 60%-ig,
  a maradék oszlopok további lapokra kerülnek (előbb lefelé, aztán jobbra, mint
  az Excelben). A rögzített sorok és oszlopok minden lapon megismétlődnek
  (nyomtatási címek). Világosszürke rácsvonalak, a cellák úgy, mint a képernyőn;
  több lapnál lapszám alul.
- **Táblázat fontjai:** a cellák Liberation Sans 10 pt-tal (a LibreOffice
  alapértéke, Arial-méretű), valódi félkövérrel; dokumentumfontok nélkül marad
  a rendszerfont és a kétszer rajzolt félkövér.
- Nincs benne: hivatkozások, könyvjelzők, PDF/A, élőfej/élőláb beállítása,
  nyomtatási terület kijelölése.

### D15. Zsebrendszer: kiadás a gépre, Letöltések, mentés (Z1)
- **A host végzi, engedélyhez kötve:** az appok továbbra is csak a meghajtón
  dolgoznak. Az új `files:export` engedélyt a host appónként egyszer kérdezi
  (a fájlok a felhasználó sajátjai, és a saját gépére kerülnek), nem fájlonként.
- **Letöltés:** a böngésző saját letöltése (`<a download>`); mappa vagy több elem
  egy zip-be, amelyet a host ír (tömörítés nélkül: a dokumentumok és képek
  többnyire már tömörítettek, és így gyors, egyszerű).
- **Megnyitás és nyomtatás:** blob-URL új lapon, illetve rejtett keretben a
  böngésző nyomtatási ablaka. Fájl mentése nem kell hozzá. Letiltott új lapnál
  értesítés linkkel (arra kattintva a böngésző már engedi).
- **Felület:** Fájlkezelő: „Letöltés a gépre” (eszköztár és helyi menü),
  „Megnyitás a böngészőben” (PDF, kép, szöveg); Dokumentum és Táblázat:
  „PDF ▾” menü „Exportálás…” és „Nyomtatás…” ponttal.
- **Z1b, a gép Letöltések mappája:** a felhasználó a Fájlkezelőben csatolja
  (a host elmagyarázza, majd a böngésző mappaválasztója nyílik meg), és
  `@downloads/…` útvonalon csak olvasásra érhető el: megnyitás, előnézet,
  másolás a Dokumentumok közé. A `@` előtag nyelvfüggetlen, és nem ütközhet
  saját mappával (a `files/@downloads` írását a host elutasítja). A mappa
  kezelője a böngészőben marad meg (IndexedDB), mert a hozzáférés gépenként
  más; új gépen újra csatolni kell.
- **Z1c, biztonsági mentés és visszaállítás:** a Beállítások „Mentés” oldala, az
  új `system:backup` engedéllyel. A host a teljes meghajtót (dokumentumok a
  lomtár nélkül, appadatok) egyetlen zip-fájlba írja a gépen, darabonként, a
  böngésző mentési ablakán át (ahol ez nincs, letöltésként). A visszaállítás
  szándékosan nem ír felül semmit: a dokumentumok új „Visszaállítás <dátum>”
  mappába kerülnek, az appadatok csak ott, ahol az appnak még nincsenek adatai.
  Így egy rossz fájl kiválasztása sem okozhat adatvesztést; a felhasználó maga
  dönti el, mit másol vissza a helyére. Határ: 4 GB és 65 535 fájl (nincs ZIP64).
- Ezzel a Z1 kész.

### D16. Ébresztők a hostban (Z2a)
- **Miért a host?** A Naptár eddig a saját ablakában figyelte az emlékeztetőket,
  ezért bezárt Naptárral nem jött értesítés. Most az app a következő 60 nap
  emlékeztetőit (legfeljebb 400-at) ébresztőként adja le, és a host akkor is
  megmutatja őket, ha az app nem fut. Az ABI általános (`alarm_set`,
  `alarm_clear`), más app is használhatja; engedély nem kell, mert egy app csak a
  saját ébresztőit kezeli, és appónként legfeljebb 500 lehet.
- **Helyi idő az ABI-ban:** az app helyi időpontot ad meg, és a host számolja át
  a böngésző időzónájával. Így a nyári időszámítás váltása utáni ébresztők is
  pontosak (az app csak a pillanatnyi eltérést ismeri).
- **A Naptár csak a változást küldi:** minden percben kiszámolja a listát, és
  csak akkor küldi újra (törlés és újrabeállítás), ha az eltér az előzőtől;
  nyelvváltáskor ezért a szövegek is frissülnek.
- **Elmulasztott ébresztők:** a böngészőlap bezárt állapotában semmi sem fut,
  ezért a következő indításkor appónként egy összesítő jön (24 órán belül).
- **A gép értesítési sávja** (`notify_system` beállítás, a böngésző Notification
  API-ja): csak a felhasználó bekapcsolására, és csak ha a böngésző engedi;
  csak akkor szól, ha a FluxOS lapja nincs előtérben (különben az asztali
  értesítés elég). A `file://` megnyitás biztonságos környezet, a Chrome itt is
  kínálja az API-t.

### D17. Keresés (Z2b)
- **App, nem host-szolgáltatás:** a Keresés egy egui-app `files:read`
  engedéllyel. A szövegkinyerés Rustban van (`office::extract`: .txt, .md, .csv,
  .tsv, .docx, .odt, .xlsx, .ods), ugyanazzal a ZIP- és XML-réteggel, mint a
  Dokumentum és a Táblázat; a hostba (JS) nem kellett formátumkezelés.
- **Index az app adatai közt** (`data/search/index.dat`): útvonal, méret,
  módosítás ideje és a szöveg (fájlonként legfeljebb 200 000 karakter). Indításkor
  és FILES_CHANGED-re az app bejárja a files/ mappát (a lomtár nélkül), és csak az
  új vagy megváltozott fájlokat olvassa be, egyszerre egyet, hogy az ablak
  válaszoljon. 20 MB fölött és a nem ismert fajtáknál (képek, PDF) csak a név
  kerül be. Az index a Z1c-mentésbe is bekerül, és visszaállítás után sem kell
  az egészet újraépíteni.
- **Ékezet- és kisbetű-független keresés:** a normalizálás karakterenként egy
  karaktert ad, így a találat helye az eredeti szövegben is ugyanott van (ebből
  készül a kiemelt részlet). A „Pontos egyezés” kapcsoló az eredeti szövegben keres.
- **A Letöltések mappa** csak bekapcsolásra kerül az indexbe, mert az a gépé.
- **A Fájlkezelő keresőmezője** az új `app_launch` hívással indítja a Keresést,
  és a szavakat beillesztésként adja át (ABI 12.). Ez általános: bármely app
  indíthat másikat, de az a saját engedélyeivel fut.
- A PDF-ek szövegét egyelőre nem olvassuk: a beágyazott fontok kódolása miatt
  ez külön feladat.

### D18. Titkosított széf (Z2c1: a host része)
- **Mit véd:** ha a pendrive-ot megtalálják vagy lemásolják, a széf tartalma, a
  fájlnevek és a mappaszerkezet nem olvasható, és nem módosítható észrevétlenül.
  Nem véd a nyitott széf mellett futó kártevő ellen, sem az ellen, hogy valaki a
  pendrive-on lévő FluxOS-t meghamisítja, és megvárja a jelszó beírását.
- **Csak WebCrypto:** PBKDF2-SHA256 (600 000 ismétlés, az OWASP ajánlása),
  HKDF, AES-GCM. Az Argon2id erősebb volna, de külső kódot (WASM) kellene hozni
  és auditálni; a beépített primitívekkel nincs saját kriptográfiai kód.
- **Borítékos kulcs:** a véletlen főkulcsot a jelszó és a helyreállítási kód is
  becsomagolja. Jelszócsere vagy helyreállítás csak a fejlécet írja át; a
  főkulcs a memóriában nem kiolvasható kulcsként él (jelszócserénél egy
  pillanatra a régi jelszóval kiolvashatóként oldjuk fel, csak az újracsomagoláshoz).
- **Index külön, fájlonként külön titkosítás:** a fájlnevek csak az indexben
  vannak; a fájlok véletlen azonosítón, 4 KiB-ra kiegészítve, így kívülről csak a
  darabszám és a hozzávetőleges méret látszik. A kiegészítő adat a helyhez köti
  a titkosított tartalmat (felcserélt fájl → hiba, nem rossz adat).
- **Atomi írás sorrenddel:** új azonosító → index → régi törlése; a böngésző
  fájlonként atomi írása miatt megszakadt írásnál a régi változat marad meg.
- **Hozzáférés (1a döntés):** a széf a `@vault/…` útvonalakon a Letöltések
  mintáját követi, de szigorúbban: listázni csak a `files:manage` szint tud, a
  többi app csak a felhasználó által kiválasztott fájlt (meglévő fájlonkénti
  engedély). A jelszót mindig a host kéri be (saját űrlap-ablak), appnak nem jut el.
- **Zárt széf hozzáféréskor:** a host felkínálja a nyitást, az app közben vár;
  elutasításkor új státuszkód: `-8` LOCKED.
- **Döntések:** a Keresés nem keres a széfben; a törlés végleges (megerősítést a
  Fájlkezelő kér, Z2c2); az automatikus zárás 5/10/30 perc (`vault_lock_minutes`).
- **Z2c2, felület:** a Fájlkezelő „Széf” helye (létrehozás, nyitás, zárás,
  jelszócsere; a törlés megerősítést kér), a tálca lakatja (nyitott széfnél
  látszik, kattintásra zár), a Beállítások „Széf” oldala (5/10/30 perc). A
  behúzott fájlok és a „Letöltés a gépre” is a széfen át megy (titkosítva be,
  visszafejtve ki); a hostban ehhez az importálás és a letöltés is a közös
  `vol()` útvonal-feloldást használja.

### D19. Teendők (Z3a)
- **Önálló app, nem a Naptár része:** a teendőnek nem kell időpont; a
  Naptárral csak az ébresztő-ABI közös (D16).
- **Tárolás:** az app saját adatfájlja (`todo.tsv`, „FLUXOS-TODO 1” fejléc,
  tabulátorral tagolt, kódolt tabbal és sortöréssel). Nincs új engedély.
- **Emlékeztetők:** a határidős, emlékeztetős, nyitott teendők `todo-<id>`
  azonosítójú ébresztők a hostban; az app csak változáskor küldi újra a teljes
  listát. Legfeljebb 60 nappal előre és 400 darab; nap szerinti (időpont
  nélküli) határidőnél 9:00 az alap.
- **Exportálás:** lista vagy nézet .md/.txt fájlba a szokásos mentés-ablakon át
  (az app így csak a felhasználó által választott helyre ír).
- **Tesztelés:** az SDK-csonk `test_dialog_answer` hookja a következő
  megnyitás/mentés ablak válaszát adja meg (csak teszthez, ABI-változás nincs).

### D20. Archívumkezelő és tömörítés (Z3b)
- **Csak zip:** tárolt és deflate bejegyzések; titkosított, ZIP64, RAR és 7z
  nincs. A RAR/7z fájlt a fejléce alapján ismeri fel, és ezt meg is mondja.
- **Közös ZIP-réteg (`office::zip`):** bejegyzés-adatok (méret, dátum, mappa,
  Unix-szimlink), régi kódlapok (a UTF-8 jelző nélküli nevek: magyar felületen
  CP852, egyébként CP850, ahogy a Windows írja őket), `safe_path` és DOS-dátum
  írása. Az író a nem kisebb deflate helyett tárolt bejegyzést ír.
- **App `files:write` engedéllyel:** a Dokumentumok közé ír, nem kell hozzá új
  engedély. A Letöltések mappában vagy a széfben lévő zip a Dokumentumok közé
  bomlik ki (a széfből rákérdezés után, mert titkosítatlanul kerül ki).
- **Nincs felülírás:** a kibontás mindig új mappába megy („név”, „név (2)”…;
  a host MKDIR-je EXISTS-szel jelzi a foglalt nevet).
- **Védelmek:** `..`, abszolút út, meghajtóbetű → kimarad (a Windows-tiltott
  karakterek `_`-ra cserélődnek); szimlink kimarad; egy bejegyzés legfeljebb a
  bejelentett méretére fújható fel, legfeljebb 512 MB; egyszerre legfeljebb
  2 GB; legfeljebb 20 000 bejegyzés. A kimaradt elemeket az app felsorolja.
- **Tömörítés a Fájlkezelőben:** a kijelölés bejárása (LIST), olvasás és
  tömörítés fájlonként, képkockánként időkerettel; a már tömörített formátumok
  (jpg, png, docx, zip…) tárolva kerülnek be. Az eredmény szabad nevet kap.

### D21. Hang a hostban (Z3c1)
- **Miért a host:** az appok Workerben futnak, hang csak a főszálon szólhat. Ablakonként
  egy `<audio>` elem; a böngésző dekódol, így nincs saját dekóder a wasm-ban.
- **Az adat nem megy át az appon:** az app útvonalat küld (`audio_cmd`), a host a
  meghajtó `File`-ját adja a lejátszónak (másolás nélkül), a széfből a visszafejtett
  bájtokat. Jogosultság: ugyanaz, mint az olvasásnál (a Worker és a host is ellenőriz).
- **Ébresztés:** a kis méretre tett ablak másodpercenként kap képkockát, a háttérbe
  tett lapon a `requestAnimationFrame` le is áll. Ezért minden (nem TIME) hangesemény
  után a host azonnal küld egy képkockát; a lejátszási sor így szünet nélkül megy tovább.
- **Media Session:** a médiabillentyűk az utoljára lejátszó ablaké; az előző/következő
  logikája az appban marad (KEY esemény).
- **Életciklus:** bezáráskor és összeomláskor a host leállítja a hangot és visszavonja
  a Blob URL-t; a széf zárásakor a széfből szóló hang is leáll.
- **RANGE_READ (20):** a fájl egy része (legfeljebb 16 MiB, negatív eltolás a végétől),
  a meghajtón `File.slice`-szal, a széfben a visszafejtett bájtokból. A címkeolvasáshoz
  (Z3c2) kell, de általános.

### D22. Zenelejátszó (Z3c2)
- **Zenetár:** a `Dokumentumok/Zene` mappa (az app létrehozza, ezért `files:write`),
  almappákkal. A címkék gyorsítótára az app adatai között (`library.tsv`): útvonal +
  méret + módosítás ideje alapján csak az új vagy változott fájlt olvassa újra.
- **Saját címkeolvasó:** ID3v2.2/2.3/2.4 (UTF-16, szinkronizálás, több érték),
  ID3v1, Vorbis-megjegyzés (Ogg Vorbis, Opus, FLAC), FLAC-kép és
  `METADATA_BLOCK_PICTURE`. A fájl elejét RANGE_READ-del olvassa (256 KiB, ha a címke
  hosszabb, annyit, legfeljebb 16 MiB), az ID3v1-et a végéről. A 8 bites szövegeket
  magyar felületen Windows-1250 szerint olvassa (Latin-1-től csak az ő/ű tér el).
  M4A és WAV: nincs címkeolvasás, a fájlnév a cím.
- **Borító:** csak a szóló számé, lejátszáskor olvasva, legfeljebb 512 px-re kicsinyítve;
  nem kerül a gyorsítótárba.
- **Lejátszási sor:** egy sor; keverésnél a sorrend egy permutáció, amely a szóló
  számmal kezdődik; ismétlés ki / mind / egy szám. A sor, a szám, a hely és a hangerő
  az app adatai között (`player.tsv`); újraindításkor szünetelve, a helyére tekerve folytatja.
- **Hibák:** a nem lejátszható vagy hiányzó számot lejátszás közben átugorja, de csak
  addig, amíg minden szám egyszer el nem bukott; a széf zárását és a böngésző
  hangtiltását szövegben jelzi.

### D23. E-könyv-olvasó (Z3d)
- **Saját megjelenítő, nem böngésző:** az XHTML-ből egyszerű blokkok lesznek (bekezdés,
  címsor, listaelem, idézet, előformázott szöveg, kép, táblázat, vonal; félkövér, dőlt,
  írógép, felső index, hivatkozás). CSS-t és szkriptet nem értelmez, külső címet nem
  tölt be: ez a biztonság és az egyszerűség ára (a könyv saját formázása elvész).
  Hibás XHTML-nél a tagek nélküli szöveg jelenik meg.
- **EPUB:** `container.xml` → OPF (metaadatok, manifest, spine; `linear="no"` kimarad),
  tartalomjegyzék az EPUB 3 nav-dokumentumból, ha nincs, az NCX-ből; borító a
  `cover-image` tulajdonságból vagy a `meta name="cover"`-ből. DRM: ha az
  `encryption.xml` betűtípus-obfuszkáción kívül bármit titkosít, a könyv nem nyílik meg.
  A nem deklarált HTML-entitásokat (`&nbsp;` stb.) számmá alakítja a beolvasás előtt.
- **Tördelés:** fejezetenként, egui szövegelrendezéssel; a bekezdés sorhatáron törik,
  a címsor nem marad egyedül a lap alján, a kép a lapra kicsinyül. Az olvasási hely
  (fejezet, blokk, karakter) betűméret- és ablakméret-váltáskor is megmarad. Az
  összesített százalék a fejezetek bájtméretéből becsült.
- **Betűk:** a meghajtó dokumentumfontjai (Liberation Serif/Sans, félkövérrel); dőlt
  betűből nincs külön font, az egui ferdítése adja.
- **Polc és állapot:** `Dokumentumok/Könyvek` (az app létrehozza, ezért `files:write`);
  a polc, az olvasási helyek és a könyvjelzők az app adatai között (`shelf.tsv`), a
  borítók kis PNG-ként (`covers/`). A megjelenési beállítás közös minden könyvre.
- **Jegyzetek:** `epub:type="noteref"` hivatkozás, vagy jegyzetként jelölt cél
  (`aside`/`footnote`) esetén a jegyzet kis ablakban jelenik meg, egyébként ugrik.

### D24. Appadat a széfben (J1, a jelszókezelő alapja)
- **Miért nem `files:manage`:** a jelszókezelőnek nem kell a teljes fájlkezelési jog.
  Helyette `vault:data` engedély és `@secret/…` útvonalak: a host ezeket a széfben az
  app saját mappájára képezi le (`@vault/.apps/<id>/`).
- **Nincs új kriptográfia:** a titkosítást a meglévő széf adja (D18); a nyitás,
  a zárás, az automatikus zárás és a mentés ugyanaz.
- **Elkülönítés a hostban:** a `.apps` mappa a valódi útvonalán senkinek sem
  érhető el (a Fájlkezelőnek sem), a széf listázásából kimarad, és `@secret`-ből nem
  lehet kimásolni. Az app azonosítója a manifestből jön, nem az app adja meg.
- **Titkos vágólap:** `clipboard_secret`; a host 30 s múlva üresre írja a vágólapot,
  ha azóta a FluxOS nem másolt mást; fókusz nélkül a következő fókuszkor. (Tesztben
  a `?clip=<ms>` rövidíti.)

### D25. Jelszókezelő (J2)
- **Csak `vault:data`:** nincs fájlszintű engedélye; az adatai a `@secret/jelszavak.tsv`
  fájlban vannak (a széf titkosítja). CSV-be csak a felhasználó által kiválasztott
  fájlt olvassa és írja (megnyitó- és mentésablak), figyelmeztetéssel.
- **Zárás:** a FILES_CHANGED eseményre lekérdezi a széf állapotát (ehhez a `vault:data`
  appok megkapták a 15/17/18-as kérést); zárt széfnél mindent elfelejt. A memória
  nincs külön nullázva (Rust-stringek), a felszabadításra hagyatkozik.
- **Generátor:** `random_bytes` (új import, a Workerben `crypto.getRandomValues`), torzítás
  nélküli választás elutasító mintavétellel; minden választott karakterfajtából
  legalább egy.
- **Erősség:** egyszerű becslés (karakterkészlet × hossz, levonás az ismétlődésekre,
  sorozatokra és gyakori szavakra); tájékoztató, nem garancia.
- **Nem része:** weboldalak automatikus kitöltése (a böngésző nem engedi), kiszivárgott
  jelszavak ellenőrzése (nincs hálózat), kétlépcsős kódok (TOTP: később megfontolásra,
  mert egy helyre tenné a két tényezőt).

### D26. Internet: letöltés appokból (H1, a hírolvasó alapja)
- **Közvetlen letöltés + opcionális saját továbbító:** nincs központi szerver; ami
  CORS-szal olvasható, azt a böngésző közvetlenül tölti le, a többit egy, a felhasználó
  által beállított `https://` továbbító.
- **Webhelyenkénti engedély:** a `net:fetch` csak a lehetőséget adja; minden új gépnévre
  a host kérdez (Nem / Csak most / Engedélyezem). Az engedélyek a `net_sites`
  beállításban vannak, lapos szövegként (a settings.json csak szöveget, számot, logikai
  értéket tárol); appból csak szűkíthető.
- **Szűk felület:** csak GET, sütik és hivatkozó nélkül, csak szöveges típusok és
  (a H2 óta, a cikkek képeihez) PNG, JPEG, WebP, GIF; 5 MB és 20 s korlát. Új státuszkód: `-9` NETWORK.
- **Eredeti cikk:** `open_url` új böngészőlapon, a FluxOS-on kívül: üres lap, `opener`
  törlése, majd navigálás (a `noopener` mellett a `window.open` mindig `null`-t adna, így
  nem látszana, ha a böngésző letiltotta); a host oldala `no-referrer`. Letiltott felugró
  ablaknál értesítés, kattintásra megnyílik.

### D27. Hírolvasó (H2)
- **Csak `net:fetch`:** fájlengedélye nincs; az adatai az app saját mappájában vannak
  (`feeds.tsv`, cikkek hírforrásonként, az olvasottság és a csillagok külön kis fájlban,
  mert ez változik gyakran). OPML-t csak a felhasználó által kiválasztott fájlból olvas és
  abba ír, illetve a „Megnyitás ezzel” fájlból.
- **Hírcsatorna megkeresése:** ha a cím weboldal, a `<link rel="alternate">` hírcsatornái,
  utána a szokásos helyek (`/feed/`, `/rss`…). A megtalált cím megmarad. Megtagadott
  webhelynél nem próbál tovább (ugyanarra a webhelyre kérdezne újra).
- **Formátumok:** RSS 2.0, RSS 1.0 (RDF), Atom; a hibás XML-t toleránsan olvassa. Dátum:
  RFC 822 és ISO 8601.
- **Közös szövegmegjelenítés:** a cikk HTML-jét az e-könyv-olvasó blokkmodellje és tördelője
  rajzolja ki (új `fluxos-richtext` crate, a books innen használja, változatlanul); a
  webes HTML-hez toleráns olvasó (lezáratlan elemek, HTML-entitások). A cikk egyetlen hosszú,
  görgethető oldal.
- **Képek:** alapból ki; hírforrásonként bekapcsolhatók, ekkor a host letölti őket (a H1
  típusszűrője ezért a PNG/JPEG/WebP/GIF képeket is átengedi). Cikkenként legfeljebb 12, a
  nem (még) betöltött kép kimarad a tördelésből.
- **Megőrzés:** 30 nap az első letöltéstől, és amíg a hírcsatorna listázza; hírforrásonként
  legfeljebb 500 cikk; a csillagozottak megmaradnak. Egy cikk HTML-je legfeljebb 200 kB.
- **Frissítés:** megnyitáskor és félóránként, egyszerre 3 hírforrás.

### D28. Az asztal csoportjai és a sarokfelirat
- **A csoportot az app adja meg** a manifest `category` mezőjében; a csoportok listája,
  sorrendje és négynyelvű neve a hostban van (Iroda, Szervezés, Fájlok, Olvasás és média,
  Rendszer, a végén „Egyéb”). Így egy új app a saját fájljában dönti el a helyét, és egy
  külső, ismeretlen csoportot megadó app sem esik ki az asztalról. Üres csoport nem látszik.
- **Elrendezés:** csoportonként egy blokk, halvány nagybetűs címmel; a blokkok és a bennük
  lévő ikonok is sortörnek, így kis képernyőn is minden elérhető (az asztal görgethető).
- **Sarokfelirat:** „FluxOS” a jobb alsó sarokban, áttetsző fehérrel (5,5%), hogy a
  színátmenetes háttéren mindenhol egyformán épp csak kiemelkedjen; nem fogható meg, az
  ablakok alatt marad.

## 2. Mappastruktúra az USB-n

```
FluxOS/
├── index.html            # host (betölti a host.js-t és a host.css-t)
├── host.js
├── worker.js             # az appok futtatókódja, Workerben (D10)
├── host.css
├── apps/
│   ├── editor/
│   │   ├── manifest.json
│   │   └── app.wasm
│   ├── calendar/ …
│   └── photo/ …
├── files/                # a felhasználó dokumentumai (ABI v2, engedéllyel)
│   ├── Jegyzetek/        # a Jegyzet alapmappája
│   └── Képek/            # a Fotó alapmappája
├── system/               # fontok, grants.json (az appok csak olvassák)
└── data/                 # az appok saját, belső adatai, appokra bontva
    └── calendar/events.tsv
```

A v1-es appok a `data/editor/` és `data/photo/` mappában tartották a
jegyzeteket és a képeket. A v2-es Jegyzet és Fotó első indításkor egyszer
átmásolja őket a `files/Jegyzetek/`, illetve a `files/Képek/` mappába
(az eredetik megmaradnak, a jelzőfájl `.v2-migrated`).

`manifest.json`:
```json
{
  "id": "editor",
  "name": "Jegyzet",
  "icon": "📝",
  "version": "0.1.0",
  "abi": 1,
  "entry": "app.wasm",
  "window": { "width": 720, "height": 480 }
}
```

Új app telepítése: a mappáját be kell másolni az `apps/` alá, aztán
újratölteni a lapot (vagy megnyomni a „Frissítés” gombot).

## 3. ABI v1

> A `tz_` előtag és a `"tz"` importmodul a projekt korábbi nevéből
> (Tarisznya) maradt. Az ABI v2 `fx_`-re vált, a host mindkettőt elfogadja
> (lásd [ABI-v2.md](ABI-v2.md)).

Minden szám little-endian, a pointerek `u32` offsetek az app memóriájában,
a szövegek UTF-8 (pointer + hossz).

### Amit az app exportál
| Export | Szignatúra | Leírás |
|---|---|---|
| `memory` | | lineáris memória |
| `tz_abi_version` | `() -> u32` | `1`-et kell visszaadnia |
| `tz_init` | `(w: u32, h: u32)` | indításkor egyszer |
| `tz_resize` | `(w: u32, h: u32)` | ablak átméretezésekor |
| `tz_frame` | `(time_ms: f64) -> u32` | képkockánként; `1` = a framebuffer változott |
| `tz_fb_ptr` | `() -> u32` | az RGBA framebuffer címe (w·h·4 bájt) |
| `tz_event` | `(kind: u32, a: i32, b: i32, c: i32)` | input esemény (lásd lent) |
| `tz_alloc` | `(len: u32) -> u32` | scratch puffer a host adatainak |
| `tz_text` | `(ptr: u32, len: u32)` | beillesztett szöveg (a `tz_alloc`-olt pufferből) |

A `tz_fb_ptr`-t minden képkockánál újra kell kérdezni, mert az átméretezés
és a memórianövekedés áthelyezheti a puffert. A `tz_resize` visszatérésekor
a framebuffernek már az új méretűnek kell lennie: a host átméretezés után
akkor is kiteszi, ha a `tz_frame` 0-t ad vissza.

### Események (`tz_event`)
| kind | név | a | b | c |
|---|---|---|---|---|
| 1 | KEY_DOWN | billentyűkód (lásd lent) | Unicode kódpont vagy 0 | módosítók |
| 2 | MOUSE_DOWN | x | y | gomb (0 bal, 1 közép, 2 jobb) |
| 3 | MOUSE_UP | x | y | gomb |
| 4 | MOUSE_MOVE | x | y | lenyomott gombok bitmaszkja |
| 5 | WHEEL | dx | dy | – |
| 6 | FOCUS | 1 fókusz / 0 elvesztés | – | – |
| 7 | FS_CHANGED | – | – | – (pl. drag&drop után) |
| 8 | MOUSE_LEAVE | – | – | – |

Módosítók: `1` Ctrl/Cmd, `2` Shift, `4` Alt.
Billentyűkódok: Backspace 8, Tab 9, Enter 13, Escape 27, PageUp 33,
PageDown 34, End 35, Home 36, Left 37, Up 38, Right 39, Down 40,
Delete 46; nyomtatható karakternél 0 (ilyenkor `b` a karakter).

### Amit a host ad (import modul: `"tz"`)
| Import | Szignatúra | Leírás |
|---|---|---|
| `log` | `(ptr, len)` | konzolra ír |
| `now_ms` | `() -> f64` | Unix-idő ms-ban |
| `tz_offset_min` | `() -> i32` | helyi időzóna eltolása percben (Budapest télen +60) |
| `set_title` | `(ptr, len)` | ablakcím |
| `clipboard_set` | `(ptr, len)` | vágólapra másol |
| `fs_list` | `(dst, cap) -> i32` | `\n`-nel elválasztott relatív útvonalak; a teljes hosszt adja vissza (ha > cap, újra kell hívni nagyobb pufferrel) |
| `fs_size` | `(path, plen) -> i32` | méret bájtban, vagy −1 |
| `fs_read` | `(path, plen, dst, cap) -> i32` | beolvasott bájtok száma, vagy −1 |
| `fs_write` | `(path, plen, src, len) -> i32` | 0 ok, <0 hiba |
| `fs_delete` | `(path, plen) -> i32` | 0 ok, <0 hiba |
| `quit` | `()` | az app bezárja a saját ablakát |
| `host_frame_ms` | `() -> f64` | a host CPU-ideje az előző képkocka kirajzolására (méréshez) |

### Mesh mód (opcionális, D7)

Az app pixelek helyett háromszögeket ad át, a host pedig WebGL2-vel rajzolja
ki őket. Minden új export opcionális; ha egy app egyiket sem exportálja,
framebuffer-módban fut, mint eddig.

| Export | Szignatúra | Leírás |
|---|---|---|
| `tz_render_modes` | `() -> u32` | bitmaszk: `1` framebuffer, `2` mesh |
| `tz_set_mode` | `(mode: u32)` | a host választása (`1` vagy `2`); a `tz_init` után hívja |
| `tz_set_scale` | `(dpr: f32)` | eszközpixel-arány; a `tz_init` után és minden változáskor hívja |
| `tz_cmd_ptr` | `() -> u32` | a képkockapuffer címe |
| `tz_cmd_len` | `() -> u32` | a képkockapuffer hossza bájtban |

**Sorrend:** `tz_init` → `tz_set_scale` → `tz_set_mode` → `tz_frame`. A
képkockapuffer egy `tz_frame` (amely 1-et adott vissza) vagy egy `tz_resize`
után érvényes, egészen az appba irányuló következő hívásig. A host minden
ilyen puffert feldolgoz, mielőtt újra hívná az appot, mert a puffer
textúrafeltöltést is hordozhat; ezt az app feltételezheti. Ugyanazt a puffert
a host többször is kirajzolhatja (pl. kontextusvesztés után), ezért a
textúraparancsoknak ismételve is ugyanazt az eredményt kell adniuk.

**Koordináták:** az események és a `tz_init`/`tz_resize` méretei mindkét
módban logikai (CSS) pixelben érkeznek. Mesh módban a csúcspontok és a
clip-téglalapok is logikai pixelben vannak, a skálázást a host végzi.
Framebuffer-módban a skála mindig 1.

**Képkockapuffer** (little-endian, minden mező 4 bájtra igazítva):

```
fejléc (24 bájt)
  u32 magic        0x314D5846 ("FXM1")
  u32 n_tex_cmds
  u32 n_draws
  u32 n_vertices
  u32 n_indices
  u32 clear_color  RGBA8, előszorzott (a framebufferrel azonos bájtsorrend)
textúraparancsok (n_tex_cmds db, egymás után)
  SET:  u32 1, u32 id, u32 x, u32 y, u32 w, u32 h, u32 flags, majd w·h·4 bájt RGBA8 (előszorzott)
        flags bit 0: folt (x, y érvényes, a textúrának már léteznie kell); bit 1: lineáris szűrés
  FREE: u32 2, u32 id
rajzolások (n_draws × 28 bájt)
  f32 clip_x0, clip_y0, clip_x1, clip_y1, u32 tex_id, u32 index_offset, u32 index_count
csúcspontok (n_vertices × 20 bájt)
  f32 x, y, u, v, u32 color (RGBA8, előszorzott)
indexek (n_indices × u32), a közös csúcspontlistába mutatnak
```

A keverés előszorzott alfával, gamma-térben történik (`ONE, ONE_MINUS_SRC_ALPHA`),
ugyanúgy, mint a szoftveres raszterizálóban, így a két út képe pixelre egyezik.

## 3.1 Futtatás Workerben (D10)

### Szerepek
- **Főszál (host.js):** ablakok, bemenet, rajzolás (WebGL2 vagy 2D), a lemez
  (File System Access API), engedélyek, a `files/` műveletek, a párbeszédablakok,
  a `data/` VFS lemezre ürítése, és a képkockák ütemezése (`requestAnimationFrame`).
- **Worker (worker.js):** a wasm-példány, az importok, a `data/` és a `system/`
  másolata, a `files/` kérések azonosítói és kész eredményei.

### Indulás
1. A főszál lefordítja a modult, beolvassa a `data/<id>/` mappát, és elindítja a
   Workert.
2. `init` üzenet: modul, ablakméret, `data/` tartalma, `system/` tartalma
   (megosztott, csak olvasható másolat), engedélyszint, az ablak fájlengedélyei,
   és a fájltársítások kiterjesztései (az `open_with` szinkron válaszához).
3. A Worker példányosít, ellenőrzi az ABI-verziót, meghívja az `init`-et, és
   `ready` üzenetben visszaküldi a megjelenítési módokat és azt, hogy mely
   opcionális exportok vannak (`open`, `set_scale`, `set_mode`, …).
4. A főszál kiválasztja a módot (WebGL2-próba csak itt lehetséges), és `mode`
   üzenettel közli.

### Képkockák és visszanyomás
- A főszál minden `requestAnimationFrame`-nél küld egy `frame` üzenetet
  (`t`, és az előző kirajzolás ideje a `host_frame_ms`-hez), de csak akkor, ha
  az előzőre már megjött a válasz: egy ablaknak egyszerre legfeljebb egy kérése
  lehet úton. Egy lassú app így nem gyűjt fel sort, csak ritkábban rajzol.
- A Worker minden `frame`-re válaszol: `output` a puffert viszi, ha változott a
  kép, különben csak a „nincs változás” jelzést.
- **Átméretezés:** `resize` → a Worker meghívja a `resize`-t, és azonnal
  visszaküldi az új méretű képkockát (az ABI előírása szerint). A főszál a
  vászon méretét csak ezzel a képkockával együtt állítja át, így nincs üres
  vagy torzított villanás.

### Üzenetek
| Irány | Üzenet | Tartalom |
|---|---|---|
| fő → W | `init` | modul, méret, `data/`, `system/`, engedélyek, társítások |
| fő → W | `mode` | megjelenítési mód és méretarány |
| fő → W | `resize`, `frame` | méret; idő és `host_frame_ms` |
| fő → W | `event`, `text`, `open` | bemeneti esemény; beillesztett szöveg; „Megnyitás ezzel” |
| fő → W | `done` | egy `files/` kérés vagy párbeszédablak eredménye (azonosító, állapot, bájtok) |
| fő → W | `data`, `grant` | fájl behúzva az ablakra (`data/`); új fájlengedély |
| W → fő | `ready` / `fail` | exportok és módok / betöltési hiba |
| W → fő | `output` | mesh-puffer vagy képpontok, méret, változott-e |
| W → fő | `write`, `delete` | `data/` változás, a főszál írja lemezre |
| W → fő | `request` | `files/` művelet vagy párbeszédablak a Worker azonosítójával |
| W → fő | `title`, `clipboard`, `open_with`, `quit`, `log` | a mostani importok megfelelői |
| W → fő | `crash` | trap vagy panic, az utolsó `PANIC:` sorral |

A `files/` műveletek végrehajtása (jogosultság-ellenőrzés, lemez, lomtár,
megerősítés) változatlanul a főszálon történik; a Worker csak továbbítja a
kérést, és a `done` üzenet után a mostani `FILES_DONE` eseménnyel szól az
appnak. A fájlengedélyek változását (párbeszédablak, „Megnyitás ezzel”,
áthelyezés) a főszál `grant` üzenettel tükrözi a Workerbe.

### Leállítás és hibák
- **Bezárás:** a főszál kiírja a függő `data/` írásokat, majd `terminate()`.
- **Trap / panic:** a Worker `crash` üzenetet küld, a főszál a mostani
  „Az app leállt” jelzést mutatja.
- **Lefagyás:** lásd D10, lefagyásfigyelő.

### Tesztelés
- A mostani host-tesztek változatlanul futnak Workerrel is.
- Új szonda-app, amely egy eseményre végtelen ciklusba fut: a másik ablaknak
  közben is rajzolnia kell, és meg kell jelennie a „nem válaszol” jelzésnek;
  a Bezárás után az app eltűnik, a már elküldött `data/` írások lemezen vannak.
- Indítás `file://` alól is (Blob URL-es Worker).
- Átméretezés közben nincs üres képkocka.
- A tartalék út (Worker nélkül) ugyanazokon a teszteken megy át.
- Élesben (nálad): fps és képkockaidő Workerrel és nélküle, egui-próbával.

## 4. Rust SDK (`fluxos-sdk`)

```rust
use fluxos_sdk::prelude::*;

struct Hello;
impl App for Hello {
    fn new(_ctx: &mut Ctx) -> Self { Hello }
    fn frame(&mut self, ctx: &mut Ctx) {
        ctx.canvas.clear(theme::BG);
        ctx.canvas.text(20, 20, "Szia, FluxOS!", 18.0, theme::FG);
    }
}
fluxos_sdk::app!(Hello);
```

- `Canvas`: téglalap, keret, vonal, szöveg (antialiasolt, glyph-cache), kép-blit.
- `Input`: egér állapota, a képkocka eseményei, billentyűk, beillesztett szöveg.
- `ui`: immediate-mode gomb, szövegmező, lista.
- `fs`: `list()`, `read()`, `read_string()`, `write()`, `delete()`.
- `time`: helyi dátum/idő a `now_ms` és a `tz_offset_min` alapján.
- Natívan (nem wasm célra) a `sys` réteg memóriabeli stub, így az app
  logikája `cargo test`-tel tesztelhető.

## 5. Ütemterv (javaslat)
- **v1 (ez):** host, ABI, SDK, három app.
- **v1.1:** HiDPI (devicePixelRatio), kurzorformák, vágólap-olvasás.
- **v2:** appok Workerben (D10, 3.1 fejezet), hogy egy lefagyó app ne vigye
  magával a lapot; natív host `wasmtime`-mal.
- **v3:** appok közötti fájlmegosztás (közös `shared/` mappa, engedélykéréssel).
- **Az office után:** globális nyelvválasztás (magyar, angol, német, francia)
  és Beállítások app: lásd D13 és 5.3.

## 5.1 Táblázat

### Adatmodell
- `Workbook { sheets }`, `Sheet { name, cells, col_widths, row_heights, frozen }`.
- A cellák ritka tárolásban (`BTreeMap<(sor, oszlop), Cell>`), így egy nagy, de
  hézagos tábla sem foglal sok memóriát.
- `Cell { input, value, style }`: `input` az, amit a felhasználó beírt
  („=SZUM(A1:A3)” vagy „12,5”), `value` a kiszámolt érték (szám, szöveg,
  logikai, hiba, üres).
- Stílus (részhalmaz): félkövér, dőlt, vízszintes igazítás, háttérszín,
  számformátum (általános, tizedesjegyek, százalék, dátum, pénznem „Ft”).

### Képletmotor
- Műveletek: `+ - * / ^ & %`, összehasonlítás, `A1`, `$A$1`, `A1:B5`,
  `Munka2!A1`.
- Függvények az első körben (magyar / angol név):

  | Csoport | Függvények |
  |---|---|
  | Matematika | SZUM/SUM, ÁTLAG/AVERAGE, MIN, MAX, KEREKÍTÉS/ROUND, ABS, GYÖK/SQRT, HATVÁNY/POWER, MARADÉK/MOD, INT, SZUMHA/SUMIF |
  | Számlálás | DARAB/COUNT, DARAB2/COUNTA, DARABTELI/COUNTIF |
  | Logika | HA/IF, ÉS/AND, VAGY/OR, NEM/NOT, HAHIBA/IFERROR |
  | Szöveg | ÖSSZEFŰZ/CONCATENATE, HOSSZ/LEN, BAL/LEFT, JOBB/RIGHT, KÖZÉP/MID, NAGYBETŰS/UPPER, KISBETŰ/LOWER, KIMETSZ/TRIM |
  | Dátum | MA/TODAY, MOST/NOW, DÁTUM/DATE, ÉV/YEAR, HÓNAP/MONTH, NAP/DAY |
  | Keresés | FKERES/VLOOKUP |

- **Újraszámolás:** függőségi gráf alapján csak az érintett cellák számolódnak
  újra. A fordított index (melyik képlet melyik cellát olvassa) csak akkor épül
  újra, ha egy képlet változik; a legfeljebb 64 cellás tartományok cellánként,
  a nagyobbak tartományként kerülnek bele. Körkörös hivatkozásnál a cella `#KÖR!` hibát kap.
- **Hibák** a felületen magyarul: `#ZÉRÓOSZTÓ!`, `#NÉV?`, `#ÉRTÉK!`, `#HIV!`,
  `#HIÁNYZIK`. A fájlba a szabványos angol kódok kerülnek.
- **Ismeretlen függvény** egy beolvasott fájlban: a képlet szövegként megmarad,
  az érték `#NÉV?`, és az eredeti fájlban tárolt utolsó érték is megmarad
  mellette.
- **Kiszámolt értékek a fájlban:** mentéskor a képletek eredménye is bekerül
  az `.xlsx`-be, így más program újraszámolás nélkül is mutatja.

### Felület
- **Rács:** saját rajzolású, csak a látható sorok és oszlopok rajzolódnak ki,
  így egy 100 000 cellás tábla is gördülékeny.
- **Fejlécek és szerkesztősáv:** oszlop- és sorfejléc, felül cellanév-mező és
  képletsor, alul munkalapfülek.
- **Billentyűk:**
  - nyilak, Tab és Enter a mozgáshoz;
  - Shift a kijelöléshez;
  - F2 vagy gépelés a szerkesztéshez, Esc a megszakításhoz, Delete a törléshez;
  - Ctrl+Z/Y a visszavonáshoz és újra.
- **Vágólap:** Ctrl+C/X/V tabulátorral tagolt szövegként, így Excelből vagy
  LibreOffice-ból be lehet illeszteni, és oda is ki lehet másolni.
- **Méretezés:** az oszlopszélesség a fejléc szélének húzásával állítható.
- **Formázás:** eszköztár a félkövérhez, dőlthöz, igazításhoz, háttérszínhez és
  a számformátumhoz.
- **Kitöltés (T3):** a kijelölés jobb alsó sarkán lévő fogantyút négy irányba
  lehet húzni; Ctrl+D lefelé, Ctrl+R jobbra tölt a kijelölés első sorából
  (oszlopából).
  - két vagy több szám: számtani sorozat folytatódik; egy szám másolódik;
  - dátum: naponként lép;
  - számra végződő szöveg továbbszámol („Tétel 1” → „Tétel 2”, a vezető nullák
    megmaradnak); más szöveg ismétlődik;
  - a képletek hivatkozásai eltolódnak, mint másolásnál.
- **Rendezés (T3):** növekvő vagy csökkenő, a kurzor oszlopa szerint. Egy
  kijelölt cellánál a körülötte lévő kitöltött blokkot rendezi. Fejlécnek számít
  az első sor, ha félkövér, vagy csak szöveg, miközben alatta más is van.
  - sorrend: szám < szöveg < logikai < hiba, az üres mindig a végére;
  - magyar ábécé: ö/ő az o után, ü/ű az u után, a cs, dz, dzs, gy, ly, ny, sz,
    ty, zs egy betű; az ékezet csak döntetlennél számít (`collate.rs`);
  - stabil rendezés, egy visszavonási lépés; az áthelyezett sorok képletei
    eltolódnak, mint az Excelben.
- **Rögzítés (T3):** a kurzor fölötti sorok és a tőle balra lévő oszlopok helyben
  maradnak (A1-en az első sor). Az `.xlsx` `<pane state="frozen">` elemébe
  mentődik, és onnan olvasódik.

### Szakaszok
1. **T1:** közös office-réteg (ZIP, XML), adatmodell, képletmotor, rács és
   szerkesztés, `.xlsx` olvasás és írás.
2. **T2:** `.ods` olvasás, `.csv` be és ki, formázás, figyelmeztetés a nem
   kezelt elemekre.
3. **T3:** finomítás: kitöltés húzással, rendezés, rögzített sorok, nagy
   fájlok mérése.

### Méret és teljesítmény
- **Méretkeret:** a Táblázat legfeljebb kb. 0,5 MB-tal legyen nagyobb a többi
  egui-appnál (a ZIP és az XML kódja kicsi, a tömörítő már most is benne van a
  képkezelés miatt).
- **Sebesség:** egy 100 000 cellás fájl 2 másodpercen belül nyíljon meg.
- **Mérés** (`cargo run --release -p fluxos-sheet --example bench`, natív;
  20 000 sor × 5 oszlop, 40 000 képlet; a wasm kb. 2× lassabb):

  | Lépés | Idő |
  |---|---|
  | `.xlsx` írás (814 KB) | 245 ms |
  | `.xlsx` olvasás újraszámolással | 303 ms |
  | teljes újraszámolás | 38 ms |
  | szerkesztés (kész indexszel) | < 1 ms |
  | szerkesztés a tábla tetején (20 000 függő képlet) | 27 ms |
  | rendezés 20 000 sor, szöveg szerint | 300 ms |

### Tesztelés
- **Képletmotor:** egységtesztek függvényenként, hibákkal és körkörös
  hivatkozással.
- **Mintafájlok:** `openpyxl`-lel (`.xlsx`) és `odfpy`-val (`.ods`) készülnek.
  Amit a Táblázat ment, azt `openpyxl` és LibreOffice is visszaolvassa: a
  LibreOffice parancssorból `.csv`-be alakítja, és ezt összevetjük a várt
  értékekkel.
- **Képernyőképek:** natív rendereléssel, mint a többi appnál.

### Számfelismerés (javítva)
- Szóköz csak ezres tagolásként számít („1 234 567”: az első csoport 1–3, a
  többi pontosan 3 számjegy); minden más szóközös bevitel szöveg, így a
  telefonszám („+36 30 123 4567”, „06 30 123 4567”) is.
- A vezető nullás, többjegyű egész szöveg marad („0042”, „06301234567”): kód,
  a nulla elveszne. A „0”, a „0,25” és a „+36301234567” szám. A CSV-import
  ugyanígy kezeli a vezető nullákat.

## 5.2 Dokumentum

### Adatmodell
- `Doc { blocks }`: a `Block` bekezdés vagy táblázat (D2a). Táblázat: `widths` (twip) és sorok, minden cellában saját bekezdések
  (táblázatba ágyazott táblázat nincs). Minden táblázat után van bekezdés.
- `Para { style, align, runs }`: a stílus normál, címsor 1–3, felsorolás vagy
  számozott lista (szinttel); a `runs` azonos formázású szövegdarabok
  (félkövér, dőlt, aláhúzott, áthúzott, méret, szín, fontnév).
- Pozíció: folyam (a fő szöveg vagy egy cella), bekezdés, karakter. Ha a
  kijelölés kilép a cellából, a fő szöveg szintjére emelkedik, és ott a
  táblázat egy egység (`Span`: (t, 0) előtte, (t, 1) utána). Így minden
  művelet egy folyamon belül marad. A szerkesztés néhány alapművelet
  (beszúrás, törlés tartományban, bekezdés szétvágása, formázás tartományra),
  a visszavonás a dokumentum előző állapotát tárolja lépésenként, gépelésnél
  összevonva.

### Felület (D1)
- **Lap:** A4 szélesség, 2,5 cm margó, 100%-os nagyítás; bekezdésenként egy
  galley, a térköz a stílusból jön (pont × 96/72 képpont).
- **Félkövér:** a rendszerfontok közt nincs félkövér változat, ezért a
  félkövér részeket egy második galley rajzolja újra, 0,6 képponttal eltolva
  (ugyanaz a tördelés, a nem félkövér szakaszok átlátszók).
- **Billentyűk:** nyilak, Ctrl+nyíl (szavanként), Home/End (sor), Ctrl+Home/End,
  PageUp/Down, Shift a kijelöléshez; Enter új bekezdés (üres listaelemen
  kilép a listából), Shift+Enter sortörés; Tab/Shift+Tab listaszint;
  Backspace listaelem elején előbb a szintet, aztán a listát veszi le;
  Ctrl+B/I/U, Ctrl+L/E/R/J igazítás, Ctrl+Alt+1–3 címsor, Ctrl+Alt+0 normál,
  Ctrl+Shift+L felsorolás, Ctrl+A, Ctrl+Z/Y, Ctrl+C/X/V sima szövegként.
- **Egér:** kattintás, Shift+kattintás, húzás, dupla kattintás (szó), tripla
  kattintás (bekezdés).
- **Formázás kijelölés nélkül:** a következő gépelésre vonatkozik (mint a
  Wordben), a kurzor elmozdításáig.

### Felület (D2a)
- **Táblázat menü:** beszúrás (sor × oszlop), sor fölé/alá, oszlop
  balra/jobbra (a szomszéd szélességét felezi), sor, oszlop, táblázat törlése.
  Tab a következő cellát jelöli ki (az utolsóban új sort ad), Shift+Tab az
  előzőt; a nyilak olvasási sorrendben lépnek be és ki. A Backspace és a
  Delete nem lép át cellahatáron; táblázat utáni bekezdés elején a Backspace a
  táblázat utolsó cellájába visz.
- **Keresés és csere:** Ctrl+F, Ctrl+H; kis- és nagybetűt nem különböztet, a
  találatok sárgán, Enter/Shift+Enter a következő/előző; „Mindet” egy
  visszavonási lépés, a csere az eredeti szöveg formázását kapja.
- **Formázott beillesztés:** a másolt rész blokkjait az app megjegyzi; ha a
  beillesztett szöveg ugyanaz, formázással és táblázatokkal kerül vissza
  (cellába a táblázat bekezdésekként), máskülönben sima szövegként.
- **.docx:** `w:tbl` olvasás és írás (`TableGrid` stílus rácsvonalakkal,
  `gridCol` szélességek). Az egyesített cellák külön cellaként jelennek meg,
  ezt a sáv jelzi.

### Képek (D2b)
- **A kép egy karakter a szövegben** (`Run.image`, a szövegben U+FFFC), mint a
  Word szövegbe illesztett képe: a kurzor, a kijelölés, a törlés, a
  visszavonás és a másolás külön kód nélkül működik rá, táblázatcellában is.
  Szöveg körüli (lebegő) kép nincs: az ilyen a szövegben jelenik meg, és a sáv
  jelzi. Az eredeti fájl bájtjai megmaradnak, mentéskor változatlanul
  kerülnek a `word/media`-ba (egy kép egyszer, akárhányszor szerepel).
- **Tördelés:** a kép egy apró, átlátszó „betű”, amely elé a kép szélessége
  betűközként kerül, a sor magassága a kép magassága. Az egui a betűközt a
  sor elején elhagyja, ezért a tördelőnek átadott szövegben minden kép előtt
  egy nulla szélességű jel áll; a `Laid` fordít a dokumentum és a galley
  karakterszámozása között. A képet a helyére textúraként rajzoljuk
  (egyszer dekódolva, legfeljebb 1200 képpontra kicsinyítve).
- **Beszúrás:** „Kép…” (PNG, JPEG), természetes méretben, legfeljebb a
  szövegszélességig; az oldalra fordított telefonfotót (EXIF-tájolás) előbb
  álló helyzetbe fordítja és újrakódolja.
- **Közös képréteg:** a PNG/JPEG kódolás és dekódolás, az EXIF-tájolás és a
  forgatások a `media/` crate-be (`fluxos-media`) kerültek a Fotóból; a Fotó
  ezeket újra exportálja, a szűrői és a vágás nála maradtak.

### .odt olvasás (D2b)
- Cím és címsorok (`text:h`, stílusnév vagy vázlatszint), bekezdések
  igazítással, felsorolás és számozott lista a listastílus szerint, szintekkel;
  a karakterformázás az automatikus stílusokból (`text:span`, a bekezdés
  automatikus stílusa); szóközök (`text:s`), tabulátor, sortörés; táblázatok
  oszlopszélességgel; képek (`draw:frame`/`draw:image`).
- A nem kezelt elemek (élőfej és élőláb, lábjegyzet, megjegyzés, követett
  változás, rajz, egyesített cella…) a sávban jelennek meg. Mentés .docx-be.

### Oldalak, szószám, sebesség (D3)
- **Lapokra tördelés:** A4-es lapok 24 képpontos szürke réssel. A tördelés
  után a lap aljára nem férő sor és a bekezdés további sorai a következő lapra
  kerülnek: a galley egy másolatában a sorok függőleges helyét toljuk el, így a
  kurzor, a kattintás és a kijelölés változatlanul a galleyből számol.
  Táblázatnál a sor egészben megy át. Mint a Word alapbeállításában: nincs
  egyedül maradt első vagy utolsó sor (árva/özvegy), a címsor a következő
  bekezdéssel együtt marad, lap tetején nincs térköz előtte.
- **Kézi oldaltörés:** Ctrl+Enter; `Para.page_break`, a .docx-ben
  `pageBreakBefore` (olvasáskor a `<w:br w:type="page"/>` is, ami a bekezdést
  ketté is vághatja), az .odt-ben `fo:break-before="page"`. A törés utáni
  bekezdés elején a Backspace előbb a törést veszi ki.
- **Állapotsor:** aktuális oldal / összes, szó- és karakterszám (a kijelölésé
  is); gépelés közben legfeljebb 0,4 másodpercenként számolódik újra.
- **Gyorsítás:** (1) ha a dokumentum nem változott, nincs újratördelés (a
  tördelés nem függ a görgetéstől); (2) bekezdésenkénti gyorsítótár a kinézet
  hash-e szerint (szöveg, formázás, stílus, listajel, hely, szélesség), így
  változáskor csak a módosult bekezdés tördelődik újra, a lapokra osztás pedig
  egy gyors ciklus a sorokon; (3) a szószám a bekezdéseken helyben számol,
  szöveg összerakása nélkül.
- **Mérés** (`cargo run --release -p fluxos-writer --example bench`, natív;
  1500 bekezdés, 60 címsor, 25 táblázat, 164 oldal; a wasm kb. 2× lassabb):

  | Lépés | Idő |
  |---|---|
  | `.docx` írás / olvasás | 10 ms / 8 ms |
  | első képkocka (teljes tördelés) | 27 ms |
  | változatlan dokumentum: tördelés | 0 ms |
  | gépelés: szerkesztés + tördelés | 1–1,5 ms |
  | képkocka, 164 oldal / ugyanaz a képernyő 1 oldallal | ~11 ms / ~11 ms (a natív mérőkörnyezet szoftveres raszterezése; a böngészőben WebGL rajzol) |
  | keresés a teljes dokumentumban | 6–8 ms |
  | teljes szószám | 3–5 ms |

### Szakaszok
1. **D1 (kész):** adatmodell, szerkesztőnézet (gépelés, kurzor, kijelölés,
   visszavonás, vágólap sima szövegként), bekezdésstílusok, karakterformázás,
   listák, `.docx` olvasás és írás.
2. **D2a (kész):** blokkmodell, táblázatok, keresés és csere, formázott
   beillesztés. **D2b (kész):** képek, közös képréteg, `.odt` olvasás.
3. **D3 (kész):** oldalnézet oldaltörésekkel, szószám, gyorsítás nagy
   dokumentumokra (100+ oldal), mérés.

### Dokumentumfontok (kész)
- A `system/fonts`-ban a Liberation 2.1.5 hat fájlja (Sans, Serif, Mono,
  normál és félkövér; SIL OFL, `Liberation-LICENSE.txt`), 2,2 MB. A
  `fonts.conf` `doc-sans`, `doc-sans-bold`, `doc-serif`, `doc-serif-bold`,
  `doc-mono`, `doc-mono-bold` családokat ad, Ubuntu/Hack tartalékkal.
- Csak az az app tölti be őket, amelyik kéri (`fonts::with_document_fonts`,
  most a Dokumentum); a többi app az eddigi két családot kapja, és az SDK
  ezentúl csak a családokban megnevezett fájlokat olvassa be, nem a mappa
  összes fontját.
- A dőlt változatot továbbra is az egui állítja elő.

### Tesztelés
- Mintafájlok `python-docx`-szel; amit a Dokumentum ment, azt `python-docx` és
  LibreOffice is visszaolvassa (LibreOffice parancssorból szöveggé alakítja).

## 5.3 Nyelvesítés

### Szakaszok
1. **N1 (kész):** a beállítások ABI-ja (`settings_set`, `SETTINGS_CHANGED`,
   `system:settings`), a fordítási keret az egui-SDK-ban (`i18n`: `t`, `tf`,
   katalógusok, teljességi teszt), a nagyítás, a host szövegei
   (`host/i18n.js`, az appnevek a manifest `names` mezőjéből), a Beállítások
   app (nyelv, felület mérete, névjegy a fontlicencekkel), próbaként a
   Számológép.
2. **N2 (kész):** a többi app szövegei (Jegyzet, Naptár, Fotó, Fájlkezelő,
   Táblázat, Dokumentum), a fájlhibák (`FileErrorText::text`, az SDK
   `Error::message`-e magyar kulcs marad), a megnyitott fájlok nem kezelt
   elemeinek listája, a képlet-elemző hibaüzenetei, a magyar ünnepnapok neve,
   a félkövér/dőlt gombok betűi (B/I, F/K, G/I). Ami adat, az nem változik: a
   mappák neve a meghajtón (Jegyzetek, Képek), a `-szerk` utótag, az .ics és
   az office-fájlok tartalma. Az egui-spike fejlesztői próbaapp, nincs fordítva.
   A képernyőképek bármelyik nyelven: `FLUXOS_LANG=de cargo run -p
   fluxos-<app> --example shot -- build/de`.
3. **N3 (kész):** a nyelvfüggő működés, közös helyen: `fluxos_egui::locale`
   (tizedesjel, ezres tagolás, hónap- és napnevek, dátumformák, dátum
   beolvasása, dátumtartomány). Minden függvény kifejezetten megkapja a nyelvet.
   - Magyar: „2026. december 11.”, „2026. 12. 11.”, „1 234,5”; brit angol:
     „11 December 2026”, „11/12/2026”, „1,234.5”; német: „11. Dezember 2026”,
     „11.12.2026”, „1.234,5”; francia: „11 décembre 2026”, „11/12/2026”,
     „1 234,5”. A hét mindenhol hétfővel kezdődik, az idő 24 órás.
   - Táblázat: a képletnyelv (függvénynevek, IGAZ/HAMIS, hibakódok,
     tizedesjel, elválasztó) a német és a francia Excel neveit követi, angolul
     az Excel eredeti neveit; az angol nevek beíráskor minden nyelven
     működnek. A fájlba továbbra is a szabványos angol alak kerül. A
     körhivatkozás jelölése (#KÖR!, #CIRC!, #ZIRKEL!) csak a képernyőn
     látszik, fájlban #VALUE!. Számok és dátumok beírása és megjelenítése a
     nyelv szerint; az ISO dátum (2026-12-11) mindenhol működik. Rendezés:
     magyarul a magyar ábécé, máshol az ékezetek csak döntetlennél számítanak
     (é az e-vel, ä az a-val, ß mint ss). Új munkalap: Munka1, Sheet1,
     Tabelle1, Feuil1.
   - Számológép: a tizedesjel a nyelvé (a vessző és a pont mindig olvasható,
     így a korábbi előzmények is), a tagolás keskeny szóköz marad.
   - Naptár: címek, napnevek, rövidítések, emlékeztetők dátuma. A
     szerkesztőablak dátummezője ISO marad.
   - Fájlkezelő: méret és módosítás ideje; Dokumentum: szószámláló tagolása.
   - Nem változik: a „Ft” pénznemformátum, a magyar ünnepnapok köre, a
     fájlformátumok.

### Nagyítás
- Az SDK a `zoom` szerint állítja az egui `zoom_factor`-át, és a futtatókörnyezet
  a képernyőméretet és az egér koordinátáit ezzel osztva adja át (az egui a
  méretet pontokban várja; mérve: mindig a leosztott méretet kell adni, váltáskor is).

### Tesztelés
- Appokként `every_text_is_translated` (a forráskód `t("…")`/`tf("…")` szövegei
  mindhárom nyelvben megvannak, és nincs fölösleges sor).
- A host-tesztben (`tests/host_test.py`) a `v2s` próbaapp a `system:settings`
  engedéllyel: engedélykérés, írás a meghajtóra, a többi app értesítése,
  elutasítás engedély nélkül és rossz értékre, a host felületének és az
  appneveknek az átváltása.
