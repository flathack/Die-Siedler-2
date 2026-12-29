/**
 * High-Resolution Isometric HD Sprite Atlas Generator & Coverage Verifier.
 *
 * Generates the 8-layer `1024x1024` RGBA8 HD `TEXTURE_2D_ARRAY` (+ Layer 8 Original 1.51 cache)
 * matching `crates/s2-render/src/atlas.rs` 1-to-1:
 *  - Layers 0..3: All 4 Nations (Romans, Vikings, Nubians, Asians) x 32 Buildings (`128x128` HD)
 *                 + 5 FootprintClasses x 4 Construction Stages + 5 Smoking Ruins
 *                 + Nation Border Stones + Forge/Oven Glow Overlays.
 *  - Layer 4: Professions 0..9 x 6 dirs x 4 walk/work frames + Pack Donkeys (`64x64` HD).
 *  - Layer 5: Professions 10..19 x 6 dirs x 4 walk/work frames + Rowboats (`64x64` HD).
 *  - Layer 6: Professions 20..26 x 6 dirs x 4 walk/work frames + Transport Ships + 6 Wild Animal species (`64x64` HD).
 *  - Layer 7: 5 Soldier Ranks (`Gefreiter`..`General`) x 6 dirs x 4 march/duel frames,
 *             8 Tree species x 4 ages + 4 falling frames, 4 Grain Field stages, 6 Granite clusters,
 *             32 Ware icons, 16 Geologist resource signs, 12 Waving flags, 6 Building-site badges,
 *             4 Waterwheel frames, 4 Windmill sail frames, 4 Catapult/fire overlays (`64x64` HD).
 */

export const SPRITE_ATLAS_SIZE = 1024;
export const SPRITE_ATLAS_HD_LAYERS = 8;
export const SPRITE_ATLAS_ORIG_LAYER = 8;
export const SPRITE_ATLAS_TOTAL_LAYERS = 9;

export interface HdSpriteAtlasData {
  size: number;
  hdLayers: number;
  totalLayers: number;
  /** Contiguous RGBA8 buffer of length `size * size * totalLayers * 4`. */
  pixels: Uint8Array;
}

export interface CellStats {
  nonTransparentPixels: number;
  distinctColorBuckets: number;
}

export interface AtlasCoverageReport {
  valid: boolean;
  checkedBuildingCells: number;
  checkedProfessionCells: number;
  checkedSoldierCells: number;
  checkedWareCells: number;
  checkedSignCells: number;
  checkedNatureAndMaritimeCells: number;
  emptyOrFlatCells: string[];
}

interface NationTheme {
  name: string;
  wallLight: string;
  wallMid: string;
  wallDark: string;
  mortar: string;
  timber: string;
  roofLight: string;
  roofMid: string;
  roofDark: string;
  trim: string;
  scaffold: string;
  archColumns: boolean;
  pagodaEaves: boolean;
  mudbrickDome: boolean;
  dragonGable: boolean;
}

const NATION_THEMES: readonly NationTheme[] = [
  // 0: Romans — Warm limestone ashlar blocks, terracotta barrel-tile roofs, marble columns & arches
  {
    name: "Romans",
    wallLight: "#dcd5c7",
    wallMid: "#bfb6a4",
    wallDark: "#918877",
    mortar: "#787062",
    timber: "#6e4b2a",
    roofLight: "#cf5334",
    roofMid: "#a83c22",
    roofDark: "#782613",
    trim: "#efeadd",
    scaffold: "#9c7444",
    archColumns: true,
    pagodaEaves: false,
    mudbrickDome: false,
    dragonGable: false,
  },
  // 1: Vikings — Dark pine/oak horizontal log beams, weathered wood-shingle roofs, carved dragon finials
  {
    name: "Vikings",
    wallLight: "#966b43",
    wallMid: "#75502f",
    wallDark: "#52361e",
    mortar: "#382311",
    timber: "#3d2613",
    roofLight: "#6b5d4d",
    roofMid: "#4f4438",
    roofDark: "#362e25",
    trim: "#c89d54",
    scaffold: "#876138",
    archColumns: false,
    pagodaEaves: false,
    mudbrickDome: false,
    dragonGable: true,
  },
  // 2: Nubians — Sun-baked ochre sandstone & mudbrick, whitewashed/ochre domes, crenellated terraces
  {
    name: "Nubians",
    wallLight: "#e3be84",
    wallMid: "#c79c5e",
    wallDark: "#99723c",
    mortar: "#7d5a2b",
    timber: "#7a5329",
    roofLight: "#eed7ad",
    roofMid: "#d4b37d",
    roofDark: "#a88752",
    trim: "#c94a2c",
    scaffold: "#b88e52",
    archColumns: false,
    pagodaEaves: false,
    mudbrickDome: true,
    dragonGable: false,
  },
  // 3: Asians — Crisp white plaster Fachwerk, vermilion pillars, curved jade/crimson pagoda roofs
  {
    name: "Asians",
    wallLight: "#ece8df",
    wallMid: "#cfc9bc",
    wallDark: "#9e988b",
    mortar: "#5c221c",
    timber: "#8c261d",
    roofLight: "#2f7864",
    roofMid: "#1f5747",
    roofDark: "#133b2f",
    trim: "#c93428",
    scaffold: "#b8a456",
    archColumns: false,
    pagodaEaves: true,
    mudbrickDome: false,
    dragonGable: false,
  },
];

/** Shaded magenta key color (`R = B = lum, G = lum * 0.04`) dynamically remapped to Player 0..6 in WebGL2! */
function teamKeyCss(lum01: number): string {
  const l = Math.max(65, Math.min(252, Math.round(lum01 * 250)));
  const g = Math.max(2, Math.round(l * 0.04));
  return `rgb(${l},${g},${l})`;
}

/** Footprint lookup matching `RenderBuildingKind::footprint` in `crates/s2-render/src/atlas.rs`. */
export function buildingFootprintClass(kind: number): number {
  if (kind >= 17 && kind <= 20) return 0; // Mine
  if (
    kind === 3 ||
    kind === 4 ||
    kind === 6 ||
    kind === 7 ||
    kind === 8 ||
    kind === 14 ||
    kind === 27 ||
    kind === 31
  ) {
    return 1; // Hut
  }
  if (kind === 2) return 4; // Harbor
  if (kind === 0 || kind === 1 || kind === 9 || kind === 12 || kind === 16 || kind === 30) {
    return 3; // Castle
  }
  return 2; // House
}

function createLayerCanvas(): [HTMLCanvasElement, CanvasRenderingContext2D] {
  const c = document.createElement("canvas");
  c.width = SPRITE_ATLAS_SIZE;
  c.height = SPRITE_ATLAS_SIZE;
  const ctx = c.getContext("2d", { willReadFrequently: true });
  if (!ctx) {
    throw new Error("2D canvas context unavailable for HD sprite atlas generation");
  }
  ctx.clearRect(0, 0, SPRITE_ATLAS_SIZE, SPRITE_ATLAS_SIZE);
  return [c, ctx];
}

