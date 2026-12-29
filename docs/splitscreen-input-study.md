# Technischer Versuch: Eingabegeraete im lokalen 2-Spieler-Splitscreen (Issue #24)

## 1. Ergebnis fuer zwei unabhaengige Zeigegeraete (USB-Maeuse) in Chromium & Firefox

- **Befund:** Sowohl **Chromium** als auch **Firefox** fuehren saemtliche angeschlossenen System-Maeuse unter Linux/Windows/macOS ueber das Betriebssystem zu **einem einzigen Systemcursor** zusammen. Die Web-APIs (`PointerEvents`, `MouseEvent`, `Pointer Lock`) liefern fuer mehrere USB-Maeuse keine zuverlaessig getrennten `pointerId`-Geraetekanaele und erlauben keine zwei gleichzeitig unabhaengigen OS-Mauszeiger.
- **Konsequenz:** Zwei echte parallele USB-Maeuse wie im historischen DOS-Siedler-2-Modus (COM-Port + PS/2) lassen sich im Standard-Browser ohne native Treibererweiterung nicht getrennt ansprechen. Diese Einschraenkung wird im Startdialog ausdruecklich vor Partiebeginn angezeigt.

## 2. Gepruefte und umgesetzte Alternative

- **Spieler 1:** Klassische Maus- und Tastatursteuerung auf dem linken Splitscreen-Bereich (`#pane-0`, eigene `Camera2D`, eigene Auswahl, eigener Fog of War, eigene Meldungen).
- **Spieler 2:** **Gamepad** (Web Gamepad API) oder **Tastatur (`I/J/K/L`)** mit eigenem sichtbarem Fadenkreuz-Cursor auf dem rechten Splitscreen-Bereich (`#pane-1`, eigene `Camera2D`, eigener Fog of War, eigene Befehle).
- **Deterministische Gleichzeitigkeit:** Befehle beider Spieler am selben Simulationstick werden durch `ScheduledCommand::sort_key() = (tick, player, sequence)` in streng fester Reihenfolge verarbeitet (getestet in `issue24_local_two_player_independent_fog_and_deterministic_simultaneous_commands`).
- **Geraeteverlust & Spielstand:** Bricht ein Gamepad ab, laeuft die Partie ohne Absturz weiter; Spieler 2 kann nahtlos per Tastatur (`IJKL`) weitersteuern oder ein neu verbundenes Gamepad uebernehmen. Nach dem Laden eines Spielstands bleiben beide Spieler-Slots (`0` und `1`) vollstaendig erhalten.
