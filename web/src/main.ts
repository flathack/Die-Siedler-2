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
import { createClassicUi } from "./ui";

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

export interface BuildingInspectorData {
  id: number;
  player: number;
  kind: number;
  kind_name: string;
  x: number;
  y: number;
  built: boolean;
  paused: boolean;
  worker: string;
  required_tool: string;
  productivity_percent: number;
  production_count: number;
  gold_supply: boolean;
  inputs: Record<string, number>;
  outputs: Record<string, number>;
  is_storage: boolean;
  storage_wares: Record<string, number>;
  storage_professions: Record<string, number>;
  locked_wares: string[];
  released_wares: string[];
  locked_professions: string[];
  released_professions: string[];
  harbor_expedition_id: number | null;
  harbor_expedition_state: string | null;
}

export interface MinimapBuilding {
  id: number;
  x: number;
  y: number;
  kind: number;
  player: number;
}

export interface MinimapData {
  width: number;
  height: number;
  terrain: number[];
  owner: number[];
  buildings: MinimapBuilding[];
  flags: number[][];
  roads: number[][][];
}

export interface UiMeta {
  tool_names: string[];
  tool_orders: number[];
  tool_priority: string[];
  transport_priority: string[];
  sliders: Array<{
    defense_ratio: number;
    attack_strength: number;
    occupation_inland: number;
    occupation_border_front: number;
  }>;
  buildings: Array<{
    id: number;
    player: number;
    kind_name: string;
    x: number;
    y: number;
    built: boolean;
  }>;
}

export interface HistorySample {
  tick: number;
  land: number;
  buildings: number;
  population: number;
  wares: number;
  military_strength: number;
  gold: number;
}

export interface PostboxMessage {
  id: number;
  tick: number;
  text: string;
  x: number;
  y: number;
}

export interface CampaignSummary {
  campaigns: Array<{
    kind: number;
    name: string;
    mission_count: number;
    unlocked_count: number;
    missions: Array<{
      chapter: number;
      title: string;
      briefing: string;
      objective: string;
      unlocked: boolean;
      completed: boolean;
    }>;
  }>;
  current: {
    kind: number;
    chapter: number;
    title: string;
    briefing: string;
    objective: string;
    objective_met: boolean;
  } | null;
}

export interface FreePlaySummary {
  active?: boolean;
  players?: Array<{
    player: number;
    nation: string;
    is_ai: boolean;
    buildings: number;
    completed_buildings: number;
  }>;
  alliances?: Array<{ a: number; b: number }>;
  speed_label?: string;
  speed_permille?: number;
  victory?: string;
  victory_text?: string;
  winner?: number | null;
  tick?: number;
}

