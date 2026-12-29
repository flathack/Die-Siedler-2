# Browser-Abnahme, 256×256-Leistungsbericht und Paket-Hygiene (Issues #27 & #50)

## 1. Dokumentiertes Referenzgeraet

- **CPU:** AMD Ryzen 7 7800X3D (8 Kerne / 16 Threads, x86_64)
- **GPU:** NVIDIA GeForce RTX 5070 Ti + AMD Radeon 610M
- **Betriebssystem:** Linux (x86_64)
- **Getestete Browser:** Chromium (Playwright Desktop Chrome) & Firefox (Playwright Desktop Firefox)

## 2. Automatisierte Browser-Abnahme (Chromium & Firefox)

Ausgefuehrt ueber `cd web && npm run build && npm run test:e2e`:

| Testfall | Chromium | Firefox | Abgedeckte Issues |
|---|---|---|---|
| WASM-Determinismus 10.000 Schritte (`243e0b9045d10abc` == Nativ) & HD-Asset-Audit (0 fehlend, 0 Platzhalter) | Bestanden | Bestanden | #4, #26, #31 |
| Lokaler Datei-Import (Duplikaterkennung, 0 Bytes Netzwerk-Leak, Cache loeschen, Demo unbeeintraechtigt) | Bestanden | Bestanden | #5, #29 |
| GPU-Dreiecks-Terrain (>200 Dreiecke), On-Tile-Aktionsmenue, 5-Tab-Verwaltung (inkl. Militaer & Werkzeuge), Statistik-Chart, Holzkette + Wegabriss, benannter IndexedDB Save/Reload | Bestanden | Bestanden | #32–#42, #47 |
| Lockstep-Sync + Desync-Erkennung, Testkampagne, Splitscreen, HD-Karteneditor (Rohstoffcheck, `.WLD`-Binaerexport, Testspiel) & 256×256-Kontinent-Lasttest | Bestanden | Bestanden | #44, #48, #49, #50 |

**Gesamtergebnis Browser-Suite:** **8 / 8 Tests bestanden** (4 Chromium + 4 Firefox, Laufzeit 10.7 s).

## 3. 1080p-Leistungsmessung auf der 256×256-Kontinentkarte (Issue #50)

Gemessen im Chromium-Browser bei `1920 × 1080` auf der 256×256-Kontinentkarte (`WasmGame::new_large_256`, 65.536 Kartenfelder, 500 vorausgelaufene Ticks + 60 gemessene aufeinanderfolgende Frames):

- **Simulationszeit (500 Ticks in WASM auf 256×256):** `54.9 ms` (`0.11 ms` pro Tick bei einem Budget von `50 ms`/Tick)
- **Mittlere Frame-Berechnung (Tick + 2.712 Terrain-Dreiecke + 1.488 sichtbare Objekte):** `1.75 ms` (`P95: 2.30 ms`) -> **60 FPS mit grosser Reserve**
- **Sichtbare Dreiecke im GPU-Terrain-Puffer:** `2.712` (`24.408` Floats)
- **Sichtbare tiefensortierte Objekte:** `1.488`
- **JS-Heap-Speicherverbrauch:** `38 MB` (stabil)
- **50.000-Tick-Replay-Determinismus (`cargo test -p s2-sim`):** Bit-identischer 64-Bit-Zustandshash ueber 50.000 Ticks bestaetigt.

## 4. Lokaler Pruefbericht Gold 1.51 (nur lokal erzeugt, nicht im Git!)

Ausgefuehrt mit `cargo run -p s2-inventory` und `cargo run -p s2-formats` gegen die lokale Installation (Berichte liegen ausschliesslich im gitignorierten Ordner `local_reports/`):

- **Inventar (`s2-inventory`):** `360` Dateien erfasst (`MAPS=10`, `MAPS2=9`, `MAPS3=18`, `MAPS4=12`, `MISSIONS=30 RTX`, Datentraegerverweise `SETTLERS2.gog` & `SETTLERS2.ins`, Gold-1.51-Referenz `erfuellt = true`, 0 DOS-Programme ausgefuehrt).
- **WLD-Karten (`s2-formats`):** **49 / 49 erfolgreich geparst** (inkl. 2-Byte-Block-0-Verschiebung bei `AKARTE08.WLD`) + `.WLD`-Binaerexport im Editor.
- **RTX-Dateien:** **30 / 30 geparst** (inkl. vollstaendigem Befehls-AST fuer `!ENABLE_HOUSE`, `!DISABLE_HOUSE`, `!ADD_ANIMAL`, `!SET_HARBOR`, `!SET_PORTAL`, `!ADD_WARE`, `!ADD_PEOPLE`).
- **Weitere Dateifamilien:** `IDX/DAT` 4/4, `LST` 52/52 (inkl. `SOUND.LST` PCM8/XMIDI-Trennung & RLE-Bitmap-Dekoder), `BOB` 3/3 (Link-Tabellen), `LBM` 43/43 (ByteRun1 RGBA-Dekoder), `BBM` 6/6, `GER` 80/80.

## 5. Paket-Hygiene & Netzwerkpruefung

- `web/scripts/check-hygiene.mjs` laeuft automatisch nach `npm run build` und bestaetigt: **0 Originaldateien**, **0 lokale Host-Pfade** im Auslieferungspaket (`web/dist/`).
- Der Playwright-Netzwerktest bestaetigt: **0 ausgehende Anfragen** fuer lokal importierte Dateinamen oder Inhalte.

## 6. Bekannte Grenzen (transparent dokumentiert)

1. Original-DOS-EXE (`S2.EXE`) wird weder dekompiliert noch ausgefuehrt; Spielregeln sind eigenstaendig und vollstaendig deterministisch in Rust implementiert.
2. Zwei getrennte USB-Maeuse im Splitscreen werden von Standard-Browsern nicht unterstuetzt (Alternative: Maus + Gamepad/Tastatur, siehe [splitscreen-input-study.md](splitscreen-input-study.md)).
3. Lokaler Mehrspieler ueber mehrere Tabs nutzt `BroadcastChannel`; fuer Internet-Partien zwischen verschiedenen Rechnern kann im Lobby-Dialog ein optionales WebSocket-Relay angegeben werden.
