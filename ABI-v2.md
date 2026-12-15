# FluxOS ABI v2 — specifikáció

A v2 a v1-re épül. Minden, ami itt nincs másképp leírva, a v1 szerint működik
(ARCHITECTURE.md, 3. fejezet, mesh móddal együtt). Újdonságok:

1. `fx` előtag és `"fx"` importmodul (a `tz` helyett),
2. közös dokumentumtér (`files/`) engedélyekkel,
3. aszinkron fájl-API a közös térre,
4. rendszer-fájlválasztó és „Megnyitás ezzel”,
5. közös, csak olvasható rendszerfájlok (pl. fontok).

## 1. Elnevezés és kompatibilitás

- Egy v2-es app az exportjait `fx_`, az importjait a `"fx"` modulból veszi.
  Az `fx_abi_version()` értéke `2`.
- A host a modul exportjaiból dönti el a verziót: ha van `fx_abi_version`,
  az app v2-es; ha `tz_abi_version`, akkor v1-es. A v1-es appok változatlanul
  futnak: a host ugyanazokat a függvényeket a `"tz"` modulban is felkínálja.
- Átnevezések (a jelentés nem változik): minden `tz_*` export → `fx_*`;
  import `tz_offset_min` → `utc_offset_min`. A többi import neve marad.
- A manifestben `"abi": 2`.

## 2. Mappák a meghajtón

```
FluxOS/
├── index.html, gl.js, host.js, host.css
├── system/            rendszerfájlok (csak olvasható az appoknak)
│   ├── fonts/         közös betűkészletek (.ttf, .otf)
│   ├── settings.json  rendszerbeállítások: nyelv, felület mérete (a host írja, lásd 9.)
│   └── grants.json    a felhasználó által megadott engedélyek (a host írja)
├── apps/<id>/         appok
├── data/<id>/         az appok saját adatai (v1 szerint, szinkron)
└── files/             a felhasználó dokumentumai (közös tér)
    └── .lomtar/       lomtár
```

## 3. Manifest

```json
{
  "id": "writer",
  "name": "Szöveg",
  "icon": "icon.svg",
  "version": "0.1.0",
  "abi": 2,
  "entry": "app.wasm",
  "window": { "width": 900, "height": 620 },
  "permissions": ["files:read", "files:write"],
  "handles": [{ "ext": ["odt", "docx", "txt"], "name": "Szöveges dokumentum" }]
}
```

- `icon`: emoji vagy egy fájl az app mappájában (`.svg`/`.png`).
- `names` (opcionális): az app neve a többi felületi nyelven, pl.
  `{"en": "Spreadsheet", "de": "Tabelle", "fr": "Tableur"}`; a host az asztalon,
  a tálcán és az ablak címében ezt mutatja (ha az app maga nem állít címet).
- `category` (opcionális): melyik csoportban legyen az asztalon: `office` (Iroda),
  `organize` (Szervezés), `files` (Fájlok), `media` (Olvasás és média), `system`
  (Rendszer). Ismeretlen vagy hiányzó érték: a végén álló „Egyéb” csoport. A
  csoportokon belül az appok a lefordított nevük szerint ábécérendben állnak.
- `permissions` (mind opcionális, egymásra épülnek):
  - `files:read`: olvasás, listázás, adatlekérés a teljes `files/` alatt;
  - `files:write`: emellett írás, mappa létrehozása, áthelyezés, másolás;
  - `files:manage`: emellett lomtárba helyezés, a lomtár ürítése, és a `.lomtar/` látható;
  - `system:settings`: a rendszerbeállítások módosítása (`settings_set`, lásd 9.); a
    Beállítások app kéri. Külön kérdezi a host, és külön kerül a `grants.json`-ba.
  - `files:export`: fájlok kiadása a gépre: letöltés, megnyitás és nyomtatás a
    böngészőben (`file_export`, `browser_show`, lásd 10.). Ezt is külön kérdezi a host.
  - `system:backup`: a teljes meghajtó biztonsági mentése egy zip-fájlba a gépen, és
    visszaállítás belőle (13-as és 14-es kérés, lásd 5.). A Beállítások app kéri; ezt
    is külön kérdezi a host.
- `handles`: milyen kiterjesztésű fájlokat tud megnyitni az app.
  Ha több app is ugyanazt kezeli, a felhasználó választ, és a host megjegyzi.

