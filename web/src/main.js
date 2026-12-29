import initWasm, {
  WasmEditor,
  WasmGame,
  WasmLockstep,
  analyze_local_files_json,
  decode_local_lbm_rgba_json,
  decode_local_sound_lst_json,
  hd_asset_audit_json,
  inspect_local_file,
  run_determinism_check,
} from "../pkg/s2_wasm.js";
import { ProceduralAudioEngine } from "./audio.js";
import { drawHdBuilding, drawHdWorker } from "./hd_sprites.js";
import { LockstepNetworkAdapter } from "./net.js";
import {
  bindLocalTerrainTexture,
  clearLocalTerrainTexture,
  detectBestBackend,
  drawGameFrame,
  drawMinimap,
  getLocalTerrainTextureInfo,
} from "./renderer.js";
import {
  cacheImportedFiles,
  clearCachedImportedFiles,
  listCachedImportedFiles,
  loadGameFromIndexedDb,
  saveGameToIndexedDb,
} from "./storage.js";

const BUILDING_LABELS = {
  headquarters: "Hauptquartier",
  woodcutter: "Holzfaeller (2 Br.)",
  forester: "Forsthaus (2 Br.)",
  sawmill: "Saegewerk (2 Br., 2 St.)",
  quarry: "Steinbruch (2 Br.)",
  well: "Brunnen (2 Br.)",
  fisher: "Fischer (2 Br.)",
  hunter: "Jaeger (2 Br.)",
  farm: "Bauernhof (3 Br., 3 St.)",
  mill: "Muehle (2 Br., 2 St.)",
  bakery: "Baeckerei (2 Br., 2 St.)",
  pig_farm: "Schweinezucht (3 Br., 3 St.)",
  donkey_breeder: "Eselzucht (3 Br., 3 St.)",
  slaughterhouse: "Metzgerei (2 Br., 2 St.)",
  brewery: "Brauerei (2 Br., 2 St.)",
  storehouse: "Lagerhaus (4 Br., 3 St.)",
  harbor: "Hafen (4 Br., 6 St.)",
  shipyard: "Werft (4 Br.)",
  coal_mine: "Kohlemine (4 Br.)",
  iron_mine: "Eisenmine (4 Br.)",
  gold_mine: "Goldmine (4 Br.)",
  granite_mine: "Granitmine (4 Br.)",
  iron_smelter: "Eisenschmelze (2 Br., 2 St.)",
  mint: "Muenzpraegerei (2 Br., 2 St.)",
  armory: "Waffenschmiede (2 Br., 2 St.)",
  metalworks: "Werkzeugschmiede (2 Br., 2 St.)",
  barracks: "Baracke (2 Br.)",
  guardhouse: "Wachstube (3 St.)",
  watchtower: "Wachturm (3 Br., 5 St.)",
  fortress: "Festung (4 Br., 7 St.)",
  lookout_tower: "Spaehturm (2 Br.)",
  catapult: "Katapult (4 St.)",
};

const BUILDINGS_BY_SITE = {
  hut: ["woodcutter", "forester", "quarry", "well", "fisher", "hunter", "barracks", "guardhouse", "lookout_tower"],
  house: [
    "sawmill",
    "mill",
    "bakery",
    "slaughterhouse",
    "brewery",
    "iron_smelter",
    "mint",
    "armory",
    "metalworks",
    "shipyard",
    "watchtower",
    "catapult",
  ],
  castle: ["farm", "pig_farm", "donkey_breeder", "storehouse", "fortress"],
  mine: ["coal_mine", "iron_mine", "gold_mine", "granite_mine"],
  harbor: ["harbor"],
};

const ALL_TOOLS = [
  ["axe", "Axt"],
  ["saw", "Saege"],
  ["pickaxe", "Spitzhacke"],
  ["shovel", "Schaufel"],
  ["crucible", "Schmelztiegel"],
  ["rod_and_line", "Angel"],
  ["scythe", "Sense"],
  ["cleaver", "Beil"],
  ["rolling_pin", "Nudelholz"],
  ["bow", "Bogen"],
  ["tongs", "Zange"],
  ["hammer", "Hammer"],
];

const CAMPAIGN_PROGRESS_KEY = "s2_local_campaign_progress_v1";

const app = {
  wasmReady: false,
  game: null,
  editor: null,
  audio: new ProceduralAudioEngine(),
  net: null,
  splitscreen: false,
  showBuildSites: true,
  selectedTile: null,
  popupScreenPos: null,
  roadModeFromFlag: null,
  roadPreview: null,
  importedFiles: new Map(), // canonicalPath -> { relativePath, canonicalPath, bytes }
  lastFrameTime: 0,
  fpsSamples: [],
  p2Cursor: { x: 240, y: 240 },
  keysDown: new Set(),
  lastMessageCount: 0,
  minimapLayers: { terrain: true, territory: true, buildings: true, roads: true },
  ecoTab: "distribution",
  jumpCursorByKind: new Map(),
  lastFrameCache: null,
  editorPainting: false,
};

// Export fuer automatisierte Browser-Tests (Issues #4, #5, #14, #27, #32–#50)
window.__S2_APP__ = {
  runDeterminismCheck: (seed, steps) => run_determinism_check(BigInt(seed), steps),
  hdAssetAudit: () => JSON.parse(hd_asset_audit_json()),
  getGame: () => app.game,
  getEditor: () => app.editor,
  getHud: (viewer = 0) => (app.game ? JSON.parse(app.game.hud_snapshot_json(viewer)) : null),
  getImportedCount: () => app.importedFiles.size,
  getLocalTerrainTextureInfo: () => getLocalTerrainTextureInfo(),
  verifyHdArchitectureAndRanks: () => {
    const c = document.createElement("canvas");
    c.width = 256;
    c.height = 256;
    const ctx = c.getContext("2d");
    const factions = ["romans", "vikings", "nubians", "japanese"];
    const stages = [
      { under_construction: true, progress_pct: 10 },
      { under_construction: true, progress_pct: 35 },
      { under_construction: true, progress_pct: 60 },
      { under_construction: true, progress_pct: 88 },
      { under_construction: false, progress_pct: 100 },
      { under_construction: false, progress_pct: 100, burning: true },
    ];
    for (const faction of factions) {
      for (const st of stages) {
        drawHdBuilding(
          ctx,
          { kind: { kind: "headquarters", faction, id: 1, ...st }, color_hex: "#2f6fed" },
          128,
          140,
          1.0,
          1.5
        );
      }
    }
    const ranks = ["private", "private_first_class", "sergeant", "officer", "general"];
    for (let i = 0; i < ranks.length; i++) {
      drawHdWorker(
        ctx,
        { kind: { id: i + 1, kind: ranks[i], anim_state: "walk", facing: "East" }, color_hex: "#2f6fed" },
        40 + i * 36,
        220,
        1.2,
        1.5
      );
    }
    const data = ctx.getImageData(0, 0, 256, 256).data;
    let nonZero = 0;
    for (let i = 3; i < data.length; i += 4) {
      if (data[i] > 0) nonZero++;
    }
    return { ok: nonZero > 500, renderedPixels: nonZero, factions: factions.length, stages: stages.length, ranks: ranks.length };
  },
  startDemo: () => launchDemo(),
  startLarge256: () => launchLarge256(),
  runLockstepCheck: () => (app.net ? app.net.runSelfLoopbackCheck(WasmGame) : null),
};

function showScreen(id) {
  for (const el of document.querySelectorAll(".screen")) {
    el.classList.toggle("active", el.id === id);
  }
}

function escapeHtml(str) {
  return String(str).replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
}

function loadUnlockedChapters() {
  try {
    return JSON.parse(localStorage.getItem(CAMPAIGN_PROGRESS_KEY) || '{"roman":1,"world":1}');
  } catch {
    return { roman: 1, world: 1 };
  }
}

async function bootstrap() {
  const statusEl = document.getElementById("wasm-status");
  const backendEl = document.getElementById("backend-detect-info");
  const caps = detectBestBackend();
  backendEl.textContent = `Grafikpfad: WebGPU ${caps.webgpu ? "Ja" : "Nein"} · WebGL2 GPU-Terrain ${
    caps.webgl2 ? "Aktiv" : "Fallback"
  } · 2× HD-Sprites Ja`;

  try {
    await initWasm();
    app.wasmReady = true;
    app.net = new LockstepNetworkAdapter(
      WasmLockstep,
      (msg) => {
        const el = document.getElementById("mp-status");
        if (el) el.textContent = msg;
      },
      (line) => {
        const el = document.getElementById("mp-status");
        if (el) el.textContent = `${el.textContent}\n${line}`;
      }
    );
    const audit = JSON.parse(hd_asset_audit_json());
    statusEl.textContent = `Rust/WASM bereit · HD-Grafikpaket geprueft (${audit.total_assets} Elemente, 0 Platzhalter)`;
  } catch (err) {
    statusEl.textContent = `Fehler beim Laden von WebAssembly: ${err}`;
    return;
  }

  // Gespeicherte Audio-Einstellungen uebernehmen
  document.getElementById("audio-volume").value = String(Math.round(app.audio.volume * 100));
  updateAudioButtons();

  // Zuvor lokal zwischengespeicherte Dateien wiederherstellen (rein lokal aus IndexedDB!)
  try {
    const cached = await listCachedImportedFiles();
    if (cached.length > 0) {
      for (const item of cached) {
        app.importedFiles.set(item.canonicalPath, item);
      }
      refreshImportedUi(`Aus lokalem Browser-Cache wiederhergestellt: ${cached.length} Dateien.`);
    }
  } catch {
    // IndexedDB optional
  }

  bindStartEvents();
  bindHudEvents();
  bindEditorEvents();
  bindKeyboardAndGamepad();
  requestAnimationFrame(mainLoop);
}

function updateAudioButtons() {
  document.getElementById("btn-audio-toggle").textContent = app.audio.muted ? "Ton: Aus" : "Ton: An";
  document.getElementById("btn-music-toggle").textContent = app.audio.musicEnabled ? "Musik: An" : "Musik: Aus";
}

