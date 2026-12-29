import type {
  BuildingInspectorData,
  HistorySample,
  MinimapData,
  PostboxMessage,
  S2DebugApi,
  UiMeta,
} from "./main";

const dbg = (): S2DebugApi => window.__S2_DEBUG__!;

const SITE_LABELS = [
  "Kein Bauplatz",
  "Fahnenplatz",
  "Bergwerkplatz",
  "Hüttenplatz",
  "Hausplatz",
  "Burgplatz",
  "Hafenplatz",
] as const;

const WARE_NAMES = [
  "Baumstämme",
  "Bretter",
  "Granit",
  "Schweine",
  "Getreide",
  "Mehl",
  "Fisch",
  "Schinken",
  "Brot",
  "Wasser",
  "Bier",
  "Kohle",
  "Eisenerz",
  "Golderz",
  "Eisen",
  "Goldmünzen",
  "Zange",
  "Axt",
  "Säge",
  "Spitzhacke",
  "Hammer",
  "Schaufel",
  "Schmelzpfanne",
  "Angel",
  "Sense",
  "Fleischerbeil",
  "Nudelholz",
  "Bogen",
  "Schwert",
  "Schild",
  "Ruderboot",
  "Segelschiff",
  "Esel",
];

const PROFESSION_NAMES = [
  "Gehilfe",
  "Bauarbeiter",
  "Planierer",
  "Holzfäller",
  "Förster",
  "Steinmetz",
  "Fischer",
  "Jäger",
  "Schreiner",
  "Bauer",
  "Schweinehirt",
  "Eselzüchter",
  "Müller",
  "Bäcker",
  "Metzger",
  "Bierbrauer",
  "Bergarbeiter",
  "Eisengießer",
  "Schmied",
  "Münzpräger",
  "Schlosser",
  "Schiffbauer",
  "Gelehrter",
  "Erkunder",
  "Soldat",
  "Träger",
  "Geologe",
];

const TRANSPORT_GROUPS: Array<{ id: number; name: string }> = [
  { id: 0, name: "Münzen" },
  { id: 1, name: "Waffen" },
  { id: 2, name: "Bier" },
  { id: 3, name: "Eisen" },
  { id: 4, name: "Gold" },
  { id: 5, name: "Kohle" },
  { id: 6, name: "Bretter" },
  { id: 7, name: "Steine" },
  { id: 8, name: "Minen-Nahrung" },
  { id: 9, name: "Werkzeuge" },
  { id: 10, name: "Landwirtschaft" },
  { id: 11, name: "Rohholz" },
  { id: 12, name: "Boote" },
  { id: 13, name: "Wasser" },
];

const BUILD_QUICK: Array<{ kind: number; name: string }> = [
  { kind: 3, name: "Holzfäller" },
  { kind: 4, name: "Forsthaus" },
  { kind: 5, name: "Sägewerk" },
  { kind: 6, name: "Steinbruch" },
  { kind: 9, name: "Bauernhof" },
  { kind: 14, name: "Brunnen" },
  { kind: 27, name: "Baracke" },
];

interface WinRecord {
  id: string;
  el: HTMLDivElement;
  body: HTMLDivElement;
  pinBtn: HTMLButtonElement;
  titleText: HTMLSpanElement;
  pinned: boolean;
  autoClose: boolean;
  kind: "tile" | "global" | "inspector";
  refresh?: () => void;
  onClose?: () => void;
}

const windows = new Map<string, WinRecord>();
let zTop = 600;
let magnifierTarget: { x: number; y: number } | null = null;
let dragState: { win: WinRecord; offX: number; offY: number } | null = null;

function rootEl(): HTMLElement {
  let root = document.getElementById("s2-windows-root");
  if (!root) {
    root = document.createElement("div");
    root.id = "s2-windows-root";
    document.body.appendChild(root);
  }
  return root;
}

function bringToFront(win: WinRecord) {
  if (win.pinned) {
    win.el.style.zIndex = String(++zTop);
    return;
  }
  win.el.style.zIndex = String(++zTop);
}

function updatePinVisual(win: WinRecord) {
  win.pinBtn.textContent = win.pinned ? "📌" : "📍";
  win.pinBtn.title = win.pinned ? "Angeheftet (Klick zum Lösen)" : "Anheften";
  win.pinBtn.setAttribute("aria-pressed", String(win.pinned));
  win.el.classList.toggle("s2-win-pinned", win.pinned);
}

function setPinned(win: WinRecord, pinned: boolean) {
  win.pinned = pinned;
  updatePinVisual(win);
}

function closeWindow(id: string) {
  const win = windows.get(id);
  if (!win) return;
  win.onClose?.();
  win.el.remove();
  windows.delete(id);
}

