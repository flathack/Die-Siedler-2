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