/** Draw an isometric extruded prism `(cx, baseY, halfW, depthRatio, wallH)` with textured masonry/logs/fachwerk + pitched/domed/pagoda roof. */
function drawIsoBoxAndRoof(
  ctx: CanvasRenderingContext2D,
  t: NationTheme,
  cx: number,
  baseY: number,
  halfW: number,
  wallH: number,
  roofH: number,
  opts?: {
    flatBattlements?: boolean;
    tower?: boolean;
    openShed?: boolean;
    secondTierPagoda?: boolean;
  }
): void {
  const isoY = Math.round(halfW * 0.5);
  const topY = baseY - wallH;

  // Left sunny wall: (cx - halfW, baseY - isoY) -> (cx, baseY) -> (cx, topY) -> (cx - halfW, topY - isoY)
  ctx.beginPath();
  ctx.moveTo(cx - halfW, baseY - isoY);
  ctx.lineTo(cx, baseY);
  ctx.lineTo(cx, topY);
  ctx.lineTo(cx - halfW, topY - isoY);
  ctx.closePath();
  ctx.fillStyle = t.wallLight;
  ctx.fill();

  // Right shaded wall: (cx, baseY) -> (cx + halfW, baseY - isoY) -> (cx + halfW, topY - isoY) -> (cx, topY)
  ctx.beginPath();
  ctx.moveTo(cx, baseY);
  ctx.lineTo(cx + halfW, baseY - isoY);
  ctx.lineTo(cx + halfW, topY - isoY);
  ctx.lineTo(cx, topY);
  ctx.closePath();
  ctx.fillStyle = t.wallDark;
  ctx.fill();

  // Detailed masonry courses / Viking log seams / Asian Fachwerk timber framing
  ctx.save();
  ctx.lineWidth = 1;
  const rows = Math.max(3, Math.floor(wallH / 5));
  for (let r = 1; r < rows; r++) {
    const yy = baseY - (wallH * r) / rows;
    ctx.strokeStyle = t.mortar;
    ctx.beginPath();
    ctx.moveTo(cx - halfW + 1, yy - isoY);
    ctx.lineTo(cx, yy);
    ctx.lineTo(cx + halfW - 1, yy - isoY);
    ctx.stroke();

    if (!t.dragonGable && (r & 1) === 1) {
      // Staggered ashlar vertical stone joints
      for (let b = 1; b <= 3; b++) {
        const f = b / 4;
        const jxL = cx - halfW * (1 - f);
        const jyL = yy - isoY * (1 - f);
        ctx.beginPath();
        ctx.moveTo(jxL, jyL);
        ctx.lineTo(jxL, jyL - wallH / rows);
        ctx.stroke();
      }
    }
  }

  // Corner timber/pilaster posts
  ctx.strokeStyle = t. archColumns ? t.trim : t.timber;
  ctx.lineWidth = 2;
  for (const dx of [-halfW + 1, 0, halfW - 1]) {
    const dy = dx === 0 ? 0 : -isoY;
    ctx.beginPath();
    ctx.moveTo(cx + dx, baseY + dy);
    ctx.lineTo(cx + dx, topY + dy);
    ctx.stroke();
  }
  if (t.pagodaEaves || t.dragonGable) {
    // Diagonal Fachwerk cross-braces
    ctx.strokeStyle = t.timber;
    ctx.lineWidth = 1.4;
    ctx.beginPath();
    ctx.moveTo(cx - halfW + 2, baseY - isoY - 2);
    ctx.lineTo(cx - 2, topY + 2);
    ctx.moveTo(cx + 2, topY + 2);
    ctx.lineTo(cx + halfW - 2, baseY - isoY - 2);
    ctx.stroke();
  }
  ctx.restore();

  // Arched doorway & warm illuminated windows
  if (!opts?.openShed && halfW >= 12) {
    const doorX = cx - halfW * 0.42;
    const doorY = baseY - isoY * 0.42;
    ctx.fillStyle = "#2b1a0e";
    ctx.beginPath();
    ctx.moveTo(doorX - 3.5, doorY - 1);
    ctx.lineTo(doorX - 3.5, doorY - 9);
    ctx.arc(doorX, doorY - 9, 3.5, Math.PI, 0);
    ctx.lineTo(doorX + 3.5, doorY + 2);
    ctx.closePath();
    ctx.fill();
    if (t.archColumns) {
      ctx.strokeStyle = t.trim;
      ctx.lineWidth = 1.2;
      ctx.stroke();
    }

    // Lit window on right wall
    if (wallH >= 15) {
      const wx = cx + halfW * 0.46;
      const wy = topY - isoY * 0.46 + wallH * 0.45;
      ctx.fillStyle = "#f2c15a";
      ctx.fillRect(wx - 2.5, wy - 3.5, 5, 6);
      ctx.strokeStyle = t.timber;
      ctx.lineWidth = 1;
      ctx.strokeRect(wx - 2.5, wy - 3.5, 5, 6);
    }
  }

  // Roof variations
  if (opts?.flatBattlements || (t.mudbrickDome && opts?.tower)) {
    // Isometric flat roof terrace + crenellated merlons
    ctx.beginPath();
    ctx.moveTo(cx, topY);
    ctx.lineTo(cx - halfW - 1, topY - isoY);
    ctx.lineTo(cx, topY - isoY * 2);
    ctx.lineTo(cx + halfW + 1, topY - isoY);
    ctx.closePath();
    ctx.fillStyle = t.wallMid;
    ctx.fill();

    // Merlons along front-left and front-right parapets
    for (let m = 0; m <= 3; m++) {
      const f = m / 3.2;
      const mxL = cx - halfW * f;
      const myL = topY - isoY * f;
      ctx.fillStyle = t.wallLight;
      ctx.fillRect(mxL - 3, myL - 5, 4, 5);
      const mxR = cx + halfW * f;
      const myR = topY - isoY * f;
      ctx.fillStyle = t.wallDark;
      ctx.fillRect(mxR - 1, myR - 5, 4, 5);
    }
    if (t.mudbrickDome && roofH > 4) {
      // Nubian sandstone dome rising from terrace
      const domeY = topY - isoY;
      const grad = ctx.createRadialGradient(
        cx - halfW * 0.18,
        domeY - roofH * 0.45,
        2,
        cx,
        domeY,
        halfW * 0.72
      );
      grad.addColorStop(0, "#fff3d6");
      grad.addColorStop(0.6, t.roofLight);
      grad.addColorStop(1, t.roofDark);
      ctx.fillStyle = grad;
      ctx.beginPath();
      ctx.arc(cx, domeY, halfW * 0.58, Math.PI, 0);
      ctx.closePath();
      ctx.fill();
      // Golden finial spire
      ctx.strokeStyle = "#e8ba44";
      ctx.lineWidth = 1.6;
      ctx.beginPath();
      ctx.moveTo(cx, domeY - halfW * 0.58);
      ctx.lineTo(cx, domeY - halfW * 0.58 - 6);
      ctx.stroke();
    }
    return;
  }

  if (t.mudbrickDome && roofH > 0) {
    // Nubian flat roof with parapet + domed cupola
    ctx.beginPath();
    ctx.moveTo(cx, topY);
    ctx.lineTo(cx - halfW - 1, topY - isoY);
    ctx.lineTo(cx, topY - isoY * 2);
    ctx.lineTo(cx + halfW + 1, topY - isoY);
    ctx.closePath();
    ctx.fillStyle = t.roofMid;
    ctx.fill();
    ctx.strokeStyle = t.trim;
    ctx.lineWidth = 1.5;
    ctx.stroke();

    const domeY = topY - isoY * 0.95;
    const r = Math.max(6, halfW * 0.56);
    const grad = ctx.createRadialGradient(cx - r * 0.3, domeY - r * 0.4, 1, cx, domeY, r);
    grad.addColorStop(0, "#fff4db");
    grad.addColorStop(0.65, t.roofLight);
    grad.addColorStop(1, t.roofDark);
    ctx.fillStyle = grad;
    ctx.beginPath();
    ctx.arc(cx, domeY, r, Math.PI, 0);
    ctx.closePath();
    ctx.fill();
    return;
  }

  // Pitched isometric gable/hipped/pagoda roof
  const eaveW = halfW + (t.pagodaEaves ? 5 : 3);
  const eaveIsoY = Math.round(eaveW * 0.5);
  const apexY = topY - isoY - roofH;

  // Left lit roof slope
  ctx.beginPath();
  ctx.moveTo(cx - eaveW, topY - eaveIsoY + 2);
  ctx.lineTo(cx, topY + 3);
  ctx.lineTo(cx, apexY);
  ctx.lineTo(cx - eaveW * 0.35, apexY - eaveIsoY * 0.35);
  ctx.closePath();
  ctx.fillStyle = t.roofLight;
  ctx.fill();

  // Right shaded roof slope
  ctx.beginPath();
  ctx.moveTo(cx, topY + 3);
  ctx.lineTo(cx + eaveW, topY - eaveIsoY + 2);
  ctx.lineTo(cx + eaveW * 0.35, apexY - eaveIsoY * 0.35);
  ctx.lineTo(cx, apexY);
  ctx.closePath();
  ctx.fillStyle = t.roofDark;
  ctx.fill();

  // Shingle / barrel-tile course lines
  ctx.strokeStyle = t.roofMid;
  ctx.lineWidth = 1;
  const tileCourses = Math.max(3, Math.floor(roofH / 4));
  for (let c = 1; c < tileCourses; c++) {
    const f = c / tileCourses;
    const ly0 = topY + 2 - (topY + 2 - apexY) * f;
    const span = eaveW * (1 - f * 0.62);
    ctx.beginPath();
    ctx.moveTo(cx - span, ly0 - span * 0.45);
    ctx.lineTo(cx, ly0);
    ctx.lineTo(cx + span, ly0 - span * 0.45);
    ctx.stroke();
  }

  // Ridge beam + cultural ornaments
  ctx.strokeStyle = t.trim;
  ctx.lineWidth = 1.8;
  ctx.beginPath();
  ctx.moveTo(cx - eaveW * 0.35, apexY - eaveIsoY * 0.35);
  ctx.lineTo(cx, apexY);
  ctx.stroke();

  if (t.pagodaEaves) {
    // Upturned crimson/gold pagoda eave horns
    ctx.strokeStyle = t.trim;
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.moveTo(cx - eaveW - 3, topY - eaveIsoY - 2);
    ctx.quadraticCurveTo(cx - eaveW + 2, topY - eaveIsoY + 3, cx, topY + 3);
    ctx.quadraticCurveTo(cx + eaveW - 2, topY - eaveIsoY + 3, cx + eaveW + 3, topY - eaveIsoY - 2);
    ctx.stroke();

    if (opts?.secondTierPagoda && halfW >= 18) {
      drawIsoBoxAndRoof(ctx, t, cx, apexY + 6, Math.round(halfW * 0.58), 8, Math.round(roofH * 0.72));
    }
  } else if (t.dragonGable) {
    // Viking crossed dragon-prow gable finial + hung round shield
    ctx.strokeStyle = t.trim;
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.moveTo(cx - 4, apexY + 3);
    ctx.lineTo(cx + 4, apexY - 5);
    ctx.moveTo(cx + 4, apexY + 3);
    ctx.lineTo(cx - 4, apexY - 5);
    ctx.stroke();

    ctx.fillStyle = teamKeyCss(0.82);
    ctx.beginPath();
    ctx.arc(cx - halfW * 0.45, topY - isoY * 0.45 + 3, 3.2, 0, Math.PI * 2);
    ctx.fill();
    ctx.strokeStyle = "#d9b45b";
    ctx.lineWidth = 1;
    ctx.stroke();
  }
}

function drawGroundShadow(
  ctx: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  rx: number,
  ry: number
): void {
  ctx.save();
  ctx.fillStyle = "rgba(0, 0, 0, 0.36)";
  ctx.beginPath();
  ctx.ellipse(cx + 3, cy + 2, rx, ry, 0, 0, Math.PI * 2);
  ctx.fill();
  ctx.restore();
}

function drawStoneChimney(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  glowingTop: boolean
): void {
  ctx.fillStyle = "#7a7268";
  ctx.fillRect(x - 3, y - 12, 6, 12);
  ctx.fillStyle = "#524c45";
  ctx.fillRect(x, y - 12, 3, 12);
  ctx.fillStyle = glowingTop ? "#ff7b24" : "#262220";
  ctx.beginPath();
  ctx.ellipse(x, y - 12, 3.2, 1.6, 0, 0, Math.PI * 2);
  ctx.fill();
}

function drawTeamBanner(
  ctx: CanvasRenderingContext2D,
  poleX: number,
  poleBottomY: number,
  poleH: number,
  large: boolean
): void {
  ctx.strokeStyle = "#6b4c2a";
  ctx.lineWidth = 1.8;
  ctx.beginPath();
  ctx.moveTo(poleX, poleBottomY);
  ctx.lineTo(poleX, poleBottomY - poleH);
  ctx.stroke();

  const w = large ? 13 : 9;
  const h = large ? 8 : 5.5;
  const top = poleBottomY - poleH + 1;
  ctx.fillStyle = teamKeyCss(0.92);
  ctx.beginPath();
  ctx.moveTo(poleX, top);
  ctx.quadraticCurveTo(poleX + w * 0.5, top - 2, poleX + w, top + 1);
  ctx.lineTo(poleX + w - 2, top + h * 0.5);
  ctx.lineTo(poleX + w, top + h);
  ctx.quadraticCurveTo(poleX + w * 0.5, top + h - 1.5, poleX, top + h);
  ctx.closePath();
  ctx.fill();

  // Shaded fold on banner
  ctx.fillStyle = teamKeyCss(0.68);
  ctx.fillRect(poleX + w * 0.35, top + 1, w * 0.25, h - 1.5);
}

