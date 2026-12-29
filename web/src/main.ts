import initWasm, {
  WasmGameEngine,
  wasm_golden_10k_hash_hex,
  wasm_run_10k_determinism_benchmark_hex,
} from "./wasm-pkg/s2_wasm.js";
import { CanvasSampleStats, WebGl2Renderer } from "./webgl";

export interface S2DebugApi {
  ready: boolean;
  rendererBackend: () => string;
  run10kBenchmark: () => string;
  golden10kHash: () => string;
  stateHash: () => string;
  tickCount: () => number;
  stepTicks: (count: number) => void;
  placeFlag: (x: number, y: number) => void;
  flagCount: () => number;
  sampleCanvasStats: () => CanvasSampleStats;
}

declare global {
  interface Window {
    __S2_DEBUG__?: S2DebugApi;
  }
}

async function bootstrap(): Promise<void> {
  await initWasm();

  const canvas = document.getElementById("game-canvas") as HTMLCanvasElement | null;
  if (!canvas) {
    throw new Error("Missing #game-canvas");
  }

  const renderer = new WebGl2Renderer(canvas);
  const engine = new WasmGameEngine(64, 64, 0x4c45_5232, 0x5345_5454);

  const syncViewport = () => {
    const { width, height } = renderer.resizeToDisplaySize();
    engine.set_viewport(width, height);
  };
  syncViewport();
  window.addEventListener("resize", syncViewport);

  renderer.uploadTerrain(engine.terrain_vertices());

  const hudTick = document.getElementById("hud-tick")!;
  const hudFlags = document.getElementById("hud-flags")!;
  const hudCursor = document.getElementById("hud-cursor")!;
  const hudHash = document.getElementById("hud-hash")!;

  // Mouse pan, cursor-anchored zoom, and 3D node picking
  let isPanning = false;
  let lastMouseX = 0;
  let lastMouseY = 0;

  canvas.addEventListener("contextmenu", (ev) => ev.preventDefault());
  canvas.addEventListener("mousedown", (ev) => {
    if (ev.button === 2 || ev.button === 1) {
      isPanning = true;
      lastMouseX = ev.clientX;
      lastMouseY = ev.clientY;
    } else if (ev.button === 0) {
      const dpr = canvas.width / Math.max(1, canvas.clientWidth);
      const picked = engine.pick_screen_node(ev.offsetX * dpr, ev.offsetY * dpr);
      engine.place_flag(0, picked[0], picked[1]);
      hudFlags.textContent = `Fahnen: ${engine.flag_count()}`;
    }
  });
  window.addEventListener("mouseup", () => {
    isPanning = false;
  });
  canvas.addEventListener("mousemove", (ev) => {
    const dpr = canvas.width / Math.max(1, canvas.clientWidth);
    if (isPanning) {
      const dx = (ev.clientX - lastMouseX) * dpr;
      const dy = (ev.clientY - lastMouseY) * dpr;
      lastMouseX = ev.clientX;
      lastMouseY = ev.clientY;
      engine.pan_camera(dx, dy);
    }
    const picked = engine.pick_screen_node(ev.offsetX * dpr, ev.offsetY * dpr);
    hudCursor.textContent = `Knoten: (${picked[0]}, ${picked[1]}) · Höhe ${picked[2]}`;
  });
  canvas.addEventListener(
    "wheel",
    (ev) => {
      ev.preventDefault();
      const dpr = canvas.width / Math.max(1, canvas.clientWidth);
      const factor = ev.deltaY < 0 ? 1.12 : 1 / 1.12;
      engine.zoom_at_cursor(ev.offsetX * dpr, ev.offsetY * dpr, factor);
    },
    { passive: false }
  );

  const tickMs = engine.sim_tick_ms();
  let accumulatorMs = 0;
  let lastFrameTime = performance.now();

  const renderNow = (alpha: number, timeSec: number) => {
    const cam = engine.camera_state();
    const entities = engine.entity_instances(alpha);
    renderer.renderFrame(cam[0], cam[1], cam[2], cam[3], cam[4], entities, timeSec);
  };

  // Render initial frame immediately before publishing ready hook
  renderNow(0, 0);
  hudHash.textContent = `Hash: ${engine.state_hash_hex()}`;
  hudFlags.textContent = `Fahnen: ${engine.flag_count()}`;

  window.__S2_DEBUG__ = {
    ready: true,
    rendererBackend: () => renderer.backendName(),
    run10kBenchmark: () => wasm_run_10k_determinism_benchmark_hex(),
    golden10kHash: () => wasm_golden_10k_hash_hex(),
    stateHash: () => engine.state_hash_hex(),
    tickCount: () => engine.tick_count(),
    stepTicks: (count: number) => {
      engine.step_ticks(count);
      renderNow(0, performance.now() * 0.001);
      hudTick.textContent = `Tick: ${engine.tick_count()}`;
      hudFlags.textContent = `Fahnen: ${engine.flag_count()}`;
      hudHash.textContent = `Hash: ${engine.state_hash_hex()}`;
    },
    placeFlag: (x: number, y: number) => {
      engine.place_flag(0, x, y);
      renderNow(0, performance.now() * 0.001);
      hudFlags.textContent = `Fahnen: ${engine.flag_count()}`;
      hudHash.textContent = `Hash: ${engine.state_hash_hex()}`;
    },
    flagCount: () => engine.flag_count(),
    sampleCanvasStats: () => renderer.sampleCanvasStats(),
  };

  const frame = (now: number) => {
    const dt = Math.min(now - lastFrameTime, 250);
    lastFrameTime = now;
    accumulatorMs += dt;

    let stepped = false;
    while (accumulatorMs >= tickMs) {
      engine.step_tick();
      accumulatorMs -= tickMs;
      stepped = true;
    }

    const alpha = accumulatorMs / tickMs;
    renderNow(alpha, now * 0.001);

    if (stepped) {
      hudTick.textContent = `Tick: ${engine.tick_count()}`;
      hudFlags.textContent = `Fahnen: ${engine.flag_count()}`;
      hudHash.textContent = `Hash: ${engine.state_hash_hex()}`;
    }

    requestAnimationFrame(frame);
  };

  requestAnimationFrame(frame);
}

bootstrap().catch((err) => {
  console.error("Failed to bootstrap Die Siedler II HD:", err);
});