function createWindow(opts: {
  id: string;
  title: string;
  testId?: string;
  left?: number;
  top?: number;
  width?: number;
  height?: number;
  autoClose?: boolean;
  kind?: WinRecord["kind"];
  onClose?: () => void;
}): WinRecord {
  const el = document.createElement("div");
  el.className = "s2-window";
  el.dataset.windowId = opts.id;
  el.dataset.testid = opts.testId ?? `win-${opts.id}`;
  el.style.left = `${opts.left ?? 120 + (windows.size % 5) * 24}px`;
  el.style.top = `${opts.top ?? 70 + (windows.size % 5) * 20}px`;
  if (opts.width) el.style.width = `${opts.width}px`;
  if (opts.height) el.style.height = `${opts.height}px`;
  el.style.zIndex = String(++zTop);
  el.innerHTML = `
    <div class="s2-win-title" data-testid="win-title-${opts.id}">
      <span class="s2-win-title-text"></span>
      <div class="s2-win-buttons">
        <button class="s2-win-pin" type="button" data-testid="win-pin-${opts.id}" title="Anheften">📍</button>
        <button class="s2-win-close" type="button" data-testid="win-close-${opts.id}" title="Schließen">✕</button>
      </div>
    </div>
    <div class="s2-win-body" data-testid="win-body-${opts.id}"></div>
  `;
  const titleEl = el.querySelector(".s2-win-title") as HTMLDivElement;
  const titleText = el.querySelector(".s2-win-title-text") as HTMLSpanElement;
  const body = el.querySelector(".s2-win-body") as HTMLDivElement;
  const pinBtn = el.querySelector(".s2-win-pin") as HTMLButtonElement;
  const closeBtn = el.querySelector(".s2-win-close") as HTMLButtonElement;
  titleText.textContent = opts.title;
  rootEl().appendChild(el);
  const win: WinRecord = {
    id: opts.id,
    el,
    body,
    pinBtn,
    titleText,
    pinned: false,
    autoClose: opts.autoClose ?? false,
    kind: opts.kind ?? "global",
    onClose: opts.onClose,
  };
  updatePinVisual(win);
  windows.set(opts.id, win);
  bringToFront(win);

  el.addEventListener("pointerdown", () => bringToFront(win));
  el.addEventListener("contextmenu", (ev) => {
    ev.preventDefault();
    if (!win.pinned) closeWindow(win.id);
  });
  pinBtn.addEventListener("click", (ev) => {
    ev.stopPropagation();
    setPinned(win, !win.pinned);
  });
  closeBtn.addEventListener("click", (ev) => {
    ev.stopPropagation();
    closeWindow(win.id);
  });
  titleEl.addEventListener("pointerdown", (ev) => {
    if ((ev.target as HTMLElement).closest("button")) return;
    ev.preventDefault();
    const rect = el.getBoundingClientRect();
    dragState = { win, offX: ev.clientX - rect.left, offY: ev.clientY - rect.top };
    bringToFront(win);
  });
  return win;
}

window.addEventListener("pointermove", (ev) => {
  if (!dragState) return;
  const win = dragState.win;
  const left = Math.max(0, Math.min(window.innerWidth - 120, ev.clientX - dragState.offX));
  const top = Math.max(40, Math.min(window.innerHeight - 40, ev.clientY - dragState.offY));
  win.el.style.left = `${left}px`;
  win.el.style.top = `${top}px`;
});
window.addEventListener("pointerup", () => {
  dragState = null;
});

function setBody(win: WinRecord, html: string) {
  win.body.innerHTML = html;
}

function attachClick(
  win: WinRecord,
  selector: string,
  handler: (el: HTMLElement, ev: Event) => void
) {
  win.body.querySelectorAll<HTMLElement>(selector).forEach((el) => {
    el.addEventListener("click", (ev) => handler(el, ev));
  });
}

function openGlobal(
  id: string,
  title: string,
  render: (win: WinRecord) => void
): WinRecord {
  const existing = windows.get(id);
  if (existing) {
    bringToFront(existing);
    existing.refresh?.();
    return existing;
  }
  const win = createWindow({
    id,
    title,
    testId: `win-${id}`,
    width: 460,
    height: 430,
    kind: "global",
  });
  win.refresh = () => render(win);
  win.refresh();
  return win;
}

// ---------------- Tile context window ----------------

function openTileWindow(x: number, y: number) {
  for (const w of [...windows.values()]) {
    if (w.kind === "tile" && !w.pinned) closeWindow(w.id);
  }
  const id = `tile-${x}-${y}`;
  const d = dbg();
  const site = d.nodeSite(x, y);
  const siteLabel = SITE_LABELS[site] ?? "Kein Bauplatz";
  const meta = d.uiMeta();
  const building = meta.buildings.find((b) => b.x === x && b.y === y);
  const mini = d.minimapData();
  const hasFlag = mini.flags.some((f) => f[0] === x && f[1] === y);
  const win = createWindow({
    id,
    title: `Kachel (${x}, ${y})`,
    testId: `win-tile`,
    left: 140,
    top: 110,
    width: 340,
    kind: "tile",
    autoClose: true,
  });
  const buildButtons = BUILD_QUICK.map(
    (b) =>
      `<button class="s2-btn" data-testid="tile-build-${b.kind}" data-kind="${b.kind}">${b.name} bauen</button>`
  ).join("");
  setBody(
    win,
    `
    <div class="s2-tile-info">
      <p data-testid="tile-coords">Knoten (${x}, ${y})</p>
      <p data-testid="tile-site">Bauplatz: ${siteLabel}</p>
      <p data-testid="tile-flag">${hasFlag ? "Fahne vorhanden" : "Keine Fahne"}</p>
      ${building ? `<p data-testid="tile-building">Gebäude: ${building.kind_name} (#${building.id})</p>` : ""}
    </div>
    <div class="s2-btn-grid" data-testid="tile-actions">
      <button class="s2-btn" data-testid="tile-place-flag">Flagge setzen</button>
      <button class="s2-btn" data-testid="tile-send-geologist">Geologe entsenden</button>
      <button class="s2-btn" data-testid="tile-send-scout">Kundschafter entsenden</button>
      ${buildButtons}
      <button class="s2-btn" data-testid="tile-center">Kamera zentrieren</button>
      ${building ? `<button class="s2-btn" data-testid="tile-open-building">Gebäude öffnen</button>` : ""}
      <button class="s2-btn s2-btn-danger" data-testid="tile-demolish">Abriss</button>
    </div>
  `
  );
  attachClick(win, '[data-testid="tile-place-flag"]', () => d.placeFlag(x, y));
  attachClick(win, '[data-testid="tile-send-geologist"]', () => d.sendGeologist(x, y));
  attachClick(win, '[data-testid="tile-send-scout"]', () => d.sendScout(x, y));
  attachClick(win, '[data-testid="tile-build-"]', () => {});
  win.body.querySelectorAll<HTMLElement>("[data-kind]").forEach((el) => {
    el.addEventListener("click", () => {
      const kind = Number(el.dataset.kind);
      d.placeBuilding(0, kind, x, y);
    });
  });
  attachClick(win, '[data-testid="tile-center"]', () => d.centerCameraOn(x, y));
  attachClick(win, '[data-testid="tile-open-building"]', () => {
    if (building) openBuildingInspector(building.id);
  });
  attachClick(win, '[data-testid="tile-demolish"]', () => {
    if (building) {
      d.demolishBuilding(building.id);
    } else {
      d.demolishFlagAt(x, y);
    }
  });
}

// ---------------- Building inspector ----------------

function openBuildingInspector(buildingId: number) {
  const id = `inspector-${buildingId}`;
  const existing = windows.get(id);
  if (existing) {
    bringToFront(existing);
    existing.refresh?.();
    return;
  }
  const win = createWindow({
    id,
    title: `Gebäude #${buildingId}`,
    testId: "win-inspector",
    left: 560,
    top: 110,
    width: 440,
    height: 520,
    kind: "inspector",
  });
  win.refresh = () => renderInspector(win, buildingId);
  win.refresh();
}