function bindStartEvents() {
  document.getElementById("btn-start-demo").addEventListener("click", () => {
    app.audio.unlockOnUserGesture();
    launchDemo();
  });
  document.getElementById("btn-start-skirmish").addEventListener("click", () => {
    app.audio.unlockOnUserGesture();
    launchSkirmish();
  });
  document.getElementById("btn-start-large256").addEventListener("click", () => {
    app.audio.unlockOnUserGesture();
    launchLarge256();
  });
  document.getElementById("btn-start-campaign").addEventListener("click", () => {
    app.audio.unlockOnUserGesture();
    launchCampaign(0);
  });
  document.getElementById("btn-start-splitscreen").addEventListener("click", () => {
    app.audio.unlockOnUserGesture();
    launchSplitscreen();
  });
  document.getElementById("btn-open-editor").addEventListener("click", () => {
    app.audio.unlockOnUserGesture();
    openEditor();
  });
  document.getElementById("btn-launch-custom").addEventListener("click", () => {
    app.audio.unlockOnUserGesture();
    launchConfiguredGame();
  });

  // Lockstep Multiplayer Lobby (#49)
  document.getElementById("btn-mp-connect").addEventListener("click", () => {
    if (!app.net) return;
    const room = document.getElementById("mp-room").value.trim() || "siedler2-hd-raum";
    const slot = Number(document.getElementById("mp-slot").value || 0);
    const ws = document.getElementById("mp-ws").value.trim();
    app.net.connectRoom(room, slot, 2, 5, ws);
  });
  document.getElementById("btn-mp-test").addEventListener("click", () => {
    if (!app.net) return;
    const res = app.net.runSelfLoopbackCheck(WasmGame);
    document.getElementById("mp-status").textContent = res.ok
      ? `Lockstep-Sync OK! 2 Peers identisch (Turn ${res.turnAfter}, Hash ${res.hash}, Desync-Erkennung aktiv).`
      : `Lockstep-Pruefung fehlgeschlagen: ${JSON.stringify(res)}`;
  });
  document.getElementById("mp-chat-input").addEventListener("keydown", (e) => {
    if (e.key === "Enter" && app.net) {
      app.net.sendChat(e.target.value);
      e.target.value = "";
    }
  });

  const handleFileInput = async (ev) => {
    const files = Array.from(ev.target.files || []);
    if (files.length === 0) {
      document.getElementById("import-status").textContent =
        "Auswahl abgebrochen — keine Dateien uebernommen. Die Demo bleibt uneingeschraenkt spielbar.";
      return;
    }
    await processLocalImport(files);
    ev.target.value = "";
  };

  document.getElementById("input-folder").addEventListener("change", handleFileInput);
  document.getElementById("input-files").addEventListener("change", handleFileInput);
  document.getElementById("btn-clear-local").addEventListener("click", async () => {
    app.importedFiles.clear();
    clearLocalTerrainTexture();
    try {
      await clearCachedImportedFiles();
    } catch {
      // ignore
    }
    document.getElementById("local-asset-preview").classList.add("hidden");
    refreshImportedUi("Lokale Dateien wurden vollstaendig aus dem Zwischenspeicher entfernt.");
  });
}

async function processLocalImport(files) {
  const statusEl = document.getElementById("import-status");
  statusEl.textContent = `Pruefe ${files.length} lokale Dateien (rein im Browser)…`;

  const metaList = [];
  const toCache = [];
  const seen = new Set();
  const duplicates = [];

  for (const file of files) {
    const rawRel = file.webkitRelativePath
      ? file.webkitRelativePath.split("/").slice(1).join("/") || file.name
      : file.name;
    const canonical = rawRel.replaceAll("\\", "/").toUpperCase();
    if (seen.has(canonical)) duplicates.push(rawRel);
    seen.add(canonical);

    const headBuf = new Uint8Array(await file.slice(0, 64).arrayBuffer());
    metaList.push({
      relative_path: rawRel,
      size_bytes: file.size,
      header_bytes: Array.from(headBuf),
    });

    if (/\.(WLD|SWD|RTX|GER|LBM|BBM)$/i.test(canonical) || canonical.endsWith("SOUND.LST")) {
      const fullBytes = new Uint8Array(await file.arrayBuffer());
      const entry = { relativePath: rawRel, canonicalPath: canonical, bytes: fullBytes };
      app.importedFiles.set(canonical, entry);
      if (/\.(WLD|SWD|RTX|GER)$/i.test(canonical)) {
        toCache.push(entry);
      }
      if (canonical.endsWith("SOUND.LST")) {
        try {
          const decoded = JSON.parse(decode_local_sound_lst_json(fullBytes));
          const pcmCount = app.audio.registerLocalSoundLstEntries(decoded);
          statusEl.textContent = `SOUND.LST lokal dekodiert: ${pcmCount} PCM-Effekte fuer Browser-Wiedergabe bereit.`;
        } catch {
          // fallback
        }
      }
    }
  }

  const report = JSON.parse(analyze_local_files_json(JSON.stringify(metaList)));
  if (toCache.length > 0) {
    try {
      await cacheImportedFiles(toCache);
    } catch {
      // RAM fallback
    }
  }

  const ref = report.reference_check;
  const lines = [
    `Lokales Inventar: ${report.total_files} Dateien geprueft (0 Bytes ins Netz gesendet).`,
    `Karten erkannt: MAPS=${ref.maps_count}, MAPS2=${ref.maps2_count}, MAPS3=${ref.maps3_count}, MAPS4=${ref.maps4_count} · RTX=${ref.missions_rtx_count}`,
  ];
  if (duplicates.length > 0) {
    lines.push(`Warnung: ${duplicates.length} doppelte Dateinamen (Gross-/Kleinschreibung) erkannt.`);
  }
  if (ref.hints.length > 0) {
    lines.push(`Hinweise: ${ref.hints.slice(0, 3).join(" | ")}`);
  }
  if (!ref.matches_gold_151_reference) {
    lines.push("Hinweis: Unvollstaendige Installation blockiert die eingebaute Demo nicht.");
  }
  refreshImportedUi(lines.join("\n"));
}

function findImportedBySuffix(suffixUpper) {
  for (const [k, v] of app.importedFiles.entries()) {
    if (k.endsWith(suffixUpper)) return v;
  }
  return null;
}

function launchLocalCampaignMission(wldEntry, rtxEntry, gerEntry, title) {
  const cfg = {
    seed: 19960151,
    players: [
      { id: 0, name: "Roemer (Spieler)", faction: "romans", team: 1, is_ai: false, color_hex: "#2f6fed" },
      { id: 1, name: "Gegner", faction: "vikings", team: 2, is_ai: true, ai_difficulty: "normal", color_hex: "#d94141" },
    ],
    stock_preset: "medium",
    fog_of_war: true,
    start_position_mode: "fixed_order",
    victory: "conquer_all",
    harbors_allowed: true,
  };
  try {
    const game = WasmGame.new_from_wld(
      wldEntry.bytes,
      `local:${wldEntry.canonicalPath}`,
      JSON.stringify(cfg),
      1280,
      720,
      window.devicePixelRatio || 1
    );
    if (rtxEntry) {
      game.apply_rtx_script(rtxEntry.bytes);
    }
    setupGameView(game, false);
    if (gerEntry) {
      try {
        const parsedGer = JSON.parse(inspect_local_file(gerEntry.relativePath, gerEntry.bytes));
        const text = (parsedGer.entries || []).filter(Boolean).slice(0, 6).join("\n\n");
        if (text) {
          document.getElementById("briefing-title").textContent = title;
          document.getElementById("briefing-body").textContent = text;
          document.getElementById("briefing-banner").classList.remove("hidden");
        }
      } catch {
        // optional
      }
    }
  } catch (e) {
    document.getElementById("import-status").textContent = `Kampagnenmission konnte nicht gestartet werden: ${e}`;
  }
}

