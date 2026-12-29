/**
 * WebGL2 3D Gouraud-shaded triangle terrain engine with:
 * 1. 11-layer HD Biome Texture Array, directional mountain elevation drop-shadows,
 *    smooth barycentric biome transitions, animated water & rolling shoreline surf/foam,
 * 2. Live-switchable Original 1.51 Indexed Texture + Real-Time CRNG Water/Lava Palette Cycling
 *    + GPU 3x3 xBRZ Edge-Directed Pixel-Art Upscaling Shader,
 * 3. Sub-tick (`alpha`) interpolated isometric HD sprite instances.
 */

import {
  BIOME_LAYER_COUNT,
  BIOME_TEX_SIZE,
  OriginalIndexedAtlasData,
  buildCleanRoomIndexedRetroAtlas,
  buildProceduralHdBiomeArray,
  evaluateCycledPaletteRgba,
} from "./hd-terrain-textures";

const TERRAIN_STRIDE_FLOATS = 14;

const TERRAIN_VS = `#version 300 es
precision highp float;

layout(location = 0) in vec2 a_pos;
layout(location = 1) in vec3 a_color;
layout(location = 2) in float a_shade;
layout(location = 3) in float a_shadow;
layout(location = 4) in float a_biome;
layout(location = 5) in float a_water;
layout(location = 6) in float a_coastFoam;
layout(location = 7) in float a_fogVis;
layout(location = 8) in vec2 a_uv;
layout(location = 9) in float a_baryId;

uniform vec2 u_camCenter;
uniform float u_camZoom;
uniform vec2 u_viewport;

out vec3 v_color;
out float v_shade;
out float v_shadow;
out float v_biome;
out float v_water;
out float v_coastFoam;
out float v_fogVis;
out vec2 v_uv;
out vec2 v_worldPos;
out vec3 v_bary;

void main() {
  vec2 screenPx = (a_pos - u_camCenter) * u_camZoom + u_viewport * 0.5;
  vec2 ndc = vec2(
    (screenPx.x / u_viewport.x) * 2.0 - 1.0,
    1.0 - (screenPx.y / u_viewport.y) * 2.0
  );
  gl_Position = vec4(ndc, 0.0, 1.0);
  v_color = a_color;
  v_shade = a_shade;
  v_shadow = a_shadow;
  v_biome = a_biome;
  v_water = a_water;
  v_coastFoam = a_coastFoam;
  v_fogVis = a_fogVis;
  v_uv = a_uv;
  v_worldPos = a_pos;

  if (a_baryId < 0.5) {
    v_bary = vec3(1.0, 0.0, 0.0);
  } else if (a_baryId < 1.5) {
    v_bary = vec3(0.0, 1.0, 0.0);
  } else {
    v_bary = vec3(0.0, 0.0, 1.0);
  }
}
`;

const TERRAIN_FS = `#version 300 es
precision highp float;
precision highp sampler2DArray;

in vec3 v_color;
in float v_shade;
in float v_shadow;
in float v_biome;
in float v_water;
in float v_coastFoam;
in float v_fogVis;
in vec2 v_uv;
in vec2 v_worldPos;
in vec3 v_bary;

uniform float u_timeSec;
uniform int u_originalXbrzMode;
uniform sampler2DArray u_hdBiomes;
uniform sampler2D u_origIndexed;
uniform sampler2D u_origPalette;
uniform vec2 u_origAtlasSize;
uniform int u_origIsImportedTexLbm;

out vec4 outColor;

float yuvDist(vec3 a, vec3 b) {
  vec3 d = a - b;
  float y = dot(d, vec3(0.299, 0.587, 0.114));
  float u = dot(d, vec3(-0.147, -0.289, 0.436));
  float v = dot(d, vec3(0.615, -0.515, -0.100));
  return sqrt(y * y * 2.2 + u * u + v * v);
}

vec3 fetchOrigTexel(ivec2 coord, ivec2 size) {
  ivec2 wrapped = ((coord % size) + size) % size;
  float rawIdx = texelFetch(u_origIndexed, wrapped, 0).r;
  int palIdx = clamp(int(floor(rawIdx * 255.0 + 0.5)), 0, 255);
  return texelFetch(u_origPalette, ivec2(palIdx, 0), 0).rgb;
}

vec3 sampleOriginalXbrz(vec2 atlasUv) {
  ivec2 size = ivec2(max(u_origAtlasSize, vec2(16.0)));
  vec2 fpos = atlasUv * vec2(size) - 0.5;
  ivec2 base = ivec2(floor(fpos));
  vec2 fp = fract(fpos);

  // 3x3 neighborhood around center pixel E
  vec3 A = fetchOrigTexel(base + ivec2(-1, -1), size);
  vec3 B = fetchOrigTexel(base + ivec2( 0, -1), size);
  vec3 C = fetchOrigTexel(base + ivec2( 1, -1), size);
  vec3 D = fetchOrigTexel(base + ivec2(-1,  0), size);
  vec3 E = fetchOrigTexel(base + ivec2( 0,  0), size);
  vec3 F = fetchOrigTexel(base + ivec2( 1,  0), size);
  vec3 G = fetchOrigTexel(base + ivec2(-1,  1), size);
  vec3 H = fetchOrigTexel(base + ivec2( 0,  1), size);
  vec3 I = fetchOrigTexel(base + ivec2( 1,  1), size);

  // Edge-directed 4-corner xBRZ diagonal contour reconstruction
  vec3 res = E;

  // Top-left quadrant: check diagonal D-B vs E-A
  if (fp.x < 0.5 && fp.y < 0.5) {
    float d_DB = yuvDist(D, B);
    float d_EA = yuvDist(E, A) + yuvDist(E, C) * 0.25 + yuvDist(E, G) * 0.25;
    if (d_DB < 0.16 && d_DB + 0.04 < d_EA) {
      vec3 diag = mix(D, B, 0.5);
      float w = smoothstep(0.35, 0.05, fp.x + fp.y);
      res = mix(res, diag, w * 0.88);
    }
  }
  // Top-right quadrant: check diagonal B-F vs E-C
  if (fp.x >= 0.5 && fp.y < 0.5) {
    float d_BF = yuvDist(B, F);
    float d_EC = yuvDist(E, C) + yuvDist(E, A) * 0.25 + yuvDist(E, I) * 0.25;
    if (d_BF < 0.16 && d_BF + 0.04 < d_EC) {
      vec3 diag = mix(B, F, 0.5);
      float w = smoothstep(0.35, 0.05, (1.0 - fp.x) + fp.y);
      res = mix(res, diag, w * 0.88);
    }
  }
  // Bottom-left quadrant: check diagonal D-H vs E-G
  if (fp.x < 0.5 && fp.y >= 0.5) {
    float d_DH = yuvDist(D, H);
    float d_EG = yuvDist(E, G) + yuvDist(E, A) * 0.25 + yuvDist(E, I) * 0.25;
    if (d_DH < 0.16 && d_DH + 0.04 < d_EG) {
      vec3 diag = mix(D, H, 0.5);
      float w = smoothstep(0.35, 0.05, fp.x + (1.0 - fp.y));
      res = mix(res, diag, w * 0.88);
    }
  }
  // Bottom-right quadrant: check diagonal F-H vs E-I
  if (fp.x >= 0.5 && fp.y >= 0.5) {
    float d_FH = yuvDist(F, H);
    float d_EI = yuvDist(E, I) + yuvDist(E, C) * 0.25 + yuvDist(E, G) * 0.25;
    if (d_FH < 0.16 && d_FH + 0.04 < d_EI) {
      vec3 diag = mix(F, H, 0.5);
      float w = smoothstep(0.35, 0.05, (1.0 - fp.x) + (1.0 - fp.y));
      res = mix(res, diag, w * 0.88);
    }
  }

  return res;
}

void main() {
  int biomeIdx = int(floor(v_biome + 0.5));

  // Road / Donkey-Road / Waterway 3D ribbons (biome markers 20..22)
  if (biomeIdx >= 20) {
    vec3 roadCol = v_color;
    if (biomeIdx == 21) {
      // Paved Eselstraße cobblestones
      float cobble = sin(v_worldPos.x * 0.65) * cos(v_worldPos.y * 0.65);
      roadCol += vec3(0.05) * step(0.1, cobble);
    } else if (biomeIdx == 22) {
      // Waterway shimmer
      float buoy = sin((v_worldPos.x + v_worldPos.y) * 0.25 - u_timeSec * 3.0);
      roadCol += vec3(0.14) * smoothstep(0.6, 0.95, buoy);
    } else {
      // Tamped dirt road wheel tracks
      float rut = sin(v_uv.x * 9.42) * 0.04;
      roadCol += vec3(rut);
    }
    vec3 litRoad = clamp(roadCol * v_shade * v_shadow * v_fogVis, 0.0, 1.0);
    outColor = vec4(litRoad, 1.0);
    return;
  }

  vec3 surfaceCol;

  if (u_originalXbrzMode == 1) {
    // Map biome index into 4x4 sub-tile of clean-room 256x256 retro atlas or imported 256x256 TEX*.LBM
    int bClamped = clamp(biomeIdx, 0, 10);
    vec2 subUv = fract(v_uv * 1.35);
    vec2 atlasUv;
    if (u_origIsImportedTexLbm == 1) {
      // Original TEX5/6/7.LBM stores 48x48 / 64x64 biome cells across 256x256 sheet
      int cx = bClamped & 3;
      int cy = (bClamped >> 2) & 3;
      atlasUv = (vec2(float(cx), float(cy)) + subUv * 0.88 + 0.06) * 0.25;
    } else {
      int cx = bClamped & 3;
      int cy = bClamped >> 2;
      atlasUv = (vec2(float(cx), float(cy)) + subUv * 0.92 + 0.04) * 0.25;
    }
    // Quantize Gouraud shade into 16 authentic 1996 GOURAUD.DAT levels!
    float qShade = floor(v_shade * 16.0 + 0.5) / 16.0;
    surfaceCol = sampleOriginalXbrz(atlasUv) * qShade * v_shadow;
  } else {
    // HD Remaster Mode: trilinear 11-layer HD Biome Array + smooth vertex biome blending
    float layer = float(clamp(biomeIdx, 0, 10));
    vec2 hdUv = v_uv;
    if (v_water > 0.5) {
      hdUv += vec2(sin(u_timeSec * 0.35 + v_worldPos.y * 0.015), cos(u_timeSec * 0.28 + v_worldPos.x * 0.015)) * 0.06;
    }
    vec3 texSample = texture(u_hdBiomes, vec3(hdUv, layer)).rgb;
    // Combine crisp HD texture detail with smooth vertex-feathered biome tint
    vec3 blended = mix(texSample, v_color * (texSample / max(vec3(0.18), vec3(dot(texSample, vec3(0.333))))), 0.38);

    if (v_water > 0.5) {
      // Animated deep/shallow water waves + specular sun glints
      float w1 = sin(v_worldPos.x * 0.062 + u_timeSec * 2.3) * cos(v_worldPos.y * 0.085 - u_timeSec * 1.7);
      float w2 = sin((v_worldPos.x - v_worldPos.y) * 0.11 + u_timeSec * 2.9);
      float glint = smoothstep(0.66, 0.97, w1 * 0.58 + w2 * 0.42);
      blended += vec3(0.03, 0.07, 0.11) * w1 + vec3(0.26, 0.33, 0.39) * glint;

      // Animated Shoreline Surf & Rolling White Foam (Uferbrandung!)
      if (v_coastFoam > 0.04) {
        float shoreDist = clamp(1.0 - v_coastFoam, 0.0, 1.0);
        float surfPhase = fract(shoreDist * 2.4 - u_timeSec * 0.55 + sin(v_worldPos.x * 0.05) * 0.08);
        float breaker1 = smoothstep(0.18, 0.04, abs(surfPhase - 0.25)) * smoothstep(0.05, 0.55, v_coastFoam);
        float breaker2 = smoothstep(0.55, 0.96, v_coastFoam) * (0.65 + 0.35 * sin(u_timeSec * 3.6 + v_worldPos.x * 0.09));
        float foam = clamp(breaker1 * 0.72 + breaker2 * 0.68, 0.0, 0.92);
        blended = mix(blended, vec3(0.91, 0.96, 0.99), foam);
      }
    }

    // Subtle Blue Byte Gouraud triangle facet highlight + cool ambient skylight in mountain drop-shadows
    float minBary = min(min(v_bary.x, v_bary.y), v_bary.z);
    float facet = 0.975 + 0.025 * smoothstep(0.0, 0.14, minBary);
    vec3 shadowTint = mix(vec3(0.82, 0.88, 1.0), vec3(1.0), v_shadow);

    surfaceCol = blended * v_shade * v_shadow * shadowTint * facet;
  }

  vec3 finalRgb = clamp(surfaceCol * v_fogVis, 0.0, 1.0);
  outColor = vec4(finalRgb, 1.0);
}
`;

