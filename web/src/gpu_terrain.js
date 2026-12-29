// Echter WebGL2 GPU-Dreiecks-Terrain-Renderer (Issues #32 & #33).
// Konsumiert direkt den interleaved Float32Array-Vertexpuffer aus `s2-render::mesh` (9 Floats/Vertex):
//   [world_x, world_y, u, v, terrain_id, shade, visibility, theme_id, elev]
// Rendert pro Kartenknoten exakt die beiden Siedler-2-Dreiecke (T1 rsu + T2 usd)
// mit Gouraud-Hangbeleuchtung, prozeduralen HD-Mikrotexturen, Wasserwellen, Lava-Gluehen & Fog of War.

const VERT_SRC = `#version 300 es
precision highp float;

layout(location = 0) in vec2 a_world_pos;
layout(location = 1) in vec2 a_uv;
layout(location = 2) in vec2 a_terrain_shade;
layout(location = 3) in vec2 a_vis_theme;
layout(location = 4) in float a_elev;

uniform vec2 u_center;
uniform vec2 u_viewport;
uniform float u_zoom;
uniform float u_time;

out vec2 v_world_pos;
out vec2 v_uv;
out float v_terrain_id;
out float v_shade;
out float v_vis;
out float v_theme_id;
out float v_elev;

void main() {
  float sx = (a_world_pos.x - u_center.x) * u_zoom + u_viewport.x * 0.5;
  float sy = (a_world_pos.y - u_center.y) * u_zoom + u_viewport.y * 0.5;
  float ndc_x = (sx / max(1.0, u_viewport.x)) * 2.0 - 1.0;
  float ndc_y = 1.0 - (sy / max(1.0, u_viewport.y)) * 2.0;
  gl_Position = vec4(ndc_x, ndc_y, 0.0, 1.0);
  v_world_pos = a_world_pos;
  v_uv = a_uv;
  v_terrain_id = a_terrain_shade.x;
  v_shade = a_terrain_shade.y;
  v_vis = a_vis_theme.x;
  v_theme_id = a_vis_theme.y;
  v_elev = a_elev;
}
`;

