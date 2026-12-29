# Spielregeln, offene Datenfragen und Abdeckungsmatrix (Issue #3)

Dieses Dokument trennt nachvollziehbar zwischen **belegten** Fakten aus der lokalen Installation (README/Dateistrukturen), **beobachtetem** Spielverhalten, eigenen **Designentscheidungen** der Rust-Engine und noch **offenen Fragen**. Es enthaelt keine kopierten Originaltexte oder -grafiken.

## 1. Regelkatalog mit reproduzierbaren Testfaellen

| Bereich | Startlage | Eingabe | Erwartetes Ergebnis | Herkunft | Automatisierter Test |
|---|---|---|---|---|---|
| **Bauplatz** | Ebene, Hang, Wald, Fels, Gebirge, fremdes Gebiet | `PlaceBuilding` je Groesse (`Hut`, `House`, `Castle`, `Mine`, `Harbor`) | Pruefung liefert exakten Ablehnungsgrund (`BlockedByTree`, `BlockedByStone`, `RequiresMountain`, `NotOwnedTerritory`, `SiteTooSmall`) | Belegt + Designentscheidung | `s2_sim::map::tests::build_rejection_reasons_are_specific` |
| **Auftrag (Baustelle)** | HQ mit begrenzten Brettern/Steinen + angeschlossene Baustelle | `PlaceBuilding` + `BuildRoad` | Baustelle fordert fehlende Baustoffe & Bauarbeiter an, schreitet erst mit Material+Arbeiter fort, nimmt erst nach Fertigstellung Betrieb auf | Beobachtet + Designentscheidung | `milestone3_vertical_slice::issue13_cancel_demolish_and_rebuild_frees_site_and_reservations` |
| **Warentransport (2 Abnehmer, 1 Brett)** | HQ mit exakt **1 Brett**, zwei angeschlossene Baustellen A und B (Weg zu A ueber Zwischenfahne) | Bau von A & B, Wegabriss waehrend Transport, spaeterer Wiederanschluss | Das eine Brett wird fuer A reserviert, bleibt bei Wegabriss bilanzsicher erhalten (kein Verlust/keine Doppelzustellung) und erreicht nach Wiederanschluss A genau einmal | Designentscheidung (Tie-Breaker nach aelterer `BuildingId`; exakte Original-Priorisierung bei gleichzeitigem Bedarf bleibt als offene Frage vermerkt) | `issue03_rules_and_determinism::issue03_rule_two_consumers_one_plank_reservation_break_and_redelivery` |
| **Berufswechsel** | HQ ohne Holzfaeller und ohne Aexte, aber mit Helfern | Holzfaellerhuette fertigstellen | Betrieb zeigt konkret `WaitReason::MissingTool(Axe)` statt pauschal fehlendem Arbeiter; mit Axt erfolgt Umwandlung `Helper + Axe -> Woodcutter` | Belegt + Beobachtet | `issue03_rules_and_determinism::issue03_rule_professions_warehouse_fog_combat_and_objectives` |
| **Lagerregeln** | HQ allein vs. HQ + zweites Lagerhaus | `SetWarehouseWarePolicy(Evict)` | Ohne zweites annehmendes Lager wird kein Bestand zerstoert; mit zweitem Lager wandert die Ware bilanzsicher ins Ziellager | Belegt (Gold-README: Wareneinlagerung/Auslagerung) | `milestone4_and_5_systems::issue18_two_warehouses_evict_and_food_distribution_weights` |
| **Sicht (Fog of War)** | 2-Spieler-Partie mit aktivierter Aufklaerung | Startlage + Bewegung von Spaehern/Einheiten | Unterscheidet `Unexplored`, `Explored` und `Visible`; gegnerische Bauten/Einheiten bleiben ausserhalb aktiver Sicht verborgen | Belegt (Gold-README: Aufklaerung) | `milestone4_and_5_systems::issue24_local_two_player_independent_fog_and_deterministic_simultaneous_commands` |
| **Kampf & Buendnis** | Zwei Spieler im selben Team mit besetzten Baracken | `AttackBuilding` auf Verbuendeten | Buendnisbruch macht Angegriffenen und dessen Verbuendete sofort zu Feinden; Einzelkaempfe sind bei festem Seed reproduzierbar | Belegt (Gold-README: Buendnisse) + Designentscheidung | `milestone4_and_5_systems::issue20_territory_combat_determinism_and_alliance_betrayal` |
| **Missionsziele** | Testkampagne Kapitel 1 mit gesperrtem Saegewerk | Bau von Holzfaeller -> Ereignis -> Brettproduktion | Sperre greift vor Ereignis; Ereignis schaltet Saegewerk frei & wechselt Ziel; Speichern vor/nach Ereignis loest weder doppelt aus noch ueberspringt es | Designentscheidung | `milestone4_and_5_systems::issue23_campaign_locks_events_save_idempotency_and_unlock_next` |

## 2. Ausdruecklich offene Fragen / Abweichungen

