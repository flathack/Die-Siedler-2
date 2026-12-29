# Die Siedler II – Veni, Vidi, Vici (Gold Edition v1.51) · Rust/WASM HD Remake

Originalgetreues, deterministisches Browser-Remake von **Die Siedler II (Gold Edition v1.51)** in **Rust + WebAssembly + WebGL2/WebGPU** mit Dual-Asset-Architektur und strikter Zero-Leak-Lizenzhygiene.

## Architektur (Cargo Multi-Crate Workspace)

- `crates/s2-formats`: Rein in Rust geschriebene Binärparser, Dekoder & CLI-Inspektoren für alle Siedler-2-Formate (`.WLD`/`.SWD`, `.LST`, `.BOB`, `.IDX`/`.DAT`, `.LBM`/`.BBM`, `GOU*.DAT`, `.GER`, `.RTX`, `SOUND.LST`/`SNG`).
- `crates/s2-sim`: Deterministische Fixed-Timestep-Simulation (Hex-/Dreiecks-Gelände, Bauplatzregeln, Fahnen, Straßen, Eselstraßen, Wasserwege, alle 4 Völker & 35+ Gebäude, Außenberufe, Militär, Nebel des Krieges, Seefahrt, Expeditionen, Save/Load & Replay).
- `crates/s2-ai`: Deterministische Computergegner-KI (Aufbau, Straßennetz, Rohstoffsuche, Engpass-Behebung, Militär & Expansion).
- `crates/s2-render`: 3D-Gouraud-Dreiecksgitter, Kamera/Cursor-Zoom, 3D-Höhen-Picking, Sub-Tick-Interpolation (`alpha`) und Sprite-/Partikel-Pipeline.
- `crates/s2-wasm`: Schlanke `wasm-bindgen`-Brücke zum Browser.
- `web/`: WebGL2/WebGPU-Frontend, räumliche WebAudio-Engine, klassische verschiebbare Siedler-2-Fenster-Oberfläche und Playwright-E2E-Tests (Chromium & Firefox).

## Dual-Asset-Modus & Zero-Leak-Garantie

1. **Standalone-HD-Modus:** Startet sofort ohne Originaldaten im Browser mit eigenem isometrischen HD-Grafikpaket, prozeduralen Texturen, Synthese-Audio und eigenen Karten.
2. **Lokaler Gold-1.51-Import im Browser:** Optionale Dekodierung eines lokalen Originalordners rein im Browser (IndexedDB, **0 Bytes Upload**). Es befinden sich keinerlei proprietäre Originaldaten oder lokale Systempfade in diesem Repository oder im Web-Build (`web/dist/`), abgesichert durch `./scripts/hygiene-check.sh`.

## Entwicklung & Qualitätssicherung

```bash
# 1. Zero-Leak-Hygiene-Check (inkl. Selbsttest)
./scripts/hygiene-check.sh --self-test && ./scripts/hygiene-check.sh

# 2. Formatierung, Clippy & Rust-Tests
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 3. WebAssembly + Web-Frontend bauen
./scripts/build-web.sh

# 4. Playwright E2E-Tests (Chromium & Firefox)
npm --prefix web test
```
