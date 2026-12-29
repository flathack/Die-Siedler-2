# Dateiformat-Befunde und lokale Pruefmethodik (Issues #6, #7, #23)

Alle Erkenntnisse stammen aus schreibgeschuetzter Analyse lokal bereitgestellter Dateien (`s2-inventory` und `s2-formats`). Es werden keine Originaldateien, extrahierten Grafiken, Texte oder lokalen Host-Pfade im Repository abgelegt.

## 1. WLD / SWD Kartenformat (`WORLD_V1.0`)

- **Status:** Belegt & in `crates/s2-formats` fuer alle **49/49** Karten der Gold-1.51-Referenz erfolgreich geprueft (`MAPS`: 10, `MAPS2`: 9, `MAPS3`: 18, `MAPS4`: 12).
- **Aufbau:**
  - `0..10`: ASCII-Signatur `WORLD_V1.0`
  - `10..30`: Kartentitel (CP437, nullterminiert)
  - `34`: Landschafts-ID (`0` Gruenland, `1` Oedland, `2` Winter)
  - `35`: Maximale Spielerzahl
  - `36..56`: Autor (CP437)
  - `56..84`: Bis zu 7 HQ-Startkoordinaten (`7 × u16 X`, `7 × u16 Y`, `0xFFFF` = unbelegt)
  - `~2342`: Kartenblock-Kopf `0x2711 00 00 00 00 <width:u16> <height:u16>` (massgebliche Abmessungen, da Bytes `30..34` bei einigen Kampagnenkarten von langen Titeln ueberschrieben oder `0` sind!)
  - Direkt dahinter: 14 Datenbloecke mit je 16-Byte-Kopf (`0x2710`, Dimensionen, Multiplikator, Laenge `width * height`):
    - Ebene 0: Hoehenprofil *(belegt)*
    - Ebene 1: Gelaendetextur 1 + Bit `0x40` fuer Hafenplaetze *(belegt)*
    - Ebene 2: Gelaendetextur 2 *(belegt)*
    - Ebene 3: Strassen *(belegt)*
    - Ebene 4 & 5: Objekt-Index & Objekt-Typ (Baeume `0xC4..=0xC6`, Granit `0xCC..=0xCD`, HQ `0x80`) *(belegt)*
    - Ebene 6: Tiere *(belegt)*
    - Ebene 7 & 9: Reserviert / Konstant *(offen — im Pruefbericht einzeln ausgewiesen)*
    - Ebene 8: Vorberechnete Bauqualitaet *(belegt)*
    - Ebene 10 & 13: Licht/Cursor & Regionen *(beobachtet)*
    - Ebene 11: Rohstoffe (Wasser `0x21`, Kohle `0x40..0x47`, Eisen `0x48..0x4F`, Gold `0x50..0x57`, Granit `0x58..0x5F`, Fisch `0x87`) *(belegt)*
    - Ebene 12: Gouraud-Schattierung *(belegt)*
- **Dokumentierte Originaldatei-Abweichung:** Eine Karte aus `MAPS3` (`AKARTE08.WLD`) besitzt einen um +2 Bytes verschobenen `0x2711`-Header (`2344` statt `2342`), wobei Block 1 wieder bei `-2` ausgerichtet ist. Der Parser erkennt diese exakte Abweichung gezielt, kompensiert sie sicher und vermerkt sie in `open_notes`.

## 2. Weitere Dateifamilien (Issue #7)

