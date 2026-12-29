# HD-Grafiksatz, GPU-Dreiecks-Terrain und Medien-Herkunftsnachweis (Issues #10, #26, #32–#35, #46)

## 1. GPU-Dreiecks-Terrain & Projektion (Issues #32 & #33)

- **Echtes Siedler-2-Dreiecksgitter:** Pro Kartenknoten werden exakt die beiden Original-Dreiecke `T1` (`rsu`, aufrecht) und `T2` (`usd`, umgedreht) mit `TerrainVertex` (`36 Bytes`/Vertex, 9 Floats, `wgpu::VertexBufferLayout`) erzeugt.
- **GPU-Shader-Pipeline:**
  - `crates/s2-render/src/mesh.rs`: `wgpu` + WGSL-Shader (`WGSL_TERRAIN_SHADER`) & Zero-Overhead-Float32-Vertexpuffer.
  - `web/src/gpu_terrain.js`: WebGL2-GPU-Renderer (`GLSL 300 es`) mit prozeduralen mehrstufigen HD-Mikrotexturen fuer alle 3 Klimazonen (`Greenland`, `Wasteland`, `Winter`) und 11 Terraintypen, animierten Wasserwellen/Kaustiken, Kuestengischt, glimmender Lava, Gouraud-Hangbeleuchtung und weichem Fog of War — komplett ohne Sechseck-Kreise oder Kachelnaehte.
  - Automatischer Canvas2D-Dreiecks-Fallback fuer reine Software-Umgebungen ohne WebGL2.

## 2. 2×-Supersampling-HD-Sprite-Atlas (Issues #34 & #35)

- **4 Voelker × 32 Gebaeude = 128 eigenstaendige Gebaeude-Sprites (`web/src/hd_sprites.js`):**
  - **Roemer:** Terrakotta-Ziegel, Kalksteinwaende, Torboegen.
  - **Wikinger:** Steile dunkle Holzschindeldaecher mit geschnitzten Giebelhoernern.
  - **Nubier:** Warme Sandsteinwaende, Kuppeln und flache Gesimse.
  - **Japaner:** Geschwungene tuerkis-schieferne Pagodendaecher und helle Fachwerkwände.
  - Jedes Gebaeude traegt unverwechselbare Funktionsmerkmale (rotierende Windmuehlenfluegel, rauchende Schornsteine, Bergwerksstollen mit Erz-Lore, Hafen-Kran, Eselkoppel, Katapultarm, Zinnen/Banner) sowie **3 Baustufen** (Fundament/Pfloecke → Holzgeruest → Fertigbau).
- **Natur, Figuren & Effekte:**
  - Klimaspezifische HD-Baeume (Eiche, Kiefer, Palme, verschneite Wintertanne in 3 Wuchsstufen), facettierte 6-stufige Granitfelsen, sich wiegende Weizenfelder, farbige Grenzsteine.
  - Animierte HD-Siedler mit Berufswerkzeugen (Axt, Hacke, Angel, Helm/Rangbusch), 4-beinige Packesel, 5 Wildtierarten (Hase, Fuchs, Hirsch, Ente, Schaf), sichtbare Geologen-Rohstoffschilder in 3 Groessen, 1v1-Schwertduelle mit Klingenfunken & Lebensbalken, parabolische Katapultgeschosse mit Bodenschatten und Segelschiffe mit Bugwelle.
  - Alle **31 Waren** als kontraststarke Miniaturen (klar unterscheidbar bei 50 %, 100 % und 200 % Zoom).

## 3. Vollstaendigkeitspruefung & Herkunftsnachweis

`s2_render::audit_hd_asset_pack()` (im Browser ueber `hd_asset_audit_json()` geprueft) verifiziert **0 fehlende Zuordnungen** und **0 Platzhalter** (`complete_and_release_ready = true`).

| Bereich | Herkunft | Lizenz |
|---|---|---|
| GPU-Dreiecks-Terrain & WGSL/GLSL-Shader (`crates/s2-render/src/mesh.rs`, `web/src/gpu_terrain.js`) | 100 % Eigenentwicklung | MIT |
| 2×-Supersampling-HD-Sprites (`web/src/hd_sprites.js`, `web/src/renderer.js`) | 100 % Eigenentwicklung | MIT |
| Spatial Web Audio SFX & mittelalterliche Musik (`web/src/audio.js`) | 100 % Eigenentwicklung (Web-Audio-Synthese, getrennte SFX-/Musik-Steuerung) | MIT |
| Optionale lokale Originalmedien (`.LBM`, `SOUND.LST` PCM8) | Verbleiben ausschliesslich lokal beim Nutzer im Browser; werden niemals ins Repository kopiert | Lokal beim Nutzer |