## 4. Engedélyek (D8)

- Ha egy app olyan engedélyt kér, amelyet még nem kapott meg, indításkor a host
  megkérdezi: **Engedélyezem**, **Csak most**, vagy **Nem**. Az „Engedélyezem”
  a `system/grants.json`-ba kerül, így a pendrive-val együtt utazik.
- Engedély nélkül is futhat az app; a tiltott kérések `-3` (DENIED) választ kapnak.
- A „Mindig ezzel nyissa meg” választás (fájltársítás) ugyanebbe a fájlba kerül:
  `{"apps": {"<id>": ["files:write"]}, "associations": {"txt": "<id>"}}`.
- **Fájlonkénti hozzáférés:** amit a felhasználó maga választ ki a
  fájlválasztóban vagy a „Megnyitás ezzel” paranccsal, azt az app az adott
  munkamenetben olvashatja és írhatja, általános engedély nélkül is.
- A `grants.json` beleegyezési napló, nem biztonsági határ a meghajtó
  tulajdonosával szemben: aki a pendrive-ot kézben tartja, át is írhatja.

## 5. Aszinkron fájl-API (közös tér)

Útvonalak: `files/`-hoz képest relatívak, `/`-rel elválasztva, a v1 szabályai
szerint (nincs `..`, nincs abszolút útvonal). A gyökér listázásához üres útvonal kell.

| Import | Szignatúra | Leírás |
|---|---|---|
| `files_request` | `(op, a_ptr, a_len, b_ptr, b_len) -> u32` | kérés indítása; a kérés azonosítóját adja vissza (soha nem 0) |
| `files_take` | `(req, dst, cap) -> i32` | a kész kérés eredményét másolja ki és felszabadítja; a teljes hosszt adja vissza (ha > cap, nagyobb pufferrel újra hívható) |

| op | Név | `a` | `b` | Eredmény | Engedély |
|---|---|---|---|---|---|
| 1 | READ | útvonal | – | a fájl bájtjai | read vagy fájlonkénti |
| 2 | WRITE | útvonal | tartalom | – | write vagy fájlonkénti |
| 3 | LIST | mappa | – | lista (lásd lent) | read |
| 4 | STAT | útvonal | – | egy listasor | read vagy fájlonkénti |
| 5 | MKDIR | útvonal | – | – | write |
| 6 | MOVE | honnan | hová | – | write |
| 7 | COPY | honnan | hová | – | write |
| 8 | TRASH | útvonal | – | az új útvonal a lomtárban | manage |
| 9 | EMPTY_TRASH | – | – | – | manage; a host előbb megerősítést kér a felhasználótól (elutasítva: `-6`) |
| 11 | ATTACH_DOWNLOADS | – | – | a csatolt mappa neve | read; a host elmagyarázza, majd a böngésző mappaválasztója nyílik meg (`startIn: downloads`). Elutasítva: `-6` |
| 12 | DETACH_DOWNLOADS | – | – | – | read; a host elfelejti a mappát, abban semmi sem változik |
| 13 | BACKUP | – | – | `<fájlnév>\n<fájlok száma>\n<bájtok>` | `system:backup`; lásd lent. Elutasítva: `-6`; 4 GB vagy 65 535 fájl fölött `-5` |
| 14 | RESTORE | – | – | `<új mappa>\n<fájlok száma>\n<visszatöltött appok>\n<kihagyott appok>\n<széf>` (az appok vesszővel; széf: `restored`, `skipped` vagy `none`) | `system:backup`; lásd lent. Elutasítva: `-6`; nem FluxOS-mentés: `-2`; csak olvasható meghajtón `-7` |
| 15 | VAULT_STATUS | – | – | `none`, `locked` vagy `unlocked` | manage (13.) |
| 16 | VAULT_CREATE | – | – | – | manage; a host kéri be a jelszót és mutatja a helyreállítási kódot. Elutasítva `-6`, ha már van: `-4` |
| 17 | VAULT_UNLOCK | – | – | – | manage; a host kéri be a jelszót (vagy a helyreállítási kódot és új jelszót). Elutasítva `-6` |
| 18 | VAULT_LOCK | – | – | – | manage |
| 19 | VAULT_PASSWORD | – | – | – | manage; a host kéri be a régi és az új jelszót. Elutasítva `-6` |
| 20 | RANGE_READ | útvonal | `<eltolás>:<hossz>` (decimális szöveg; negatív eltolás a fájl végétől számít) | a kért rész bájtjai; a fájl végénél rövidebb, utána üres | read vagy fájlonkénti; legfeljebb 16 MiB, fölötte `-2` (Z3c) |
| 10 | IMPORT | célmappa (`""` = gyökér) | a DROP esemény azonosítója (decimális szöveg) | a bemásolt legfelső elemek útvonalai, soronként | write; a bedobott fájlokat és mappákat szerkezetükkel együtt írja a célmappába, foglalt névnél „ (2)”, „ (3)”… utótaggal; egy behúzás egyszer importálható (utána `-1`) |

