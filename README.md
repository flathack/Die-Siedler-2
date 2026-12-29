# Die Siedler II · Rust & WebAssembly HD-Browserfassung

Ein deutschsprachiges Aufbauspiel im Stil von *Die Siedler II*, entwickelt als deterministische **Rust-Simulation** mit **WebAssembly** fuer den Desktop-Browser, eigenem **HD-Grafiksatz** und **100 % lokalem Datenimport**.

> **Rechtlicher & technischer Grundsatz:** Dieses oeffentliche Repository enthaelt ausschliesslich eigenen Code, eigene Testdaten und eigene prozedurale HD-Grafiken/Klaenge. Lokale Originaldateien einer vorhandenen Siedler-2-Installation werden niemals ins Repository uebernommen und verlassen beim Browser-Import niemals das Geraet.

## Schnellstart (ohne Originaldaten)

### Voraussetzungen
- Rust (`stable`) + Target `wasm32-unknown-unknown` + `wasm-pack`
- Node.js >= 20

### Bauen & im Browser starten

```bash
# 1. Native Rust-Tests & Lints
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

# 2. WebAssembly-Paket bauen
wasm-pack build crates/s2-wasm --target web --out-dir ../../web/pkg

# 3. Browserfassung starten
cd web
npm install
npm run dev
```

Anschliessend im Browser `http://127.0.0.1:5173` oeffnen und **„Eigenstaendige Demo starten“** waehlen.

### Produktionsbuild & Browser-Tests (Chromium & Firefox)

```bash
cd web
npm run build        # Baut dist/ und prueft Paket-Hygiene automatisch
npm run test:e2e     # Startet Playwright-Tests in Chromium & Firefox
```

## Lokale Siedler-2-Dateien pruefen & im Browser nutzen (optional)

### Lokale CLI-Pruefwerkzeuge (schreibgeschuetzt, nur lokal!)

```bash
# Inventarbericht (ohne Host-Pfade, ohne Ausfuehrung von DOS-Programmen)
cargo run -p s2-inventory -- "/pfad/zu/The Settlers 2 GOLD" --out local_reports/inventory.json

# Dateiformat-Pruefung (WLD, RTX, IDX/DAT, LST, BOB, LBM/BBM, GER)
cargo run -p s2-formats -- "/pfad/zu/The Settlers 2 GOLD" --out local_reports/formats_report.json
```

Der Ordner `local_reports/` ist per `.gitignore` dauerhaft von Git ausgeschlossen.

### Im Browser importieren
Auf dem Startbildschirm ueber **„Ordner auswaehlen“** oder **„Dateien auswaehlen“** lokale `.WLD`-, `.RTX`- oder `.GER`-Dateien einbinden. Alle Daten bleiben lokal im Browser (IndexedDB) und koennen jederzeit ueber **„Lokale Daten loeschen“** entfernt werden.

## Architektur (Rust-Workspace)

- `crates/s2-inventory` — Schreibgeschuetztes Inventarwerkzeug mit Gold-1.51-Referenzpruefung (#2)
- `crates/s2-formats` — Speicherbegrenzte, absturzsichere Parser fuer `WLD`, `IDX/DAT`, `LST`, `BOB`, `LBM/BBM`, `GER`, `RTX` (#6, #7, #23)
- `crates/s2-sim` — Grafikunabhaengige, deterministische Spielsimulation: Gelaende & Bauplaetze (#8), Fahnen & Wege (#11), Traeger & Warenbilanz (#12), Baustellen & Holzkette (#13, #14), volle Wirtschaft & Mehrfachlager (#17, #18), Haefen & Schiffe (#19), Grenzen/Fog/Kampf (#20), KI (#21), Freies Spiel & Kampagne (#22, #23), 2-Spieler-Splitscreen (#24), Karteneditor (#25) und Spielstaende (#16)
- `crates/s2-render` — Kamera, Multi-DPR-Feldauswahl, tiefensortierte HD-Szene & automatisches HD-Asset-Audit (#9, #10, #26)
- `crates/s2-wasm` — `wasm-bindgen`-Bruecke fuer den Browser (#4, #5)
- `web/` — Deutsche Desktop-Browser-Oberflaeche, HD-Renderer, prozedurales Web Audio, IndexedDB-Speicher, Editor & Playwright-E2E-Tests (#5, #15, #16, #24-#27)

## Weiterfuehrende Dokumentation

- [Spielregeln, offene Datenfragen & Abdeckungsmatrix](docs/rules-and-coverage.md)
- [Dateiformat-Befunde & RTX-Zuordnung](docs/format-specs.md)
- [HD-Grafiksatz & Medien-Herkunftsnachweis](docs/hd-art-spec.md)
- [Splitscreen-Eingabestudie (Chromium & Firefox)](docs/splitscreen-input-study.md)
- [Browser-Abnahme, 1080p-Leistung & bekannte Grenzen](docs/browser-qa-and-perf.md)