1. **Feinprioritaet bei identischem Baustellen-Bedarf (2 Abnehmer, 1 Brett):** Unsere Engine bedient deterministisch zuerst die niedrigere `BuildingId` (aelterer Bauauftrag). Ob die Original-DOS-EXE stattdessen nach kuerzester Fahnenentfernung oder zyklischem Gebaeude-Index vergibt, ist nicht aus den Datendateien ablesbar und daher als *Designentscheidung* markiert.
2. **Kampfformel im Detail:** Die Rang-Gewichtung (`1..5`) und Trefferpunkte sind reproduzierbar modelliert, aber nicht aus `S2.EXE` dekompiliert.
3. **Unbekannte WLD-Ebenen 7 & 9:** Werden vom Parser eingelesen und im Bericht protokolliert, beeinflussen die Spielregeln derzeit nicht.
4. **RTX-Dateien `MIS_1000..1019.RTX`:** Verweisen auf interne Kartennummern `100..119`, die sich nicht 1:1 den Dateinamen in `MAPS2` zuordnen lassen (siehe [format-specs.md](format-specs.md)).

## 3. Abdeckungsmatrix (Funktion ↔ Issues)

| Funktion | Issues | Status | Nachweis |
|---|---|---|---|
| Lokales Inventar & Gold-1.51-Referenzpruefung | #2 | getestet | `s2-inventory` + Unit-Tests + lokaler Referenzlauf |
| Regelkatalog & Abdeckungsmatrix | #3 | getestet | `issue03_rules_and_determinism.rs` |
| Deterministische Simulation (Nativ == WASM, 10.000 Ticks + 50.000-Tick-Replay) | #4, #31 | getestet | `cargo test -p s2-wasm`, `replay_50000_ticks_is_bit_identical` & Playwright (`243e0b9045d10abc`) |
| Lokaler Browser-Import ohne Netzwerkuebertragung | #5 | getestet | Playwright Netzwerk-Interception-Test |
| WLD-Kartenparser (alle 49 lokalen Karten) | #6 | getestet | `s2-formats` (49/49 erfolgreich, inkl. 2-Byte-Quirk-Hinweis) |
| Archive/Paletten/Texte/Animationen (IDX/DAT, LST, BOB, LBM, BBM, GER, RTX) | #7 | getestet | `s2-formats` + Unit-Tests |
| Gelaendemodell, Nachbarschaften & inkrementelle Bauplaetze | #8 | getestet | `s2_sim::map::tests` |
| HD-Landschaft, Zoom, Multi-DPR-Picking, WebGPU/WebGL2/2D-Pfad | #9 | getestet | `s2_render::tests` + Playwright |
| Eigener HD-Grafiksatz (Holzkette + vollstaendig) | #10, #26 | getestet | `audit_hd_asset_pack` (0 fehlend, 0 Platzhalter) |
| Fahnen, Wegvorschau, Teilung, Abriss, Teilnetze | #11 | getestet | `s2_sim::roads::tests` |
| Traeger, Waren, >=3 Abschnitte, Stau, Bilanzinvariante | #12 | getestet | `milestone3_vertical_slice::issue12_*` |
| HQ, Arbeitskraefte, Baustellen, Abbruch/Neubau | #13 | getestet | `milestone3_vertical_slice::issue13_*` |
| Vertikaler Spieltest Baum -> Brett -> Baustelle + Wegabriss | #14 | getestet | Rust- & Playwright-Tests |
| Deutsche UI, Minikarte, Meldungen, UI-Skalierung, Esc | #15 | getestet | Playwright Chromium & Firefox |
| Spielstaende IndexedDB/Export/Import + 5.000-Tick-Identitaet | #16 | getestet | `milestone3_vertical_slice::issue16_*` + Playwright Reload |
| Vollstaendige Wirtschaftsketten (Nahrung, Bergbau, Werkzeuge) | #17 | getestet | `milestone4_and_5_systems::issue17_*` |
| Mehrfachlager, Auslagerung, Verteilung & Prioritaeten | #18 | getestet | `milestone4_and_5_systems::issue18_*` |
| Haefen, Werft, Schiffe, Expedition, Seetransport, Save-at-Sea | #19 | getestet | `milestone4_and_5_systems::issue19_*` |
| Grenzen, Fog of War, Soldaten, Kampf, Buendnisbruch | #20 | getestet | `milestone4_and_5_systems::issue20_*` |
| Computergegner (identische Befehle, Fog-konform) | #21 | getestet | `milestone4_and_5_systems::issue21_*` |
| Freies Spiel (Fraktionen, Teams, Seeds, Sieg/Niederlage) | #22 | getestet | `milestone4_and_5_systems::issue21_and_22_*` |
| Szenarien, Ereignisse, Kampagne & RTX-Analyse | #23 | getestet | `milestone4_and_5_systems::issue23_*` + `format-specs.md` |
| Lokales 2-Spieler-Spiel (Splitscreen + Eingabestudie) | #24 | getestet | `splitscreen-input-study.md` + Rust/Playwright |
| Karteneditor mit Pinseln, Undo/Redo, Pruefung & Testspiel | #25 | getestet | `s2_sim::editor::tests` + Playwright |
| Prozeduraler Ton & Medien-Herkunftsnachweis | #26 | getestet | `web/src/audio.js` + `hd-art-spec.md` |
| Browser-Abnahme, Leistung & Paket-Hygiene | #27 | getestet | `browser-qa-and-perf.md` + `check-hygiene.mjs` |