function renderInspector(win: WinRecord, buildingId: number) {
  const d = dbg();
  const data: BuildingInspectorData = d.buildingInspector(buildingId);
  if (!data || data.id === undefined) {
    setBody(win, `<p>Gebäude nicht gefunden.</p>`);
    return;
  }
  win.titleText.textContent = `${data.kind_name} #${data.id}`;
  const inputs = Object.entries(data.inputs)
    .map(([k, v]) => `${k}: ${v}`)
    .join(", ") || "–";
  const outputs = Object.entries(data.outputs)
    .map(([k, v]) => `${k}: ${v}`)
    .join(", ") || "–";
  const storageWares = Object.entries(data.storage_wares)
    .map(([k, v]) => `${k}: ${v}`)
    .join(", ") || "–";
  const storageProfs = Object.entries(data.storage_professions)
    .map(([k, v]) => `${k}: ${v}`)
    .join(", ") || "–";
  const isHarbor = data.kind === 2;
  const isWarehouse = data.is_storage;
  const wareRows = isWarehouse
    ? WARE_NAMES.map(
        (name, idx) => `
        <div class="s2-lock-row">
          <span>${name}</span>
          <span data-testid="insp-ware-count-${idx}">${data.storage_wares[name] ?? 0}</span>
          <button class="s2-btn s2-btn-small ${data.locked_wares.includes(name) ? "s2-active" : ""}"
            data-testid="ware-lock-${idx}" data-ware="${idx}">
            ${data.locked_wares.includes(name) ? "Gesperrt" : "Sperren"}
          </button>
          <button class="s2-btn s2-btn-small ${data.released_wares.includes(name) ? "s2-active" : ""}"
            data-testid="ware-release-${idx}" data-ware="${idx}">
            ${data.released_wares.includes(name) ? "Lagert aus" : "Auslagern"}
          </button>
        </div>`
      ).join("")
    : "";
  const profRows = isWarehouse
    ? PROFESSION_NAMES.map(
        (name, idx) => `
        <div class="s2-lock-row">
          <span>${name}</span>
          <span data-testid="insp-prof-count-${idx}">${data.storage_professions[name] ?? 0}</span>
          <button class="s2-btn s2-btn-small ${data.locked_professions.includes(name) ? "s2-active" : ""}"
            data-testid="prof-lock-${idx}" data-prof="${idx}">
            ${data.locked_professions.includes(name) ? "Gesperrt" : "Sperren"}
          </button>
          <button class="s2-btn s2-btn-small ${data.released_professions.includes(name) ? "s2-active" : ""}"
            data-testid="prof-release-${idx}" data-prof="${idx}">
            ${data.released_professions.includes(name) ? "Lagert aus" : "Auslagern"}
          </button>
        </div>`
      ).join("")
    : "";

  setBody(
    win,
    `
    <div class="s2-inspector" data-testid="inspector-content">
      <div class="s2-inspector-head">
        <strong>${data.kind_name}</strong> · Spieler ${data.player} · (${data.x}, ${data.y})
      </div>
      <div class="s2-inspector-grid">
        <span>Produktivität:</span><span data-testid="inspector-productivity">${data.productivity_percent}%</span>
        <span>Arbeiter:</span><span data-testid="inspector-worker">${data.worker || "–"}</span>
        <span>Werkzeug:</span><span>${data.required_tool || "–"}</span>
        <span>Status:</span><span data-testid="inspector-status">${data.built ? (data.paused ? "Angehalten" : "In Betrieb") : "Im Bau"}</span>
        <span>Eingang:</span><span data-testid="inspector-inputs">${inputs}</span>
        <span>Ausgang:</span><span data-testid="inspector-outputs">${outputs}</span>
      </div>
      <div class="s2-btn-row">
        <button class="s2-btn" data-testid="inspector-toggle-pause">${data.paused ? "Produktion fortsetzen" : "Produktion stoppen"}</button>
        <button class="s2-btn" data-testid="inspector-toggle-gold">${data.gold_supply ? "Goldzufuhr: Ein" : "Goldzufuhr: Aus"}</button>
        <button class="s2-btn s2-btn-danger" data-testid="inspector-demolish">Abriss…</button>
      </div>
      ${
        isHarbor
          ? `<div class="s2-subpanel" data-testid="inspector-harbor">
              <h4>Hafen-Expedition</h4>
              <p data-testid="inspector-expedition-state">${data.harbor_expedition_state ?? "Keine Expedition"}</p>
              <div class="s2-btn-row">
                <button class="s2-btn" data-testid="inspector-exp-start">Expedition starten</button>
                <button class="s2-btn" data-testid="inspector-exp-colony">Kolonie gründen</button>
                <button class="s2-btn" data-testid="inspector-exp-return">Rückkehr</button>
                <button class="s2-btn" data-testid="inspector-exp-abort">Abbrechen</button>
              </div>
            </div>`
          : ""
      }
      ${
        isWarehouse
          ? `<div class="s2-subpanel">
              <h4>Lagerhaus</h4>
              <p data-testid="inspector-storage-wares">Waren: ${storageWares}</p>
              <p data-testid="inspector-storage-profs">Berufe: ${storageProfs}</p>
              <div class="s2-lock-list" data-testid="inspector-ware-locks">${wareRows}</div>
              <div class="s2-lock-list" data-testid="inspector-prof-locks">${profRows}</div>
            </div>`
          : ""
      }
    </div>
  `
  );
  attachClick(win, '[data-testid="inspector-toggle-pause"]', () => {
    d.setBuildingPaused(buildingId, !data.paused);
    win.refresh?.();
  });
  attachClick(win, '[data-testid="inspector-toggle-gold"]', () => {
    d.setGoldSupply(buildingId, !data.gold_supply);
    win.refresh?.();
  });
  attachClick(win, '[data-testid="inspector-demolish"]', () => {
    const confirmWin = createWindow({
      id: `demolish-${buildingId}`,
      title: "Abriss bestätigen",
      testId: "win-demolish-confirm",
      left: 620,
      top: 220,
      width: 300,
      kind: "global",
    });
    setBody(
      confirmWin,
      `<p>${data.kind_name} wirklich abreißen?</p>
       <div class="s2-btn-row">
         <button class="s2-btn s2-btn-danger" data-testid="confirm-demolish">Wirklich abreißen</button>
         <button class="s2-btn" data-testid="cancel-demolish">Abbrechen</button>
       </div>`
    );
    attachClick(confirmWin, '[data-testid="confirm-demolish"]', () => {
      d.demolishBuilding(buildingId);
      closeWindow(confirmWin.id);
      closeWindow(win.id);
    });
    attachClick(confirmWin, '[data-testid="cancel-demolish"]', () => closeWindow(confirmWin.id));
  });
  if (isWarehouse) {
    win.body.querySelectorAll<HTMLElement>("[data-testid^='ware-lock-']").forEach((bt) => {
      bt.addEventListener("click", () => {
        const idx = Number(bt.dataset.ware);
        const name = WARE_NAMES[idx];
        d.setStorageLock(buildingId, false, idx, !data.locked_wares.includes(name));
        win.refresh?.();
      });
    });
    win.body.querySelectorAll<HTMLElement>("[data-testid^='ware-release-']").forEach((bt) => {
      bt.addEventListener("click", () => {
        const idx = Number(bt.dataset.ware);
        const name = WARE_NAMES[idx];
        d.setStorageRelease(buildingId, false, idx, !data.released_wares.includes(name));
        win.refresh?.();
      });
    });
    win.body.querySelectorAll<HTMLElement>("[data-testid^='prof-lock-']").forEach((bt) => {
      bt.addEventListener("click", () => {
        const idx = Number(bt.dataset.prof);
        const name = PROFESSION_NAMES[idx];
        d.setStorageLock(buildingId, true, idx, !data.locked_professions.includes(name));
        win.refresh?.();
      });
    });
    win.body.querySelectorAll<HTMLElement>("[data-testid^='prof-release-']").forEach((bt) => {
      bt.addEventListener("click", () => {
        const idx = Number(bt.dataset.prof);
        const name = PROFESSION_NAMES[idx];
        d.setStorageRelease(buildingId, true, idx, !data.released_professions.includes(name));
        win.refresh?.();
      });
    });
  }
  if (isHarbor) {
    attachClick(win, '[data-testid="inspector-exp-start"]', () => {
      d.startExpedition(buildingId);
      win.refresh?.();
    });
    const currentExpedition = () => {
      const m = d.maritimeSummary();
      return [...m.expeditions].reverse().find((e) => e.harbor_id === buildingId);
    };
    attachClick(win, '[data-testid="inspector-exp-colony"]', () => {
      const e = currentExpedition();
      if (e) d.commandExpedition(e.id, 2, 0);
      win.refresh?.();
    });
    attachClick(win, '[data-testid="inspector-exp-return"]', () => {
      const e = currentExpedition();
      if (e) d.commandExpedition(e.id, 1, 0);
      win.refresh?.();
    });
    attachClick(win, '[data-testid="inspector-exp-abort"]', () => {
      const e = currentExpedition();
      if (e) d.commandExpedition(e.id, 3, 0);
      win.refresh?.();
    });
  }
}

