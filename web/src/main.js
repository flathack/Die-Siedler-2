import initWasm, {
  WasmEditor,
  WasmGame,
  analyze_local_files_json,
  builtin_campaign_json,
  decode_local_asset_preview,
  extract_local_sound_wav,
  hd_asset_audit_json,
  inspect_local_file,
  run_determinism_check,
} from "../pkg/s2_wasm.js";
import { ProceduralAudioEngine } from "./audio.js";
import { detectBestBackend, drawGameFrame, drawMinimap } from "./renderer.js";
import {
  cacheImportedFiles,
  clearCachedImportedFiles,
  listCachedImportedFiles,
  loadGameFromIndexedDb,
  saveGameToIndexedDb,
} from "./storage.js";

const BUILDING_LABELS = {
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
  storehouse: "Lagerhaus (4 Br., 3 St.)",
  harbor: "Hafen (4 Br., 6 St.)",
  shipyard: "Werft (4 Br.)",
  coal_mine: "Kohlemine (4 Br.)",
  iron_mine: "Eisenmine (4 Br.)",
  gold_mine: "Goldmine (4 Br.)",
  granite_mine: "Granitmine (4 Br.)",
  iron_smelter: "Eisenschmelze",
  mint: "Muenzpraegerei",
  armory: "Waffenschmiede",
  metalworks: "Werkzeugschmiede",
  barracks: "Baracke (2 Br.)",
  guardhouse: "Wachstube (3 St.)",
  watchtower: "Wachturm",
  fortress: "Festung",
  lookout_tower: "Spaehturm",
};

const app = {
  wasmReady: false,
  game: null,
  editor: null,
  audio: new ProceduralAudioEngine(),
  splitscreen: false,
  showBuildSites: true,
  selectedTile: null,
  roadModeFromFlag: null,
  roadPreview: null,
  importedFiles: new Map(), // canonicalPath -> { relativePath, canonicalPath, bytes }
  lastFrameTime: 0,
  fpsSamples: [],
  p2Cursor: { x: 240, y: 240 },
  p2Keys: new Set(),
  lastMessageCount: 0,
};

// Export fuer automatisierte Browser-Tests (Issue #4, #5, #14, #27, #29)
window.__S2_APP__ = {
  runDeterminismCheck: (seed, steps) => run_determinism_check(BigInt(seed), steps),
  hdAssetAudit: () => JSON.parse(hd_asset_audit_json()),
  getGame: () => app.game,
  getHud: (viewer = 0) => (app.game ? JSON.parse(app.game.hud_snapshot_json(viewer)) : null),
  getImportedCount: () => app.importedFiles.size,
  decodeLocalAssetPreview: (filename, bytes, paletteBytes = null, datBytes = null, playerColor = "blue", maxPreviews = 32) =>
    JSON.parse(
      decode_local_asset_preview(
        filename,
        bytes,
        paletteBytes ?? undefined,
        datBytes ?? undefined,
        playerColor,
        maxPreviews
      )
    ),
  startDemo: () => launchDemo(),
};

function showScreen(id) {
  for (const el of document.querySelectorAll(".screen")) {
    el.classList.toggle("active", el.id === id);
  }
}

function escapeHtml(str) {
  return String(str)
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;");
}