const SPRITE_VS = `#version 300 es
precision highp float;

layout(location = 0) in vec2 a_quad;
layout(location = 1) in vec2 i_worldPos;
layout(location = 2) in float i_kind;
layout(location = 3) in float i_variant;
layout(location = 4) in float i_dir;
layout(location = 5) in float i_owner;
layout(location = 6) in float i_scale;

uniform vec2 u_camCenter;
uniform float u_camZoom;
uniform vec2 u_viewport;

out vec2 v_local;
out float v_kind;
out float v_variant;
out float v_dir;
out float v_owner;

void main() {
  vec2 sizePx = vec2(36.0, 46.0) * i_scale;
  if (i_kind > 2.5 && i_kind < 3.5) {
    sizePx = vec2(84.0, 76.0) * i_scale;
  } else if (i_kind > 3.5 && i_kind < 4.5) {
    sizePx = vec2(18.0, 14.0) * i_scale;
  } else if (i_kind > 4.5 && i_kind < 5.5) {
    sizePx = vec2(30.0, 26.0) * i_scale;
  } else if (i_kind > 5.5 && i_kind < 6.5) {
    sizePx = vec2(22.0, 22.0) * i_scale;
  } else if (i_kind > 6.5 && i_kind < 7.5) {
    sizePx = vec2(12.0, 10.0) * i_scale;
  } else if (i_kind > 7.5 && i_kind < 8.5) {
    sizePx = vec2(20.0, 28.0) * i_scale;
  } else if (i_kind > 8.5 && i_kind < 9.5) {
    sizePx = vec2(24.0, 22.0) * i_scale;
  } else if (i_kind > 9.5 && i_kind < 10.5) {
    sizePx = vec2(32.0, 20.0) * i_scale;
  } else if (i_kind > 10.5 && i_kind < 11.5) {
    // Economy building sprite (variant = building kind, dir = nation)
    sizePx = vec2(78.0, 88.0) * i_scale;
  } else if (i_kind > 11.5 && i_kind < 12.5) {
    // Outdoor settler (variant = role, dir = 6-way facing)
    sizePx = vec2(22.0, 34.0) * i_scale;
  } else if (i_kind > 12.5 && i_kind < 13.5) {
    // Construction scaffold stage 1..4
    sizePx = vec2(58.0, 66.0) * i_scale;
  } else if (i_kind > 13.5 && i_kind < 14.5) {
    // Grain field tile
    sizePx = vec2(38.0, 20.0) * i_scale;
  } else if (i_kind > 14.5 && i_kind < 15.5) {
    // Geologist resource sign
    sizePx = vec2(22.0, 28.0) * i_scale;
  } else if (i_kind > 15.5 && i_kind < 16.5) {
    // Visible border stone
    sizePx = vec2(18.0, 26.0) * i_scale;
  } else if (i_kind > 16.5 && i_kind < 17.5) {
    // Smoking ruin
    sizePx = vec2(52.0, 62.0) * i_scale;
  } else if (i_kind > 17.5 && i_kind < 18.5) {
    // 1v1 flag duel crossed swords
    sizePx = vec2(26.0, 26.0) * i_scale;
  } else if (i_kind > 18.5 && i_kind < 19.5) {
    // Catapult projectile
    sizePx = vec2(14.0, 14.0) * i_scale;
  } else if (i_kind > 19.5 && i_kind < 20.5) {
    // Fog-of-war remembered ghost building
    sizePx = vec2(72.0, 82.0) * i_scale;
  } else if (i_kind > 20.5 && i_kind < 21.5) {
    // Maritime ship (rowboat / transport ship)
    sizePx = vec2(58.0, 44.0) * i_scale;
  }

  float anchorShift = (i_kind > 5.5 && i_kind < 7.5) ? -0.15 : -0.85;
  vec2 offsetWorld = vec2(a_quad.x * sizePx.x * 0.5, (a_quad.y + anchorShift) * sizePx.y * 0.5);
  vec2 worldPt = i_worldPos + offsetWorld;
  vec2 screenPx = (worldPt - u_camCenter) * u_camZoom + u_viewport * 0.5;
  vec2 ndc = vec2(
    (screenPx.x / u_viewport.x) * 2.0 - 1.0,
    1.0 - (screenPx.y / u_viewport.y) * 2.0
  );
  gl_Position = vec4(ndc, 0.0, 1.0);
  v_local = a_quad;
  v_kind = i_kind;
  v_variant = i_variant;
  v_dir = i_dir;
  v_owner = i_owner;
}
`;