**Befejezés:** a host egy eseményt küld: `fx_event(9 FILES_DONE, req, status, len)`.

**A gép Letöltések mappája (`@downloads`):** a felhasználó csatolhatja (11-es
kérés) a gép Letöltések mappáját; utána a `@downloads/…` útvonalak ezt érik el,
csak olvasásra. READ, LIST és STAT működik rajta, és belőle a `files/`-ba lehet
másolni (COPY); minden más, ami a mappában vagy a mappába írna (WRITE, MKDIR,
MOVE, TRASH, COPY ide), `-7` READ_ONLY. Csatolás nélkül a `@downloads` `-1`.
A host a mappát a böngészőben jegyzi meg (IndexedDB), nem a meghajtón; másik
gépen újra csatolni kell, és ha a böngésző újra engedélyt kér, a 11-es kérés
dialógusa ezt is elintézi. A megnyitóablak a csatolt mappát második helyként
mutatja (mentésre nem).

**Biztonsági mentés és visszaállítás (13, 14):** a host előbb elmagyarázza, mi
történik, és csak a felhasználó gombnyomása után nyitja meg a böngésző mentési,
illetve megnyitási ablakát. A mentés egy tömörítés nélküli zip (UTF-8 nevek), a
host darabonként írja a fájlba, így nagy meghajtónál sem kell egyszerre a
memóriában lennie. Benne van `files/` (a lomtár nélkül), `data/` és egy rövid
`FluxOS-backup.txt`; ZIP64 nincs, ezért legfeljebb 4 GB és 65 535 fájl. A
visszaállítás semmit sem ír felül: a `files/…` bejegyzések egy új
`Visszaállítás <dátum>` mappába kerülnek (foglalt névnél „ (2)”…), a `data/<app>/…`
bejegyzések csak akkor, ha az appnak még nincsenek adatai és nem fut; a többi app
kimarad. Tömörített (deflate) zip-et is olvas, máshol készült mentéshez.

Státuszkódok: `0` OK, `-1` NOT_FOUND, `-2` INVALID_PATH, `-3` DENIED,
`-4` EXISTS, `-5` IO, `-6` CANCELLED, `-7` READ_ONLY, `-8` LOCKED (a széf zárva, lásd 13.),
`-9` NETWORK (a webhely nem érhető el, lásd 16.).

**Listaformátum:** soronként egy bejegyzés, UTF-8:
`<d|f>\t<méret bájtban>\t<módosítás, Unix ms>\t<név>\n`

**Változásértesítés:** ha a `files/` tartalma bármelyik app vagy a host miatt
változik, a `files:read` engedéllyel rendelkező appok
`fx_event(10 FILES_CHANGED, 0, 0, 0)` eseményt kapnak.

## 6. Fájlválasztó és „Megnyitás ezzel”

| Import | Szignatúra | Leírás |
|---|---|---|
| `dialog_open` | `(filter_ptr, filter_len, multi) -> u32` | megnyitás-ablak; a szűrő pl. `"odt,docx"` (üres = minden); az eredmény `\n`-nel elválasztott útvonalak |
| `dialog_save` | `(name_ptr, name_len, filter_ptr, filter_len) -> u32` | mentés-ablak javasolt névvel; az eredmény a választott útvonal |
| `open_with` | `(path_ptr, path_len) -> i32` | a fájlt a hozzá társított appban nyitja meg (csak olyan fájlra, amihez a hívónak hozzáférése van) |
| `notify` | `(title_ptr, title_len, body_ptr, body_len)` | értesítés a FluxOS-asztal jobb alsó sarkában (12 s után eltűnik; kattintásra az app ablaka előre jön). Opcionális: a host akkor is megadja, ha az app nem importálja |