| Familie | Signatur / Struktur | Gold-1.51-Lauf | Unterstuetzte Varianten & bekannte Luecken |
|---|---|---|---|
| **IDX / DAT** | `u32` Anzahl + 28-Byte-Eintraege (`Name[16]`, `Offset`, Flags, `bob_type`) | 4 / 4 geprueft | Alle Offsets gegen `.DAT`-Dateigroesse validiert; Kategorisierung nach Grafik, Schriftart, Palette, Audio. |
| **LST** | `0x4E20` + `u32` Anzahl + Slots (`used`, `bob_type`) | 52 / 52 geprueft | Vollstaendige Dekoder fuer Typen 1 (Ton/PCM/XMIDI), 2 (RLE-Bitmap), 3 (Schriftart `FNT` inkl. 224 CP437-Glyphen), 4 (Spielerfarben-Bitmap), 5 (Palette), 7 (Schatten) und 14 (Roh-Bitmap) inkl. Ankerpunkten `(nx, ny)` (Issue #29). |
| **BOB** | `0x01F6` + Einzelbild- (`0x01F5`) & Link-Sektionen (`0x01F4`) | 3 / 3 geprueft | Vollstaendiger Koerper-/Overlay-/Linktabellen-Decoder (`CARRIER.BOB`, `JOBS.BOB`, `BOAT.LST`) in benannte Richtungs- und Animationsframes fuer lokale Vorschau; keine Original-Sprites im Repository (Issue #29). |
| **LBM / BBM** | IFF `FORM` + `PBM ` / `ILBM` (`BMHD`, `CMAP`, `BODY`) | 43 / 43 LBM, 6 / 6 BBM | Vollstaendiger 8-Bit-Paletten-RGBA-Decoder inkl. ByteRun1-RLE-Dekompression, ILBM-Bitplanes, Masken/Transparenz (`masking` 1 & 2) und Paletten-Vorschau (Issue #29). |
| **SOUND.LST** | `0x4E20` + `bob_type == 1` Audio-Eintraege | Lokal dekodierbar | Trennt Roh-PCM (8-Bit 11.025 Hz Mono), RIFF/WAVE, Creative VOC sowie XMIDI (`FORM`/`XDIR`/`XMID`) & Standard-MIDI (`MThd`) mit harten Speichergrenzen (4 MiB/Track, 32 MiB/Archiv) inkl. lokalem WAV-Wrapping (Issue #29). |
| **GER** | Zwei erkannte Varianten: Binaere Offset-Tabelle (`0xFDE7`, CP437, `@` = Umbruch) **und** Klartext-CP437 mit DOS-EOF `0x1A` (Credits in `TXT2`) | 80 / 80 geprueft | Beide Varianten werden sauber erkannt und als `indexed_table_fde7` bzw. `plain_text_cp437` ausgewiesen. |
| **SMK / Audio / Disc** | `SMK2`, `SOUND.LST`, `SETTLERS2.ins`/`.gog` | Erfasst im Inventar | Optionale Medien bzw. Datentraegerverweise; nicht fuer den Spielbetrieb erforderlich; DOS-Programme (`.EXE`, `.BAT`) werden niemals ausgefuehrt. |

## 3. RTX-Dateien und Szenariozuordnung (Issue #23)

Die Untersuchung der **30 RTX-Dateien** in `DATA/MISSIONS` zeigt:

- **`MIS_0000.RTX` bis `MIS_0009.RTX` (10 Dateien):** Enthalten `!GLOBAL_SET_MAP 200` bis `209` und lassen sich eindeutig den 10 Karten der Roemerkampagne (`DATA/MAPS/MISS200.WLD` bis `MISS209.WLD`) zuordnen.
- **`MIS_1000.RTX` bis `MIS_1019.RTX` (20 Dateien):** Enthalten `!GLOBAL_SET_MAP 100` bis `119`. In der Installation existieren jedoch keine Dateien namens `MISS100.WLD..119.WLD` — stattdessen liegen in `DATA/MAPS2` 9 Kontinent-Karten der Weltkampagne und in `DATA/MAPS3` 18 freie Karten.
- **Konsequenz:** Aus der Dateizahl `30` werden **nicht** pauschal 30 spielbare Missionen abgeleitet. Eindeutig zugeordnete Szenarien und unvollstaendige/ungeklaerte Zuordnungen werden in der Auswertung getrennt gefuehrt und in der Oberflaeche kenntlich gemacht.