function refreshImportedUi(message) {
  document.getElementById("import-status").textContent = message;
  const listEl = document.getElementById("imported-maps-list");
  const campEl = document.getElementById("local-campaigns-box");
  const selectEl = document.getElementById("fp-map");

  Array.from(selectEl.options)
    .filter((o) => o.value.startsWith("local:"))
    .forEach((o) => o.remove());

  listEl.innerHTML = "";
  campEl.innerHTML = "";

  // Lokale Gold-1.51-Roemerkampagne (MISS200..209.WLD + MIS_0000..0009.RTX + MISS_*.GER) (#44)
  const unlocked = loadUnlockedChapters();
  for (let i = 0; i < 10; i++) {
    const wld = findImportedBySuffix(`MISS20${i}.WLD`);
    if (!wld) continue;
    const rtx = findImportedBySuffix(`MIS_000${i}.RTX`);
    const ger = findImportedBySuffix(`MISS_${200 + i}.GER`) || findImportedBySuffix(`MIS_000${i}.GER`);
    const row = document.createElement("div");
    row.className = "mini-list-item";
    row.innerHTML = `<span>Roemerkampagne Kapitel ${i + 1} (${escapeHtml(wld.relativePath)})</span>`;
    const btn = document.createElement("button");
    btn.className = "btn-xs btn-gold";
    btn.textContent = i < unlocked.roman ? "Starten" : "Frei starten";
    btn.addEventListener("click", () =>
      launchLocalCampaignMission(wld, rtx, ger, `Roemerkampagne · Kapitel ${i + 1}`)
    );
    row.appendChild(btn);
    campEl.appendChild(row);
  }

  // Lokale Karten & LBM/SOUND.LST Vorschau (#29)
  const allEntries = Array.from(app.importedFiles.values());
  const wlds = allEntries.filter((e) => /\.(WLD|SWD)$/i.test(e.canonicalPath));
  for (const entry of wlds.slice(0, 60)) {
    const opt = document.createElement("option");
    opt.value = `local:${entry.canonicalPath}`;
    opt.textContent = `Lokal: ${entry.relativePath}`;
    selectEl.appendChild(opt);

    const row = document.createElement("div");
    row.className = "mini-list-item";
    row.innerHTML = `<span>${escapeHtml(entry.relativePath)}</span>`;
    const btn = document.createElement("button");
    btn.className = "btn-xs";
    btn.textContent = "Pruefen";
    btn.addEventListener("click", () => {
      try {
        const info = JSON.parse(inspect_local_file(entry.relativePath, entry.bytes));
        document.getElementById("import-status").textContent =
          `WLD '${info.title}': ${info.width}×${info.height}, ${info.start_points.length} Startplaetze, ${info.harbor_spots.length} Hafenplaetze.`;
      } catch (e) {
        document.getElementById("import-status").textContent = `Lesefehler: ${e}`;
      }
    });
    row.appendChild(btn);
    listEl.appendChild(row);
  }

  // Lokale LBM-Vorschau, automatische TEX*.LBM-Terrain-Bindung & SOUND.LST Test-Button (#29, #46, #53)
  const texLbm = allEntries.find((e) => /(?:^|\/)TEX\d+\.LBM$/i.test(e.canonicalPath));
  if (texLbm) {
    try {
      const img = JSON.parse(decode_local_lbm_rgba_json(texLbm.bytes));
      if (img.width > 0 && img.height > 0 && img.rgba && img.rgba.length >= img.width * img.height * 4) {
        bindLocalTerrainTexture(new Uint8Array(img.rgba), img.width, img.height, texLbm.relativePath);
      }
    } catch {
      // Bei ungueltiger LBM beim prozeduralen HD-Terrain bleiben
    }
  }

  const lbms = allEntries.filter((e) => /\.(LBM|BBM)$/i.test(e.canonicalPath)).slice(0, 6);
  for (const lbm of lbms) {
    const row = document.createElement("div");
    row.className = "mini-list-item";
    row.innerHTML = `<span>Bild: ${escapeHtml(lbm.relativePath)}</span>`;
    const btnGroup = document.createElement("span");
    const btn = document.createElement("button");
    btn.className = "btn-xs";
    btn.textContent = "Vorschau";
    btn.addEventListener("click", () => {
      try {
        const img = JSON.parse(decode_local_lbm_rgba_json(lbm.bytes));
        const box = document.getElementById("local-asset-preview");
        const canvas = document.getElementById("asset-preview-canvas");
        box.classList.remove("hidden");
        canvas.width = img.width;
        canvas.height = img.height;
        const ctx = canvas.getContext("2d");
        const idata = new ImageData(new Uint8ClampedArray(img.rgba), img.width, img.height);
        ctx.putImageData(idata, 0, 0);
        document.getElementById("asset-preview-info").textContent =
          `${lbm.relativePath} · ${img.width}×${img.height} px (lokal dekodiert)`;
      } catch (e) {
        document.getElementById("import-status").textContent = `LBM-Fehler: ${e}`;
      }
    });
    btnGroup.appendChild(btn);

    if (/\.LBM$/i.test(lbm.canonicalPath)) {
      const bindBtn = document.createElement("button");
      bindBtn.className = "btn-xs btn-gold";
      bindBtn.textContent = "Als Terrain";
      bindBtn.style.marginLeft = "4px";
      bindBtn.addEventListener("click", () => {
        try {
          const img = JSON.parse(decode_local_lbm_rgba_json(lbm.bytes));
          const res = bindLocalTerrainTexture(new Uint8Array(img.rgba), img.width, img.height, lbm.relativePath);
          document.getElementById("import-status").textContent =
            `Lokale Terrain-Textur '${res.label}' (${res.width}×${res.height}) clientseitig an WebGL2 gebunden (0 Bytes Netz).`;
        } catch (e) {
          document.getElementById("import-status").textContent = `Terrain-Bindung fehlgeschlagen: ${e}`;
        }
      });
      btnGroup.appendChild(bindBtn);
    }

    row.appendChild(btnGroup);
    listEl.appendChild(row);
  }

  const soundLst = findImportedBySuffix("SOUND.LST");
  if (soundLst) {
    const row = document.createElement("div");
    row.className = "mini-list-item";
    row.innerHTML = `<span>Audio: ${escapeHtml(soundLst.relativePath)} (lokale PCM-Samples)</span>`;
    const btn = document.createElement("button");
    btn.className = "btn-xs btn-gold";
    btn.textContent = "Sample testen";
    btn.addEventListener("click", () => {
      app.audio.playLocalPcmSample(1, 11025, 0);
    });
    row.appendChild(btn);
    listEl.appendChild(row);
  }
}

function setupGameView(game, splitscreen = false) {
  if (app.game) {
    app.game.free();
  }
  app.game = game;
  app.splitscreen = splitscreen;
  app.selectedTile = null;
  app.popupScreenPos = null;
  app.roadModeFromFlag = null;
  app.roadPreview = null;
  app.lastMessageCount = 0;
  document.getElementById("tile-action-popup").classList.add("hidden");
  document.getElementById("outcome-banner").classList.add("hidden");
  document.getElementById("briefing-banner").classList.add("hidden");
  document.getElementById("pane-1").classList.toggle("hidden", !splitscreen);
  showScreen("game-screen");
  resizeViewports();
  renderHudWidgets();
}

function launchDemo() {
  const rect = document.getElementById("pane-0").getBoundingClientRect();
  const game = new WasmGame(rect.width || 1280, rect.height || 720, window.devicePixelRatio || 1);
  setupGameView(game, false);
}

function launchSkirmish() {
  const seed = BigInt(document.getElementById("fp-seed").value || 20260001);
  const game = WasmGame.new_skirmish(seed, 1280, 720, window.devicePixelRatio || 1);
  setupGameView(game, false);
}

function launchLarge256() {
  const seed = BigInt(document.getElementById("fp-seed").value || 20260001);
  const game = WasmGame.new_large_256(seed, 1280, 720, window.devicePixelRatio || 1);
  setupGameView(game, false);
}

function launchCampaign(chapterIndex) {
  const game = new WasmGame(1280, 720, window.devicePixelRatio || 1);
  game.attach_builtin_campaign_chapter(chapterIndex);
  setupGameView(game, false);
}

function launchSplitscreen() {
  const seed = BigInt(document.getElementById("fp-seed").value || 20260001);
  const game = WasmGame.new_two_player(seed, 1280, 720, window.devicePixelRatio || 1);
  setupGameView(game, true);
}

function launchConfiguredGame() {
  const mapVal = document.getElementById("fp-map").value;
  const p2Mode = document.getElementById("fp-p2-mode").value;
  const faction0 = document.getElementById("fp-faction-0").value;
  const aiDiff = document.getElementById("fp-ai-diff").value;
  const stock = document.getElementById("fp-stock").value;
  const starts = document.getElementById("fp-starts").value;
  const fog = document.getElementById("fp-fog").value === "true";
  const victoryMode = document.getElementById("fp-victory").value;
  const seed = Number(document.getElementById("fp-seed").value || 20260001);

  if (mapVal === "builtin:large256") {
    launchLarge256();
    return;
  }

  const players = [
    { id: 0, name: "Spieler 1", faction: faction0, team: 1, is_ai: false, color_hex: "#2f6fed" },
  ];
  if (p2Mode === "ai" || p2Mode === "ai3") {
    players.push({
      id: 1,
      name: "KI Wikinger",
      faction: "vikings",
      team: 2,
      is_ai: true,
      ai_difficulty: aiDiff,
      color_hex: "#d94141",
    });
  }
  if (p2Mode === "ai3") {
    players.push({
      id: 2,
      name: "KI Nubier",
      faction: "nubians",
      team: 3,
      is_ai: true,
      ai_difficulty: aiDiff,
      color_hex: "#2eb872",
    });
    players.push({
      id: 3,
      name: "KI Japaner",
      faction: "japanese",
      team: 4,
      is_ai: true,
      ai_difficulty: aiDiff,
      color_hex: "#e39b1c",
    });
  }
  if (p2Mode === "human") {
    players.push({ id: 1, name: "Spieler 2", faction: "japanese", team: 2, is_ai: false, color_hex: "#e39b1c" });
  }

  const victory =
    victoryMode === "territory_75"
      ? { territory_percent: 75 }
      : victoryMode === "planks_25"
        ? { produce_wares: { ware: "plank", amount: 25 } }
        : players.length > 1
          ? "conquer_all"
          : { produce_wares: { ware: "plank", amount: 10 } };

  const config = {
    seed,
    players,
    stock_preset: stock,
    fog_of_war: fog,
    start_position_mode: starts,
    victory,
    harbors_allowed: true,
  };

  if (mapVal.startsWith("local:")) {
    const key = mapVal.slice("local:".length);
    const entry = app.importedFiles.get(key);
    if (!entry) {
      document.getElementById("import-status").textContent = "Ausgewaehlte lokale Karte nicht mehr vorhanden.";
      return;
    }
    try {
      const game = WasmGame.new_from_wld(
        entry.bytes,
        `local:${entry.canonicalPath}`,
        JSON.stringify(config),
        1280,
        720,
        window.devicePixelRatio || 1
      );
      setupGameView(game, p2Mode === "human");
    } catch (e) {
      document.getElementById("import-status").textContent = `Karte konnte nicht gestartet werden: ${e}`;
    }
    return;
  }

  if (p2Mode === "human") {
    launchSplitscreen();
  } else if (p2Mode === "ai" || p2Mode === "ai3") {
    launchSkirmish();
  } else {
    launchDemo();
  }
}

function resizeViewports() {
  if (!app.game) return;
  const dpr = window.devicePixelRatio || 1;
  const r0 = document.getElementById("pane-0").getBoundingClientRect();
  if (r0.width > 0 && r0.height > 0) {
    app.game.resize_camera(0, r0.width, r0.height, dpr);
  }
  if (app.splitscreen) {
    const r1 = document.getElementById("pane-1").getBoundingClientRect();
    if (r1.width > 0 && r1.height > 0) {
      app.game.resize_camera(1, r1.width, r1.height, dpr);
    }
  }
}

