import { LocalAssetManifest, LocalGoldAssetStore } from "./asset-store";
import { S2SoundEffect, SpatialAudioEngine, SpatialAudioEventLog } from "./audio";
import { AtlasCoverageReport, verifyHdAtlasCoverage } from "./hd-sprite-atlas";
import { CycleRangeSpec } from "./hd-terrain-textures";
import { ParticleSystem, ParticleTelemetry, S2ParticleCategory } from "./particles";
import initWasm, {
  WasmGameEngine,
  wasm_build_clean_bob_sample,
  wasm_build_clean_lst_sample,
  wasm_build_clean_wld_sample,
  wasm_decode_bob_frame_rgba,
  wasm_decode_iff_indexed_atlas,
  wasm_decode_lst_sprite_rgba,
  wasm_decode_xmidi_json,
  wasm_extract_sound_lst_pcm,
  wasm_golden_10k_hash_hex,
  wasm_ai_golden_hash_hex,
  wasm_inspect_asset_bytes,
  wasm_run_10k_determinism_benchmark_hex,
  wasm_run_ai_determinism_benchmark_hex,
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

export interface NationEconomySummary {
  player: number;
  nation: string;
  style: string;
  buildings: number;
  completed_buildings: number;
  buildings_by_kind: Record<string, number>;
  soldiers: number;
  soldiers_recruited: number;
  produced: Record<string, number>;
  tools_produced: Record<string, number>;
  storage_wares: Record<string, number>;
  storage_professions: Record<string, number>;
}

export interface EconomySummary {
  active: boolean;
  buildings: number;
  completed_buildings: number;
  jobs: number;
  rejected_deliveries: number;
  jobs_created: number;
  deliveries_completed: number;
  nations: NationEconomySummary[];
}

export interface OutdoorAgentSummary {
  id: number;
  player: number;
  role: number;
  role_name: string;
  state: string;
  dir: number;
  current: [number, number];
  next: [number, number];
  goal: [number, number];
  progress_permille: number;
  speed_permille: number;
  work_ticks: number;
}

export interface FieldSummary {
  x: number;
  y: number;
  player: number;
  stage: number;
  stage_name: string;
  ticks_in_stage: number;
}

export interface SignSummary {
  x: number;
  y: number;
  resource: number;
  resource_name: string;
  size: number;
  size_name: string;
}

export interface OutdoorSummary {
  active: boolean;
  agent_count: number;
  agents: OutdoorAgentSummary[];
  fields: FieldSummary[];
  signs: SignSummary[];
  falling_trees: number;
  explored_tiles: number;
  width: number;
  height: number;
  scaffolds: number[];
  stats: {
    trees_planted: number;
    trees_felled: number;
    fields_harvested: number;
    granite_mined: number;
    fish_caught: number;
    wildlife_hunted: number;
    signs_placed: number;
    tiles_revealed: number;
    sites_leveled: number;
  };
}

export interface MilitaryBuildingSummary {
  id: number;
  player: number;
  kind: number;
  kind_name: string;
  x: number;
  y: number;
  soldiers: number;
  garrison: number[];
  gold_supply: boolean;
  is_catapult: boolean;
  ammo: number;
}

export interface DuelSummary {
  id: number;
  attacker: number;
  defender: number;
  target_building: number;
  attacker_pool: number[];
  defender_pool: number[];
  exchanges: number;
  resolved: boolean;
  outcome: string;
}

export interface ShotSummary {
  id: number;
  owner: number;
  target_building: number;
  ticks_left: number;
  total_ticks: number;
  will_hit: boolean;
}

export interface RuinSummary {
  x: number;
  y: number;
  former_owner: number;
  was_headquarters: boolean;
  smoke_ticks_left: number;
}

export interface MilitarySummary {
  active: boolean;
  border_stones: number;
  unknown_tiles: number;
  explored_tiles: number;
  active_tiles: number;
  ghost_buildings: number;
  sliders: Array<{
    defense_ratio: number;
    attack_strength: number;
    occupation_inland: number;
    occupation_border_front: number;
  }>;
  buildings: MilitaryBuildingSummary[];
  duels: DuelSummary[];
  shots: ShotSummary[];
  ruins: RuinSummary[];
  defeated: boolean[];
  promotions: number;
  duels_started: number;
  duels_resolved: number;
  buildings_captured: number;
  buildings_razed: number;
  catapult_shots: number;
  catapult_hits: number;
  catapult_misses: number;
  tick: number;
}

export interface MaritimeHarborSummary {
  building_id: number;
  player: number;
  x: number;
  y: number;
  sea_x: number | null;
  sea_y: number | null;
  boards: number;
  granite: number;
  builders: number;
}

export interface ShipSummary {
  id: number;
  owner: number;
  kind: number;
  kind_name: string;
  x: number;
  y: number;
  next_x: number;
  next_y: number;
  heading: number;
  progress_permille: number;
  docked_harbor: number | null;
  purpose: string;
  cargo_len: number;
  returning: boolean;
}

export interface ExpeditionSummary {
  id: number;
  player: number;
  harbor_id: number;
  state: string;
  boards: number;
  granite: number;
  builder: boolean;
  ship_id: number | null;
  colony_harbor_id: number | null;
  heading: number | null;
  origin_sea_x: number;
  origin_sea_y: number;
}

export interface MaritimeSummary {
  active: boolean;
  ships: ShipSummary[];
  expeditions: ExpeditionSummary[];
  harbors: MaritimeHarborSummary[];
  ships_built: number;
  rowboats_built: number;
  trade_voyages: number;
  wares_delivered: number;
  professions_delivered: number;
  expeditions_started: number;
  colonies_founded: number;
  expeditions_returned: number;
}

export interface S2DebugApi {
  ready: boolean;
  rendererBackend: () => string;
  graphicsMode: () => GraphicsMode;
  toggleGraphicsMode: () => GraphicsMode;
  renderAtTime: (timeSec: number) => CanvasSampleStats;
  zoomAtCursor: (screenX: number, screenY: number, factor: number) => Float32Array;
  pickScreenNode: (screenX: number, screenY: number) => Uint16Array;
  uploadOriginalLbm: (lbmBytes: Uint8Array) => boolean;
  toggleAudio: () => boolean;
  triggerSoundAtNode: (effect: S2SoundEffect, x: number, y: number) => {
    triggered: boolean;
    pan: number;
    gain: number;
  };
  importXmidiBytes: (xmidiBytes: Uint8Array) => boolean;
  audioTelemetry: () => {
    enabled: boolean;
    playedEventsCount: number;
    lastEvent: SpatialAudioEventLog | null;
    pcmLoaded: number;
    xmidiLoaded: number;
  };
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
  placeFlag: (x: number, y: number) => number;
  flagIdAt: (x: number, y: number) => number;
  buildRoadBetween: (fromFlagId: number, toX: number, toY: number, waterway?: boolean) => number;
  buildRoadSteps: (fromFlagId: number, dirs: number[]) => number;
  demolishRoad: (roadId: number) => boolean;
  spawnWareBetweenFlags: (fromFlagId: number, toFlagId: number, wareId: number) => boolean;
  flagCount: () => number;
  roadCount: () => number;
  donkeyRoadCount: () => number;
  deliveredWareCount: () => number;
  startEconomyDemo: () => number;
  economySummary: () => EconomySummary;
  placeBuilding: (player: number, kind: number, x: number, y: number) => void;
  setToolOrder: (player: number, tool: number, desired: number) => boolean;
  setStorageLock: (
    buildingId: number,
    profession: boolean,
    index: number,
    locked: boolean
  ) => boolean;
  setStorageRelease: (
    buildingId: number,
    profession: boolean,
    index: number,
    release: boolean
  ) => boolean;
  startOutdoorDemo: () => number;
  outdoorSummary: () => OutdoorSummary;
  outdoorAgentPositions: (alpha: number) => number[];
  entityInstances: (alpha: number) => Float32Array;
  startMilitaryDemo: () => number;
  militarySummary: () => MilitarySummary;
  setGoldSupply: (buildingId: number, enabled: boolean) => boolean;
  setMilitarySliders: (player: number, slot: number, value: number) => boolean;
  launchAttack: (player: number, targetBuildingId: number) => boolean;
  fireCatapult: (catapultId: number, targetBuildingId: number) => boolean;
  loadCatapultAmmo: (buildingId: number, count: number) => boolean;
  borderStoneAt: (x: number, y: number) => boolean;
  visibilityLevelAt: (player: number, x: number, y: number) => number;
  startMaritimeDemo: () => number;
  maritimeSummary: () => MaritimeSummary;
  startExpedition: (harborId: number) => number;
  commandExpedition: (expeditionId: number, cmd: number, dir: number) => boolean;
  verifySpriteAtlasCoverage: () => AtlasCoverageReport;
  particleTelemetry: () => ParticleTelemetry;
  stepParticles: (dtSec: number) => ParticleTelemetry;
  spawnParticleBurst: (
    category: S2ParticleCategory,
    worldX: number,
    worldY: number,
    count?: number
  ) => number;
  spawnShowcaseScene: () => number;
  clearShowcaseScene: () => void;
  importedOriginalSpriteCount: () => number;
  buildSampleLst: () => Uint8Array;
  buildSampleBob: () => Uint8Array;
  importOriginalLstSprite: (
    lstBytes: Uint8Array,
    itemIndex: number,
    hdLayer: number,
    cellIndex: number,
    cellPx: 64 | 128
  ) => boolean;
  importOriginalBobFrames: (bobBytes: Uint8Array, groupId: number, profId: number) => number;
  decodeLstSpritePlayerDiff: (lstBytes: Uint8Array, itemIndex: number) => number;
  startAiDemo: () => number;
  runAiDeterminism: () => string;
  aiGoldenHash: () => string;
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
  const audio = new SpatialAudioEngine();
  const particles = new ParticleSystem();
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
  const btnAudio = document.getElementById("btn-audio") as HTMLButtonElement;
  const folderInput = document.getElementById("gold-folder-input") as HTMLInputElement;
  const hudAssets = document.getElementById("hud-assets")!;
  const hudTick = document.getElementById("hud-tick")!;
  const hudFlags = document.getElementById("hud-flags")!;
  const hudRoads = document.getElementById("hud-roads")!;
  const hudCursor = document.getElementById("hud-cursor")!;
  const hudHash = document.getElementById("hud-hash")!;
  const hudEconomy = document.getElementById("hud-economy")!;
  const hudOutdoor = document.getElementById("hud-outdoor")!;
  const hudMilitary = document.getElementById("hud-military")!;
  const hudMaritime = document.getElementById("hud-maritime")!;

  const syncHudText = () => {
    hudMapTitle.textContent = engine.map_title();
    hudTick.textContent = `Tick: ${engine.tick_count()}`;
    hudFlags.textContent = `Fahnen: ${engine.flag_count()}`;
    const donkeyCnt = engine.donkey_road_count();
    hudRoads.textContent =
      donkeyCnt > 0
        ? `Straßen: ${engine.road_count()} (Esel: ${donkeyCnt})`
        : `Straßen: ${engine.road_count()}`;
    hudHash.textContent = `Hash: ${engine.state_hash_hex()}`;
    const totalBuildings = engine.economy_building_count();
    if (totalBuildings > 0) {
      hudEconomy.textContent = `Wirtschaft: ${engine.economy_completed_building_count()}/${totalBuildings} Gebäude · ${engine.economy_delivery_count()} Lieferungen`;
    } else {
      hudEconomy.textContent = "Wirtschaft: Aus";
    }
    const outdoorAgents = engine.outdoor_agent_count();
    hudOutdoor.textContent =
      outdoorAgents > 0 ? `Außen: ${outdoorAgents} Siedler` : "Außen: Aus";
    hudMilitary.textContent = engine.military_active()
      ? `Militär: ${engine.military_border_stone_count()} Grenzsteine`
      : "Militär: Aus";
    hudMaritime.textContent = engine.maritime_active()
      ? `Seefahrt: ${engine.maritime_ship_count()} Schiffe`
      : "Seefahrt: Aus";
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

    // If an original TEX5/6/7.LBM texture sheet exists in IndexedDB, decode & upload it to GPU!
    if (!renderer.hasImportedOriginalTexture()) {
      for (const cand of ["GFX/TEXTURES/TEX5.LBM", "TEX5.LBM", "GFX/TEXTURES/TEX6.LBM", "GFX/TEXTURES/TEX7.LBM"]) {
        const texBytes = await assetStore.loadAssetBytes(cand);
        if (texBytes) {
          tryUploadDecodedLbm(texBytes);
          break;
        }
      }
    }

    // If SOUND.LST or SNG_*.DAT exist in IndexedDB, load PCM & XMIDI into SpatialAudioEngine!
    if (audio.importedStats().pcmCount === 0) {
      for (const sndPath of ["DATA/SOUNDDAT/SOUND.LST", "SOUND.LST"]) {
        const sndBytes = await assetStore.loadAssetBytes(sndPath);
        if (sndBytes) {
          audio.loadSoundLstViaExtractor(sndBytes, (b, slot) => wasm_extract_sound_lst_pcm(b, slot));
          break;
        }
      }
    }
    if (audio.importedStats().xmidiCount === 0) {
      for (const sngPath of ["DATA/SOUNDDAT/SNG/SNG_0001.DAT", "SNG_0001.DAT"]) {
        const sngBytes = await assetStore.loadAssetBytes(sngPath);
        if (sngBytes) {
          try {
            audio.registerImportedXmidiSong(wasm_decode_xmidi_json(sngBytes));
          } catch {
            // Ignore malformed track
          }
          break;
        }
      }
    }

    // If local .BOB / .LST sprite archives exist in IndexedDB, decode & populate Layer 8 for Original 1.51 xBRZ mode!
    if (renderer.importedOriginalSpriteCount() === 0) {
      for (const bobPath of ["DATA/BOBS/CARRIER.BOB", "CARRIER.BOB"]) {
        const bobBytes = await assetStore.loadAssetBytes(bobPath);
        if (bobBytes) {
          importBobProfessionFrames(bobBytes, 0, 25); // Carrier = Profession 25
          break;
        }
      }
      for (const jobsPath of ["DATA/BOBS/JOBS.BOB", "JOBS.BOB"]) {
        const jobsBytes = await assetStore.loadAssetBytes(jobsPath);
        if (jobsBytes) {
          for (let prof = 0; prof < 10; prof++) {
            importBobProfessionFrames(jobsBytes, prof, prof);
          }
          break;
        }
      }
      const nationBobs: ReadonlyArray<[number, string[]]> = [
        [0, ["DATA/CBOB/ROM_BOBS.LST", "ROM_BOBS.LST"]],
        [1, ["DATA/CBOB/VIK_BOBS.LST", "VIK_BOBS.LST"]],
        [2, ["DATA/CBOB/AFR_BOBS.LST", "AFR_BOBS.LST"]],
        [3, ["DATA/CBOB/JAP_BOBS.LST", "JAP_BOBS.LST"]],
      ];
      for (const [nationLayer, candidates] of nationBobs) {
        for (const lstPath of candidates) {
          const lstBytes = await assetStore.loadAssetBytes(lstPath);
          if (lstBytes) {
            for (let slot = 0; slot < 32; slot++) {
              tryImportLstSprite(lstBytes, slot, nationLayer, slot, 128);
            }
            break;
          }
        }
      }
    }
    return manifest;
  };

  let cachedImportedPaletteRgb = new Uint8Array(0);

  const tryImportLstSprite = (
    lstBytes: Uint8Array,
    itemIndex: number,
    hdLayer: number,
    cellIndex: number,
    cellPx: 64 | 128
  ): boolean => {
    try {
      const spr = wasm_decode_lst_sprite_rgba(lstBytes, itemIndex, cachedImportedPaletteRgb, 255);
      const ok = renderer.uploadOriginalSpriteToSlot(
        hdLayer,
        cellIndex,
        cellPx,
        spr.width(),
        spr.height(),
        spr.rgba()
      );
      spr.free();
      return ok;
    } catch {
      return false;
    }
  };

  const importBobProfessionFrames = (
    bobBytes: Uint8Array,
    groupId: number,
    profId: number
  ): number => {
    const hdLayer = profId < 10 ? 4 : profId < 20 ? 5 : 6;
    const localP = profId < 10 ? profId : profId < 20 ? profId - 10 : profId - 20;
    let uploaded = 0;
    for (let dir = 0; dir < 6; dir++) {
      for (let f = 0; f < 4; f++) {
        try {
          const spr = wasm_decode_bob_frame_rgba(
            bobBytes,
            groupId,
            false,
            dir,
            f * 2,
            cachedImportedPaletteRgb,
            255
          );
          const cellIndex = localP * 24 + dir * 4 + f;
          if (
            renderer.uploadOriginalSpriteToSlot(
              hdLayer,
              cellIndex,
              64,
              spr.width(),
              spr.height(),
              spr.rgba()
            )
          ) {
            uploaded++;
          }
          spr.free();
        } catch {
          // Skip out-of-range group frame
        }
      }
    }
    return uploaded;
  };

  const tryUploadDecodedLbm = (lbmBytes: Uint8Array): boolean => {
    try {
      const decoded = wasm_decode_iff_indexed_atlas(lbmBytes);
      const rawRanges = decoded.cycle_ranges();
      const cycleRanges: CycleRangeSpec[] = [];
      for (let i = 0; i + 3 < rawRanges.length; i += 4) {
        cycleRanges.push({
          low: rawRanges[i],
          high: rawRanges[i + 1],
          rate: rawRanges[i + 2],
          flags: rawRanges[i + 3],
        });
      }
      const palBytes = decoded.palette_rgb();
      cachedImportedPaletteRgb = new Uint8Array(palBytes);
      renderer.uploadOriginalIndexedAtlas(
        {
          width: decoded.width(),
          height: decoded.height(),
          pixels: decoded.pixels(),
          basePaletteRgb: palBytes,
          cycleRanges,
        },
        true
      );
      decoded.free();
      return true;
    } catch {
      return false;
    }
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

  const playNodeSfx = (effect: S2SoundEffect, x: number, y: number) => {
    const sp = engine.spatial_audio_at_node(x, y);
    const triggered = audio.triggerSpatial(effect, sp[0], sp[1]);
    return { triggered, pan: sp[0], gain: sp[1] };
  };

  btnAudio.addEventListener("click", () => {
    const on = audio.toggle();
    btnAudio.textContent = on ? "Audio: Ein" : "Audio: Aus";
  });

  window.addEventListener("keydown", (ev) => {
    if (ev.code === "KeyM" && document.activeElement?.tagName !== "SELECT") {
      btnAudio.click();
    }
  });

  btnGfxMode.addEventListener("click", () => {
    gfxMode = gfxMode === "hd" ? "original-xbrz" : "hd";
    renderer.setOriginalXbrzMode(gfxMode === "original-xbrz");
    btnGfxMode.textContent =
      gfxMode === "hd" ? "Grafik: HD Remaster" : "Grafik: Original 1.51 (xBRZ)";
    renderNow(0, performance.now() * 0.001);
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
  let selectedRoadStartFlag = 0;

  canvas.addEventListener("contextmenu", (ev) => ev.preventDefault());
  canvas.addEventListener("mousedown", (ev) => {
    if (ev.button === 2 || ev.button === 1) {
      isPanning = true;
      lastMouseX = ev.clientX;
      lastMouseY = ev.clientY;
      selectedRoadStartFlag = 0;
    } else if (ev.button === 0) {
      const dpr = canvas.width / Math.max(1, canvas.clientWidth);
      const picked = engine.pick_screen_node(ev.offsetX * dpr, ev.offsetY * dpr);
      const existingFlag = engine.flag_id_at(picked[0], picked[1]);
      if (selectedRoadStartFlag > 0 && existingFlag !== selectedRoadStartFlag) {
        const rid = engine.build_road_between(0, selectedRoadStartFlag, picked[0], picked[1], false);
        if (rid > 0) {
          renderer.uploadRoads(engine.road_vertices());
          playNodeSfx("quarry", picked[0], picked[1]);
        }
        selectedRoadStartFlag = 0;
      } else if (existingFlag > 0) {
        selectedRoadStartFlag = existingFlag;
      } else {
        const fid = engine.place_flag(0, picked[0], picked[1]);
        if (fid > 0) {
          playNodeSfx("hammer", picked[0], picked[1]);
        }
      }
      syncHudText();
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
  let lastParticleStepSec = 0;

  const renderNow = (alpha: number, timeSec: number, dtParticleSec = 0.033) => {
    renderer.uploadRoads(engine.road_vertices());
    const cam = engine.camera_state();
    const entities = engine.entity_instances(alpha);
    const emitters = engine.particle_emitters();
    const particleBuf = particles.stepAndBuildBuffer(emitters, dtParticleSec);
    lastParticleStepSec = timeSec;
    void lastParticleStepSec;
    renderer.renderFrame(cam[0], cam[1], cam[2], cam[3], cam[4], entities, timeSec, particleBuf);
  };

  // Pre-warm initial chimney smoke & HQ courtyard sparks so boot frame already displays atmosphere!
  particles.stepAndBuildBuffer(engine.particle_emitters(), 0.25);
  particles.stepAndBuildBuffer(engine.particle_emitters(), 0.25);
  renderNow(0, 0, 0.1);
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
    renderAtTime: (timeSec: number) => {
      renderNow(0, timeSec);
      return renderer.sampleCanvasStats();
    },
    zoomAtCursor: (screenX: number, screenY: number, factor: number) => {
      engine.zoom_at_cursor(screenX, screenY, factor);
      renderNow(0, performance.now() * 0.001);
      return engine.camera_state();
    },
    pickScreenNode: (screenX: number, screenY: number) => engine.pick_screen_node(screenX, screenY),
    uploadOriginalLbm: (lbmBytes: Uint8Array) => tryUploadDecodedLbm(lbmBytes),
    toggleAudio: () => {
      btnAudio.click();
      return audio.isEnabled();
    },
    triggerSoundAtNode: (effect: S2SoundEffect, x: number, y: number) => playNodeSfx(effect, x, y),
    importXmidiBytes: (xmidiBytes: Uint8Array) => {
      try {
        const json = wasm_decode_xmidi_json(xmidiBytes);
        return audio.registerImportedXmidiSong(json);
      } catch {
        return false;
      }
    },
    audioTelemetry: () => audio.telemetry(),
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
      const fid = engine.place_flag(0, x, y);
      renderNow(0, performance.now() * 0.001);
      syncHudText();
      return fid;
    },
    flagIdAt: (x: number, y: number) => engine.flag_id_at(x, y),
    buildRoadBetween: (fromFlagId: number, toX: number, toY: number, waterway = false) => {
      const rid = engine.build_road_between(0, fromFlagId, toX, toY, waterway);
      renderNow(0, performance.now() * 0.001);
      syncHudText();
      return rid;
    },
    buildRoadSteps: (fromFlagId: number, dirs: number[]) => {
      const rid = engine.build_road_steps_u8(0, fromFlagId, new Uint8Array(dirs));
      renderNow(0, performance.now() * 0.001);
      syncHudText();
      return rid;
    },
    demolishRoad: (roadId: number) => {
      const ok = engine.demolish_road(roadId);
      renderNow(0, performance.now() * 0.001);
      syncHudText();
      return ok;
    },
    spawnWareBetweenFlags: (fromFlagId: number, toFlagId: number, wareId: number) =>
      engine.spawn_ware_between_flags(fromFlagId, toFlagId, wareId),
    flagCount: () => engine.flag_count(),
    roadCount: () => engine.road_count(),
    donkeyRoadCount: () => engine.donkey_road_count(),
    deliveredWareCount: () => engine.delivered_ware_count(),
    startEconomyDemo: () => {
      const count = engine.start_economy_demo();
      renderNow(0, performance.now() * 0.001);
      syncHudText();
      return count;
    },
    economySummary: () => JSON.parse(engine.economy_summary_json()) as EconomySummary,
    placeBuilding: (player: number, kind: number, x: number, y: number) => {
      engine.place_building(player, kind, x, y);
      renderNow(0, performance.now() * 0.001);
      syncHudText();
    },
    setToolOrder: (player: number, tool: number, desired: number) =>
      engine.set_tool_order(player, tool, desired),
    setStorageLock: (
      buildingId: number,
      profession: boolean,
      index: number,
      locked: boolean
    ) => engine.set_storage_lock(buildingId, profession, index, locked),
    setStorageRelease: (
      buildingId: number,
      profession: boolean,
      index: number,
      release: boolean
    ) => engine.set_storage_release(buildingId, profession, index, release),
    startOutdoorDemo: () => {
      const count = engine.start_outdoor_demo();
      renderer.uploadTerrain(engine.terrain_vertices());
      renderNow(0, performance.now() * 0.001);
      syncHudText();
      return count;
    },
    outdoorSummary: () => JSON.parse(engine.outdoor_summary_json()) as OutdoorSummary,
    outdoorAgentPositions: (alpha: number) =>
      Array.from(engine.outdoor_agent_positions(alpha)),
    entityInstances: (alpha: number) => engine.entity_instances(alpha),
    startMilitaryDemo: () => {
      const count = engine.start_military_demo();
      renderer.uploadTerrain(engine.terrain_vertices());
      renderNow(0, performance.now() * 0.001);
      syncHudText();
      return count;
    },
    militarySummary: () => JSON.parse(engine.military_summary_json()) as MilitarySummary,
    setGoldSupply: (buildingId: number, enabled: boolean) =>
      engine.set_gold_supply(buildingId, enabled),
    setMilitarySliders: (player: number, slot: number, value: number) =>
      engine.set_military_sliders(player, slot, value),
    launchAttack: (player: number, targetBuildingId: number) =>
      engine.launch_attack_cmd(player, targetBuildingId),
    fireCatapult: (catapultId: number, targetBuildingId: number) =>
      engine.fire_catapult_cmd(catapultId, targetBuildingId),
    loadCatapultAmmo: (buildingId: number, count: number) =>
      engine.load_catapult_ammo_cmd(buildingId, count),
    borderStoneAt: (x: number, y: number) => engine.border_stone_at(x, y),
    visibilityLevelAt: (player: number, x: number, y: number) =>
      engine.visibility_level_at(player, x, y),
    startMaritimeDemo: () => {
      const count = engine.start_maritime_demo();
      renderer.uploadTerrain(engine.terrain_vertices());
      renderNow(0, performance.now() * 0.001);
      syncHudText();
      return count;
    },
    maritimeSummary: () => JSON.parse(engine.maritime_summary_json()) as MaritimeSummary,
    startExpedition: (harborId: number) => engine.start_expedition_cmd(harborId),
    commandExpedition: (expeditionId: number, cmd: number, dir: number) =>
      engine.command_expedition_cmd(expeditionId, cmd, dir),
    verifySpriteAtlasCoverage: () => verifyHdAtlasCoverage(renderer.getHdSpriteAtlasData()),
    particleTelemetry: () => particles.telemetry(),
    stepParticles: (dtSec: number) => {
      const steps = Math.max(1, Math.ceil(dtSec / 0.05));
      const subDt = dtSec / steps;
      const emitters = engine.particle_emitters();
      let buf: Float32Array = new Float32Array(0);
      for (let i = 0; i < steps; i++) {
        buf = particles.stepAndBuildBuffer(emitters, subDt);
      }
      const cam = engine.camera_state();
      renderer.renderFrame(
        cam[0],
        cam[1],
        cam[2],
        cam[3],
        cam[4],
        engine.entity_instances(0),
        performance.now() * 0.001,
        buf
      );
      return particles.telemetry();
    },
    spawnParticleBurst: (
      category: S2ParticleCategory,
      worldX: number,
      worldY: number,
      count = 14
    ) => {
      const spawned = particles.spawnBurst(category, worldX, worldY, count);
      renderNow(0, performance.now() * 0.001, 0.016);
      return spawned;
    },
    spawnShowcaseScene: () => {
      engine.clear_showcase_props();
      const cam = engine.camera_state();
      const center = engine.pick_screen_node(cam[3] * 0.5, cam[4] * 0.5);
      const cx = Math.max(8, Math.min(engine.map_width() - 8, center[0]));
      const cy = Math.max(8, Math.min(engine.map_height() - 8, center[1]));

      // Showcase all 4 Nations' buildings (Smith, Sawmill/Quarry, Mill, Fortress), 4 construction stages, and a smoking ruin!
      engine.spawn_showcase_building(cx - 2, cy - 1, 0, 24, 4, 0); // Roman Smith (sparks + chimney smoke)
      engine.spawn_showcase_building(cx + 2, cy - 1, 1, 5, 4, 1);  // Viking Sawmill (wood chips + waterwheel)
      engine.spawn_showcase_building(cx - 2, cy + 2, 2, 6, 4, 2);  // Nubian Quarry (stone dust)
      engine.spawn_showcase_building(cx + 2, cy + 2, 3, 10, 4, 3); // Asian Windmill (rotating sails)
      engine.spawn_showcase_building(cx, cy + 3, 0, 30, 5, 2);     // Smoking Fortress Ruin (ruin smoke)
      for (let st = 0; st < 4; st++) {
        engine.spawn_showcase_building(cx - 3 + st * 2, cy - 3, st, 9, st, st); // 4 Construction stages
      }
      // Showcase all 5 Soldier Ranks (`Gefreiter` .. `General`)
      for (let r = 0; r < 5; r++) {
        engine.spawn_showcase_soldier(cx - 2 + r, cy + 1, r, r % 6, r % 4);
      }
      // Showcase Transport Ship, Geologist Resource Sign & Ripe Grain Field
      engine.spawn_showcase_ship(cx + 3, cy, 3, 0);
      engine.spawn_showcase_sign(cx - 1, cy, 8); // Gold Large
      engine.spawn_showcase_crop(cx + 1, cy, 2); // Ripe golden grain

      const emitters = engine.particle_emitters();
      for (let i = 0; i < 12; i++) {
        particles.stepAndBuildBuffer(emitters, 0.08);
      }
      renderNow(0, performance.now() * 0.001, 0.04);
      return engine.entity_instances(0).length / 10;
    },
    clearShowcaseScene: () => {
      engine.clear_showcase_props();
      particles.clear();
      renderNow(0, performance.now() * 0.001, 0.016);
    },
    importedOriginalSpriteCount: () => renderer.importedOriginalSpriteCount(),
    buildSampleLst: () => wasm_build_clean_lst_sample(),
    buildSampleBob: () => wasm_build_clean_bob_sample(),
    importOriginalLstSprite: (lstBytes, itemIndex, hdLayer, cellIndex, cellPx) =>
      tryImportLstSprite(lstBytes, itemIndex, hdLayer, cellIndex, cellPx),
    importOriginalBobFrames: (bobBytes, groupId, profId) =>
      importBobProfessionFrames(bobBytes, groupId, profId),
    decodeLstSpritePlayerDiff: (lstBytes: Uint8Array, itemIndex: number) => {
      const s0 = wasm_decode_lst_sprite_rgba(lstBytes, itemIndex, new Uint8Array(0), 0);
      const s1 = wasm_decode_lst_sprite_rgba(lstBytes, itemIndex, new Uint8Array(0), 1);
      const a = s0.rgba();
      const b = s1.rgba();
      let diffPixels = 0;
      for (let i = 0; i + 3 < a.length; i += 4) {
        if (a[i] !== b[i] || a[i + 1] !== b[i + 1] || a[i + 2] !== b[i + 2]) {
          diffPixels++;
        }
      }
      s0.free();
      s1.free();
      return diffPixels;
    },
    startAiDemo: () => {
      const count = engine.start_ai_demo();
      renderer.uploadTerrain(engine.terrain_vertices());
      renderNow(0, performance.now() * 0.001);
      syncHudText();
      return count;
    },
    runAiDeterminism: () => wasm_run_ai_determinism_benchmark_hex(),
    aiGoldenHash: () => wasm_ai_golden_hash_hex(),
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
    renderNow(alpha, now * 0.001, dt * 0.001);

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
