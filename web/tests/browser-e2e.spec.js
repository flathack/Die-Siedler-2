import { expect, test } from "@playwright/test";

// Exakter nativer 64-Bit-Referenzhash (x86_64) aus `cargo test -p s2-wasm` fuer Seed 0x51ED1337, 10.000 Schritte (Issues #4 & #31)
const NATIVE_HASH_10000 = "243e0b9045d10abc";

test.describe("Die Siedler II · 100%-Abnahme (Chromium & Firefox)", () => {
  test("Issues #4, #26, #31: WASM-Determinismus (10.000 Schritte) == Nativ & HD-Asset-Audit 100%", async ({ page }) => {
    await page.goto("/");
    await expect(page.locator("#wasm-status")).toContainText("Rust/WASM bereit");

    const wasmHash = await page.evaluate(() => window.__S2_APP__.runDeterminismCheck(0x51ed1337, 10000));
    expect(wasmHash).toBe(NATIVE_HASH_10000);

    const audit = await page.evaluate(() => window.__S2_APP__.hdAssetAudit());
    expect(audit.complete_and_release_ready).toBe(true);
    expect(audit.missing_entries).toHaveLength(0);
    expect(audit.placeholder_entries).toHaveLength(0);
  });

  test("Issues #5 & #29: Lokaler Datei-Import sendet 0 Daten ins Netz, erkennt Duplikate & blockiert Demo nicht", async ({ page }) => {
    const outboundUrls = [];
    page.on("request", (req) => {
      outboundUrls.push(req.url());
    });

    await page.goto("/");
    await expect(page.locator("#wasm-status")).toContainText("Rust/WASM bereit");

    const fileInput = page.locator("#input-files");
    await fileInput.setInputFiles([
      {
        name: "TEST_LOCAL_SECRET_MAP.WLD",
        mimeType: "application/octet-stream",
        buffer: Buffer.from("WORLD_V1.0SyntheticTestPayload"),
      },
      {
        name: "test_local_secret_map.wld",
        mimeType: "application/octet-stream",
        buffer: Buffer.from("WORLD_V1.0SyntheticTestPayload"),
      },
    ]);

    await expect(page.locator("#import-status")).toContainText("0 Bytes ins Netz gesendet");
    await expect(page.locator("#import-status")).toContainText("doppelte Dateinamen");
    await expect(page.locator("#import-status")).toContainText("blockiert die eingebaute Demo nicht");

    for (const url of outboundUrls) {
      expect(url.toLowerCase()).not.toContain("secret_map");
      expect(url).toMatch(/^http:\/\/127\.0\.0\.1:4173/);
    }

    await page.click("#btn-clear-local");
    await expect(page.locator("#import-status")).toContainText("vollstaendig aus dem Zwischenspeicher entfernt");
    expect(await page.evaluate(() => window.__S2_APP__.getImportedCount())).toBe(0);

    await page.click("#btn-start-demo");
    await expect(page.locator("#game-screen")).toHaveClass(/active/);
  });

  test("Issues #32–#42: GPU-Dreiecks-Terrain, On-Tile-Aktionsmenue, Verwaltung, Statistik & Save/Load", async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.goto("/");
    await expect(page.locator("#wasm-status")).toContainText("Rust/WASM bereit");
    await page.click("#btn-start-demo");
    await expect(page.locator("#game-screen")).toHaveClass(/active/);

    // Pruefen, dass echtes Dreiecks-Terrain gerendert wird (#32 & #33)
    const meshTriangles = await page.evaluate(() => {
      const m = window.__S2_APP__.getGame().terrain_mesh_f32(0, 0);
      return Math.floor(m.length / 27);
    });
    expect(meshTriangles).toBeGreaterThan(200);
    await expect(page.locator("#perf-overlay")).toContainText("Dreiecke:");

    // Backend-Wechsel veraendert den Spielzustand niemals
    await page.click("#btn-pause");
    const hashPaused1 = await page.evaluate(() => window.__S2_APP__.getGame().state_hash_hex());
    await page.selectOption("#sel-backend", "webgpu");
    await page.selectOption("#sel-backend", "canvas2d_hd");
    await page.selectOption("#sel-backend", "webgl2");
    const hashPaused2 = await page.evaluate(() => window.__S2_APP__.getGame().state_hash_hex());
    expect(hashPaused1).toBe(hashPaused2);

    // Klassisches On-Tile-Aktionsmenue direkt auf dem Spielfeld oeffnen (#40)
    await page.locator("#game-canvas-0").click({ position: { x: 720, y: 450 } });
    await expect(page.locator("#tile-action-popup")).not.toHaveClass(/hidden/);

    // Verwaltung (#41: alle 5 Tabs) & Statistik-Verlaufsdiagramm (#42) pruefen
    await page.click("#btn-win-economy");
    await expect(page.locator("#win-economy")).not.toHaveClass(/hidden/);
    await page.click('.eco-tab[data-tab="military"]');
    await expect(page.locator("#economy-content")).toContainText("Verteidiger-Bereitschaft");
    await page.click('.eco-tab[data-tab="tools"]');
    await expect(page.locator("#economy-content")).toContainText("Spitzhacke");

    await page.click("#btn-win-stats");
    await expect(page.locator("#win-stats")).not.toHaveClass(/hidden/);
    await expect(page.locator("#stats-building-jump")).toContainText("Hauptquartier");

    // UI-Skalierung + Einzelschritt + Escape
    await page.selectOption("#sel-ui-scale", "1.3");
    const tickBefore = await page.evaluate(() => Number(window.__S2_APP__.getGame().tick()));
    await page.click("#btn-step");
    const tickAfter = await page.evaluate(() => Number(window.__S2_APP__.getGame().tick()));
    expect(tickAfter).toBe(tickBefore + 1);
    await page.keyboard.press("Escape");
    await expect(page.locator("#win-economy")).toHaveClass(/hidden/);
    await expect(page.locator("#tile-action-popup")).toHaveClass(/hidden/);

    // Vertikaler Spieltest: Baum -> Brett mit Wegunterbrechung & Wiederanschluss (#14, #36)
    const verticalOk = await page.evaluate(() => {
      const g = window.__S2_APP__.getGame();
      const hud0 = JSON.parse(g.hud_snapshot_json(0));
      const hqFlag = hud0.buildings[0].flag_id;
      g.submit_command_json(0, JSON.stringify({ type: "place_building", kind: "woodcutter", at: { x: 8, y: 15 } }));
      g.submit_command_json(0, JSON.stringify({ type: "place_building", kind: "sawmill", at: { x: 14, y: 15 } }));
      g.step_once();

      const hud1 = JSON.parse(g.hud_snapshot_json(0));
      const wc = hud1.buildings.find((b) => b.kind === "woodcutter");
      const sw = hud1.buildings.find((b) => b.kind === "sawmill");
      const wcFlagCoord = hud1.flags.find((f) => f.id === wc.flag_id).coord;
      const swFlagCoord = hud1.flags.find((f) => f.id === sw.flag_id).coord;

      const s1 = JSON.parse(g.find_road_steps_json(0, hqFlag, wcFlagCoord.x, wcFlagCoord.y));
      g.submit_command_json(0, JSON.stringify({ type: "build_road", from_flag: hqFlag, steps: s1 }));
      g.step_once();

      const s2 = JSON.parse(g.find_road_steps_json(0, hqFlag, swFlagCoord.x, swFlagCoord.y));
      g.submit_command_json(0, JSON.stringify({ type: "build_road", from_flag: hqFlag, steps: s2 }));
      g.step_many(10);

      const hudMid = JSON.parse(g.hud_snapshot_json(0));
      const swRoad = hudMid.roads.find((r) => r.flag_a === sw.flag_id || r.flag_b === sw.flag_id);
      g.submit_command_json(0, JSON.stringify({ type: "remove_road", road_id: swRoad.id }));
      g.step_many(20);
      const s2Again = JSON.parse(g.find_road_steps_json(0, hqFlag, swFlagCoord.x, swFlagCoord.y));
      g.submit_command_json(0, JSON.stringify({ type: "build_road", from_flag: hqFlag, steps: s2Again }));
      g.step_many(600);

      const hudEnd = JSON.parse(g.hud_snapshot_json(0));
      const bal = hudEnd.balance;
      const balanced =
        bal.in_warehouses + bal.on_flags + bal.carried + bal.on_ships + bal.in_buildings ===
        bal.initial_stock + bal.produced - bal.consumed;
      return {
        balanced,
        planksProduced: hudEnd.player.produced_totals.plank || 0,
        woodProduced: hudEnd.player.produced_totals.wood || 0,
        historyPoints: hudEnd.player.history.length,
      };
    });
    expect(verticalOk.balanced).toBe(true);
    expect(verticalOk.woodProduced).toBeGreaterThanOrEqual(1);
    expect(verticalOk.planksProduced).toBeGreaterThanOrEqual(1);
    expect(verticalOk.historyPoints).toBeGreaterThanOrEqual(5);

    // Benannter Spielstand in IndexedDB sichern, neu laden & bitgenau wiederherstellen (#16 & #47)
    await page.click("#btn-win-saves");
    await page.fill("#save-slot-name", "abnahme-slot");
    const savedHash = await page.evaluate(() => window.__S2_APP__.getGame().state_hash_hex());
    const savedTick = await page.evaluate(() => Number(window.__S2_APP__.getGame().tick()));
    await page.click("#btn-save-idb");
    await expect(page.locator("#save-status")).toContainText("gesichert");

    await page.reload();
    await expect(page.locator("#wasm-status")).toContainText("Rust/WASM bereit");
    await page.click("#btn-start-demo");
    await page.click("#btn-pause");
    await page.click("#btn-win-saves");
    await page.fill("#save-slot-name", "abnahme-slot");
    await page.click("#btn-load-idb");
    await expect(page.locator("#save-status")).toContainText(`Tick ${savedTick}`);
    const loadedHash = await page.evaluate(() => window.__S2_APP__.getGame().state_hash_hex());
    expect(loadedHash).toBe(savedHash);
  });

  test("Issues #44, #48, #49, #50: Kampagne, Splitscreen, Lockstep-Sync, Editor-.WLD-Export & 256×256-Perf", async ({ page }) => {
    await page.setViewportSize({ width: 1920, height: 1080 });
    await page.goto("/");
    await expect(page.locator("#wasm-status")).toContainText("Rust/WASM bereit");

    // 1. Lockstep-Sync + Desync-Erkennung (#49)
    await page.click("#btn-mp-test");
    await expect(page.locator("#mp-status")).toContainText("Lockstep-Sync OK!");

    // 2. Testkampagne starten (#44)
    await page.click("#btn-start-campaign");
    await expect(page.locator("#hud-map-title")).toContainText("Kapitel 1");
    await page.click("#btn-back-menu");

    // 3. Splitscreen 2 Spieler starten (#49)
    await page.click("#btn-start-splitscreen");
    await expect(page.locator("#pane-1")).not.toHaveClass(/hidden/);
    await page.click("#btn-back-menu");

    // 4. HD-Karteneditor: Startplatz setzen, S2-Rohstoffcheck, .WLD-Binaerexport & Testspiel (#48)
    await page.click("#btn-open-editor");
    await expect(page.locator("#editor-screen")).toHaveClass(/active/);
    await page.selectOption("#ed-brush", "start0");
    await page.locator("#editor-canvas").click({ position: { x: 240, y: 200 } });
    await page.click("#btn-ed-validate");
    await expect(page.locator("#ed-report")).toContainText("Karte gueltig!");
    await expect(page.locator("#ed-report")).toContainText("Rohstoff-Check:");

    const wldLen = await page.evaluate(() => window.__S2_APP__.getEditor().export_wld_bytes().length);
    expect(wldLen).toBeGreaterThan(1000);

    await page.click("#btn-ed-testplay");
    await expect(page.locator("#game-screen")).toHaveClass(/active/);
    await expect(page.locator("#hud-map-title")).toContainText("Eigene Karte");
    await page.click("#btn-back-menu");

    // 5. Grosser 256×256-Kontinent Lasttest & Frame-Zeit-Messung (#50)
    await page.click("#btn-start-large256");
    await expect(page.locator("#game-screen")).toHaveClass(/active/);
    const perf = await page.evaluate(() => {
      const g = window.__S2_APP__.getGame();
      const t0 = performance.now();
      g.step_many(100);
      const simMs = performance.now() - t0;
      const t1 = performance.now();
      const mesh = g.terrain_mesh_f32(0, 0);
      const frame = g.render_frame_json(0, 0, true);
      const renderPrepMs = performance.now() - t1;
      const hud = JSON.parse(g.hud_snapshot_json(0));
      return {
        mapW: hud.map_width,
        mapH: hud.map_height,
        sim100Ms: simMs,
        renderPrepMs,
        triangles: Math.floor(mesh.length / 27),
        frameBytes: frame.length,
      };
    });
    expect(perf.mapW).toBe(256);
    expect(perf.mapH).toBe(256);
    expect(perf.triangles).toBeGreaterThan(300);
    expect(perf.renderPrepMs).toBeLessThan(120);
  });

  test("Issue #52: Stetige Sub-Tile-Interpolation (Fractional Alpha) & echte 6-Richtungs-Updates im Browser", async ({ page }) => {
    await page.goto("/");
    await expect(page.locator("#wasm-status")).toContainText("Rust/WASM bereit");
    await page.click("#btn-start-demo");
    await expect(page.locator("#game-screen")).toHaveClass(/active/);
    await page.click("#btn-pause");

    const subTileResult = await page.evaluate(() => {
      const g = window.__S2_APP__.getGame();
      const hud0 = JSON.parse(g.hud_snapshot_json(0));
      const hqFlag = hud0.buildings[0].flag_id;
      g.submit_command_json(0, JSON.stringify({ type: "place_building", kind: "woodcutter", at: { x: 8, y: 15 } }));
      g.step_once();

      const hud1 = JSON.parse(g.hud_snapshot_json(0));
      const wc = hud1.buildings.find((b) => b.kind === "woodcutter");
      const wcFlagCoord = hud1.flags.find((f) => f.id === wc.flag_id).coord;
      const steps = JSON.parse(g.find_road_steps_json(0, hqFlag, wcFlagCoord.x, wcFlagCoord.y));
      g.submit_command_json(0, JSON.stringify({ type: "build_road", from_flag: hqFlag, steps }));

      let sawSubTileDelta = false;
      const seenFacings = new Set();
      for (let i = 0; i < 60; i++) {
        g.step_once();
        const f0 = JSON.parse(g.render_frame_with_alpha_json(0, 0, false, 0.0));
        const f5 = JSON.parse(g.render_frame_with_alpha_json(0, 0, false, 0.5));
        for (const e0 of f0.entities) {
          if (e0.kind.entity !== "worker") continue;
          seenFacings.add(e0.kind.facing);
          const e5 = f5.entities.find(
            (e) => e.kind.entity === "worker" && e.kind.id === e0.kind.id
          );
          if (e5 && (Math.abs(e5.world_x - e0.world_x) > 0.2 || Math.abs(e5.world_y - e0.world_y) > 0.2)) {
            sawSubTileDelta = true;
          }
        }
      }
      return {
        sawSubTileDelta,
        facings: Array.from(seenFacings),
      };
    });

    expect(subTileResult.sawSubTileDelta).toBe(true);
    expect(subTileResult.facings.length).toBeGreaterThanOrEqual(2);
  });
});