// ---------------- Global windows ----------------

function openWarenverteilung() {
  openGlobal("warenverteilung", "Warenverteilung", (win) => {
    const s = dbg().economySummary();
    const totals = new Map<string, number>();
    for (const n of s.nations) {
      for (const [k, v] of Object.entries(n.storage_wares)) {
        totals.set(k, (totals.get(k) ?? 0) + v);
      }
    }
    const rows = WARE_NAMES.map((name) => {
      const count = totals.get(name) ?? 0;
      const bar = Math.min(100, count * 4);
      return `<div class="s2-dist-row" data-testid="dist-row-${name}">
        <span>${name}</span>
        <div class="s2-bar"><div class="s2-bar-fill" style="width:${bar}%"></div></div>
        <span>${count}</span>
      </div>`;
    }).join("");
    setBody(
      win,
      `<div class="s2-window-scroll" data-testid="warenverteilung-content">
        <p class="s2-hint">Lagerbestände aller Völker (Warenverteilung)</p>
        ${rows}
      </div>`
    );
  });
}

function openTransport() {
  openGlobal("transport", "Transportprioritäten", (win) => {
    const meta: UiMeta = dbg().uiMeta();
    const order = meta.transport_priority;
    const rows = order
      .map((name, idx) => {
        const group = TRANSPORT_GROUPS.find((g) => g.name === name) ?? TRANSPORT_GROUPS[idx];
        return `<div class="s2-prio-row">
          <span class="s2-prio-rank">${idx + 1}</span>
          <span class="s2-prio-name">${name}</span>
          <button class="s2-btn s2-btn-small" data-testid="prio-up-${group.id}" data-group="${group.id}">▲</button>
          <button class="s2-btn s2-btn-small" data-testid="prio-down-${group.id}" data-group="${group.id}">▼</button>
        </div>`;
      })
      .join("");
    setBody(
      win,
      `<div class="s2-window-scroll" data-testid="transport-content">
        <p class="s2-hint">Transportprioritäten (höchste zuerst)</p>
        ${rows}
      </div>`
    );
    win.body.querySelectorAll<HTMLElement>("[data-testid^='prio-up-']").forEach((bt) => {
      bt.addEventListener("click", () => {
        dbg().moveTransportPriority(0, Number(bt.dataset.group), -1);
        win.refresh?.();
      });
    });
    win.body.querySelectorAll<HTMLElement>("[data-testid^='prio-down-']").forEach((bt) => {
      bt.addEventListener("click", () => {
        dbg().moveTransportPriority(0, Number(bt.dataset.group), 1);
        win.refresh?.();
      });
    });
  });
}