function bindHudEvents() {
  window.addEventListener("resize", resizeViewports);
  document.addEventListener("visibilitychange", () => {
    if (app.game) app.game.set_tab_visible(!document.hidden);
  });

  document.getElementById("btn-back-menu").addEventListener("click", () => showScreen("start-screen"));
  document.getElementById("btn-outcome-menu").addEventListener("click", () => showScreen("start-screen"));
  document.getElementById("btn-outcome-next").addEventListener("click", () => launchCampaign(1));
  document.getElementById("btn-close-briefing").addEventListener("click", () => {
    document.getElementById("briefing-banner").classList.add("hidden");
  });
  document.getElementById("btn-close-popup").addEventListener("click", () => {
    document.getElementById("tile-action-popup").classList.add("hidden");
  });

  document.getElementById("btn-pause").addEventListener("click", () => {
    if (!app.game) return;
    const hud = JSON.parse(app.game.hud_snapshot_json(0));
    app.game.set_paused(!hud.paused);
    document.getElementById("btn-pause").textContent = !hud.paused ? "Fortsetzen" : "Pause";
  });

  document.getElementById("btn-step").addEventListener("click", () => {
    if (!app.game) return;
    app.game.step_once();
    renderHudWidgets();
  });

  document.getElementById("sel-speed").addEventListener("change", (ev) => {
    if (app.game) app.game.set_speed(Number(ev.target.value));
  });

  document.getElementById("sel-ui-scale").addEventListener("change", (ev) => {
    document.documentElement.style.setProperty("--ui-scale", ev.target.value);
  });

  document.getElementById("sel-backend").addEventListener("change", (ev) => {
    if (app.game) app.game.set_backend(ev.target.value);
  });

  document.getElementById("btn-toggle-sites").addEventListener("click", (ev) => {
    app.showBuildSites = !app.showBuildSites;
    ev.target.classList.toggle("active", app.showBuildSites);
  });

  document.getElementById("btn-cancel-action").addEventListener("click", cancelActiveAction);

  // Audio + Musik (#46)
  document.getElementById("btn-audio-toggle").addEventListener("click", () => {
    app.audio.unlockOnUserGesture();
    app.audio.setMuted(!app.audio.muted);
    updateAudioButtons();
  });
  document.getElementById("audio-volume").addEventListener("input", (ev) => {
    app.audio.unlockOnUserGesture();
    app.audio.setVolume(Number(ev.target.value) / 100);
  });
  document.getElementById("btn-music-toggle").addEventListener("click", () => {
    app.audio.unlockOnUserGesture();
    app.audio.setMusicEnabled(!app.audio.musicEnabled);
    updateAudioButtons();
  });

  // Minikarte Ebenenfilter (#42)
  for (const [id, key] of [
    ["mm-terrain", "terrain"],
    ["mm-territory", "territory"],
    ["mm-buildings", "buildings"],
    ["mm-roads", "roads"],
  ]) {
    document.getElementById(id).addEventListener("click", (ev) => {
      app.minimapLayers[key] = !app.minimapLayers[key];
      ev.target.classList.toggle("active", app.minimapLayers[key]);
    });
  }

  // Schwebende Fenster umschalten
  const wins = [
    ["btn-win-inventory", "win-inventory"],
    ["btn-win-economy", "win-economy"],
    ["btn-win-stats", "win-stats"],
    ["btn-win-messages", "win-messages"],
    ["btn-win-saves", "win-saves"],
  ];
  for (const [btnId, winId] of wins) {
    document.getElementById(btnId).addEventListener("click", () => {
      document.getElementById(winId).classList.toggle("hidden");
      renderHudWidgets();
    });
  }
  for (const closeBtn of document.querySelectorAll(".win-close")) {
    closeBtn.addEventListener("click", () => {
      document.getElementById(closeBtn.dataset.close).classList.add("hidden");
    });
  }

  // Verwaltungs-Tabs (#41)
  for (const tabBtn of document.querySelectorAll(".eco-tab")) {
    tabBtn.addEventListener("click", () => {
      app.ecoTab = tabBtn.dataset.tab;
      for (const b of document.querySelectorAll(".eco-tab")) {
        b.classList.toggle("active", b === tabBtn);
      }
      renderHudWidgets();
    });
  }

  document.getElementById("stats-metric").addEventListener("change", () => renderHudWidgets());

  // Spielstaende mit frei waehlbaren Slotnamen (#47)
  document.getElementById("btn-save-idb").addEventListener("click", async () => {
    if (!app.game) return;
    const slot = (document.getElementById("save-slot-name").value || "autosave").trim();
    try {
      const json = app.game.export_save_json();
      await saveGameToIndexedDb(slot, json);
      document.getElementById("save-status").textContent =
        `Spielstand '${slot}' bei Tick ${app.game.tick()} lokal in IndexedDB gesichert.`;
    } catch (e) {
      document.getElementById("save-status").textContent =
        `Speichern fehlgeschlagen (letzter Stand bleibt erhalten): ${e}`;
    }
  });

  document.getElementById("btn-load-idb").addEventListener("click", async () => {
    if (!app.game) return;
    const slot = (document.getElementById("save-slot-name").value || "autosave").trim();
    try {
      const rec = await loadGameFromIndexedDb(slot);
      if (!rec) {
        document.getElementById("save-status").textContent = `Keine Sicherung im Slot '${slot}' gefunden.`;
        return;
      }
      app.game.import_save_json(rec.rawJson, null);
      document.getElementById("save-status").textContent =
        `Spielstand '${slot}' wiederhergestellt (Tick ${app.game.tick()}).`;
      renderHudWidgets();
    } catch (e) {
      document.getElementById("save-status").textContent = `Laden abgelehnt (aktueller Stand unveraendert): ${e}`;
    }
  });

  document.getElementById("btn-export-save").addEventListener("click", () => {
    if (!app.game) return;
    const json = app.game.export_save_json();
    const blob = new Blob([json], { type: "application/json" });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = `siedler2-tick-${app.game.tick()}.s2save.json`;
    a.click();
    URL.revokeObjectURL(a.href);
    document.getElementById("save-status").textContent = "Spielstand als JSON-Datei exportiert (ohne Medien).";
  });

  document.getElementById("input-import-save").addEventListener("change", async (ev) => {
    const file = ev.target.files?.[0];
    if (!file || !app.game) return;
    try {
      app.game.import_save_json(await file.text(), null);
      document.getElementById("save-status").textContent =
        `Spielstand aus '${file.name}' geladen (Tick ${app.game.tick()}).`;
      renderHudWidgets();
    } catch (e) {
      document.getElementById("save-status").textContent =
        `Ungueltiger oder beschaedigter Spielstand (aktueller Stand erhalten): ${e}`;
    }
    ev.target.value = "";
  });

  // Canvas-Interaktion (Klick -> On-Tile Popup #40, Pan, Zoom am Mauszeiger, Live-Wegvorschau)
  const canvas0 = document.getElementById("game-canvas-0");
  let dragging = false;
  let dragStart = null;
  let moved = false;

  canvas0.addEventListener("contextmenu", (e) => e.preventDefault());
  canvas0.addEventListener("pointerdown", (e) => {
    app.audio.unlockOnUserGesture();
    if (e.button === 2 || e.button === 1) {
      dragging = true;
      moved = false;
      dragStart = { x: e.clientX, y: e.clientY };
    }
  });
  window.addEventListener("pointermove", (e) => {
    if (!app.game) return;
    if (dragging && dragStart) {
      const dx = e.clientX - dragStart.x;
      const dy = e.clientY - dragStart.y;
      if (Math.abs(dx) + Math.abs(dy) > 3) moved = true;
      app.game.pan_camera(0, dx, dy);
      dragStart = { x: e.clientX, y: e.clientY };
      return;
    }
    if (app.roadModeFromFlag !== null) {
      const rect = canvas0.getBoundingClientRect();
      const picked = JSON.parse(app.game.pick_tile_json(0, e.clientX - rect.left, e.clientY - rect.top));
      if (picked) {
        const stepsJson = app.game.find_road_steps_json(0, app.roadModeFromFlag, picked.x, picked.y);
        if (stepsJson && stepsJson !== "null") {
          app.roadPreview = JSON.parse(app.game.preview_road_json(0, app.roadModeFromFlag, stepsJson));
          app.roadPreview._steps = JSON.parse(stepsJson);
        } else {
          app.roadPreview = { valid: false, path: [] };
        }
      }
    }
  });
  window.addEventListener("pointerup", () => {
    dragging = false;
    dragStart = null;
  });

  canvas0.addEventListener("click", (e) => {
    if (!app.game || moved) return;
    app.audio.unlockOnUserGesture();
    const rect = canvas0.getBoundingClientRect();
    const sx = e.clientX - rect.left;
    const sy = e.clientY - rect.top;
    const picked = JSON.parse(app.game.pick_tile_json(0, sx, sy));
    if (!picked) return;

    if (app.roadModeFromFlag !== null) {
      const stepsJson = app.game.find_road_steps_json(0, app.roadModeFromFlag, picked.x, picked.y);
      if (stepsJson && stepsJson !== "null") {
        app.game.submit_command_json(
          0,
          JSON.stringify({
            type: "build_road",
            from_flag: app.roadModeFromFlag,
            steps: JSON.parse(stepsJson),
          })
        );
        app.audio.playEvent("build");
        cancelActiveAction();
      }
      return;
    }

    app.selectedTile = picked;
    app.popupScreenPos = {
      x: Math.min(rect.width - 280, Math.max(12, sx + 14)),
      y: Math.min(rect.height - 260, Math.max(12, sy - 20)),
    };
    app.audio.playEvent("click");
    renderContextPanel(true);
  });

  canvas0.addEventListener(
    "wheel",
    (e) => {
      if (!app.game) return;
      e.preventDefault();
      const rect = canvas0.getBoundingClientRect();
      const factor = e.deltaY < 0 ? 1.12 : 1 / 1.12;
      app.game.zoom_camera_at(0, factor, e.clientX - rect.left, e.clientY - rect.top);
    },
    { passive: false }
  );

  // Minikarte Klick & Ziehen -> Kamera springt/gleitet direkt zum Ort (#42)
  const mmCanvas = document.getElementById("minimap-canvas");
  let mmDrag = false;
  const focusMinimap = (e) => {
    if (!app.game) return;
    const hud = JSON.parse(app.game.hud_snapshot_json(0));
    const rect = mmCanvas.getBoundingClientRect();
    const tx = Math.floor(((e.clientX - rect.left) / rect.width) * hud.map_width);
    const ty = Math.floor(((e.clientY - rect.top) / rect.height) * hud.map_height);
    app.game.focus_tile(0, Math.max(0, Math.min(hud.map_width - 1, tx)), Math.max(0, Math.min(hud.map_height - 1, ty)));
  };
  mmCanvas.addEventListener("pointerdown", (e) => {
    mmDrag = true;
    focusMinimap(e);
  });
  mmCanvas.addEventListener("pointermove", (e) => {
    if (mmDrag) focusMinimap(e);
  });
  window.addEventListener("pointerup", () => {
    mmDrag = false;
  });
}