const FRAG_SRC = `#version 300 es
precision highp float;

uniform float u_time;
uniform sampler2D u_local_tex;
uniform float u_has_local_tex;
uniform float u_local_tex_blend;

in vec2 v_world_pos;
in vec2 v_uv;
in float v_terrain_id;
in float v_shade;
in float v_vis;
in float v_theme_id;
in float v_elev;

out vec4 outColor;

float hash2(vec2 p) {
  float h = dot(p, vec2(127.1, 311.7));
  return fract(sin(h) * 43758.5453123);
}

float noise2(vec2 p) {
  vec2 i = floor(p);
  vec2 f = fract(p);
  vec2 s = f * f * (3.0 - 2.0 * f);
  float a = hash2(i);
  float b = hash2(i + vec2(1.0, 0.0));
  float c = hash2(i + vec2(0.0, 1.0));
  float d = hash2(i + vec2(1.0, 1.0));
  return mix(mix(a, b, s.x), mix(c, d, s.x), s.y);
}

float fbm(vec2 p) {
  float v = 0.0;
  v += 0.55 * noise2(p);
  v += 0.30 * noise2(p * 2.13 + vec2(17.3, 9.1));
  v += 0.15 * noise2(p * 4.41 + vec2(3.7, 29.4));
  return v;
}

vec3 baseTerrainColor(int tid, int theme, vec2 wp, float n1, float n2, float n3) {
  // Greenland (0), Wasteland (1), Winter (2)
  if (tid == 0) {
    // Meadow: sattes Gras mit zarten Klee-/Blumen-Sprenkeln
    vec3 c = theme == 2 ? vec3(0.80, 0.88, 0.92)
           : theme == 1 ? vec3(0.47, 0.44, 0.27)
           : vec3(0.33, 0.56, 0.22);
    vec3 lush = theme == 2 ? vec3(0.89, 0.94, 0.98)
              : theme == 1 ? vec3(0.56, 0.49, 0.30)
              : vec3(0.45, 0.67, 0.26);
    vec3 col = mix(c, lush, smoothstep(0.28, 0.78, n1));
    // Feine Grashalm-Textur
    col += (n3 - 0.5) * 0.09;
    return col;
  } else if (tid == 1) {
    // Savannah
    vec3 c = theme == 2 ? vec3(0.71, 0.80, 0.86)
           : theme == 1 ? vec3(0.57, 0.46, 0.28)
           : vec3(0.51, 0.64, 0.27);
    return mix(c * 0.90, c * 1.12, n1) + (n3 - 0.5) * 0.08;
  } else if (tid == 2) {
    // Steppe
    vec3 c = theme == 2 ? vec3(0.61, 0.71, 0.77)
           : theme == 1 ? vec3(0.54, 0.40, 0.25)
           : vec3(0.64, 0.60, 0.33);
    return mix(c * 0.88, c * 1.10, n2) + (n3 - 0.5) * 0.08;
  } else if (tid == 3) {
    // Desert: sanfte Windduenen-Ripples
    float dune = 0.5 + 0.5 * sin(wp.x * 0.14 + wp.y * 0.07 + n1 * 4.5);
    vec3 c = theme == 2 ? vec3(0.85, 0.90, 0.94) : vec3(0.83, 0.73, 0.47);
    return mix(c * 0.90, c * 1.09, dune * 0.65 + n2 * 0.35);
  } else if (tid == 4) {
    // Mountain: geschichtetes Felsgestein mit Rissen, Kantenlicht & schneebedeckten Gipfelkanten (#53)
    float strata = 0.5 + 0.5 * sin(wp.y * 0.24 + n1 * 6.0);
    float crack = smoothstep(0.46, 0.52, abs(n2 - 0.5));
    vec3 rockDark = theme == 2 ? vec3(0.36, 0.42, 0.48) : vec3(0.38, 0.36, 0.34);
    vec3 rockLight = theme == 2 ? vec3(0.58, 0.66, 0.73) : vec3(0.58, 0.55, 0.51);
    vec3 col = mix(rockDark, rockLight, strata * 0.6 + n3 * 0.4);
    col *= mix(0.82, 1.04, crack);
    // Schneebedeckte Gipfelkanten bei hoher Elevation
    float snowLine = smoothstep(14.5, 18.0, v_elev + (n1 - 0.5) * 2.2);
    col = mix(col, vec3(0.92, 0.96, 0.99), snowLine * (theme == 1 ? 0.25 : 0.78));
    return col;
  } else if (tid == 5) {
    // Mountain Meadow
    vec3 c = theme == 2 ? vec3(0.55, 0.66, 0.72) : vec3(0.42, 0.53, 0.29);
    return mix(c * 0.88, c * 1.12, n1) + (n3 - 0.5) * 0.09;
  } else if (tid == 6) {
    // Snow: sanfte blaue Schatten + Glitzern
    float sparkle = smoothstep(0.84, 0.96, n3);
    vec3 col = mix(vec3(0.83, 0.90, 0.96), vec3(0.97, 0.99, 1.0), n1);
    return col + vec3(0.08) * sparkle;
  } else if (tid == 7) {
    // Lava: glimmende Magmarisse auf Basalt
    float flow = fbm(wp * 0.05 + vec2(u_time * 0.25, -u_time * 0.18));
    float pulse = 0.55 + 0.45 * sin(u_time * 2.8 + flow * 9.0);
    vec3 crust = vec3(0.24, 0.11, 0.09);
    vec3 magma = mix(vec3(0.86, 0.22, 0.05), vec3(1.0, 0.72, 0.16), pulse);
    return mix(crust, magma, smoothstep(0.32, 0.68, flow));
  } else if (tid == 8) {
    // Swamp
    vec3 mud = vec3(0.24, 0.30, 0.22);
    vec3 moss = vec3(0.35, 0.46, 0.28);
    return mix(mud, moss, n1) + (n2 - 0.5) * 0.06;
  } else if (tid == 9) {
    // Water: animierte Wellen, Tiefenverlauf & Kaustik-Glanz
    float w1 = sin(wp.x * 0.075 + u_time * 2.1 + n1 * 3.0);
    float w2 = cos(wp.y * 0.105 - u_time * 1.6 + n2 * 2.5);
    float caustic = smoothstep(0.55, 0.98, 0.5 + 0.5 * (w1 * w2));
    vec3 deep = theme == 2 ? vec3(0.09, 0.24, 0.40) : vec3(0.09, 0.31, 0.52);
    vec3 shallow = theme == 2 ? vec3(0.18, 0.43, 0.61) : vec3(0.18, 0.52, 0.73);
    vec3 col = mix(deep, shallow, clamp(n1 * 0.7 + 0.2, 0.0, 1.0));
    col += vec3(0.14, 0.22, 0.25) * caustic;
    return col;
  } else {
    // Coast / Strand mit doppelphasiger Uferbrandung & feuchtem Sandstreifen (#53)
    float waveA = sin(wp.x * 0.09 + wp.y * 0.06 + u_time * 2.4) * 0.5 + 0.5;
    float waveB = sin(wp.x * 0.05 - wp.y * 0.11 - u_time * 1.8 + n1 * 3.0) * 0.5 + 0.5;
    float foam = smoothstep(0.66, 0.94, waveA * 0.65 + waveB * 0.35) * (0.45 + 0.55 * n2);
    float wetBand = smoothstep(9.2, 7.6, v_elev + (n1 - 0.5) * 0.6);
    vec3 sand = theme == 2 ? vec3(0.68, 0.76, 0.82) : vec3(0.84, 0.77, 0.56);
    vec3 wetSand = sand * 0.78;
    vec3 shore = mix(sand * (0.93 + 0.12 * n3), wetSand, wetBand * 0.55);
    return mix(shore, vec3(0.95, 0.98, 1.0), foam * 0.42);
  }
}

void main() {
  if (v_vis < 0.04) {
    // Unentdecktes Gebiet (dunkles warmes Pergament/Schatten)
    float grain = noise2(v_world_pos * 0.09) * 0.04;
    outColor = vec4(vec3(0.075, 0.060, 0.048) + vec3(grain), 1.0);
    return;
  }

  int tid = int(floor(v_terrain_id + 0.5));
  int theme = int(floor(v_theme_id + 0.5));

  float n1 = fbm(v_world_pos * 0.032);
  float n2 = noise2(v_world_pos * 0.11);
  float n3 = noise2(v_world_pos * 0.31);

  vec3 col = baseTerrainColor(tid, theme, v_world_pos, n1, n2, n3);

  // Optionale clientseitige Bindung lokal importierter GFX/TEXTURES/TEX*.LBM-Texturen (#53)
  if (u_has_local_tex > 0.5) {
    vec2 tileUv = fract(v_world_pos / 192.0);
    vec3 texSample = texture(u_local_tex, tileUv).rgb;
    col = mix(col, texSample, clamp(u_local_tex_blend, 0.0, 0.85));
  }

  // Gouraud-Hangbeleuchtung (aus s2-sim Hoehennormalen), bei Wasser & Lava sanfter
  float shadeMul = (tid == 9) ? mix(1.0, v_shade, 0.25)
                 : (tid == 7) ? mix(1.0, v_shade, 0.35)
                 : clamp(v_shade, 0.58, 1.42);
  col *= shadeMul;

  // Subtiler Hoehen-Atmosphärenkontrast fuer bessere Tiefenlesbarkeit
  float elevTint = clamp((v_elev - 10.0) * 0.012, -0.06, 0.09);
  col += vec3(elevTint * 0.7, elevTint * 0.85, elevTint);

  // Sanfter Fog of War fuer erkundete, aktuell nicht sichtbare Bereiche
  if (v_vis < 0.92) {
    float fogMix = clamp((0.92 - v_vis) / 0.88, 0.0, 0.58);
    col = mix(col, vec3(0.11, 0.10, 0.09), fogMix);
  }

  outColor = vec4(clamp(col, 0.0, 1.0), 1.0);
}
`;

