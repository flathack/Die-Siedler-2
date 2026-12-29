import { expect, test } from "@playwright/test";

// Exakter nativer 64-Bit-Referenzhash (x86_64) aus `cargo test -p s2-wasm` fuer Seed 0x51ED1337, 10.000 Schritte (Issue #4)
const NATIVE_HASH_10000 = "087749732edefd91";

test.describe("Die Siedler II · Browser-Abnahme (Chromium & Firefox)", () => {
  test("Issue #4 & #26: WASM-Determinismus (10.000 Schritte) == Nativ & HD-Asset-Audit 100%", async ({ page }) => {
    await page.goto("/");
    await expect(page.locator("#wasm-status")).toContainText("Rust/WASM bereit");

    const wasmHash = await page.evaluate(() => window.__S2_APP__.runDeterminismCheck(0x51ed1337, 10000));
    expect(wasmHash).toBe(NATIVE_HASH_10000);

    const audit = await page.evaluate(() => window.__S2_APP__.hdAssetAudit());
    expect(audit.complete_and_release_ready).toBe(true);
    expect(audit.missing_entries).toHaveLength(0);
    expect(audit.placeholder_entries).toHaveLength(0);
  });

  test("Issue #5: Lokaler Datei-Import sendet 0 Daten ins Netz, erkennt Duplikate & blockiert Demo nicht", async ({ page }) => {
    const outboundUrls = [];
    page.on("request", (req) => {
      outboundUrls.push(req.url());
    });

    await page.goto("/");
    await expect(page.locator("#wasm-status")).toContainText("Rust/WASM bereit");

    // Synthetische lokale Dateien ueber Mehrfachauswahl einlesen (gemischte Gross-/Kleinschreibung + Duplikat)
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

    // Pruefen, dass kein Dateiname oder Inhalt das Geraet verlassen hat
    for (const url of outboundUrls) {
      expect(url.toLowerCase()).not.toContain("secret_map");
      expect(url).toMatch(/^http:\/\/127\.0\.0\.1:4173/);
    }

    // Lokalen Cache wieder entfernen
    await page.click("#btn-clear-local");
    await expect(page.locator("#import-status")).toContainText("vollstaendig aus dem Zwischenspeicher entfernt");
    expect(await page.evaluate(() => window.__S2_APP__.getImportedCount())).toBe(0);

    // Demo startet trotzdem problemlos
    await page.click("#btn-start-demo");
    await expect(page.locator("#game-screen")).toHaveClass(/active/);
  });

  test("Issues #9, #14, #15, #16: Demo-Start, Bau, unterbrochene Lieferung, UI-Skalierung, Speichern & Neuladen", async ({ page }) => {
    await page.goto("/");
    await expect(page.locator("#wasm-status")).toContainText("Rust/WASM bereit");
    await page.click("#btn-start-demo");
    await expect(page.locator("#game-screen")).toHaveClass(/active/);

    // Backend-Wechsel veraendert den Spielzustand nicht (#9)
    const hashBeforeBackend = await page.evaluate(() => window.__S2_APP__.getGame().state_hash_hex());
    await page.selectOption("#sel-backend", "webgl2");
    await page.selectOption("#sel-backend", "canvas2d_hd");
    // Pause einschalten, damit kein Tick dazwischenfunkt, und pruefen
    await page.click("#btn-pause");
    const hashPaused1 = await page.evaluate(() => window.__S2_APP__.getGame().state_hash_hex());
    await page.selectOption("#sel-backend", "webgpu");
    await page.selectOption("#sel-backend", "canvas2d_hd");
    const hashPaused2 = await page.evaluate(() => window.__S2_APP__.getGame().state_hash_hex());
    expect(hashPaused1).toBe(hashPaused2);
    expect(hashBeforeBackend).toBeTruthy();

    // Pause/Einzelschritt und UI-Skalierung auch bei geoeffnetem Fenster bedienbar (#15)
    await page.click("#btn-win-inventory");
    await expect(page.locator("#win-inventory")).not.toHaveClass(/hidden/);
    await page.selectOption("#sel-ui-scale", "1.3");
    const tickBefore = await page.evaluate(() => Number(window.__S2_APP__.getGame().tick()));
    await page.click("#btn-step");
    const tickAfter = await page.evaluate(() => Number(window.__S2_APP__.getGame().tick()));
    expect(tickAfter).toBe(tickBefore + 1);

    // Escape schliesst geoeffnete Fenster / bricht Aktion zuverlaessig ab
    await page.keyboard.press("Escape");
    await expect(page.locator("#win-inventory")).toHaveClass(/hidden/);

    // Vertikaler Spieltest im Browser: Holzfaeller + Saegewerk bauen, Weg verbinden, kurz trennen, wieder verbinden (#14)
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

      // Weg zum Saegewerk kurz trennen und wieder anschliessen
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
      };
    });
    expect(verticalOk.balanced).toBe(true);
    expect(verticalOk.woodProduced).toBeGreaterThanOrEqual(1);
    expect(verticalOk.planksProduced).toBeGreaterThanOrEqual(1);

    // Spielstand in IndexedDB sichern, Seite komplett neu laden und exakt wiederherstellen (#16)
    await page.click("#btn-win-saves");
    const savedHash = await page.evaluate(() => window.__S2_APP__.getGame().state_hash_hex());
    const savedTick = await page.evaluate(() => Number(window.__S2_APP__.getGame().tick()));
    await page.click("#btn-save-idb");
    await expect(page.locator("#save-status")).toContainText("gesichert");

    await page.reload();
    await expect(page.locator("#wasm-status")).toContainText("Rust/WASM bereit");
    await page.click("#btn-start-demo");
    await page.click("#btn-pause");
    await page.click("#btn-win-saves");
    await page.click("#btn-load-idb");
    await expect(page.locator("#save-status")).toContainText(`Tick ${savedTick}`);
    const loadedHash = await page.evaluate(() => window.__S2_APP__.getGame().state_hash_hex());
    expect(loadedHash).toBe(savedHash);
  });

  test("Issues #23, #24, #25, #27: Kampagne, 2-Spieler-Splitscreen & Karteneditor mit Testspiel", async ({ page }) => {
    await page.setViewportSize({ width: 1920, height: 1080 });
    await page.goto("/");
    await expect(page.locator("#wasm-status")).toContainText("Rust/WASM bereit");

    // 1. Testkampagne starten (#23)
    await page.click("#btn-start-campaign");
    await expect(page.locator("#hud-map-title")).toContainText("Kapitel 1");
    await page.click("#btn-back-menu");

    // 2. Splitscreen 2 Spieler starten (#24)
    await page.click("#btn-start-splitscreen");
    await expect(page.locator("#pane-1")).not.toHaveClass(/hidden/);
    await page.click("#btn-back-menu");

    // 3. Karteneditor: Startplatz setzen, pruefen, Testspiel starten (#25)
    await page.click("#btn-open-editor");
    await expect(page.locator("#editor-screen")).toHaveClass(/active/);
    await page.selectOption("#ed-brush", "start0");
    await page.locator("#editor-canvas").click({ position: { x: 240, y: 200 } });
    await page.click("#btn-ed-validate");
    await expect(page.locator("#ed-report")).toContainText("Karte gueltig!");
    await page.click("#btn-ed-testplay");
    await expect(page.locator("#game-screen")).toHaveClass(/active/);
    await expect(page.locator("#hud-map-title")).toContainText("Eigene Karte");
  });
});