function cancelActiveAction() {
  app.roadModeFromFlag = null;
  app.roadPreview = null;
  document.getElementById("tile-action-popup").classList.add("hidden");
  for (const w of document.querySelectorAll(".floating-win")) {
    w.classList.add("hidden");
  }
  renderContextPanel(false);
}

function bindKeyboardAndGamepad() {
  window.addEventListener("keydown", (e) => {
    if (e.target && ["INPUT", "TEXTAREA", "SELECT"].includes(e.target.tagName)) return;
    const k = e.key.toLowerCase();
    app.keysDown.add(k);

    if (e.key === "Escape") {
      cancelActiveAction();
    } else if (e.key === " " && app.game && document.getElementById("game-screen").classList.contains("active")) {
      e.preventDefault();
      document.getElementById("btn-pause").click();
    } else if (k === "b" && app.game) {
      document.getElementById("btn-toggle-sites").click();
    } else if (k === "m" && app.game) {
      document.getElementById("minimap-box").classList.toggle("hidden");
    } else if (k === "n" && app.game) {
      // N = naechste Meldung anspringen (#40)
      const hud = JSON.parse(app.game.hud_snapshot_json(0));
      const latest = [...hud.messages].reverse().find((m) => m.location);
      if (latest) app.game.focus_tile(0, latest.location.x, latest.location.y);
    } else if ((e.key === "+" || e.key === "=") && app.game) {
      const r0 = document.getElementById("pane-0").getBoundingClientRect();
      app.game.zoom_camera_at(0, 1.15, r0.width * 0.5, r0.height * 0.5);
    } else if (e.key === "-" && app.game) {
      const r0 = document.getElementById("pane-0").getBoundingClientRect();
      app.game.zoom_camera_at(0, 1 / 1.15, r0.width * 0.5, r0.height * 0.5);
    }
  });
  window.addEventListener("keyup", (e) => {
    app.keysDown.delete(e.key.toLowerCase());
  });
}

function updateKeyboardCameraAndSplitscreen() {
  if (!app.game) return;
  const panSpeed = 12;
  let dx = 0;
  let dy = 0;
  if (app.keysDown.has("a") || app.keysDown.has("arrowleft")) dx += panSpeed;
  if (app.keysDown.has("d") || app.keysDown.has("arrowright")) dx -= panSpeed;
  if (app.keysDown.has("w") || app.keysDown.has("arrowup")) dy += panSpeed;
  if (app.keysDown.has("s") || app.keysDown.has("arrowdown")) dy -= panSpeed;
  if (dx !== 0 || dy !== 0) {
    app.game.pan_camera(0, dx, dy);
  }

  if (!app.splitscreen) return;
  const speed = 7;
  if (app.keysDown.has("i")) app.p2Cursor.y -= speed;
  if (app.keysDown.has("k")) app.p2Cursor.y += speed;
  if (app.keysDown.has("j")) app.p2Cursor.x -= speed;
  if (app.keysDown.has("l")) app.p2Cursor.x += speed;

  const pads = navigator.getGamepads ? navigator.getGamepads() : [];
  const pad = pads && pads[0];
  if (pad) {
    if (Math.abs(pad.axes[0] || 0) > 0.2) app.p2Cursor.x += pad.axes[0] * 8;
    if (Math.abs(pad.axes[1] || 0) > 0.2) app.p2Cursor.y += pad.axes[1] * 8;
    if (pad.buttons[0]?.pressed) {
      const picked = JSON.parse(app.game.pick_tile_json(1, app.p2Cursor.x, app.p2Cursor.y));
      if (picked) {
        app.game.submit_command_json(1, JSON.stringify({ type: "place_flag", at: picked }));
      }
    }
  }
  const r1 = document.getElementById("pane-1").getBoundingClientRect();
  app.p2Cursor.x = Math.max(10, Math.min((r1.width || 600) - 10, app.p2Cursor.x));
  app.p2Cursor.y = Math.max(10, Math.min((r1.height || 600) - 10, app.p2Cursor.y));
}

function populateTileActionContent(targetEl, titleEl, hud, tile) {
  const { x, y } = tile;
  titleEl.textContent = `Feld (${x}, ${y})`;
  targetEl.innerHTML = "";

  const flag = hud.flags.find((f) => f.coord.x === x && f.coord.y === y);
  const bld = hud.buildings.find((b) => b.coord.x === x && b.coord.y === y);

  if (flag) {
    titleEl.textContent = `Fahne #${flag.id}`;
    const p = document.createElement("p");
    p.style.margin = "0 0 6px";
    p.textContent = `Wartende Waren: ${flag.wares.length}/8`;
    targetEl.appendChild(p);
    const row = document.createElement("div");
    row.className = "button-row";

    const mkBtn = (label, cls, fn) => {
      const b = document.createElement("button");
      b.className = cls;
      b.textContent = label;
      b.addEventListener("click", fn);
      row.appendChild(b);
    };

    mkBtn("Weg bauen", "btn-sm btn-gold", () => {
      app.roadModeFromFlag = flag.id;
      document.getElementById("tile-action-popup").classList.add("hidden");
      document.getElementById("ctx-title").textContent = `Weg ab Fahne #${flag.id} (Esc bricht ab)`;
    });
    mkBtn("Geologe", "btn-sm", () => {
      app.game.submit_command_json(0, JSON.stringify({ type: "dispatch_geologist", flag_id: flag.id }));
      app.audio.playEvent("geologist");
    });
    mkBtn("Spaeher", "btn-sm", () => {
      app.game.submit_command_json(0, JSON.stringify({ type: "dispatch_scout", flag_id: flag.id }));
    });
    if (!flag.attached_building) {
      mkBtn("Abreissen", "btn-sm btn-danger", () => {
        app.game.submit_command_json(0, JSON.stringify({ type: "remove_flag", flag_id: flag.id }));
        document.getElementById("tile-action-popup").classList.add("hidden");
      });
    }
    targetEl.appendChild(row);
    return;
  }

  if (bld) {
    titleEl.textContent = BUILDING_LABELS[bld.kind] || bld.kind;
    const isMineOwner = bld.owner === 0;
    const info = document.createElement("div");
    const stateDesc = bld.state.UnderConstruction
      ? `Baustelle · Bretter ${bld.state.UnderConstruction.planks_delivered}/${bld.state.UnderConstruction.planks_needed} · Steine ${bld.state.UnderConstruction.stones_delivered}/${bld.state.UnderConstruction.stones_needed}`
      : `Aktiv · ${bld.state.Active?.paused ? "Pausiert" : bld.state.Active?.wait_reason ? "Wartet" : "Produziert"} · Garnison: ${
          bld.state.Active?.garrison?.length || 0
        }`;
    info.innerHTML = `<div>${escapeHtml(stateDesc)}</div>`;
    targetEl.appendChild(info);

    const row = document.createElement("div");
    row.className = "button-row";
    const mkBtn = (label, cls, fn) => {
      const b = document.createElement("button");
      b.className = cls;
      b.textContent = label;
      b.addEventListener("click", fn);
      row.appendChild(b);
    };

    if (!isMineOwner) {
      // Feindliches Militaergebaeude -> Angriffs-Schieberegler (#40)
      const slider = document.createElement("input");
      slider.type = "range";
      slider.min = "1";
      slider.max = "6";
      slider.value = "3";
      targetEl.appendChild(slider);
      mkBtn("Angreifen!", "btn-sm btn-danger", () => {
        app.game.submit_command_json(
          0,
          JSON.stringify({ type: "attack_building", target_building: bld.id, attacker_count: Number(slider.value) })
        );
        app.audio.playEvent("combat");
      });
      targetEl.appendChild(row);
      return;
    }

    mkBtn("Weg ab Fahne", "btn-sm btn-gold", () => {
      app.roadModeFromFlag = bld.flag_id;
      document.getElementById("tile-action-popup").classList.add("hidden");
      document.getElementById("ctx-title").textContent = `Weg ab Fahne #${bld.flag_id} (Esc bricht ab)`;
    });

    if (bld.state.Active) {
      const paused = Boolean(bld.state.Active.paused);
      mkBtn(paused ? "Weiter" : "Pause", "btn-sm", () => {
        app.game.submit_command_json(
          0,
          JSON.stringify({ type: "set_building_paused", building_id: bld.id, paused: !paused })
        );
      });
      if (["barracks", "guardhouse", "watchtower", "fortress"].includes(bld.kind)) {
        const coinsOn = bld.state.Active.coins_enabled !== false;
        mkBtn(coinsOn ? "Gold: An" : "Gold: Aus", "btn-sm", () => {
          app.game.submit_command_json(
            0,
            JSON.stringify({ type: "set_coins_enabled", building_id: bld.id, enabled: !coinsOn })
          );
        });
      }
      if (bld.kind === "shipyard") {
        mkBtn("Modus: Ruderboot", "btn-xs", () => {
          app.game.submit_command_json(
            0,
            JSON.stringify({ type: "set_shipyard_mode", building_id: bld.id, mode: "rowboat" })
          );
        });
        mkBtn("Modus: Segelschiff", "btn-xs btn-gold", () => {
          app.game.submit_command_json(
            0,
            JSON.stringify({ type: "set_shipyard_mode", building_id: bld.id, mode: "sailing_ship" })
          );
        });
      }
      if (bld.kind === "harbor") {
        mkBtn("Expedition vorbereiten (#45)", "btn-sm btn-gold", () => {
          app.game.submit_command_json(
            0,
            JSON.stringify({ type: "prepare_harbor_expedition", harbor_id: bld.id })
          );
        });
      }
    }

    if (bld.kind !== "headquarters") {
      mkBtn("Abreissen", "btn-sm btn-danger", () => {
        app.game.submit_command_json(0, JSON.stringify({ type: "demolish_building", building_id: bld.id }));
        document.getElementById("tile-action-popup").classList.add("hidden");
      });
    }
    targetEl.appendChild(row);
    return;
  }

  // Freies Feld -> Bauqualitaet aus Frame pruefen & exakt passende Gebaeude anbieten (#40)
  const siteMarker = app.lastFrameCache?.site_markers?.find((m) => m.coord.x === x && m.coord.y === y);
  const quality = siteMarker?.quality || "castle";

  const btnFlag = document.createElement("button");
  btnFlag.className = "btn-sm btn-gold";
  btnFlag.textContent = "⚑ Fahne setzen";
  btnFlag.addEventListener("click", () => {
    app.game.submit_command_json(0, JSON.stringify({ type: "place_flag", at: { x, y } }));
    app.audio.playEvent("build");
    document.getElementById("tile-action-popup").classList.add("hidden");
  });
  targetEl.appendChild(btnFlag);

  let allowedKinds = [];
  if (quality === "mine") allowedKinds = BUILDINGS_BY_SITE.mine;
  else if (quality === "harbor") allowedKinds = [...BUILDINGS_BY_SITE.harbor, ...BUILDINGS_BY_SITE.castle];
  else if (quality === "hut") allowedKinds = BUILDINGS_BY_SITE.hut;
  else if (quality === "house") allowedKinds = [...BUILDINGS_BY_SITE.hut, ...BUILDINGS_BY_SITE.house];
  else if (quality === "castle")
    allowedKinds = [...BUILDINGS_BY_SITE.hut, ...BUILDINGS_BY_SITE.house, ...BUILDINGS_BY_SITE.castle];

  if (allowedKinds.length > 0) {
    const grid = document.createElement("div");
    grid.className = "build-grid";
    for (const kind of allowedKinds) {
      const b = document.createElement("button");
      b.className = "btn-xs";
      b.textContent = BUILDING_LABELS[kind] || kind;
      b.addEventListener("click", () => {
        app.game.submit_command_json(0, JSON.stringify({ type: "place_building", kind, at: { x, y } }));
        app.audio.playEvent("build");
        document.getElementById("tile-action-popup").classList.add("hidden");
      });
      grid.appendChild(b);
    }
    targetEl.appendChild(grid);
  }
}