A két ablak ugyanúgy, `FILES_DONE` eseménnyel válaszol, mint a fájlkérések
(mégsem esetén `-6`). Az ablakot a host rajzolja (HTML-overlay), az app nem
látja a fájlrendszert, csak a felhasználó által választott útvonalat.

| Export | Szignatúra | Leírás |
|---|---|---|
| `fx_open` | `(ptr, len)` | opcionális; a host egy fájl megnyitását kéri (a `tz_alloc`-hoz hasonlóan az `fx_alloc` pufferében) |

## 7. Rendszerfájlok (szinkron, csak olvasható)

A host a csatoláskor beolvassa a `system/` tartalmát (a `grants.json` kivételével).

| Import | Szignatúra |
|---|---|
| `system_size` | `(path_ptr, path_len) -> i32` |
| `system_read` | `(path_ptr, path_len, dst, cap) -> i32` |
| `system_list` | `(dst, cap) -> i32` (mint a v1 `fs_list`) |

Az egui-SDK innen tölti be a fontokat (`fonts/`), így nem kell minden appba
beágyazni őket. A `fonts/fonts.conf` mondja meg, melyik font milyen szerepet kap:

```
# Soronként: család = fájl, fájl, …  (az első az elsődleges, a többi tartalék)
proportional = Ubuntu-Light.ttf, egui-icons.ttf
monospace = Hack-Regular.ttf, Ubuntu-Light.ttf, egui-icons.ttf
```

`fonts.conf` nélkül minden font mindkét családba kerül, név szerinti sorrendben.
Ha a `fonts/` mappa hiányzik vagy üres, az egui-app érthető hibaüzenettel leáll
(a host összeomlás-ablaka kiírja). Az `embedded-fonts` feature-rel fordított app
ilyenkor az egui beépített fontjait használja (+0,67 MB).

## 8. Események összefoglalója (v1 + v2)

| kind | Név | a | b | c |
|---|---|---|---|---|
| 1–8 | (v1) | | | |
| 9 | FILES_DONE | kérés azonosító | státusz | eredmény hossza |
| 10 | FILES_CHANGED | – | – | – |
| 11 | DROP | behúzás azonosító | elemek száma (fájlok és mappák, minden szinten) | – |
| 12 | SETTINGS_CHANGED | – | – | – |
| 13 | AUDIO | fajta (14.) | lásd 14. | lásd 14. |

## 9. Rendszerbeállítások

A `system/settings.json` egy lapos JSON-objektum, pl. `{"lang": "en", "zoom": 1.25}`.
Az appok a többi rendszerfájlhoz hasonlóan `system_read`-del olvassák; ha hiányzik,
minden alapértéken van (magyar, 100%).

| Kulcs | Érték | Alap |
|---|---|---|
| `lang` | a felület nyelve: `"hu"`, `"en"`, `"de"`, `"fr"` | `"hu"` |
| `zoom` | a felület mérete, 0,75–2,0 | 1,0 |
| `vault_lock_minutes` | ennyi perc használat nélkül a széf bezáródik: `5`, `10` vagy `30` | `10` |
| `notify_system` | az ébresztők (11.) a gép értesítési sávjában is megjelennek, ha a FluxOS lapja nincs előtérben: `true` / `false`. Bekapcsoláskor a host engedélyt kér a böngészőtől; ha nem kapja meg, `false` marad, és a host értesítésben elmagyarázza | `false` |
| `net_proxy` | saját továbbító (16.): `""` vagy egy `https://` cím, amelyhez a host hozzáfűzi a kért címet (`encodeURIComponent`) | `""` |
| `net_sites` | az engedélyezett webhelyek appokként (16.): `"app=host,host;app=host"`. Egy app ezt csak szűkítheti, bővíteni csak a host kérdése után lehet | `""` |

| Import | Szignatúra | Leírás |
|---|---|---|
| `settings_set` | `(key_ptr, key_len, value_ptr, value_len) -> i32` | egy beállítás módosítása; az érték JSON (`"en"`, `1.25`). `0` OK, `-2` INVALID (ismeretlen kulcs vagy rossz érték), `-3` DENIED (nincs `system:settings`) |