const SPRITE_FS = `#version 300 es
precision highp float;

in vec2 v_local;
in float v_kind;
in float v_variant;
in float v_dir;
in float v_owner;

uniform float u_timeSec;

out vec4 outColor;

void main() {
  vec2 p = v_local;

  if (v_kind < 1.5) {
    if (p.y > 0.45 && abs(p.x) < 0.14) {
      outColor = vec4(0.36, 0.22, 0.11, 1.0);
      return;
    }
    float c1 = length((p - vec2(0.0, 0.15)) * vec2(1.25, 1.45));
    float c2 = length((p - vec2(0.0, -0.25)) * vec2(1.55, 1.55));
    float c3 = length((p - vec2(0.0, -0.58)) * vec2(2.1, 1.8));
    if (c1 < 0.85 || c2 < 0.78 || c3 < 0.68) {
      float light = clamp(0.75 - p.x * 0.28 - p.y * 0.22, 0.38, 1.2);
      vec3 foliage = mix(vec3(0.13, 0.38, 0.14), vec3(0.24, 0.54, 0.19), fract(v_variant * 0.37));
      outColor = vec4(foliage * light, 1.0);
      return;
    }
    discard;
  }

  if (v_kind < 2.5) {
    if (abs(p.x + 0.12) < 0.055 && p.y > -0.75 && p.y < 0.92) {
      outColor = vec4(0.58, 0.42, 0.22, 1.0);
      return;
    }
    float wave = sin(u_timeSec * 6.5 + p.x * 5.0) * 0.07;
    if (p.x >= -0.07 && p.x <= 0.68 && p.y >= -0.72 + wave && p.y <= -0.18 + wave) {
      vec3 cloth = vec3(0.82, 0.18, 0.16);
      float sheen = 0.88 + 0.18 * sin(p.x * 8.0 - u_timeSec * 6.5);
      outColor = vec4(cloth * sheen, 1.0);
      return;
    }
    discard;
  }

  if (v_kind < 3.5) {
    if (abs(p.x) < 0.72 && p.y > -0.05 && p.y < 0.82) {
      float courses = step(0.15, fract(p.y * 9.0)) * 0.08;
      float sideShade = p.x < 0.0 ? 1.06 : 0.82;
      vec3 stone = vec3(0.68, 0.65, 0.59) * sideShade + courses;
      if (abs(p.x) < 0.16 && p.y > 0.35) {
        stone = vec3(0.28, 0.18, 0.10);
      }
      outColor = vec4(stone, 1.0);
      return;
    }
    float roofHalfW = 0.82 * ((p.y + 0.78) / 0.75);
    if (p.y >= -0.78 && p.y <= -0.03 && abs(p.x) <= roofHalfW) {
      vec3 roofBase = v_owner < 0.5 ? vec3(0.72, 0.25, 0.16) : vec3(0.27, 0.39, 0.52);
      float shingle = 0.92 + 0.10 * sin(p.y * 38.0 + p.x * 12.0);
      float slopeLight = p.x < 0.0 ? 1.1 : 0.85;
      outColor = vec4(roofBase * shingle * slopeLight, 1.0);
      return;
    }
    discard;
  }

  if (v_kind < 4.5) {
    float body = length((p - vec2(0.0, 0.15)) * vec2(1.15, 1.8));
    float head = length((p - vec2(0.38, -0.18)) * vec2(1.9, 1.9));
    if (body < 0.72 || head < 0.52) {
      vec3 fur = v_variant < 0.5 ? vec3(0.66, 0.46, 0.26) : vec3(0.78, 0.74, 0.68);
      outColor = vec4(fur * (0.92 - p.y * 0.18), 1.0);
      return;
    }
    discard;
  }

  if (v_kind < 5.5) {
    float b1 = length((p - vec2(-0.18, 0.22)) * vec2(1.3, 1.6));
    float b2 = length((p - vec2(0.22, 0.28)) * vec2(1.5, 1.7));
    float b3 = length((p - vec2(0.0, -0.08)) * vec2(1.4, 1.5));
    if (b1 < 0.78 || b2 < 0.72 || b3 < 0.74) {
      float facet = 0.82 - p.x * 0.24 - p.y * 0.20;
      outColor = vec4(vec3(0.68, 0.67, 0.64) * facet, 1.0);
      return;
    }
    discard;
  }

  if (v_kind < 6.5) {
    if (v_variant < 1.5) {
      if (abs(p.x + 0.18) < 0.08 && abs(p.y) < 0.62) {
        outColor = vec4(0.95, 0.84, 0.35, 1.0);
        return;
      }
      if (p.x >= -0.10 && p.x <= 0.48 && p.y >= -0.58 && p.y <= -0.10) {
        outColor = vec4(0.98, 0.78, 0.18, 1.0);
        return;
      }
      discard;
    }
    if (v_variant < 2.5) {
      bool arch = abs(p.x) < 0.56 && p.y > -0.45 && p.y < 0.55 && (abs(p.x) > 0.36 || p.y < -0.22);
      bool pick = abs(p.x - p.y * 0.7) < 0.11 && abs(p.y) < 0.48;
      if (arch || pick) {
        outColor = vec4(0.95, 0.66, 0.22, 1.0);
        return;
      }
      discard;
    }
    if (v_variant < 5.5) {
      float scaleW = v_variant < 3.5 ? 0.38 : (v_variant < 4.5 ? 0.54 : 0.72);
      bool baseBox = abs(p.x) < scaleW && p.y >= 0.0 && p.y <= 0.62;
      bool roofTri = p.y >= -0.56 && p.y < 0.02 && abs(p.x) <= scaleW * ((p.y + 0.58) / 0.60);
      bool turret = v_variant > 4.5 && abs(abs(p.x) - 0.56) < 0.16 && p.y >= -0.48 && p.y <= 0.62;
      if (baseBox || roofTri || turret) {
        vec3 badgeCol = v_variant > 4.5 ? vec3(1.0, 0.88, 0.36) : vec3(0.94, 0.82, 0.44);
        float rim = (abs(p.x) > scaleW - 0.10 || p.y > 0.50) ? 0.72 : 1.05;
        outColor = vec4(badgeCol * rim, 1.0);
        return;
      }
      discard;
    }
    float ring = abs(length(p) - 0.62);
    bool crossV = abs(p.x) < 0.10 && abs(p.y) < 0.52;
    bool crossH = abs(p.y + 0.12) < 0.09 && abs(p.x) < 0.38;
    if (ring < 0.11 || crossV || crossH) {
      outColor = vec4(0.32, 0.84, 1.0, 1.0);
      return;
    }
    discard;
  }

  if (v_kind < 7.5) {
    if (abs(p.x) < 0.68 && abs(p.y) < 0.58) {
      vec3 wcol = mod(v_variant, 3.0) < 1.0
        ? vec3(0.76, 0.56, 0.28)
        : (mod(v_variant, 3.0) < 2.0 ? vec3(0.78, 0.77, 0.74) : vec3(0.92, 0.78, 0.24));
      outColor = vec4(wcol * (0.95 - p.y * 0.2), 1.0);
      return;
    }
    discard;
  }

  if (v_kind < 8.5) {
    float head = length((p - vec2(0.0, -0.52)) * vec2(2.2, 2.2));
    bool tunic = abs(p.x) < 0.34 && p.y >= -0.26 && p.y <= 0.45;
    float stride = sin(u_timeSec * 12.0) * 0.12;
    bool legs = (abs(p.x - 0.14 - stride) < 0.09 || abs(p.x + 0.14 + stride) < 0.09) && p.y > 0.42 && p.y < 0.88;
    if (v_variant > 0.5 && abs(p.x) < 0.30 && p.y >= -0.34 && p.y <= -0.02) {
      outColor = vec4(0.86, 0.68, 0.34, 1.0);
      return;
    }
    if (head < 0.52) {
      outColor = vec4(0.92, 0.74, 0.58, 1.0);
      return;
    }
    if (tunic) {
      vec3 team = v_owner < 0.5 ? vec3(0.22, 0.48, 0.90) : vec3(0.90, 0.74, 0.20);
      outColor = vec4(team * (1.0 - p.x * 0.2), 1.0);
      return;
    }
    if (legs) {
      outColor = vec4(0.38, 0.26, 0.16, 1.0);
      return;
    }
    discard;
  }

  if (v_kind < 9.5) {
    float body = length((p - vec2(0.0, 0.10)) * vec2(1.15, 1.8));
    float neck = length((p - vec2(0.42, -0.25)) * vec2(2.0, 1.6));
    bool ears = abs(p.x - 0.48) < 0.08 && p.y >= -0.68 && p.y <= -0.38;
    if (v_variant > 0.5 && abs(p.x) < 0.28 && p.y >= -0.26 && p.y <= 0.10) {
      outColor = vec4(0.82, 0.60, 0.26, 1.0);
      return;
    }
    if (body < 0.75 || neck < 0.55 || ears) {
      outColor = vec4(vec3(0.56, 0.53, 0.50) * (0.95 - p.y * 0.18), 1.0);
      return;
    }
    discard;
  }

  if (v_kind > 10.5 && v_kind < 11.5) {
    // Kind 7: Procedural isometric nation architecture for all 32 building types.
    // v_dir selects the nation palette (0 Roman, 1 Viking, 2 Nubian, 3 Asian);
    // v_variant selects the building kind silhouette category.
    vec3 wall;
    vec3 roof;
    vec3 trim;
    if (v_dir < 0.5) {
      wall = vec3(0.81, 0.77, 0.67);
      roof = vec3(0.69, 0.23, 0.15);
      trim = vec3(0.89, 0.74, 0.32);
    } else if (v_dir < 1.5) {
      wall = vec3(0.49, 0.42, 0.32);
      roof = vec3(0.26, 0.36, 0.47);
      trim = vec3(0.77, 0.66, 0.46);
    } else if (v_dir < 2.5) {
      wall = vec3(0.83, 0.69, 0.46);
      roof = vec3(0.62, 0.38, 0.21);
      trim = vec3(0.37, 0.61, 0.59);
    } else {
      wall = vec3(0.74, 0.67, 0.54);
      roof = vec3(0.22, 0.40, 0.31);
      trim = vec3(0.84, 0.62, 0.25);
    }

    float sideShade = p.x < 0.0 ? 1.08 : 0.82;
    // Shared shadow/base plinth
    if (p.y > 0.78 && abs(p.x) < 0.78) {
      outColor = vec4(0.12, 0.14, 0.10, 0.55);
      return;
    }

    // Tower / military buildings (Barracks=27, Guardhouse=28, Watchtower=29,
    // Fortress=30, ScoutTower=31) and Headquarters/Warehouse/Harbor (0..2).
    bool isTower = v_variant > 26.5 && v_variant < 31.5;
    bool isStorage = v_variant < 2.5;
    bool isMine = v_variant > 16.5 && v_variant < 20.5;
    bool isFarm = v_variant > 8.5 && v_variant < 9.5 || v_variant > 11.5 && v_variant < 13.5 || v_variant > 15.5 && v_variant < 17.5;

    if (isMine) {
      // Timber-framed mine portal with glowing ore hint.
      bool portal = abs(p.x) < 0.62 && p.y > -0.25 && p.y < 0.78;
      if (portal) {
        if (abs(p.x) < 0.40 && p.y > 0.05) {
          outColor = vec4(0.08, 0.07, 0.06, 1.0);
          // ore vein color per mine type
          float vein = smoothstep(0.35, 0.0, abs(p.x) - 0.16 * (p.y - 0.35));
          vec3 ore = v_variant < 17.5 ? vec3(0.10, 0.10, 0.11)
                   : v_variant < 18.5 ? vec3(0.62, 0.34, 0.18)
                   : v_variant < 19.5 ? vec3(0.95, 0.78, 0.22)
                   : vec3(0.82, 0.82, 0.78);
          if (vein > 0.4 && fract(p.y * 21.0 + p.x * 9.0) > 0.55) {
            outColor = vec4(ore, 1.0);
          }
          return;
        }
        vec3 timber = vec3(0.42, 0.28, 0.15) * sideShade;
        outColor = vec4(timber, 1.0);
        return;
      }
      float roofY = -0.58;
      if (p.y > roofY && p.y < -0.15 && abs(p.x) < 0.68 * ((p.y - roofY) / 0.43 + 0.1)) {
        outColor = vec4(roof * 0.9 * sideShade, 1.0);
        return;
      }
      discard;
    }

    if (isTower) {
      float width = v_variant > 29.5 ? 0.66 : (v_variant > 28.5 ? 0.54 : (v_variant > 27.5 ? 0.44 : 0.58));
      float top = v_variant > 30.5 ? -0.58 : -0.30;
      bool body = abs(p.x) < width && p.y > top && p.y < 0.78;
      if (body) {
        float courses = step(0.16, fract(p.y * 10.0)) * 0.06;
        vec3 stone = wall * sideShade + courses;
        if (v_variant > 30.5) {
          // Scout tower open timber lookout platform
          stone = mix(vec3(0.42, 0.30, 0.17), stone, 0.35);
          if (p.y > -0.10 && p.y < 0.18) stone = trim * 0.9;
        }
        if (abs(p.x) < width * 0.22 && p.y > 0.42) {
          stone = vec3(0.20, 0.14, 0.09);
        }
        outColor = vec4(stone, 1.0);
        return;
      }
      // Crenellated top / pointed tower roof
      if (v_variant > 30.5) {
        if (p.y > top - 0.22 && p.y <= top && abs(p.x) < width * 1.35) {
          outColor = vec4(roof * sideShade, 1.0);
          return;
        }
      } else {
        bool battle = p.y > top - 0.20 && p.y <= top && abs(p.x) < width + 0.12;
        bool merlon = p.y > top - 0.20 && p.y <= top - 0.02 && abs(fract(p.x * 7.0) - 0.5) < 0.24;
        if (battle && (merlon || p.y < top - 0.10)) {
          outColor = vec4(wall * 0.92 * sideShade, 1.0);
          return;
        }
        if (p.y > top - 0.50 && p.y <= top - 0.18 && abs(p.x) < width * 1.05) {
          outColor = vec4(roof * sideShade, 1.0);
          return;
        }
      }
      discard;
    }

    if (isStorage) {
      // Keep / warehouse with timbered gate and nation roof.
      bool body = abs(p.x) < 0.76 && p.y > -0.05 && p.y < 0.80;
      if (body) {
        float courses = step(0.15, fract(p.y * 9.0)) * 0.07;
        vec3 stone = wall * sideShade + courses;
        if (abs(p.x) < 0.20 && p.y > 0.30) stone = vec3(0.26, 0.17, 0.10);
        if (v_variant > 1.5 && p.y > 0.55) stone = mix(stone, vec3(0.18, 0.42, 0.62), 0.5);
        outColor = vec4(stone, 1.0);
        return;
      }
      float roofHalfW = 0.84 * ((p.y + 0.82) / 0.77);
      if (p.y >= -0.82 && p.y <= -0.02 && abs(p.x) <= roofHalfW) {
        float shingle = 0.92 + 0.10 * sin(p.y * 36.0 + p.x * 11.0);
        outColor = vec4(roof * shingle * sideShade, 1.0);
        return;
      }
      if (abs(p.x) < 0.06 && p.y > -1.02 && p.y <= -0.72) {
        outColor = vec4(trim, 1.0);
        return;
      }
      discard;
    }

    // Farm / barn or regular production house.
    float wallW = isFarm ? 0.74 : 0.64;
    float wallTop = isFarm ? -0.08 : -0.02;
    if (abs(p.x) < wallW && p.y > wallTop && p.y < 0.78) {
      float timber = step(0.82, fract(p.y * 7.0)) * 0.12;
      vec3 body = wall * sideShade * (1.0 - timber * 0.35);
      if (abs(p.x) < 0.16 && p.y > 0.36) body = vec3(0.24, 0.16, 0.09);
      // Window glints
      if (p.y > 0.10 && p.y < 0.30 && abs(abs(p.x) - 0.36) < 0.10) {
        body = vec3(0.98, 0.86, 0.48);
      }
      outColor = vec4(body, 1.0);
      return;
    }
    float roofTop = isFarm ? -0.76 : -0.66;
    float roofHalfW2 = (wallW + 0.06) * ((p.y - roofTop) / (wallTop - roofTop + 0.05));
    if (p.y >= roofTop && p.y <= wallTop + 0.04 && abs(p.x) <= roofHalfW2) {
      float shingle = 0.92 + 0.10 * sin(p.y * 34.0 + p.x * 13.0);
      vec3 roofCol = roof * shingle * sideShade;
      if (v_dir > 2.5) {
        // Asian curved pagoda eaves
        float curve = 0.10 * sin((p.y - roofTop) * 9.0);
        roofCol *= 0.92 + 0.12 * cos(p.x * 10.0 + curve);
      }
      outColor = vec4(roofCol, 1.0);
      return;
    }
    // Chimney
    if (abs(p.x - wallW * 0.55) < 0.09 && p.y > roofTop - 0.10 && p.y < roofTop + 0.22) {
      outColor = vec4(mix(wall, roof, 0.35), 1.0);
      return;
    }
    discard;
  }

  if (v_kind > 11.5 && v_kind < 12.5) {
    // Outdoor settler with role-specific hat/tunic and 6-way facing
    float sway = sin(u_timeSec * 11.0 + v_variant * 1.7) * (v_variant > 0.5 && v_variant < 8.5 ? 0.07 : 0.02);
    float stride = sin(u_timeSec * 13.0 + v_dir) * 0.10;
    bool legs = (abs(p.x - 0.13 - stride) < 0.08 || abs(p.x + 0.13 + stride) < 0.08) && p.y > 0.42 && p.y < 0.88;
    bool body = abs(p.x - sway) < 0.32 && p.y >= -0.28 && p.y <= 0.46;
    vec2 headP = vec2(p.x - sway * 1.4, p.y + 0.52);
    float head = length(headP * vec2(1.9, 1.9));
    if (legs) {
      outColor = vec4(0.36, 0.25, 0.16, 1.0);
      return;
    }
    if (body) {
      vec3 tunic;
      if (v_variant < 0.5) tunic = vec3(0.80, 0.62, 0.24);       // Planierer
      else if (v_variant < 1.5) tunic = vec3(0.72, 0.44, 0.20);  // Bauarbeiter
      else if (v_variant < 2.5) tunic = vec3(0.24, 0.50, 0.24);  // Förster
      else if (v_variant < 3.5) tunic = vec3(0.48, 0.30, 0.16);  // Holzfäller
      else if (v_variant < 4.5) tunic = vec3(0.78, 0.68, 0.28);  // Bauer
      else if (v_variant < 5.5) tunic = vec3(0.55, 0.55, 0.58);  // Steinmetz
      else if (v_variant < 6.5) tunic = vec3(0.28, 0.48, 0.72);  // Fischer
      else if (v_variant < 7.5) tunic = vec3(0.40, 0.46, 0.24);  // Jäger
      else if (v_variant < 8.5) tunic = vec3(0.46, 0.36, 0.62);  // Geologe
      else tunic = vec3(0.74, 0.30, 0.30);                        // Kundschafter
      outColor = vec4(tunic * (1.0 - p.x * 0.18), 1.0);
      return;
    }
    if (head < 0.54) {
      vec3 hat = v_variant > 8.5 ? vec3(0.78, 0.22, 0.20)
               : (v_variant > 7.5 ? vec3(0.32, 0.26, 0.44)
               : (v_variant > 6.5 ? vec3(0.26, 0.38, 0.24) : vec3(0.68, 0.52, 0.34)));
      if (headP.y < -0.20) {
        outColor = vec4(hat, 1.0);
        return;
      }
      outColor = vec4(0.93, 0.75, 0.58, 1.0);
      return;
    }
    // Tool / work prop silhouette (axe, pickaxe, rod, bow) depending on role
    if (v_variant > 2.5 && v_variant < 3.5 && abs(p.x - 0.42) < 0.07 && p.y > -0.50 && p.y < 0.28) {
      outColor = vec4(0.76, 0.72, 0.68, 1.0);
      return;
    }
    if (v_variant > 4.5 && v_variant < 5.5 && abs(p.x + 0.42) < 0.08 && p.y > -0.46 && p.y < 0.22) {
      outColor = vec4(0.52, 0.52, 0.56, 1.0);
      return;
    }
    if (v_variant > 5.5 && v_variant < 6.5 && abs(p.x + 0.40 - p.y * 0.4) < 0.05 && p.y > -0.72 && p.y < 0.1) {
      outColor = vec4(0.62, 0.48, 0.26, 1.0);
      return;
    }
    discard;
  }

  if (v_kind > 12.5 && v_kind < 13.5) {
    // Four visible construction scaffold stages (v_variant 1..4)
    float stage = v_variant;
    vec3 wood = vec3(0.52, 0.36, 0.19);
    bool poles = abs(abs(p.x) - 0.58) < 0.055 && p.y > -0.20 - stage * 0.14 && p.y < 0.82;
    bool mid = abs(p.x) < 0.60 && abs(p.y - (0.78 - stage * 0.24)) < 0.055;
    bool rafters = stage > 1.5 && p.y > -0.20 - stage * 0.14 && p.y < -0.10 - stage * 0.14 && abs(p.x) < 0.70;
    bool planks = stage > 2.5 && p.y > -0.58 + (4.0 - stage) * 0.10 && p.y < -0.48 + (4.0 - stage) * 0.10 && abs(p.x) < 0.70;
    if (poles || mid || rafters || planks) {
      outColor = vec4(wood * (1.0 - p.y * 0.15), 1.0);
      return;
    }
    if (stage > 3.5 && abs(p.x) < 0.72 && p.y > -0.28 && p.y < 0.12) {
      outColor = vec4(0.82, 0.32, 0.22, 0.85);
      return;
    }
    discard;
  }

  if (v_kind > 13.5 && v_kind < 14.5) {
    // Grain field lifecycle: 0 Gesät, 1 Wachsend, 2 Reif, 3 Abgeerntet
    if (abs(p.x) < 0.90 && abs(p.y) < 0.78) {
      vec3 base = v_variant < 0.5 ? vec3(0.42, 0.30, 0.18)
                : (v_variant < 1.5 ? vec3(0.34, 0.52, 0.22)
                : (v_variant < 2.5 ? vec3(0.82, 0.68, 0.24) : vec3(0.56, 0.46, 0.28)));
      float rows = step(0.5, fract(p.x * 8.0 + p.y * 2.0)) * 0.12;
      if (v_variant > 0.5 && v_variant < 2.5) {
        // vertical crop stalks
        float stalk = step(0.62, fract(p.x * 9.0)) * 0.35 * (v_variant < 1.5 ? 0.7 : 1.0);
        base += vec3(stalk * 0.7, stalk, 0.0);
      }
      outColor = vec4(base + rows, 1.0);
      return;
    }
    discard;
  }

  if (v_kind > 14.5 && v_kind < 15.5) {
    // Geologist resource sign: coal black, iron rust, gold yellow, granite white, water blue, empty grey.
    if (abs(p.x) < 0.08 && p.y > -0.20 && p.y < 0.88) {
      outColor = vec4(0.46, 0.32, 0.18, 1.0);
      return;
    }
    if (abs(p.x) < 0.50 && p.y >= -0.72 && p.y <= -0.12) {
      vec3 board = v_variant < 0.5 ? vec3(0.62, 0.62, 0.62)
                 : (v_variant < 1.5 ? vec3(0.10, 0.10, 0.11)
                 : (v_variant < 2.5 ? vec3(0.68, 0.36, 0.18)
                 : (v_variant < 3.5 ? vec3(0.96, 0.78, 0.20)
                 : (v_variant < 4.5 ? vec3(0.88, 0.88, 0.84) : vec3(0.24, 0.60, 0.92)))));
      // Deposit size dots (dir: 0 empty, 1 small, 2 medium, 3 large)
      if (v_dir > 0.5 && abs(p.y + 0.42) < 0.10) {
        float dot = abs(length(vec2(p.x + 0.24, p.y + 0.42)) - 0.07);
        float dot2 = abs(length(vec2(p.x, p.y + 0.42)) - 0.07);
        float dot3 = abs(length(vec2(p.x - 0.24, p.y + 0.42)) - 0.07);
        if (dot < 0.05 || (v_dir > 1.5 && dot2 < 0.05) || (v_dir > 2.5 && dot3 < 0.05)) {
          outColor = vec4(0.08, 0.08, 0.08, 1.0);
          return;
        }
      }
      if (v_dir < 0.5 && abs(p.x) < 0.12 && abs(p.y + 0.42) < 0.02) {
        outColor = vec4(0.20, 0.20, 0.20, 1.0);
        return;
      }
      outColor = vec4(board, 1.0);
      return;
    }
    discard;
  }

  if (v_kind > 15.5 && v_kind < 16.5) {
    // Kind 16: visible border stone obelisk with player-colored band
    float w = v_variant > 2.5 ? 0.42 : (v_variant > 1.5 ? 0.36 : 0.30);
    bool body = abs(p.x) < w && p.y > -0.55 && p.y < 0.86;
    bool cap = p.y >= -0.78 && p.y < -0.48 && abs(p.x) < w * 0.75;
    if (body || cap) {
      vec3 stone = vec3(0.62, 0.64, 0.68) * (p.x < 0.0 ? 1.08 : 0.82);
      if (p.y > 0.20 && p.y < 0.40) {
        vec3 team = v_variant < 1.5 ? vec3(0.86, 0.22, 0.18)
                  : (v_variant < 2.5 ? vec3(0.24, 0.44, 0.88)
                  : (v_variant < 3.5 ? vec3(0.92, 0.74, 0.20) : vec3(0.26, 0.72, 0.42)));
        stone = team;
      }
      outColor = vec4(stone, 1.0);
      return;
    }
    discard;
  }

  if (v_kind > 16.5 && v_kind < 17.5) {
    // Kind 17: burning ruin with animated rising smoke
    float rubble = length(vec2(p.x * 0.80, (p.y - 0.55) * 1.9));
    if (rubble < 0.62) {
      vec3 charred = v_variant > 0.5 ? vec3(0.30, 0.20, 0.15) : vec3(0.25, 0.22, 0.20);
      outColor = vec4(charred * (0.95 - p.y * 0.25), 1.0);
      return;
    }
    // Smoke puffs
    for (int i = 0; i < 3; i++) {
      float fi = float(i);
      float rise = fract(u_timeSec * (0.22 + fi * 0.07) + fi * 0.31);
      vec2 c = vec2(sin(fi * 2.1 + u_timeSec * 0.7) * 0.16, -0.20 - rise * 0.65);
      float r = 0.18 + rise * 0.24;
      float d = length((p - c) * vec2(1.3, 1.0));
      if (d < r) {
        float alpha = (1.0 - rise) * 0.60 * smoothstep(r, r * 0.4, d);
        outColor = vec4(0.20, 0.19, 0.18, alpha);
        return;
      }
    }
    discard;
  }

  if (v_kind > 17.5 && v_kind < 18.5) {
    // Kind 18: crossed swords for an active 1v1 flag duel
    bool blade1 = abs(p.x - p.y) < 0.10 && abs(p.x) < 0.58 && abs(p.y) < 0.58;
    bool blade2 = abs(p.x + p.y) < 0.10 && abs(p.x) < 0.58 && abs(p.y) < 0.58;
    if (blade1 || blade2) {
      vec3 steel = vec3(0.86, 0.88, 0.92) * (1.0 - p.y * 0.15);
      outColor = vec4(steel, 1.0);
      return;
    }
    if (abs(p.x) < 0.11 && abs(p.y + 0.58) < 0.10) {
      outColor = vec4(v_variant < 0.5 ? vec3(0.86, 0.24, 0.20) : vec3(0.24, 0.46, 0.88), 1.0);
      return;
    }
    discard;
  }

  if (v_kind > 18.5 && v_kind < 19.5) {
    // Kind 19: ballistic stone projectile
    float ball = length(p);
    if (ball < 0.72) {
      vec3 stone = vec3(0.46, 0.45, 0.43) * (1.05 - ball * 0.35 - p.y * 0.15);
      outColor = vec4(stone, 1.0);
      return;
    }
    discard;
  }

  if (v_kind > 19.5 && v_kind < 20.5) {
    // Kind 20: frozen ghost building remembered in explored fog of war
    bool tower = v_variant > 26.5 && v_variant < 31.5;
    float w = tower ? 0.42 : 0.62;
    float top = tower ? -0.34 : -0.02;
    bool body = abs(p.x) < w && p.y > top && p.y < 0.78;
    float roofTop = tower ? -0.78 : -0.68;
    float roofHalf = (w + 0.06) * ((p.y - roofTop) / (top - roofTop + 0.05));
    bool roof = p.y >= roofTop && p.y <= top + 0.04 && abs(p.x) <= roofHalf;
    if (body || roof) {
      outColor = vec4(0.50, 0.62, 0.74, 0.55);
      return;
    }
    discard;
  }

  if (v_kind > 20.5 && v_kind < 21.5) {
    // Kind 21: maritime sailing ship / rowboat with hull, mast, sail and team pennant
    bool big = v_variant > 0.5;
    float hullHalf = big ? 0.78 : 0.62;
    float hullY = 0.18;
    float hullDist = length(vec2(p.x / hullHalf, (p.y - hullY) * (big ? 2.1 : 2.7)));
    if (hullDist < 0.82 && p.y > -0.05) {
      vec3 wood = vec3(0.46, 0.29, 0.15) * (1.05 - p.y * 0.25);
      if (p.y > 0.42) wood *= 0.75;
      outColor = vec4(wood, 1.0);
      return;
    }
    // Mast(s)
    bool mast1 = abs(p.x) < 0.055 && p.y > -0.72 && p.y < 0.18;
    bool mast2 = big && abs(p.x - 0.34) < 0.05 && p.y > -0.60 && p.y < 0.18;
    if (mast1 || mast2) {
      outColor = vec4(0.34, 0.23, 0.12, 1.0);
      return;
    }
    // Sails
    bool sail1 = p.x > 0.05 && p.x < 0.42 && p.y > -0.62 && p.y < -0.02 && (p.x - 0.05) < (p.y + 0.62) * 0.72;
    bool sail2 = big && p.x > 0.39 && p.x < 0.72 && p.y > -0.50 && p.y < 0.02 && (p.x - 0.39) < (p.y + 0.50) * 0.66;
    if (sail1 || sail2) {
      vec3 sail = vec3(0.93, 0.91, 0.85) * (1.0 - p.x * 0.15);
      if (p.y > -0.30 && p.y < -0.18) {
        vec3 team = v_owner < 0.5 ? vec3(0.82, 0.22, 0.18)
                  : (v_owner < 1.5 ? vec3(0.24, 0.44, 0.88)
                  : (v_owner < 2.5 ? vec3(0.90, 0.72, 0.20) : vec3(0.26, 0.70, 0.42)));
        sail = team;
      }
      outColor = vec4(sail, 1.0);
      return;
    }
    // Bow wake hint
    if (p.y > 0.55 && p.y < 0.70 && abs(p.x) < hullHalf * 0.9 && fract(p.x * 9.0 + u_timeSec) < 0.45) {
      outColor = vec4(0.72, 0.86, 0.96, 0.85);
      return;
    }
    discard;
  }

  float hull = length((p - vec2(0.0, 0.22)) * vec2(0.95, 2.3));
  if (hull < 0.82 && p.y > -0.05) {
    outColor = vec4(vec3(0.52, 0.34, 0.18) * (1.0 - p.y * 0.2), 1.0);
    return;
  }
  if (abs(p.x) < 0.22 && p.y >= -0.45 && p.y <= 0.05) {
    outColor = vec4(0.22, 0.48, 0.90, 1.0);
    return;
  }
  discard;
}
`;

