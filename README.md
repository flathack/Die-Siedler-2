# Die Siedler II – Veni, Vidi, Vici (Gold Edition v1.51) · Rust/WASM HD Remake

Originalgetreues, deterministisches Browser-Remake von **Die Siedler II (Gold Edition v1.51)** in **Rust + WebAssembly + WebGL2/WebGPU** mit moderner isometrischer HD-Grafik, Dual-Asset-Architektur und strikter Zero-Leak-Lizenzhygiene.

> **Projektregeln für Entwickler & KI-Agenten:** Siehe [AGENTS.md](./AGENTS.md) und [CLAUDE.md](./CLAUDE.md).

## 1. Architektur (Cargo Multi-Crate Workspace)

- `crates/s2-formats`: Rein in Rust geschriebene Binärparser, Encoder & CLI-Inspektor (`s2-inspect`) für alle Siedler-2-Gold-1.51-Formate (`.WLD`/`.SWD` inkl. aller 14 Blöcke & verschobener Block-Header, `.LST`, `.BOB` mit 6-Richtungs-Körper+Overlay-Komposition, `.IDX`/`.DAT`, IFF `.LBM`/`.BBM` inkl. ByteRun1 & `CRNG`-Paletten-Cycling, `GOU*.DAT`, `.GER`, `.RTX`, `SOUND.LST` & `SNG_*.DAT` XMIDI).
- `crates/s2-sim`: Deterministische Fixed-Timestep-Simulation (`20 Hz`, bit-identischer 64-Bit-State-Hash auf `x86_64` und `wasm32-unknown-unknown` über 10.000+ Ticks): Hex-/Dreiecks-Gelände, exakte Bauplatzregeln, Fahnen (8 Slots), Straßen/Eselstraßen/Wasserwege, alle 4 Völker & 35+ Gebäude, Bergbau-Nahrungspräferenzen, 12 Werkzeuge, Außenberufe & Geologen, Militär (5 Ränge, 1v1-Duelle, Grenzsteine, 3-Stufen-Nebel, Katapult), Seefahrt & Expeditionen, Save/Load & Replay.
- `crates/s2-ai`: Deterministische Computergegner-KI (Aufbau, Straßennetz, Rohstoffsuche, Engpass-Behebung, Militär & See-Expansion).
- `crates/s2-render`: 3D-Gouraud-Dreiecksgitter, Kamera mit Cursor-verankertem Zoom, pixelgenaues 3D-Höhen-Picking, Sub-Tick-Interpolation (`alpha`) und Sprite-/Partikel-Pipeline.
- `crates/s2-wasm`: Schlanke `wasm-bindgen`-Brücke zum Browser.
- `web/`: WebGL2/WebGPU-Frontend, lokaler IndexedDB-Importer, räumliche WebAudio-Engine, klassische verschiebbare Siedler-2-Fenster-Oberfläche und Playwright-E2E-Tests (Chromium & Firefox).

## 2. Dual-Asset-Modus & Zero-Leak-Garantie

1. **Standalone-HD-Modus:** Startet sofort ohne Originaldaten im Browser mit eigenem detaillierten isometrischen HD-Grafikpaket, prozeduralen Biom-Texturen, Synthese-Raumklang/Musik und eigenen Karten.
2. **Lokaler Gold-1.51-Import im Browser:** Über Ordner-Auswahl oder Drag-&-Drop werden lokale Originaldateien ausschließlich im Browser in **IndexedDB** dekodiert (**0 Bytes Upload**), inklusive Live-Umschalter **„HD Remaster ↔ Original 1.51 (xBRZ + Paletten-Cycling)“**.
3. **Automatisierte Hygiene:** `./scripts/hygiene-check.sh` prüft Arbeitsverzeichnis, Git-Index, Git-Historie und `web/dist/` bei jedem Build & CI-Lauf auf proprietäre Dateiendungen und lokale Systempfade.

## 3. GitHub-Roadmap (0 % → 100 %)