function compileShader(gl, type, source) {
  const sh = gl.createShader(type);
  gl.shaderSource(sh, source);
  gl.compileShader(sh);
  if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
    const log = gl.getShaderInfoLog(sh);
    gl.deleteShader(sh);
    throw new Error(`Shader compile error: ${log}`);
  }
  return sh;
}

export class GpuTerrainRenderer {
  constructor() {
    this.canvas = document.createElement("canvas");
    this.gl = null;
    this.program = null;
    this.vao = null;
    this.vbo = null;
    this.uniforms = {};
    this.localTexture = null;
    this.hasLocalTexture = false;
    this.localTextureBlend = 0.58;
    this.localTextureLabel = null;
    this.available = false;
    this.initWebGL2();
  }

  initWebGL2() {
    try {
      const gl = this.canvas.getContext("webgl2", {
        alpha: false,
        antialias: true,
        depth: false,
        powerPreference: "high-performance",
        preserveDrawingBuffer: true,
      });
      if (!gl) return;
      const vs = compileShader(gl, gl.VERTEX_SHADER, VERT_SRC);
      const fs = compileShader(gl, gl.FRAGMENT_SHADER, FRAG_SRC);
      const prog = gl.createProgram();
      gl.attachShader(prog, vs);
      gl.attachShader(prog, fs);
      gl.linkProgram(prog);
      if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
        throw new Error(gl.getProgramInfoLog(prog));
      }
      gl.deleteShader(vs);
      gl.deleteShader(fs);

      const vao = gl.createVertexArray();
      const vbo = gl.createBuffer();
      gl.bindVertexArray(vao);
      gl.bindBuffer(gl.ARRAY_BUFFER, vbo);

      const stride = 9 * 4; // 9 floats = 36 Bytes/Vertex
      gl.enableVertexAttribArray(0);
      gl.vertexAttribPointer(0, 2, gl.FLOAT, false, stride, 0);
      gl.enableVertexAttribArray(1);
      gl.vertexAttribPointer(1, 2, gl.FLOAT, false, stride, 8);
      gl.enableVertexAttribArray(2);
      gl.vertexAttribPointer(2, 2, gl.FLOAT, false, stride, 16);
      gl.enableVertexAttribArray(3);
      gl.vertexAttribPointer(3, 2, gl.FLOAT, false, stride, 24);
      gl.enableVertexAttribArray(4);
      gl.vertexAttribPointer(4, 1, gl.FLOAT, false, stride, 32);

      gl.bindVertexArray(null);

      this.gl = gl;
      this.program = prog;
      this.vao = vao;
      this.vbo = vbo;
      this.uniforms = {
        center: gl.getUniformLocation(prog, "u_center"),
        viewport: gl.getUniformLocation(prog, "u_viewport"),
        zoom: gl.getUniformLocation(prog, "u_zoom"),
        time: gl.getUniformLocation(prog, "u_time"),
        localTex: gl.getUniformLocation(prog, "u_local_tex"),
        hasLocalTex: gl.getUniformLocation(prog, "u_has_local_tex"),
        localTexBlend: gl.getUniformLocation(prog, "u_local_tex_blend"),
      };
      this.available = true;
    } catch {
      this.available = false;
    }
  }

  /**
   * Bindet eine lokal im Browser dekodierte `GFX/TEXTURES/TEX*.LBM`-RGBA-Textur an den WebGL2-Shader (#53).
   */
  setLocalTextureAtlas(rgbaBytes, width, height, label = "TEX.LBM", blend = 0.58) {
    if (!this.available || !this.gl || !rgbaBytes || width <= 0 || height <= 0) {
      return false;
    }
    const gl = this.gl;
    if (!this.localTexture) {
      this.localTexture = gl.createTexture();
    }
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.localTexture);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.REPEAT);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.REPEAT);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    const pixels = rgbaBytes instanceof Uint8Array ? rgbaBytes : new Uint8Array(rgbaBytes);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, width, height, 0, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
    gl.generateMipmap(gl.TEXTURE_2D);
    gl.bindTexture(gl.TEXTURE_2D, null);
    this.hasLocalTexture = true;
    this.localTextureBlend = Math.max(0.1, Math.min(0.85, blend));
    this.localTextureLabel = label;
    return true;
  }

  clearLocalTextureAtlas() {
    this.hasLocalTexture = false;
    this.localTextureLabel = null;
  }

  /**
   * Rendert den Float32Array-Dreiecks-Mesh direkt auf die GPU und liefert das Offscreen-Canvas
   * zum direkten Compositing unter den Y-sortierten HD-Sprites zurueck.
   */
  render(meshF32, camera, timeSec) {
    if (!this.available || !meshF32 || meshF32.length < 27) return null;
    const dpr = camera.dpr || 1;
    const targetW = Math.max(1, Math.round(camera.viewport_w * dpr));
    const targetH = Math.max(1, Math.round(camera.viewport_h * dpr));
    if (this.canvas.width !== targetW || this.canvas.height !== targetH) {
      this.canvas.width = targetW;
      this.canvas.height = targetH;
    }

    const gl = this.gl;
    gl.viewport(0, 0, targetW, targetH);
    gl.clearColor(0.06, 0.14, 0.22, 1.0);
    gl.clear(gl.COLOR_BUFFER_BIT);

    gl.useProgram(this.program);
    gl.uniform2f(this.uniforms.center, camera.center_x, camera.center_y);
    gl.uniform2f(this.uniforms.viewport, camera.viewport_w, camera.viewport_h);
    gl.uniform1f(this.uniforms.zoom, camera.zoom);
    gl.uniform1f(this.uniforms.time, timeSec);
    if (this.hasLocalTexture && this.localTexture) {
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, this.localTexture);
      gl.uniform1i(this.uniforms.localTex, 0);
      gl.uniform1f(this.uniforms.hasLocalTex, 1.0);
      gl.uniform1f(this.uniforms.localTexBlend, this.localTextureBlend);
    } else {
      gl.uniform1f(this.uniforms.hasLocalTex, 0.0);
      gl.uniform1f(this.uniforms.localTexBlend, 0.0);
    }

    gl.bindVertexArray(this.vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.vbo);
    gl.bufferData(gl.ARRAY_BUFFER, meshF32, gl.STREAM_DRAW);
    gl.drawArrays(gl.TRIANGLES, 0, Math.floor(meshF32.length / 9));
    gl.bindVertexArray(null);

    return this.canvas;
  }
}

