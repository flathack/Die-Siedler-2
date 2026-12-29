import { LocalAssetManifest, LocalGoldAssetStore } from "./asset-store";
import initWasm, {
  WasmGameEngine,
  wasm_build_clean_wld_sample,
  wasm_golden_10k_hash_hex,
  wasm_inspect_asset_bytes,
  wasm_run_10k_determinism_benchmark_hex,
} from "./wasm-pkg/s2_wasm.js";
import { CanvasSampleStats, WebGl2Renderer } from "./webgl";

export type GraphicsMode = "hd" | "original-xbrz";

const SITE_LABELS = [
  "Kein Bauplatz",
  "Fahnenplatz",
  "Bergwerkplatz",
  "Hüttenplatz",
  "Hausplatz",
  "Burgplatz",
  "Hafenplatz",
] as const;

export interface SiteSummary {
  none: number;
  flag: number;
  mine: number;
  hut: number;
  house: number;
  castle: number;
  harbor: number;
}

export interface S2DebugApi {
  ready: boolean;
  rendererBackend: () => string;
  graphicsMode: () => GraphicsMode;
  toggleGraphicsMode: () => GraphicsMode;
  showBuildingSites: () => boolean;
  toggleBuildingSites: () => boolean;
  siteSummary: () => SiteSummary;
  nodeSite: (x: number, y: number) => number;
  run10kBenchmark: () => string;
  golden10kHash: () => string;
  stateHash: () => string;
  tickCount: () => number;
  mapTitle: () => string;
  mapSize: () => { width: number; height: number };
  stepTicks: (count: number) => void;
  placeFlag: (x: number, y: number) => void;
  flagCount: () => number;
  sampleCanvasStats: () => CanvasSampleStats;
  buildSampleWld: (title: string, width: number, height: number) => Uint8Array;
  importLocalAssets: (
    entries: Array<{ path: string; bytes: Uint8Array }>
  ) => Promise<LocalAssetManifest>;
  loadImportedMap: (path: string) => Promise<string>;
  getAssetManifest: () => Promise<LocalAssetManifest>;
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
  let engine = new WasmGameEngine(64, 64, 0x4c45_5232, 0x5345_5454);
  const assetStore = new LocalGoldAssetStore((name, bytes) =>
    wasm_inspect_asset_bytes(name, bytes)
  );

  let gfxMode: GraphicsMode = "hd";
  let showSites = false;

  const syncViewport = () => {
    const { width, height } = renderer.resizeToDisplaySize();
    engine.set_viewport(width, height);
  };
  syncViewport();
  window.addEventListener("resize", syncViewport);

  renderer.uploadTerrain(engine.terrain_vertices());

  const hudMapTitle = document.getElementById("hud-map-title")!;
  const hudMapSelect = document.getElementById("hud-map-select") as HTMLSelectElement;
  const btnSites = document.getElementById("btn-sites") as HTMLButtonElement;
  const btnGfxMode = document.getElementById("btn-gfx-mode") as HTMLButtonElement;
  const folderInput = document.getElementById("gold-folder-input") as HTMLInputElement;
  const hudAssets = document.getElementById("hud-assets")!;
  const hudTick = document.getElementById("hud-tick")!;
  const hudFlags = document.getElementById("hud-flags")!;
  const hudCursor = document.getElementById("hud-cursor")!;
  const hudHash = document.getElementById("hud-hash")!;

  const syncHudText = () => {
    hudMapTitle.textContent = engine.map_title();
    hudTick.textContent = `Tick: ${engine.tick_count()}`;
    hudFlags.textContent = `Fahnen: ${engine.flag_count()}`;
    hudHash.textContent = `Hash: ${engine.state_hash_hex()}`;
  };

  const setBuildingSitesVisible = (visible: boolean) => {
    showSites = visible;
    engine.set_show_building_sites(showSites);
    btnSites.textContent = showSites ? "Bauplätze: Ein" : "Bauplätze: Aus";
  };

  const refreshManifestUi = async (): Promise<LocalAssetManifest> => {
    const manifest = await assetStore.getManifest();
    while (hudMapSelect.options.length > 1) {
      hudMapSelect.remove(1);
    }
    for (const m of manifest.maps) {
      const opt = document.createElement("option");
      opt.value = m.path;
      opt.textContent = `${m.title} (${m.path.split("/").pop()})`;
      hudMapSelect.appendChild(opt);
    }
    if (manifest.totalFiles > 0) {
      hudAssets.textContent = `Lokal: ${manifest.maps.length} Karten / ${manifest.totalFiles} Dateien`;
    } else {
      hudAssets.textContent = "Assets: Standalone";
    }
    return manifest;
  };

  await refreshManifestUi();

