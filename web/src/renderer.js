// HD-Renderer fuer die schraege 2D-Siedler-Welt (Issues #9, #10, #26).
// Zeichnet RenderFrames aus `s2-render` scharf bei 50%, 100%, 200% Zoom sowie 1080p & 4K.

const TILE_W = 64;
const TILE_H = 36;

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

function shadeHex(hex, factor) {
  const num = parseInt(hex.slice(1), 16);
  const r = Math.max(0, Math.min(255, Math.round(((num >> 16) & 255) * factor)));
  const g = Math.max(0, Math.min(255, Math.round(((num >> 8) & 255) * factor)));
  const b = Math.max(0, Math.min(255, Math.round((num & 255) * factor)));
  return `rgb(${r},${g},${b})`;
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

function factionRoofColor(faction, ownerHex) {
  if (ownerHex) return ownerHex;
  switch (faction) {
    case "romans": return "#b8452e";
    case "vikings": return "#5c4a38";
    case "nubians": return "#d9a959";
    case "japanese": return "#2e5e6e";
    default: return "#b8452e";
  }
}

function drawWareIcon(ctx, ware, x, y, scale) {
  const s = Math.max(3, 6 * scale);
  ctx.save();
  ctx.translate(x, y);
  if (ware === "wood") {
    // Baumstamm: dunkler brauner Zylinder mit Jahresringen (klar unterscheidbar von Brett!)
    ctx.fillStyle = "#5c3618";
    ctx.strokeStyle = "#2b1708";
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.roundRect(-s * 1.15, -s * 0.45, s * 2.3, s * 0.9, s * 0.4);
    ctx.fill();
    ctx.stroke();
    ctx.fillStyle = "#d9b07a";
    ctx.beginPath();
    ctx.arc(s * 0.85, 0, s * 0.36, 0, Math.PI * 2);
    ctx.fill();
  } else if (ware === "plank") {
    // Brett: helle, scharfkantige gestapelte Bretter!
    ctx.fillStyle = "#ebd09c";
    ctx.strokeStyle = "#7a5321";
    ctx.lineWidth = 1;
    ctx.fillRect(-s * 1.2, -s * 0.55, s * 2.4, s * 0.45);
    ctx.strokeRect(-s * 1.2, -s * 0.55, s * 2.4, s * 0.45);
    ctx.fillStyle = "#d8b473";
    ctx.fillRect(-s * 1.1, 0, s * 2.2, s * 0.45);
    ctx.strokeRect(-s * 1.1, 0, s * 2.2, s * 0.45);
  } else if (ware === "stone") {
    ctx.fillStyle = "#9aa2aa";
    ctx.strokeStyle = "#3a4046";
    ctx.beginPath();
    ctx.moveTo(-s, s * 0.4);
    ctx.lineTo(-s * 0.4, -s * 0.7);
    ctx.lineTo(s * 0.7, -s * 0.5);
    ctx.lineTo(s, s * 0.4);
    ctx.closePath();
    ctx.fill();
    ctx.stroke();
  } else if (ware === "bread" || ware === "grain" || ware === "flour") {
    ctx.fillStyle = ware === "flour" ? "#f7f3e8" : "#dfa23a";
    ctx.strokeStyle = "#6e4710";
    ctx.beginPath();
    ctx.ellipse(0, 0, s, s * 0.6, 0, 0, Math.PI * 2);
    ctx.fill();
    ctx.stroke();
  } else if (ware === "coal") {
    ctx.fillStyle = "#26282e";
    ctx.strokeStyle = "#0b0c0e";
    ctx.beginPath();
    ctx.arc(0, 0, s * 0.75, 0, Math.PI * 2);
    ctx.fill();
    ctx.stroke();
  } else if (ware === "gold_coin" || ware === "gold_ore") {
    ctx.fillStyle = "#f7cc42";
    ctx.strokeStyle = "#8a6209";
    ctx.beginPath();
    ctx.arc(0, 0, s * 0.75, 0, Math.PI * 2);
    ctx.fill();
    ctx.stroke();
  } else {
    ctx.fillStyle = "#67b7d1";
    ctx.strokeStyle = "#1d3d4a";
    ctx.fillRect(-s * 0.7, -s * 0.7, s * 1.4, s * 1.4);
    ctx.strokeRect(-s * 0.7, -s * 0.7, s * 1.4, s * 1.4);
  }
  ctx.restore();
}

export function drawGameFrame(ctx, canvas, frame, camera, options = {}) {
  const dpr = camera.dpr || 1;
  const w = camera.viewport_w;
  const h = camera.viewport_h;
  const targetW = Math.round(w * dpr);
  const targetH = Math.round(h * dpr);
  if (canvas.width !== targetW || canvas.height !== targetH) {
    canvas.width = targetW;
    canvas.height = targetH;
  }

  ctx.save();
  ctx.scale(dpr, dpr);
  ctx.fillStyle = "#112436";
  ctx.fillRect(0, 0, w, h);

  const toScreen = (wx, wy) => [
    (wx - camera.center_x) * camera.zoom + w * 0.5,
    (wy - camera.center_y) * camera.zoom + h * 0.5,
  ];
  const z = camera.zoom;
  const timeSec = (options.timeMs || 0) * 0.001;

  // 1. Gelaendekacheln (weiche Ueberlappung ohne Kachelnaehte + animiertes Wasser)
  const rx = TILE_W * 0.58 * z;
  const ry = TILE_H * 0.72 * z;
  for (const tile of frame.visible_tiles) {
    const [sx, sy] = toScreen(tile.world_x, tile.world_y);
    if (tile.visibility === "unexplored") {
      ctx.fillStyle = "#16120e";
      ctx.beginPath();
      ctx.ellipse(sx, sy, rx, ry, 0, 0, Math.PI * 2);
      ctx.fill();
      continue;
    }

    let color = terrainBaseColor(frame.palette, tile.terrain);
    if (tile.terrain === "water") {
      const wave = 0.94 + 0.09 * Math.sin(timeSec * 2.4 + tile.coord.x * 0.7 + tile.coord.y * 0.5);
      color = shadeHex(color, wave);
    } else {
      color = shadeHex(color, tile.shade);
    }

    // Sechseck-Kachel mit sanftem Uebergang
    ctx.fillStyle = color;
    ctx.beginPath();
    for (let i = 0; i < 6; i++) {
      const a = (Math.PI / 3) * i - Math.PI / 6;
      const px = sx + Math.cos(a) * rx;
      const py = sy + Math.sin(a) * ry;
      if (i === 0) ctx.moveTo(px, py);
      else ctx.lineTo(px, py);
    }
    ctx.closePath();
    ctx.fill();

    // Animierte Wellenlinien auf Wasser & Kuestenbrandung
    if (tile.terrain === "water") {
      ctx.strokeStyle = "rgba(215, 242, 255, 0.25)";
      ctx.lineWidth = Math.max(1, 1.2 * z);
      const off = Math.sin(timeSec * 2.1 + tile.coord.x + tile.coord.y) * 4 * z;
      ctx.beginPath();
      ctx.moveTo(sx - 10 * z + off, sy);
      ctx.quadraticCurveTo(sx + off, sy - 3 * z, sx + 10 * z + off, sy);
      ctx.stroke();
    } else if (tile.terrain === "coast") {
      ctx.strokeStyle = "rgba(255, 244, 210, 0.25)";
      ctx.lineWidth = 1;
      ctx.stroke();
    }

    // Grenz-Tönung / entdeckter Rohstoff
    if (tile.discovered_resource && tile.visibility !== "unexplored") {
      ctx.fillStyle = "rgba(24, 18, 12, 0.75)";
      ctx.beginPath();
      ctx.arc(sx, sy + 4 * z, 5 * z, 0, Math.PI * 2);
      ctx.fill();
      ctx.fillStyle = "#f2c45a";
      ctx.font = `${Math.max(8, Math.round(9 * z))}px sans-serif`;
      ctx.textAlign = "center";
      ctx.fillText(tile.discovered_resource.slice(0, 2), sx, sy + 7 * z);
    }

    // Erkundetes, aber aktuell nicht sichtbares Gebiet leicht abgedunkelt (Fog of War!)
    if (tile.visibility === "explored") {
      ctx.fillStyle = "rgba(18, 16, 14, 0.42)";
      ctx.fill();
    }
  }

  // 2. Strassen (Erdweg & gepflasterte Eselstrasse)
  for (const road of frame.roads) {
    if (road.points.length < 2) continue;
    ctx.save();
    ctx.lineCap = "round";
    ctx.lineJoin = "round";
    ctx.strokeStyle = road.is_donkey_road ? "#59544f" : "#6f4e2e";
    ctx.lineWidth = (road.is_donkey_road ? 9 : 7) * z;
    ctx.beginPath();
    road.points.forEach(([wx, wy], i) => {
      const [sx, sy] = toScreen(wx, wy);
      if (i === 0) ctx.moveTo(sx, sy);
      else ctx.lineTo(sx, sy);
    });
    ctx.stroke();

    ctx.strokeStyle = road.is_donkey_road ? "#b8b2aa" : "#c89e67";
    ctx.lineWidth = (road.is_donkey_road ? 5.5 : 4) * z;
    ctx.stroke();
    ctx.restore();
  }

  // 3. Live-Wegvorschau (Issue #11 & #15)
  if (options.roadPreview && options.roadPreview.path && options.roadPreview.path.length >= 2) {
    ctx.save();
    ctx.setLineDash([6 * z, 4 * z]);
    ctx.strokeStyle = options.roadPreview.valid ? "#52f28a" : "#ff5c5c";
    ctx.lineWidth = 4 * z;
    ctx.beginPath();
    options.roadPreview.path.forEach((coord, i) => {
      const odd = (coord.y & 1) === 1 ? TILE_W * 0.5 : 0;
      const wx = coord.x * TILE_W + odd;
      const wy = coord.y * TILE_H;
      const [sx, sy] = toScreen(wx, wy);
      if (i === 0) ctx.moveTo(sx, sy);
      else ctx.lineTo(sx, sy);
    });
    ctx.stroke();
    ctx.restore();
  }

  // 4. Kontraststarke Bauplatz-Markierungen (auch vor dunklem Wald lesbar!)
  for (const m of frame.site_markers) {
    const [sx, sy] = toScreen(m.world_x, m.world_y);
    ctx.save();
    ctx.translate(sx, sy);
    const r = Math.max(4, 7 * z);
    ctx.fillStyle = "rgba(18, 14, 10, 0.72)";
    ctx.beginPath();
    ctx.arc(0, 0, r + 1.5, 0, Math.PI * 2);
    ctx.fill();

    const styleMap = {
      flag_only: ["#ffd24d", "F"],
      hut: ["#7be06c", "H"],
      house: ["#4cc9f0", "M"],
      castle: ["#f4a261", "B"],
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
    ctx.font = `bold ${Math.max(8, Math.round(9 * z))}px sans-serif`;
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText(sym, 0, 0.5);
    ctx.restore();
  }

  // 5. Tiefensortierte Objekte mit Kontaktschatten (Baeume, Felsen, Gebaeude, Fahnen, Bewohner, Schiffe)
  for (const ent of frame.entities) {
    const [sx, sy] = toScreen(ent.world_x, ent.world_y);
    const k = ent.kind;

    if (k.entity === "tree") {
      const s = (0.55 + k.stage * 0.22) * z;
      // Kontaktschatten
      ctx.fillStyle = "rgba(0, 0, 0, 0.28)";
      ctx.beginPath();
      ctx.ellipse(sx + 4 * s, sy + 2 * s, 14 * s, 6 * s, 0, 0, Math.PI * 2);
      ctx.fill();
      // Stamm
      ctx.fillStyle = "#5a3a1e";
      ctx.fillRect(sx - 3 * s, sy - 14 * s, 6 * s, 16 * s);
      // Mehrschichtige HD-Krone
      ctx.fillStyle = "#224d1e";
      ctx.beginPath();
      ctx.arc(sx, sy - 20 * s, 14 * s, 0, Math.PI * 2);
      ctx.fill();
      ctx.fillStyle = "#36732b";
      ctx.beginPath();
      ctx.arc(sx - 4 * s, sy - 24 * s, 10 * s, 0, Math.PI * 2);
      ctx.fill();
      ctx.fillStyle = "#4d943c";
      ctx.beginPath();
      ctx.arc(sx - 6 * s, sy - 26 * s, 6 * s, 0, Math.PI * 2);
      ctx.fill();
    } else if (k.entity === "stone") {
      const s = (0.6 + k.remaining * 0.1) * z;
      ctx.fillStyle = "rgba(0, 0, 0, 0.25)";
      ctx.beginPath();
      ctx.ellipse(sx + 3 * s, sy + 3 * s, 15 * s, 7 * s, 0, 0, Math.PI * 2);
      ctx.fill();
      ctx.fillStyle = "#8a929a";
      ctx.strokeStyle = "#383f45";
      ctx.lineWidth = 1.2;
      ctx.beginPath();
      ctx.moveTo(sx - 13 * s, sy + 2 * s);
      ctx.lineTo(sx - 7 * s, sy - 12 * s);
      ctx.lineTo(sx + 5 * s, sy - 14 * s);
      ctx.lineTo(sx + 14 * s, sy + 1 * s);
      ctx.closePath();
      ctx.fill();
      ctx.stroke();
    } else if (k.entity === "building") {
      const bw = 38 * z;
      const bh = 28 * z;
      // Kontaktschatten
      ctx.fillStyle = "rgba(0, 0, 0, 0.34)";
      ctx.beginPath();
      ctx.ellipse(sx + 5 * z, sy + 4 * z, bw * 0.65, bh * 0.38, 0, 0, Math.PI * 2);
      ctx.fill();

      if (k.under_construction) {
        // Baustellengeruest + Fortschrittsbalken
        ctx.fillStyle = "#8b6639";
        ctx.strokeStyle = "#3b2710";
        ctx.lineWidth = 1.5;
        ctx.fillRect(sx - bw * 0.45, sy - bh * 0.55, bw * 0.9, bh * 0.65);
        ctx.strokeRect(sx - bw * 0.45, sy - bh * 0.55, bw * 0.9, bh * 0.65);
        // Fortschrittsbalken
        ctx.fillStyle = "#1b140d";
        ctx.fillRect(sx - 20 * z, sy - bh * 0.95, 40 * z, 6 * z);
        ctx.fillStyle = "#52f28a";
        ctx.fillRect(sx - 19 * z, sy - bh * 0.95 + 1, (38 * z * k.progress_pct) / 100, 4 * z);
      } else {
        // Fertiges HD-Gebaeude mit Fraktions-Architektur
        ctx.fillStyle = "#e6d8be";
        ctx.strokeStyle = "#2d2115";
        ctx.lineWidth = 1.5;
        ctx.fillRect(sx - bw * 0.45, sy - bh * 0.65, bw * 0.9, bh * 0.72);
        ctx.strokeRect(sx - bw * 0.45, sy - bh * 0.65, bw * 0.9, bh * 0.72);

        // Dach je nach Fraktion & Spielerfarbe
        ctx.fillStyle = factionRoofColor(k.faction, ent.color_hex);
        ctx.beginPath();
        ctx.moveTo(sx - bw * 0.56, sy - bh * 0.6);
        ctx.lineTo(sx, sy - bh * 1.25);
        ctx.lineTo(sx + bw * 0.56, sy - bh * 0.6);
        ctx.closePath();
        ctx.fill();
        ctx.stroke();

        // Tuer
        ctx.fillStyle = "#4d321b";
        ctx.fillRect(sx - 4 * z, sy - 10 * z, 8 * z, 11 * z);
      }

      if (ent.label && z >= 0.75) {
        ctx.fillStyle = "rgba(18, 13, 8, 0.78)";
        ctx.font = `600 ${Math.max(9, Math.round(10 * z))}px sans-serif`;
        ctx.textAlign = "center";
        const tw = ctx.measureText(ent.label).width + 8;
        ctx.fillRect(sx - tw / 2, sy + 6 * z, tw, 13 * z);
        ctx.fillStyle = "#f7e6c4";
        ctx.fillText(ent.label, sx, sy + 16 * z);
      }
      if (k.wait_reason) {
        ctx.fillStyle = "#ffb703";
        ctx.beginPath();
        ctx.arc(sx + bw * 0.42, sy - bh * 0.95, 5 * z, 0, Math.PI * 2);
        ctx.fill();
      }
    } else if (k.entity === "flag") {
      // Fahnenmast & Spielerwimpel
      ctx.fillStyle = "rgba(0,0,0,0.3)";
      ctx.beginPath();
      ctx.ellipse(sx + 2 * z, sy + 2 * z, 6 * z, 3 * z, 0, 0, Math.PI * 2);
      ctx.fill();
      ctx.strokeStyle = "#d9c8a2";
      ctx.lineWidth = Math.max(1.5, 2 * z);
      ctx.beginPath();
      ctx.moveTo(sx, sy + 2 * z);
      ctx.lineTo(sx, sy - 20 * z);
      ctx.stroke();
      ctx.fillStyle = ent.color_hex || "#2f6fed";
      ctx.beginPath();
      ctx.moveTo(sx, sy - 20 * z);
      ctx.lineTo(sx + 13 * z, sy - 16 * z + Math.sin(timeSec * 4 + k.id) * 1.5 * z);
      ctx.lineTo(sx, sy - 11 * z);
      ctx.closePath();
      ctx.fill();

      // Wartende Waren um die Fahne sichtbar anordnen
      k.wares.forEach((ware, idx) => {
        const ang = (idx / Math.max(1, k.wares.length)) * Math.PI * 2;
        const wx = sx + Math.cos(ang) * 11 * z;
        const wy = sy + Math.sin(ang) * 6 * z;
        drawWareIcon(ctx, ware, wx, wy, z * 0.85);
      });
    } else if (k.entity === "worker") {
      const bob = k.anim_state === "walk" || k.anim_state === "carry" ? Math.sin(timeSec * 10 + k.id) * 2 * z : 0;
      ctx.fillStyle = "rgba(0, 0, 0, 0.32)";
      ctx.beginPath();
      ctx.ellipse(sx, sy + 2 * z, 6 * z, 3 * z, 0, 0, Math.PI * 2);
      ctx.fill();
      // Koerper
      ctx.fillStyle = ent.color_hex || "#2f6fed";
      ctx.strokeStyle = "#1a130b";
      ctx.lineWidth = 1.1;
      ctx.beginPath();
      ctx.roundRect(sx - 4 * z, sy - 13 * z + bob, 8 * z, 12 * z, 3 * z);
      ctx.fill();
      ctx.stroke();
      // Kopf
      ctx.fillStyle = "#f2c6a0";
      ctx.beginPath();
      ctx.arc(sx, sy - 16 * z + bob, 3.8 * z, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();
      // Getragene Ware deutlich ueber der Schulter!
      if (k.carrying) {
        drawWareIcon(ctx, k.carrying, sx + 5 * z, sy - 13 * z + bob, z * 0.9);
      }
    } else if (k.entity === "ship") {
      const rock = Math.sin(timeSec * 3 + k.id) * 2 * z;
      ctx.fillStyle = "#6e4726";
      ctx.strokeStyle = "#2b190b";
      ctx.beginPath();
      ctx.moveTo(sx - 18 * z, sy + rock);
      ctx.lineTo(sx + 18 * z, sy + rock);
      ctx.lineTo(sx + 12 * z, sy + 8 * z + rock);
      ctx.lineTo(sx - 12 * z, sy + 8 * z + rock);
      ctx.closePath();
      ctx.fill();
      ctx.stroke();
      // Segel
      ctx.fillStyle = "#f5ecd8";
      ctx.beginPath();
      ctx.moveTo(sx, sy - 22 * z + rock);
      ctx.lineTo(sx + 14 * z, sy - 4 * z + rock);
      ctx.lineTo(sx, sy - 4 * z + rock);
      ctx.closePath();
      ctx.fill();
      ctx.stroke();
    }
  }

  // 6. Ausgewaehltes Feld hervorheben
  if (options.selectedTile) {
    const selTile = frame.visible_tiles.find(
      (t) => t.coord.x === options.selectedTile.x && t.coord.y === options.selectedTile.y
    );
    if (selTile) {
      const [sx, sy] = toScreen(selTile.world_x, selTile.world_y);
      ctx.strokeStyle = "#ffe066";
      ctx.lineWidth = 2.5;
      ctx.beginPath();
      ctx.ellipse(sx, sy, TILE_W * 0.48 * z, TILE_H * 0.56 * z, 0, 0, Math.PI * 2);
      ctx.stroke();
    }
  }

  // 7. Virtueller Cursor fuer Spieler 2 (Splitscreen Issue #24)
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

export function drawMinimap(canvas, frame, mapW, mapH) {
  const ctx = canvas.getContext("2d");
  ctx.fillStyle = "#120f0c";
  ctx.fillRect(0, 0, canvas.width, canvas.height);
  const cw = canvas.width / Math.max(1, mapW);
  const ch = canvas.height / Math.max(1, mapH);

  for (const t of frame.visible_tiles) {
    if (t.visibility === "unexplored") continue;
    ctx.fillStyle = terrainBaseColor(frame.palette, t.terrain);
    ctx.fillRect(t.coord.x * cw, t.coord.y * ch, Math.ceil(cw), Math.ceil(ch));
    if (t.visibility === "explored") {
      ctx.fillStyle = "rgba(0,0,0,0.45)";
      ctx.fillRect(t.coord.x * cw, t.coord.y * ch, Math.ceil(cw), Math.ceil(ch));
    }
  }
  for (const ent of frame.entities) {
    if (ent.kind.entity === "building") {
      ctx.fillStyle = ent.color_hex || "#ffffff";
      const bx = (ent.world_x / TILE_W) * cw;
      const by = (ent.world_y / TILE_H) * ch;
      ctx.fillRect(bx - 2, by - 2, 4, 4);
    }
  }
}