A host ellenőrzi az értéket, beírja a fájlt (csak olvasható mappánál csak a
munkamenetre), frissíti minden futó app `system/` másolatát, és mindegyiknek
`fx_event(12 SETTINGS_CHANGED, 0, 0, 0)` eseményt küld. Az egui-SDK erre
újraolvassa a nyelvet és a nagyítást; az app a `settings_changed` metódusban
reagálhat. A host a saját felületét is átváltja (`host/i18n.js`).

## 10. Kiadás a gépre (`files:export`)

Az appok csak a meghajtón dolgoznak; ami a meghajtón kívülre kerül, azt a host
végzi. Mindkét hívás azonnal visszatér, a munka utána fut; ha a host közben
hibát talál, értesítést mutat.

| Import | Szignatúra | Leírás |
|---|---|---|
| `file_export` | `(paths_ptr, paths_len) -> i32` | a files/ elemei a böngésző letöltéseként a gépre; az utak soronként. Egy fájl úgy, ahogy van; egy mappa `<név>.zip`, több elem `FluxOS-<dátum>.zip` (tömörítés nélkül, UTF-8 nevek, legfeljebb 4 GB). `0` OK, `-2` INVALID (rossz út), `-3` DENIED (nincs `files:export`, vagy nincs olvasási jog az elemhez) |
| `browser_show` | `(bytes_ptr, bytes_len, mime_ptr, mime_len, print) -> i32` | a tartalom új böngészőlapon; `print` = 1 esetén egy rejtett keretben a böngésző nyomtatási ablaka nyílik meg. Típus: `application/pdf`, `image/png`, `image/jpeg`, `text/plain` (UTF-8); legfeljebb 64 MB. Ha a böngésző letiltja az új lapot, a host értesítést mutat egy linkkel. `0` OK, `-2` INVALID, `-3` DENIED |

## 11. Ébresztők (időzített értesítések, Z2a)

Az app a hostnak ad le értesítéseket egy adott helyi időpontra. A host
`system/alarms.json`-ban tartja őket (appazonosító → ébresztő-azonosító →
`{at, title, body}`, `at` UTC ms), és akkor is megmutatja, ha az app nem fut.
Engedély nem kell hozzá: egy app csak a saját ébresztőit látja és módosítja.

| Import | Szignatúra | Leírás |
|---|---|---|
| `alarm_set` | `(id_ptr, id_len, when_ptr, when_len, title_ptr, title_len, body_ptr, body_len) -> i32` | ébresztő beállítása vagy cseréje. `when`: helyi idő `ÉÉÉÉ-HH-NNTÓÓ:PP` alakban; a host számolja át (a nyári időszámítással együtt). Az azonosító 1–200 bájt, a cím nem lehet üres. `0` OK, `-2` INVALID |
| `alarm_clear` | `(id_ptr, id_len) -> i32` | egy ébresztő törlése; üres azonosítóval az app összes ébresztője. `0` OK |

- Appónként legfeljebb 500 ébresztő; e fölött a host a legkésőbbieket elhagyja.
  Nem létező időpontot (pl. február 30.) a host csendben elvet.
- Esedékességkor a host értesítést mutat az asztalon (a `notify`-éval azonos
  formában); rákattintva elindítja vagy előre hozza az appot. Ha a
  `notify_system` be van kapcsolva és a lap nincs előtérben, a gép értesítési
  sávjában is megjelenik. A megmutatott ébresztőt a host elfelejti.
- Ami a FluxOS bezárt állapotában járt le: a következő indításkor appónként egy
  összesítő értesítés („N elmulasztott emlékeztető”), ha 24 órán belüli; a
  régebbieket a host megjegyzés nélkül törli.
- Csak olvasható mappánál az ébresztők csak a munkamenetre élnek.

## 12. Másik app indítása szöveggel (Z2b)

| Import | Szignatúra | Leírás |
|---|---|---|
| `app_launch` | `(id_ptr, id_len, text_ptr, text_len) -> i32` | elindítja (vagy előre hozza) a megadott azonosítójú appot, és a szöveget úgy kapja meg, mintha beillesztették volna (`fx_text`, legfeljebb 1000 bájt; üres szöveggel csak indít). Ismeretlen appnál nem történik semmi. `0` OK, `-2` INVALID (rossz azonosító vagy túl hosszú szöveg) |

Engedély nem kell hozzá: a célapp a saját engedélyeivel fut, és ugyanúgy
megkérdezi a felhasználót, mint kézi indításkor. A Fájlkezelő keresőmezője ezzel
adja át a szavakat a Keresés appnak.