export interface EditorValidation {
  valid: boolean;
  errors: string[];
  hq_count: number;
  buildable_tiles: number;
  has_coal: boolean;
  has_iron: boolean;
  has_gold: boolean;
  has_granite: boolean;
  has_water: boolean;
  has_fish: boolean;
  critters: number;
  hq_nodes: Array<{ player: number; x: number; y: number }>;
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
  buildingInspector: (buildingId: number) => BuildingInspectorData;
  minimapData: () => MinimapData;
  uiMeta: () => UiMeta;
  raiseToolPriority: (player: number, tool: number) => boolean;
  setBuildingPaused: (buildingId: number, paused: boolean) => boolean;
  demolishBuilding: (buildingId: number) => boolean;
  moveTransportPriority: (player: number, group: number, delta: number) => boolean;
  centerCameraOn: (x: number, y: number) => void;
  centerCameraWorld: (wx: number, wy: number) => void;
  cameraState: () => { centerX: number; centerY: number; zoom: number; viewportW: number; viewportH: number };
  sendGeologist: (x: number, y: number) => boolean;
  sendScout: (x: number, y: number) => boolean;
  demolishFlagAt: (x: number, y: number) => boolean;
  uiHistory: () => HistorySample[];
  postboxMessages: () => PostboxMessage[];
  campaignSummary: () => CampaignSummary;
  startCampaignMission: (campaign: number, chapter: number) => boolean;
  completeCampaignMission: () => boolean;
  startFreePlay: (configJson: string) => boolean;
  freePlaySummary: () => FreePlaySummary;
  setGameSpeed: (speedCode: number) => boolean;
  gameSpeedPermille: () => number;
  setAlliance: (a: number, b: number, allied: boolean) => boolean;
  checkVictory: () => number;
  saveGame: () => string;
  loadGame: (json: string) => boolean;
  startSplitScreen: () => number;
  splitActive: () => boolean;
  cameraState2: () => { centerX: number; centerY: number; zoom: number; viewportW: number; viewportH: number };
  panCamera2: (dx: number, dy: number) => void;
  pickScreenNode2: (screenX: number, screenY: number) => Uint16Array;
  placeFlagForPlayer: (player: number, x: number, y: number) => number;
  splitSummary: () => {
    active: boolean;
    p2Actions: number;
    canvas1: CanvasSampleStats;
    canvas2: CanvasSampleStats;
    camera1: { centerX: number; centerY: number; zoom: number };
    camera2: { centerX: number; centerY: number; zoom: number };
  };
  editorBegin: () => boolean;
  editorActive: () => boolean;
  editorApplyBrush: (x: number, y: number, brush: number, param: number) => boolean;
  editorNodeState: (x: number, y: number) => Uint16Array;
  editorValidate: () => EditorValidation;
  editorExportWld: (title: string) => Uint8Array;
  editorImportWld: (bytes: Uint8Array) => string;
  editorTestPlay: () => boolean;
  startLargeBenchmarkDemo: (width: number, height: number) => number;
  largeMapStats: () => {
    width: number;
    height: number;
    visible_terrain_floats: number;
    total_terrain_floats_approx: number;
    visible_terrain_vertices: number;
    visible_entities: number;
    total_entities: number;
  };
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
  const canvas2 = document.getElementById("game-canvas-p2") as HTMLCanvasElement | null;
  const renderer2 = canvas2 ? new WebGl2Renderer(canvas2) : null;
  let splitMode = false;
  let splitP2Actions = 0;
  let engine = new WasmGameEngine(64, 64, 0x4c45_5232, 0x5345_5454);
  const assetStore = new LocalGoldAssetStore((name, bytes) =>
    wasm_inspect_asset_bytes(name, bytes)
  );

  let gfxMode: GraphicsMode = "hd";
  let showSites = false;
  const uiHistory: HistorySample[] = [];
  const postboxMessages: PostboxMessage[] = [];
  let nextMessageId = 1;
  let lastSampleTick = -1;
  let lastSignsPlaced = 0;
  let lastDuelsStarted = 0;
  let lastDuelsResolved = 0;
  let lastBuildingsRazed = 0;
  let lastColoniesFounded = 0;
  let lastExpeditionsStarted = 0;
  let lastJobsDelivered = 0;

