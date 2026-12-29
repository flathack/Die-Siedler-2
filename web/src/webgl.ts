/**
 * WebGL2 3D Gouraud-shaded triangle terrain and isometric HD sprite renderer.
 */

const TERRAIN_VS = `#version 300 es
precision highp float;

layout(location = 0) in vec2 a_pos;
layout(location = 1) in vec3 a_color;
layout(location = 2) in float a_shade;
layout(location = 3) in float a_biome;
layout(location = 4) in float a_water;
layout(location = 5) in vec2 a_uv;

uniform vec2 u_camCenter;
uniform float u_camZoom;
uniform vec2 u_viewport;

out vec3 v_color;
out float v_shade;
out float v_biome;
out float v_water;
out vec2 v_uv;
out vec2 v_worldPos;

void main() {
  vec2 screenPx = (a_pos - u_camCenter) * u_camZoom + u_viewport * 0.5;
  vec2 ndc = vec2(
    (screenPx.x / u_viewport.x) * 2.0 - 1.0,
    1.0 - (screenPx.y / u_viewport.y) * 2.0
  );
  gl_Position = vec4(ndc, 0.0, 1.0);
  v_color = a_color;
  v_shade = a_shade;
  v_biome = a_biome;
  v_water = a_water;
  v_uv = a_uv;
  v_worldPos = a_pos;
}
`;