export interface CanvasSampleStats {
  width: number;
  height: number;
  nonBlackRatio: number;
  distinctBuckets: number;
  checksum: number;
}

export class WebGl2Renderer {
  private readonly gl: WebGL2RenderingContext;
  private readonly terrainProg: WebGLProgram;
  private readonly spriteProg: WebGLProgram;

  private readonly terrainVao: WebGLVertexArrayObject;
  private readonly terrainVbo: WebGLBuffer;
  private terrainVertexCount = 0;

  private readonly roadVao: WebGLVertexArrayObject;
  private readonly roadVbo: WebGLBuffer;
  private roadVertexCount = 0;

  private readonly spriteVao: WebGLVertexArrayObject;
  private readonly spriteQuadVbo: WebGLBuffer;
  private readonly spriteInstVbo: WebGLBuffer;

  private readonly hdBiomeTexArray: WebGLTexture;
  private readonly origIndexedTex: WebGLTexture;
  private readonly origPaletteTex: WebGLTexture;
  private origAtlas: OriginalIndexedAtlasData;
  private origIsImportedLbm = false;
  private originalXbrzMode = false;

  constructor(private readonly canvas: HTMLCanvasElement) {
    const gl = canvas.getContext("webgl2", {
      antialias: true,
      alpha: false,
      preserveDrawingBuffer: true,
    });
    if (!gl) {
      throw new Error("WebGL2 context unavailable");
    }
    this.gl = gl;
    this.terrainProg = compileProgram(gl, TERRAIN_VS, TERRAIN_FS);
    this.spriteProg = compileProgram(gl, SPRITE_VS, SPRITE_FS);

    const tVao = gl.createVertexArray()!;
    const tVbo = gl.createBuffer()!;
    this.configureTerrainVertexLayout(tVao, tVbo);
    this.terrainVao = tVao;
    this.terrainVbo = tVbo;

    const rVao = gl.createVertexArray()!;
    const rVbo = gl.createBuffer()!;
    this.configureTerrainVertexLayout(rVao, rVbo);
    this.roadVao = rVao;
    this.roadVbo = rVbo;

    // Upload 11-layer HD procedural biome TEXTURE_2D_ARRAY
    const hdTex = gl.createTexture()!;
    gl.bindTexture(gl.TEXTURE_2D_ARRAY, hdTex);
    const hdPixels = buildProceduralHdBiomeArray();
    gl.texImage3D(
      gl.TEXTURE_2D_ARRAY,
      0,
      gl.RGBA8,
      BIOME_TEX_SIZE,
      BIOME_TEX_SIZE,
      BIOME_LAYER_COUNT,
      0,
      gl.RGBA,
      gl.UNSIGNED_BYTE,
      hdPixels
    );
    gl.generateMipmap(gl.TEXTURE_2D_ARRAY);
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_WRAP_S, gl.REPEAT);
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_WRAP_T, gl.REPEAT);
    this.hdBiomeTexArray = hdTex;

    // Upload clean-room 256-color indexed retro fallback + dynamic 256x1 CRNG palette texture
    this.origIndexedTex = gl.createTexture()!;
    this.origPaletteTex = gl.createTexture()!;
    this.origAtlas = buildCleanRoomIndexedRetroAtlas();
    this.uploadOriginalIndexedAtlas(this.origAtlas, false);

    // Sprite instanced VAO
    const sVao = gl.createVertexArray()!;
    const sQuad = gl.createBuffer()!;
    const sInst = gl.createBuffer()!;
    gl.bindVertexArray(sVao);

    gl.bindBuffer(gl.ARRAY_BUFFER, sQuad);
    gl.bufferData(
      gl.ARRAY_BUFFER,
      new Float32Array([-1, -1, 1, -1, -1, 1, -1, 1, 1, -1, 1, 1]),
      gl.STATIC_DRAW
    );
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 8, 0);

    gl.bindBuffer(gl.ARRAY_BUFFER, sInst);
    const instStride = 7 * 4;
    gl.enableVertexAttribArray(1);
    gl.vertexAttribPointer(1, 2, gl.FLOAT, false, instStride, 0);
    gl.vertexAttribDivisor(1, 1);

    for (let i = 0; i < 5; i++) {
      const loc = 2 + i;
      gl.enableVertexAttribArray(loc);
      gl.vertexAttribPointer(loc, 1, gl.FLOAT, false, instStride, (2 + i) * 4);
      gl.vertexAttribDivisor(loc, 1);
    }

    gl.bindVertexArray(null);
    this.spriteVao = sVao;
    this.spriteQuadVbo = sQuad;
    this.spriteInstVbo = sInst;
  }

  private configureTerrainVertexLayout(vao: WebGLVertexArrayObject, vbo: WebGLBuffer): void {
    const gl = this.gl;
    const stride = TERRAIN_STRIDE_FLOATS * 4;
    gl.bindVertexArray(vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, vbo);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, stride, 0); // a_pos
    gl.enableVertexAttribArray(1);
    gl.vertexAttribPointer(1, 3, gl.FLOAT, false, stride, 2 * 4); // a_color
    gl.enableVertexAttribArray(2);
    gl.vertexAttribPointer(2, 1, gl.FLOAT, false, stride, 5 * 4); // a_shade
    gl.enableVertexAttribArray(3);
    gl.vertexAttribPointer(3, 1, gl.FLOAT, false, stride, 6 * 4); // a_shadow
    gl.enableVertexAttribArray(4);
    gl.vertexAttribPointer(4, 1, gl.FLOAT, false, stride, 7 * 4); // a_biome
    gl.enableVertexAttribArray(5);
    gl.vertexAttribPointer(5, 1, gl.FLOAT, false, stride, 8 * 4); // a_water
    gl.enableVertexAttribArray(6);
    gl.vertexAttribPointer(6, 1, gl.FLOAT, false, stride, 9 * 4); // a_coastFoam
    gl.enableVertexAttribArray(7);
    gl.vertexAttribPointer(7, 1, gl.FLOAT, false, stride, 10 * 4); // a_fogVis
    gl.enableVertexAttribArray(8);
    gl.vertexAttribPointer(8, 2, gl.FLOAT, false, stride, 11 * 4); // a_uv
    gl.enableVertexAttribArray(9);
    gl.vertexAttribPointer(9, 1, gl.FLOAT, false, stride, 13 * 4); // a_baryId
    gl.bindVertexArray(null);
  }

  public backendName(): string {
    return "webgl2";
  }

  public setOriginalXbrzMode(enabled: boolean): void {
    this.originalXbrzMode = enabled;
  }

  public isOriginalXbrzMode(): boolean {
    return this.originalXbrzMode;
  }

  public hasImportedOriginalTexture(): boolean {
    return this.origIsImportedLbm;
  }

  /** Upload a locally imported `TEX5/6/7.LBM` indexed texture + `CRNG` palette cycling table to GPU! */
  public uploadOriginalIndexedAtlas(
    data: OriginalIndexedAtlasData,
    fromImportedLbm: boolean
  ): void {
    const gl = this.gl;
    this.origAtlas = data;
    this.origIsImportedLbm = fromImportedLbm;

    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    gl.bindTexture(gl.TEXTURE_2D, this.origIndexedTex);
    gl.texImage2D(
      gl.TEXTURE_2D,
      0,
      gl.R8,
      data.width,
      data.height,
      0,
      gl.RED,
      gl.UNSIGNED_BYTE,
      data.pixels
    );
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.REPEAT);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.REPEAT);

    this.refreshCycledPaletteTexture(0);
  }

  private refreshCycledPaletteTexture(timeSec: number): void {
    const gl = this.gl;
    const cycledRgba = evaluateCycledPaletteRgba(
      this.origAtlas.basePaletteRgb,
      this.origAtlas.cycleRanges,
      timeSec
    );
    gl.bindTexture(gl.TEXTURE_2D, this.origPaletteTex);
    gl.texImage2D(
      gl.TEXTURE_2D,
      0,
      gl.RGBA8,
      256,
      1,
      0,
      gl.RGBA,
      gl.UNSIGNED_BYTE,
      cycledRgba
    );
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  }

  public resizeToDisplaySize(): { width: number; height: number } {
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const w = Math.max(1, Math.floor(this.canvas.clientWidth * dpr));
    const h = Math.max(1, Math.floor(this.canvas.clientHeight * dpr));
    if (this.canvas.width !== w || this.canvas.height !== h) {
      this.canvas.width = w;
      this.canvas.height = h;
    }
    this.gl.viewport(0, 0, w, h);
    return { width: w, height: h };
  }

  public uploadTerrain(vertices: Float32Array): void {
    const gl = this.gl;
    gl.bindBuffer(gl.ARRAY_BUFFER, this.terrainVbo);
    gl.bufferData(gl.ARRAY_BUFFER, vertices, gl.STATIC_DRAW);
    this.terrainVertexCount = Math.floor(vertices.length / TERRAIN_STRIDE_FLOATS);
  }

  public uploadRoads(vertices: Float32Array): void {
    const gl = this.gl;
    gl.bindBuffer(gl.ARRAY_BUFFER, this.roadVbo);
    gl.bufferData(gl.ARRAY_BUFFER, vertices, gl.DYNAMIC_DRAW);
    this.roadVertexCount = Math.floor(vertices.length / TERRAIN_STRIDE_FLOATS);
  }

  public renderFrame(
    camCenterX: number,
    camCenterY: number,
    camZoom: number,
    viewportW: number,
    viewportH: number,
    entities: Float32Array,
    timeSec: number
  ): void {
    const gl = this.gl;
    gl.clearColor(0.05, 0.16, 0.31, 1.0);
    gl.clear(gl.COLOR_BUFFER_BIT);

    if (this.originalXbrzMode) {
      this.refreshCycledPaletteTexture(timeSec);
    }

    if (this.terrainVertexCount > 0) {
      gl.useProgram(this.terrainProg);
      gl.uniform2f(gl.getUniformLocation(this.terrainProg, "u_camCenter"), camCenterX, camCenterY);
      gl.uniform1f(gl.getUniformLocation(this.terrainProg, "u_camZoom"), camZoom);
      gl.uniform2f(gl.getUniformLocation(this.terrainProg, "u_viewport"), viewportW, viewportH);
      gl.uniform1f(gl.getUniformLocation(this.terrainProg, "u_timeSec"), timeSec);
      gl.uniform1i(
        gl.getUniformLocation(this.terrainProg, "u_originalXbrzMode"),
        this.originalXbrzMode ? 1 : 0
      );
      gl.uniform2f(
        gl.getUniformLocation(this.terrainProg, "u_origAtlasSize"),
        this.origAtlas.width,
        this.origAtlas.height
      );
      gl.uniform1i(
        gl.getUniformLocation(this.terrainProg, "u_origIsImportedTexLbm"),
        this.origIsImportedLbm ? 1 : 0
      );

      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D_ARRAY, this.hdBiomeTexArray);
      gl.uniform1i(gl.getUniformLocation(this.terrainProg, "u_hdBiomes"), 0);

      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, this.origIndexedTex);
      gl.uniform1i(gl.getUniformLocation(this.terrainProg, "u_origIndexed"), 1);

      gl.activeTexture(gl.TEXTURE2);
      gl.bindTexture(gl.TEXTURE_2D, this.origPaletteTex);
      gl.uniform1i(gl.getUniformLocation(this.terrainProg, "u_origPalette"), 2);

      gl.bindVertexArray(this.terrainVao);
      gl.drawArrays(gl.TRIANGLES, 0, this.terrainVertexCount);

      if (this.roadVertexCount > 0) {
        gl.bindVertexArray(this.roadVao);
        gl.drawArrays(gl.TRIANGLES, 0, this.roadVertexCount);
      }
    }

    const instanceCount = Math.floor(entities.length / 7);
    if (instanceCount > 0) {
      gl.useProgram(this.spriteProg);
      gl.uniform2f(gl.getUniformLocation(this.spriteProg, "u_camCenter"), camCenterX, camCenterY);
      gl.uniform1f(gl.getUniformLocation(this.spriteProg, "u_camZoom"), camZoom);
      gl.uniform2f(gl.getUniformLocation(this.spriteProg, "u_viewport"), viewportW, viewportH);
      gl.uniform1f(gl.getUniformLocation(this.spriteProg, "u_timeSec"), timeSec);

      gl.bindVertexArray(this.spriteVao);
      gl.bindBuffer(gl.ARRAY_BUFFER, this.spriteInstVbo);
      gl.bufferData(gl.ARRAY_BUFFER, entities, gl.DYNAMIC_DRAW);
      gl.drawArraysInstanced(gl.TRIANGLES, 0, 6, instanceCount);
    }

    gl.bindVertexArray(null);
  }

  public sampleCanvasStats(): CanvasSampleStats {
    const gl = this.gl;
    const w = this.canvas.width;
    const h = this.canvas.height;
    const sampleW = Math.min(64, w);
    const sampleH = Math.min(64, h);
    const x0 = Math.floor((w - sampleW) * 0.5);
    const y0 = Math.floor((h - sampleH) * 0.5);
    const pixels = new Uint8Array(sampleW * sampleH * 4);
    gl.readPixels(x0, y0, sampleW, sampleH, gl.RGBA, gl.UNSIGNED_BYTE, pixels);

    let nonBlack = 0;
    let checksum = 2166136261 >>> 0;
    const buckets = new Set<number>();
    const total = sampleW * sampleH;
    for (let i = 0; i < pixels.length; i += 4) {
      const r = pixels[i];
      const g = pixels[i + 1];
      const b = pixels[i + 2];
      if (r + g + b > 15) {
        nonBlack++;
      }
      const bucket = ((r >> 4) << 8) | ((g >> 4) << 4) | (b >> 4);
      buckets.add(bucket);
      checksum = Math.imul(checksum ^ r, 16777619) >>> 0;
      checksum = Math.imul(checksum ^ g, 16777619) >>> 0;
      checksum = Math.imul(checksum ^ b, 16777619) >>> 0;
    }

    return {
      width: w,
      height: h,
      nonBlackRatio: total > 0 ? nonBlack / total : 0,
      distinctBuckets: buckets.size,
      checksum,
    };
  }

  public dispose(): void {
    const gl = this.gl;
    gl.deleteTexture(this.hdBiomeTexArray);
    gl.deleteTexture(this.origIndexedTex);
    gl.deleteTexture(this.origPaletteTex);
    gl.deleteBuffer(this.terrainVbo);
    gl.deleteBuffer(this.roadVbo);
    gl.deleteBuffer(this.spriteQuadVbo);
    gl.deleteBuffer(this.spriteInstVbo);
    gl.deleteVertexArray(this.terrainVao);
    gl.deleteVertexArray(this.roadVao);
    gl.deleteVertexArray(this.spriteVao);
    gl.deleteProgram(this.terrainProg);
    gl.deleteProgram(this.spriteProg);
  }
}

function compileProgram(gl: WebGL2RenderingContext, vsSrc: string, fsSrc: string): WebGLProgram {
  const vs = compileShader(gl, gl.VERTEX_SHADER, vsSrc);
  const fs = compileShader(gl, gl.FRAGMENT_SHADER, fsSrc);
  const prog = gl.createProgram()!;
  gl.attachShader(prog, vs);
  gl.attachShader(prog, fs);
  gl.linkProgram(prog);
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
    const info = gl.getProgramInfoLog(prog);
    throw new Error(`WebGL2 program link error: ${info}`);
  }
  gl.deleteShader(vs);
  gl.deleteShader(fs);
  return prog;
}

function compileShader(gl: WebGL2RenderingContext, type: number, src: string): WebGLShader {
  const sh = gl.createShader(type)!;
  gl.shaderSource(sh, src);
  gl.compileShader(sh);
  if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
    const info = gl.getShaderInfoLog(sh);
    throw new Error(`WebGL2 shader compile error: ${info}`);
  }
  return sh;
}
