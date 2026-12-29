/**
 * High-Resolution Procedural HD Biome Texture Array (256x256 x 11 Biomes) for Standalone HD Mode,
 * plus 256-Color Indexed Texture + Real-Time CRNG Water/Lava Palette Cycling for Original 1.51 xBRZ Mode.
 */

export const BIOME_TEX_SIZE = 128;
export const BIOME_LAYER_COUNT = 11;

export interface CycleRangeSpec {
  low: number;
  high: number;
  rate: number;
  flags: number;
}

export interface OriginalIndexedAtlasData {
  width: number;
  height: number;
  pixels: Uint8Array;
  basePaletteRgb: Uint8Array; // 768 bytes (256 * 3)
  cycleRanges: CycleRangeSpec[];
}

/** Deterministic integer hash for seamless tileable 2D texture synthesis. */
function hashGrid(x: number, y: number, period: number, seed: number): number {
  const wx = ((x % period) + period) % period;
  const wy = ((y % period) + period) % period;
  let h = (wx * 374761393 + wy * 668265263 + seed * 1442695041) | 0;
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967295;
}

function tileableNoise(u: number, v: number, freq: number, seed: number): number {
  const x = u * freq;
  const y = v * freq;
  const ix = Math.floor(x);
  const iy = Math.floor(y);
  const fx = x - ix;
  const fy = y - iy;
  const sx = fx * fx * (3 - 2 * fx);
  const sy = fy * fy * (3 - 2 * fy);

  const a = hashGrid(ix, iy, freq, seed);
  const b = hashGrid(ix + 1, iy, freq, seed);
  const c = hashGrid(ix, iy + 1, freq, seed);
  const d = hashGrid(ix + 1, iy + 1, freq, seed);
  return a + (b - a) * sx + (c - a) * sy + (a - b - c + d) * sx * sy;
}

function fbmTileable(u: number, v: number, baseFreq: number, seed: number): number {
  return (
    tileableNoise(u, v, baseFreq, seed) * 0.55 +
    tileableNoise(u, v, baseFreq * 2, seed + 17) * 0.30 +
    tileableNoise(u, v, baseFreq * 4, seed + 53) * 0.15
  );
}

function clampByte(n: number): number {
  return Math.max(0, Math.min(255, Math.round(n)));
}

/**
 * Generates an 11-layer tileable RGBA8 HD texture array (`128x128x11`) with rich organic detail:
 * wildgrass blades, wildflower petals, sand ripples, stratified mountain granite, snow crystals & lava veins.
 */