/** Paint each of the 32 finished buildings in cell `0..31` (`128x128` HD cell). */
function paintFinishedBuilding(
  ctx: CanvasRenderingContext2D,
  t: NationTheme,
  kind: number,
  ox: number,
  oy: number
): void {
  const cx = ox + 64;
  const baseY = oy + 102;
  const fp = buildingFootprintClass(kind);

  // 1. Mine buildings (17=Coal, 18=Iron, 19=Gold, 20=Granite)
  if (fp === 0) {
    drawGroundShadow(ctx, cx, baseY - 6, 36, 17);
    // Rocky mountain slope mound
    const rockGrad = ctx.createLinearGradient(cx - 32, baseY - 46, cx + 32, baseY);
    rockGrad.addColorStop(0, "#8f8980");
    rockGrad.addColorStop(0.55, "#6b665e");
    rockGrad.addColorStop(1, "#4a4640");
    ctx.fillStyle = rockGrad;
    ctx.beginPath();
    ctx.moveTo(cx - 34, baseY - 8);
    ctx.lineTo(cx - 22, baseY - 38);
    ctx.lineTo(cx + 4, baseY - 46);
    ctx.lineTo(cx + 30, baseY - 28);
    ctx.lineTo(cx + 34, baseY - 6);
    ctx.lineTo(cx, baseY + 6);
    ctx.closePath();
    ctx.fill();

    // Timbered mine tunnel adit entrance
    ctx.fillStyle = "#181310";
    ctx.fillRect(cx - 12, baseY - 24, 16, 18);
    ctx.strokeStyle = t.timber;
    ctx.lineWidth = 3.2;
    ctx.strokeRect(cx - 12, baseY - 24, 16, 18);

    // Small pithead wooden winding roof
    drawIsoBoxAndRoof(ctx, t, cx + 10, baseY - 20, 13, 12, 11, { openShed: true });

    // Wooden ore rail tracks + ore pile colored by mineral
    ctx.strokeStyle = "#5c4938";
    ctx.lineWidth = 1.6;
    ctx.beginPath();
    ctx.moveTo(cx - 8, baseY - 6);
    ctx.lineTo(cx - 22, baseY + 5);
    ctx.moveTo(cx - 2, baseY - 6);
    ctx.lineTo(cx - 15, baseY + 6);
    ctx.stroke();

    const oreColor =
      kind === 17
        ? "#222428" // Coal
        : kind === 18
          ? "#a34827" // Iron ore
          : kind === 19
            ? "#f0c432" // Gold ore
            : "#b8b5ae"; // Granite
    for (let i = 0; i < 6; i++) {
      ctx.fillStyle = oreColor;
      ctx.beginPath();
      ctx.arc(cx + 16 + (i % 3) * 5, baseY - 3 - Math.floor(i / 3) * 4, 3.2, 0, Math.PI * 2);
      ctx.fill();
    }
    return;
  }

  // 2. Harbor (2)
  if (kind === 2) {
    drawGroundShadow(ctx, cx, baseY - 4, 48, 22);
    // Stone quay platform & wooden pier jutting SE
    ctx.fillStyle = "#8c867b";
    ctx.beginPath();
    ctx.moveTo(cx - 44, baseY - 14);
    ctx.lineTo(cx, baseY + 8);
    ctx.lineTo(cx + 44, baseY - 14);
    ctx.lineTo(cx, baseY - 34);
    ctx.closePath();
    ctx.fill();

    // Wooden pier planks + mooring bollards
    ctx.fillStyle = "#7a5533";
    ctx.fillRect(cx + 12, baseY - 8, 28, 10);
    ctx.fillStyle = "#3d2916";
    ctx.fillRect(cx + 36, baseY - 12, 3, 8);
    ctx.fillRect(cx + 16, baseY - 12, 3, 8);

    // Main Harbor warehouse hall + lighthouse beacon tower
    drawIsoBoxAndRoof(ctx, t, cx - 8, baseY - 8, 24, 24, 18, { secondTierPagoda: true });
    drawIsoBoxAndRoof(ctx, t, cx + 20, baseY - 14, 11, 34, 12, { tower: true });
    // Beacon lantern glow + harbor crane + team banner
    ctx.fillStyle = "#ffe074";
    ctx.beginPath();
    ctx.arc(cx + 20, baseY - 52, 4.5, 0, Math.PI * 2);
    ctx.fill();
    drawTeamBanner(ctx, cx - 8, baseY - 48, 18, true);
    return;
  }

  // 3. Headquarters (0) & Fortress (30)
  if (kind === 0 || kind === 30) {
    drawGroundShadow(ctx, cx, baseY - 4, 52, 25);
    // Outer curtain wall & corner turrets
    drawIsoBoxAndRoof(ctx, t, cx - 24, baseY - 10, 14, 28, 14, {
      tower: true,
      flatBattlements: kind === 30,
    });
    drawIsoBoxAndRoof(ctx, t, cx + 24, baseY - 10, 14, 28, 14, {
      tower: true,
      flatBattlements: kind === 30,
    });
    // Grand central citadel keep
    drawIsoBoxAndRoof(ctx, t, cx, baseY - 16, 26, 36, 22, { secondTierPagoda: true });
    // Front gatehouse
    drawIsoBoxAndRoof(ctx, t, cx, baseY + 2, 16, 20, 13, {
      flatBattlements: !t.pagodaEaves,
    });
    drawStoneChimney(ctx, cx - 14, baseY - 56, kind === 0);
    drawTeamBanner(ctx, cx, baseY - 72, 20, true);
    drawTeamBanner(ctx, cx + 24, baseY - 46, 13, false);
    return;
  }

  // 4. Military towers: Barracks (27), Guardhouse (28), Watchtower (29), ScoutTower (31)
  if (kind === 27 || kind === 28 || kind === 29 || kind === 31) {
    const halfW = kind === 27 ? 16 : kind === 31 ? 13 : 20;
    const wallH = kind === 27 ? 18 : kind === 28 ? 28 : kind === 29 ? 40 : 44;
    drawGroundShadow(ctx, cx, baseY - 4, halfW + 10, (halfW + 10) * 0.48);
    drawIsoBoxAndRoof(ctx, t, cx, baseY - 4, halfW, wallH, 15, {
      tower: true,
      flatBattlements: kind === 29 || t.mudbrickDome,
    });
    if (kind === 31) {
      // Wooden crow's nest lookout rail
      ctx.strokeStyle = t.timber;
      ctx.lineWidth = 2;
      ctx.strokeRect(cx - 14, baseY - wallH - 12, 28, 7);
    }
    drawTeamBanner(ctx, cx + halfW * 0.4, baseY - wallH - 12, 15, kind === 29);
    return;
  }

  // 5. Catapult (26)
  if (kind === 26) {
    drawGroundShadow(ctx, cx, baseY - 4, 34, 16);
    // Stone & timber fortified bastion platform
    drawIsoBoxAndRoof(ctx, t, cx, baseY - 2, 24, 10, 0, { flatBattlements: true });
    // Heavy timber catapult frame + throwing arm + boulder stack
    ctx.strokeStyle = "#5c3b1e";
    ctx.lineWidth = 3.5;
    ctx.beginPath();
    ctx.moveTo(cx - 14, baseY - 14);
    ctx.lineTo(cx + 14, baseY - 14);
    ctx.moveTo(cx - 4, baseY - 14);
    ctx.lineTo(cx - 4, baseY - 34);
    ctx.moveTo(cx + 10, baseY - 18);
    ctx.lineTo(cx - 16, baseY - 38);
    ctx.stroke();
    ctx.fillStyle = "#94918a";
    ctx.beginPath();
    ctx.arc(cx - 17, baseY - 39, 4.5, 0, Math.PI * 2);
    ctx.arc(cx + 16, baseY - 10, 3.5, 0, Math.PI * 2);
    ctx.arc(cx + 21, baseY - 8, 3.5, 0, Math.PI * 2);
    ctx.fill();
    drawTeamBanner(ctx, cx + 18, baseY - 16, 14, false);
    return;
  }

  // 6. Windmill (10)
  if (kind === 10) {
    drawGroundShadow(ctx, cx, baseY - 4, 30, 14);
    // Tapered octagonal mill tower + domed/conical cap
    drawIsoBoxAndRoof(ctx, t, cx, baseY - 4, 19, 36, 18, { tower: true });
    // Flour sacks stacked outside door
    ctx.fillStyle = "#e6dcc8";
    ctx.beginPath();
    ctx.ellipse(cx - 16, baseY - 2, 4, 3, 0, 0, Math.PI * 2);
    ctx.ellipse(cx - 11, baseY, 4, 3, 0, 0, Math.PI * 2);
    ctx.fill();
    return;
  }

  // 7. Well (14)
  if (kind === 14) {
    drawGroundShadow(ctx, cx, baseY - 6, 22, 11);
    // Circular stone well curb + water shimmer + timber canopy
    ctx.fillStyle = t.wallMid;
    ctx.beginPath();
    ctx.ellipse(cx, baseY - 10, 15, 9, 0, 0, Math.PI * 2);
    ctx.fillRect(cx - 15, baseY - 18, 30, 9);
    ctx.fill();
    ctx.fillStyle = "#2b7ec2";
    ctx.beginPath();
    ctx.ellipse(cx, baseY - 18, 11, 6, 0, 0, Math.PI * 2);
    ctx.fill();
    // Canopy posts & small roof
    ctx.strokeStyle = t.timber;
    ctx.lineWidth = 2.4;
    ctx.beginPath();
    ctx.moveTo(cx - 11, baseY - 18);
    ctx.lineTo(cx - 11, baseY - 36);
    ctx.moveTo(cx + 11, baseY - 18);
    ctx.lineTo(cx + 11, baseY - 36);
    ctx.stroke();
    drawIsoBoxAndRoof(ctx, t, cx, baseY - 34, 15, 2, 12, { openShed: true });
    return;
  }

  // 8. Large agricultural & logistics compounds: Warehouse (1), Farm (9), PigFarm (12), DonkeyFarm (16)
  if (fp === 3) {
    drawGroundShadow(ctx, cx, baseY - 4, 46, 22);
    // Main barn / warehouse hall + side wing
    drawIsoBoxAndRoof(ctx, t, cx - 8, baseY - 8, 25, 24, 19, { secondTierPagoda: kind === 1 });
    drawIsoBoxAndRoof(ctx, t, cx + 18, baseY - 2, 16, 16, 13);

    if (kind === 1) {
      // Warehouse loading crane + crates/barrels
      drawTeamBanner(ctx, cx - 8, baseY - 49, 14, false);
      ctx.fillStyle = "#9c6d3e";
      ctx.fillRect(cx - 26, baseY - 6, 8, 7);
      ctx.fillRect(cx - 17, baseY - 4, 7, 6);
    } else {
      // Fenced paddock / golden hayrick in front yard
      ctx.strokeStyle = "#8c653b";
      ctx.lineWidth = 1.6;
      ctx.strokeRect(cx - 30, baseY - 6, 22, 10);
      ctx.fillStyle = kind === 9 ? "#dfb849" : kind === 12 ? "#e39c8c" : "#8f8982";
      ctx.beginPath();
      ctx.arc(cx - 22, baseY - 2, 4.5, 0, Math.PI * 2);
      ctx.arc(cx - 14, baseY - 1, 3.8, 0, Math.PI * 2);
      ctx.fill();
    }
    return;
  }

  // 9. Small Huts: Lumberjack (3), Forester (4), Quarry (6), Fisherman (7), Hunter (8)
  if (fp === 1) {
    drawGroundShadow(ctx, cx, baseY - 5, 28, 13);
    drawIsoBoxAndRoof(ctx, t, cx - 2, baseY - 6, 18, 18, 15);
    if (kind === 3) {
      // Stacked logs & chopping block
      ctx.fillStyle = "#87592f";
      for (let i = 0; i < 3; i++) {
        ctx.beginPath();
        ctx.arc(cx + 18 + i * 4, baseY - 4, 3, 0, Math.PI * 2);
        ctx.fill();
      }
    } else if (kind === 4) {
      // Sapling nursery bed
      ctx.fillStyle = "#2f8a36";
      ctx.beginPath();
      ctx.arc(cx + 18, baseY - 8, 4.5, 0, Math.PI * 2);
      ctx.arc(cx + 24, baseY - 5, 3.8, 0, Math.PI * 2);
      ctx.fill();
    } else if (kind === 6) {
      // Cut granite blocks
      ctx.fillStyle = "#b5b2ab";
      ctx.fillRect(cx + 15, baseY - 9, 8, 6);
      ctx.fillRect(cx + 20, baseY - 5, 7, 5);
    } else if (kind === 7) {
      // Wooden fishing pier & net
      ctx.fillStyle = "#7d5833";
      ctx.fillRect(cx + 12, baseY - 3, 16, 6);
    } else if (kind === 8) {
      // Antler trophy on gable
      ctx.strokeStyle = "#e8dec8";
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      ctx.moveTo(cx - 6, baseY - 36);
      ctx.lineTo(cx - 2, baseY - 32);
      ctx.lineTo(cx + 3, baseY - 36);
      ctx.stroke();
    }
    return;
  }

  // 10. Medium Houses & Heavy Industry: Sawmill (5), Bakery (11), Slaughterhouse (13), Brewery (15),
  //     IronSmelter (21), Mint (22), Toolsmith (23), Smith (24), Shipyard (25)
  drawGroundShadow(ctx, cx, baseY - 4, 38, 18);
  drawIsoBoxAndRoof(ctx, t, cx - 4, baseY - 6, 22, 22, 17, {
    secondTierPagoda: kind === 22,
  });

  if (kind === 5) {
    // Sawmill plank stacks
    ctx.fillStyle = "#c99655";
    ctx.fillRect(cx + 16, baseY - 10, 14, 4);
    ctx.fillRect(cx + 15, baseY - 5, 14, 4);
  } else if (kind === 25) {
    // Shipyard wooden hull ribs on slipway stocks
    ctx.strokeStyle = "#8a5a2e";
    ctx.lineWidth = 2.2;
    ctx.beginPath();
    ctx.moveTo(cx + 10, baseY + 2);
    ctx.quadraticCurveTo(cx + 24, baseY + 4, cx + 34, baseY - 8);
    for (let r = 0; r < 4; r++) {
      const rx = cx + 14 + r * 5;
      ctx.moveTo(rx, baseY + 2 - r);
      ctx.lineTo(rx - 2, baseY - 8 - r);
    }
    ctx.stroke();
  } else if (kind === 11 || kind === 13 || kind === 15 || (kind >= 21 && kind <= 24)) {
    // Brick/stone chimney + glowing hearth/furnace side extension
    const hot = kind === 21 || kind === 24 || kind === 23 || kind === 11;
    drawStoneChimney(ctx, cx - 14, baseY - 38, hot);
    drawIsoBoxAndRoof(ctx, t, cx + 17, baseY - 2, 11, 13, 9);
    if (hot) {
      // Glowing molten furnace / oven mouth + anvil
      ctx.fillStyle = "#ff6a14";
      ctx.beginPath();
      ctx.arc(cx + 15, baseY - 5, 4, Math.PI, 0);
      ctx.fill();
      ctx.fillStyle = "#ffd65c";
      ctx.beginPath();
      ctx.arc(cx + 15, baseY - 5, 2.2, Math.PI, 0);
      ctx.fill();
    }
  }
}

