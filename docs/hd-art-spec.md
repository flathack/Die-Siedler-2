# HD-Grafiksatz, Stilrichtlinie und Medien-Herkunftsnachweis (Issues #10 & #26)

## 1. Visueller Massstab & Projektion

- **Blickwinkel:** Schraege 2D-Projektion auf versetztem Sechseckraster (`TILE_W = 64 px`, `TILE_H = 36 px` bei 100 % Zoom, `ELEV_SCALE = 5 px` pro Hoehenstufe).
- **Zoomstufen:** Stufenloser Zoom am Mauszeiger von `40 %` bis `300 %`, geprueft bei `50 %`, `100 %` und `200 %` sowie bei `1280×720`, `1920×1080` und skaliertem `DPR = 1.0 / 1.5 / 2.0` (4K-tauglich durch DPR-Skalierung des Canvas-Backing-Stores).
- **Nahtfreie Kacheln & Kuesten:** Sechseck-Kacheln ueberlappen sanft (`rx = 0.58 * TILE_W`, `ry = 0.72 * TILE_H`), sodass bei keinem Zoomfaktor Kachelnaehte entstehen. Wasser nutzt zeitabhaengige Wellenanimation und Kuesten erhalten helle Brandungsraender.
- **Beleuchtung & Verdeckung:**
  - Hauptlicht aus Nordwest (`sun_direction = [-0.55, -0.65, 0.52]`), Hang-Schattierung pro Knoten (`0.70..1.30`).
  - Alle Baeume, Felsen, Gebaeude, Fahnen und Figuren werfen weiche Kontaktschatten und werden streng nach Welt-Y (`sort_y`) tiefensortiert.
  - Bauplatz-Markierungen nutzen dunkle Kontrastringe + helle Symbole (`F`, `H`, `M`, `B`, `⛏`, `⚓`), sodass sie auch vor dunklem Wald sofort lesbar bleiben.

## 2. Farbpaletten & Unterscheidbarkeit

- **3 Landschaftsthemen:** `Greenland` (saftiges Gruen, warmes Sandufer), `Wasteland` (ocker/vulkanisches Gestein), `Winter` (Schneeflaechen, kuehles Blau).
- **4 Fraktionen:** `Romans` (Terrakotta), `Vikings` (dunkles Holz), `Nubians` (Sandstein-Ocker), `Japanese` (Schiefer-Tuerkis), jeweils kombiniert mit der eindeutigen Spielerfarbe.
- **Waren-Lesbarkeit ohne Text:**
  - **Baumstamm (`wood`):** dunkelbrauner abgerundeter Zylinder mit heller Schnittflaeche/Jahresringen.
  - **Brett (`plank`):** zwei helle, scharfkantige, gestapelte Holzbretter.
  - Weitere Waren (`stone`, `bread`, `flour`, `coal`, `gold_coin`, Werkzeuge) besitzen jeweils eigene Silhouetten und Farben.

## 3. Vollstaendigkeitspruefung & Herkunftsnachweis

Die automatisierte Pruefung `s2_render::audit_hd_asset_pack()` (auch im Browser ueber `hd_asset_audit_json()` abrufbar) prueft:
- **3 Landschaftsthemen × 11 Gelaendetypen** = 33 Terrain-Eintraege
- **4 Fraktionen × 31 Gebaeudetypen** (inkl. Baustellenstufen 0 % / 50 % / Aktiv) = 124 Gebaeude-Eintraege
- **31 Waren** (Fahnen-Icon + getragene Last) = 31 Waren-Eintraege
- **29 Berufe/Soldaten** (6 Richtungen × Gehen/Arbeiten/Warten/Uebergabe + Kampf fuer Soldaten) = 29 Figuren-Eintraege
- **10 Schifffahrts-, Logistik- und Naturobjekte** = 10 Eintraege
- **Gesamt:** **227 Eintraege**, **0 fehlende Zuordnungen**, **0 Platzhalter** (`complete_and_release_ready = true`).

### Herkunftsnachweis (Medien & Ton)

| Bereich | Herkunft | Lizenz |
|---|---|---|
| HD-Grafiksatz (`crates/s2-render` & `web/src/renderer.js`) | 100 % Eigenentwicklung (prozedurale HD-Vektor-/Canvas-Pipeline) | MIT |
| Umgebungs- und Arbeitsgeraeusche (`web/src/audio.js`) | 100 % Eigenentwicklung (Web-Audio-Synthese; startet nach Benutzerinteraktion, Lautstaerke/Stummschaltung persistent) | MIT |
| Optionale lokale Originalmedien (`.SMK`, `SOUND.LST`) | Verbleiben ausschliesslich lokal beim Nutzer; Ueberspringen und lautloser Betrieb sind vollstaendig unterstuetzt; keine Originalmusik im Repository | Lokal beim Nutzer |
