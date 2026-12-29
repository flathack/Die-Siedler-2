# Lokaler Inspektor

Die eigenständige Seite läuft mit Vite, Rust und dem Rust-Target `wasm32-unknown-unknown`.
Solange das Workspace-Setup aus #60 fehlt, lassen sich die Werkzeuge im Verzeichnis `web` mit `npm install --no-save --package-lock=false vite @playwright/test` bereitstellen.

1. `sh build-inspector.sh` baut die lokale WASM-Datei.
2. `npx vite` starten und `/import.html` öffnen.
3. Einen Ordner wählen oder auf das Feld ziehen. Ein erfolgreicher Import ersetzt die Daten dieser Browser-Origin. Mit „Lokale Dateien löschen“ den Speicher leeren.

Die Vorschau liest LBM/BBM (PBM, ILBM, ByteRun1, CMAP und CRNG-Metadaten) und CP437-TXT bis 16 MiB pro Datei. Bilder sind auf 2048 × 2048 Pixel begrenzt. Weitere importierte Dateitypen werden nur gespeichert.

Der native Aufruf aus dem Repository-Stamm ist `cargo run --manifest-path crates/s2-formats/Cargo.toml --bin s2-inspect -- DATEI`. Pro erfolgreicher Datei wird eine JSON-Zeile ausgegeben.

Für die synthetischen Browsertests im Verzeichnis `web` zuerst `npx playwright install chromium firefox` und dann `npx playwright test -c import.playwright.config.ts` ausführen. Die Tests bauen WASM selbst.