/**
 * Fallback fuer Umgebungen ohne WebGL2-Kontext (z. B. reiner Software-Modus):
 * Zeichnet exakt dieselben Dreiecke aus `meshF32` (T1 + T2) nahtfrei auf Canvas2D.
 */
const FALLBACK_COLORS = [
  [90, 146, 62],   // 0 meadow
  [132, 164, 72],  // 1 savannah
  [166, 156, 86],  // 2 steppe
  [212, 189, 123], // 3 desert
  [125, 119, 111], // 4 mountain
  [108, 133, 73],  // 5 mountain_meadow
  [238, 245, 250], // 6 snow
  [217, 69, 38],   // 7 lava
  [74, 97, 68],    // 8 swamp
  [36, 108, 158],  // 9 water
  [217, 200, 145], // 10 coast
];

export function drawTerrainMeshCanvas2dFallback(ctx, meshF32, camera, timeSec) {
  if (!meshF32 || meshF32.length < 27) return;
  const w = camera.viewport_w;
  const h = camera.viewport_h;
  const z = camera.zoom;
  const cx = camera.center_x;
  const cy = camera.center_y;

  for (let i = 0; i < meshF32.length; i += 27) {
    const x0 = (meshF32[i] - cx) * z + w * 0.5;
    const y0 = (meshF32[i + 1] - cy) * z + h * 0.5;
    const x1 = (meshF32[i + 9] - cx) * z + w * 0.5;
    const y1 = (meshF32[i + 10] - cy) * z + h * 0.5;
    const x2 = (meshF32[i + 18] - cx) * z + w * 0.5;
    const y2 = (meshF32[i + 19] - cy) * z + h * 0.5;

    const vis = (meshF32[i + 6] + meshF32[i + 15] + meshF32[i + 24]) / 3;
    if (vis < 0.05) {
      ctx.fillStyle = "#14100c";
    } else {
      const tid = Math.max(0, Math.min(10, Math.round(meshF32[i + 4])));
      const shade = (meshF32[i + 5] + meshF32[i + 14] + meshF32[i + 23]) / 3;
      const base = FALLBACK_COLORS[tid];
      let mul = Math.max(0.62, Math.min(1.36, shade));
      if (tid === 9) {
        mul = 0.94 + 0.07 * Math.sin(timeSec * 2.2 + meshF32[i] * 0.05);
      }
      if (vis < 0.85) mul *= 0.62;
      const r = Math.min(255, Math.round(base[0] * mul));
      const g = Math.min(255, Math.round(base[1] * mul));
      const b = Math.min(255, Math.round(base[2] * mul));
      ctx.fillStyle = `rgb(${r},${g},${b})`;
    }

    ctx.beginPath();
    ctx.moveTo(x0, y0);
    ctx.lineTo(x1, y1);
    ctx.lineTo(x2, y2);
    ctx.closePath();
    ctx.fill();
  }
}