  const notifyUi = () => {
    window.dispatchEvent(new CustomEvent("s2-ui-refresh"));
  };
  const pushMessage = (text: string, x: number, y: number) => {
    const msg: PostboxMessage = {
      id: nextMessageId++,
      tick: engine.tick_count(),
      text,
      x,
      y,
    };
    postboxMessages.unshift(msg);
    if (postboxMessages.length > 40) postboxMessages.length = 40;
  };
  const recordHistory = (force: boolean) => {
    const tick = engine.tick_count();
    if (!force && tick - lastSampleTick < 100) return;
    if (!force && tick === lastSampleTick) return;
    lastSampleTick = tick;
    let summary: EconomySummary;
    let military: MilitarySummary;
    try {
      summary = JSON.parse(engine.economy_summary_json()) as EconomySummary;
      military = JSON.parse(engine.military_summary_json()) as MilitarySummary;
    } catch {
      return;
    }
    let population = 0;
    let wares = 0;
    let military_strength = 0;
    let gold = 0;
    for (const n of summary.nations) {
      for (const v of Object.values(n.storage_wares)) wares += v;
      for (const v of Object.values(n.produced)) wares += Math.min(v, 25);
      for (const v of Object.values(n.storage_professions)) population += v;
      gold += n.storage_wares["Goldmünzen"] ?? 0;
      military_strength += n.soldiers;
      for (const [k, v] of Object.entries(n.produced)) {
        if (k === "Schwert" || k === "Schild") military_strength += Math.min(v, 5);
      }
    }
    population += engine.outdoor_agent_count();
    const sample: HistorySample = {
      tick,
      land: military.active_tiles + military.border_stones,
      buildings: summary.buildings,
      population,
      wares,
      military_strength,
      gold,
    };
    uiHistory.push(sample);
    if (uiHistory.length > 180) uiHistory.shift();
    notifyUi();
  };
  const scanEvents = () => {
    try {
      const outdoor = JSON.parse(engine.outdoor_summary_json()) as OutdoorSummary;
      if (outdoor.stats.signs_placed > lastSignsPlaced) {
        const sign = outdoor.signs[outdoor.signs.length - 1];
        pushMessage(
          `Rohstofffund: ${sign?.resource_name ?? "Rohstoff"} (${sign?.size_name ?? "?"}) entdeckt`,
          sign?.x ?? 32,
          sign?.y ?? 32
        );
        lastSignsPlaced = outdoor.stats.signs_placed;
      }
      const military = JSON.parse(engine.military_summary_json()) as MilitarySummary;
      if (military.duels_started > lastDuelsStarted) {
        pushMessage("Angriff auf ein feindliches Gebäude gestartet!", 32, 32);
        lastDuelsStarted = military.duels_started;
      }
      if (military.duels_resolved > lastDuelsResolved) {
        const diff = military.buildings_captured + military.buildings_razed;
        const text =
          diff > 0
            ? military.buildings_captured > 0 && military.buildings_razed === lastBuildingsRazed
              ? "Feindliches Gebäude erobert!"
              : "Feindliches Gebäude niedergebrannt!"
            : "Duell beendet.";
        pushMessage(text, 32, 32);
        lastDuelsResolved = military.duels_resolved;
        lastBuildingsRazed = military.buildings_razed;
      }
      const maritime = JSON.parse(engine.maritime_summary_json()) as MaritimeSummary;
      if (maritime.expeditions_started > lastExpeditionsStarted) {
        pushMessage("Expedition in See gestochen!", 32, 32);
        lastExpeditionsStarted = maritime.expeditions_started;
      }
      if (maritime.colonies_founded > lastColoniesFounded) {
        const h = maritime.harbors[maritime.harbors.length - 1];
        pushMessage("Neue Kolonie gegründet!", h?.x ?? 32, h?.y ?? 32);
        lastColoniesFounded = maritime.colonies_founded;
      }
      const summary = JSON.parse(engine.economy_summary_json()) as EconomySummary;
      if (summary.deliveries_completed > lastJobsDelivered) {
        lastJobsDelivered = summary.deliveries_completed;
      }
    } catch {
      // Ignore malformed/empty summaries before a demo starts.
    }
  };