## 13. A titkosított széf (Z2c)

A széf a meghajtó `vault/` mappájában van, titkosítva (a fájlnevek is); az appok
`@vault/…` útvonalakkal érik el, amíg nyitva van. A titkosítás a hostban fut
(`host/vault.js`, WebCrypto), az appok sem a jelszót, sem a kulcsot nem látják.

- **Kulcsok:** egy véletlen, 256 bites főkulcs titkosít mindent (AES-GCM, minden
  írásnál új, véletlen 12 bájtos IV). A főkulcsot a jelszóból képzett kulcs
  (PBKDF2-SHA256, 600 000 ismétlés, 16 bájtos só) és külön a helyreállítási
  kódból képzett kulcs (HKDF-SHA256; a kód 120 véletlen bit, 24 Crockford-base32
  karakter) is becsomagolja. Jelszócserénél csak a csomagolás változik. Nyitott
  széfnél a főkulcs nem kiolvasható `CryptoKey` a memóriában.
- **Fájlok a meghajtón:** `vault/vault.json` (nyílt fejléc: verzió, KDF, só, a két
  becsomagolt főkulcs), `vault/index.bin` (titkosított index: utak → véletlen
  azonosító, méret, dátum), `vault/data/<id>.bin` (a fájlok, 4 KiB-os egészekre
  kiegészítve). Minden titkosított adat a helyéhez kötött (kiegészítő adat: `index`,
  illetve `file:<id>`): a megváltozott vagy felcserélt fájl olvasása `-5` IO hiba.
  Írásnál az új tartalom új azonosítóra kerül, ezután az index, végül a régi fájl
  törlődik; a gazdátlan maradékokat a következő nyitás eltakarítja. Egy fájl
  legfeljebb 256 MB (különben `-2`).
- **Hozzáférés:** a `files:manage` szintű app (a Fájlkezelő) mindent lát és kezel;
  a többi app csak azt a széfbeli fájlt olvashatja és írhatja, amelyet a
  felhasználó a megnyitás/mentés ablakban választott ki, vagy amelyet a
  Fájlkezelőből nyitott meg (listázni nem tudja: `-3`). Az ablakokban a „Széf” hely
  nyitott széfnél jelenik meg.
- **Zárt széf:** ha egy app széfbeli fájlt olvas vagy ír, a host felkínálja a
  nyitást; ha a felhasználó nem nyitja ki, az eredmény `-8` LOCKED. Ha nincs
  széf: `-1`.
- **Törlés** (TRASH) a széfben végleges (eredménye üres): a lomtár a széfen kívül
  van, oda nem kerülhet titkosítatlan másolat. Magát a `@vault` gyökeret nem lehet
  törölni, mozgatni vagy másolni (`-2`).
- **Automatikus zárás:** `vault_lock_minutes` perc használat (és a FluxOS-ban
  kattintás, billentyű) nélkül, és a lap bezárásakor. 5 rossz jelszó után a host
  egyre többet vár (2, 4 … legfeljebb 60 s).
- **Mentés:** a `vault/` mappa úgy kerül a mentésbe, ahogy a meghajtón van
  (titkosítva). Visszaállításkor csak akkor jön vissza, ha a meghajtón még nincs
  széf (egy meghajtón egy széf lehet).
- A Keresés nem keres a széfben: a listázásához `files:manage` kell.

## Kis méretű ablakok

A host a kis méretre tett ablakoknak is küld képkocka-kérést, másodpercenként
egyszer (a látható ablakoknak minden képernyőfrissítéskor). Így az app
időzítői kis méretben is futnak, és a `notify`-jal jelezni tudnak. (A Naptár
emlékeztetői a Z2a óta ébresztők, lásd 11.; azok bezárt apppal is működnek.) Kis méretű ablakra a lefagyásfigyelő nem figyel.

## Behúzás a gépről

Ha a felhasználó fájlokat vagy mappákat húz egy v2-es app ablakára, a host
beolvassa és félreteszi őket (két percig), majd `fx_event(11 DROP, id, darab, 0)`
eseményt küld. Az app dönti el, hova kerüljenek: `files_request(10 IMPORT,
célmappa, id)`. A v1-es appoknál marad a régi viselkedés: a fájlok az app saját
`data/` mappájába kerülnek, és `FS_CHANGED` eseményt kapnak.

