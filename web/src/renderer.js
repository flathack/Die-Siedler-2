// HD-Renderer fuer die schraege 2D-Siedler-Welt (Issues #32, #33, #34, #35, #42).
// Kombiniert den echten WebGL2-GPU-Dreiecks-Terrain-Renderer (`gpu_terrain.js`) mit
// dem 2x-Supersampling-HD-Sprite-Atlas (`hd_sprites.js`) fuer 4 Voelker × 32 Gebaeude,
// 3 Baustufen, Wildtiere, Geologenschilder, 1v1-Schwertduelle & Katapultgeschosse.

import { GpuTerrainRenderer, drawTerrainMeshCanvas2dFallback } from "./gpu_terrain.js";
import {
  drawHdBuilding,
  drawHdDuel,
  drawHdResourceSign,
  drawHdShip,
  drawHdStone,
  drawHdTree,
  drawHdWareIcon,
  drawHdWheat,
  drawHdWildlife,
  drawHdWorker,
} from "./hd_sprites.js";

const TILE_W = 64;
const TILE_H = 36;

const sharedGpuTerrain = new Map(); // slot -> GpuTerrainRenderer
let activeLocalTerrainTex = null; // { rgba, width, height, label }

function getGpuTerrain(slot = 0) {
  let r = sharedGpuTerrain.get(slot);
  if (!r) {
    r = new GpuTerrainRenderer();
    if (activeLocalTerrainTex) {
      r.setLocalTextureAtlas(
        activeLocalTerrainTex.rgba,
        activeLocalTerrainTex.width,
        activeLocalTerrainTex.height,
        activeLocalTerrainTex.label
      );
    }
    sharedGpuTerrain.set(slot, r);
  }
  return r;
}

/**
 * Bindet eine lokal dekodierte `GFX/TEXTURES/TEX*.LBM`-Textur clientseitig an den GPU-Terrain-Shader (#53).
 */
export function bindLocalTerrainTexture(rgba, width, height, label = "TEX.LBM") {
  activeLocalTerrainTex = { rgba, width, height, label };
  let bound = false;
  for (const r of sharedGpuTerrain.values()) {
    if (r.setLocalTextureAtlas(rgba, width, height, label)) {
      bound = true;
    }
  }
  if (sharedGpuTerrain.size === 0) {
    const r0 = getGpuTerrain(0);
    bound = r0.hasLocalTexture;
  }
  return { bound, width, height, label };
}

export function clearLocalTerrainTexture() {
  activeLocalTerrainTex = null;
  for (const r of sharedGpuTerrain.values()) {
    r.clearLocalTextureAtlas();
  }
}

export function getLocalTerrainTextureInfo() {
  return activeLocalTerrainTex
    ? {
        active: true,
        width: activeLocalTerrainTex.width,
        height: activeLocalTerrainTex.height,
        label: activeLocalTerrainTex.label,
      }
    : { active: false, width: 0, height: 0, label: null };
}

export function detectBestBackend() {
  const caps = {
    webgpu: typeof navigator !== "undefined" && "gpu" in navigator,
    webgl2: false,
    canvas2d_hd: true,
  };
  try {
    const c = document.createElement("canvas");
    caps.webgl2 = Boolean(c.getContext("webgl2"));
  } catch {
    caps.webgl2 = false;
  }
  return caps;
}

function terrainBaseColor(palette, terrain) {
  switch (terrain) {
    case "meadow": return palette.meadow;
    case "savannah": return palette.savannah;
    case "steppe": return palette.steppe;
    case "desert": return palette.desert;
    case "mountain": return palette.mountain;
    case "mountain_meadow": return palette.mountain_meadow;
    case "snow": return palette.snow;
    case "lava": return palette.lava;
    case "swamp": return palette.swamp;
    case "water": return palette.water_shallow;
    case "coast": return palette.coast;
    default: return palette.meadow;
  }
}