function openWerkzeuge() {
  openGlobal("werkzeuge", "Werkzeugschmiede", (win) => {
    const meta: UiMeta = dbg().uiMeta();
    const names = meta.tool_names.length ? meta.tool_names : WARE_NAMES.slice(16, 28);
    const rows = names
      .map((name, idx) => {
        const count = meta.tool_orders[idx] ?? 0;
        const pos = meta.tool_priority.indexOf(name);
        const prioPct = pos >= 0 ? Math.round(((names.length - pos) / names.length) * 100) : 0;
        return `<div class="s2-tool-row" data-testid="tool-row-${idx}">
          <span class="s2-tool-name">${name}</span>
          <div class="s2-bar s2-prio-bar"><div class="s2-bar-fill" style="width:${prioPct}%"></div></div>
          <span class="s2-tool-prio" data-testid="tool-prio-${idx}">${pos >= 0 ? pos + 1 : "-"}</span>
          <button class="s2-btn s2-btn-small" data-testid="tool-dec-${idx}">−</button>
          <span class="s2-tool-count" data-testid="tool-count-${idx}">${count}</span>
          <button class="s2-btn s2-btn-small" data-testid="tool-inc-${idx}">+</button>
          <button class="s2-btn s2-btn-small" data-testid="tool-up-${idx}">▲</button>
        </div>`;
      })
      .join("");
    setBody(
      win,
      `<div class="s2-window-scroll" data-testid="werkzeuge-content">
        <p class="s2-hint">Schlosserei: alle 12 Werkzeuge – Bestellmengen & Prioritätsbalken</p>
        ${rows}
      </div>`
    );
    win.body.querySelectorAll<HTMLElement>("[data-testid^='tool-inc-']").forEach((bt) => {
      bt.addEventListener("click", () => {
        const idx = Number(bt.dataset.testid!.split("-").pop());
        const cur = dbg().uiMeta().tool_orders[idx] ?? 0;
        dbg().setToolOrder(0, idx, Math.min(50, cur + 1));
        win.refresh?.();
      });
    });
    win.body.querySelectorAll<HTMLElement>("[data-testid^='tool-dec-']").forEach((bt) => {
      bt.addEventListener("click", () => {
        const idx = Number(bt.dataset.testid!.split("-").pop());
        const cur = dbg().uiMeta().tool_orders[idx] ?? 0;
        dbg().setToolOrder(0, idx, Math.max(0, cur - 1));
        win.refresh?.();
      });
    });
    win.body.querySelectorAll<HTMLElement>("[data-testid^='tool-up-']").forEach((bt) => {
      bt.addEventListener("click", () => {
        const idx = Number(bt.dataset.testid!.split("-").pop());
        dbg().raiseToolPriority(0, idx);
        win.refresh?.();
      });
    });
  });
}

function openMilitaer() {
  openGlobal("militaer", "Militär", (win) => {
    const m = dbg().militarySummary();
    const sl = m.sliders[0] ?? {
      defense_ratio: 50,
      attack_strength: 50,
      occupation_inland: 50,
      occupation_border_front: 50,
    };
    const values = [sl.defense_ratio, sl.attack_strength, sl.occupation_inland, sl.occupation_border_front];
    const labels = ["Verteidigeranteil", "Angriffsstärke", "Besetzung Inland", "Besetzung Grenze/Front"];
    const rows = labels
      .map(
        (label, i) => `<div class="s2-slider-row">
          <label for="mil-slider-${i}">${label}</label>
          <input id="mil-slider-${i}" type="range" min="0" max="100" value="${values[i]}"
            data-testid="mil-slider-${i}" data-slot="${i}" />
          <span data-testid="mil-val-${i}">${values[i]}</span>
        </div>`
      )
      .join("");
    setBody(
      win,
      `<div class="s2-window-scroll" data-testid="militaer-content">
        <p class="s2-hint">Militär-Regler (0–100)</p>
        ${rows}
        <p class="s2-hint">Grenzsteine: <span data-testid="mil-border-count">${m.border_stones}</span> · Duelle: ${m.duels_resolved}/${m.duels_started}</p>
      </div>`
    );
    win.body.querySelectorAll<HTMLInputElement>("input[type=range]").forEach((input) => {
      input.addEventListener("input", () => {
        const slot = Number(input.dataset.slot);
        dbg().setMilitarySliders(0, slot, Number(input.value));
        const valEl = win.body.querySelector(`[data-testid="mil-val-${slot}"]`);
        if (valEl) valEl.textContent = input.value;
      });
    });
  });
}