export function buildProceduralHdBiomeArray(): Uint8Array {
  const S = BIOME_TEX_SIZE;
  const layerPixels = S * S * 4;
  const out = new Uint8Array(layerPixels * BIOME_LAYER_COUNT);

  const basePalette: Array<[number, number, number]> = [
    [18, 72, 140],   // 0 DeepWater
    [36, 114, 178],  // 1 ShallowWater
    [214, 192, 132], // 2 SandBeach
    [74, 148, 54],   // 3 Meadow
    [88, 162, 60],   // 4 FlowerMeadow
    [142, 152, 72],  // 5 Steppe
    [116, 130, 84],  // 6 MountainMeadow
    [132, 127, 119], // 7 MountainRock
    [235, 243, 250], // 8 SnowPeak
    [58, 98, 61],    // 9 Swamp
    [218, 66, 22],   // 10 Lava
  ];

  for (let layer = 0; layer < BIOME_LAYER_COUNT; layer++) {
    const [br, bg, bb] = basePalette[layer];
    const layerOffset = layer * layerPixels;

    for (let y = 0; y < S; y++) {
      const v = y / S;
      for (let x = 0; x < S; x++) {
        const u = x / S;
        const nBroad = fbmTileable(u, v, 6, layer * 101 + 7);
        const nFine = tileableNoise(u, v, 24, layer * 101 + 31);
        const speck = hashGrid(x, y, S, layer * 313 + 9);

        let r = br;
        let g = bg;
        let b = bb;

        if (layer === 0 || layer === 1) {
          // Deep / shallow water caustics
          const caustic = Math.sin((u * 4 + nBroad) * Math.PI * 2) * Math.cos((v * 4 - nBroad) * Math.PI * 2);
          r += caustic * 12 + (nFine - 0.5) * 14;
          g += caustic * 18 + (nFine - 0.5) * 18;
          b += caustic * 22 + (nFine - 0.5) * 20;
        } else if (layer === 2) {
          // Sand dunes, wind ripples & tiny seashells
          const ripple = Math.sin((u * 6 + v * 14 + nBroad * 0.8) * Math.PI * 2) * 12;
          const pebble = speck > 0.975 ? 26 : speck < 0.025 ? -22 : 0;
          r += ripple + (nFine - 0.5) * 18 + pebble;
          g += ripple * 0.9 + (nFine - 0.5) * 16 + pebble;
          b += ripple * 0.7 + (nFine - 0.5) * 14 + pebble;
        } else if (layer === 3 || layer === 4) {
          // Lush Meadow & FlowerMeadow with grass tufts and wildflowers
          const blade = (nBroad - 0.5) * 34 + (nFine - 0.5) * 26;
          r += blade * 0.75;
          g += blade * 1.15;
          b += blade * 0.55;
          if (layer === 4 && speck > 0.978) {
            // Daisy / buttercup / poppy blossoms
            if (speck > 0.993) {
              r = 235;
              g = 72;
              b = 58;
            } else if (speck > 0.985) {
              r = 248;
              g = 224;
              b = 70;
            } else {
              r = 245;
              g = 245;
              b = 235;
            }
          }
        } else if (layer === 5 || layer === 6) {
          // Steppe & Mountain Meadow heather + scattered scree stones
          const dry = (nBroad - 0.5) * 36 + (nFine - 0.5) * 20;
          r += dry;
          g += dry * 0.95;
          b += dry * 0.65;
          if (speck > 0.972) {
            r = 152;
            g = 148;
            b = 138;
          }
        } else if (layer === 7) {
          // Stratified granite rock ridges & dark crevices
          const strata = Math.sin((u * 3 + v * 9 + nBroad * 1.2) * Math.PI * 2);
          const crack = Math.abs(strata) < 0.11 ? -34 : strata * 18;
          const grain = (nFine - 0.5) * 24;
          r += crack + grain;
          g += crack + grain;
          b += crack + grain;
        } else if (layer === 8) {
          // Alpine SnowPeak drifts with blue ice shadows
          const drift = (nBroad - 0.5) * 24 + (nFine - 0.5) * 12;
          r += drift * 0.75;
          g += drift * 0.88;
          b += drift * 1.05;
        } else if (layer === 9) {
          // Swamp moss pools & dark peat
          const pool = nBroad < 0.42 ? -22 : 16;
          r += pool * 0.6 + (nFine - 0.5) * 18;
          g += pool + (nFine - 0.5) * 22;
          b += pool * 0.7 + (nFine - 0.5) * 14;
        } else {
          // Volcanic Lava: glowing magma veins in dark basalt crust
          const vein = Math.abs(nBroad - 0.5) < 0.085;
          if (vein) {
            r = 255;
            g = 175 + (nFine - 0.5) * 60;
            b = 32;
          } else {
            r = 76 + nFine * 36;
            g = 38 + nFine * 18;
            b = 28 + nFine * 14;
          }
        }

        const p = layerOffset + (y * S + x) * 4;
        out[p] = clampByte(r);
        out[p + 1] = clampByte(g);
        out[p + 2] = clampByte(b);
        out[p + 3] = 255;
      }
    }
  }

  return out;
}

/**
 * Clean-room 256-color indexed retro atlas (`256x256`) with active CRNG water (240..247) & lava (248..251)
 * color-cycling entries so Original-xBRZ mode works standalone AND upgrades seamlessly when `TEX*.LBM` is imported!
 */
