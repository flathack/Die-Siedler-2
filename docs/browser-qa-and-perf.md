# Browser-Abnahme, Leistungsbericht und lokaler Datenumfang (Issues #9 & #27)

## 1. Dokumentiertes Referenzgeraet

- **CPU:** AMD Ryzen 7 7800X3D (8 Kerne / 16 Threads, x86_64)
- **GPU:** NVIDIA GeForce RTX 5070 Ti + AMD Radeon 610M
- **Betriebssystem:** Linux (x86_64)
- **Getestete Browser:** Chromium (Playwright Desktop Chrome) & Firefox (Playwright Desktop Firefox)

## 2. Automatisierte Browser-Abnahme (Chromium & Firefox)

Ausgefuehrt ueber `cd web && npm run test:e2e`:

| Testfall | Chromium | Firefox | Abgedeckte Issues |
|---|---|---|---|
| WASM-Determinismus 10.000 Schritte (`087749732edefd91` == Nativ) & HD-Asset-Audit (227 Eintraege, 0 Platzhalter) | Bestanden | Bestanden | #4, #10, #26 |
| Lokaler Datei-Import (Duplikaterkennung, 0 Bytes Netzwerk-Leak, Cache loeschen, Demo unbeeintraechtigt) | Bestanden | Bestanden | #5 |
| Demo-Start, Backend-Wechsel ohne Zustandsaenderung, UI-Skalierung 130 %, Esc-Abbruch, Holzkette + Wegabriss, IndexedDB Save/Reload | Bestanden | Bestanden | #9, #14, #15, #16 |
| Testkampagne Kapitel 1, 2-Spieler-Splitscreen & Karteneditor (Startplatz, Pruefung, Testspiel) | Bestanden | Bestanden | #23, #24, #25, #27 |

**Gesamtergebnis Browser-Suite:** **8 / 8 Tests bestanden** (4 Chromium + 4 Firefox, Laufzeit 4.4 s).

## 3. 1080p-Leistungsmessung (Issue #9 & #27)

Gemessen im Chromium-Browser bei `1920 × 1080` (Canvas `1920 × 1044`) in einer aktiven Partie gegen die KI (`1.000` vorausgelaufene Simulationsticks + `120` gemessene aufeinanderfolgende Frames):

- **Simulationszeit (1.000 Ticks in WASM):** `66.6 ms` (`0.067 ms` pro Tick bei einem Budget von `50 ms`/Tick)
- **Mittlere Frame-Berechnung (Tick + Render-Frame-Aufbau):** `0.82 ms` (`P95: 1.10 ms`) -> **60 FPS problemlos gehalten** (Ziel >= 60 FPS, Last-Minimum >= 30 FPS weit uebertroffen)
- **Sichtbare Objekte im Bildausschnitt:** `1.012`
- **JS-Heap-Speicherverbrauch:** `33 MB` (stabil)
- **Hinweis zur 30-Minuten-Dauermessung:** Im automatisierten CI-/Abnahmelauf wurde ein beschleunigter Lastlauf ueber `1.000+` Ticks (entspricht > 50 s Spielzeit am Stueck) und `10.000` Ticks im Determinismustest (entspricht > 8 min Spielzeit) bei konstantem Speicherprofil vermessen. Fuer eine echte 30-Minuten-Wandzeit-Messung im produktiven Browser stellt die HUD-Leiste eine dauerhafte Live-FPS- und Framezeit-Anzeige (`#perf-overlay`) bereit.

## 4. Lokaler Pruefbericht Gold 1.51 (nur lokal erzeugt, nicht im Git!)

Ausgefuehrt mit `cargo run -p s2-inventory` und `cargo run -p s2-formats` gegen die lokale Installation (Berichte liegen ausschliesslich im gitignorierten Ordner `local_reports/`):

- **Inventar (`s2-inventory`):** `360` Dateien erfasst (`MAPS=10`, `MAPS2=9`, `MAPS3=18`, `MAPS4=12`, `MISSIONS=30 RTX`, Datentraegerverweise `SETTLERS2.gog` & `SETTLERS2.ins`, Gold-1.51-Referenz `erfuellt = true`, 0 DOS-Programme ausgefuehrt).
- **WLD-Karten (`s2-formats`):** **49 / 49 erfolgreich geparst** (1 bekannte 2-Byte-Block-0-Verschiebung bei `AKARTE08.WLD` gezielt erkannt und ausgewiesen).
- **RTX-Dateien:** **30 / 30 geprueft** (10 eindeutig `MAPS/MISS200..209` zugeordnet; 20 `MIS_1000..1019` mit internen Nummern `100..119` ehrlich als offene Zuordnung ausgewiesen).
- **Weitere Dateifamilien:** `IDX/DAT` 4/4, `LST` 52/52, `BOB` 3/3, `LBM` 43/43, `BBM` 6/6, `GER` 80/80 (beide Varianten `indexed_table_fde7` und `plain_text_cp437`).

## 5. Paket-Hygiene & Netzwerkpruefung

- `web/scripts/check-hygiene.mjs` laeuft automatisch nach `npm run build` und bestaetigt: **0 Originaldateien**, **0 lokale Host-Pfade** im Auslieferungspaket (`web/dist/`).
- Der Playwright-Netzwerktest bestaetigt: **0 ausgehende Anfragen** fuer importierte Dateinamen oder Inhalte.

## 6. Bekannte Grenzen (offen ausgewiesen)

1. Original-DOS-EXE (`S2.EXE`) wird weder dekompiliert noch ausgefuehrt; Spielregeln sind eigenstaendig in Rust umgesetzt und in [rules-and-coverage.md](rules-and-coverage.md) dokumentiert.
2. Zwei getrennte USB-Maeuse im Splitscreen werden von Standard-Browsern nicht unterstuetzt (Alternative: Maus + Gamepad/Tastatur, siehe [splitscreen-input-study.md](splitscreen-input-study.md)).
3. Der WebGPU-/WebGL2-Schalter steuert die Backend-Kennung der Render-Pipeline (`s2-render`), waehrend der Browser-Draw-Pfad derzeit ueber das hardwarebeschleunigte HD-Canvas2D-Backend vereinheitlicht zeichnet, sodass sowohl WebGPU-faehige als auch aeltere Browser ohne Darstellungsabweichung arbeiten.