  const syncViewport = () => {
    if (splitMode && renderer2) {
      const s1 = renderer.resizeToDisplaySize();
      const s2 = renderer2.resizeToDisplaySize();
      engine.set_viewport(s1.width, s1.height);
      engine.set_viewport2(s2.width, s2.height);
    } else {
      const { width, height } = renderer.resizeToDisplaySize();
      engine.set_viewport(width, height);
    }
  };
  const setSplitMode = (on: boolean) => {
    splitMode = on;
    const root = document.getElementById("app-root");
    if (root) root.classList.toggle("split-screen", on);
    if (on && renderer2) {
      syncViewport();
      renderer2.uploadTerrain(engine.terrain_vertices_p2());
      renderer2.uploadRoads(engine.road_vertices());
    } else {
      syncViewport();
    }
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
    if (engine.tick_count() - lastSampleTick >= 100) {
      recordHistory(true);
      scanEvents();
    }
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
      if (engine.editor_active()) {
        return;
      }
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

  if (canvas2) {
    let isPanning2 = false;
    let lastX2 = 0;
    let lastY2 = 0;
    canvas2.addEventListener("contextmenu", (ev) => ev.preventDefault());
    canvas2.addEventListener("mousedown", (ev) => {
      if (ev.button === 2 || ev.button === 1) {
        isPanning2 = true;
        lastX2 = ev.clientX;
        lastY2 = ev.clientY;
      } else if (ev.button === 0) {
        const dpr = canvas2.width / Math.max(1, canvas2.clientWidth);
        const picked = engine.pick_screen_node2(ev.offsetX * dpr, ev.offsetY * dpr);
        engine.place_flag_for_player(1, picked[0], picked[1]);
        splitP2Actions++;
        renderNow(0, performance.now() * 0.001);
        syncHudText();
      }
    });
    window.addEventListener("mouseup", () => {
      isPanning2 = false;
    });
    canvas2.addEventListener("mousemove", (ev) => {
      if (!isPanning2) return;
      const dpr = canvas2.width / Math.max(1, canvas2.clientWidth);
      const dx = (ev.clientX - lastX2) * dpr;
      const dy = (ev.clientY - lastY2) * dpr;
      lastX2 = ev.clientX;
      lastY2 = ev.clientY;
      engine.pan_camera2(dx, dy);
      renderNow(0, performance.now() * 0.001);
    });
    canvas2.addEventListener(
      "wheel",
      (ev) => {
        ev.preventDefault();
        const dpr = canvas2.width / Math.max(1, canvas2.clientWidth);
        const factor = ev.deltaY < 0 ? 1.12 : 1 / 1.12;
        engine.zoom_at_cursor2(ev.offsetX * dpr, ev.offsetY * dpr, factor);
        renderNow(0, performance.now() * 0.001);
      },
      { passive: false }
    );
  }

  const tickMs = engine.sim_tick_ms();
  let accumulatorMs = 0;
  let lastFrameTime = performance.now();
  let lastParticleStepSec = 0;
  let lastCulledTerrainKey = "";
  let lastRoadKey = "";

  const renderNow = (alpha: number, timeSec: number, dtParticleSec = 0.033) => {
    if (splitMode) syncViewport();
    const roadKey = `${engine.map_title()}_${engine.road_count()}_${engine.donkey_road_count()}_${engine.flag_count()}`;
    if (roadKey !== lastRoadKey) {
      renderer.uploadRoads(engine.road_vertices());
      lastRoadKey = roadKey;
    }
    const cam = engine.camera_state();
    const largeMap = engine.map_width() > 128 || engine.map_height() > 128;
    let emitters = engine.particle_emitters();
    if (largeMap) {
      const z = Math.max(0.25, cam[2]);
      const hw = cam[3] / (2 * z) + 200;
      const hh = cam[4] / (2 * z) + 200;
      const culled: number[] = [];
      for (let i = 0; i + 3 < emitters.length; i += 4) {
        const ex = emitters[i];
        const ey = emitters[i + 1];
        if (Math.abs(ex - cam[0]) <= hw && Math.abs(ey - cam[1]) <= hh) {
          culled.push(ex, ey, emitters[i + 2], emitters[i + 3]);
        }
      }
      emitters = new Float32Array(culled);
    }
    const particleBuf = particles.stepAndBuildBuffer(emitters, dtParticleSec);
    lastParticleStepSec = timeSec;
    void lastParticleStepSec;
    if (largeMap && !splitMode) {
      const camKey = `${Math.round(cam[0])}_${Math.round(cam[1])}_${cam[2].toFixed(3)}_${cam[3]}_${cam[4]}_${engine.map_width()}`;
      if (camKey !== lastCulledTerrainKey) {
        renderer.uploadTerrain(
          engine.terrain_vertices_visible(cam[0], cam[1], cam[2], cam[3], cam[4])
        );
        lastCulledTerrainKey = camKey;
      }
      const entities = engine.entity_instances_visible(
        alpha,
        cam[0],
        cam[1],
        cam[2],
        cam[3],
        cam[4]
      );
      renderer.renderFrame(
        cam[0],
        cam[1],
        cam[2],
        cam[3],
        cam[4],
        entities,
        timeSec,
        particleBuf
      );
      return;
    }
    const entities = engine.entity_instances(alpha);
    renderer.renderFrame(cam[0], cam[1], cam[2], cam[3], cam[4], entities, timeSec, particleBuf);
    if (splitMode && renderer2) {
      renderer2.uploadRoads(engine.road_vertices());
      const cam2 = engine.camera_state2();
      const entities2 = engine.entity_instances_p2(alpha);
      renderer2.renderFrame(
        cam2[0],
        cam2[1],
        cam2[2],
        cam2[3],
        cam2[4],
        entities2,
        timeSec,
        particleBuf
      );
    }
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
      recordHistory(true);
      scanEvents();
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
      pushMessage("Siedlung der vier Völker gegründet.", 16, 32);
      recordHistory(true);
      scanEvents();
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
      pushMessage("Außenarbeiter und Geologen sind unterwegs.", 32, 32);
      recordHistory(true);
      scanEvents();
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
      pushMessage("Grenzsteine abgesteckt, Militär bereit.", 32, 32);
      recordHistory(true);
      scanEvents();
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
      pushMessage("Häfen geöffnet, Schiffe liegen bereit.", 32, 32);
      recordHistory(true);
      scanEvents();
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
      pushMessage("KI-Siedlung startet ihren Aufbau.", 42, 32);
      recordHistory(true);
      scanEvents();
      renderer.uploadTerrain(engine.terrain_vertices());
      renderNow(0, performance.now() * 0.001);
      syncHudText();
      return count;
    },
    runAiDeterminism: () => wasm_run_ai_determinism_benchmark_hex(),
    aiGoldenHash: () => wasm_ai_golden_hash_hex(),
    buildingInspector: (buildingId: number) =>
      JSON.parse(engine.building_inspector_json(buildingId)) as BuildingInspectorData,
    minimapData: () => JSON.parse(engine.minimap_data_json()) as MinimapData,
    uiMeta: () => JSON.parse(engine.ui_meta_json()) as UiMeta,
    raiseToolPriority: (player: number, tool: number) =>
      engine.raise_tool_priority_cmd(player, tool),
    setBuildingPaused: (buildingId: number, paused: boolean) =>
      engine.set_building_paused(buildingId, paused),
    demolishBuilding: (buildingId: number) =>
      engine.demolish_building_cmd(buildingId),
    moveTransportPriority: (player: number, group: number, delta: number) =>
      engine.move_transport_priority(player, group, delta),
    centerCameraOn: (x: number, y: number) => {
      engine.center_camera_on_node(x, y);
      renderNow(0, performance.now() * 0.001);
    },
    centerCameraWorld: (wx: number, wy: number) => {
      engine.center_camera_world(wx, wy);
      renderNow(0, performance.now() * 0.001);
    },
    cameraState: () => {
      const c = engine.camera_state();
      return { centerX: c[0], centerY: c[1], zoom: c[2], viewportW: c[3], viewportH: c[4] };
    },
    sendGeologist: (x: number, y: number) => engine.send_geologist_cmd(x, y),
    sendScout: (x: number, y: number) => engine.send_scout_cmd(x, y),
    demolishFlagAt: (x: number, y: number) => engine.demolish_flag_at(x, y),
    uiHistory: () => uiHistory.slice(),
    postboxMessages: () => postboxMessages.slice(),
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
    campaignSummary: () => JSON.parse(engine.campaign_summary_json()) as CampaignSummary,
    startCampaignMission: (campaign: number, chapter: number) => {
      const ok = engine.start_campaign_mission_cmd(campaign, chapter);
      if (ok) {
        setSplitMode(false);
        renderer.uploadTerrain(engine.terrain_vertices());
        renderNow(0, performance.now() * 0.001);
        syncHudText();
      }
      return ok;
    },
    completeCampaignMission: () => engine.complete_campaign_mission_cmd(),
    startFreePlay: (configJson: string) => {
      const ok = engine.start_free_play_cmd(configJson);
      if (ok) {
        setSplitMode(false);
        renderer.uploadTerrain(engine.terrain_vertices());
        renderNow(0, performance.now() * 0.001);
        syncHudText();
      }
      return ok;
    },
    freePlaySummary: () => JSON.parse(engine.free_play_summary_json()) as FreePlaySummary,
    setGameSpeed: (speedCode: number) => engine.set_game_speed_cmd(speedCode),
    gameSpeedPermille: () => engine.game_speed_permille(),
    setAlliance: (a: number, b: number, allied: boolean) => engine.set_alliance_cmd(a, b, allied),
    checkVictory: () => engine.check_victory_cmd(),
    saveGame: () => engine.save_game_json(),
    loadGame: (json: string) => {
      const ok = engine.load_game_json(json);
      if (ok) {
        setSplitMode(false);
        renderer.uploadTerrain(engine.terrain_vertices());
        renderNow(0, performance.now() * 0.001);
        syncHudText();
      }
      return ok;
    },
    startSplitScreen: () => {
      const count = engine.start_split_screen_demo();
      setSplitMode(true);
      renderer.uploadTerrain(engine.terrain_vertices());
      if (renderer2) {
        renderer2.uploadTerrain(engine.terrain_vertices_p2());
      }
      renderNow(0, performance.now() * 0.001);
      syncHudText();
      return count;
    },
    splitActive: () => engine.split_screen_active(),
    cameraState2: () => {
      const c = engine.camera_state2();
      return { centerX: c[0], centerY: c[1], zoom: c[2], viewportW: c[3], viewportH: c[4] };
    },
    panCamera2: (dx: number, dy: number) => {
      engine.pan_camera2(dx, dy);
      renderNow(0, performance.now() * 0.001);
    },
    pickScreenNode2: (screenX: number, screenY: number) =>
      engine.pick_screen_node2(screenX, screenY),
    placeFlagForPlayer: (player: number, x: number, y: number) => {
      const id = engine.place_flag_for_player(player, x, y);
      renderNow(0, performance.now() * 0.001);
      syncHudText();
      return id;
    },
    splitSummary: () => {
      const c1 = engine.camera_state();
      const c2 = engine.camera_state2();
      return {
        active: engine.split_screen_active(),
        p2Actions: splitP2Actions,
        canvas1: renderer.sampleCanvasStats(),
        canvas2: renderer2 ? renderer2.sampleCanvasStats() : renderer.sampleCanvasStats(),
        camera1: { centerX: c1[0], centerY: c1[1], zoom: c1[2] },
        camera2: { centerX: c2[0], centerY: c2[1], zoom: c2[2] },
      };
    },
    editorBegin: () => {
      setSplitMode(false);
      const ok = engine.editor_begin();
      renderer.uploadTerrain(engine.terrain_vertices());
      renderNow(0, performance.now() * 0.001);
      syncHudText();
      return ok;
    },
    editorActive: () => engine.editor_active(),
    editorApplyBrush: (x: number, y: number, brush: number, param: number) => {
      const ok = engine.editor_apply_brush_cmd(x, y, brush, param);
      if (ok) {
        renderer.uploadTerrain(engine.terrain_vertices());
        renderNow(0, performance.now() * 0.001);
        syncHudText();
      }
      return ok;
    },
    editorNodeState: (x: number, y: number) => engine.editor_node_state(x, y),
    editorValidate: () => JSON.parse(engine.editor_validate_json()) as EditorValidation,
    editorExportWld: (title: string) => engine.editor_export_wld(title),
    editorImportWld: (bytes: Uint8Array) => {
      const result = engine.editor_import_wld(bytes, 0x15101996);
      renderer.uploadTerrain(engine.terrain_vertices());
      renderNow(0, performance.now() * 0.001);
      syncHudText();
      return result;
    },
    editorTestPlay: () => {
      const ok = engine.editor_test_play();
      if (ok) {
        renderer.uploadTerrain(engine.terrain_vertices());
        renderNow(0, performance.now() * 0.001);
        syncHudText();
      }
      return ok;
    },
    startLargeBenchmarkDemo: (width: number, height: number) => {
      const count = engine.start_large_benchmark_demo(width, height);
      lastCulledTerrainKey = "";
      renderNow(0, performance.now() * 0.001);
      syncHudText();
      return count;
    },
    largeMapStats: () => {
      const cam = engine.camera_state();
      return JSON.parse(
        engine.large_map_stats_json(cam[0], cam[1], cam[2], cam[3], cam[4])
      ) as {
        width: number;
        height: number;
        visible_terrain_floats: number;
        total_terrain_floats_approx: number;
        visible_terrain_vertices: number;
        visible_entities: number;
        total_entities: number;
      };
    },
  };

  createClassicUi();

  const frame = (now: number) => {
    const dt = Math.min(now - lastFrameTime, 250);
    lastFrameTime = now;
    accumulatorMs += dt * (engine.game_speed_permille() / 1000);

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
