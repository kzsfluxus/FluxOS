"""A FluxOS kézikönyv magyar szövege. A blokkok sorrendje minden nyelven azonos (lásd make_handbook.py)."""

M = lambda s: f"<font face='Mono'>{s}</font>"  # noqa: E731

META = {
    "lang": "hu-HU",
    "file": "FluxOS-kezikonyv-hu.pdf",
    "title": "FluxOS kézikönyv",
    "subtitle": "Felhasználói kézikönyv",
    "tagline": "Zsebben hordható operációs rendszer, amely egy mappából fut a böngészőben",
    "status": "Állapot: 2026. december 15. · irodai appok, PDF-export, négy nyelv, letöltés a gépre, biztonsági mentés, keresés, titkosított széf, teendők, zip-archívumok, zene, e-könyvek, jelszókezelő, hírolvasó",
    "footer": "FluxOS — felhasználói kézikönyv",
    "contents": "Tartalom",
    "figure": "{n}. ábra – {text}",
}

DOC = [
    ("cover",),
    ("toc",),

    # --- 1. Bevezetés
    ("h1", "1. Mi a FluxOS?"),
    ("p", "A FluxOS egy kicsi, hordozható munkakörnyezet: egy mappa, amelyet pendrive-on, külső lemezen vagy bármelyik gép "
          "lemezén tarthatsz, és a böngészőben indíthatsz el. Saját asztala, ablakai és appjai vannak: fájlkezelő, jegyzettömb, "
          "naptár, képszerkesztő, számológép, táblázatkezelő, szövegszerkesztő, kereső, teendőlista, archívumkezelő, zenelejátszó, e-könyv-olvasó, jelszókezelő és hírolvasó. Semmit sem kell telepíteni, és a munkád a "
          "mappában marad: ha a pendrive-ot egy másik géphez viszed, ott folytathatod, ahol abbahagytad."),
    ("p", "Az appok egymástól elszigetelten futnak: csak ahhoz férnek hozzá, amihez engedélyt adtál, és fájl csak akkor kerül "
          "ki a gépedre, ha te kéred (letöltés, nyomtatás)."),
    ("h2", "Mire van szükség?"),
    ("bullets", [
        "<b>Chrome, Edge, Chromium</b> vagy más Chromium-alapú böngésző asztali gépen vagy laptopon. Ezekben a böngészőkben "
        "lehet egy mappát írható módon megnyitni. A Brave-ben ez csak egy kísérleti kapcsolóval kapcsolható be; Firefoxban és "
        "Safariban a FluxOS csak olvasható módban fut, vagyis a változtatások nem mentődnek.",
        f"Maga a <b>FluxOS-mappa</b>, benne az {M('index.html')} fájllal.",
        "Internetkapcsolat nem kell: a FluxOS teljes egészében a mappából fut.",
    ]),
    ("h2", "Mi van a mappában?"),
    ("p", "A mappa szerkezetét általában nem kell ismerned, de jó tudni, hol vannak a dokumentumaid:"),
    ("keys", [
        ("files/", "A <b>dokumentumaid</b>. A Fájlkezelőben „Dokumentumok” néven látod. Itt van például a <i>Jegyzetek</i> és "
                   "a <i>Képek</i> mappa, valamint a <i>.lomtar</i> (a lomtár)."),
        ("data/", "Az appok saját adatai: a naptár eseményei, a számológép előzményei stb."),
        ("apps/", "Az appok. Új appot úgy telepíthetsz, hogy a mappáját ide másolod."),
        ("system/", "Rendszerfájlok: betűkészletek, a beállításaid (nyelv, felület mérete) és a megadott engedélyek."),
        ('vault/', 'A titkosított <b>széf</b> (ha létrehoztad): a fájljai és a nevük is titkosítva vannak; a jelszó nélkül nem olvashatók.'),
        ("index.html", "Ezzel indul a FluxOS."),
    ]),
    ("note", "Biztonsági másolathoz elég a teljes FluxOS-mappát átmásolni, vagy a Beállítások app <b>Mentés</b> oldalát "
             "használni (lásd a 6. fejezetet)."),
    ("pb",),

    # --- 2. Indítás
    ("h1", "2. Indítás"),
    ("p", f"1. Nyisd meg a FluxOS-mappában lévő {M('index.html')} fájlt Chrome-ban, Edge-ben vagy Chromiumban (például húzd rá "
          "a böngészőablakra, vagy kattints rá duplán, ha ez az alapértelmezett böngésződ)."),
    ("p", f"2. Kattints a <b>Mappa megnyitása</b> gombra, és válaszd ki a FluxOS-mappát (azt, amelyikben az {M('index.html')} van)."),
    ("p", "3. A böngésző megkérdezi, hogy a FluxOS módosíthatja-e a mappában lévő fájlokat. Engedélyezd, mert enélkül a munkád "
          "nem mentődik."),
    ("shot", "host:start.png", "A kezdőképernyő", {"width": 10}),
    ("p", "A böngésző megjegyzi a mappát: a következő indításkor megjelenik egy <b>Folytatás: &lt;mappa neve&gt;</b> gomb, így "
          "nem kell újra kikeresned. Másik gépen vagy másik böngészőben első alkalommal újra ki kell választanod."),
    ("note", "A <b>Megnyitás csak olvashatóként</b> gombbal úgy is belenézhetsz a mappába, hogy semmi sem módosul. Ilyenkor a "
             "tálcán a „Csak olvasható” felirat jelzi, hogy a változtatások nem kerülnek lemezre."),
    ("note", "<b>Linuxon:</b> Ubuntun a Chromium általában snap-csomagként települ, és alapértelmezés szerint nem látja a "
             "pendrive-okat. Ha a pendrive nem jelenik meg a mappaválasztóban, futtasd egy terminálban a következő parancsot: "
             f"{M('sudo snap connect chromium:removable-media')}"),
    ("pb",),

    # --- 3. Asztal
    ("h1", "3. Az asztal és az ablakok"),
    ("shot", "host:desktop.png", "Az asztal az appokkal, alul a tálca"),
    ("p", "Az asztalon az appok ikonjai vannak, csoportokba rendezve: Iroda, Szervezés, Fájlok, Olvasás és média, Rendszer. Egy appot <b>dupla kattintással</b> indíthatsz el. Minden app saját ablakban fut:"),
    ("bullets", [
        "Az ablakot a <b>címsoránál fogva</b> mozgathatod, a <b>jobb alsó sarkánál</b> átméretezheted.",
        "A címsor <b>–</b> gombja elrejti az ablakot (az app a tálcán marad), a <b>×</b> bezárja.",
        "A <b>tálcán</b> minden futó app gombja ott van: kattintásra az ablak előtérbe kerül, vagy ha el volt rejtve, újra "
        "megjelenik. A bal szélső FluxOS-gomb az asztalt mutatja.",
        "A tálca jobb oldalán a <b>mentési állapot</b> (például „Mentve”) és az <b>óra</b> látható.",
        "Az appok <b>értesítései</b> (például egy naptár-emlékeztető) a jobb alsó sarokban jelennek meg; ha rákattintasz, "
        "előjön az app ablaka.",
    ]),
    ("h2", "Ha egy app nem válaszol"),
    ("p", "Ha egy app lefagy, a FluxOS észreveszi, és az ablakában megkérdezi, mit tegyen: <b>Várok</b> vagy <b>Bezárás</b>. "
          "A többi app közben zavartalanul működik, mert mindegyik külön fut."),
    ("h2", "Engedélyek"),
    ("p", "Amikor egy app először akar hozzányúlni a dokumentumaidhoz vagy a gépedhez, a FluxOS engedélyt kér tőled:"),
    ("shot", "host:permission.png", "Engedélykérés az első indításkor", {"width": 11}),
    ("keys", [
        ("Engedélyezem", "Az app megkapja az engedélyt, és a FluxOS ezt megjegyzi (legközelebb nem kérdez)."),
        ("Csak most", "Csak erre az egy futásra kapja meg."),
        ("Nem", "Nem kapja meg. Az app ettől még elindul, de amihez engedély kellene, azt nem tudja elvégezni."),
    ]),
    ("p", "Az engedélyek fajtái: a dokumentumok <i>olvasása</i>, <i>olvasása és módosítása</i>, <i>kezelése</i> (a lomtárral "
          "együtt), a <i>beállítások módosítása</i> és a <i>biztonsági mentés</i> (ezeket a Beállítások app kéri), valamint a "
          "<i>fájlok kiadása a gépre</i> (letöltés, megnyitás és nyomtatás a böngészőben). Az internetet használó app (a Hírolvasó) "
          "nem induláskor kér engedélyt, hanem webhelyenként, az első letöltés előtt."),
    ("h2", "Megnyitás és mentés, „Megnyitás ezzel”"),
    ("p", "Az appok a FluxOS saját megnyitási és mentési ablakát használják, amely a Dokumentumok mappát mutatja. Ha a "
          "Fájlkezelőben duplán kattintasz egy fájlra, a hozzá tartozó app nyitja meg; ha több app is meg tudja nyitni, a "
          "FluxOS megkérdezi, melyikkel, és ha kéred, ezt megjegyzi."),
    ("cpb", 12),

    # --- 4. Appok
    ("h1", "4. Az appok"),
    ("p", "Az appok felépítése hasonló: felül az eszköztár, középen a munkaterület, alul az állapotsor, amely megmondja, mi "
          "történt (például „Mentve: …”). Ha az egérmutatót egy gomb fölé viszed, rövid magyarázat jelenik meg. A "
          "billentyűparancsokban szereplő <b>Ctrl</b> helyett Macen a <b>Cmd</b> billentyűt használd."),

    ("app", "Fájlkezelő", "A dokumentumaid böngészése és rendezése: mappák, másolás, áthelyezés, lomtár, előnézet."),
    ("shot", "app:files-preview.png", "Fájlkezelő: listanézet, jobbra a kijelölt szövegfájl előnézete"),
    ("bullets", [
        "Bal oldalt a <b>Helyek</b>: Dokumentumok és Lomtár. Felül a mappa útvonala látható; a <b>◀</b> gomb visszalép, a "
        "<b>↑</b> egy szinttel feljebb visz.",
        "<b>Lista</b> vagy <b>Ikonok</b> nézet. Listanézetben az oszlopfejlécre kattintva rendezheted az elemeket (név, méret, "
        "módosítás ideje).",
        "Egy elemet kattintással, többet Ctrl+kattintással jelölhetsz ki. A jobb egérgomb helyi menüt nyit.",
        "<b>Új mappa</b>, <b>Átnevezés</b>, <b>Másolás</b> / <b>Kivágás</b> / <b>Beillesztés</b>, <b>Lomtárba</b>.",
        "A törölt elemek a <b>Lomtárba</b> kerülnek; onnan a <b>Visszaállítás</b> gombbal visszahozhatók, a "
        "<b>Lomtár ürítése…</b> pedig véglegesen törli őket.",
        "<b>Fájlok behúzása a gépről:</b> a gép fájlkezelőjéből fájlokat és mappákat húzhatsz az ablakba; ezek a megnyitott "
        "mappába másolódnak. Ha már van ilyen nevű elem, a másolat neve „(2)” jelölést kap.",
        "<b>Előnézet:</b> szöveg és kép esetén jobbra rögtön látod a tartalmat.",
        "<b>Letöltés a gépre:</b> a böngésző letöltésként a gépre menti a kijelölt fájlt (általában a Letöltések mappába). "
        "Mappa vagy több elem egyetlen zip-fájlba kerül.",
        "<b>Megnyitás a böngészőben:</b> PDF, kép vagy szövegfájl új böngészőlapon nyílik meg; onnan ki is nyomtathatod.",
        '<b>Tömörítés zip-be</b> (jobb egérgombbal): a kijelölt fájlokat és mappákat egy új zip-fájlba csomagolja ugyanabban a mappában. A zip-fájlokat dupla kattintással az Archívumkezelő nyitja meg.',
        '<b>Keresés:</b> a jobb felső keresőmezőbe írt szavakra Enter után a Keresés app nyílik meg (lásd lent).',
    ]),
    ("h3", "A gép Letöltések mappája"),
    ("p", "A Helyek között „A gépen” alatt található a <b>Letöltések</b>: a gép saját Letöltések mappája, ahová a böngésző az "
          "internetről letöltött fájlokat menti. Első alkalommal a <b>Csatolás…</b> gombbal kapcsolhatod hozzá: a FluxOS "
          "elmagyarázza, mi következik, majd a böngésző mappaválasztójában kiválasztod a Letöltések mappát."),
    ("shot", "app:files-downloads.png", "A csatolt Letöltések mappa: megnyitás, előnézet, másolás a Dokumentumok közé"),
    ("bullets", [
        "A mappa <b>csak olvasható</b>: a fájlokat megnyithatod, megnézheted, és a <b>Másolás</b> (Ctrl+C), majd a "
        "Dokumentumok valamelyik mappájában a beillesztés (Ctrl+V) segítségével átmásolhatod. Törölni, átnevezni vagy menteni "
        "benne nem lehet.",
        "A többi app megnyitási ablakában is megjelenik második helyként, így például egy letöltött .docx fájl közvetlenül "
        "megnyitható a Dokumentumban.",
        "A <b>Leválasztás</b> gomb hatására a FluxOS elfelejti a mappát; a mappában semmi sem változik.",
        "A böngésző gépenként jegyzi meg a mappát: másik gépen újra csatolni kell, és néha ugyanazon a gépen is újra engedélyt kér.",
    ]),
    ("keys", [
        ("Enter / dupla kattintás", "Megnyitás (belépés a mappába, illetve a fájl megnyitása a hozzá tartozó appban)"),
        ("Backspace", "Egy szinttel feljebb"),
        ("Delete", "Lomtárba"),
        ("Ctrl+C / Ctrl+X / Ctrl+V", "Másolás / kivágás / beillesztés"),
        ("Ctrl+A", "Minden elem kijelölése"),
    ]),

    ("h3", 'A széf'),
    ("p", 'A <b>Széf</b> helyen titkosítva tárolhatod a bizalmas fájlokat: a tartalmukat és a nevüket is. Ha a pendrive elveszik, a széf tartalma a jelszó nélkül nem olvasható. Először a <b>Széf létrehozása…</b> gombbal hozod létre: a FluxOS kétszer kéri a jelszót (legalább 10 karakter; egy jól megjegyezhető mondat a legjobb), majd megmutat egy <b>helyreállítási kódot</b>. Ezt írd le vagy nyomtasd ki, és tartsd a pendrive-tól külön.'),
    ("shot", "app:files-vault.png", 'A nyitott széf a Fájlkezelőben'),
    ("bullets", [
        '<b>Kinyitás…</b>: a jelszót a FluxOS saját ablakában adod meg; az appok sosem látják. Az <b>Elfelejtett jelszó…</b> gombbal a helyreállítási kóddal nyithatod ki, és új jelszót állíthatsz be.',
        'A nyitott széfben ugyanúgy dolgozhatsz, mint a Dokumentumok között: mappák, átnevezés, másolás be és ki, fájlok behúzása a gépről. Amit a széfből a Dokumentumok közé másolsz, az ott már nem titkosított.',
        'A <b>Törlés…</b> a széfben végleges (megerősítés után): a széfnek nincs lomtára, mert oda titkosítatlan másolat kerülne.',
        'A többi app csak azt a széfbeli fájlt érheti el, amelyet a Fájlkezelőből nyitsz meg, vagy amelyet a megnyitási vagy mentési ablakban a <b>Széf</b> helyen kiválasztasz. Ha egy app a zárt széfben lévő fájlt használna, a FluxOS jelszót kér.',
        'A széf bezáródik a <b>Zárás</b> gombbal, a tálca lakatjára kattintva, a FluxOS lapjának bezárásakor, és magától is, ha egy ideig nem használod (5, 10 vagy 30 perc; a Beállítások <b>Széf</b> oldalán).',
        'A Keresés nem keres a széfben.',
    ]),
    ("note", 'A széf attól véd, hogy aki megtalálja vagy lemásolja a pendrive-ot, elolvassa a tartalmát. Nem véd viszont a gépen futó kártevő ellen, amíg a széf nyitva van, ezért idegen gépen csak addig tartsd nyitva, amíg szükséges. Ha a jelszót és a helyreállítási kódot is elveszíted, a széf tartalma végleg elvész.'),

    ("app", 'Keresés', 'Keresés az összes dokumentumban: a fájlnevekben és a szövegükben is. A Fájlkezelő keresőmezőjéből is indítható.'),
    ("shot", "app:search.png", 'Keresés: a találatok kiemelt szövegrészlettel; elöl a név szerinti találatok'),
    ("bullets", [
        'Írd be a keresett szavakat; a találatok gépelés közben frissülnek. Több szó esetén mindegyiknek szerepelnie kell a fájl nevében vagy szövegében.',
        'Alapból nem számít a kis- és nagybetű, sem az ékezet: a „konyv” megtalálja a „Könyvtári” szót is. A <b>Pontos egyezés</b> bekapcsolásával mindkettő számít.',
        'Szöveget a .txt, .md, .csv, .docx, .odt, .xlsx és .ods fájlokban talál; a többi fájlt (például a képeket és a PDF-eket) név szerint.',
        'Ha egy találatra kattintasz, a fájl a hozzá tartozó appban nyílik meg.',
        'Az első indításkor a Keresés átnézi az összes dokumentumot, és indexet készít; később csak a megváltozott fájlokat olvassa be újra. A lomtárban nem keres, a gép Letöltések mappájában pedig csak akkor, ha bekapcsolod (<b>A Letöltések mappában is</b>).',
        'A Keresés a dokumentumok olvasására kér engedélyt.',
    ]),

    ("app", "Jegyzet", "Egyszerű szövegszerkesztő .txt és .md fájlokhoz, fülekkel. A jegyzetek a Dokumentumok/Jegyzetek "
                       "mappába kerülnek."),
    ("shot", "app:editor-find.png", "Jegyzet: bal oldalt a jegyzetek listája, felül a fülek és a keresősáv"),
    ("bullets", [
        "Bal oldalt a Jegyzetek mappa tartalma látható; egy jegyzetre kattintva egy új fülön nyílik meg. A módosított fülön "
        "pont (•) jelzi, hogy van mentetlen változás.",
        "<b>Keresés</b> és <b>Csere</b> (a kis- és nagybetűk megkülönböztetésével is), a <b>Sortördelés</b> be- és kikapcsolása.",
        "Minden fülnek saját visszavonási előzménye van; fülváltáskor az előző fül tartalma mentődik.",
        "A régi, Windows-1250 kódolású (ékezetes) szövegfájlokat is helyesen olvassa; mentéskor UTF-8 kódolásúak lesznek.",
    ]),
    ("keys", [
        ("Ctrl+N", "Új jegyzet"),
        ("Ctrl+O / Ctrl+S", "Megnyitás / mentés"),
        ("Ctrl+F", "Keresés"),
        ("Alt+PageUp / Alt+PageDown", "Előző / következő fül"),
        ("Alt+W", "Fül bezárása"),
    ]),

    ("app", "Naptár", "Havi, heti és napi nézet, ismétlődő események, emlékeztetők, magyarországi ünnepnapok, .ics fájlok "
                      "importálása és exportálása."),
    ("shot", "app:calendar.png", "Naptár havi nézetben; jobbra a kiválasztott nap eseményei"),
    ("bullets", [
        "<b>Hónap</b> / <b>Hét</b> / <b>Nap</b> nézet; a <b>◀ ▶</b> gombokkal lapozhatsz, a <b>Ma</b> visszaugrik a mai napra.",
        "<b>Gyors bevitel:</b> írd be a jobb oldali mezőbe például azt, hogy „8:30 Fogorvos”, és nyomj Entert; az esemény a "
        "kiválasztott napra kerül.",
        "<b>Részletes…</b>: megnevezés, dátum, időpont vagy egész napos esemény, <b>ismétlődés</b> (naponta, hetente, havonta, "
        "évente, „minden 2. héten”, záró dátummal) és <b>emlékeztető</b>.",
        "Ismétlődő eseménynél törölheted csak az adott alkalmat vagy az egész sorozatot.",
        "A magyarországi munkaszüneti napok és ünnepek automatikusan megjelennek.",
        "<b>Import…</b> / <b>Export…</b>: .ics fájl, amelyet a Google Naptár, az Outlook és a telefonok naptára is ismer.",
        "Az emlékeztetők akkor is megjelennek értesítésként a FluxOS asztalán, ha a Naptár nincs megnyitva; ha rákattintasz, megnyílik a Naptár. Ha a FluxOS lapja zárva volt, a következő indításkor összesítve látod az elmulasztottakat (legfeljebb egy napra visszamenőleg).",
    ]),
    ("shot", "app:calendar-edit.png", "Esemény szerkesztése heti nézetben: ismétlődés és emlékeztető", {"max_h": 9}),
    ("keys", [
        ("PageUp / PageDown", "Előző / következő hónap, hét vagy nap"),
        ("Alt+nyílbillentyűk", "A kiválasztott nap léptetése"),
    ]),

    ('app', 'Teendők', 'Teendőlista határidőkkel és emlékeztetőkkel, saját listákba rendezve.'),
    ('shot', 'app:todo.png', 'Teendők: bal oldalt a nézetek és a listák, középen a teendők, jobbra a kiválasztott teendő adatai'),
    ("bullets", [
        'Írd be a teendőt a felső mezőbe, és nyomj Entert. A <b>Ma</b> nézetben mai, a <b>Hamarosan</b> nézetben holnapi határidőt kap; egy listában írva abba a listába kerül.',
        'A <b>Ma</b> nézet a mára és a korábbra esedékes teendőket mutatja (a lejárt határidő piros), a <b>Hamarosan</b> a következő hét napéit, a <b>Kész</b> az elvégzetteket. A négyzetre kattintva a teendő kész lesz, újabb kattintással visszaállítható.',
        'Ha egy teendőre kattintasz, jobb oldalt megadhatod a megjegyzést, a listát, a határidőt (a napot és ha kell, az időpontot) és az emlékeztetőt. A <b>Fontos</b> teendők felkiáltójelet kapnak, és az azonos határidejűek közül előre kerülnek.',
        'Az emlékeztetők a Naptáréihoz hasonlóan akkor is megjelennek, ha a Teendők app nincs megnyitva; ha rákattintasz egyre, megnyílik az app.',
        'Új listát a <b>+ Új lista…</b> gombbal hozhatsz létre. Egy listára a jobb egérgombbal kattintva átnevezheted, törölheted, vagy a <b>Mentés a dokumentumok közé…</b> paranccsal .md vagy .txt fájlba mentheted.',
    ]),

    ('app', 'Archívumkezelő', 'Zip-fájlok tartalmának böngészése és kibontása.'),
    ('shot', 'app:archive.png', 'Archívumkezelő: egy mappa a zip-fájlban, két kijelölt elemmel'),
    ("bullets", [
        'A zip-fájl a Fájlkezelőben dupla kattintással nyílik meg, de az appban a <b>Megnyitás…</b> gombbal is kiválaszthatod. A mappákba dupla kattintással léphetsz be, és felül a mappanevekre kattintva léphetsz vissza.',
        '<b>Az összes kibontása:</b> a teljes tartalom egy új mappába kerül a zip-fájl mellé, a zip nevével. <b>A kijelöltek kibontása:</b> csak a kijelölt fájlok és mappák (több elemet Ctrl+kattintással jelölhetsz ki); ha egyetlen mappát jelölsz ki, az új mappa annak a nevét kapja.',
        'A kibontás soha nem ír felül semmit: ha már van ilyen nevű mappa, az új „(2)”, „(3)” jelölést kap. A Letöltések mappában vagy a széfben lévő zip-fájl tartalma a Dokumentumok közé kerül; a széfből kibontás előtt az app rákérdez, mert a fájlok titkosítatlanul kerülnek ki.',
        'A FluxOS kihagyja azokat az elemeket, amelyek a célmappán kívülre mutatnának, valamint a szimbolikus hivatkozásokat, és egyetlen elemet sem bont ki nagyobb méretben, mint amekkorát a zip-fájl megad (védelem a „zip-bombák” ellen). Egyszerre legfeljebb 2 GB bontható ki. A kimaradt elemeket a <b>Kimaradt</b> gomb sorolja fel.',
        'Csak a zip formátumot kezeli: a jelszóval védett és a 4 GB-nál nagyobb (ZIP64) zip-fájlokat, valamint a RAR- és 7z-archívumokat nem tudja megnyitni.',
    ]),

    ('app', 'Zenelejátszó', 'Zenehallgatás a Dokumentumok/Zene mappából, lejátszási sorral.'),
    ('shot', 'app:music.png', 'Zenelejátszó: balra a zenetár, jobbra a borító és a lejátszási sor, alul a vezérlők'),
    ("bullets", [
        'A zenetár a <b>Dokumentumok/Zene</b> mappa összes hangfájlja, az almappákkal együtt (mp3, m4a, ogg, opus, flac, wav). A mappát az app az első indításkor létrehozza: ide másold a zenéidet. A címet, az előadót, az albumot és a borítót a fájlokba írt címkékből olvassa ki; ha nincs címke, a fájlnév lesz a cím.',
        'Ha duplán kattintasz egy számra, a zenetár (a keresésnek megfelelően szűrve) onnantól a lejátszási sorba kerül, és megszólal. Jobb egérgombbal a <b>Hozzáadás a sorhoz</b> a sor végére teszi a számot. A Fájlkezelőben dupla kattintással megnyitott hangfájl is a sorba kerül, akkor is, ha nem a Zene mappában van.',
        'Alul: előző szám, lejátszás/szünet, következő szám, a csúszkával a számon belül ugorhatsz; <b>Keverés</b>, <b>Ismétlés</b> (ki / mind / egy szám) és hangerő. A szóköz is elindítja és megállítja a lejátszást.',
        'A zene akkor is szól, ha az ablakot kis méretre teszed, vagy másik böngészőlapra váltasz; a billentyűzet médiagombjai és a rendszer médiapanelje is vezérlik. Az ablak bezárásakor a lejátszás leáll. A sort, a számot, a helyet és a hangerőt megjegyzi: legközelebb szünetelve ott folytatja, ahol abbahagytad.',
        'Az M4A- és WAV-fájlok címkéit nem olvassa ki, ezeknél a fájlnév a cím. A széfben lévő zene a széf bezárásakor leáll.',
    ]),

    ('app', 'E-könyv-olvasó', 'EPUB-könyvek olvasása, könyvespolccal.'),
    ('shot', 'app:books-shelf.png', 'A könyvespolc: elöl a legutóbb olvasott könyv, alatta az olvasottság', {'max_h': 7.5}),
    ('shot', 'app:books.png', 'Olvasás szépia háttérrel; bal oldalt a tartalomjegyzék'),
    ("bullets", [
        'A könyvespolcon a <b>Dokumentumok/Könyvek</b> mappa EPUB-könyvei vannak (az almappákkal együtt), a borítójukkal. A mappát az app az első indításkor létrehozza. Más helyen lévő könyvet a <b>Megnyitás…</b> gombbal vagy a Fájlkezelőben dupla kattintással nyithatsz meg; ez is felkerül a polcra.',
        'Lapozás előre: jobbra nyíl, Page Down vagy szóköz; vissza: balra nyíl vagy Page Up. Egérrel az oldal jobb kétharmadára kattintva előre, a bal harmadára kattintva vissza lapozol, görgetéssel is. A fejezet végén a következő fejezet jön. Alul a fejezet címe, az oldalszám és az, hogy a könyv hány százalékát olvastad el.',
        '<b>Tartalom</b>: a könyv tartalomjegyzéke; egy címre kattintva odaugorhatsz. <b>+ Könyvjelző</b>: megjelöli az éppen olvasott oldalt, a <b>Könyvjelzők</b> listából pedig visszatérhetsz rá.',
        '<b>Megjelenés</b>: betűméret, talpas vagy talpatlan betű, sorköz, valamint világos, szépia vagy sötét háttér. A beállítás minden könyvre érvényes, és ha megváltoztatod, ott maradsz a szövegben, ahol voltál.',
        'Lábjegyzetre mutató hivatkozásra kattintva a jegyzet kis ablakban jelenik meg; a könyv más részére mutató hivatkozás odaugrik. Internetes címet az olvasó nem nyit meg.',
        'Az olvasási helyet könyvenként megjegyzi: ha a polcról megnyitod a könyvet, ott folytatod, ahol abbahagytad.',
        'Másolásvédett (DRM-mel ellátott) könyvet nem tud megnyitni. A könyv saját betűtípusait és formázását (CSS) nem használja: egyszerűsítve, a választott betűvel jeleníti meg a szöveget. A képek közül a JPEG-et és a PNG-t mutatja meg, a többi helyén a leírásuk áll.',
    ]),

    ('app', 'Jelszókezelő', 'Jelszavak tárolása a titkosított széfben, jelszógenerátorral.'),
    ('shot', 'app:passwords.png', 'Jelszókezelő: balra a mappák, középen a bejegyzések, jobbra a kiválasztott bejegyzés adatai'),
    ('shot', 'app:passwords-edit.png', 'Szerkesztés közben: a jelszógenerátor', {'max_h': 8.5}),
    ("bullets", [
        'A jelszavak a <b>széfben</b> vannak: más app nem látja őket, a Fájlkezelő sem. Ehhez a Jelszókezelő az első indításkor engedélyt kér. Ha még nincs széf, hozd létre a Fájlkezelőben (lásd fent: A széf); ha zárva van, a Jelszókezelő felkínálja a megnyitását.',
        'Ha a széf bezárul (a <b>Zárolás</b> gombbal, a tálca lakatjával vagy magától, a beállított idő után), a jelszavak eltűnnek a képernyőről és a memóriából.',
        '<b>Másolás</b>: a jelszó a vágólapra kerül, és a FluxOS 30 másodperc múlva letörli onnan. Egy bejegyzésre duplán kattintva is a jelszó kerül a vágólapra. A felhasználónév és a webcím nem törlődik.',
        '<b>+ Új bejegyzés</b> és <b>Szerkesztés</b>: megnevezés, felhasználónév, jelszó, webcím, mappa és megjegyzés. A <b>Jelszó generálása…</b> véletlen jelszót készít a választott hosszal és karakterfajtákkal; a színes sáv a jelszó becsült erősségét mutatja.',
        '<b>Importálás…</b>: CSV-fájl a Chrome, az Edge, a Firefox, a Bitwarden vagy a KeePass exportjából; a már meglévő bejegyzéseket nem veszi fel újra. <b>Exportálás…</b>: minden jelszó egy CSV-fájlba, figyelmeztetés után. Mindkét CSV-fájl titkosítatlan, ezért használat után töröld.',
        'A böngésző nem engedi, hogy a FluxOS kitöltse a weboldalak belépőmezőit: a jelszót másolással viheted át.',
    ]),

    ('app', 'Hírolvasó', 'Hírek RSS- és Atom-hírcsatornákból, mappákba rendezve.'),
    ('shot', 'app:news.png', 'Hírolvasó: balra a hírforrások és a mappák, középen a cikkek, jobbra a megnyitott cikk'),
    ("bullets", [
        'Az első indításkor négy hírforrás van a listában: a Telex, a Válasz Online, a 24.hu és a Hang.hu. Bármelyiket törölheted, és újat adhatsz hozzá a <b>Hozzáadás…</b> gombbal. Elég a webhely címe (például telex.hu): a hírcsatornáját az app megkeresi.',
        'Az internethez a Hírolvasó a FluxOS-en keresztül fér hozzá. Minden webhely első letöltése előtt a FluxOS megkérdezi, engedélyezed-e (<b>Engedélyezem</b>, <b>Csak most</b>, <b>Nem</b>). A megadott engedélyeket a Beállítások <b>Internet</b> oldalán vonhatod vissza. A webhelyeknek csak a letöltéshez szükséges kérés megy el, sütik nélkül.',
        'Sok hírportál nem engedi, hogy egy mappából futó oldal közvetlenül olvassa. Ilyenkor a hírforrás mellett narancssárga pont áll, fent pedig figyelmeztetés. Ezen egy <b>továbbító</b> (proxy) segít: egy saját szerver, amely letölti és továbbadja a kért oldalt. A címét a Beállítások Internet oldalán adhatod meg; csak olyat adj meg, amelyben megbízol, mert minden letöltött címet lát.',
        'A hírek frissülnek az app megnyitásakor, utána félóránként, és a <b>Frissítés</b> gombbal bármikor. A bal oldali számok az olvasatlan cikkeket mutatják. <b>Csak az olvasatlanok</b>: a már olvasottak elrejtése; <b>Mind olvasott</b>: a listában lévő cikkek olvasottnak jelölése.',
        'Egy cikkre kattintva jobbra megjelenik a szövege, ha a hírforrás közli. Az <b>Eredeti cikk</b> új böngészőlapon nyitja meg a webhelyen; a szövegben lévő hivatkozások is így nyílnak meg. A <b>Csillagozás</b> a cikket a Csillagozott listára teszi (a listában a cikk jobb szélén lévő csillaggal is).',
        'A képek alapból ki vannak kapcsolva. A <b>Képek ennél a hírforrásnál</b> jelölőnégyzettel hírforrásonként bekapcsolhatod őket; ekkor a képek is letöltődnek, így a webhely látja, hogy a cikket megnyitottad. A PNG, JPEG, WebP és GIF képeket mutatja meg.',
        'Jobb kattintás egy hírforráson: frissítés, képek, átnevezés, mappába tétel, törlés. Az <b>OPML</b> menüben a hírforrások listáját másik hírolvasóból hozhatod át, vagy elmentheted; egy .opml fájl a Fájlkezelőből is megnyitható vele.',
        'A cikkek 30 napig maradnak meg, hírforrásonként legfeljebb 500; a csillagozottak addig, amíg a hírforrást nem törlöd.',
    ]),
    ('shot', 'app:settings-internet.png', 'Beállítások › Internet: a Hírolvasó engedélyezett webhelyei és a továbbító', {'width': 10.5}),

    ("app", "Fotó", "Képek megtekintése és egyszerű szerkesztése (PNG, JPEG). A képek a Dokumentumok/Képek mappában vannak."),
    ("shot", "app:photo-edited.png", "Fotó: vágás közben; jobbra a korrekció és a méret"),
    ("bullets", [
        "Eszközök: <b>Szürke</b>, <b>Negatív</b>, <b>Forgat</b>, <b>Tükröz</b>, <b>Vágás</b> (jelölj ki egy téglalapot a képen).",
        "<b>Korrekció:</b> fényerő és kontraszt csúszkával, élő előnézettel; <b>Alkalmaz</b> vagy <b>Mégse</b>.",
        "<b>Méret:</b> átméretezés képpontban, az oldalarány megtartásával.",
        "A <b>Mentés</b> nem írja felül az eredetit: a szerkesztett kép <i>-szerk.png</i> végű néven mellé kerül. A "
        "<b>Mentés másként…</b> PNG vagy JPEG formátumban ment.",
        "A telefonnal készült képeket az EXIF-adatok alapján helyesen elforgatja.",
    ]),
    ("keys", [
        ("Ctrl+O / Ctrl+S", "Megnyitás / mentés"),
        ("Ctrl+Z", "Visszavonás"),
    ]),

    ("app", "Számológép", "Kifejezések kiszámítása, tudományos móddal és előzményekkel."),
    ("pair", ["app:calc-basic.png", "app:calc-sci.png"], "Számológép alap és tudományos módban"),
    ("bullets", [
        f"Írd be a kifejezést (például {M('2×cos(60)')}), vagy használd a gombokat, majd nyomj Entert.",
        f"Az eredményt már gépelés közben látod. Az {M('ans')} az előző eredményt jelenti.",
        "<b>Tudományos</b> mód: szögfüggvények (FOK vagy RAD), logaritmus, gyök, hatvány, π, e, faktoriális.",
        "Az előzmények megmaradnak; ha egy korábbi eredményre kattintasz, visszakerül a beviteli mezőbe. A <b>Másolás</b> a "
        "vágólapra teszi az eredményt.",
        "A tizedesjel a felület nyelvét követi (magyarul vessző), de a Számológép a vesszőt és a pontot is mindig elfogadja.",
    ]),

    ("app", "Táblázat", "Táblázatkezelő képletekkel. Megnyitja az .xlsx, .ods és .csv fájlokat; .xlsx és .csv formátumban ment."),
    ("shot", "app:sheet.png", "Táblázat: képletsor, formázás, alul a munkalapok és a kijelölt cellák összege"),
    ("bullets", [
        f"<b>Képletek</b> egyenlőségjellel: {M('=SZUM(B2:B4)')}, {M('=HA(B2&gt;10000;&quot;drága&quot;;&quot;olcsó&quot;)')}. "
        "Magyarul a függvénynevek és a pontosvessző az Excelt követik; az angol nevek (SUM, IF…) is működnek. Mintegy 40 "
        "függvény használható: SZUM, ÁTLAG, MIN, MAX, DARAB, DARABTELI, SZUMHA, HA, ÉS, VAGY, HAHIBA, FKERES, KEREKÍTÉS, BAL, "
        "JOBB, KÖZÉP, ÖSSZEFŰZ, MA, MOST, DÁTUM stb.",
        f"Hivatkozás másik munkalapra: {M('=Kiadások!B5')}. Körkörös hivatkozás esetén a cellában a #KÖR! hibaérték áll.",
        "<b>Formázás:</b> félkövér, dőlt, igazítás, kitöltőszín, számformátumok (szám, ezres tagolás, százalék, pénznem "
        "forinttal, dátum).",
        "<b>Rendezés</b> növekvő vagy csökkenő sorrendben (magyarul a magyar ábécé szerint). <b>Rögzítés</b>: a kijelölt cella "
        "fölötti sorok és a tőle balra lévő oszlopok görgetéskor is a helyükön maradnak.",
        "<b>Automatikus kitöltés:</b> ha a kijelölés jobb alsó sarkát elhúzod, a számsorok, a dátumok és a „Tétel 1, Tétel 2…” "
        "jellegű szövegek folytatódnak.",
        "Munkalapok: alul a fülek; a <b>+</b> új munkalapot ad hozzá, jobb gombbal átnevezheted vagy törölheted a lapot.",
        "A kijelölt cellák <b>összege, átlaga és darabszáma</b> az állapotsorban látható.",
        "A telefonszámokat (+36 30 …) és a nullával kezdődő kódokat (0042) szövegként őrzi meg, nem alakítja számmá.",
        "Ha a megnyitott fájlban olyasmi van, amit a Táblázat nem kezel (például diagram vagy makró), egy sáv figyelmeztet "
        "erre, és a mentés új néven történik, hogy az eredeti ne sérüljön.",
    ]),
    ("keys", [
        ("Enter / Tab", "Lefelé / jobbra lép (Shifttel visszafelé)"),
        ("F2", "Cella szerkesztése"),
        ("Delete", "A kijelölt cellák tartalmának törlése"),
        ("Ctrl+B / Ctrl+I", "Félkövér / dőlt"),
        ("Ctrl+D / Ctrl+R", "Kitöltés lefelé / jobbra"),
        ("Ctrl+Z / Ctrl+Y", "Visszavonás / újra"),
        ("Ctrl+Home", "Ugrás az A1 cellára"),
        ("Ctrl+O / Ctrl+S", "Megnyitás / mentés"),
    ]),

    ("app", "Dokumentum", "Szövegszerkesztő valódi oldalakkal. Megnyitja a .docx és .odt fájlokat, .docx formátumban ment, "
                          "és PDF-et is készít."),
    ("shot", "app:writer.png", "Dokumentum: stílusok, kép, listák, sorkizárt bekezdés"),
    ("bullets", [
        "<b>Stílusok:</b> Normál, Cím, Címsor 1–3, Felsorolás, Számozott lista (a Tab billentyű beljebb viszi a listaelemet).",
        "<b>Karakterformázás:</b> félkövér, dőlt, aláhúzott, áthúzott, betűméret, szín; <b>igazítás:</b> balra, középre, "
        "jobbra, sorkizárt.",
        "<b>Táblázat</b> beszúrása a megadott sor- és oszlopszámmal; sorok és oszlopok beszúrása és törlése.",
        "<b>Kép…</b>: PNG vagy JPEG kép beszúrása a kurzor helyére.",
        "Valódi, A4-es méretű <b>oldalak</b>; kézi oldaltörés: Ctrl+Enter. Az állapotsor mutatja az oldalszámot, valamint a "
        "szavak és a karakterek számát.",
        "<b>Keresés</b> és <b>Csere</b> (Ctrl+F, Ctrl+H).",
        "A Liberation betűkészletek betűi ugyanolyan szélesek, mint az Arial, a Times New Roman és a Courier New betűi, ezért a "
        "Wordből érkező dokumentumok sortörései is megegyeznek.",
    ]),
    ("keys", [
        ("Ctrl+B / I / U", "Félkövér / dőlt / aláhúzott"),
        ("Ctrl+L / E / R / J", "Balra / középre / jobbra igazítás / sorkizárás"),
        ("Ctrl+Alt+1…3, Ctrl+Alt+0", "Címsor 1–3, Normál"),
        ("Ctrl+Shift+L", "Felsorolás"),
        ("Shift+Enter", "Sortörés új bekezdés nélkül"),
        ("Ctrl+Enter", "Oldaltörés"),
        ("Ctrl+F / Ctrl+H", "Keresés / csere"),
        ("Ctrl+Z / Ctrl+Y", "Visszavonás / újra"),
    ]),

    ("app", "Beállítások", "A FluxOS nyelve, a felület mérete, az értesítések, a széf, az internet, a biztonsági mentés és a névjegy."),
    ("shot", "app:settings.png", "Beállítások: a felület nyelve", {"width": 10.5}),
    ("bullets", [
        "<b>Nyelv:</b> magyar, angol (brit), német vagy francia. Azonnal érvénybe lép, a már nyitott appokban is.",
        "<b>Felület mérete:</b> 90–150%, nagy vagy kis felbontású kijelzőhöz.",
        "<b>Értesítések:</b> bekapcsolhatod, hogy az emlékeztetők a gép értesítési sávjában is megjelenjenek, ha a böngészőben másik lapon vagy (az első alkalommal a böngésző engedélyt kér).",
        '<b>Széf:</b> mennyi idő után záródjon be magától a széf, ha nem használod (5, 10 vagy 30 perc).',
        '<b>Internet:</b> mely appok mely webhelyekről tölthetnek le (egyenként visszavonható), és egy saját továbbító címe (lásd a Hírolvasónál).',
        "<b>Mentés:</b> a teljes FluxOS-mappa mentése egy zip-fájlba a gépen, és visszaállítás belőle (lásd a 6. fejezetet).",
        "<b>Névjegy:</b> a verziószám és a mellékelt betűkészletek licencei.",
        "A nyelv váltása nem változtatja meg a dokumentumaid tartalmát és a fájlformátumokat.",
    ]),
    ("pb",),

    # --- 5. Nyelvek
    ("h1", "5. Nyelvek"),
    ("p", "A nyelv nemcsak a feliratokat változtatja meg, hanem azt is, hogyan jelennek meg és hogyan írhatók be a számok és "
          "a dátumok:"),
    ("keys", [
        ("Magyar", "2026. december 11. · 2026. 12. 11. · 1 234,5 · =SZUM(A1:A3;2)"),
        ("Angol (brit)", "11 December 2026 · 11/12/2026 · 1,234.5 · =SUM(A1:A3,2)"),
        ("Német", "11. Dezember 2026 · 11.12.2026 · 1.234,5 · =SUMME(A1:A3;2)"),
        ("Francia", "11 décembre 2026 · 11/12/2026 · 1 234,5 · =SOMME(A1:A3;2)"),
    ], (3.6, 13)),
    ("p", "A Táblázat minden nyelven az adott nyelvű Excel függvényneveit használja, az angol nevek pedig minden nyelven "
          "működnek. A fájlba mindig a szabványos angol alak kerül, így egy magyarul készült munkafüzet németül vagy más "
          "programban is helyesen számol. A dátumot ÉÉÉÉ-HH-NN alakban (2026-12-11) minden nyelven beírhatod."),
    ("note", "Magyarul a rendezés a magyar ábécét követi (a cs, gy, sz stb. külön betű, az ö az o után következik); a többi "
             "nyelven az ékezetes betűk az alapbetűjükkel együtt sorolódnak. A hét mindenhol hétfővel kezdődik. A naptár "
             "magyarországi ünnepnapjai és a táblázat „Ft” pénzneme nyelvtől függetlenül ugyanazok."),
    ("cpb", 10),

    # --- 6. PDF, nyomtatás, letöltés, mentés
    ("h1", "6. PDF, nyomtatás, letöltés, biztonsági mentés"),
    ("h2", "PDF a Dokumentumból és a Táblázatból"),
    ("p", "Mindkét app eszköztárán van egy <b>PDF ▾</b> menü:"),
    ("bullets", [
        "<b>Exportálás PDF-be…</b>: a mentési ablakban add meg a fájl nevét és helyét a Dokumentumok mappán belül.",
        "<b>Nyomtatás…</b>: azonnal megnyílik a böngésző nyomtatási ablaka (ehhez nem kell fájlt menteni).",
    ]),
    ("p", "A <b>Dokumentum</b> PDF-je pontosan úgy néz ki, mint a képernyőn: ugyanazok az oldalak, sortörések, betűk, képek és "
          "táblázatok. A betűkészletek beágyazódnak a fájlba, így a PDF minden gépen ugyanígy jelenik meg, a szöveg pedig "
          "kereshető és másolható."),
    ("p", "A <b>Táblázat</b> az aktív munkalap kitöltött részét helyezi el A4-es lapokon:"),
    ("bullets", [
        "álló tájolású lapon, ha az oszlopok elférnek, különben fekvőn;",
        "ha így sem fér el, legfeljebb 60%-ra kicsinyít, a maradék oszlopok pedig további lapokra kerülnek;",
        "a <b>rögzített</b> sorok és oszlopok minden lapon megismétlődnek (így a fejléc mindenhol látható);",
        "több lap esetén alul a munkalap neve és az oldalszám áll.",
    ]),
    ("h2", "Letöltés a gépre és megnyitás a böngészőben"),
    ("p", "A FluxOS fájljai a FluxOS-mappában vannak. Ha egy fájlra a gépen is szükséged van (például e-mailhez csatolnád), "
          "jelöld ki a <b>Fájlkezelőben</b>, és kattints a <b>Letöltés a gépre</b> gombra: a böngésző a szokásos módon letölti "
          "(általában a gép Letöltések mappájába). Mappa vagy több elem egyetlen zip-fájlként érkezik."),
    ("p", "PDF, kép vagy szövegfájl esetén a <b>Megnyitás a böngészőben</b> új lapon jeleníti meg a fájlt; onnan a böngésző "
          "megszokott eszközeivel nyomtathatod ki vagy mentheted el."),
    ("note", "Ehhez az appok egyszer engedélyt kérnek („fájlokat szeretne kiadni a gépre”). Ha a böngésző letiltja az új "
             "lapot, a FluxOS értesítést jelenít meg egy hivatkozással; arra kattintva megnyílik a lap."),
    ("h2", "Fájlok behozatala"),
    ("p", "Egy fájlt úgy hozhatsz be a gépről, hogy a gép fájlkezelőjéből a FluxOS <b>Fájlkezelő</b> ablakába húzod. Mappákat "
          "is behúzhatsz a tartalmukkal együtt. Az internetről letöltött fájlokat a csatolt <b>Letöltések</b> mappából is "
          "megnyithatod vagy átmásolhatod (lásd a Fájlkezelőnél)."),
    ("cpb", 12),
    ("h2", "Biztonsági mentés és visszaállítás"),
    ("p", "A pendrive elveszhet vagy meghibásodhat, ezért érdemes időnként biztonsági mentést készíteni. A <b>Beállítások</b> "
          "app <b>Mentés</b> oldalán a <b>Mentés…</b> gomb az összes dokumentumodat (a lomtár nélkül) és az appok adatait, "
          "például a naptár eseményeit, egyetlen zip-fájlba menti a gépre. A FluxOS előbb elmondja, mi fog történni, majd a "
          "böngésző ablakában kiválaszthatod, hová kerüljön a fájl; a javasolt név például "
          "<i>FluxOS-mentés-2026-12-13.zip</i>."),
    ("shot", "app:settings-backup.png", "Beállítások: mentés és visszaállítás", {"width": 12}),
    ("p", "A <b>Visszaállítás…</b> gombbal egy ilyen zip-fájlt választhatsz ki. A visszaállítás <b>semmit sem ír felül</b>:"),
    ("bullets", [
        "a mentett dokumentumok egy új, <i>Visszaállítás &lt;dátum&gt;</i> nevű mappába kerülnek a Dokumentumok közé; onnan te "
        "döntöd el, mit másolsz vissza a helyére;",
        "az appok adatai csak azoknál az appoknál töltődnek vissza, amelyeknek még nincsenek adataik (például egy új "
        "pendrive-on); a többi appot a FluxOS felsorolja, és az adataikat érintetlenül hagyja.",
    ]),
    ("note", "Az első mentéskor a Beállítások app engedélyt kér („biztonsági mentést szeretne készíteni”). Egy mentés "
             "legfeljebb 4 GB méretű lehet, és legfeljebb 65 535 fájlt tartalmazhat. A mentés (a széf kivételével) nem titkosított: a zip-fájlt "
             "bárki megnyithatja, aki hozzáfér a géphez. A széf titkosítva kerül a mentésbe; visszaállításkor csak akkor jön vissza, ha a meghajtón még nincs széf."),
    ("cpb", 10),

    # --- 7. Tippek és kérdések
    ("h1", "7. Tippek és gyakori kérdések"),
    ("qa", [
        ("Hol vannak a fájljaim?",
         "A FluxOS-mappán belül a <i>files</i> mappában. A FluxOS nélkül, a gép fájlkezelőjével is elérheted őket."),
        ("Elveszhet a munkám, ha kihúzom a pendrive-ot?",
         "A FluxOS minden mentést azonnal a mappába ír; a tálcán megjelenő „Mentve” felirat jelzi, hogy minden a lemezre "
         "került. Kihúzás előtt zárd be a böngészőlapot, és használd a gép „biztonságos eltávolítás” funkcióját."),
        ("Másik gépen nem jelenik meg a Folytatás gomb.",
         "A böngésző gépenként jegyzi meg a mappát. Új gépen kattints a <b>Mappa megnyitása</b> gombra, és válaszd ki újra a mappát."),
        ("Miért kér engedélyt egy app?",
         "Az appok elszigetelten futnak. Az engedélyt te adod meg, és a FluxOS a <i>system/grants.json</i> fájlban tárolja; "
         "ha törlöd ezt a fájlt, az appok újra engedélyt kérnek."),
        ("Megnyithatok Word- és Excel-fájlokat?",
         "Igen: a Dokumentum a .docx és az .odt, a Táblázat az .xlsx, az .ods és a .csv fájlokat nyitja meg. Ha egy fájlban "
         "olyasmi van, amit nem kezelnek (például makró, diagram vagy lábjegyzet), figyelmeztetnek erre, és a mentés új néven "
         "történik, hogy az eredeti megmaradjon."),
        ('Mi van, ha elfelejtem a széf jelszavát?',
         'A zárt széf <b>Kinyitás…</b> ablakában az <b>Elfelejtett jelszó…</b> gombbal a helyreállítási kóddal nyithatod ki, és új jelszót adhatsz meg. Ha a kód is elveszett, a széf tartalmát senki sem tudja visszaállítani.'),
        ("Milyen böngésző kell?",
         "Chrome, Edge, Chromium vagy más Chromium-alapú böngésző asztali gépen vagy laptopon (a Brave-ben csak egy kapcsoló "
         "bekapcsolása után). Firefoxban és Safariban a FluxOS csak olvasható módban fut."),
        ("Kell hozzá internet?",
         "Nem. A FluxOS mindent a mappából tölt be. Internetet csak a Hírolvasó használ, és csak az általad engedélyezett "
         "webhelyekhez: ezeknek csak a letöltéshez szükséges kérést küldi el, sütik nélkül."),
    ]),
    ("space", 10),
    ("h2", "Ami még készül"),
    ("p", "Később, megfontolásra: kétlépcsős azonosítás kódjai (TOTP) a Jelszókezelőben."),
]