## 14. Hang (Z3c)

Ablakonként egy lejátszó a hostban (`<audio>` elem): a böngésző dekódol (MP3,
AAC/M4A, Ogg Vorbis/Opus, FLAC, WAV). Az app csak útvonalat küld, a fájlt a host
nyitja meg (a meghajtó saját `File`-jaként, a széfből visszafejtve), így az adat
nem megy át az appon. Engedély nem kell hozzá azon túl, hogy az app olvashassa a
fájlt (mint a READ-nél; a széfben csak a kiválasztott fájlt).

| Import | Szignatúra | Leírás |
|---|---|---|
| `audio_cmd` | `(op: u32, num: f64, text_ptr, text_len) -> i32` | parancs a lejátszónak; azonnal visszatér: `0` OK, `-2` INVALID (rossz op, útvonal vagy 2000 bájtnál hosszabb szöveg), `-3` DENIED (az app nem olvashatja a fájlt) |

| op | Név | `num` | `text` |
|---|---|---|---|
| 1 | LOAD | – | útvonal; a régi szám leáll. Utána LOADED vagy ERROR |
| 2 | PLAY | – | – |
| 3 | PAUSE | – | – |
| 4 | STOP | – | – (leáll és elengedi a fájlt; PAUSED következik) |
| 5 | SEEK | másodperc | – |
| 6 | VOLUME | 0–1 | – |
| 7 | META | – | `cím\nelőadó\nalbum`: ezt mutatja a rendszer médiapanelje |

Esemény: `fx_event(13 AUDIO, fajta, b, c)`.

| fajta | Név | b | c |
|---|---|---|---|
| 1 | LOADED | hossz ms-ban (0, ha ismeretlen) | – |
| 2 | PLAYING | – | – |
| 3 | PAUSED | – | – |
| 4 | TIME | pozíció ms-ban | hossz ms-ban |
| 5 | ENDED | – | – |
| 6 | ERROR | státusz: `-1` nincs ilyen fájl, `-2` a böngésző nem tudja lejátszani, `-3` nem olvasható / a böngésző kattintás nélkül nem enged hangot, `-8` a széf bezárult | – |
| 7 | KEY | médiabillentyű: 1 lejátszás, 2 szünet, 3 következő, 4 előző, 5 ugrás | ugrásnál a pozíció ms-ban |

- **Ébresztés:** minden AUDIO esemény után (a TIME kivételével) a host azonnal
  küld egy képkockát is, ha az app éppen nem dolgozik egyen; így a kis méretre
  tett ablak (másodpercenként egy képkocka) és a háttérbe tett böngészőlap (ahol
  nincs `requestAnimationFrame`) is azonnal léphet a következő számra.
- **Médiabillentyűk:** a böngésző Media Session felülete (billentyűzet, a
  rendszer médiapanelje, fejhallgató) mindig annak az ablaknak szól, amelyik
  utoljára lejátszást indított.
- **Bezáráskor** (és összeomláskor) a hang leáll, és a host elengedi a fájlt.
- **Széf:** amikor a széf bezárul, a belőle szóló hang leáll (`ERROR -8`): a
  visszafejtett adat nem éli túl a zárást.

## 15. Az app saját adatai a széfben és a titkos vágólap (J1)

**Engedély:** `vault:data` (a manifest `permissions` listájában; a host egyszer
megkérdezi, mint a többi külön engedélyt).

**Útvonalak:** `@secret/…`. A host ezeket a széfben az app saját, rejtett
mappájára képezi le (`@vault/.apps/<app id>/…`). Működik: READ, RANGE_READ,
WRITE, LIST (a `@secret` gyökér üresen is listázható), STAT, MKDIR, MOVE és COPY
(csak `@secret`-en belül), TRASH (véglegesen töröl). Ugyanúgy viselkedik, mint a
széf: zárt széfnél a host felkínálja a nyitást (elutasítva `-8` LOCKED), széf
nélkül `-1` NOT_FOUND.

**Elkülönítés:**
- `@secret` engedély nélkül `-3`.
- A `@vault/.apps` mappát senki sem éri el a valódi útvonalán, a `files:manage`
  szintű Fájlkezelő sem (`-3`), és a széf listázásában sem jelenik meg.