function drawLineGraph(canvas: HTMLCanvasElement, samples: HistorySample[], key: keyof HistorySample, color: string) {
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  const w = canvas.width;
  const h = canvas.height;
  ctx.clearRect(0, 0, w, h);
  ctx.fillStyle = "#1c1710";
  ctx.fillRect(0, 0, w, h);
  ctx.strokeStyle = "#5f4c33";
  ctx.strokeRect(0.5, 0.5, w - 1, h - 1);
  const vals = samples.map((s) => Number(s[key]));
  const maxV = Math.max(1, ...vals);
  ctx.beginPath();
  vals.forEach((v, i) => {
    const x = vals.length <= 1 ? 2 : 2 + (i / (vals.length - 1)) * (w - 4);
    const y = h - 4 - (v / maxV) * (h - 10);
    if (i === 0) ctx.moveTo(x, y);
    else ctx.lineTo(x, y);
  });
  ctx.strokeStyle = color;
  ctx.lineWidth = 1.6;
  ctx.stroke();
  ctx.fillStyle = "#f3e7c9";
  ctx.font = "9px Georgia";
  ctx.fillText(String(maxV), 4, 10);
}

function openStatistik() {
  openGlobal("statistik", "Waren- & Gebäudestatistik", (win) => {
    const samples = dbg().uiHistory();
    const last: HistorySample =
      samples[samples.length - 1] ?? {
        tick: 0,
        land: 0,
        buildings: 0,
        population: 0,
        wares: 0,
        military_strength: 0,
        gold: 0,
      };
    const meta = dbg().uiMeta();
    const graphs: Array<[keyof HistorySample, string, string, string]> = [
      ["land", "Land", "graph-land", "#7fb069"],
      ["buildings", "Gebäude", "graph-buildings", "#e0b354"],
      ["population", "Einwohner", "graph-population", "#8ecae6"],
      ["wares", "Waren", "graph-wares", "#d98c4a"],
      ["military_strength", "Militärstärke", "graph-military", "#d1495b"],
      ["gold", "Gold", "graph-gold", "#ffd166"],
    ];
    const graphHtml = graphs
      .map(
        ([key, label, testId]) => `<div class="s2-graph-card">
          <span>${label}: <b data-testid="stat-${testId}">${last[key]}</b></span>
          <canvas width="200" height="64" data-testid="${testId}" data-key="${key}"></canvas>
        </div>`
      )
      .join("");
    const buildingRows = meta.buildings
      .slice(0, 20)
      .map(
        (b) => `<button class="s2-btn s2-btn-small s2-building-btn" data-testid="stat-building-${b.id}" data-bid="${b.id}">
          ${b.kind_name} (${b.x},${b.y}) ${b.built ? "" : "⌛"}
        </button>`
      )
      .join("");
    setBody(
      win,
      `<div class="s2-window-scroll" data-testid="statistik-content">
        <div class="s2-graphs">${graphHtml}</div>
        <p class="s2-hint">Verlauf: ${samples.length} Messpunkte · Tick ${last.tick}</p>
        <div class="s2-btn-grid" data-testid="stat-building-list">${buildingRows || "<span>Keine Gebäude</span>"}</div>
      </div>`
    );
    graphs.forEach(([key, , testId, color]) => {
      const canvas = win.body.querySelector<HTMLCanvasElement>(`[data-testid="${testId}"]`);
      if (canvas) drawLineGraph(canvas, samples, key, color);
    });
    win.body.querySelectorAll<HTMLElement>("[data-bid]").forEach((bt) => {
      bt.addEventListener("click", () => openBuildingInspector(Number(bt.dataset.bid)));
    });
  });
}

function drawMinimap(
  canvas: HTMLCanvasElement,
  data: MinimapData,
  layers: { terrain: boolean; roads: boolean; buildings: boolean; owners: boolean },
  cam: { centerX: number; centerY: number; zoom: number; viewportW: number; viewportH: number }
) {
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  const cw = canvas.width;
  const ch = canvas.height;
  ctx.fillStyle = "#08131f";
  ctx.fillRect(0, 0, cw, ch);
  const w = data.width;
  const h = data.height;
  const cellW = cw / w;
  const cellH = ch / h;
  if (layers.terrain) {
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < w; x++) {
        const t = data.terrain[y * w + x];
        ctx.fillStyle =
          t === 0 ? "#184f8a" : t === 1 ? "#b9a66a" : t === 2 ? "#3f7a32" : t === 3 ? "#7a6f63" : "#e6eef2";
        ctx.fillRect(x * cellW, y * cellH, cellW + 0.5, cellH + 0.5);
      }
    }
  }
  if (layers.owners) {
    const colors = ["#e04b3c", "#4285d6", "#e6b93a", "#3bb273", "#b05cc6", "#ff8c42", "#4cc9f0"];
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < w; x++) {
        const o = data.owner[y * w + x];
        if (o !== 255) {
          ctx.fillStyle = colors[o % colors.length];
          ctx.globalAlpha = 0.45;
          ctx.fillRect(x * cellW, y * cellH, cellW + 0.5, cellH + 0.5);
        }
      }
    }
    ctx.globalAlpha = 1;
  }
  const worldW = w * 56;
  const worldH = h * 28;
  const mx = (wx: number) => (wx / worldW) * cw;
  const my = (wy: number) => (wy / worldH) * ch;
  if (layers.roads) {
    ctx.strokeStyle = "#e8d8a8";
    ctx.lineWidth = 1;
    for (const road of data.roads) {
      ctx.beginPath();
      road.forEach(([nx, ny], i) => {
        const px = mx(nx * 56 + ((ny & 1) ? 28 : 0));
        const py = my(ny * 28);
        if (i === 0) ctx.moveTo(px, py);
        else ctx.lineTo(px, py);
      });
      ctx.stroke();
    }
  }
  if (layers.buildings) {
    const colors = ["#e04b3c", "#4285d6", "#e6b93a", "#3bb273"];
    for (const b of data.buildings) {
      ctx.fillStyle = colors[b.player % colors.length];
      const px = mx(b.x * 56 + ((b.y & 1) ? 28 : 0));
      const py = my(b.y * 28);
      ctx.fillRect(px - 1.5, py - 1.5, 3.5, 3.5);
    }
    ctx.fillStyle = "#f7f0dc";
    for (const f of data.flags) {
      const px = mx(f[0] * 56 + ((f[1] & 1) ? 28 : 0));
      const py = my(f[1] * 28);
      ctx.fillRect(px, py, 1, 1);
    }
  }
  // Camera frame
  const halfW = cam.viewportW / Math.max(0.3, cam.zoom) / 2;
  const halfH = cam.viewportH / Math.max(0.3, cam.zoom) / 2;
  const fx = mx(cam.centerX - halfW);
  const fy = my(cam.centerY - halfH);
  const fw = mx(cam.centerX + halfW) - fx;
  const fh = my(cam.centerY + halfH) - fy;
  ctx.strokeStyle = "#ffffff";
  ctx.lineWidth = 1.2;
  ctx.strokeRect(fx, fy, fw, fh);
}