Die Umsetzung erfolgt strukturiert entlang von 7 Meilensteinen (**M1–M7**) und 15 aufeinander aufbauenden Issues (**#60–#74**) in [`flathack/Die-Siedler-2`](https://github.com/flathack/Die-Siedler-2/issues):

- **M1 (0–15 %):** `#60` Multi-Crate-Workspace, Zero-Leak-CI, 10k-Determinismus & WebGL2-Harness · `#61` Alle Gold-1.51-Binärparser, `s2-inspect` & lokaler Browser-Import
- **M2 (15–30 %):** `#62` Hex-Knoten-/Up-Down-Dreiecksgitter & exakte Bauplatzregeln · `#63` Fahnen (8 Slots), Straßen/Wasserwege, Träger, Eselstraßen & reservierendes Waren-Routing
- **M3 (30–50 %):** `#64` Alle 4 Völker, 35+ Gebäude, Produktionsketten, Schlosserei & Lagerlogistik · `#65` Sub-Tile-Bewegung, Planierer, 4 Baustufen, Außenarbeit, Wildtiere & Geologen
- **M4 (50–68 %):** `#66` Militär, Grenzsteine, 3-Stufen-Nebel, 5 Ränge, 1v1-Fahnen-Duelle & Katapult · `#67` Seefahrt, Küstenhäfen, Werft, Seehandel & Expeditionen · `#68` Computergegner-KI (`s2-ai`)
- **M5 (68–84 %):** `#69` 3D-Gouraud-Terrain, HD-Biome, Wasserbrandung, 3D-Picking & xBRZ-Originalmodus · `#70` Isometrische 4-Völker-HD-Sprite-Atlanten & Partikel · `#71` Räumliches WebAudio, Synthese-Foley & XMIDI/PCM
- **M6 (84–95 %):** `#72` Verschiebbare/anheftbare S2-Fenster-UI, Graphen, Minimap & Postkasten-Lupe · `#73` Römer- & Weltkampagne, Freies Spiel (7 Parteien), 2-Spieler-Splitscreen & In-Game-WLD-Editor
- **M7 (95–100 %):** `#74` Vollständige E2E-Gesamtabnahme (Chromium & Firefox), 256×256-Performance & Zero-Leak-Audit

## 4. Build, Tests & Qualitätssicherung

```bash
# Zero-Leak-Hygiene-Check (inkl. Selbsttest)
./scripts/hygiene-check.sh --self-test && ./scripts/hygiene-check.sh

# Formatierung, Clippy (-D warnings) & Rust-Tests
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# WebAssembly + Web-Bundle bauen & prüfen
./scripts/build-web.sh

# Playwright E2E-Tests in Chromium & Firefox
npm --prefix web test
```

## 5. Spielmodi, Steuerung & Features (Meilensteine M1–M7)

Alle Systeme sind als deterministische Rust-Simulation (`crates/s2-sim`, `crates/s2-ai`) implementiert und über `wasm-bindgen` im Browser verfügbar:

- **Wirtschaft & Logistik:** 4 Völker (Römer, Wikinger, Nubier, Asiaten) mit eigenen Architektur-IDs/Paletten, 32 Gebäudetypen (128 Architekturvarianten), vollständige Produktionsketten, 12 Werkzeuge mit Bestellmengen & Prioritätsbalken, Minen-Nahrungspräferenzen, automatische Berufsrekrutierung, HQ-/Lagerhaus-Sperren & Auslagern. Fahnen (8 Slots), Straßen/Wasserwege, Träger, Eselstraßen und reservierendes Routing laufen physisch getaktet.
- **Außenwelt:** Sub-Tile-Bewegung mit 6 Blickrichtungen und `alpha`-Interpolation, Planierer, 4 Gerüststufen, Förster/Holzfäller mit Fallanimation, Getreidefelder, Wildtiere, Geologen mit Rohstoffschildern (Klein/Mittel/Groß/Leer) und Kundschafter mit Nebelaufdeckung.
- **Militär & Seefahrt:** Grenzsteine & Gebietshoheit erst bei Besetzung, 3-Stufen-Nebel mit eingefrorenem Geister-Gebäudestand, 5 Ränge mit Goldmünzen-Beförderung & Goldzufuhr-Schalter, 4 Militär-Regler, 1v1-Fahnenduelle mit Eroberung/rauchender Ruine, Katapultbeschuss; Küstenhäfen, Werft (Ruderboote/Transportschiffe), automatischer Seehandel und vollständige Expeditionen bis zur Koloniegründung.
- **KI, Modi & Editor:** Deterministische KI (`s2-ai`) baut komplette Siedlungen, entsendet Geologen, expandiert militärisch und greift an. Römer-Kampagne (10 Kapitel) & Weltkampagne (9 Missionen), Freies Spiel (2–7 Parteien, Völker/KI, Bündnisse, Siegbedingungen, Geschwindigkeit Pause–8x), Save/Load, Replay, 2-Spieler-Splitscreen mit unabhängigen Kameras/Viewports und In-Game-Karteneditor mit `.WLD`-Export/Import & Startvalidierung.
- **UI:** Klassische verschiebbare/anheftbare Stein-/Holz-Fenster (Rechtsklick schließt, Pin verhindert Auto-Schließen), Kachel-Aktionsdialog + Doppelklick-Zentrierung, Gebäude-Inspektor (Produktivität, Puffer, Gold, Pause, Abriss, Lagerhaus-Sperren, Hafen-Expedition), Warenverteilung, Transportprioritäten, Werkzeugschmiede, Militär-Regler, Statistik mit 6 Zeitverlaufs-Graphen, Minimap mit Ebenenfiltern/Kamerarahmen, Postkasten mit „Gehe zu Ort“ und Live-Lupe. Tastenkürzel: `W` Warenverteilung, `T` Transport, `Z` Werkzeuge, `M` Militär, `G` Statistik, `N` Minimap, `P` Postkasten, `Esc` schließt das oberste Fenster.

## 6. Performance & Determinismus-Audit

- **256×256-Karten:** Terrain und Sprites werden über `build_terrain_mesh_visible` / `build_entity_instances_culled` frustum-geschnitten; im Benchmark werden > 92 % der Dreiecke und nicht-sichtbaren Sprites verworfen.
- **Gepinnte Golden-Hashes (identisch auf `x86_64` und `wasm32-unknown-unknown`):**
  - 10.000-Tick-Weltszenario: `0x8A7C_8726_6872_3460`
  - Deterministisches KI-Szenario (18.000 Ticks): `0xB843_F4A5_B773_09DD`
- **Zero-Leak-Hygiene:** `./scripts/hygiene-check.sh --self-test && ./scripts/hygiene-check.sh` prüft Arbeitsverzeichnis, Git-Index, gesamte Git-Historie und `web/dist/`.

## 7. Playwright-Abnahmematrix (Chromium & Firefox)

| Spec | Geprüfte Systeme |
| --- | --- |
| `foundation.spec.ts` | HD-Boot, WebGL2-Rendering, 10k-Determinismus |
| `building-sites.spec.ts` | Hex-Dreiecks-Bauplätze & Overlay-Symbole |
| `formats-import.spec.ts` | Lokaler IndexedDB-Import & WLD/WASM-Dekodierung |
| `terrain-hd-xbrz.spec.ts` | 3D-Gouraud-Terrain, HD-Biome, xBRZ-Modus |
| `roads-logistics.spec.ts` | 8-Slot-Fahnen, Straßen, Träger, Eselstraßen |
| `economy.spec.ts` | 4 Völker, Gebäude, Produktionsketten, Logistik |
| `outdoor-wuselfaktor.spec.ts` | Sub-Tile-`alpha`, Gerüste, Natur, Geologen, Nebel |
| `military.spec.ts` | Grenzsteine, 3-Stufen-Nebel, Ränge, Duelle, Katapult |
| `maritime.spec.ts` | Häfen, Schiffe, Seehandel, Expeditionen |
| `ai.spec.ts` | KI-Aufbau, Expansion, Angriffe, KI-Hash |
| `ui-windows.spec.ts` | Fenster, Inspektor, Statistiken/Graphen, Minimap, Postkasten-Lupe |
| `modes-editor.spec.ts` | Kampagnen, Freies Spiel (7), Splitscreen, WLD-Editor |
| `acceptance.spec.ts` | Gesamtabnahme, 256×256-Performance & Culling |
