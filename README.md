# Die Siedler II · Rust & WebAssembly HD-Remake

Ein deutschsprachiger **Die-Siedler-II-HD-Klon** fuer den Desktop-Browser: deterministische **Rust-Simulation** in **WebAssembly**, echtes **WebGL2/WGSL-GPU-Dreiecks-Terrain**, **2×-Supersampling-HD-Architektur** fuer alle 4 Voelker und 32 Gebaeude, klassisches On-Tile-Aktionsmenue, Multi-Spieler-Statistiken, HD-Karteneditor mit `.WLD`-Export, Lockstep-Multiplayer und **100 % lokaler Gold-1.51-Datenimport**.

> **Rechtlicher & technischer Grundsatz:** Dieses oeffentliche Repository enthaelt ausschliesslich eigenen Code, eigene Testdaten und eigene prozedurale HD-Grafiken/Klaenge. Lokale Originaldateien einer vorhandenen Siedler-2-Installation werden niemals ins Repository uebernommen und verlassen beim Browser-Import niemals das Geraet.

## Schnellstart (ohne Originaldaten)

### Voraussetzungen
- Rust (`stable`) + Target `wasm32-unknown-unknown` + `wasm-pack`
- Node.js >= 20

### Bauen & im Browser starten

```bash
# 1. Native Rust-Tests, Formatierung & Lints
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 2. WebAssembly-Paket bauen
wasm-pack build crates/s2-wasm --target web --out-dir ../../web/pkg

# 3. Browserfassung starten
cd web
npm install
npm run dev
```

Anschliessend im Browser `http://127.0.0.1:5173` oeffnen und **„Demo: Gruenes Tal“**, **„Freies Spiel vs. KI“**, **„Grosser Kontinent (256×256)“** oder den **„HD-Karteneditor“** starten.

### Produktionsbuild & Browser-Tests (Chromium & Firefox)

```bash
cd web
npm run build        # Baut dist/ und prueft Paket-Hygiene automatisch
npm run test:e2e     # Startet Playwright-Tests in Chromium & Firefox
```

## Lokale Siedler-2-Dateien importieren (optional, 100 % lokal)

Auf dem Startbildschirm ueber **„Ordner auswaehlen“** oder **„Dateien auswaehlen“** lokale `.WLD`-, `.RTX`-, `.GER`-, `.LBM`- oder `SOUND.LST`-Dateien einbinden:
- **Roemerkampagne & Weltkarten:** Lokale `MISS200..209.WLD` werden automatisch mit `MIS_0000..0009.RTX` und `.GER`-Tagebuechern verknuepft.
- **Lokale Vorschau & PCM-Ton:** `.LBM`-Bilder werden clientseitig in RGBA dekodiert; `SOUND.LST` (8-Bit-Unsigned-11kHz-PCM) kann direkt ueber Web Audio abgespielt werden.
- **Datenschutz:** Alle Daten bleiben lokal im Browser (RAM/IndexedDB, 0 ausgehende Bytes) und lassen sich jederzeit ueber **„Lokalen Cache leeren“** entfernen.

## Architektur (Rust-Workspace & Web-Frontend)

- `crates/s2-inventory` — Schreibgeschuetztes Inventarwerkzeug mit Gold-1.51-Referenzpruefung
- `crates/s2-formats` — Dekoder fuer `WLD` (inkl. `.WLD`-Binaerexport), `IDX/DAT`, `LST` (inkl. `SOUND.LST` PCM/XMIDI & RLE-Bitmaps), `BOB`, `LBM/BBM` (ByteRun1 RGBA), `GER` (CP437) und `RTX`-Befehls-AST
- `crates/s2-sim` — Deterministische Simulation (bit-identisch ueber 50.000 Ticks, Nativ == WASM): Dual-Dreiecks-Gelaende (`T1`/`T2`) + Gouraud-Schattierung, alle 32 Gebaeude (inkl. Eselzucht), sichtbare Aussenarbeit, Eselstrassen mit 2. Eseltraeger, Wasserwege, Geologen mit sichtbaren Rohstoffschildern, Wildtiere, sichtbare 1v1-Schwertduelle, Katapultgeschosse, 3-stufige KI, Seefahrt/Expeditionen, Statistikverlauf, Karteneditor und Lockstep-Sync
- `crates/s2-render` — `wgpu` / WGSL-Dreiecks-Terrain-Vertexpuffer (`TerrainVertex`), Multi-DPR-Picking, Y-Sortierung und automatisches HD-Asset-Audit
- `crates/s2-wasm` — `wasm-bindgen`-Bruecke fuer Simulation, GPU-Terrain-Mesh, Editor-`.WLD`-Export und `WasmLockstep`
- `web/` — WebGL2-GPU-Dreiecks-Renderer (`gpu_terrain.js`), 2×-Supersampling-HD-Sprite-Atlas (`hd_sprites.js`), klassische S2-UI (`index.html`, `main.js`), Spatial Web Audio + `SOUND.LST`-Player (`audio.js`), Lockstep-Netzwerkadapter (`net.js`) & Playwright-E2E-Suite

## Weiterfuehrende Dokumentation

- [Spielregeln, offene Datenfragen & Abdeckungsmatrix](docs/rules-and-coverage.md)
- [Dateiformat-Befunde & RTX-Zuordnung](docs/format-specs.md)
- [HD-Grafiksatz & Medien-Herkunftsnachweis](docs/hd-art-spec.md)
- [Splitscreen-Eingabestudie (Chromium & Firefox)](docs/splitscreen-input-study.md)
- [Browser-Abnahme, 256×256-Leistung & Paket-Hygiene](docs/browser-qa-and-perf.md)