- `@secret`-ből ki- vagy oda bemásolni/áthelyezni nem lehet (`-2`).
- A biztonsági mentésbe a széffel együtt, titkosítva kerül.

| Import | Szignatúra | Leírás |
|---|---|---|
| `clipboard_secret` | `(ptr, len)` | mint a `clipboard_set`, de a host 30 másodperc múlva letörli a vágólapot, ha azóta a FluxOS-ből nem másoltak mást. Ha a lap épp nincs fókuszban, a törlés a következő fókuszkor történik meg. (A böngésző nem engedi megnézni, mi van a vágólapon, ezért egy közben máshonnan másolt szöveget is letöröl.) |

**Széfműveletek `vault:data` engedéllyel (J2):** a VAULT_STATUS (15), VAULT_UNLOCK
(17) és VAULT_LOCK (18) kérést a `vault:data` engedélyű app is küldheti (például
hogy zárt széfnél elfelejtse az adatait, vagy egy „Zárolás” gombhoz). Széfet
létrehozni (16) és jelszót cserélni (19) továbbra is csak `files:manage` szinttel lehet.

| Import | Szignatúra | Leírás |
|---|---|---|
| `random_bytes` | `(dst, len) -> i32` | kriptográfiailag biztonságos véletlen bájtok (a böngésző `crypto.getRandomValues`); hívásonként legfeljebb 64 KiB, fölötte `-2`. Engedély nem kell hozzá. |

## 16. Letöltés az internetről (H1)

**Engedély:** `net:fetch` (a manifest `permissions` listájában). Indításkor a host nem
kérdez; webhelyenként kérdez, az első letöltéskor: „Nem” / „Csak most” / „Engedélyezem”.
Az „Engedélyezem” a `net_sites` beállításba kerül (a Beállítások › Internet oldalon
visszavonható), a „Csak most” és a „Nem” az ablak bezárásáig él. Egy ablak egyszerre
egy kérdést kap, a többi kérés sorban vár. `http://` címnél a kérdés figyelmeztet, hogy
a kapcsolat titkosítatlan.

| Import | Szignatúra | Leírás |
|---|---|---|
| `net_fetch` | `(url_ptr, url_len) -> u32` | egy cím letöltése (GET). Kérésazonosítót ad, `0`-t, ha a cím nem `http(s)://` vagy 2000 bájtnál hosszabb. Az eredmény FILES_DONE (9) eseményként jön, mint a fájlkéréseknél |
| `open_url` | `(url_ptr, url_len) -> i32` | a cím új böngészőlapon, a FluxOS-tól leválasztva (`opener` nélkül, hivatkozó nélkül); ha a böngésző letiltja, a host értesítést mutat, amelyre kattintva megnyílik. `0` elküldve, `-2` INVALID (nem `http(s)://`). `net:fetch` nélkül a host figyelmen kívül hagyja |

**Az eredmény** (státusz `0`, akkor is, ha a webhely HTTP-hibát ad):

```
HTTP <kód>\n<végső cím az átirányítások után>\n<Content-Type>\n\n<törzs>
```

**Hibák:** `-3` DENIED (nincs engedély, vagy a webhelyet elutasították), `-2` INVALID
(nem elfogadott típus, vagy 5 MB-nál nagyobb válasz), `-9` NETWORK (nincs kapcsolat, a
webhely nem engedi más oldalaknak az olvasást [CORS], vagy 20 s alatt nem válaszolt).

**Szabályok:** csak GET; sütik és hivatkozó (`Referer`) nélkül, gyorsítótár nélkül. Elfogadott
típusok: `text/*`, `application/rss+xml`, `atom+xml`, `rdf+xml`, `xml`, `xhtml+xml`,
`json`, `feed+json`, és képek (H2): `image/png`, `jpeg`, `webp`, `gif`. Az engedély az eredeti cím gépnevére vonatkozik; az átirányításokat
a böngésző követi.

**Továbbító (proxy):** a legtöbb hírforrás nem küld CORS-fejlécet, ezért a böngésző nem
engedi közvetlenül olvasni. Ha a `net_proxy` be van állítva, a host a
`<net_proxy><encodeURIComponent(cím)>` címet tölti le; a webhelyenkénti engedély ekkor
is az eredeti címre vonatkozik. Csak `https://` továbbító állítható be.

Tesztben a `?netms=<ms>` rövidíti az időkorlátot.