const TERRAIN_FS = `#version 300 es
precision highp float;

in vec3 v_color;
in float v_shade;
in float v_biome;
in float v_water;
in vec2 v_uv;
in vec2 v_worldPos;

uniform float u_timeSec;

out vec4 outColor;

float hash21(vec2 p) {
  p = fract(p * vec2(123.34, 456.21));
  p += dot(p, p + 45.32);
  return fract(p.x * p.y);
}

float valueNoise(vec2 p) {
  vec2 i = floor(p);
  vec2 f = fract(p);
  vec2 u = f * f * (3.0 - 2.0 * f);
  float a = hash21(i);
  float b = hash21(i + vec2(1.0, 0.0));
  float c = hash21(i + vec2(0.0, 1.0));
  float d = hash21(i + vec2(1.0, 1.0));
  return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

void main() {
  // Procedural HD micro-texture detail (grass blades, rock strata, snow sparkle, sand grain)
  float n1 = valueNoise(v_worldPos * 0.085);
  float n2 = valueNoise(v_worldPos * 0.27);
  float micro = (n1 * 0.65 + n2 * 0.35 - 0.5) * 0.22;

  vec3 col = v_color + vec3(micro * 0.85, micro, micro * 0.65);

  if (v_water > 0.5) {
    float wave1 = sin(v_worldPos.x * 0.065 + u_timeSec * 2.4) * cos(v_worldPos.y * 0.09 - u_timeSec * 1.8);
    float wave2 = sin((v_worldPos.x + v_worldPos.y) * 0.12 - u_timeSec * 3.1);
    float crest = smoothstep(0.55, 0.95, wave1 * 0.6 + wave2 * 0.4);
    col = v_color + vec3(0.04, 0.08, 0.12) * wave1 + vec3(0.28, 0.34, 0.38) * crest;
  }

  // Subtle triangle edge relief reminiscent of classic Blue Byte Gouraud facetting
  float edgeDist = min(min(v_uv.x, 1.0 - v_uv.x), v_uv.y);
  float facet = 0.97 + 0.03 * smoothstep(0.0, 0.15, edgeDist);

  vec3 lit = clamp(col * v_shade * facet, 0.0, 1.0);
  outColor = vec4(lit, 1.0);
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
    // Headquarters footprint
    sizePx = vec2(84.0, 76.0) * i_scale;
  } else if (i_kind > 3.5 && i_kind < 4.5) {
    // Roaming critter footprint
    sizePx = vec2(18.0, 14.0) * i_scale;
  } else if (i_kind > 4.5 && i_kind < 5.5) {
    // Granite boulder outcrop
    sizePx = vec2(30.0, 26.0) * i_scale;
  } else if (i_kind > 5.5 && i_kind < 6.5) {
    // Building site overlay symbol centered on vertex
    sizePx = vec2(22.0, 22.0) * i_scale;
  } else if (i_kind > 6.5 && i_kind < 7.5) {
    // Flag ware bundle
    sizePx = vec2(12.0, 10.0) * i_scale;
  } else if (i_kind > 7.5 && i_kind < 8.5) {
    // Settler Carrier
    sizePx = vec2(20.0, 28.0) * i_scale;
  } else if (i_kind > 8.5 && i_kind < 9.5) {
    // Pack Donkey
    sizePx = vec2(24.0, 22.0) * i_scale;
  } else if (i_kind > 9.5) {
    // Rowboat on waterway
    sizePx = vec2(32.0, 20.0) * i_scale;
  }

  // Anchor sprite bottom-center at hex node position (or center for building-site badges)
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
  vec2 p = v_local; // [-1..1, -1..1]

  if (v_kind < 1.5) {
    // Kind 1: Layered isometric conifer/deciduous tree with trunk + ground shadow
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
    // Kind 2: Waving Settlers II road/HQ flag on wooden pole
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
    // Kind 3: Isometric Castle / Headquarters (stone base, timbered keep, shingled gable roof & banner)
    // Isometric stone keep body
    if (abs(p.x) < 0.72 && p.y > -0.05 && p.y < 0.82) {
      float courses = step(0.15, fract(p.y * 9.0)) * 0.08;
      float sideShade = p.x < 0.0 ? 1.06 : 0.82;
      vec3 stone = vec3(0.68, 0.65, 0.59) * sideShade + courses;
      // Timber framing / arched gate
      if (abs(p.x) < 0.16 && p.y > 0.35) {
        stone = vec3(0.28, 0.18, 0.10);
      }
      outColor = vec4(stone, 1.0);
      return;
    }
    // Pitched red-tile (Roman) or slate-timber (Viking) roof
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
    // Kind 4: Animated wild forest critter (deer / rabbit silhouette)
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
    // Kind 5: Layered granite boulder outcrop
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
    // Kind 6: Authentic Settlers II Building-Site Overlay Symbols
    // v_variant: 1=Flag, 2=Mine, 3=Hut, 4=House, 5=Castle, 6=Harbor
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
    // Kind 7: Isometric Ware Bundle stacked at Flag slot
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
    // Kind 8: Settler Carrier with tunic in faction color + carried ware above arms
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
    // Kind 9: Pack Donkey with saddlebags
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

  // Kind 10: Wooden Rowboat with oarsman on Waterway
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

    // Terrain VAO: 10 floats per vertex (40 bytes stride)
    const tVao = gl.createVertexArray()!;
    const tVbo = gl.createBuffer()!;
    gl.bindVertexArray(tVao);
    gl.bindBuffer(gl.ARRAY_BUFFER, tVbo);
    const stride = 10 * 4;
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
    gl.vertexAttribPointer(5, 2, gl.FLOAT, false, stride, 8 * 4);
    gl.bindVertexArray(null);

    this.terrainVao = tVao;
    this.terrainVbo = tVbo;

    // Road 3D ribbon VAO (same 10-float vertex layout)
    const rVao = gl.createVertexArray()!;
    const rVbo = gl.createBuffer()!;
    gl.bindVertexArray(rVao);
    gl.bindBuffer(gl.ARRAY_BUFFER, rVbo);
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
    gl.vertexAttribPointer(5, 2, gl.FLOAT, false, stride, 8 * 4);
    gl.bindVertexArray(null);
    this.roadVao = rVao;
    this.roadVbo = rVbo;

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

  public backendName(): string {
    return "webgl2";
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
    this.terrainVertexCount = Math.floor(vertices.length / 10);
  }

  public uploadRoads(vertices: Float32Array): void {
    const gl = this.gl;
    gl.bindBuffer(gl.ARRAY_BUFFER, this.roadVbo);
    gl.bufferData(gl.ARRAY_BUFFER, vertices, gl.DYNAMIC_DRAW);
    this.roadVertexCount = Math.floor(vertices.length / 10);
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

    // 1. Draw Gouraud terrain mesh
    if (this.terrainVertexCount > 0) {
      gl.useProgram(this.terrainProg);
      gl.uniform2f(gl.getUniformLocation(this.terrainProg, "u_camCenter"), camCenterX, camCenterY);
      gl.uniform1f(gl.getUniformLocation(this.terrainProg, "u_camZoom"), camZoom);
      gl.uniform2f(gl.getUniformLocation(this.terrainProg, "u_viewport"), viewportW, viewportH);
      gl.uniform1f(gl.getUniformLocation(this.terrainProg, "u_timeSec"), timeSec);

      gl.bindVertexArray(this.terrainVao);
      gl.drawArrays(gl.TRIANGLES, 0, this.terrainVertexCount);

      if (this.roadVertexCount > 0) {
        gl.bindVertexArray(this.roadVao);
        gl.drawArrays(gl.TRIANGLES, 0, this.roadVertexCount);
      }
    }

    // 2. Draw sub-tick interpolated isometric sprite instances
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
    }

    return {
      width: w,
      height: h,
      nonBlackRatio: total > 0 ? nonBlack / total : 0,
      distinctBuckets: buckets.size,
    };
  }

  public dispose(): void {
    const gl = this.gl;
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