export function buildCleanRoomIndexedRetroAtlas(): OriginalIndexedAtlasData {
  const W = 256;
  const H = 256;
  const pixels = new Uint8Array(W * H);
  const pal = new Uint8Array(768);

  // Populate 11 x 16-shade biome ramps (indices 0..175)
  const biomeSeeds: Array<[number, number, number]> = [
    [20, 74, 148],
    [38, 118, 184],
    [212, 188, 126],
    [68, 146, 48],
    [88, 164, 56],
    [144, 152, 68],
    [114, 128, 82],
    [130, 126, 118],
    [232, 240, 248],
    [54, 94, 58],
    [92, 44, 34],
  ];

  for (let b = 0; b < biomeSeeds.length; b++) {
    const [sr, sg, sb] = biomeSeeds[b];
    for (let s = 0; s < 16; s++) {
      const idx = b * 16 + s;
      const mult = 0.62 + (s / 15) * 0.72;
      pal[idx * 3] = clampByte(sr * mult);
      pal[idx * 3 + 1] = clampByte(sg * mult);
      pal[idx * 3 + 2] = clampByte(sb * mult);
    }
  }

  // Indices 240..247: Classic 8-step Water CRNG color-cycling ramp!
  for (let i = 0; i < 8; i++) {
    const wave = Math.sin((i / 8) * Math.PI * 2);
    const idx = 240 + i;
    pal[idx * 3] = clampByte(26 + wave * 22);
    pal[idx * 3 + 1] = clampByte(98 + wave * 42);
    pal[idx * 3 + 2] = clampByte(178 + wave * 48);
  }

  // Indices 248..251: Classic 4-step Lava CRNG color-cycling ramp!
  const lavaCols: Array<[number, number, number]> = [
    [190, 42, 14],
    [235, 92, 18],
    [255, 176, 36],
    [228, 70, 16],
  ];
  for (let i = 0; i < 4; i++) {
    const idx = 248 + i;
    pal[idx * 3] = lavaCols[i][0];
    pal[idx * 3 + 1] = lavaCols[i][1];
    pal[idx * 3 + 2] = lavaCols[i][2];
  }

  // Paint crisp 16-color pixel-art tiles in 4x4 biome cells (64x64 px per biome tile)
  for (let y = 0; y < H; y++) {
    for (let x = 0; x < W; x++) {
      const cellX = Math.floor(x / 64);
      const cellY = Math.floor(y / 64);
      const biome = Math.min(10, cellY * 4 + cellX);
      const lx = x % 64;
      const ly = y % 64;
      const h = hashGrid(lx >> 1, ly >> 1, 32, biome * 71 + 5);

      if (biome === 0 || biome === 1) {
        // Animated cycling water pixels (240..247)
        const phase = ((lx >> 1) + (ly >> 1) + Math.floor(h * 4)) & 7;
        pixels[y * W + x] = 240 + phase;
      } else if (biome === 10 && Math.abs(((lx + ly) % 16) - 8) <= 2) {
        // Animated cycling lava veins (248..251)
        pixels[y * W + x] = 248 + ((lx + ly) & 3);
      } else {
        const shade = Math.min(15, Math.floor(h * 16));
        pixels[y * W + x] = biome * 16 + shade;
      }
    }
  }

  return {
    width: W,
    height: H,
    pixels,
    basePaletteRgb: pal,
    cycleRanges: [
      { low: 240, high: 247, rate: 0x0864, flags: 1 },
      { low: 248, high: 251, rate: 0x0699, flags: 1 },
    ],
  };
}

/** Compute an RGBA8 `256x1` palette row cycled at `timeSec` according to IFF `CRNG` ranges. */
export function evaluateCycledPaletteRgba(
  baseRgb768: Uint8Array,
  ranges: CycleRangeSpec[],
  timeSec: number
): Uint8Array {
  const out = new Uint8Array(256 * 4);
  for (let i = 0; i < 256; i++) {
    out[i * 4] = baseRgb768[i * 3];
    out[i * 4 + 1] = baseRgb768[i * 3 + 1];
    out[i * 4 + 2] = baseRgb768[i * 3 + 2];
    out[i * 4 + 3] = 255;
  }

  for (const r of ranges) {
    const span = r.high - r.low + 1;
    if (r.rate <= 0 || span <= 1 || r.high >= 256) {
      continue;
    }
    // Classic Deluxe Paint / Amiga CRNG rate: 16384 = 60 steps/sec
    const stepsPerSec = Math.max(2.5, (r.rate / 16384) * 60);
    const shift = Math.floor(timeSec * stepsPerSec) % span;
    if (shift === 0) {
      continue;
    }
    const reverse = (r.flags & 2) !== 0;
    for (let i = 0; i < span; i++) {
      const src = reverse
        ? r.low + ((i + shift) % span)
        : r.low + ((i + span - shift) % span);
      const dst = r.low + i;
      out[dst * 4] = baseRgb768[src * 3];
      out[dst * 4 + 1] = baseRgb768[src * 3 + 1];
      out[dst * 4 + 2] = baseRgb768[src * 3 + 2];
    }
  }

  return out;
}