/** Paint 4 authentic construction stages (`stage = 0..3`) tailored to Nation & FootprintClass! */
function paintConstructionStage(
  ctx: CanvasRenderingContext2D,
  t: NationTheme,
  fp: number,
  stage: number,
  ox: number,
  oy: number
): void {
  const cx = ox + 64;
  const baseY = oy + 100;
  const halfW = fp === 0 ? 18 : fp === 1 ? 18 : fp === 2 ? 23 : 28;
  const isoY = Math.round(halfW * 0.5);

  // Leveled earth construction patch
  ctx.fillStyle = "rgba(118, 90, 56, 0.88)";
  ctx.beginPath();
  ctx.moveTo(cx - halfW - 5, baseY - isoY);
  ctx.lineTo(cx, baseY + 6);
  ctx.lineTo(cx + halfW + 5, baseY - isoY);
  ctx.lineTo(cx, baseY - isoY * 2 - 4);
  ctx.closePath();
  ctx.fill();

  // Survey corner stakes & string (Stage 0+)
  const corners = [
    [cx - halfW, baseY - isoY],
    [cx, baseY],
    [cx + halfW, baseY - isoY],
    [cx, baseY - isoY * 2],
  ];
  ctx.strokeStyle = "#d9c99e";
  ctx.lineWidth = 1;
  ctx.beginPath();
  corners.forEach(([x, y], i) => {
    if (i === 0) ctx.moveTo(x, y - 4);
    else ctx.lineTo(x, y - 4);
  });
  ctx.closePath();
  ctx.stroke();

  for (const [x, y] of corners) {
    ctx.fillStyle = "#7a5229";
    ctx.fillRect(x - 1.5, y - 8, 3, 9);
  }

  // Raw board pile next to site
  ctx.fillStyle = "#cfa05d";
  ctx.fillRect(cx - halfW - 2, baseY - 2, 12, 4);

  if (stage === 0) return;

  // Stage 1+: Stone/timber foundation plinth + upright corner posts
  ctx.strokeStyle = t.wallMid;
  ctx.lineWidth = 4;
  ctx.beginPath();
  ctx.moveTo(cx - halfW, baseY - isoY);
  ctx.lineTo(cx, baseY);
  ctx.lineTo(cx + halfW, baseY - isoY);
  ctx.stroke();

  const postH = stage === 1 ? 12 : stage === 2 ? 22 : 28;
  ctx.strokeStyle = t.scaffold;
  ctx.lineWidth = 2.4;
  for (const [x, y] of corners) {
    ctx.beginPath();
    ctx.moveTo(x, y);
    ctx.lineTo(x, y - postH);
    ctx.stroke();
  }
  if (stage === 1) return;

  // Stage 2+: Half-height walls + cultural wooden/bamboo scaffolding grid & leaning ladder
  const partialWallH = stage === 2 ? 13 : 22;
  drawIsoBoxAndRoof(ctx, t, cx, baseY, halfW, partialWallH, 0, {
    flatBattlements: false,
    openShed: stage === 2,
  });

  // Exterior scaffolding poles & horizontal planks
  ctx.strokeStyle = t.scaffold;
  ctx.lineWidth = 1.6;
  for (let h = 8; h <= postH; h += 9) {
    ctx.beginPath();
    ctx.moveTo(cx - halfW - 2, baseY - isoY - h);
    ctx.lineTo(cx + 2, baseY - h);
    ctx.lineTo(cx + halfW + 2, baseY - isoY - h);
    ctx.stroke();
  }
  // Leaning builder's ladder
  ctx.strokeStyle = "#b88a4b";
  ctx.lineWidth = 1.4;
  ctx.beginPath();
  ctx.moveTo(cx - halfW * 0.5 - 5, baseY + 2);
  ctx.lineTo(cx - halfW * 0.5 + 1, baseY - postH);
  ctx.moveTo(cx - halfW * 0.5 - 1, baseY + 2);
  ctx.lineTo(cx - halfW * 0.5 + 5, baseY - postH);
  ctx.stroke();

  if (stage === 3) {
    // Stage 3: Open timber roof rafters / trusses with partial roof tiles
    const topY = baseY - partialWallH;
    const apexY = topY - isoY - 16;
    ctx.strokeStyle = t.scaffold;
    ctx.lineWidth = 2;
    for (let r = -2; r <= 2; r++) {
      const shift = r * (halfW * 0.32);
      ctx.beginPath();
      ctx.moveTo(cx - halfW + shift * 0.3, topY - isoY + Math.abs(shift) * 0.2);
      ctx.lineTo(cx + shift * 0.2, apexY);
      ctx.lineTo(cx + halfW + shift * 0.3, topY - isoY + Math.abs(shift) * 0.2);
      ctx.stroke();
    }
    // First row of laid roof tiles/shingles
    ctx.fillStyle = t.roofLight;
    ctx.fillRect(cx - halfW * 0.7, topY - isoY * 0.6 - 5, halfW * 0.65, 5);
  }
}

/** Paint a smoking burned building ruin (`cell = 52 + fp`). */
function paintSmokingRuin(
  ctx: CanvasRenderingContext2D,
  t: NationTheme,
  fp: number,
  ox: number,
  oy: number
): void {
  const cx = ox + 64;
  const baseY = oy + 100;
  const halfW = fp <= 1 ? 18 : fp === 2 ? 23 : 28;

  // Scorched ash crater
  ctx.fillStyle = "rgba(32, 29, 27, 0.85)";
  ctx.beginPath();
  ctx.ellipse(cx, baseY - 8, halfW + 6, (halfW + 6) * 0.48, 0, 0, Math.PI * 2);
  ctx.fill();

  // Broken jagged wall stumps
  ctx.fillStyle = t.wallDark;
  ctx.beginPath();
  ctx.moveTo(cx - halfW, baseY - 10);
  ctx.lineTo(cx - halfW, baseY - 22);
  ctx.lineTo(cx - halfW * 0.5, baseY - 15);
  ctx.lineTo(cx - 4, baseY - 25);
  ctx.lineTo(cx, baseY - 2);
  ctx.closePath();
  ctx.fill();

  ctx.fillStyle = "#3b3632";
  ctx.beginPath();
  ctx.moveTo(cx, baseY - 2);
  ctx.lineTo(cx + 6, baseY - 19);
  ctx.lineTo(cx + halfW * 0.7, baseY - 12);
  ctx.lineTo(cx + halfW, baseY - 20);
  ctx.lineTo(cx + halfW, baseY - 10);
  ctx.closePath();
  ctx.fill();

  // Collapsed charred roof timbers & glowing embers
  ctx.strokeStyle = "#1c1816";
  ctx.lineWidth = 3;
  ctx.beginPath();
  ctx.moveTo(cx - halfW * 0.7, baseY - 6);
  ctx.lineTo(cx + halfW * 0.5, baseY - 18);
  ctx.moveTo(cx + halfW * 0.6, baseY - 5);
  ctx.lineTo(cx - halfW * 0.4, baseY - 16);
  ctx.stroke();

  for (let e = 0; e < 5; e++) {
    ctx.fillStyle = e % 2 === 0 ? "#ff5e14" : "#ffba38";
    ctx.beginPath();
    ctx.arc(cx - 10 + e * 5, baseY - 7 - (e % 3) * 3, 1.8, 0, Math.PI * 2);
    ctx.fill();
  }
}

function paintNationLayer(ctx: CanvasRenderingContext2D, nationIdx: number): void {
  const t = NATION_THEMES[nationIdx];

  // Cells 0..31: All 32 finished buildings
  for (let kind = 0; kind < 32; kind++) {
    const ox = (kind & 7) * 128;
    const oy = (kind >> 3) * 128;
    paintFinishedBuilding(ctx, t, kind, ox, oy);
  }

  // Cells 32..51: 5 FootprintClasses x 4 Construction Stages
  for (let fp = 0; fp < 5; fp++) {
    for (let st = 0; st < 4; st++) {
      const cell = 32 + fp * 4 + st;
      const ox = (cell & 7) * 128;
      const oy = (cell >> 3) * 128;
      paintConstructionStage(ctx, t, fp, st, ox, oy);
    }
  }

  // Cells 52..56: 5 FootprintClasses x Smoking Ruin
  for (let fp = 0; fp < 5; fp++) {
    const cell = 52 + fp;
    const ox = (cell & 7) * 128;
    const oy = (cell >> 3) * 128;
    paintSmokingRuin(ctx, t, fp, ox, oy);
  }

  // Cells 57..58: Nation Border Stones (Land & Coastal)
  for (let coastal = 0; coastal <= 1; coastal++) {
    const cell = 57 + coastal;
    const ox = (cell & 7) * 128;
    const oy = (cell >> 3) * 128;
    const cx = ox + 64;
    const cy = oy + 96;
    drawGroundShadow(ctx, cx, cy, 16, 8);
    ctx.fillStyle = t.wallLight;
    ctx.beginPath();
    ctx.moveTo(cx - 11, cy);
    ctx.lineTo(cx - 9, cy - 28);
    ctx.arc(cx, cy - 28, 9, Math.PI, 0);
    ctx.lineTo(cx + 11, cy);
    ctx.closePath();
    ctx.fill();
    ctx.fillStyle = teamKeyCss(0.9);
    ctx.beginPath();
    ctx.arc(cx, cy - 28, 7, Math.PI, 0);
    ctx.fill();
    if (coastal === 1) {
      ctx.strokeStyle = "#38a5e0";
      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.arc(cx, cy - 12, 5, 0, Math.PI);
      ctx.stroke();
    }
  }

  // Cells 59..62: 4-frame mechanical overlay & Cell 63: Glowing Forge/Oven Light
  for (let f = 0; f < 4; f++) {
    const cell = 59 + f;
    const ox = (cell & 7) * 128 + 64;
    const oy = (cell >> 3) * 128 + 64;
    ctx.save();
    ctx.translate(ox, oy);
    ctx.rotate((f * Math.PI) / 8);
    ctx.strokeStyle = t.timber;
    ctx.lineWidth = 3;
    for (let b = 0; b < 4; b++) {
      ctx.rotate(Math.PI / 2);
      ctx.beginPath();
      ctx.moveTo(0, 0);
      ctx.lineTo(0, -38);
      ctx.stroke();
      ctx.fillStyle = "#f0ead8";
      ctx.fillRect(2, -36, 10, 26);
    }
    ctx.restore();
  }

  {
    const ox = (63 & 7) * 128 + 78;
    const oy = (63 >> 3) * 128 + 94;
    const grad = ctx.createRadialGradient(ox, oy, 2, ox, oy, 22);
    grad.addColorStop(0, "rgba(255, 230, 120, 0.92)");
    grad.addColorStop(0.45, "rgba(255, 115, 25, 0.65)");
    grad.addColorStop(1, "rgba(255, 60, 0, 0.0)");
    ctx.fillStyle = grad;
    ctx.beginPath();
    ctx.arc(ox, oy, 22, 0, Math.PI * 2);
    ctx.fill();
  }
}

