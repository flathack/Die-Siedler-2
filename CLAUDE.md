# CLAUDE.md – Projektkontext, Befehle & Architekturrichtlinien

Dieses Dokument definiert die Arbeitsweise, Qualitätsstandards und Befehle für die Entwicklung am Rust/WASM-Browser-Remake von **Die Siedler II – Veni, Vidi, Vici (Gold Edition v1.51)**. Es gilt ergänzend zu [AGENTS.md](./AGENTS.md).

## Schnellbefehle

```bash
# 1. Zero-Leak-Hygiene prüfen (inkl. Kontaminations-Selbsttest)
./scripts/hygiene-check.sh --self-test && ./scripts/hygiene-check.sh

# 2. Formatierung & strenge Lints (0 Warnungen erlaubt)
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings

# 3. Rust Unit- & Determinismus-Tests (optional mit lokalem Read-Only-Korpus per Env-Variable)
cargo test --workspace
S2_GOLD_DIR="/pfad/zu/lokalen/originaldaten" cargo test -p s2-formats

# 4. CLI-Formatinspektor ausführen
cargo run -p s2-formats --bin s2-inspect -- <datei-oder-ordner>

# 5. WASM-Paket + Web-Frontend bauen (führt automatisch hygiene-check.sh auf web/dist/ aus)
./scripts/build-web.sh

# 6. Cross-Browser Playwright-E2E-Tests (Chromium & Firefox inkl. WebGL2 unter Xvfb)
npm --prefix web test
```

## Architektur- & Code-Konventionen

- **Strikte Trennung von Simulation und Darstellung:**
  - `crates/s2-sim` und `crates/s2-ai` kennen weder WebGL noch Browser-APIs. Alle Koordinaten, Fortschrittswerte (`progress_permille` `0..=1000`) und Zufallszahlen (`DeterministicRng`) sind plattformunabhängige Integer.
  - `crates/s2-render` projiziert den Simulationszustand mit Sub-Tick-Interpolation (`alpha` ∈ `[0.0, 1.0]`) in GPU-freundliche `f32`-Puffer für 60–144 FPS.
- **Dual-Asset-Architektur ohne Lizenzrisiko:**
  - **Standalone-HD:** Das Spiel startet ohne jegliche Originaldateien sofort spielbar im Browser mit prozeduralen/vorgerenderten HD-Texturen, detaillierten isometrischen 4-Völker-Sprite-Atlanten, Synthese-Foley/Musik und eigenen Karten.
  - **Lokaler Browser-Import:** Über Ordner-Auswahl oder Drag-&-Drop werden Originaldateien ausschließlich lokal in `IndexedDB` gespeichert (**0 Bytes Upload**) und direkt in WASM (`s2-formats`) dekodiert, inkl. Live-Umschaltung **HD Remaster ↔ Original 1.51 (xBRZ + Paletten-Cycling)**.
- **Zero-Leak-Disziplin:**
  - Schreibe niemals lokale Benutzer- oder Installationspfade in Code, Tests, Commit-Messages oder Markdown-Dateien.
  - Lege niemals `.WLD`, `.SWD`, `.LST`, `.BOB`, `.LBM`, `.BBM`, `.DAT`, `.IDX`, `.RTX`, `.GER`, `.EXE`, `.SAM` oder `.SNG`-Dateien im Workspace ab.

## GitHub-Arbeitsablauf & Multi-Contributor-Schutz (Roadmap #60–#74)

1. Offene Issues & offene PRs prüfen (`gh issue list --state open --json number,title,assignees`, `gh pr list --state open`). **Keinesfalls** ein Issue bearbeiten, das bereits einem anderen Contributor zugewiesen ist!
2. Freies Issue (`assignees: []`) mit erfüllten Abhängigkeiten wählen, sofort `--add-assignee flathack` setzen und Zuweisung gegen Race-Conditions verifizieren.
3. Vollständige Funktionalität in Rust + WASM + Web ohne Platzhalter implementieren.
4. Passende Unit-/Integrationstests in Rust und E2E-Tests in `web/tests/` ergänzen.
5. Komplette Prüfkette (`hygiene-check`, `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`, `build-web.sh`, `npm --prefix web test`) ausführen.
6. `git pull --rebase origin main` ausführen, auf `origin/main` committen & pushen und erst danach das GitHub-Issue schließen.