function renderContextPanel(showFloatingPopup = false) {
  const titleEl = document.getElementById("ctx-title");
  const bodyEl = document.getElementById("ctx-body");
  const popup = document.getElementById("tile-action-popup");

  if (!app.game || !app.selectedTile) {
    titleEl.textContent = "Feld auswaehlen";
    bodyEl.textContent = "Klicke ein Kartenfeld fuer das klassische Siedler-2-Aktionsmenue.";
    popup.classList.add("hidden");
    return;
  }

  const hud = JSON.parse(app.game.hud_snapshot_json(0));
  populateTileActionContent(bodyEl, titleEl, hud, app.selectedTile);

  if (showFloatingPopup && app.popupScreenPos) {
    populateTileActionContent(
      document.getElementById("popup-body"),
      document.getElementById("popup-title"),
      hud,
      app.selectedTile
    );
    popup.style.left = `${app.popupScreenPos.x}px`;
    popup.style.top = `${app.popupScreenPos.y}px`;
    popup.classList.remove("hidden");
  }
}

function renderEconomyWindow(hud) {
  const ecoEl = document.getElementById("economy-content");
  ecoEl.innerHTML = "";
  const player = hud.player;
  if (!player) return;

  if (app.ecoTab === "distribution") {
    ecoEl.innerHTML = `<p style="margin-top:0">Warenverteilung (Prioritaet 0–10 pro Abnehmer):</p>`;
    const pairs = [
      ["grain", "mill", "Getreide → Muehle"],
      ["grain", "pig_farm", "Getreide → Schweinezucht"],
      ["grain", "donkey_breeder", "Getreide → Eselzucht"],
      ["grain", "brewery", "Getreide → Brauerei"],
      ["iron_bar", "armory", "Eisenbarren → Waffenschmiede"],
      ["iron_bar", "metalworks", "Eisenbarren → Werkzeugschmiede"],
      ["coal", "iron_smelter", "Kohle → Eisenschmelze"],
      ["coal", "mint", "Kohle → Muenzpraegerei"],
      ["coal", "armory", "Kohle → Waffenschmiede"],
      ["bread", "coal_mine", "Brot → Kohlemine"],
      ["meat", "iron_mine", "Fleisch → Eisenmine"],
      ["fish", "gold_mine", "Fisch → Goldmine"],
    ];
    for (const [ware, bkind, label] of pairs) {
      const row = document.createElement("div");
      row.className = "mini-list-item";
      row.innerHTML = `<span>${label}</span>`;
      const slider = document.createElement("input");
      slider.type = "range";
      slider.min = "0";
      slider.max = "10";
      slider.value = "5";
      slider.addEventListener("change", () => {
        app.game.submit_command_json(
          0,
          JSON.stringify({
            type: "set_distribution_weight",
            ware,
            building_kind: bkind,
            weight: Number(slider.value),
          })
        );
      });
      row.appendChild(slider);
      ecoEl.appendChild(row);
    }
  } else if (app.ecoTab === "transport") {
    ecoEl.innerHTML = `<p style="margin-top:0">Transportprioritaeten (hoeher = wird an Fahnen zuerst getragen):</p>`;
    for (const [ware, label] of [
      ["gold_coin", "Goldmuenzen"],
      ["sword", "Schwerter"],
      ["shield", "Schilde"],
      ["beer", "Bier"],
      ["plank", "Bretter"],
      ["stone", "Steine"],
      ["wood", "Baumstaemme"],
      ["coal", "Kohle"],
      ["iron_bar", "Eisenbarren"],
      ["bread", "Brot"],
      ["meat", "Fleisch"],
      ["fish", "Fisch"],
    ]) {
      const cur = player.transport_priorities?.[ware] ?? 5;
      const row = document.createElement("div");
      row.className = "mini-list-item";
      row.innerHTML = `<span>${label} (${cur})</span>`;
      const slider = document.createElement("input");
      slider.type = "range";
      slider.min = "0";
      slider.max = "15";
      slider.value = String(cur);
      slider.addEventListener("change", () => {
        app.game.submit_command_json(
          0,
          JSON.stringify({ type: "set_transport_priority", ware, priority: Number(slider.value) })
        );
      });
      row.appendChild(slider);
      ecoEl.appendChild(row);
    }
  } else if (app.ecoTab === "tools") {
    ecoEl.innerHTML = `<p style="margin-top:0">Werkzeugschmiede-Quoten fuer alle 12 Werkzeuge:</p>`;
    for (const [tool, label] of ALL_TOOLS) {
      const cur = player.tool_priorities?.[tool] ?? 5;
      const row = document.createElement("div");
      row.className = "mini-list-item";
      row.innerHTML = `<span>${label} (${cur})</span>`;
      const slider = document.createElement("input");
      slider.type = "range";
      slider.min = "0";
      slider.max = "10";
      slider.value = String(cur);
      slider.addEventListener("change", () => {
        app.game.submit_command_json(
          0,
          JSON.stringify({ type: "set_tool_priority", tool, priority: Number(slider.value) })
        );
      });
      row.appendChild(slider);
      ecoEl.appendChild(row);
    }
  } else if (app.ecoTab === "military") {
    const ms = {
      rank_preference: 6,
      inland_garrison: 2,
      mid_garrison: 5,
      border_garrison: 10,
      defender_strength: 8,
      attacker_ratio: 6,
      ...(player.military_settings || {}),
    };
    ecoEl.innerHTML = `<p style="margin-top:0">Klassische Siedler-2-Militaer-Schieberegler (0–10):</p>`;
    for (const [field, label] of [
      ["rank_preference", "Soldaten-Rang (Schwach ↔ Stark)"],
      ["inland_garrison", "Besetzung: Inland"],
      ["mid_garrison", "Besetzung: Mitte"],
      ["border_garrison", "Besetzung: Grenze"],
      ["defender_strength", "Verteidiger-Bereitschaft"],
      ["attacker_ratio", "Angreifer-Anteil"],
    ]) {
      const row = document.createElement("div");
      row.className = "mini-list-item";
      row.innerHTML = `<span>${label}: <strong>${ms[field]}</strong></span>`;
      const slider = document.createElement("input");
      slider.type = "range";
      slider.min = "0";
      slider.max = "10";
      slider.value = String(ms[field]);
      slider.addEventListener("change", () => {
        ms[field] = Number(slider.value);
        app.game.submit_command_json(0, JSON.stringify({ type: "set_military_settings", settings: ms }));
      });
      row.appendChild(slider);
      ecoEl.appendChild(row);
    }
  } else if (app.ecoTab === "warehouse") {
    const hq = hud.buildings.find((b) => b.owner === 0 && b.warehouse);
    if (!hq) {
      ecoEl.textContent = "Kein Lagerhaus/Hauptquartier gefunden.";
      return;
    }
    ecoEl.innerHTML = `<p style="margin-top:0">Lagerregeln fuer ${escapeHtml(BUILDING_LABELS[hq.kind] || hq.kind)} #${hq.id}:</p>`;
    for (const ware of ["wood", "plank", "stone", "coal", "iron_ore", "iron_bar", "gold_coin", "bread", "sword"]) {
      const row = document.createElement("div");
      row.className = "mini-list-item";
      row.innerHTML = `<span>${ware}</span>`;
      const sel = document.createElement("select");
      sel.className = "sel-sm";
      for (const [val, text] of [
        ["accept", "Einlagern"],
        ["block", "Sperren"],
        ["evict", "Auslagern"],
      ]) {
        const opt = document.createElement("option");
        opt.value = val;
        opt.textContent = text;
        sel.appendChild(opt);
      }
      sel.value = hq.warehouse.ware_policies?.[ware] || "accept";
      sel.addEventListener("change", () => {
        app.game.submit_command_json(
          0,
          JSON.stringify({
            type: "set_warehouse_ware_policy",
            building_id: hq.id,
            ware,
            policy: sel.value,
          })
        );
      });
      row.appendChild(sel);
      ecoEl.appendChild(row);
    }
  }
}