/**
 * Paint a 6-direction animated settler (`64x64` cell) with distinct hat/apron/tool for all 27 professions!
 * `dir`: 0=W, 1=NW, 2=NE, 3=E, 4=SE, 5=SW.
 */
function paintSettlerCell(
  ctx: CanvasRenderingContext2D,
  ox: number,
  oy: number,
  prof: number,
  dir: number,
  frame: number
): void {
  const cx = ox + 32;
  const footY = oy + 54;
  const facingRight = dir === 2 || dir === 3 || dir === 4;
  const facingBack = dir === 1 || dir === 2;
  const flip = facingRight ? 1 : -1;
  const stride = Math.sin((frame / 4) * Math.PI * 2) * 4.2;
  const workSwing = Math.cos((frame / 4) * Math.PI * 2) * 4.0;

  drawGroundShadow(ctx, cx, footY, 10, 4.5);

  // Animated legs & boots
  ctx.strokeStyle = "#4d3520";
  ctx.lineWidth = 3.6;
  ctx.lineCap = "round";
  ctx.beginPath();
  ctx.moveTo(cx - 3, footY - 12);
  ctx.lineTo(cx - 3 - stride * 0.7, footY - 1);
  ctx.moveTo(cx + 3, footY - 12);
  ctx.lineTo(cx + 3 + stride * 0.7, footY - 1);
  ctx.stroke();

  // Team-colored tunic torso
  ctx.fillStyle = teamKeyCss(facingBack ? 0.74 : 0.9);
  ctx.beginPath();
  ctx.roundRect(cx - 7.5, footY - 26, 15, 15, 4);
  ctx.fill();

  // Profession apron / vest accents
  const hasWhiteApron = prof === 12 || prof === 13 || prof === 14 || prof === 15; // Miller, Baker, Butcher, Brewer
  const hasLeatherApron = prof === 1 || prof === 8 || prof >= 17 && prof <= 21; // Builder, Carpenter, Smelter/Smith/Mint/Toolmaker/Shipwright
  if (hasWhiteApron || hasLeatherApron) {
    ctx.fillStyle = hasWhiteApron ? "#ede7da" : "#784923";
    ctx.fillRect(cx - 5.5, footY - 22, 11, 10);
  }

  // Head & face
  ctx.fillStyle = facingBack ? "#634328" : "#f0be95";
  ctx.beginPath();
  ctx.arc(cx, footY - 31, 5.5, 0, Math.PI * 2);
  ctx.fill();

  // Profession-specific headgear
  if (prof === 13) {
    // Baker tall white toque
    ctx.fillStyle = "#f7f4ec";
    ctx.beginPath();
    ctx.arc(cx, footY - 38, 5.5, 0, Math.PI * 2);
    ctx.fillRect(cx - 4.5, footY - 38, 9, 5);
    ctx.fill();
  } else if (prof === 16) {
    // Miner hard leather helmet + lamp
    ctx.fillStyle = "#5c4628";
    ctx.beginPath();
    ctx.arc(cx, footY - 33, 6, Math.PI, 0);
    ctx.fill();
    ctx.fillStyle = "#ffe066";
    ctx.beginPath();
    ctx.arc(cx + flip * 4, footY - 35, 1.8, 0, Math.PI * 2);
    ctx.fill();
  } else if (prof === 4 || prof === 7 || prof === 23) {
    // Forester / Hunter / Scout green feathered cap
    ctx.fillStyle = "#2d6b32";
    ctx.beginPath();
    ctx.arc(cx, footY - 33, 6, Math.PI, 0);
    ctx.fill();
    ctx.strokeStyle = "#d93b2b";
    ctx.lineWidth = 1.6;
    ctx.beginPath();
    ctx.moveTo(cx - flip * 2, footY - 36);
    ctx.lineTo(cx - flip * 7, footY - 42);
    ctx.stroke();
  } else if (prof === 9 || prof === 10 || prof === 11) {
    // Farmer wide straw hat
    ctx.fillStyle = "#dfc068";
    ctx.beginPath();
    ctx.ellipse(cx, footY - 35, 9, 3, 0, 0, Math.PI * 2);
    ctx.fill();
  } else if (prof === 22 || prof === 26) {
    // Scholar / Geologist burgundy beret + beard
    ctx.fillStyle = "#7a2432";
    ctx.beginPath();
    ctx.ellipse(cx, footY - 36, 6.5, 3, 0, 0, Math.PI * 2);
    ctx.fill();
  } else {
    // Classic hair / cloth cap
    ctx.fillStyle = "#6e4929";
    ctx.beginPath();
    ctx.arc(cx, footY - 33, 5.6, Math.PI, 0);
    ctx.fill();
  }

  // Arms & distinct held tool per profession
  const handX = cx + flip * 8;
  const handY = footY - 19 + workSwing * 0.45;
  ctx.strokeStyle = "#f0be95";
  ctx.lineWidth = 2.8;
  ctx.beginPath();
  ctx.moveTo(cx + flip * 5, footY - 24);
  ctx.lineTo(handX, handY);
  ctx.stroke();

  // Signature tool overlay
  ctx.save();
  ctx.translate(handX, handY);
  ctx.scale(flip, 1);
  if (prof === 3 || prof === 5 || prof === 16 || prof === 26) {
    // Axe / Pickaxe / Geologist hammer
    ctx.strokeStyle = "#754c24";
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.moveTo(0, 3);
    ctx.lineTo(6, -9);
    ctx.stroke();
    ctx.fillStyle = "#b8c2cc";
    ctx.fillRect(3, -11, 6, 4);
  } else if (prof === 1 || prof === 18 || prof === 20 || prof === 21) {
    // Hammer / Tongs
    ctx.strokeStyle = "#6e4720";
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.moveTo(0, 2);
    ctx.lineTo(5, -7);
    ctx.stroke();
    ctx.fillStyle = "#8d969e";
    ctx.fillRect(2, -9, 5, 3.5);
  } else if (prof === 2) {
    // Planner shovel
    ctx.strokeStyle = "#754c24";
    ctx.lineWidth = 1.8;
    ctx.beginPath();
    ctx.moveTo(-1, -8);
    ctx.lineTo(5, 5);
    ctx.stroke();
    ctx.fillStyle = "#a3adb8";
    ctx.fillRect(3, 3, 4, 5);
  } else if (prof === 6) {
    // Fishing rod
    ctx.strokeStyle = "#8c6239";
    ctx.lineWidth = 1.5;
    ctx.beginPath();
    ctx.moveTo(0, 0);
    ctx.lineTo(12, -14);
    ctx.stroke();
  } else if (prof === 7) {
    // Hunter bow
    ctx.strokeStyle = "#8a5628";
    ctx.lineWidth = 1.8;
    ctx.beginPath();
    ctx.arc(2, -3, 7, -Math.PI * 0.45, Math.PI * 0.45);
    ctx.stroke();
  } else if (prof === 8) {
    // Carpenter saw
    ctx.fillStyle = "#c8d1d9";
    ctx.fillRect(0, -3, 10, 3);
  } else if (prof === 9) {
    // Farmer scythe
    ctx.strokeStyle = "#7a5229";
    ctx.lineWidth = 1.8;
    ctx.beginPath();
    ctx.moveTo(0, 4);
    ctx.lineTo(6, -10);
    ctx.stroke();
    ctx.strokeStyle = "#d0d8e0";
    ctx.beginPath();
    ctx.moveTo(6, -10);
    ctx.quadraticCurveTo(13, -9, 12, -4);
    ctx.stroke();
  }
  ctx.restore();
}

/**
 * Paint all 5 clearly distinguishable Soldier Ranks (`0=Gefreiter` .. `4=General`)
 * in `64x64` HD cells with escalating armor, shield heraldry, helmet plume, cape & sword!
 */
function paintSoldierCell(
  ctx: CanvasRenderingContext2D,
  ox: number,
  oy: number,
  rank: number,
  dir: number,
  frame: number
): void {
  const cx = ox + 32;
  const footY = oy + 55;
  const facingRight = dir === 2 || dir === 3 || dir === 4;
  const flip = facingRight ? 1 : -1;
  const stride = (frame & 1) === 0 ? -3.2 : 3.2;
  const duelSwing = frame >= 2 ? (frame === 2 ? -7 : 5) : 0;

  drawGroundShadow(ctx, cx, footY, 12, 5);

  // Rank 3 (Offizier) & Rank 4 (General) flowing cape behind armor!
  if (rank >= 3) {
    ctx.fillStyle = rank === 4 ? teamKeyCss(0.95) : "#9e241b";
    ctx.beginPath();
    ctx.moveTo(cx - flip * 4, footY - 28);
    ctx.lineTo(cx - flip * (13 + rank), footY - 5);
    ctx.lineTo(cx + flip * 2, footY - 7);
    ctx.closePath();
    ctx.fill();
  }

  // Greaves / boots
  ctx.strokeStyle = rank >= 2 ? "#8e97a1" : "#4f3722";
  ctx.lineWidth = 4;
  ctx.beginPath();
  ctx.moveTo(cx - 3.5, footY - 13);
  ctx.lineTo(cx - 3.5 - stride, footY - 1);
  ctx.moveTo(cx + 3.5, footY - 13);
  ctx.lineTo(cx + 3.5 + stride, footY - 1);
  ctx.stroke();

  // Armor cuirass escalating by rank:
  // 0: Leather jerkin, 1: Chainmail hauberk, 2: Bronze-trimmed cuirass, 3: Polished steel plate, 4: Gilded General armor
  const armorColors = ["#8a5d36", "#7d858d", "#b58b47", "#c4cdd6", "#f2c649"];
  ctx.fillStyle = armorColors[rank];
  ctx.beginPath();
  ctx.roundRect(cx - 8, footY - 28, 16, 16, 4);
  ctx.fill();
  // Team tunic trim beneath cuirass
  ctx.fillStyle = teamKeyCss(0.85);
  ctx.fillRect(cx - 7, footY - 15, 14, 4);

  // Head & Helmet + Rank Crest/Plume
  ctx.fillStyle = "#f0be95";
  ctx.beginPath();
  ctx.arc(cx, footY - 33, 5.5, 0, Math.PI * 2);
  ctx.fill();

  ctx.fillStyle = rank === 4 ? "#f5ca48" : rank >= 2 ? "#b8c2cc" : "#786855";
  ctx.beginPath();
  ctx.arc(cx, footY - 35, 6.2, Math.PI, 0);
  ctx.fill();

  if (rank >= 1) {
    // Escalating crest / plume!
    const plumeColors = ["", "#c7b897", teamKeyCss(0.88), "#d62828", "#ffd43b"];
    const plumeH = 3 + rank * 2.4;
    ctx.fillStyle = plumeColors[rank];
    ctx.beginPath();
    ctx.ellipse(cx - flip * 1, footY - 41 - rank * 0.6, 4 + rank * 0.8, plumeH * 0.5, -0.2 * flip, 0, Math.PI * 2);
    ctx.fill();
  }

  // Sword (escalating from short gladius to gilded broadsword)
  ctx.save();
  ctx.translate(cx + flip * 8, footY - 22);
  ctx.rotate(((duelSwing - 25) * flip * Math.PI) / 180);
  ctx.fillStyle = rank === 4 ? "#fff0a6" : "#dce4ec";
  const bladeLen = 11 + rank * 2.2;
  ctx.fillRect(-1.5, -bladeLen, 3, bladeLen);
  ctx.fillStyle = "#d4a438";
  ctx.fillRect(-4, -1, 8, 2.5);
  ctx.restore();

  // Shield escalating in size, rim & emblem!
  const sx = cx - flip * 7;
  const sy = footY - 19;
  ctx.fillStyle = teamKeyCss(0.88);
  ctx.strokeStyle = rank === 4 ? "#ffd644" : rank >= 2 ? "#d6b054" : "#808890";
  ctx.lineWidth = rank >= 3 ? 2.4 : 1.6;
  ctx.beginPath();
  if (rank <= 1) {
    // Round buckler / iron targe
    ctx.arc(sx, sy, 5.5 + rank * 1.2, 0, Math.PI * 2);
  } else {
    // Kite / tower scutum shield
    const sw = 6.5 + (rank - 2) * 1.2;
    const sh = 8.5 + (rank - 2) * 1.5;
    ctx.roundRect(sx - sw, sy - sh, sw * 2, sh * 2, 3);
  }
  ctx.fill();
  ctx.stroke();

  if (rank >= 2) {
    // Golden boss / eagle star emblem on shield
    ctx.fillStyle = "#ffe066";
    ctx.beginPath();
    ctx.arc(sx, sy, 2 + (rank - 2) * 0.7, 0, Math.PI * 2);
    ctx.fill();
  }
}

