# egui-próba (spike)

**Kérdés:** elég gyors és elég kicsi-e az egui a mostani framebuffer-ABI-n,
saját szoftveres raszterizálóval (A változat)? Ha nem, jön a WebGL-es
host-renderelés (B változat).

## Feltételek

| # | Feltétel | Cél |
|---|---|---|
| 1 | wasm-méret (wasm-opt után) | ≤ 3 MB |
| 2 | képkocka görgetés közben, 1920×1080 @2× | ≤ 16 ms |
| 3 | magyar billentyűzet: ő, ű, AltGr (@ { } [ ]), Ctrl+C/V/Z | hibátlan |

## Futtatás

```bash
./build.sh          # ha még nincs dist/
./spike.sh          # az „egui próba” app (SIMD-del, lásd .cargo/config.toml)
```

Az appban a **Mérés** menüben két mérés van:

- **Élő mérés (ebben az ablakban):** 120 képkockán át görgeti a táblázatot a
  valódi ablakban, az aktuális renderelési móddal. Méri az app idejét, a
  host idejét és a képkockák közti időt (fps). **Ez dönt a B változatról:**
  teljes képernyős ablakkal, HiDPI kijelzőn futtasd.
- **Szoftveres mérés (háttérben, 4 méret):** az első kör mérése, változatlanul.

Az alsó állapotsor mutatja az aktuális módot (WebGL vagy szoftveres). Az
összehasonlításhoz a szoftveres mód kikényszeríthető: `index.html?render=fb`.

## Natív eredmények (ebben a környezetben, x86-64, 3 futás legjobbja)

| Méret | Pixel | Átlag | ebből raszter |
|---|---|---|---|
| 1280×720 @1× | 1280×720 | 7,9 ms | 6,8 ms |
| 1920×1080 @1× | 1920×1080 | 13,3 ms | 11,9 ms |
| 1440×900 @2× | 2880×1800 | 27,8 ms | 26,5 ms |
| 1920×1080 @2× | 3840×2160 | 43,6 ms | 42,2 ms |

Az egui (UI-logika és tesszelláció) képkockánként 1–2 ms, a többi a
raszterizálás. A wasm a böngészőben jellemzően 1,3–2× lassabb a natívnál,
ezért a 2. feltétel valószínűleg **nem** teljesül a teljes képernyős 2×-es
esetben. Egy reális, 960×600-as appablak 2×-en kb. 1,15 MP, ami nagyjából
az 1280×720 @1× eset.

## Ami még nyitott (csak a böngészőben mérhető)

- a valós wasm-méret és a SIMD hatása;
- hogy kerül-e `__wbindgen_*` import a modulba (az `ahash` → `getrandom` miatt).
  A host ilyenkor csonkot tesz a helyére, és a konzolra `stubbed import` figyelmeztetést ír.

## 2. kör: B változat (WebGL2, mesh mód)

Az első kör nálad mért eredménye (wasm, Chrome) gyakorlatilag megegyezett a
natívval: 1920×1080 @2×-en 41,4 ms, ebből 39,7 ms a raszterizálás. A 2.
feltétel tehát elbukott, ezért készült el a mesh mód (ARCHITECTURE.md, D7).

**Itt ellenőrizve:**
- **Host:** a C-szonda mesh módban, 2×-es DPR-rel kirajzolja a textúrát, a
  textúrafoltot, a clip-téglalapot és az előszorzott keverést; a kontextusvesztést
  túléli; a `?render=fb` tartalék működik (host_test.py, 29/29).
- **Arany-teszt:** ugyanazok az egui-menetek WebGL-lel és szoftveresen.
  Átlagos eltérés 0,000, legnagyobb pixeleltérés 1 (1×) és 3 (2×) a 255-ből
  (golden_test.py).
- Egy képkocka a spike-appban kb. 125 KB (kb. 6000 csúcspont).

**Nálad mérendő:** Élő mérés teljes képernyőn, 2×-en. Cél: app + host ≤ 16 ms,
és a képkockák közti idő kb. 16,7 ms (60 fps).