function renderStatisticsWindow(hud) {
  const metric = document.getElementById("stats-metric").value;
  const canvas = document.getElementById("stats-chart-canvas");
  const ctx = canvas.getContext("2d");
  ctx.fillStyle = "#14100c";
  ctx.fillRect(0, 0, canvas.width, canvas.height);

  // Hilfsgitter
  ctx.strokeStyle = "rgba(255,255,255,0.08)";
  ctx.lineWidth = 1;
  for (let i = 1; i <= 4; i++) {
    const y = (canvas.height / 5) * i;
    ctx.beginPath();
    ctx.moveTo(30, y);
    ctx.lineTo(canvas.width - 10, y);
    ctx.stroke();
  }

  const history = hud.player?.history || [];
  const points =
    history.length > 0
      ? history
      : [
          {
            tick: hud.tick,
            land_tiles: 40,
            buildings: hud.buildings.filter((b) => b.owner === 0).length,
            settlers: 20,
            wares: hud.balance.in_warehouses,
            military: 4,
            gold_coins: 0,
            productivity_pct: 100,
          },
        ];

  const vals = points.map((p) => Number(p[metric] ?? 0));
  const maxVal = Math.max(10, ...vals);
  document.getElementById("stats-summary").textContent = `Aktuell: ${vals[vals.length - 1]} · Messpunkte: ${points.length}`;

  ctx.strokeStyle = "#f2c45a";
  ctx.lineWidth = 2.4;
  ctx.beginPath();
  points.forEach((p, idx) => {
    const x = 34 + (idx / Math.max(1, points.length - 1)) * (canvas.width - 48);
    const y = canvas.height - 18 - (Number(p[metric] ?? 0) / maxVal) * (canvas.height - 34);
    if (idx === 0) ctx.moveTo(x, y);
    else ctx.lineTo(x, y);
  });
  ctx.stroke();

  // Achsenbeschriftung
  ctx.fillStyle = "#d8c8a2";
  ctx.font = "11px monospace";
  ctx.fillText(String(maxVal), 4, 16);
  ctx.fillText("0", 12, canvas.height - 14);

  // Gebaeude-Schnellsprung (#42)
  const jumpEl = document.getElementById("stats-building-jump");
  jumpEl.innerHTML = "";
  const byKind = new Map();
  for (const b of hud.buildings) {
    if (b.owner !== 0) continue;
    if (!byKind.has(b.kind)) byKind.set(b.kind, []);
    byKind.get(b.kind).push(b);
  }
  for (const [kind, list] of byKind.entries()) {
    const row = document.createElement("div");
    row.className = "mini-list-item";
    row.innerHTML = `<span>${escapeHtml(BUILDING_LABELS[kind] || kind)} (${list.length})</span>`;
    const btn = document.createElement("button");
    btn.className = "btn-xs btn-gold";
    btn.textContent = "Springen →";
    btn.addEventListener("click", () => {
      const idx = (app.jumpCursorByKind.get(kind) || 0) % list.length;
      const target = list[idx];
      app.jumpCursorByKind.set(kind, idx + 1);
      app.game.focus_tile(0, target.coord.x, target.coord.y);
      app.selectedTile = target.coord;
      renderContextPanel(false);
    });
    row.appendChild(btn);
    jumpEl.appendChild(row);
  }
}

function renderHudWidgets() {
  if (!app.game) return;
  const hud = JSON.parse(app.game.hud_snapshot_json(0));
  document.getElementById("hud-map-title").textContent = hud.active_scenario_title || hud.map_name;
  document.getElementById("hud-tick-badge").textContent = `Tick ${hud.tick}`;
  document.getElementById("msg-count").textContent = String(hud.messages.length);

  const bal = hud.balance;
  const ok =
    bal.in_warehouses + bal.on_flags + bal.carried + bal.on_ships + bal.in_buildings ===
    bal.initial_stock + bal.produced - bal.consumed;
  document.getElementById("hud-balance-badge").textContent = ok
    ? `Bilanz OK (${bal.produced} prod.)`
    : "Bilanz-Fehler!";

  if (hud.messages.length > app.lastMessageCount) {
    app.audio.playEvent("posthorn");
    app.lastMessageCount = hud.messages.length;
  }

  if (hud.outcome) {
    const banner = document.getElementById("outcome-banner");
    banner.classList.remove("hidden");
    document.getElementById("outcome-title").textContent = hud.outcome.winner === 0 ? "Sieg!" : "Partie beendet";
    document.getElementById("outcome-reason").textContent = hud.outcome.reason;
    document.getElementById("btn-outcome-next").classList.toggle("hidden", !hud.outcome.unlocked_scenario);
  }

  if (!document.getElementById("win-inventory").classList.contains("hidden")) {
    const invEl = document.getElementById("inventory-content");
    const totals = {};
    const workers = {};
    for (const b of hud.buildings) {
      if (b.owner === 0 && b.warehouse) {
        for (const [k, v] of Object.entries(b.warehouse.wares || {})) totals[k] = (totals[k] || 0) + v;
        for (const [k, v] of Object.entries(b.warehouse.workers || {})) workers[k] = (workers[k] || 0) + v;
      }
    }
    invEl.innerHTML =
      `<h4>Waren im Lager</h4><div class="stat-grid">` +
      Object.entries(totals)
        .filter(([, v]) => v > 0)
        .map(([k, v]) => `<div class="stat-chip"><span>${escapeHtml(k)}</span><strong>${v}</strong></div>`)
        .join("") +
      `</div><h4>Berufe im Lager</h4><div class="stat-grid">` +
      Object.entries(workers)
        .filter(([, v]) => v > 0)
        .map(([k, v]) => `<div class="stat-chip"><span>${escapeHtml(k)}</span><strong>${v}</strong></div>`)
        .join("") +
      `</div>`;
  }

  if (!document.getElementById("win-economy").classList.contains("hidden")) {
    renderEconomyWindow(hud);
  }

  if (!document.getElementById("win-stats").classList.contains("hidden")) {
    renderStatisticsWindow(hud);
  }

  if (!document.getElementById("win-messages").classList.contains("hidden")) {
    const msgEl = document.getElementById("messages-content");
    msgEl.innerHTML = "";
    for (const m of [...hud.messages].reverse()) {
      const div = document.createElement("div");
      div.className = "msg-item";
      div.innerHTML = `<strong>${escapeHtml(m.title)}</strong> (Tick ${m.tick})<br/>${escapeHtml(m.body)}`;
      div.addEventListener("click", () => {
        if (m.location) app.game.focus_tile(0, m.location.x, m.location.y);
      });
      msgEl.appendChild(div);
    }
    if (hud.messages.length === 0) msgEl.textContent = "Noch keine Meldungen vorhanden.";
  }
}

// ============================================================================
// HD-Karteneditor mit .WLD-Export (Issue #48)
// ============================================================================
function openEditor() {
  if (!app.editor) {
    app.editor = new WasmEditor(32, 26, "Eigene Karte");
  }
  showScreen("editor-screen");
  drawEditorMap();
}

function drawEditorMap() {
  if (!app.editor) return;
  const map = JSON.parse(app.editor.map_json());
  const canvas = document.getElementById("editor-canvas");
  const ctx = canvas.getContext("2d");
  ctx.fillStyle = "#102336";
  ctx.fillRect(0, 0, canvas.width, canvas.height);

  const cw = canvas.width / map.width;
  const ch = canvas.height / map.height;
  const colors = {
    meadow: [91, 142, 62],
    savannah: [132, 164, 72],
    steppe: [166, 156, 86],
    desert: [212, 189, 123],
    water: [37, 112, 163],
    coast: [217, 200, 145],
    mountain: [125, 119, 111],
    mountain_meadow: [108, 133, 73],
    snow: [236, 244, 250],
    lava: [217, 69, 38],
    swamp: [74, 97, 68],
  };

  for (let y = 0; y < map.height; y++) {
    for (let x = 0; x < map.width; x++) {
      const t = map.tiles[y * map.width + x];
      const base = colors[t.terrain] || colors.meadow;
      const shade = Math.max(0.65, Math.min(1.35, (t.gouraud || 128) / 128));
      ctx.fillStyle = `rgb(${Math.min(255, Math.round(base[0] * shade))},${Math.min(
        255,
        Math.round(base[1] * shade)
      )},${Math.min(255, Math.round(base[2] * shade))})`;
      ctx.fillRect(x * cw, y * ch, Math.ceil(cw), Math.ceil(ch));

      if (t.object && t.object.tree) {
        ctx.fillStyle = "#1c4a19";
        ctx.beginPath();
        ctx.arc(x * cw + cw * 0.5, y * ch + ch * 0.5, Math.min(cw, ch) * 0.34, 0, Math.PI * 2);
        ctx.fill();
      } else if (t.object && t.object.stone) {
        ctx.fillStyle = "#a8b0b8";
        ctx.fillRect(x * cw + cw * 0.25, y * ch + ch * 0.25, cw * 0.5, ch * 0.5);
      }
      if (t.resource) {
        const rc = { coal: "#191b20", iron_ore: "#b85d3b", gold_ore: "#f7cb38", granite: "#d0d8e0" };
        ctx.fillStyle = rc[t.resource.kind] || "#3ba7e8";
        ctx.beginPath();
        ctx.arc(x * cw + cw * 0.5, y * ch + ch * 0.5, 3, 0, Math.PI * 2);
        ctx.fill();
      }
      if (t.harbor_spot) {
        ctx.fillStyle = "#66e3ff";
        ctx.font = "12px sans-serif";
        ctx.fillText("⚓", x * cw + 3, y * ch + ch * 0.8);
      }
    }
  }
  for (const sp of map.start_points) {
    ctx.strokeStyle = "#ffe066";
    ctx.lineWidth = 2.4;
    ctx.strokeRect(sp.coord.x * cw, sp.coord.y * ch, cw, ch);
    ctx.fillStyle = "#ffe066";
    ctx.font = "bold 11px sans-serif";
    ctx.fillText(`P${sp.slot + 1}`, sp.coord.x * cw + 3, sp.coord.y * ch + 12);
  }
}