async function bootstrap() {
  const statusEl = document.getElementById("wasm-status");
  const backendEl = document.getElementById("backend-detect-info");
  const caps = detectBestBackend();
  backendEl.textContent = `Grafikfaehigkeiten: WebGPU ${caps.webgpu ? "Ja" : "Nein"} · WebGL2 ${
    caps.webgl2 ? "Ja" : "Nein"
  } · HD-2D Ja`;

  try {
    await initWasm();
    app.wasmReady = true;
    const audit = JSON.parse(hd_asset_audit_json());
    statusEl.textContent = `Rust/WASM bereit · HD-Grafikpaket geprueft (${audit.total_assets} Elemente, 0 Platzhalter)`;
  } catch (err) {
    statusEl.textContent = `Fehler beim Laden von WebAssembly: ${err}`;
    return;
  }

  // Gespeicherte Audio-Einstellungen uebernehmen
  const volInput = document.getElementById("audio-volume");
  volInput.value = String(Math.round(app.audio.volume * 100));
  updateAudioButton();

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

function updateAudioButton() {
  const btn = document.getElementById("btn-audio-toggle");
  btn.textContent = app.audio.muted ? "Ton: Aus" : "Ton: An";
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
  document.getElementById("btn-toggle-inspector").addEventListener("click", () => {
    const card = document.getElementById("asset-inspector-card");
    card.classList.toggle("hidden");
    if (!card.classList.contains("hidden")) {
      renderLocalAssetInspector();
    }
  });
  document.getElementById("btn-inspector-decode").addEventListener("click", renderLocalAssetInspector);
  document.getElementById("inspector-file-select").addEventListener("change", renderLocalAssetInspector);
  document.getElementById("inspector-palette-select").addEventListener("change", renderLocalAssetInspector);
  document.getElementById("inspector-player-color").addEventListener("change", renderLocalAssetInspector);
  document.getElementById("inspector-zoom").addEventListener("change", renderLocalAssetInspector);
  document.getElementById("inspector-show-anchor").addEventListener("change", renderLocalAssetInspector);
  document.getElementById("btn-clear-local").addEventListener("click", async () => {
    app.importedFiles.clear();
    try {
      await clearCachedImportedFiles();
    } catch {
      // ignore
    }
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
    if (seen.has(canonical)) {
      duplicates.push(rawRel);
    }
    seen.add(canonical);

    // Nur die ersten 64 Bytes fuer das Inventar lesen; volle Bytes nur fuer benoetigte Karten/Szenarien on-demand!
    const headBuf = new Uint8Array(await file.slice(0, 64).arrayBuffer());
    metaList.push({
      relative_path: rawRel,
      size_bytes: file.size,
      header_bytes: Array.from(headBuf),
    });

    if (/\.(WLD|SWD|RTX|GER|ENG|LBM|BBM|LST|BOB|IDX|DAT|FNT)$/i.test(canonical)) {
      const fullBytes = new Uint8Array(await file.arrayBuffer());
      const entry = { relativePath: rawRel, canonicalPath: canonical, bytes: fullBytes };
      app.importedFiles.set(canonical, entry);
      if (/\.(WLD|SWD|RTX|GER|BBM)$/i.test(canonical) && fullBytes.byteLength <= 4 * 1024 * 1024) {
        toCache.push(entry);
      }
    }
  }

  const report = JSON.parse(analyze_local_files_json(JSON.stringify(metaList)));
  if (toCache.length > 0) {
    try {
      await cacheImportedFiles(toCache);
    } catch {
      // Bei Speicherlimit nur im RAM halten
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

function refreshImportedUi(message) {
  document.getElementById("import-status").textContent = message;
  const listEl = document.getElementById("imported-maps-list");
  const selectEl = document.getElementById("fp-map");

  // Entferne fruehere lokale Optionen
  Array.from(selectEl.options)
    .filter((o) => o.value.startsWith("local:"))
    .forEach((o) => o.remove());

  listEl.innerHTML = "";
  const wlds = Array.from(app.importedFiles.values()).filter((e) => /\.(WLD|SWD)$/i.test(e.canonicalPath));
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

  refreshInspectorSelectors();
}

function decodeBase64ToBytes(b64) {
  const bin = atob(b64);
  const out = new Uint8ClampedArray(bin.length);
  for (let i = 0; i < bin.length; i++) {
    out[i] = bin.charCodeAt(i);
  }
  return out;
}

function findMatchingDatEntry(idxCanonicalPath) {
  const datPath = idxCanonicalPath.replace(/\.IDX$/i, ".DAT");
  if (app.importedFiles.has(datPath)) {
    return app.importedFiles.get(datPath);
  }
  const baseName = datPath.split("/").pop();
  for (const entry of app.importedFiles.values()) {
    if (entry.canonicalPath.endsWith(`/${baseName}`) || entry.canonicalPath === baseName) {
      return entry;
    }
  }
  return null;
}

function refreshInspectorSelectors() {
  const fileSel = document.getElementById("inspector-file-select");
  const palSel = document.getElementById("inspector-palette-select");
  const card = document.getElementById("asset-inspector-card");
  if (!fileSel || !palSel || !card) return;

  const prevFile = fileSel.value;
  const prevPal = palSel.value;

  const assets = Array.from(app.importedFiles.values()).filter((e) =>
    /\.(LBM|BBM|LST|BOB|IDX|FNT)$/i.test(e.canonicalPath)
  );
  const palettes = Array.from(app.importedFiles.values()).filter((e) =>
    /\.(BBM|LBM)$/i.test(e.canonicalPath)
  );

  fileSel.innerHTML = "";
  if (assets.length === 0) {
    const opt = document.createElement("option");
    opt.value = "";
    opt.textContent = "Keine lokale Asset-Datei geladen";
    fileSel.appendChild(opt);
  } else {
    for (const a of assets) {
      const opt = document.createElement("option");
      opt.value = a.canonicalPath;
      opt.textContent = a.relativePath;
      fileSel.appendChild(opt);
    }
    if (assets.some((a) => a.canonicalPath === prevFile)) {
      fileSel.value = prevFile;
    } else {
      fileSel.value = assets[0].canonicalPath;
    }
  }

  palSel.innerHTML = '<option value="">Standard-Fallback-Palette</option>';
  for (const p of palettes) {
    const opt = document.createElement("option");
    opt.value = p.canonicalPath;
    opt.textContent = p.relativePath;
    palSel.appendChild(opt);
  }
  if (palettes.some((p) => p.canonicalPath === prevPal)) {
    palSel.value = prevPal;
  } else {
    const preferred = palettes.find((p) => /PAL5\.BBM$/i.test(p.canonicalPath)) || palettes.find((p) => /\.BBM$/i.test(p.canonicalPath));
    if (preferred) {
      palSel.value = preferred.canonicalPath;
    }
  }

  if (assets.length > 0) {
    card.classList.remove("hidden");
    renderLocalAssetInspector();
  } else {
    document.getElementById("inspector-gallery").innerHTML = "";
    document.getElementById("inspector-audio-section").classList.add("hidden");
    document.getElementById("inspector-summary").textContent =
      "Waehle lokale Siedler-2-Dateien aus, um dekodierte RGBA-Grafiken, Schriftarten, BOB-Animationen oder Audiospuren lokal anzuzeigen.";
  }
}

function drawWaveformCanvas(canvas, bins) {
  const ctx = canvas.getContext("2d");
  ctx.clearRect(0, 0, canvas.width, canvas.height);
  if (!bins || bins.length === 0) return;
  ctx.fillStyle = "#f2c45a";
  const barW = canvas.width / bins.length;
  for (let i = 0; i < bins.length; i++) {
    const h = Math.max(1, (bins[i] / 100) * (canvas.height - 2));
    const y = (canvas.height - h) / 2;
    ctx.fillRect(i * barW, y, Math.max(1, barW - 0.5), h);
  }
}

async function playLocalPcmTrack(archiveBytes, entryIndex, statusEl) {
  try {
    app.audio.unlockOnUserGesture();
    const wavBytes = extract_local_sound_wav(archiveBytes, entryIndex);
    const AudioCtx = window.AudioContext || window.webkitAudioContext;
    if (!AudioCtx) {
      statusEl.textContent = "WebAudio wird von diesem Browser nicht unterstuetzt.";
      return;
    }
    const ctx = app.audio.ctx || new AudioCtx();
    app.audio.ctx = ctx;
    if (ctx.state === "suspended") {
      await ctx.resume();
    }
    const bufCopy = wavBytes.buffer.slice(wavBytes.byteOffset, wavBytes.byteOffset + wavBytes.byteLength);
    const audioBuf = await ctx.decodeAudioData(bufCopy);
    const src = ctx.createBufferSource();
    src.buffer = audioBuf;
    src.connect(ctx.destination);
    src.start();
  } catch (e) {
    statusEl.textContent = `Lokale Audio-Wiedergabe fehlgeschlagen: ${e}`;
  }
}

function renderLocalAssetInspector() {
  const fileSel = document.getElementById("inspector-file-select");
  const palSel = document.getElementById("inspector-palette-select");
  const colorSel = document.getElementById("inspector-player-color");
  const zoomSel = document.getElementById("inspector-zoom");
  const showAnchor = document.getElementById("inspector-show-anchor").checked;
  const summaryEl = document.getElementById("inspector-summary");
  const galleryEl = document.getElementById("inspector-gallery");
  const audioSection = document.getElementById("inspector-audio-section");
  const pcmList = document.getElementById("inspector-pcm-list");
  const xmidiList = document.getElementById("inspector-xmidi-list");

  galleryEl.innerHTML = "";
  pcmList.innerHTML = "";
  xmidiList.innerHTML = "";
  audioSection.classList.add("hidden");

  const key = fileSel.value;
  const entry = key ? app.importedFiles.get(key) : null;
  if (!entry) {
    summaryEl.textContent =
      "Noch keine lokale Asset-Datei ausgewaehlt (unterstuetzt: .LBM, .BBM, .LST, .BOB, .IDX+.DAT, SOUND.LST, .FNT).";
    return;
  }

  const palEntry = palSel.value ? app.importedFiles.get(palSel.value) : null;
  const datEntry = /\.IDX$/i.test(entry.canonicalPath) ? findMatchingDatEntry(entry.canonicalPath) : null;
  const zoom = Number(zoomSel.value || 2);

  let decoded;
  try {
    decoded = JSON.parse(
      decode_local_asset_preview(
        entry.relativePath,
        entry.bytes,
        palEntry ? palEntry.bytes : undefined,
        datEntry ? datEntry.bytes : undefined,
        colorSel.value || "blue",
        64
      )
    );
  } catch (e) {
    summaryEl.textContent = `Dekodierungsfehler fuer '${entry.relativePath}': ${e}`;
    return;
  }

  const summaryLines = [`${decoded.format} · ${decoded.filename}`, decoded.summary];
  if (decoded.warnings && decoded.warnings.length > 0) {
    summaryLines.push(`Hinweise: ${decoded.warnings.slice(0, 3).join(" | ")}`);
  }
  summaryEl.textContent = summaryLines.join("\n");

  for (const tile of decoded.images || []) {
    const card = document.createElement("div");
    card.className = "inspector-tile";

    const wrap = document.createElement("div");
    wrap.className = "inspector-canvas-wrap";

    const canvas = document.createElement("canvas");
    canvas.width = Math.max(1, tile.width * zoom);
    canvas.height = Math.max(1, tile.height * zoom);
    canvas.dataset.assetKind = tile.kind;

    const rgba = decodeBase64ToBytes(tile.rgba_base64);
    const offscreen = document.createElement("canvas");
    offscreen.width = tile.width;
    offscreen.height = tile.height;
    const offCtx = offscreen.getContext("2d");
    offCtx.putImageData(new ImageData(rgba, tile.width, tile.height), 0, 0);

    const ctx = canvas.getContext("2d");
    ctx.imageSmoothingEnabled = false;
    ctx.drawImage(offscreen, 0, 0, canvas.width, canvas.height);

    if (showAnchor && (tile.nx !== 0 || tile.ny !== 0)) {
      const ax = tile.nx * zoom;
      const ay = tile.ny * zoom;
      ctx.strokeStyle = "rgba(255, 80, 80, 0.9)";
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(ax - 4, ay);
      ctx.lineTo(ax + 4, ay);
      ctx.moveTo(ax, ay - 4);
      ctx.lineTo(ax, ay + 4);
      ctx.stroke();
    }

    wrap.appendChild(canvas);
    card.appendChild(wrap);

    const title = document.createElement("div");
    title.className = "inspector-tile-title";
    title.textContent = tile.label;
    card.appendChild(title);

    const meta = document.createElement("div");
    meta.className = "inspector-tile-meta";
    meta.textContent = tile.details;
    card.appendChild(meta);

    galleryEl.appendChild(card);
  }

  const pcmSamples = decoded.pcm_samples || [];
  const xmidiSeqs = decoded.xmidi_sequences || [];
  if (pcmSamples.length > 0 || xmidiSeqs.length > 0) {
    audioSection.classList.remove("hidden");
    document.getElementById("inspector-pcm-count").textContent = String(pcmSamples.length);
    document.getElementById("inspector-xmidi-count").textContent = String(xmidiSeqs.length);

    for (const tr of pcmSamples) {
      const row = document.createElement("div");
      row.className = "audio-track-row";

      const info = document.createElement("span");
      info.textContent = `#${tr.index} · ${tr.format} · ${tr.sample_rate_hz || 11025} Hz · ${tr.duration_ms ?? 0} ms`;
      row.appendChild(info);

      const wf = document.createElement("canvas");
      wf.className = "audio-waveform";
      wf.width = 96;
      wf.height = 24;
      drawWaveformCanvas(wf, tr.waveform_preview);
      row.appendChild(wf);

      if (tr.playable_wav) {
        const playBtn = document.createElement("button");
        playBtn.className = "btn-xs btn-gold";
        playBtn.textContent = "Abspielen";
        playBtn.addEventListener("click", () => playLocalPcmTrack(entry.bytes, tr.index, summaryEl));
        row.appendChild(playBtn);
      }
      pcmList.appendChild(row);
    }

    for (const tr of xmidiSeqs) {
      const row = document.createElement("div");
      row.className = "audio-track-row";
      row.textContent = `#${tr.index} · ${tr.format} · ${tr.midi_track_count ?? 1} Spur(en) · ${tr.size_bytes} Bytes`;
      xmidiList.appendChild(row);
    }
  }
}

function setupGameView(game, splitscreen = false) {
  if (app.game) {
    app.game.free();
  }
  app.game = game;
  app.splitscreen = splitscreen;
  app.selectedTile = null;
  app.roadModeFromFlag = null;
  app.roadPreview = null;
  app.lastMessageCount = 0;
  document.getElementById("outcome-banner").classList.add("hidden");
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
  const stock = document.getElementById("fp-stock").value;
  const starts = document.getElementById("fp-starts").value;
  const fog = document.getElementById("fp-fog").value === "true";
  const seed = Number(document.getElementById("fp-seed").value || 20260001);

  const players = [
    { id: 0, name: "Spieler 1", faction: faction0, team: 1, is_ai: false, color_hex: "#2f6fed" },
  ];
  if (p2Mode === "ai") {
    players.push({ id: 1, name: "Computer", faction: "vikings", team: 2, is_ai: true, color_hex: "#d94141" });
  } else if (p2Mode === "human") {
    players.push({ id: 1, name: "Spieler 2", faction: "japanese", team: 2, is_ai: false, color_hex: "#e39b1c" });
  }

  const config = {
    seed,
    players,
    stock_preset: stock,
    fog_of_war: fog,
    start_position_mode: starts,
    victory: players.length > 1 ? "conquer_all" : { produce_wares: { ware: "plank", amount: 10 } },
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
  } else if (p2Mode === "ai") {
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
    if (app.game) {
      app.game.set_tab_visible(!document.hidden);
    }
  });

  document.getElementById("btn-back-menu").addEventListener("click", () => showScreen("start-screen"));
  document.getElementById("btn-outcome-menu").addEventListener("click", () => showScreen("start-screen"));
  document.getElementById("btn-outcome-next").addEventListener("click", () => launchCampaign(1));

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

  document.getElementById("btn-audio-toggle").addEventListener("click", () => {
    app.audio.unlockOnUserGesture();
    app.audio.setMuted(!app.audio.muted);
    updateAudioButton();
  });
  document.getElementById("audio-volume").addEventListener("input", (ev) => {
    app.audio.unlockOnUserGesture();
    app.audio.setVolume(Number(ev.target.value) / 100);
  });

  // Schwebende Fenster umschalten
  const wins = [
    ["btn-win-inventory", "win-inventory"],
    ["btn-win-economy", "win-economy"],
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

  // Spielstaende (Issue #16)
  document.getElementById("btn-save-idb").addEventListener("click", async () => {
    if (!app.game) return;
    try {
      const json = app.game.export_save_json();
      await saveGameToIndexedDb("autosave", json);
      document.getElementById("save-status").textContent =
        `Spielstand bei Tick ${app.game.tick()} lokal in IndexedDB gesichert.`;
    } catch (e) {
      document.getElementById("save-status").textContent = `Speichern fehlgeschlagen (letzter Stand bleibt erhalten): ${e}`;
    }
  });

  document.getElementById("btn-load-idb").addEventListener("click", async () => {
    if (!app.game) return;
    try {
      const rec = await loadGameFromIndexedDb("autosave");
      if (!rec) {
        document.getElementById("save-status").textContent = "Noch keine lokale Sicherung vorhanden.";
        return;
      }
      app.game.import_save_json(rec.rawJson, null);
      document.getElementById("save-status").textContent =
        `Spielstand wiederhergestellt (Tick ${app.game.tick()}).`;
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
      const text = await file.text();
      app.game.import_save_json(text, null);
      document.getElementById("save-status").textContent =
        `Spielstand aus '${file.name}' geladen (Tick ${app.game.tick()}).`;
      renderHudWidgets();
    } catch (e) {
      document.getElementById("save-status").textContent =
        `Ungueltiger oder beschaedigter Spielstand (aktueller Stand erhalten): ${e}`;
    }
    ev.target.value = "";
  });

  // Canvas-Interaktion (Klick, Pan, Zoom am Mauszeiger, Wegvorschau)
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
    const picked = JSON.parse(app.game.pick_tile_json(0, e.clientX - rect.left, e.clientY - rect.top));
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
    app.audio.playEvent("click");
    renderContextPanel();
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

  // Minikarte Klick -> Kamera springt direkt zum Ort
  document.getElementById("minimap-canvas").addEventListener("click", (e) => {
    if (!app.game) return;
    const hud = JSON.parse(app.game.hud_snapshot_json(0));
    const rect = e.currentTarget.getBoundingClientRect();
    const tx = Math.floor(((e.clientX - rect.left) / rect.width) * hud.map_width);
    const ty = Math.floor(((e.clientY - rect.top) / rect.height) * hud.map_height);
    app.game.focus_tile(0, Math.max(0, tx), Math.max(0, ty));
  });
}

function cancelActiveAction() {
  app.roadModeFromFlag = null;
  app.roadPreview = null;
  for (const w of document.querySelectorAll(".floating-win")) {
    w.classList.add("hidden");
  }
  renderContextPanel();
}

function bindKeyboardAndGamepad() {
  window.addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      cancelActiveAction();
    } else if (e.key === " " && app.game && document.getElementById("game-screen").classList.contains("active")) {
      e.preventDefault();
      document.getElementById("btn-pause").click();
    } else if (e.key.toLowerCase() === "b" && app.game) {
      document.getElementById("btn-toggle-sites").click();
    } else if (app.splitscreen) {
      app.p2Keys.add(e.key.toLowerCase());
    }
  });
  window.addEventListener("keyup", (e) => {
    app.p2Keys.delete(e.key.toLowerCase());
  });
}

function updateSplitscreenPlayer2Input() {
  if (!app.splitscreen || !app.game) return;
  const speed = 7;
  if (app.p2Keys.has("i")) app.p2Cursor.y -= speed;
  if (app.p2Keys.has("k")) app.p2Cursor.y += speed;
  if (app.p2Keys.has("j")) app.p2Cursor.x -= speed;
  if (app.p2Keys.has("l")) app.p2Cursor.x += speed;

  // Gamepad-Abfrage (robust gegen Geraeteverlust!)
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

function renderContextPanel() {
  const titleEl = document.getElementById("ctx-title");
  const bodyEl = document.getElementById("ctx-body");
  if (!app.game || !app.selectedTile) {
    titleEl.textContent = "Feld auswaehlen";
    bodyEl.textContent = "Klicke ein Kartenfeld an, um Fahnen, Wege oder Gebaeude zu bauen.";
    return;
  }

  const hud = JSON.parse(app.game.hud_snapshot_json(0));
  const { x, y } = app.selectedTile;
  titleEl.textContent = `Feld (${x}, ${y})`;
  bodyEl.innerHTML = "";

  const flag = hud.flags.find((f) => f.coord.x === x && f.coord.y === y);
  const bld = hud.buildings.find((b) => b.coord.x === x && b.coord.y === y);

  if (flag) {
    const p = document.createElement("p");
    p.textContent = `Fahne #${flag.id} · Wartende Waren: ${flag.wares.length}/8`;
    bodyEl.appendChild(p);
    const row = document.createElement("div");
    row.className = "button-row";

    const btnRoad = document.createElement("button");
    btnRoad.className = "btn-sm btn-gold";
    btnRoad.textContent = "Weg bauen";
    btnRoad.addEventListener("click", () => {
      app.roadModeFromFlag = flag.id;
      titleEl.textContent = `Weg ab Fahne #${flag.id} (Esc bricht ab)`;
    });
    row.appendChild(btnRoad);

    const btnGeo = document.createElement("button");
    btnGeo.className = "btn-sm";
    btnGeo.textContent = "Geologe rufen";
    btnGeo.addEventListener("click", () => {
      app.game.submit_command_json(0, JSON.stringify({ type: "dispatch_geologist", flag_id: flag.id }));
    });
    row.appendChild(btnGeo);

    const btnScout = document.createElement("button");
    btnScout.className = "btn-sm";
    btnScout.textContent = "Spaeher rufen";
    btnScout.addEventListener("click", () => {
      app.game.submit_command_json(0, JSON.stringify({ type: "dispatch_scout", flag_id: flag.id }));
    });
    row.appendChild(btnScout);

    if (!flag.attached_building) {
      const btnDel = document.createElement("button");
      btnDel.className = "btn-sm btn-danger";
      btnDel.textContent = "Fahne abreissen";
      btnDel.addEventListener("click", () => {
        app.game.submit_command_json(0, JSON.stringify({ type: "remove_flag", flag_id: flag.id }));
      });
      row.appendChild(btnDel);
    }
    bodyEl.appendChild(row);
    return;
  }

  if (bld) {
    const info = document.createElement("div");
    const stateDesc = bld.state.UnderConstruction
      ? `Baustelle · Bretter ${bld.state.UnderConstruction.planks_delivered}/${bld.state.UnderConstruction.planks_needed} · Steine ${bld.state.UnderConstruction.stones_delivered}/${bld.state.UnderConstruction.stones_needed}`
      : `Aktiv · Wartegrund: ${bld.state.Active?.wait_reason ? JSON.stringify(bld.state.Active.wait_reason) : "Laeuft"}`;
    info.innerHTML = `<strong>${escapeHtml(BUILDING_LABELS[bld.kind] || bld.kind)}</strong><br/>${escapeHtml(stateDesc)}`;
    bodyEl.appendChild(info);

    const row = document.createElement("div");
    row.className = "button-row";
    const btnRoad = document.createElement("button");
    btnRoad.className = "btn-sm btn-gold";
    btnRoad.textContent = "Weg ab Gebaeudefahne";
    btnRoad.addEventListener("click", () => {
      app.roadModeFromFlag = bld.flag_id;
      titleEl.textContent = `Weg ab Fahne #${bld.flag_id} (Esc bricht ab)`;
    });
    row.appendChild(btnRoad);

    if (bld.kind !== "headquarters") {
      const btnDem = document.createElement("button");
      btnDem.className = "btn-sm btn-danger";
      btnDem.textContent = "Abreissen";
      btnDem.addEventListener("click", () => {
        app.game.submit_command_json(0, JSON.stringify({ type: "demolish_building", building_id: bld.id }));
      });
      row.appendChild(btnDem);
    }
    bodyEl.appendChild(row);
    return;
  }

  // Freies Feld -> Fahne & Gebaeude-Bauauswahl
  const btnFlag = document.createElement("button");
  btnFlag.className = "btn-sm btn-gold";
  btnFlag.textContent = "Fahne setzen";
  btnFlag.addEventListener("click", () => {
    app.game.submit_command_json(0, JSON.stringify({ type: "place_flag", at: { x, y } }));
    app.audio.playEvent("build");
  });
  bodyEl.appendChild(btnFlag);

  const grid = document.createElement("div");
  grid.className = "build-grid";
  const quickBuildings = [
    "woodcutter",
    "forester",
    "sawmill",
    "quarry",
    "well",
    "farm",
    "mill",
    "bakery",
    "barracks",
    "storehouse",
    "coal_mine",
    "iron_mine",
    "iron_smelter",
    "metalworks",
    "harbor",
    "shipyard",
  ];
  for (const kind of quickBuildings) {
    const b = document.createElement("button");
    b.className = "btn-xs";
    b.textContent = BUILDING_LABELS[kind] || kind;
    b.addEventListener("click", () => {
      app.game.submit_command_json(0, JSON.stringify({ type: "place_building", kind, at: { x, y } }));
      app.audio.playEvent("build");
    });
    grid.appendChild(b);
  }
  bodyEl.appendChild(grid);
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
  const balEl = document.getElementById("hud-balance-badge");
  balEl.textContent = ok ? `Bilanz OK (${bal.produced} prod.)` : "Bilanz-Fehler!";

  if (hud.messages.length > app.lastMessageCount) {
    app.audio.playEvent("message");
    app.lastMessageCount = hud.messages.length;
  }

  // Sieg/Niederlage-Banner
  if (hud.outcome) {
    const banner = document.getElementById("outcome-banner");
    banner.classList.remove("hidden");
    document.getElementById("outcome-title").textContent =
      hud.outcome.winner === 0 ? "Sieg!" : "Partie beendet";
    document.getElementById("outcome-reason").textContent = hud.outcome.reason;
    document
      .getElementById("btn-outcome-next")
      .classList.toggle("hidden", !hud.outcome.unlocked_scenario);
  }

  // Bestaende-Fenster aktualisieren wenn offen
  if (!document.getElementById("win-inventory").classList.contains("hidden")) {
    const invEl = document.getElementById("inventory-content");
    const totals = {};
    const workers = {};
    for (const b of hud.buildings) {
      if (b.owner === 0 && b.warehouse) {
        for (const [k, v] of Object.entries(b.warehouse.wares || {})) {
          totals[k] = (totals[k] || 0) + v;
        }
        for (const [k, v] of Object.entries(b.warehouse.workers || {})) {
          workers[k] = (workers[k] || 0) + v;
        }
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

  // Verteilung-Fenster
  if (!document.getElementById("win-economy").classList.contains("hidden")) {
    const ecoEl = document.getElementById("economy-content");
    ecoEl.innerHTML = `<p>Steuere Transport- und Werkzeugbau-Prioritaeten direkt fuer die Simulation:</p>`;
    for (const [ware, label] of [
      ["plank", "Transport-Prioritaet: Brett"],
      ["bread", "Transport-Prioritaet: Brot"],
      ["pickaxe", "Werkzeugschmiede: Spitzhacke"],
      ["axe", "Werkzeugschmiede: Axt"],
    ]) {
      const row = document.createElement("div");
      row.className = "mini-list-item";
      row.innerHTML = `<span>${label}</span>`;
      const slider = document.createElement("input");
      slider.type = "range";
      slider.min = "0";
      slider.max = "10";
      slider.value = "7";
      slider.addEventListener("change", () => {
        const isTool = ware === "pickaxe" || ware === "axe";
        const cmd = isTool
          ? { type: "set_tool_priority", tool: ware, priority: Number(slider.value) }
          : { type: "set_transport_priority", ware, priority: Number(slider.value) };
        app.game.submit_command_json(0, JSON.stringify(cmd));
      });
      row.appendChild(slider);
      ecoEl.appendChild(row);
    }
  }

  // Meldungen-Fenster (Klick springt zum Ort!)
  if (!document.getElementById("win-messages").classList.contains("hidden")) {
    const msgEl = document.getElementById("messages-content");
    msgEl.innerHTML = "";
    for (const m of [...hud.messages].reverse()) {
      const div = document.createElement("div");
      div.className = "msg-item";
      div.innerHTML = `<strong>${escapeHtml(m.title)}</strong> (Tick ${m.tick})<br/>${escapeHtml(m.body)}`;
      div.addEventListener("click", () => {
        if (m.location) {
          app.game.focus_tile(0, m.location.x, m.location.y);
        }
      });
      msgEl.appendChild(div);
    }
    if (hud.messages.length === 0) {
      msgEl.textContent = "Noch keine Meldungen vorhanden.";
    }
  }
}

// ============================================================================
// Karteneditor (Issue #25)
// ============================================================================
function openEditor() {
  if (!app.editor) {
    app.editor = new WasmEditor(28, 24, "Eigene Karte");
  }
  showScreen("editor-screen");
  drawEditorMap();
}

function drawEditorMap() {
  if (!app.editor) return;
  const map = JSON.parse(app.editor.map_json());
  const canvas = document.getElementById("editor-canvas");
  const ctx = canvas.getContext("2d");
  ctx.fillStyle = "#14283b";
  ctx.fillRect(0, 0, canvas.width, canvas.height);

  const cw = canvas.width / map.width;
  const ch = canvas.height / map.height;
  for (let y = 0; y < map.height; y++) {
    for (let x = 0; x < map.width; x++) {
      const t = map.tiles[y * map.width + x];
      const colors = {
        meadow: "#5b8e3e",
        water: "#2570a3",
        coast: "#d9c891",
        mountain: "#7d776f",
        mountain_meadow: "#6c8549",
      };
      ctx.fillStyle = colors[t.terrain] || "#5b8e3e";
      ctx.fillRect(x * cw, y * ch, Math.ceil(cw), Math.ceil(ch));
      if (t.object && t.object.tree) {
        ctx.fillStyle = "#1f4f1c";
        ctx.beginPath();
        ctx.arc(x * cw + cw * 0.5, y * ch + ch * 0.5, cw * 0.32, 0, Math.PI * 2);
        ctx.fill();
      }
      if (t.harbor_spot) {
        ctx.fillStyle = "#66e3ff";
        ctx.fillText("⚓", x * cw + 4, y * ch + ch * 0.75);
      }
    }
  }
  for (const sp of map.start_points) {
    ctx.strokeStyle = "#ffe066";
    ctx.lineWidth = 2;
    ctx.strokeRect(sp.coord.x * cw, sp.coord.y * ch, cw, ch);
  }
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
    const el = document.getElementById("ed-report");
    el.textContent = rep.valid
      ? `Karte gueltig! Startgebiete: ${rep.resource_summary_per_start.length}\n${JSON.stringify(
          rep.resource_summary_per_start,
          null,
          2
        )}`
      : `Pruefung meldet Fehler:\n${rep.issues.map((i) => `- [${i.code}] ${i.message}`).join("\n")}`;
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
      app.editor.import_exchange_json(await file.text());
      drawEditorMap();
      document.getElementById("ed-report").textContent = `Karte '${file.name}' importiert.`;
    } catch (e) {
      document.getElementById("ed-report").textContent = `Importfehler: ${e}`;
    }
    ev.target.value = "";
  });

  document.getElementById("editor-canvas").addEventListener("click", (e) => {
    if (!app.editor) return;
    const map = JSON.parse(app.editor.map_json());
    const rect = e.currentTarget.getBoundingClientRect();
    const tx = Math.floor(((e.clientX - rect.left) / rect.width) * map.width);
    const ty = Math.floor(((e.clientY - rect.top) / rect.height) * map.height);
    const radius = Number(document.getElementById("ed-radius").value);
    const bval = document.getElementById("ed-brush").value;
    const brushMap = {
      meadow: { brush: "set_terrain", terrain: "meadow" },
      water: { brush: "set_terrain", terrain: "water" },
      coast: { brush: "set_terrain", terrain: "coast" },
      mountain: { brush: "set_terrain", terrain: "mountain" },
      raise: { brush: "raise_elevation", delta: 1 },
      lower: { brush: "raise_elevation", delta: -1 },
      forest: { brush: "paint_forest", stage: 3 },
      stone: { brush: "paint_stone", remaining: 6 },
      clear: { brush: "clear_object" },
      coal: { brush: "paint_resource", kind: "coal", amount: 12 },
      iron: { brush: "paint_resource", kind: "iron_ore", amount: 10 },
      gold: { brush: "paint_resource", kind: "gold_ore", amount: 8 },
      harbor: { brush: "toggle_harbor_spot", enabled: true },
      start0: { brush: "set_start_point", slot: 0 },
      start1: { brush: "set_start_point", slot: 1 },
    };
    app.editor.apply_brush_json(tx, ty, radius, JSON.stringify(brushMap[bval]));
    drawEditorMap();
  });
}

function mainLoop(now) {
  const dt = app.lastFrameTime ? now - app.lastFrameTime : 16.6;
  app.lastFrameTime = now;

  if (app.game && document.getElementById("game-screen").classList.contains("active")) {
    const t0 = performance.now();
    app.game.advance_frame_ms(dt);
    updateSplitscreenPlayer2Input();

    const frame0 = JSON.parse(app.game.render_frame_json(0, 0, app.showBuildSites));
    const cam0 = JSON.parse(app.game.camera_json(0));
    const c0 = document.getElementById("game-canvas-0");
    drawGameFrame(c0.getContext("2d"), c0, frame0, cam0, {
      timeMs: now,
      selectedTile: app.selectedTile,
      roadPreview: app.roadPreview,
    });

    if (app.splitscreen) {
      const frame1 = JSON.parse(app.game.render_frame_json(1, 1, app.showBuildSites));
      const cam1 = JSON.parse(app.game.camera_json(1));
      const c1 = document.getElementById("game-canvas-1");
      drawGameFrame(c1.getContext("2d"), c1, frame1, cam1, {
        timeMs: now,
        virtualCursor: { x: app.p2Cursor.x, y: app.p2Cursor.y, color: "#f2c45a" },
      });
    }

    const hud = JSON.parse(app.game.hud_snapshot_json(0));
    drawMinimap(document.getElementById("minimap-canvas"), frame0, hud.map_width, hud.map_height);

    const frameMs = performance.now() - t0;
    app.fpsSamples.push(dt);
    if (app.fpsSamples.length > 20) app.fpsSamples.shift();
    const avgDt = app.fpsSamples.reduce((a, b) => a + b, 0) / app.fpsSamples.length;
    const fps = Math.round(1000 / Math.max(1, avgDt));
    document.getElementById("perf-overlay").textContent =
      `FPS: ${fps} · Frame: ${frameMs.toFixed(1)} ms · Objekte: ${frame0.visible_object_count}`;

    if (Math.floor(now / 250) !== Math.floor((now - dt) / 250)) {
      renderHudWidgets();
    }
  }

  requestAnimationFrame(mainLoop);
}

bootstrap();