export function drawGameFrame(ctx, canvas, frame, camera, options = {}) {
  const dpr = camera.dpr || 1;
  const w = camera.viewport_w;
  const h = camera.viewport_h;
  const targetW = Math.max(1, Math.round(w * dpr));
  const targetH = Math.max(1, Math.round(h * dpr));
  if (canvas.width !== targetW || canvas.height !== targetH) {
    canvas.width = targetW;
    canvas.height = targetH;
  }

  const timeSec = (options.timeMs || 0) * 0.001;
  const z = camera.zoom;
  const toScreen = (wx, wy) => [
    (wx - camera.center_x) * z + w * 0.5,
    (wy - camera.center_y) * z + h * 0.5,
  ];

  ctx.save();
  ctx.scale(dpr, dpr);
  ctx.fillStyle = "#102336";
  ctx.fillRect(0, 0, w, h);

  // 1. Echtes Dreiecks-Terrain ueber GPU-Shader (WebGL2) oder Dreiecks-Fallback
  const meshF32 = options.terrainMeshF32;
  const gpu = getGpuTerrain(options.slot || 0);
  if (meshF32 && meshF32.length >= 27) {
    const gpuCanvas = gpu.available ? gpu.render(meshF32, camera, timeSec) : null;
    if (gpuCanvas) {
      ctx.drawImage(gpuCanvas, 0, 0, w, h);
    } else {
      drawTerrainMeshCanvas2dFallback(ctx, meshF32, camera, timeSec);
    }
  }

  // 2. Grenzsteine entlang aeusserer Gebietskonturen (#39)
  if (frame.border_stones && frame.border_stones.length > 0) {
    for (const bs of frame.border_stones) {
      const [sx, sy] = toScreen(bs.world_x, bs.world_y);
      ctx.fillStyle = bs.color_hex || "#ffffff";
      ctx.strokeStyle = "#1a130b";
      ctx.lineWidth = Math.max(1, 1.2 * z);
      ctx.beginPath();
      ctx.arc(sx, sy + 6 * z, Math.max(2.2, 3.6 * z), 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();
    }
  }

  // 3. Strassen & Wasserwege (Erdweg, gepflasterte Eselstrasse, markierter Wasserweg)
  for (const road of frame.roads) {
    if (road.points.length < 2) continue;
    ctx.save();
    ctx.lineCap = "round";
    ctx.lineJoin = "round";

    if (road.kind === "waterway") {
      ctx.setLineDash([7 * z, 6 * z]);
      ctx.strokeStyle = "rgba(128, 224, 255, 0.85)";
      ctx.lineWidth = Math.max(2, 3.4 * z);
      ctx.beginPath();
      road.points.forEach(([wx, wy], i) => {
        const [sx, sy] = toScreen(wx, wy);
        if (i === 0) ctx.moveTo(sx, sy);
        else ctx.lineTo(sx, sy);
      });
      ctx.stroke();
      ctx.restore();
      continue;
    }

    ctx.strokeStyle = road.is_donkey_road ? "#4a4642" : "#5e4024";
    ctx.lineWidth = (road.is_donkey_road ? 9.5 : 7.5) * z;
    ctx.beginPath();
    road.points.forEach(([wx, wy], i) => {
      const [sx, sy] = toScreen(wx, wy);
      if (i === 0) ctx.moveTo(sx, sy);
      else ctx.lineTo(sx, sy);
    });
    ctx.stroke();

    ctx.strokeStyle = road.is_donkey_road ? "#c2bbb2" : "#c99f68";
    ctx.lineWidth = (road.is_donkey_road ? 5.8 : 4.2) * z;
    ctx.stroke();

    if (road.is_donkey_road) {
      // Feine Pflasterstein-Struktur auf Eselstrassen
      ctx.setLineDash([2.5 * z, 4 * z]);
      ctx.strokeStyle = "rgba(74, 68, 62, 0.55)";
      ctx.lineWidth = 2.5 * z;
      ctx.stroke();
    }
    ctx.restore();
  }

  // 4. Live-Wegvorschau mit Gefaelle-Farbe (#11 & #40)
  if (options.roadPreview && options.roadPreview.path && options.roadPreview.path.length >= 2) {
    ctx.save();
    ctx.setLineDash([7 * z, 4 * z]);
    ctx.strokeStyle = options.roadPreview.valid ? "#52f28a" : "#ff5c5c";
    ctx.lineWidth = 4.2 * z;
    ctx.beginPath();
    options.roadPreview.path.forEach((coord, i) => {
      const odd = (coord.y & 1) === 1 ? TILE_W * 0.5 : 0;
      const tile = frame.visible_tiles.find((t) => t.coord.x === coord.x && t.coord.y === coord.y);
      const elev = tile ? tile.elevation : 10;
      const wx = coord.x * TILE_W + odd;
      const wy = coord.y * TILE_H - (elev - 10) * 5;
      const [sx, sy] = toScreen(wx, wy);
      if (i === 0) ctx.moveTo(sx, sy);
      else ctx.lineTo(sx, sy);
    });
    ctx.stroke();
    ctx.restore();
  }

  // 5. Kontraststarke S2-Bauplatz-Markierungen (auch auf dunklem Wald klar lesbar)
  for (const m of frame.site_markers) {
    const [sx, sy] = toScreen(m.world_x, m.world_y);
    ctx.save();
    ctx.translate(sx, sy);
    const r = Math.max(4.5, 7.2 * z);
    ctx.fillStyle = "rgba(18, 14, 10, 0.78)";
    ctx.beginPath();
    ctx.arc(0, 0, r + 1.5, 0, Math.PI * 2);
    ctx.fill();

    const styleMap = {
      flag_only: ["#ffd24d", "⚑"],
      hut: ["#7be06c", "⌂"],
      house: ["#4cc9f0", "▣"],
      castle: ["#f4a261", "♜"],
      mine: ["#e76f51", "⛏"],
      harbor: ["#66e3ff", "⚓"],
    };
    const [col, sym] = styleMap[m.quality] || ["#ffffff", "•"];
    ctx.strokeStyle = col;
    ctx.lineWidth = 1.6;
    ctx.beginPath();
    ctx.arc(0, 0, r, 0, Math.PI * 2);
    ctx.stroke();
    ctx.fillStyle = col;
    ctx.font = `bold ${Math.max(8, Math.round(9.5 * z))}px sans-serif`;
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText(sym, 0, 0.5);
    ctx.restore();
  }

  // 6. Tiefensortierte HD-Objekte (Baeume, Felsen, Weizen, Gebaeude, Fahnen, Bewohner, Esel, Wildtiere, Schilder, Duelle, Schiffe)
  const theme = frame.palette?.theme || "greenland";
  for (const ent of frame.entities) {
    const [sx, sy] = toScreen(ent.world_x, ent.world_y);
    const k = ent.kind;

    if (k.entity === "tree") {
      const seedKey = Math.abs(Math.round(ent.world_x * 13 + ent.world_y * 7));
      drawHdTree(ctx, k.stage, sx, sy, z, theme, seedKey);
    } else if (k.entity === "stone") {
      drawHdStone(ctx, k.remaining, sx, sy, z);
    } else if (k.entity === "wheat") {
      drawHdWheat(ctx, k.stage, sx, sy, z, timeSec);
    } else if (k.entity === "building") {
      drawHdBuilding(ctx, ent, sx, sy, z, timeSec);
    } else if (k.entity === "flag") {
      ctx.fillStyle = "rgba(0,0,0,0.3)";
      ctx.beginPath();
      ctx.ellipse(sx + 2 * z, sy + 2 * z, 6.5 * z, 3 * z, 0, 0, Math.PI * 2);
      ctx.fill();
      ctx.strokeStyle = "#dfd0ad";
      ctx.lineWidth = Math.max(1.5, 2.2 * z);
      ctx.beginPath();
      ctx.moveTo(sx, sy + 2 * z);
      ctx.lineTo(sx, sy - 22 * z);
      ctx.stroke();
      const wave = Math.sin(timeSec * 4.5 + k.id) * 1.8 * z;
      ctx.fillStyle = ent.color_hex || "#2f6fed";
      ctx.strokeStyle = "#1d140a";
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(sx, sy - 22 * z);
      ctx.lineTo(sx + 14 * z, sy - 17.5 * z + wave);
      ctx.lineTo(sx, sy - 12 * z);
      ctx.closePath();
      ctx.fill();
      ctx.stroke();

      k.wares.forEach((ware, idx) => {
        const ang = (idx / Math.max(1, k.wares.length)) * Math.PI * 2;
        const wx = sx + Math.cos(ang) * 11.5 * z;
        const wy = sy + Math.sin(ang) * 6.5 * z;
        drawHdWareIcon(ctx, ware, wx, wy, z * 0.88);
      });
    } else if (k.entity === "worker") {
      drawHdWorker(ctx, ent, sx, sy, z, timeSec);
    } else if (k.entity === "wildlife") {
      drawHdWildlife(ctx, ent, sx, sy, z, timeSec);
    } else if (k.entity === "resource_sign") {
      drawHdResourceSign(ctx, ent, sx, sy, z);
    } else if (k.entity === "active_duel") {
      drawHdDuel(ctx, ent, sx, sy, z, timeSec);
    } else if (k.entity === "ship") {
      drawHdShip(ctx, ent, sx, sy, z, timeSec);
    }
  }

  // 7. Fliegende Katapult-Steingeschosse im Parabelbogen mit Bodenschatten (#39)
  if (frame.projectiles && frame.projectiles.length > 0) {
    for (const p of frame.projectiles) {
      const t = Math.max(0, Math.min(1, p.progress_pct / 100));
      const wx = p.from_x + (p.to_x - p.from_x) * t;
      const wy = p.from_y + (p.to_y - p.from_y) * t;
      const arc = Math.sin(t * Math.PI) * 58;
      const [sx, syGround] = toScreen(wx, wy);
      const syStone = syGround - arc * z;

      ctx.fillStyle = "rgba(0, 0, 0, 0.32)";
      ctx.beginPath();
      ctx.ellipse(sx, syGround, 5 * z, 2.5 * z, 0, 0, Math.PI * 2);
      ctx.fill();

      ctx.fillStyle = "#9aa3ab";
      ctx.strokeStyle = "#2b3036";
      ctx.lineWidth = 1.2;
      ctx.beginPath();
      ctx.arc(sx, syStone, 5.5 * z, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();
    }
  }

  // 8. Ausgewaehltes Feld hervorheben
  if (options.selectedTile) {
    const selTile = frame.visible_tiles.find(
      (t) => t.coord.x === options.selectedTile.x && t.coord.y === options.selectedTile.y
    );
    if (selTile) {
      const [sx, sy] = toScreen(selTile.world_x, selTile.world_y);
      ctx.strokeStyle = "#ffe066";
      ctx.lineWidth = 2.6;
      ctx.beginPath();
      ctx.ellipse(sx, sy, TILE_W * 0.44 * z, TILE_H * 0.52 * z, 0, 0, Math.PI * 2);
      ctx.stroke();
    }
  }

  // 9. Virtueller Cursor fuer Spieler 2 (Splitscreen)
  if (options.virtualCursor) {
    const { x, y, color } = options.virtualCursor;
    ctx.strokeStyle = color || "#f2c45a";
    ctx.lineWidth = 2.5;
    ctx.beginPath();
    ctx.arc(x, y, 10, 0, Math.PI * 2);
    ctx.moveTo(x - 15, y);
    ctx.lineTo(x + 15, y);
    ctx.moveTo(x, y - 15);
    ctx.lineTo(x, y + 15);
    ctx.stroke();
  }

  ctx.restore();
}

export function drawMinimap(canvas, frame, mapW, mapH, camera = null, layers = {}) {
  const showTerrain = layers.terrain !== false;
  const showTerritory = layers.territory !== false;
  const showBuildings = layers.buildings !== false;
  const showRoads = layers.roads !== false;

  const ctx = canvas.getContext("2d");
  ctx.fillStyle = "#120f0c";
  ctx.fillRect(0, 0, canvas.width, canvas.height);
  const cw = canvas.width / Math.max(1, mapW);
  const ch = canvas.height / Math.max(1, mapH);

  for (const t of frame.visible_tiles) {
    if (t.visibility === "unexplored") continue;
    if (showTerrain) {
      ctx.fillStyle = terrainBaseColor(frame.palette, t.terrain);
      ctx.fillRect(t.coord.x * cw, t.coord.y * ch, Math.ceil(cw), Math.ceil(ch));
    }
    if (showTerritory && t.owner !== null && t.owner !== undefined) {
      ctx.fillStyle = t.owner === 0 ? "rgba(47, 111, 237, 0.30)" : "rgba(217, 65, 65, 0.32)";
      ctx.fillRect(t.coord.x * cw, t.coord.y * ch, Math.ceil(cw), Math.ceil(ch));
    }
    if (t.visibility === "explored") {
      ctx.fillStyle = "rgba(0,0,0,0.45)";
      ctx.fillRect(t.coord.x * cw, t.coord.y * ch, Math.ceil(cw), Math.ceil(ch));
    }
  }

  if (showRoads) {
    ctx.strokeStyle = "#e6cfa1";
    ctx.lineWidth = 1;
    for (const r of frame.roads) {
      if (r.points.length < 2) continue;
      ctx.beginPath();
      r.points.forEach(([wx, wy], i) => {
        const mx = (wx / TILE_W) * cw;
        const my = (wy / TILE_H) * ch;
        if (i === 0) ctx.moveTo(mx, my);
        else ctx.lineTo(mx, my);
      });
      ctx.stroke();
    }
  }

  if (showBuildings) {
    for (const ent of frame.entities) {
      if (ent.kind.entity === "building") {
        ctx.fillStyle = ent.color_hex || "#ffffff";
        const bx = (ent.world_x / TILE_W) * cw;
        const by = (ent.world_y / TILE_H) * ch;
        ctx.fillRect(bx - 2, by - 2, 4, 4);
      }
    }
  }

  // Aktueller Kamera-Ausschnitt als weisses Rechteck (#42)
  if (camera) {
    const viewWWorld = camera.viewport_w / Math.max(0.25, camera.zoom);
    const viewHWorld = camera.viewport_h / Math.max(0.25, camera.zoom);
    const vx = ((camera.center_x - viewWWorld * 0.5) / TILE_W) * cw;
    const vy = ((camera.center_y - viewHWorld * 0.5) / TILE_H) * ch;
    const vw = (viewWWorld / TILE_W) * cw;
    const vh = (viewHWorld / TILE_H) * ch;
    ctx.strokeStyle = "#ffe066";
    ctx.lineWidth = 1.4;
    ctx.strokeRect(vx, vy, vw, vh);
  }
}
