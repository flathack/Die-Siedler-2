/**
 * WebGL2 3D Gouraud-shaded triangle terrain, 9-layer HD/Original xBRZ Sprite Atlas,
 * and Instanced Premultiplied-Alpha Particle Engine for Die Siedler II HD Remake.
 */

import {
  HdSpriteAtlasData,
  SPRITE_ATLAS_ORIG_LAYER,
  SPRITE_ATLAS_SIZE,
  SPRITE_ATLAS_TOTAL_LAYERS,
  buildHdSpriteAtlas,
} from "./hd-sprite-atlas";
import {
  BIOME_LAYER_COUNT,
  BIOME_TEX_SIZE,
  OriginalIndexedAtlasData,
  buildCleanRoomIndexedRetroAtlas,
  buildProceduralHdBiomeArray,
  evaluateCycledPaletteRgba,
} from "./hd-terrain-textures";
import { PARTICLE_INSTANCE_FLOATS } from "./particles";

const TERRAIN_STRIDE_FLOATS = 14;
const SPRITE_STRIDE_FLOATS = 10;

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

  vec3 A = fetchOrigTexel(base + ivec2(-1, -1), size);
  vec3 B = fetchOrigTexel(base + ivec2( 0, -1), size);
  vec3 C = fetchOrigTexel(base + ivec2( 1, -1), size);
  vec3 D = fetchOrigTexel(base + ivec2(-1,  0), size);
  vec3 E = fetchOrigTexel(base + ivec2( 0,  0), size);
  vec3 F = fetchOrigTexel(base + ivec2( 1,  0), size);
  vec3 G = fetchOrigTexel(base + ivec2(-1,  1), size);
  vec3 H = fetchOrigTexel(base + ivec2( 0,  1), size);
  vec3 I = fetchOrigTexel(base + ivec2( 1,  1), size);

  vec3 res = E;

  if (fp.x < 0.5 && fp.y < 0.5) {
    float d_DB = yuvDist(D, B);
    float d_EA = yuvDist(E, A) + yuvDist(E, C) * 0.25 + yuvDist(E, G) * 0.25;
    if (d_DB < 0.16 && d_DB + 0.04 < d_EA) {
      vec3 diag = mix(D, B, 0.5);
      float w = smoothstep(0.35, 0.05, fp.x + fp.y);
      res = mix(res, diag, w * 0.88);
    }
  }
  if (fp.x >= 0.5 && fp.y < 0.5) {
    float d_BF = yuvDist(B, F);
    float d_EC = yuvDist(E, C) + yuvDist(E, A) * 0.25 + yuvDist(E, I) * 0.25;
    if (d_BF < 0.16 && d_BF + 0.04 < d_EC) {
      vec3 diag = mix(B, F, 0.5);
      float w = smoothstep(0.35, 0.05, (1.0 - fp.x) + fp.y);
      res = mix(res, diag, w * 0.88);
    }
  }
  if (fp.x < 0.5 && fp.y >= 0.5) {
    float d_DH = yuvDist(D, H);
    float d_EG = yuvDist(E, G) + yuvDist(E, A) * 0.25 + yuvDist(E, I) * 0.25;
    if (d_DH < 0.16 && d_DH + 0.04 < d_EG) {
      vec3 diag = mix(D, H, 0.5);
      float w = smoothstep(0.35, 0.05, fp.x + (1.0 - fp.y));
      res = mix(res, diag, w * 0.88);
    }
  }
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

  if (biomeIdx >= 20) {
    vec3 roadCol = v_color;
    if (biomeIdx == 21) {
      float cobble = sin(v_worldPos.x * 0.65) * cos(v_worldPos.y * 0.65);
      roadCol += vec3(0.05) * step(0.1, cobble);
    } else if (biomeIdx == 22) {
      float buoy = sin((v_worldPos.x + v_worldPos.y) * 0.25 - u_timeSec * 3.0);
      roadCol += vec3(0.14) * smoothstep(0.6, 0.95, buoy);
    } else {
      float rut = sin(v_uv.x * 9.42) * 0.04;
      roadCol += vec3(rut);
    }
    vec3 litRoad = clamp(roadCol * v_shade * v_shadow * v_fogVis, 0.0, 1.0);
    outColor = vec4(litRoad, 1.0);
    return;
  }

  vec3 surfaceCol;

  if (u_originalXbrzMode == 1) {
    int bClamped = clamp(biomeIdx, 0, 10);
    vec2 subUv = fract(v_uv * 1.35);
    vec2 atlasUv;
    if (u_origIsImportedTexLbm == 1) {
      int cx = bClamped & 3;
      int cy = (bClamped >> 2) & 3;
      atlasUv = (vec2(float(cx), float(cy)) + subUv * 0.88 + 0.06) * 0.25;
    } else {
      int cx = bClamped & 3;
      int cy = bClamped >> 2;
      atlasUv = (vec2(float(cx), float(cy)) + subUv * 0.92 + 0.04) * 0.25;
    }
    float qShade = floor(v_shade * 16.0 + 0.5) / 16.0;
    surfaceCol = sampleOriginalXbrz(atlasUv) * qShade * v_shadow;
  } else {
    float layer = float(clamp(biomeIdx, 0, 10));
    vec2 hdUv = v_uv;
    if (v_water > 0.5) {
      hdUv += vec2(sin(u_timeSec * 0.35 + v_worldPos.y * 0.015), cos(u_timeSec * 0.28 + v_worldPos.x * 0.015)) * 0.06;
    }
    vec3 texSample = texture(u_hdBiomes, vec3(hdUv, layer)).rgb;
    vec3 blended = mix(texSample, v_color * (texSample / max(vec3(0.18), vec3(dot(texSample, vec3(0.333))))), 0.38);

    if (v_water > 0.5) {
      float w1 = sin(v_worldPos.x * 0.062 + u_timeSec * 2.3) * cos(v_worldPos.y * 0.085 - u_timeSec * 1.7);
      float w2 = sin((v_worldPos.x - v_worldPos.y) * 0.11 + u_timeSec * 2.9);
      float glint = smoothstep(0.66, 0.97, w1 * 0.58 + w2 * 0.42);
      blended += vec3(0.03, 0.07, 0.11) * w1 + vec3(0.26, 0.33, 0.39) * glint;

      if (v_coastFoam > 0.04) {
        float shoreDist = clamp(1.0 - v_coastFoam, 0.0, 1.0);
        float surfPhase = fract(shoreDist * 2.4 - u_timeSec * 0.55 + sin(v_worldPos.x * 0.05) * 0.08);
        float breaker1 = smoothstep(0.18, 0.04, abs(surfPhase - 0.25)) * smoothstep(0.05, 0.55, v_coastFoam);
        float breaker2 = smoothstep(0.55, 0.96, v_coastFoam) * (0.65 + 0.35 * sin(u_timeSec * 3.6 + v_worldPos.x * 0.09));
        float foam = clamp(breaker1 * 0.72 + breaker2 * 0.68, 0.0, 0.92);
        blended = mix(blended, vec3(0.91, 0.96, 0.99), foam);
      }
    }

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
layout(location = 2) in vec2 i_drawSize;
layout(location = 3) in float i_anchorY;
layout(location = 4) in float i_layer;
layout(location = 5) in vec3 i_uvRect;
layout(location = 6) in float i_owner;

uniform vec2 u_camCenter;
uniform float u_camZoom;
uniform vec2 u_viewport;

out vec2 v_local01;
out float v_layer;
out vec3 v_uvRect;
out float v_owner;

void main() {
  vec2 offsetWorld = vec2(
    a_quad.x * i_drawSize.x * 0.5,
    (a_quad.y + i_anchorY) * i_drawSize.y * 0.5
  );
  vec2 worldPt = i_worldPos + offsetWorld;
  vec2 screenPx = (worldPt - u_camCenter) * u_camZoom + u_viewport * 0.5;
  vec2 ndc = vec2(
    (screenPx.x / u_viewport.x) * 2.0 - 1.0,
    1.0 - (screenPx.y / u_viewport.y) * 2.0
  );
  gl_Position = vec4(ndc, 0.0, 1.0);
  v_local01 = a_quad * 0.5 + 0.5;
  v_layer = i_layer;
  v_uvRect = i_uvRect;
  v_owner = i_owner;
}
`;

const SPRITE_FS = `#version 300 es
precision highp float;
precision highp sampler2DArray;

in vec2 v_local01;
in float v_layer;
in vec3 v_uvRect;
in float v_owner;

uniform sampler2DArray u_spriteAtlas;
uniform sampler2D u_origSpriteMask;
uniform int u_originalXbrzMode;

out vec4 outColor;

vec3 playerPaletteColor(int p) {
  int idx = ((p % 7) + 7) % 7;
  if (idx == 0) return vec3(0.22, 0.52, 0.96); // Player 0: Blue
  if (idx == 1) return vec3(0.95, 0.78, 0.18); // Player 1: Yellow
  if (idx == 2) return vec3(0.88, 0.22, 0.20); // Player 2: Red
  if (idx == 3) return vec3(0.72, 0.28, 0.86); // Player 3: Purple
  if (idx == 4) return vec3(0.60, 0.62, 0.66); // Player 4: Grey
  if (idx == 5) return vec3(0.22, 0.76, 0.34); // Player 5: Green
  return vec3(0.95, 0.52, 0.16);               // Player 6: Orange
}

float yuvDist4(vec4 a, vec4 b) {
  if (a.a < 0.1 && b.a < 0.1) return 0.0;
  if ((a.a < 0.1) != (b.a < 0.1)) return 2.0;
  vec3 d = a.rgb - b.rgb;
  float y = dot(d, vec3(0.299, 0.587, 0.114));
  float u = dot(d, vec3(-0.147, -0.289, 0.436));
  float v = dot(d, vec3(0.615, -0.515, -0.100));
  return sqrt(y * y * 2.2 + u * u + v * v);
}

vec4 fetchRetroPixel(int layer, vec2 cellMin, float cellSpan, ivec2 pxCoord, int gridRes, bool fromImported) {
  ivec2 clamped = clamp(pxCoord, ivec2(0), ivec2(gridRes - 1));
  vec2 uv = cellMin + (vec2(clamped) + 0.5) / float(gridRes) * cellSpan;
  vec4 c = textureLod(u_spriteAtlas, vec3(uv, float(layer)), 0.0);
  if (!fromImported) {
    // Authentic 1996 6-bit VGA color quantization + crisp binary/shadow alpha
    c.rgb = floor(c.rgb * 24.0 + 0.5) / 24.0;
    c.a = c.a < 0.22 ? 0.0 : (c.a < 0.65 ? 0.44 : 1.0);
  }
  return c;
}

vec4 sampleSpriteXbrz(int hdLayer, vec2 cellMin, float cellSpan, vec2 local01) {
  int gridDim = cellSpan > 0.09 ? 8 : 16;
  int col = clamp(int(floor(cellMin.x * float(gridDim) + 0.5)), 0, gridDim - 1);
  int row = clamp(int(floor(cellMin.y * float(gridDim) + 0.5)), 0, gridDim - 1);
  int cellIdx = row * gridDim + col;

  float hasImported = texelFetch(u_origSpriteMask, ivec2(cellIdx, clamp(hdLayer, 0, 7)), 0).r;
  bool useImported = hasImported > 0.5;
  int targetLayer = useImported ? ${SPRITE_ATLAS_ORIG_LAYER} : hdLayer;
  int retroRes = useImported ? (cellSpan > 0.09 ? 128 : 64) : (cellSpan > 0.09 ? 48 : 32);

  vec2 fpos = local01 * float(retroRes) - 0.5;
  ivec2 base = ivec2(floor(fpos));
  vec2 fp = fract(fpos);

  vec4 A = fetchRetroPixel(targetLayer, cellMin, cellSpan, base + ivec2(-1, -1), retroRes, useImported);
  vec4 B = fetchRetroPixel(targetLayer, cellMin, cellSpan, base + ivec2( 0, -1), retroRes, useImported);
  vec4 C = fetchRetroPixel(targetLayer, cellMin, cellSpan, base + ivec2( 1, -1), retroRes, useImported);
  vec4 D = fetchRetroPixel(targetLayer, cellMin, cellSpan, base + ivec2(-1,  0), retroRes, useImported);
  vec4 E = fetchRetroPixel(targetLayer, cellMin, cellSpan, base + ivec2( 0,  0), retroRes, useImported);
  vec4 F = fetchRetroPixel(targetLayer, cellMin, cellSpan, base + ivec2( 1,  0), retroRes, useImported);
  vec4 G = fetchRetroPixel(targetLayer, cellMin, cellSpan, base + ivec2(-1,  1), retroRes, useImported);
  vec4 H = fetchRetroPixel(targetLayer, cellMin, cellSpan, base + ivec2( 0,  1), retroRes, useImported);
  vec4 I = fetchRetroPixel(targetLayer, cellMin, cellSpan, base + ivec2( 1,  1), retroRes, useImported);

  vec4 res = E;

  if (fp.x < 0.5 && fp.y < 0.5) {
    float d_DB = yuvDist4(D, B);
    float d_EA = yuvDist4(E, A);
    if (d_DB < 0.22 && d_DB + 0.05 < d_EA) {
      float w = smoothstep(0.42, 0.08, fp.x + fp.y);
      res = mix(res, mix(D, B, 0.5), w);
    }
  } else if (fp.x >= 0.5 && fp.y < 0.5) {
    float d_BF = yuvDist4(B, F);
    float d_EC = yuvDist4(E, C);
    if (d_BF < 0.22 && d_BF + 0.05 < d_EC) {
      float w = smoothstep(0.42, 0.08, (1.0 - fp.x) + fp.y);
      res = mix(res, mix(B, F, 0.5), w);
    }
  } else if (fp.x < 0.5 && fp.y >= 0.5) {
    float d_DH = yuvDist4(D, H);
    float d_EG = yuvDist4(E, G);
    if (d_DH < 0.22 && d_DH + 0.05 < d_EG) {
      float w = smoothstep(0.42, 0.08, fp.x + (1.0 - fp.y));
      res = mix(res, mix(D, H, 0.5), w);
    }
  } else {
    float d_FH = yuvDist4(F, H);
    float d_EI = yuvDist4(E, I);
    if (d_FH < 0.22 && d_FH + 0.05 < d_EI) {
      float w = smoothstep(0.42, 0.08, (1.0 - fp.x) + (1.0 - fp.y));
      res = mix(res, mix(F, H, 0.5), w);
    }
  }
  return res;
}

void main() {
  // Inset UV slightly by half a texel so mipmaps never bleed across adjacent atlas cells
  vec2 clampedLocal = clamp(v_local01, vec2(0.006), vec2(0.994));
  int hdLayer = clamp(int(floor(v_layer + 0.5)), 0, 7);
  vec4 tex;

  if (u_originalXbrzMode == 1) {
    tex = sampleSpriteXbrz(hdLayer, v_uvRect.xy, v_uvRect.z, clampedLocal);
  } else {
    vec2 uv = v_uvRect.xy + clampedLocal * v_uvRect.z;
    tex = texture(u_spriteAtlas, vec3(uv, float(hdLayer)));
  }

  if (tex.a < 0.03) {
    discard;
  }

  bool isGhost = v_owner <= -9.5;
  int ownerIdx = isGhost
    ? int(floor(-v_owner - 10.0 + 0.5))
    : int(floor(v_owner + 0.5));

  vec3 rgb = tex.rgb;
  if (isGhost || v_owner >= -0.5) {
    float magentaMask = clamp((min(rgb.r, rgb.b) - rgb.g * 1.8) * 3.5, 0.0, 1.0);
    if (magentaMask > 0.01) {
      float clothLum = clamp((rgb.r + rgb.b) * 0.55, 0.22, 1.15);
      vec3 teamRgb = playerPaletteColor(ownerIdx) * clothLum;
      rgb = mix(rgb, teamRgb, magentaMask);
    }
  }

  float alpha = tex.a;
  if (isGhost) {
    float gray = dot(rgb, vec3(0.299, 0.587, 0.114));
    rgb = mix(vec3(gray) * vec3(0.72, 0.84, 0.98), rgb, 0.25);
    alpha *= 0.62;
  }

  outColor = vec4(clamp(rgb, 0.0, 1.0), alpha);
}
`;

const PARTICLE_VS = `#version 300 es
precision highp float;

layout(location = 0) in vec2 a_quad;
layout(location = 1) in vec2 i_worldPos;
layout(location = 2) in float i_sizePx;
layout(location = 3) in float i_kind;
layout(location = 4) in float i_age01;
layout(location = 5) in float i_angle;
layout(location = 6) in vec3 i_rgb;

uniform vec2 u_camCenter;
uniform float u_camZoom;
uniform vec2 u_viewport;

out vec2 v_local;
out float v_kind;
out float v_age01;
out vec3 v_rgb;

void main() {
  float c = cos(i_angle);
  float s = sin(i_angle);
  vec2 rotQuad = vec2(a_quad.x * c - a_quad.y * s, a_quad.x * s + a_quad.y * c);
  vec2 worldPt = i_worldPos + rotQuad * (i_sizePx * 0.5);
  vec2 screenPx = (worldPt - u_camCenter) * u_camZoom + u_viewport * 0.5;
  vec2 ndc = vec2(
    (screenPx.x / u_viewport.x) * 2.0 - 1.0,
    1.0 - (screenPx.y / u_viewport.y) * 2.0
  );
  gl_Position = vec4(ndc, 0.0, 1.0);
  v_local = a_quad;
  v_kind = i_kind;
  v_age01 = i_age01;
  v_rgb = i_rgb;
}
`;

const PARTICLE_FS = `#version 300 es
precision highp float;

in vec2 v_local;
in float v_kind;
in float v_age01;
in vec3 v_rgb;

out vec4 outColor;

void main() {
  int kind = int(floor(v_kind + 0.5));
  float fade = 1.0 - smoothstep(0.65, 1.0, v_age01);

  if (kind == 0) {
    // Wood chips: crisp rectangular wood splinter with bevel light
    if (abs(v_local.x) > 0.85 || abs(v_local.y) > 0.46) {
      discard;
    }
    float bevel = v_local.y < 0.0 ? 1.12 : 0.84;
    float a = fade * 0.95;
    outColor = vec4(clamp(v_rgb * bevel, 0.0, 1.0) * a, a);
    return;
  }

  float r = length(v_local);
  if (r > 1.0) {
    discard;
  }

  if (kind == 1) {
    // Forge sparks: incandescent emissive additive glow!
    float core = pow(1.0 - r, 2.2) * fade;
    vec3 sparkCol = mix(v_rgb, vec3(1.0, 0.96, 0.82), smoothstep(0.45, 0.0, r));
    outColor = vec4(sparkCol * core * 1.65, core * 0.22);
    return;
  }

  // Stone dust (2), Chimney smoke (3), Ruin smoke (4): soft billowy puff
  float puff = smoothstep(1.0, 0.15, r) * sin(clamp(v_age01, 0.02, 0.98) * 3.14159265);
  float maxAlpha = kind == 2 ? 0.52 : (kind == 3 ? 0.44 : 0.62);
  float a = puff * maxAlpha;
  if (a < 0.01) {
    discard;
  }
  outColor = vec4(v_rgb * a, a);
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
  private readonly particleProg: WebGLProgram;

  private readonly terrainVao: WebGLVertexArrayObject;
  private readonly terrainVbo: WebGLBuffer;
  private terrainVertexCount = 0;

  private readonly roadVao: WebGLVertexArrayObject;
  private readonly roadVbo: WebGLBuffer;
  private roadVertexCount = 0;

  private readonly spriteVao: WebGLVertexArrayObject;
  private readonly spriteQuadVbo: WebGLBuffer;
  private readonly spriteInstVbo: WebGLBuffer;

  private readonly particleVao: WebGLVertexArrayObject;
  private readonly particleInstVbo: WebGLBuffer;

  private readonly hdBiomeTexArray: WebGLTexture;
  private readonly spriteAtlasTexArray: WebGLTexture;
  private readonly origSpriteMaskTex: WebGLTexture;
  private readonly origSpriteMaskBytes = new Uint8Array(256 * 8);
  private importedSpriteSlots = 0;
  private readonly spriteAtlasData: HdSpriteAtlasData;

  private readonly origIndexedTex: WebGLTexture;
  private readonly origPaletteTex: WebGLTexture;
  private origAtlas: OriginalIndexedAtlasData;
  private origIsImportedLbm = false;
  private originalXbrzMode = false;

  constructor(private readonly canvas: HTMLCanvasElement) {
    const gl = canvas.getContext("webgl2", {
      antialias: false,
      alpha: false,
      preserveDrawingBuffer: true,
    });
    if (!gl) {
      throw new Error("WebGL2 context unavailable");
    }
    this.gl = gl;
    this.terrainProg = compileProgram(gl, TERRAIN_VS, TERRAIN_FS);
    this.spriteProg = compileProgram(gl, SPRITE_VS, SPRITE_FS);
    this.particleProg = compileProgram(gl, PARTICLE_VS, PARTICLE_FS);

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

    // 1. Upload 11-layer HD procedural biome TEXTURE_2D_ARRAY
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

    // 2. Upload 9-layer `1024x1024` HD + Original Cache Isometric Sprite Atlas TEXTURE_2D_ARRAY
    this.spriteAtlasData = buildHdSpriteAtlas();
    const sprTex = gl.createTexture()!;
    gl.bindTexture(gl.TEXTURE_2D_ARRAY, sprTex);
    gl.texImage3D(
      gl.TEXTURE_2D_ARRAY,
      0,
      gl.RGBA8,
      SPRITE_ATLAS_SIZE,
      SPRITE_ATLAS_SIZE,
      SPRITE_ATLAS_TOTAL_LAYERS,
      0,
      gl.RGBA,
      gl.UNSIGNED_BYTE,
      this.spriteAtlasData.pixels
    );
    gl.generateMipmap(gl.TEXTURE_2D_ARRAY);
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    this.spriteAtlasTexArray = sprTex;

    // 3. Upload `256 x 8` R8 override mask for imported `.LST` / `.BOB` sprites in Layer 8
    const maskTex = gl.createTexture()!;
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    gl.bindTexture(gl.TEXTURE_2D, maskTex);
    gl.texImage2D(
      gl.TEXTURE_2D,
      0,
      gl.R8,
      256,
      8,
      0,
      gl.RED,
      gl.UNSIGNED_BYTE,
      this.origSpriteMaskBytes
    );
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    this.origSpriteMaskTex = maskTex;

    // 4. Upload clean-room 256-color indexed retro fallback + dynamic 256x1 CRNG palette texture
    this.origIndexedTex = gl.createTexture()!;
    this.origPaletteTex = gl.createTexture()!;
    this.origAtlas = buildCleanRoomIndexedRetroAtlas();
    this.uploadOriginalIndexedAtlas(this.origAtlas, false);

    // 5. Sprite instanced VAO (`10` floats per instance)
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
    const sStride = SPRITE_STRIDE_FLOATS * 4;
    gl.enableVertexAttribArray(1);
    gl.vertexAttribPointer(1, 2, gl.FLOAT, false, sStride, 0); // i_worldPos
    gl.vertexAttribDivisor(1, 1);

    gl.enableVertexAttribArray(2);
    gl.vertexAttribPointer(2, 2, gl.FLOAT, false, sStride, 2 * 4); // i_drawSize
    gl.vertexAttribDivisor(2, 1);

    gl.enableVertexAttribArray(3);
    gl.vertexAttribPointer(3, 1, gl.FLOAT, false, sStride, 4 * 4); // i_anchorY
    gl.vertexAttribDivisor(3, 1);

    gl.enableVertexAttribArray(4);
    gl.vertexAttribPointer(4, 1, gl.FLOAT, false, sStride, 5 * 4); // i_layer
    gl.vertexAttribDivisor(4, 1);

    gl.enableVertexAttribArray(5);
    gl.vertexAttribPointer(5, 3, gl.FLOAT, false, sStride, 6 * 4); // i_uvRect
    gl.vertexAttribDivisor(5, 1);

    gl.enableVertexAttribArray(6);
    gl.vertexAttribPointer(6, 1, gl.FLOAT, false, sStride, 9 * 4); // i_owner
    gl.vertexAttribDivisor(6, 1);

    // 6. Particle instanced VAO (`9` floats per instance, sharing `sQuad`)
    const pVao = gl.createVertexArray()!;
    const pInst = gl.createBuffer()!;
    gl.bindVertexArray(pVao);

    gl.bindBuffer(gl.ARRAY_BUFFER, sQuad);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 8, 0);

    gl.bindBuffer(gl.ARRAY_BUFFER, pInst);
    const pStride = PARTICLE_INSTANCE_FLOATS * 4;
    gl.enableVertexAttribArray(1);
    gl.vertexAttribPointer(1, 2, gl.FLOAT, false, pStride, 0); // i_worldPos
    gl.vertexAttribDivisor(1, 1);

    gl.enableVertexAttribArray(2);
    gl.vertexAttribPointer(2, 1, gl.FLOAT, false, pStride, 2 * 4); // i_sizePx
    gl.vertexAttribDivisor(2, 1);

    gl.enableVertexAttribArray(3);
    gl.vertexAttribPointer(3, 1, gl.FLOAT, false, pStride, 3 * 4); // i_kind
    gl.vertexAttribDivisor(3, 1);

    gl.enableVertexAttribArray(4);
    gl.vertexAttribPointer(4, 1, gl.FLOAT, false, pStride, 4 * 4); // i_age01
    gl.vertexAttribDivisor(4, 1);

    gl.enableVertexAttribArray(5);
    gl.vertexAttribPointer(5, 1, gl.FLOAT, false, pStride, 5 * 4); // i_angle
    gl.vertexAttribDivisor(5, 1);

    gl.enableVertexAttribArray(6);
    gl.vertexAttribPointer(6, 3, gl.FLOAT, false, pStride, 6 * 4); // i_rgb
    gl.vertexAttribDivisor(6, 1);

    gl.bindVertexArray(null);
    this.spriteVao = sVao;
    this.spriteQuadVbo = sQuad;
    this.spriteInstVbo = sInst;
    this.particleVao = pVao;
    this.particleInstVbo = pInst;
  }

  private configureTerrainVertexLayout(vao: WebGLVertexArrayObject, vbo: WebGLBuffer): void {
    const gl = this.gl;
    const stride = TERRAIN_STRIDE_FLOATS * 4;
    gl.bindVertexArray(vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, vbo);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, stride, 0);
    gl.enableVertexAttribArray(1);
    gl.vertexAttribPointer(1, 3, gl.FLOAT, false, stride, 2 * 4);
    gl.enableVertexAttribArray(2);
    gl.vertexAttribPointer(2, 1, gl.FLOAT, false, stride, 5 * 4);
    gl.enableVertexAttribArray(3);
    gl.vertexAttribPointer(3, 1, gl.FLOAT, false, stride, 6 * 4);
    gl.enableVertexAttribArray(4);
    gl.vertexAttribPointer(4, 1, gl.FLOAT, false, stride, 7 * 4);
    gl.enableVertexAttribArray(5);
    gl.vertexAttribPointer(5, 1, gl.FLOAT, false, stride, 8 * 4);
    gl.enableVertexAttribArray(6);
    gl.vertexAttribPointer(6, 1, gl.FLOAT, false, stride, 9 * 4);
    gl.enableVertexAttribArray(7);
    gl.vertexAttribPointer(7, 1, gl.FLOAT, false, stride, 10 * 4);
    gl.enableVertexAttribArray(8);
    gl.vertexAttribPointer(8, 2, gl.FLOAT, false, stride, 11 * 4);
    gl.enableVertexAttribArray(9);
    gl.vertexAttribPointer(9, 1, gl.FLOAT, false, stride, 13 * 4);
    gl.bindVertexArray(null);
  }

  public backendName(): string {
    return "webgl2";
  }

  public getHdSpriteAtlasData(): HdSpriteAtlasData {
    return this.spriteAtlasData;
  }

  public importedOriginalSpriteCount(): number {
    return this.importedSpriteSlots;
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

  /**
   * Blit a decoded original `.LST` or `.BOB` RGBA8 sprite into Layer 8's `(hdLayer, cellIndex)` slot
   * so `Original 1.51 (xBRZ)` mode renders genuine local Gold sprites with dynamic player colors & xBRZ!
   */
  public uploadOriginalSpriteToSlot(
    hdLayer: number,
    cellIndex: number,
    cellPx: 64 | 128,
    spriteW: number,
    spriteH: number,
    rgba: Uint8Array
  ): boolean {
    if (hdLayer < 0 || hdLayer >= 8 || spriteW <= 0 || spriteH <= 0) {
      return false;
    }
    const grid = SPRITE_ATLAS_SIZE / cellPx;
    const maxCells = grid * grid;
    if (cellIndex < 0 || cellIndex >= maxCells) {
      return false;
    }

    const cellBuf = new Uint8Array(cellPx * cellPx * 4);
    const copyW = Math.min(cellPx, spriteW);
    const copyH = Math.min(cellPx, spriteH);
    const dstX0 = Math.floor((cellPx - copyW) * 0.5);
    const dstY0 = Math.max(0, cellPx - copyH - 4);
    const srcX0 = Math.floor((spriteW - copyW) * 0.5);
    const srcY0 = Math.floor((spriteH - copyH) * 0.5);

    for (let y = 0; y < copyH; y++) {
      for (let x = 0; x < copyW; x++) {
        const si = ((srcY0 + y) * spriteW + (srcX0 + x)) * 4;
        const di = ((dstY0 + y) * cellPx + (dstX0 + x)) * 4;
        cellBuf[di] = rgba[si];
        cellBuf[di + 1] = rgba[si + 1];
        cellBuf[di + 2] = rgba[si + 2];
        cellBuf[di + 3] = rgba[si + 3];
      }
    }

    const col = cellIndex % grid;
    const row = Math.floor(cellIndex / grid);
    const gl = this.gl;
    gl.bindTexture(gl.TEXTURE_2D_ARRAY, this.spriteAtlasTexArray);
    gl.texSubImage3D(
      gl.TEXTURE_2D_ARRAY,
      0,
      col * cellPx,
      row * cellPx,
      SPRITE_ATLAS_ORIG_LAYER,
      cellPx,
      cellPx,
      1,
      gl.RGBA,
      gl.UNSIGNED_BYTE,
      cellBuf
    );

    const maskOffset = hdLayer * 256 + cellIndex;
    if (this.origSpriteMaskBytes[maskOffset] === 0) {
      this.origSpriteMaskBytes[maskOffset] = 255;
      this.importedSpriteSlots++;
    }
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    gl.bindTexture(gl.TEXTURE_2D, this.origSpriteMaskTex);
    gl.texSubImage2D(
      gl.TEXTURE_2D,
      0,
      0,
      0,
      256,
      8,
      gl.RED,
      gl.UNSIGNED_BYTE,
      this.origSpriteMaskBytes
    );
    return true;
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
    timeSec: number,
    particles?: Float32Array
  ): void {
    const gl = this.gl;
    gl.disable(gl.BLEND);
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

    const instanceCount = Math.floor(entities.length / SPRITE_STRIDE_FLOATS);
    if (instanceCount > 0) {
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);

      gl.useProgram(this.spriteProg);
      gl.uniform2f(gl.getUniformLocation(this.spriteProg, "u_camCenter"), camCenterX, camCenterY);
      gl.uniform1f(gl.getUniformLocation(this.spriteProg, "u_camZoom"), camZoom);
      gl.uniform2f(gl.getUniformLocation(this.spriteProg, "u_viewport"), viewportW, viewportH);
      gl.uniform1i(
        gl.getUniformLocation(this.spriteProg, "u_originalXbrzMode"),
        this.originalXbrzMode ? 1 : 0
      );

      gl.activeTexture(gl.TEXTURE3);
      gl.bindTexture(gl.TEXTURE_2D_ARRAY, this.spriteAtlasTexArray);
      gl.uniform1i(gl.getUniformLocation(this.spriteProg, "u_spriteAtlas"), 3);

      gl.activeTexture(gl.TEXTURE4);
      gl.bindTexture(gl.TEXTURE_2D, this.origSpriteMaskTex);
      gl.uniform1i(gl.getUniformLocation(this.spriteProg, "u_origSpriteMask"), 4);

      gl.bindVertexArray(this.spriteVao);
      gl.bindBuffer(gl.ARRAY_BUFFER, this.spriteInstVbo);
      gl.bufferData(gl.ARRAY_BUFFER, entities, gl.DYNAMIC_DRAW);
      gl.drawArraysInstanced(gl.TRIANGLES, 0, 6, instanceCount);
    }

    const particleCount = particles
      ? Math.floor(particles.length / PARTICLE_INSTANCE_FLOATS)
      : 0;
    if (particles && particleCount > 0) {
      gl.enable(gl.BLEND);
      // Premultiplied alpha allows opaque wood chips, soft smoke & additive sparks in 1 draw call!
      gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);

      gl.useProgram(this.particleProg);
      gl.uniform2f(gl.getUniformLocation(this.particleProg, "u_camCenter"), camCenterX, camCenterY);
      gl.uniform1f(gl.getUniformLocation(this.particleProg, "u_camZoom"), camZoom);
      gl.uniform2f(gl.getUniformLocation(this.particleProg, "u_viewport"), viewportW, viewportH);

      gl.bindVertexArray(this.particleVao);
      gl.bindBuffer(gl.ARRAY_BUFFER, this.particleInstVbo);
      gl.bufferData(gl.ARRAY_BUFFER, particles, gl.DYNAMIC_DRAW);
      gl.drawArraysInstanced(gl.TRIANGLES, 0, 6, particleCount);
    }

    gl.disable(gl.BLEND);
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
    gl.deleteTexture(this.spriteAtlasTexArray);
    gl.deleteTexture(this.origSpriteMaskTex);
    gl.deleteTexture(this.origIndexedTex);
    gl.deleteTexture(this.origPaletteTex);
    gl.deleteBuffer(this.terrainVbo);
    gl.deleteBuffer(this.roadVbo);
    gl.deleteBuffer(this.spriteQuadVbo);
    gl.deleteBuffer(this.spriteInstVbo);
    gl.deleteBuffer(this.particleInstVbo);
    gl.deleteVertexArray(this.terrainVao);
    gl.deleteVertexArray(this.roadVao);
    gl.deleteVertexArray(this.spriteVao);
    gl.deleteVertexArray(this.particleVao);
    gl.deleteProgram(this.terrainProg);
    gl.deleteProgram(this.spriteProg);
    gl.deleteProgram(this.particleProg);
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
