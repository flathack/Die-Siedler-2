# AGENTS.md – Engineering Governance & Agent Playbook

Verbindliches Regelwerk für alle KI-Agenten und Entwickler in diesem Repository (**Die Siedler II – Veni, Vidi, Vici · Gold Edition v1.51 HD Browser-Remake**).

## 1. Unverhandelbare Kernregeln

1. **Zero-Leak-Lizenz- & Datenhygiene (Zwingend):**
   - Es dürfen **niemals** proprietäre Originaldateien (`.WLD`, `.SWD`, `.LST`, `.BOB`, `.LBM`, `.BBM`, `.DAT`, `.IDX`, `.RTX`, `.GER`, `.EXE`, `.SAM`, `.SNG`, `.GOG`, Sounds/Grafiken) oder lokale Systempfade ins Git-Repository, in Quelltexte/Dokumentation oder in `web/dist/` gelangen.
   - Vor jedem Commit und am Ende jedes Web-Builds muss `./scripts/hygiene-check.sh` grün durchlaufen.
   - Lokale Originaldaten dürfen ausschließlich über eine Laufzeit-Umgebungsvariable (`S2_GOLD_DIR=/pfad/zu/lokaler/installation`) read-only für lokale Korpus-Tests referenziert oder im Browser rein lokal per IndexedDB (**0 Bytes Upload**) importiert werden.

2. **Verbot von Prototyp-Abkürzungen:**
   - Keine bunten Kreise/Rechtecke als Gebäude- oder Siedler-Ersatz.
   - Kein Teleportieren von Waren zwischen Gebäuden; jede Ware durchläuft physisch Fahnen (8 Slots), Träger, Eselstraßen, Ruderboote oder Transportschiffe.
   - Keine vereinfachten Fantasieregeln: Bauplatzberechnung, Bergbau-Nahrungspräferenzen, 12 Werkzeuge, 5 Soldatenränge, Gebietserweiterung erst bei Soldatenbesetzung, 3-Stufen-Nebel und Expeditionen folgen exakt dem Original v1.51.

3. **Bit-identischer Determinismus (`x86_64` == `wasm32-unknown-unknown`):**
   - Die gesamte Spielsimulation in `crates/s2-sim` und `crates/s2-ai` läuft mit festem Zeitschritt (`20 Hz` / `50 ms`), strikt getrennt vom Renderer.
   - Keine plattformabhängigen Fließkomma-Operationen oder nichtdeterministische `HashMap`-Iterationen im Simulationszustand; ausschließlich Ganzzahl-/Festkomma-Arithmetik, `DeterministicRng` (SplitMix64) und `CanonicalHasher` (64-Bit Little-Endian).
   - Ein 10.000+-Ticks-Benchmark muss nativ (`cargo test`) und in WebAssembly (Playwright Chromium & Firefox) denselben 64-Bit-State-Hash liefern.

## 2. Multi-Crate-Architektur

| Pfad | Verantwortung |
| --- | --- |
| `crates/s2-formats` | Rein in Rust geschriebene Binärparser, Encoder & CLI-Inspektor (`s2-inspect`) für `.WLD`/`.SWD`, `.LST`, `.BOB`, `.IDX`/`.DAT`, `.LBM`/`.BBM`, `GOU*.DAT`, `REMAP.DAT`, `.GER`, `.RTX`, `SOUND.LST` & `SNG_*.DAT`. |
| `crates/s2-sim` | Deterministische Welt-, Gelände-, Bauplatz-, Straßen-/Fahnen-, Wirtschafts-, Außenarbeits-, Militär-, Nebel-, Seefahrts-, Kampagnen- und Editor-Simulation inkl. Save/Load & Replay. |
| `crates/s2-ai` | Deterministische Computergegner-KI (Aufbau, Straßennetz, Geologen, Engpass-Behebung, Militär & See-Expansion). |
| `crates/s2-render` | 3D-Gouraud-Dreiecksgitter, Kamera/Cursor-Zoom, exaktes 3D-Höhen-Picking, Sub-Tick-Interpolation (`alpha`) und Sprite-/Partikel-Instanzdaten. |
| `crates/s2-wasm` | Schlanke `wasm-bindgen`-Brücke zwischen Rust-Engine und Browser. |
| `web/` | WebGL2/WebGPU-Renderer, lokaler IndexedDB-Asset-Store (0 Bytes Upload), räumliche WebAudio-Engine, klassische verschiebbare Siedler-2-Fenster-UI und Playwright-E2E-Suite. |

## 3. GitHub-Issue-Workflow, Multi-Contributor-Regel & Definition of Done

1. **Strikte Multi-Contributor-Koordination (Zwingend):**
   - Vor der Auswahl jedes Issues **muss** geprüft werden, ob bereits ein anderer Contributor am Issue oder einem zugehörigen offenen PR arbeitet:
     `gh issue list --repo flathack/Die-Siedler-2 --state open --json number,title,assignees`
     `gh pr list --repo flathack/Die-Siedler-2 --state open`
   - **Niemals** ein Issue bearbeiten oder übernehmen, das bereits einem anderen Contributor (z. B. `Nekura`) zugewiesen ist!
   - Nur freie Issues (`assignees: []`) auswählen, deren Vorbedingungen erfüllt sind und die keine Dateikonflikte mit parallel von anderen Contributoren bearbeiteten Issues erzeugen.
   - Nach `--add-assignee flathack` sofort per `gh issue view <NR> --json assignees` gegenprüfen, dass kein paralleler Race-Claim vorliegt; vor jedem Push `git pull --rebase origin main` ausführen.
2. **Pflicht-Abnahmekriterien vor dem Schließen jedes Issues:**
   ```bash
   ./scripts/hygiene-check.sh --self-test && ./scripts/hygiene-check.sh
   cargo fmt --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   ./scripts/build-web.sh
   npm --prefix web test
   ```
   - Playwright muss sowohl in **Chromium** als auch in **Firefox** inklusive echtem WebGL2-Canvas-Rendering bestehen.
   - Erst nach sauberem Commit & `git push origin main` darf das Issue mit Referenz auf den Commit geschlossen werden.