function openMinimap() {
  openGlobal("minimap", "Minimap", (win) => {
    const data = dbg().minimapData();
    const firstRender = !win.body.querySelector("#minimap-canvas");
    if (firstRender) {
      setBody(
        win,
        `<div class="s2-window-scroll" data-testid="minimap-content">
          <div class="s2-mm-layers">
            <label><input type="checkbox" id="mm-layer-terrain" data-testid="mm-layer-terrain" checked /> Gelände</label>
            <label><input type="checkbox" id="mm-layer-roads" data-testid="mm-layer-roads" checked /> Straßen</label>
            <label><input type="checkbox" id="mm-layer-buildings" data-testid="mm-layer-buildings" checked /> Gebäude</label>
            <label><input type="checkbox" id="mm-layer-owners" data-testid="mm-layer-owners" checked /> Besitzer</label>
          </div>
          <canvas id="minimap-canvas" data-testid="minimap-canvas" width="256" height="160"></canvas>
          <p class="s2-hint">Klick/Ziehen verschiebt die Kamera</p>
        </div>`
      );
      const canvas = win.body.querySelector<HTMLCanvasElement>("#minimap-canvas")!;
      let dragging = false;
      const moveCamera = (ev: PointerEvent) => {
        const rect = canvas.getBoundingClientRect();
        const px = ((ev.clientX - rect.left) / rect.width) * canvas.width;
        const py = ((ev.clientY - rect.top) / rect.height) * canvas.height;
        const worldW = data.width * 56;
        const worldH = data.height * 28;
        dbg().centerCameraWorld((px / canvas.width) * worldW, (py / canvas.height) * worldH);
        const d2 = dbg().minimapData();
        const cam = dbg().cameraState();
        const l = {
          terrain: win.body.querySelector<HTMLInputElement>("#mm-layer-terrain")!.checked,
          roads: win.body.querySelector<HTMLInputElement>("#mm-layer-roads")!.checked,
          buildings: win.body.querySelector<HTMLInputElement>("#mm-layer-buildings")!.checked,
          owners: win.body.querySelector<HTMLInputElement>("#mm-layer-owners")!.checked,
        };
        drawMinimap(canvas, d2, l, cam);
      };
      canvas.addEventListener("pointerdown", (ev) => {
        ev.stopPropagation();
        dragging = true;
        moveCamera(ev);
      });
      canvas.addEventListener("pointermove", (ev) => {
        if (!dragging) return;
        ev.stopPropagation();
        moveCamera(ev);
      });
      window.addEventListener("pointerup", () => {
        dragging = false;
      });
      win.body.querySelectorAll<HTMLInputElement>("input[type=checkbox]").forEach((cb) => {
        cb.addEventListener("change", () => {
          const l = {
            terrain: win.body.querySelector<HTMLInputElement>("#mm-layer-terrain")!.checked,
            roads: win.body.querySelector<HTMLInputElement>("#mm-layer-roads")!.checked,
            buildings: win.body.querySelector<HTMLInputElement>("#mm-layer-buildings")!.checked,
            owners: win.body.querySelector<HTMLInputElement>("#mm-layer-owners")!.checked,
          };
          drawMinimap(canvas, dbg().minimapData(), l, dbg().cameraState());
        });
      });
    }
    const canvas = win.body.querySelector<HTMLCanvasElement>("#minimap-canvas");
    if (canvas) {
      const l = {
        terrain: win.body.querySelector<HTMLInputElement>("#mm-layer-terrain")!.checked,
        roads: win.body.querySelector<HTMLInputElement>("#mm-layer-roads")!.checked,
        buildings: win.body.querySelector<HTMLInputElement>("#mm-layer-buildings")!.checked,
        owners: win.body.querySelector<HTMLInputElement>("#mm-layer-owners")!.checked,
      };
      const d2 = dbg().minimapData();
      drawMinimap(canvas, d2, l, dbg().cameraState());
    }
  });
}

function openPostkasten() {
  const win = openGlobal("postkasten", "Postkasten", (win) => {
    const messages = dbg().postboxMessages();
    const rows = messages
      .map(
        (m) => `<div class="s2-msg-row" data-testid="postbox-msg-${m.id}">
          <span class="s2-msg-tick">[${m.tick}]</span>
          <span class="s2-msg-text">${m.text}</span>
          <button class="s2-btn s2-btn-small" data-testid="postbox-goto-${m.id}" data-x="${m.x}" data-y="${m.y}">
            Gehe zu Ort
          </button>
        </div>`
      )
      .join("");
    const hasLupe = Boolean(win.body.querySelector("#lupe-canvas"));
    setBody(
      win,
      `<div class="s2-window-scroll" data-testid="postkasten-content">
        <div class="s2-postbox-list" data-testid="postbox-list">${rows || "<p>Keine Meldungen.</p>"}</div>
        <div class="s2-lupe-panel">
          <p class="s2-hint">Live-Lupe${magnifierTarget ? ` (${magnifierTarget.x}, ${magnifierTarget.y})` : " – Ort wählen"}</p>
          <canvas id="lupe-canvas" data-testid="lupe-canvas" width="320" height="240"></canvas>
        </div>
      </div>`
    );
    void hasLupe;
    win.body.querySelectorAll<HTMLElement>("[data-testid^='postbox-goto-']").forEach((bt) => {
      bt.addEventListener("click", () => {
        const x = Number(bt.dataset.x);
        const y = Number(bt.dataset.y);
        magnifierTarget = { x, y };
        dbg().centerCameraOn(x, y);
        const label = win.body.querySelector(".s2-lupe-panel .s2-hint");
        if (label) label.textContent = `Live-Lupe (${x}, ${y})`;
      });
    });
  });
  bringToFront(win);
}