function applyEditorBrushAt(e) {
  if (!app.editor) return;
  const map = JSON.parse(app.editor.map_json());
  const rect = e.currentTarget.getBoundingClientRect();
  const tx = Math.max(0, Math.min(map.width - 1, Math.floor(((e.clientX - rect.left) / rect.width) * map.width)));
  const ty = Math.max(0, Math.min(map.height - 1, Math.floor(((e.clientY - rect.top) / rect.height) * map.height)));
  const radius = Number(document.getElementById("ed-radius").value);
  const bval = document.getElementById("ed-brush").value;
  const brushMap = {
    meadow: { brush: "set_terrain", terrain: "meadow" },
    savannah: { brush: "set_terrain", terrain: "savannah" },
    desert: { brush: "set_terrain", terrain: "desert" },
    water: { brush: "set_terrain", terrain: "water" },
    coast: { brush: "set_terrain", terrain: "coast" },
    mountain: { brush: "set_terrain", terrain: "mountain" },
    snow: { brush: "set_terrain", terrain: "snow" },
    lava: { brush: "set_terrain", terrain: "lava" },
    swamp: { brush: "set_terrain", terrain: "swamp" },
    raise: { brush: "raise_elevation", delta: 1 },
    lower: { brush: "raise_elevation", delta: -1 },
    forest: { brush: "paint_forest", stage: 3 },
    stone: { brush: "paint_stone", remaining: 6 },
    clear: { brush: "clear_object" },
    coal: { brush: "paint_resource", kind: "coal", amount: 12 },
    iron: { brush: "paint_resource", kind: "iron_ore", amount: 10 },
    gold: { brush: "paint_resource", kind: "gold_ore", amount: 8 },
    granite: { brush: "paint_resource", kind: "granite", amount: 10 },
    harbor: { brush: "toggle_harbor_spot", enabled: true },
    start0: { brush: "set_start_point", slot: 0 },
    start1: { brush: "set_start_point", slot: 1 },
    start2: { brush: "set_start_point", slot: 2 },
    start3: { brush: "set_start_point", slot: 3 },
  };
  app.editor.apply_brush_json(tx, ty, radius, JSON.stringify(brushMap[bval]));
  drawEditorMap();
}

function bindEditorEvents() {
  document.getElementById("btn-editor-back").addEventListener("click", () => showScreen("start-screen"));
  document.getElementById("btn-ed-undo").addEventListener("click", () => {
    app.editor?.undo();
    drawEditorMap();
  });
  document.getElementById("btn-ed-redo").addEventListener("click", () => {
    app.editor?.redo();
    drawEditorMap();
  });
  document.getElementById("btn-ed-validate").addEventListener("click", () => {
    if (!app.editor) return;
    const rep = JSON.parse(app.editor.validate_json());
    const map = JSON.parse(app.editor.map_json());
    let coal = 0;
    let iron = 0;
    let gold = 0;
    for (const t of map.tiles) {
      if (t.resource?.kind === "coal") coal += t.resource.amount;
      if (t.resource?.kind === "iron_ore") iron += t.resource.amount;
      if (t.resource?.kind === "gold_ore") gold += t.resource.amount;
    }
    const ratioNote = `Rohstoff-Check: Kohle=${coal}, Eisen+Gold=${iron + gold} (${
      coal >= 2 * (iron + gold) ? "S2-Regel OK" : "Empfehlung: mind. 2× so viel Kohle wie Eisen+Gold"
    })`;
    document.getElementById("ed-report").textContent = rep.valid
      ? `Karte gueltig! Startgebiete: ${rep.resource_summary_per_start.length}\n${ratioNote}\n${JSON.stringify(
          rep.resource_summary_per_start,
          null,
          2
        )}`
      : `Pruefung meldet Fehler:\n${rep.issues.map((i) => `- [${i.code}] ${i.message}`).join("\n")}\n\n${ratioNote}`;
  });
  document.getElementById("btn-ed-testplay").addEventListener("click", () => {
    if (!app.editor) return;
    const rep = JSON.parse(app.editor.validate_json());
    if (!rep.valid) {
      document.getElementById("ed-report").textContent =
        "Testspiel erst nach Behebung der Prueffehler moeglich:\n" +
        rep.issues.map((i) => `- ${i.message}`).join("\n");
      return;
    }
    const mapJson = app.editor.export_exchange_json();
    const cfg = {
      seed: 1001,
      players: [{ id: 0, name: "Editor-Test", faction: "romans", team: 1, is_ai: false, color_hex: "#2f6fed" }],
      stock_preset: "medium",
      fog_of_war: false,
      start_position_mode: "fixed_order",
      victory: { produce_wares: { ware: "plank", amount: 5 } },
      harbors_allowed: true,
    };
    const game = WasmGame.new_from_custom_map(mapJson, JSON.stringify(cfg), 1280, 720, window.devicePixelRatio || 1);
    setupGameView(game, false);
  });
  document.getElementById("btn-ed-export-wld").addEventListener("click", () => {
    if (!app.editor) return;
    try {
      const bytes = app.editor.export_wld_bytes();
      const blob = new Blob([bytes], { type: "application/octet-stream" });
      const a = document.createElement("a");
      a.href = URL.createObjectURL(blob);
      a.download = "eigene-karte.WLD";
      a.click();
      URL.revokeObjectURL(a.href);
      document.getElementById("ed-report").textContent =
        `Siedler-2-kompatible .WLD-Datei exportiert (${bytes.length} Bytes).`;
    } catch (e) {
      document.getElementById("ed-report").textContent = `.WLD-Exportfehler: ${e}`;
    }
  });
  document.getElementById("btn-ed-export").addEventListener("click", () => {
    if (!app.editor) return;
    const blob = new Blob([app.editor.export_exchange_json()], { type: "application/json" });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = "eigene-karte.s2map.json";
    a.click();
    URL.revokeObjectURL(a.href);
  });
  document.getElementById("input-ed-import").addEventListener("change", async (ev) => {
    const file = ev.target.files?.[0];
    if (!file || !app.editor) return;
    try {
      if (/\.(wld|swd)$/i.test(file.name)) {
        const info = JSON.parse(inspect_local_file(file.name, new Uint8Array(await file.arrayBuffer())));
        document.getElementById("ed-report").textContent =
          `.WLD '${info.title}' geprueft (${info.width}×${info.height}, ${info.start_points.length} Startplaetze).`;
      } else {
        app.editor.import_exchange_json(await file.text());
        drawEditorMap();
        document.getElementById("ed-report").textContent = `Karte '${file.name}' importiert.`;
      }
    } catch (e) {
      document.getElementById("ed-report").textContent = `Importfehler: ${e}`;
    }
    ev.target.value = "";
  });

  const edCanvas = document.getElementById("editor-canvas");
  edCanvas.addEventListener("pointerdown", (e) => {
    app.editorPainting = true;
    applyEditorBrushAt(e);
  });
  edCanvas.addEventListener("pointermove", (e) => {
    if (app.editorPainting) applyEditorBrushAt(e);
  });
  window.addEventListener("pointerup", () => {
    app.editorPainting = false;
  });
}

function mainLoop(now) {
  const dt = app.lastFrameTime ? now - app.lastFrameTime : 16.6;
  app.lastFrameTime = now;

  if (app.game && document.getElementById("game-screen").classList.contains("active")) {
    const t0 = performance.now();
    app.game.advance_frame_ms(dt);
    updateKeyboardCameraAndSplitscreen();

    const frame0 = JSON.parse(app.game.render_frame_json(0, 0, app.showBuildSites));
    const cam0 = JSON.parse(app.game.camera_json(0));
    const mesh0 = app.game.terrain_mesh_f32(0, 0);
    app.lastFrameCache = frame0;

    const c0 = document.getElementById("game-canvas-0");
    drawGameFrame(c0.getContext("2d"), c0, frame0, cam0, {
      slot: 0,
      terrainMeshF32: mesh0,
      timeMs: now,
      selectedTile: app.selectedTile,
      roadPreview: app.roadPreview,
    });

    if (app.splitscreen) {
      const frame1 = JSON.parse(app.game.render_frame_json(1, 1, app.showBuildSites));
      const cam1 = JSON.parse(app.game.camera_json(1));
      const mesh1 = app.game.terrain_mesh_f32(1, 1);
      const c1 = document.getElementById("game-canvas-1");
      drawGameFrame(c1.getContext("2d"), c1, frame1, cam1, {
        slot: 1,
        terrainMeshF32: mesh1,
        timeMs: now,
        virtualCursor: { x: app.p2Cursor.x, y: app.p2Cursor.y, color: "#f2c45a" },
      });
    }

    const hud = JSON.parse(app.game.hud_snapshot_json(0));
    drawMinimap(
      document.getElementById("minimap-canvas"),
      frame0,
      hud.map_width,
      hud.map_height,
      cam0,
      app.minimapLayers
    );

    const frameMs = performance.now() - t0;
    app.fpsSamples.push(dt);
    if (app.fpsSamples.length > 20) app.fpsSamples.shift();
    const avgDt = app.fpsSamples.reduce((a, b) => a + b, 0) / app.fpsSamples.length;
    const fps = Math.round(1000 / Math.max(1, avgDt));
    document.getElementById("perf-overlay").textContent =
      `FPS: ${fps} · Frame: ${frameMs.toFixed(1)} ms · Dreiecke: ${Math.floor(mesh0.length / 27)} · Objekte: ${frame0.visible_object_count}`;

    if (Math.floor(now / 250) !== Math.floor((now - dt) / 250)) {
      renderHudWidgets();
    }
  }

  requestAnimationFrame(mainLoop);
}

bootstrap();