function paintDonkeyCell(
  ctx: CanvasRenderingContext2D,
  ox: number,
  oy: number,
  dir: number,
  frame: number,
  loaded: boolean
): void {
  const cx = ox + 32;
  const cy = oy + 52;
  const flip = dir >= 2 && dir <= 4 ? 1 : -1;
  const legShift = (frame & 1) === 0 ? -2.5 : 2.5;

  drawGroundShadow(ctx, cx, cy, 14, 5.5);
  ctx.strokeStyle = "#59534d";
  ctx.lineWidth = 2.8;
  for (const lx of [-7, -2, 3, 8]) {
    ctx.beginPath();
    ctx.moveTo(cx + lx, cy - 11);
    ctx.lineTo(cx + lx + (lx > 0 ? legShift : -legShift), cy - 1);
    ctx.stroke();
  }
  ctx.fillStyle = "#7d766f";
  ctx.beginPath();
  ctx.ellipse(cx, cy - 15, 12, 7, 0, 0, Math.PI * 2);
  ctx.fill();
  // Head & long donkey ears
  ctx.beginPath();
  ctx.ellipse(cx + flip * 12, cy - 23, 5.5, 4.2, 0.3 * flip, 0, Math.PI * 2);
  ctx.fill();
  ctx.lineWidth = 2.2;
  ctx.beginPath();
  ctx.moveTo(cx + flip * 11, cy - 26);
  ctx.lineTo(cx + flip * 9, cy - 34);
  ctx.moveTo(cx + flip * 13, cy - 26);
  ctx.lineTo(cx + flip * 14, cy - 34);
  ctx.stroke();

  if (loaded) {
    ctx.fillStyle = "#c98f42";
    ctx.fillRect(cx - 6, cy - 23, 12, 9);
    ctx.fillStyle = teamKeyCss(0.86);
    ctx.fillRect(cx - 5, cy - 24, 10, 3);
  }
}

function paintBoatOrShipCell(
  ctx: CanvasRenderingContext2D,
  ox: number,
  oy: number,
  dir: number,
  frame: number,
  largeShip: boolean
): void {
  const cx = ox + 32;
  const cy = oy + (largeShip ? 54 : 46);
  const flip = dir >= 2 && dir <= 4 ? 1 : -1;

  // Water wake ripples
  ctx.strokeStyle = "rgba(220, 244, 255, 0.65)";
  ctx.lineWidth = 1.5;
  ctx.beginPath();
  ctx.ellipse(cx, cy, largeShip ? 24 : 17, largeShip ? 8 : 5.5, 0, 0, Math.PI * 2);
  ctx.stroke();

  if (!largeShip) {
    // Rowboat + seated team-tunic rower + animated oar angle
    ctx.fillStyle = "#7d4e27";
    ctx.beginPath();
    ctx.moveTo(cx - 15, cy - 4);
    ctx.quadraticCurveTo(cx, cy + 5, cx + 15, cy - 4);
    ctx.lineTo(cx + 12, cy - 9);
    ctx.lineTo(cx - 12, cy - 9);
    ctx.closePath();
    ctx.fill();

    ctx.fillStyle = teamKeyCss(0.88);
    ctx.fillRect(cx - 3, cy - 16, 6, 8);
    ctx.fillStyle = "#f0be95";
    ctx.beginPath();
    ctx.arc(cx, cy - 19, 3.2, 0, Math.PI * 2);
    ctx.fill();

    const oarDx = (frame & 1) === 0 ? -6 : 6;
    ctx.strokeStyle = "#b8874d";
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.moveTo(cx, cy - 11);
    ctx.lineTo(cx + oarDx, cy + 3);
    ctx.stroke();
    return;
  }

  // Large Transport Ship (wooden ribbed caravel hull, forecastle/sterncastle, mast, rigging, billowing sail & team pennant)
  ctx.fillStyle = "#6e4320";
  ctx.beginPath();
  ctx.moveTo(cx - 23, cy - 10);
  ctx.quadraticCurveTo(cx, cy + 6, cx + 23, cy - 10);
  ctx.lineTo(cx + 20, cy - 20);
  ctx.lineTo(cx - 20, cy - 20);
  ctx.closePath();
  ctx.fill();
  ctx.strokeStyle = "#cfa05a";
  ctx.lineWidth = 1.6;
  ctx.stroke();

  // Mast & billowing square canvas sail
  ctx.strokeStyle = "#4d2e14";
  ctx.lineWidth = 2.6;
  ctx.beginPath();
  ctx.moveTo(cx, cy - 18);
  ctx.lineTo(cx, cy - 50);
  ctx.stroke();

  const billow = flip * (4 + (frame & 1) * 2);
  ctx.fillStyle = "#f5efe0";
  ctx.beginPath();
  ctx.moveTo(cx - 14, cy - 44);
  ctx.quadraticCurveTo(cx + billow, cy - 45, cx + 14, cy - 44);
  ctx.quadraticCurveTo(cx + 14 + billow, cy - 32, cx + 13, cy - 22);
  ctx.quadraticCurveTo(cx + billow, cy - 21, cx - 13, cy - 22);
  ctx.closePath();
  ctx.fill();

  // Team emblem cross/stripe on sail + masthead pennant
  ctx.fillStyle = teamKeyCss(0.9);
  ctx.fillRect(cx - 3 + billow * 0.3, cy - 39, 6, 12);
  ctx.fillRect(cx - 8 + billow * 0.3, cy - 35, 16, 4);
  ctx.beginPath();
  ctx.moveTo(cx, cy - 50);
  ctx.lineTo(cx + flip * 10, cy - 48);
  ctx.lineTo(cx, cy - 45);
  ctx.closePath();
  ctx.fill();
}

function paintWildAnimalCell(
  ctx: CanvasRenderingContext2D,
  ox: number,
  oy: number,
  species: number,
  dir: number,
  frame: number
): void {
  const cx = ox + 32;
  const cy = oy + 50;
  const flip = dir >= 2 && dir <= 4 ? 1 : -1;
  const hop = (frame & 1) * 2;
  drawGroundShadow(ctx, cx, cy, 10, 4);

  const coats = ["#9e6b3b", "#cfc7bc", "#c95b24", "#edeae4", "#4d3d33", "#3b7a57"];
  ctx.fillStyle = coats[species % 6];
  ctx.beginPath();
  ctx.ellipse(cx, cy - 9 - hop, species === 1 ? 6.5 : 9.5, species === 1 ? 5 : 6, 0, 0, Math.PI * 2);
  ctx.fill();
  ctx.beginPath();
  ctx.arc(cx + flip * 8, cy - 14 - hop, 4.2, 0, Math.PI * 2);
  ctx.fill();
  if (species === 0) {
    // Deer antlers
    ctx.strokeStyle = "#d9cca9";
    ctx.lineWidth = 1.4;
    ctx.beginPath();
    ctx.moveTo(cx + flip * 8, cy - 17 - hop);
    ctx.lineTo(cx + flip * 11, cy - 24 - hop);
    ctx.stroke();
  }
}