// Live magnifier: copies a crop of the main WebGL canvas around screen center
// (camera is centered on the selected postbox location) into the Lupe canvas.
function startMagnifierLoop() {
  const step = () => {
    const lupe = document.getElementById("lupe-canvas") as HTMLCanvasElement | null;
    const main = document.getElementById("game-canvas") as HTMLCanvasElement | null;
    if (lupe && main && magnifierTarget) {
      const ctx = lupe.getContext("2d");
      if (ctx && main.width > 0 && main.height > 0) {
        const sw = Math.min(220, main.width);
        const sh = Math.min(150, main.height);
        const sx = Math.floor((main.width - sw) / 2);
        const sy = Math.floor((main.height - sh) / 2);
        ctx.clearRect(0, 0, lupe.width, lupe.height);
        ctx.drawImage(main, sx, sy, sw, sh, 0, 0, lupe.width, lupe.height);
        ctx.strokeStyle = "#c9b37e";
        ctx.lineWidth = 2;
        ctx.strokeRect(1, 1, lupe.width - 2, lupe.height - 2);
      }
    }
    requestAnimationFrame(step);
  };
  requestAnimationFrame(step);
}

// ---------------- Initialization ----------------

export function createClassicUi() {
  // Toolbar buttons
  const toolbar = document.getElementById("s2-ui-toolbar");
  if (toolbar) {
    const openers: Record<string, () => void> = {
      warenverteilung: openWarenverteilung,
      transport: openTransport,
      werkzeuge: openWerkzeuge,
      militaer: openMilitaer,
      statistik: openStatistik,
      minimap: openMinimap,
      postkasten: openPostkasten,
    };
    toolbar.querySelectorAll<HTMLElement>("[data-open-window]").forEach((btn) => {
      btn.addEventListener("click", () => {
        const key = btn.dataset.openWindow!;
        openers[key]?.();
      });
    });
  }

  // Canvas interactions: single click opens context tile window; double click centers camera.
  const canvas = document.getElementById("game-canvas") as HTMLCanvasElement | null;
  if (canvas) {
    canvas.addEventListener("click", (ev) => {
      if (ev.button !== 0 || dragState) return;
      const dpr = canvas.width / Math.max(1, canvas.clientWidth);
      const picked = dbg().pickScreenNode(ev.offsetX * dpr, ev.offsetY * dpr);
      openTileWindow(picked[0], picked[1]);
    });
    canvas.addEventListener("dblclick", (ev) => {
      const dpr = canvas.width / Math.max(1, canvas.clientWidth);
      const picked = dbg().pickScreenNode(ev.offsetX * dpr, ev.offsetY * dpr);
      dbg().centerCameraOn(picked[0], picked[1]);
    });
  }

  // Keyboard shortcuts for global management windows & Escape closes topmost unpinned window.
  window.addEventListener("keydown", (ev) => {
    const tag = (ev.target as HTMLElement | null)?.tagName ?? "";
    if (tag === "INPUT" || tag === "SELECT" || tag === "TEXTAREA") return;
    if (ev.code === "Escape") {
      const open = [...windows.values()].filter((w) => !w.pinned);
      if (open.length > 0) {
        open.sort((a, b) => Number(b.el.style.zIndex) - Number(a.el.style.zIndex));
        closeWindow(open[0].id);
      }
      return;
    }
    if (ev.altKey || ev.ctrlKey || ev.metaKey) return;
    switch (ev.code) {
      case "KeyW":
        openWarenverteilung();
        break;
      case "KeyT":
        openTransport();
        break;
      case "KeyZ":
        openWerkzeuge();
        break;
      case "KeyM":
        openMilitaer();
        break;
      case "KeyG":
        openStatistik();
        break;
      case "KeyN":
        openMinimap();
        break;
      case "KeyP":
        openPostkasten();
        break;
      default:
        break;
    }
  });

  window.addEventListener("s2-ui-refresh", () => {
    for (const win of windows.values()) {
      win.refresh?.();
    }
  });

  startMagnifierLoop();
  attachUiTestHelpers();
}

// Re-exported for tests / external inspection.
export function uiOpenBuildingInspector(id: number) {
  openBuildingInspector(id);
}

export interface UiTestHelpers {
  openTile: (x: number, y: number) => void;
  openInspector: (id: number) => void;
  openWindow: (key: string) => void;
  messages: () => PostboxMessage[];
}

export function attachUiTestHelpers() {
  const helpers: UiTestHelpers = {
    openTile: openTileWindow,
    openInspector: openBuildingInspector,
    openWindow: (key: string) => {
      const map: Record<string, () => void> = {
        warenverteilung: openWarenverteilung,
        transport: openTransport,
        werkzeuge: openWerkzeuge,
        militaer: openMilitaer,
        statistik: openStatistik,
        minimap: openMinimap,
        postkasten: openPostkasten,
      };
      map[key]?.();
    },
    messages: () => dbg().postboxMessages(),
  };
  (window as unknown as { __S2_UI__?: UiTestHelpers }).__S2_UI__ = helpers;
}