  const loadMapFromStore = async (path: string): Promise<string> => {
    if (path === "__standalone__") {
      engine = new WasmGameEngine(64, 64, 0x4c45_5232, 0x5345_5454);
      engine.set_show_building_sites(showSites);
      syncViewport();
      renderer.uploadTerrain(engine.terrain_vertices());
      syncHudText();
      return engine.map_title();
    }
    const bytes = await assetStore.loadAssetBytes(path);
    if (!bytes) {
      throw new Error(`Karte nicht in IndexedDB gefunden: ${path}`);
    }
    const title = engine.load_wld_bytes(bytes, 0x1510_1996);
    engine.set_show_building_sites(showSites);
    renderer.uploadTerrain(engine.terrain_vertices());
    hudMapSelect.value = path;
    syncHudText();
    return title;
  };

  hudMapSelect.addEventListener("change", () => {
    void loadMapFromStore(hudMapSelect.value);
  });

  btnSites.addEventListener("click", () => {
    setBuildingSitesVisible(!showSites);
    renderNow(0, performance.now() * 0.001);
  });

  // Original Settlers II shortcut: Spacebar toggles building-site symbols!
  window.addEventListener("keydown", (ev) => {
    if (ev.code === "Space" && document.activeElement?.tagName !== "SELECT") {
      ev.preventDefault();
      setBuildingSitesVisible(!showSites);
      renderNow(0, performance.now() * 0.001);
    }
  });

  btnGfxMode.addEventListener("click", () => {
    gfxMode = gfxMode === "hd" ? "original-xbrz" : "hd";
    btnGfxMode.textContent =
      gfxMode === "hd" ? "Grafik: HD Remaster" : "Grafik: Original 1.51 (xBRZ)";
  });

  folderInput.addEventListener("change", async () => {
    if (folderInput.files && folderInput.files.length > 0) {
      const manifest = await assetStore.importFileList(folderInput.files);
      await refreshManifestUi();
      if (manifest.maps.length > 0) {
        await loadMapFromStore(manifest.maps[0].path);
      }
    }
  });

  window.addEventListener("dragover", (ev) => ev.preventDefault());
  window.addEventListener("drop", async (ev) => {
    ev.preventDefault();
    if (ev.dataTransfer?.files && ev.dataTransfer.files.length > 0) {
      const manifest = await assetStore.importFileList(ev.dataTransfer.files);
      await refreshManifestUi();
      if (manifest.maps.length > 0) {
        await loadMapFromStore(manifest.maps[0].path);
      }
    }
  });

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
    const siteLabel = SITE_LABELS[picked[3]] ?? "Kein Bauplatz";
    hudCursor.textContent = `Knoten: (${picked[0]}, ${picked[1]}) · Höhe ${picked[2]} · ${siteLabel}`;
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

  renderNow(0, 0);
  syncHudText();

  const readSiteSummary = (): SiteSummary => {
    const c = engine.site_counts();
    return {
      none: c[0],
      flag: c[1],
      mine: c[2],
      hut: c[3],
      house: c[4],
      castle: c[5],
      harbor: c[6],
    };
  };

  window.__S2_DEBUG__ = {
    ready: true,
    rendererBackend: () => renderer.backendName(),
    graphicsMode: () => gfxMode,
    toggleGraphicsMode: () => {
      btnGfxMode.click();
      return gfxMode;
    },
    showBuildingSites: () => engine.show_building_sites(),
    toggleBuildingSites: () => {
      setBuildingSitesVisible(!showSites);
      renderNow(0, performance.now() * 0.001);
      return showSites;
    },
    siteSummary: readSiteSummary,
    nodeSite: (x: number, y: number) => engine.node_site(x, y),
    run10kBenchmark: () => wasm_run_10k_determinism_benchmark_hex(),
    golden10kHash: () => wasm_golden_10k_hash_hex(),
    stateHash: () => engine.state_hash_hex(),
    tickCount: () => engine.tick_count(),
    mapTitle: () => engine.map_title(),
    mapSize: () => ({ width: engine.map_width(), height: engine.map_height() }),
    stepTicks: (count: number) => {
      engine.step_ticks(count);
      renderNow(0, performance.now() * 0.001);
      syncHudText();
    },
    placeFlag: (x: number, y: number) => {
      engine.place_flag(0, x, y);
      renderNow(0, performance.now() * 0.001);
      syncHudText();
    },
    flagCount: () => engine.flag_count(),
    sampleCanvasStats: () => renderer.sampleCanvasStats(),
    buildSampleWld: (title: string, width: number, height: number) =>
      wasm_build_clean_wld_sample(title, width, height),
    importLocalAssets: async (entries) => {
      const m = await assetStore.importFiles(entries);
      await refreshManifestUi();
      return m;
    },
    loadImportedMap: async (path: string) => {
      const title = await loadMapFromStore(path);
      renderNow(0, performance.now() * 0.001);
      return title;
    },
    getAssetManifest: () => assetStore.getManifest(),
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
      syncHudText();
    }

    requestAnimationFrame(frame);
  };

  requestAnimationFrame(frame);
}

bootstrap().catch((err) => {
  console.error("Failed to bootstrap Die Siedler II HD:", err);
});