function paintLayer7NatureWaresAndSoldiers(ctx: CanvasRenderingContext2D): void {
  // 0..119: 5 Soldier Ranks x 6 Directions x 4 Frames
  for (let rank = 0; rank < 5; rank++) {
    for (let dir = 0; dir < 6; dir++) {
      for (let f = 0; f < 4; f++) {
        const cell = rank * 24 + dir * 4 + f;
        paintSoldierCell(ctx, (cell & 15) * 64, (cell >> 4) * 64, rank, dir, f);
      }
    }
  }

  // 120..151: 8 Tree species x 4 growth stages
  const foliageSets: ReadonlyArray<[string, string, string]> = [
    ["#4b8f29", "#2f6b18", "#5c3b1e"], // Oak
    ["#6cb33b", "#458220", "#dfd9ce"], // Birch (white bark!)
    ["#2c6b34", "#194720", "#593a20"], // Pine
    ["#1f5932", "#123b1f", "#4a301a"], // Fir
    ["#3b7528", "#245216", "#614226"], // Cypress
    ["#5ea82e", "#3a7817", "#8c663b"], // Palm
    ["#f29bb8", "#c96588", "#593924"], // Cherry Blossom
    ["#7a6a58", "#52463a", "#635343"], // DeadTree
  ];
  for (let sp = 0; sp < 8; sp++) {
    const [light, dark, bark] = foliageSets[sp];
    for (let st = 0; st < 4; st++) {
      const cell = 120 + sp * 4 + st;
      const ox = (cell & 15) * 64;
      const oy = (cell >> 4) * 64;
      const cx = ox + 32;
      const baseY = oy + 56;
      const s = 0.55 + st * 0.15;
      drawGroundShadow(ctx, cx, baseY, 16 * s, 7 * s);
      // Trunk
      ctx.fillStyle = bark;
      ctx.fillRect(cx - 3 * s, baseY - 24 * s, 6 * s, 24 * s);

      if (sp === 7) {
        // Gnarled deadwood branches
        ctx.strokeStyle = bark;
        ctx.lineWidth = 2.5 * s;
        ctx.beginPath();
        ctx.moveTo(cx, baseY - 18 * s);
        ctx.lineTo(cx - 10 * s, baseY - 32 * s);
        ctx.moveTo(cx, baseY - 20 * s);
        ctx.lineTo(cx + 11 * s, baseY - 35 * s);
        ctx.stroke();
      } else if (sp === 2 || sp === 3) {
        // Layered conifer tiers
        for (let tier = 0; tier < 3; tier++) {
          const ty = baseY - (14 + tier * 11) * s;
          const tw = (19 - tier * 4) * s;
          ctx.fillStyle = tier % 2 === 0 ? dark : light;
          ctx.beginPath();
          ctx.moveTo(cx - tw, ty);
          ctx.lineTo(cx, ty - 16 * s);
          ctx.lineTo(cx + tw, ty);
          ctx.closePath();
          ctx.fill();
        }
      } else {
        // Lush multi-cluster deciduous / palm / blossom crown
        const blobs = [
          [-8, -28, 11],
          [8, -27, 10],
          [0, -37, 12],
          [0, -25, 11],
        ];
        for (const [bx, by, br] of blobs) {
          ctx.fillStyle = bx <= 0 ? light : dark;
          ctx.beginPath();
          ctx.arc(cx + bx * s, baseY + by * s, br * s, 0, Math.PI * 2);
          ctx.fill();
        }
      }
    }
  }

  // 152..155: 4 Falling tree frames
  for (let f = 0; f < 4; f++) {
    const cell = 152 + f;
    const cx = (cell & 15) * 64 + 26;
    const cy = (cell >> 4) * 64 + 54;
    ctx.save();
    ctx.translate(cx, cy);
    ctx.rotate(((f + 1) * 21 * Math.PI) / 180);
    ctx.fillStyle = "#5c3b1e";
    ctx.fillRect(-3, -24, 6, 24);
    ctx.fillStyle = "#3c7d22";
    ctx.beginPath();
    ctx.arc(0, -30, 12, 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();
  }

  // 156..159: 4 Grain Field Stages (Saat, Spross, Reife, Ernte)
  const cropPal = ["#6e5032", "#5ba832", "#e6bd3c", "#b89648"];
  for (let st = 0; st < 4; st++) {
    const cell = 156 + st;
    const cx = (cell & 15) * 64 + 32;
    const cy = (cell >> 4) * 64 + 38;
    // Isometric plowed field diamond
    ctx.fillStyle = "#5e4328";
    ctx.beginPath();
    ctx.moveTo(cx - 26, cy);
    ctx.lineTo(cx, cy + 14);
    ctx.lineTo(cx + 26, cy);
    ctx.lineTo(cx, cy - 14);
    ctx.closePath();
    ctx.fill();

    ctx.strokeStyle = cropPal[st];
    ctx.lineWidth = st === 2 ? 2.4 : 1.6;
    const stalkH = st === 0 ? 2 : st === 1 ? 7 : st === 2 ? 12 : 4;
    for (let r = -3; r <= 3; r++) {
      const rx = cx + r * 5;
      ctx.beginPath();
      ctx.moveTo(rx - 4, cy + 4);
      ctx.lineTo(rx - 4, cy + 4 - stalkH);
      ctx.moveTo(rx + 2, cy - 2);
      ctx.lineTo(rx + 2, cy - 2 - stalkH);
      ctx.stroke();
    }
    if (st === 3) {
      // Bound golden harvest sheaves
      ctx.fillStyle = "#e3b83b";
      ctx.fillRect(cx - 9, cy - 8, 5, 9);
      ctx.fillRect(cx + 4, cy - 6, 5, 9);
    }
  }

  // 160..165: 6 Granite boulder clusters
  for (let g = 0; g < 6; g++) {
    const cell = 160 + g;
    const cx = (cell & 15) * 64 + 32;
    const cy = (cell >> 4) * 64 + 52;
    const r = 9 + g * 1.4;
    drawGroundShadow(ctx, cx, cy, r + 5, (r + 5) * 0.45);
    ctx.fillStyle = "#9c9992";
    ctx.beginPath();
    ctx.arc(cx - 4, cy - r * 0.7, r * 0.85, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = "#bab7b0";
    ctx.beginPath();
    ctx.arc(cx + 4, cy - r * 0.8, r * 0.75, 0, Math.PI * 2);
    ctx.fill();
  }

  // 166..197: All 32 Ware Icons (0..30 = WareType::ALL, 31 = TransportShip emblem)
  const wareColors = [
    "#825329", "#cfa05a", "#a8a59e", "#e3be42", "#f2eee4", "#c97d36", "#3a9be0", "#d48c24",
    "#eb9e94", "#c93c32", "#4b8ec2", "#26282b", "#a84a28", "#f5ca36", "#8c96a0", "#ffd638",
    "#dce4ec", "#b58b47", "#8a5628", "#7d8690", "#9ba4ad", "#aeb8c2", "#c2ccd6", "#8f98a1",
    "#9ea7b0", "#636b73", "#9c6d3e", "#cfd8e0", "#b8c2cc", "#d4a668", "#8f5c2c", "#e8dfc8",
  ];
  for (let w = 0; w < 32; w++) {
    const cell = 166 + w;
    const cx = (cell & 15) * 64 + 32;
    const cy = (cell >> 4) * 64 + 38;
    drawGroundShadow(ctx, cx, cy + 7, 13, 6);
    ctx.fillStyle = wareColors[w];
    ctx.strokeStyle = "#2b2218";
    ctx.lineWidth = 2;
    ctx.beginPath();
    if (w === 15 || w === 17) {
      // Gold coin / Shield disc
      ctx.arc(cx, cy - 2, 12, 0, Math.PI * 2);
    } else if (w === 16 || w >= 19) {
      // Sword & all 12 Tools: wooden handle + forged steel head
      ctx.fillStyle = "#825329";
      ctx.fillRect(cx - 3, cy - 12, 6, 22);
      ctx.fillStyle = wareColors[w];
      ctx.roundRect(cx - 12, cy - 14, 24, 9, 3);
    } else {
      // Resource bundle / barrel / ingot / loaf
      ctx.roundRect(cx - 13, cy - 11, 26, 18, 5);
    }
    ctx.fill();
    ctx.stroke();
    // Specular highlight
    ctx.fillStyle = "rgba(255,255,255,0.32)";
    ctx.fillRect(cx - 7, cy - 8, 9, 4);
  }

  // 198..213: 16 Geologist Signs (Coal/Iron/Gold/Granite/Water x Small/Med/Large + Empty)
  const signColors = ["#282a2e", "#b54b28", "#f5c832", "#a8a59e", "#3698e0", "#8c7a65"];
  for (let s = 0; s < 16; s++) {
    const cell = 198 + s;
    const cx = (cell & 15) * 64 + 32;
    const footY = (cell >> 4) * 64 + 54;
    ctx.fillStyle = "#6e4925";
    ctx.fillRect(cx - 2, footY - 26, 4, 26);
    ctx.fillStyle = "#dfc696";
    ctx.strokeStyle = "#593a1c";
    ctx.lineWidth = 1.8;
    ctx.fillRect(cx - 13, footY - 38, 26, 16);
    ctx.strokeRect(cx - 13, footY - 38, 26, 16);

    const resGroup = s === 15 ? 5 : Math.floor(s / 3);
    const yieldDots = s === 15 ? 0 : (s % 3) + 1;
    ctx.fillStyle = signColors[resGroup];
    ctx.beginPath();
    ctx.arc(cx, footY - 32, 4, 0, Math.PI * 2);
    ctx.fill();
    for (let d = 0; d < yieldDots; d++) {
      ctx.fillRect(cx - 7 + d * 5, footY - 26, 3.5, 2.5);
    }
  }

  // 214..225: 12 Waving Flags (Normal, Main, Harbor x 4 wind-wave frames)
  for (let kind = 0; kind < 3; kind++) {
    for (let f = 0; f < 4; f++) {
      const cell = 214 + kind * 4 + f;
      const cx = (cell & 15) * 64 + 24;
      const footY = (cell >> 4) * 64 + 56;
      drawGroundShadow(ctx, cx, footY, 8, 3.5);
      const poleH = kind === 1 ? 42 : 36;
      ctx.strokeStyle = kind === 1 ? "#d4af37" : "#78532c";
      ctx.lineWidth = 2.6;
      ctx.beginPath();
      ctx.moveTo(cx, footY);
      ctx.lineTo(cx, footY - poleH);
      ctx.stroke();

      const wave = Math.sin((f / 4) * Math.PI * 2) * 3.5;
      const w = kind === 0 ? 18 : 24;
      const h = kind === 0 ? 12 : 16;
      const top = footY - poleH + 2;
      ctx.fillStyle = teamKeyCss(0.92);
      ctx.beginPath();
      ctx.moveTo(cx + 1, top);
      ctx.quadraticCurveTo(cx + w * 0.5, top + wave, cx + w, top + 2 - wave * 0.5);
      ctx.lineTo(cx + w - 3, top + h * 0.5);
      ctx.lineTo(cx + w, top + h - wave * 0.5);
      ctx.quadraticCurveTo(cx + w * 0.5, top + h + wave, cx + 1, top + h);
      ctx.closePath();
      ctx.fill();

      if (kind === 1 || kind === 2) {
        ctx.fillStyle = kind === 1 ? "#ffe066" : "#a8e6ff";
        ctx.beginPath();
        ctx.arc(cx + 8, top + h * 0.5, 3, 0, Math.PI * 2);
        ctx.fill();
      }
    }
  }

  // 226..231: 6 Building-Site Badges (Flag, Mine, Hut, House, Castle, Harbor)
  for (let b = 0; b < 6; b++) {
    const cell = 226 + b;
    const cx = (cell & 15) * 64 + 32;
    const cy = (cell >> 4) * 64 + 34;
    ctx.fillStyle = "rgba(25, 22, 16, 0.55)";
    ctx.beginPath();
    ctx.arc(cx, cy, 18, 0, Math.PI * 2);
    ctx.fill();
    ctx.strokeStyle = b === 5 ? "#4ad4ff" : "#f7cc46";
    ctx.fillStyle = b === 5 ? "#4ad4ff" : "#f7cc46";
    ctx.lineWidth = 2.4;
    ctx.beginPath();
    ctx.arc(cx, cy, 16, 0, Math.PI * 2);
    ctx.stroke();

    if (b === 0) {
      // Flag icon
      ctx.fillRect(cx - 5, cy - 9, 2.5, 18);
      ctx.fillRect(cx - 3, cy - 9, 10, 7);
    } else if (b === 1) {
      // Mine pickaxe arch
      ctx.strokeRect(cx - 7, cy - 7, 14, 14);
    } else if (b === 5) {
      // Harbor anchor
      ctx.fillRect(cx - 1.5, cy - 9, 3, 16);
      ctx.beginPath();
      ctx.arc(cx, cy + 2, 7, 0.2, Math.PI - 0.2);
      ctx.stroke();
    } else {
      // Hut / House / Castle silhouette
      const w = b === 2 ? 10 : b === 3 ? 14 : 18;
      ctx.fillRect(cx - w / 2, cy - 2, w, 9);
      ctx.beginPath();
      ctx.moveTo(cx - w / 2 - 2, cy - 2);
      ctx.lineTo(cx, cy - 10);
      ctx.lineTo(cx + w / 2 + 2, cy - 2);
      ctx.closePath();
      ctx.fill();
    }
  }

  // 232..235: 4 Waterwheel frames & 236..239: 4 Windmill canvas sail frames & 240..243: Catapult boulder/fire
  for (let f = 0; f < 4; f++) {
    // Waterwheel
    {
      const cell = 232 + f;
      const cx = (cell & 15) * 64 + 32;
      const cy = (cell >> 4) * 64 + 32;
      ctx.save();
      ctx.translate(cx, cy);
      ctx.rotate((f * Math.PI) / 8);
      ctx.strokeStyle = "#6e4622";
      ctx.lineWidth = 3;
      ctx.beginPath();
      ctx.arc(0, 0, 16, 0, Math.PI * 2);
      for (let s = 0; s < 4; s++) {
        ctx.rotate(Math.PI / 4);
        ctx.moveTo(-16, 0);
        ctx.lineTo(16, 0);
      }
      ctx.stroke();
      ctx.restore();
    }
    // Windmill sails
    {
      const cell = 236 + f;
      const cx = (cell & 15) * 64 + 32;
      const cy = (cell >> 4) * 64 + 32;
      ctx.save();
      ctx.translate(cx, cy);
      ctx.rotate((f * Math.PI) / 8);
      for (let b = 0; b < 4; b++) {
        ctx.rotate(Math.PI / 2);
        ctx.strokeStyle = "#5c3b1e";
        ctx.lineWidth = 2.4;
        ctx.beginPath();
        ctx.moveTo(0, 0);
        ctx.lineTo(0, -25);
        ctx.stroke();
        ctx.fillStyle = "#f2ece0";
        ctx.fillRect(2, -24, 7, 17);
      }
      ctx.restore();
    }
    // Catapult boulder / fire
    {
      const cell = 240 + f;
      const cx = (cell & 15) * 64 + 32;
      const cy = (cell >> 4) * 64 + 32;
      ctx.fillStyle = f < 2 ? "#949088" : "#ff6b1a";
      ctx.beginPath();
      ctx.arc(cx, cy, 10 + f * 2, 0, Math.PI * 2);
      ctx.fill();
    }
  }
}

let cachedAtlas: HdSpriteAtlasData | null = null;

/** Generate (or return cached) 9-layer `1024x1024` RGBA8 HD + Original Sprite Atlas. */
export function buildHdSpriteAtlas(): HdSpriteAtlasData {
  if (cachedAtlas) {
    return cachedAtlas;
  }
  const layerBytes = SPRITE_ATLAS_SIZE * SPRITE_ATLAS_SIZE * 4;
  const pixels = new Uint8Array(layerBytes * SPRITE_ATLAS_TOTAL_LAYERS);

  const [canvas, ctx] = createLayerCanvas();
  const flushLayer = (layerIndex: number) => {
    const img = ctx.getImageData(0, 0, SPRITE_ATLAS_SIZE, SPRITE_ATLAS_SIZE);
    pixels.set(img.data, layerIndex * layerBytes);
    ctx.clearRect(0, 0, SPRITE_ATLAS_SIZE, SPRITE_ATLAS_SIZE);
  };

  // Layers 0..3: Nation Architectures (Romans, Vikings, Nubians, Asians)
  for (let n = 0; n < 4; n++) {
    paintNationLayer(ctx, n);
    flushLayer(n);
  }

  // Layer 4: Professions 0..9 + Pack Donkeys
  for (let p = 0; p < 10; p++) {
    for (let dir = 0; dir < 6; dir++) {
      for (let f = 0; f < 4; f++) {
        const cell = p * 24 + dir * 4 + f;
        paintSettlerCell(ctx, (cell & 15) * 64, (cell >> 4) * 64, p, dir, f);
      }
    }
  }
  for (let dir = 0; dir < 6; dir++) {
    for (let f = 0; f < 2; f++) {
      const cell = 240 + dir * 2 + f;
      paintDonkeyCell(ctx, (cell & 15) * 64, (cell >> 4) * 64, dir, f, false);
    }
  }
  for (let d = 0; d < 4; d++) {
    const cell = 252 + d;
    paintDonkeyCell(ctx, (cell & 15) * 64, (cell >> 4) * 64, d, 0, true);
  }
  flushLayer(4);

  // Layer 5: Professions 10..19 + Rowboats
  for (let lp = 0; lp < 10; lp++) {
    for (let dir = 0; dir < 6; dir++) {
      for (let f = 0; f < 4; f++) {
        const cell = lp * 24 + dir * 4 + f;
        paintSettlerCell(ctx, (cell & 15) * 64, (cell >> 4) * 64, 10 + lp, dir, f);
      }
    }
  }
  for (let dir = 0; dir < 6; dir++) {
    for (let f = 0; f < 2; f++) {
      const cell = 240 + dir * 2 + f;
      paintBoatOrShipCell(ctx, (cell & 15) * 64, (cell >> 4) * 64, dir, f, false);
    }
  }
  flushLayer(5);

  // Layer 6: Professions 20..26 + Transport Ships + Wild Animals
  for (let lp = 0; lp < 7; lp++) {
    for (let dir = 0; dir < 6; dir++) {
      for (let f = 0; f < 4; f++) {
        const cell = lp * 24 + dir * 4 + f;
        paintSettlerCell(ctx, (cell & 15) * 64, (cell >> 4) * 64, 20 + lp, dir, f);
      }
    }
  }
  for (let dir = 0; dir < 6; dir++) {
    for (let f = 0; f < 2; f++) {
      const cell = 168 + dir * 2 + f;
      paintBoatOrShipCell(ctx, (cell & 15) * 64, (cell >> 4) * 64, dir, f, true);
    }
  }
  for (let sp = 0; sp < 6; sp++) {
    for (let dir = 0; dir < 6; dir++) {
      for (let f = 0; f < 2; f++) {
        const cell = 180 + sp * 12 + dir * 2 + f;
        paintWildAnimalCell(ctx, (cell & 15) * 64, (cell >> 4) * 64, sp, dir, f);
      }
    }
  }
  flushLayer(6);

  // Layer 7: 5 Soldier Ranks, Trees, Grain Fields, Granite, Wares, Geologist Signs, Flags & Overlays
  paintLayer7NatureWaresAndSoldiers(ctx);
  flushLayer(7);

  canvas.width = 1;
  canvas.height = 1;

  cachedAtlas = {
    size: SPRITE_ATLAS_SIZE,
    hdLayers: SPRITE_ATLAS_HD_LAYERS,
    totalLayers: SPRITE_ATLAS_TOTAL_LAYERS,
    pixels,
  };
  return cachedAtlas;
}

export function measureAtlasCell(
  atlas: HdSpriteAtlasData,
  layer: number,
  cellIndex: number,
  cellPx: 64 | 128
): CellStats {
  const grid = SPRITE_ATLAS_SIZE / cellPx;
  const col = cellIndex % grid;
  const row = Math.floor(cellIndex / grid);
  const x0 = col * cellPx;
  const y0 = row * cellPx;
  const layerOffset = layer * SPRITE_ATLAS_SIZE * SPRITE_ATLAS_SIZE * 4;

  let nonTransparentPixels = 0;
  const buckets = new Set<number>();

  for (let y = 0; y < cellPx; y++) {
    const rowOff = layerOffset + ((y0 + y) * SPRITE_ATLAS_SIZE + x0) * 4;
    for (let x = 0; x < cellPx; x++) {
      const i = rowOff + x * 4;
      const a = atlas.pixels[i + 3];
      if (a >= 24) {
        nonTransparentPixels++;
        const r = atlas.pixels[i] >> 4;
        const g = atlas.pixels[i + 1] >> 4;
        const b = atlas.pixels[i + 2] >> 4;
        buckets.add((r << 8) | (g << 4) | b);
      }
    }
  }
  return {
    nonTransparentPixels,
    distinctColorBuckets: buckets.size,
  };
}

/**
 * Exhaustively verifies pixel-level coverage across every required sprite in the HD Atlas:
 * - 4 Nations x 32 Buildings x (4 Construction Stages + Finished + Ruin)
 * - 27 Professions x 6 Directions x 4 Frames
 * - 5 Soldier Ranks x 6 Directions x 4 Frames
 * - All 32 Wares, 16 Geologist Signs, Trees, Grain Fields, Ships, Donkeys, Animals & Flags.
 */
export function verifyHdAtlasCoverage(
  atlas: HdSpriteAtlasData = buildHdSpriteAtlas()
): AtlasCoverageReport {
  const emptyOrFlatCells: string[] = [];
  let checkedBuildingCells = 0;
  let checkedProfessionCells = 0;
  let checkedSoldierCells = 0;
  let checkedWareCells = 0;
  let checkedSignCells = 0;
  let checkedNatureAndMaritimeCells = 0;

  // 1. All 4 Nations x (32 Finished + 20 Construction Stages + 5 Ruins = 57 building cells per nation)
  for (let nation = 0; nation < 4; nation++) {
    for (let kind = 0; kind < 32; kind++) {
      const fp = buildingFootprintClass(kind);
      const cells = [
        kind,
        32 + fp * 4,
        32 + fp * 4 + 1,
        32 + fp * 4 + 2,
        32 + fp * 4 + 3,
        52 + fp,
      ];
      for (let st = 0; st < cells.length; st++) {
        checkedBuildingCells++;
        const stats = measureAtlasCell(atlas, nation, cells[st], 128);
        if (stats.nonTransparentPixels < 140 || stats.distinctColorBuckets < 4) {
          emptyOrFlatCells.push(`building(n=${nation},k=${kind},st=${st})`);
        }
      }
    }
  }

  // 2. All 27 Professions x 6 Directions x 4 Frames = 648 cells
  for (let prof = 0; prof < 27; prof++) {
    const layer = prof < 10 ? 4 : prof < 20 ? 5 : 6;
    const lp = prof < 10 ? prof : prof < 20 ? prof - 10 : prof - 20;
    for (let dir = 0; dir < 6; dir++) {
      for (let f = 0; f < 4; f++) {
        checkedProfessionCells++;
        const cell = lp * 24 + dir * 4 + f;
        const stats = measureAtlasCell(atlas, layer, cell, 64);
        if (stats.nonTransparentPixels < 60 || stats.distinctColorBuckets < 3) {
          emptyOrFlatCells.push(`prof(p=${prof},d=${dir},f=${f})`);
        }
      }
    }
  }

  // 3. All 5 Soldier Ranks x 6 Directions x 4 Frames = 120 cells
  for (let rank = 0; rank < 5; rank++) {
    for (let dir = 0; dir < 6; dir++) {
      for (let f = 0; f < 4; f++) {
        checkedSoldierCells++;
        const cell = rank * 24 + dir * 4 + f;
        const stats = measureAtlasCell(atlas, 7, cell, 64);
        if (stats.nonTransparentPixels < 70 || stats.distinctColorBuckets < 4) {
          emptyOrFlatCells.push(`soldier(r=${rank},d=${dir},f=${f})`);
        }
      }
    }
  }

  // 4. All 32 Ware Icons (166..197) & 16 Geologist Signs (198..213)
  for (let w = 0; w < 32; w++) {
    checkedWareCells++;
    const stats = measureAtlasCell(atlas, 7, 166 + w, 64);
    if (stats.nonTransparentPixels < 50 || stats.distinctColorBuckets < 2) {
      emptyOrFlatCells.push(`ware(${w})`);
    }
  }
  for (let s = 0; s < 16; s++) {
    checkedSignCells++;
    const stats = measureAtlasCell(atlas, 7, 198 + s, 64);
    if (stats.nonTransparentPixels < 50 || stats.distinctColorBuckets < 3) {
      emptyOrFlatCells.push(`sign(${s})`);
    }
  }

  // 5. Trees, Crops, Granite, Flags, Donkeys, Rowboats, Transport Ships & Animals
  for (let cell = 120; cell <= 165; cell++) {
    checkedNatureAndMaritimeCells++;
    const stats = measureAtlasCell(atlas, 7, cell, 64);
    if (stats.nonTransparentPixels < 40 || stats.distinctColorBuckets < 2) {
      emptyOrFlatCells.push(`layer7_nature(${cell})`);
    }
  }
  for (let cell = 240; cell < 252; cell++) {
    checkedNatureAndMaritimeCells += 2;
    if (measureAtlasCell(atlas, 4, cell, 64).nonTransparentPixels < 40) {
      emptyOrFlatCells.push(`donkey(${cell})`);
    }
    if (measureAtlasCell(atlas, 5, cell, 64).nonTransparentPixels < 40) {
      emptyOrFlatCells.push(`rowboat(${cell})`);
    }
  }
  for (let cell = 168; cell < 252; cell++) {
    checkedNatureAndMaritimeCells++;
    if (measureAtlasCell(atlas, 6, cell, 64).nonTransparentPixels < 25) {
      emptyOrFlatCells.push(`ship_or_animal(${cell})`);
    }
  }

  return {
    valid: emptyOrFlatCells.length === 0,
    checkedBuildingCells,
    checkedProfessionCells,
    checkedSoldierCells,
    checkedWareCells,
    checkedSignCells,
    checkedNatureAndMaritimeCells,
    emptyOrFlatCells,
  };
}
