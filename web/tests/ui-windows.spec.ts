import { expect, test } from "@playwright/test";

test.describe("Issue #72: Classic Draggable/Pinnable Windows, Tile Actions, Inspector, Stats, Minimap & Postbox", () => {
  test("window system, tile dialog + double-click, inspector, management windows, graphs, minimap filters & live magnifier", async ({
    page,
  }) => {
    const consoleErrors: string[] = [];
    page.on("console", (msg) => {
      if (msg.type() === "error") consoleErrors.push(msg.text());
    });
    await page.goto("/");
    await page.waitForFunction(() => Boolean(window.__S2_DEBUG__?.ready), undefined, {
      timeout: 20_000,
    });
    await page.evaluate(() => {
      const api = window.__S2_DEBUG__!;
      api.startMilitaryDemo();
      api.stepTicks(300);
      api.stepTicks(300);
      api.startOutdoorDemo();
      api.stepTicks(700);
    });

    // ---- Window system: open, drag, pin, z-order, right-click close ----
    await page.getByTestId("btn-warenverteilung").click();
    const wareWin = page.getByTestId("win-warenverteilung");
    await expect(wareWin).toBeVisible();
    await expect(wareWin).toContainText("Warenverteilung");
    await expect(page.getByTestId("dist-row-Bretter")).toBeVisible();
    const boxBefore = (await wareWin.boundingBox())!;
    const titleBox = (await page.getByTestId("win-title-warenverteilung").boundingBox())!;
    await page.mouse.move(titleBox.x + 30, titleBox.y + 8);
    await page.mouse.down();
    await page.mouse.move(titleBox.x + 110, titleBox.y + 58, { steps: 4 });
    await page.mouse.up();
    const boxAfter = (await wareWin.boundingBox())!;
    expect(Math.abs(boxAfter.x - boxBefore.x - 80)).toBeLessThan(8);
    expect(Math.abs(boxAfter.y - boxBefore.y - 50)).toBeLessThan(8);

    // Pin prevents automatic/right-click close; z-order focus updates.
    const pinBtn = page.getByTestId("win-pin-warenverteilung");
    await pinBtn.click();
    await expect(pinBtn).toHaveAttribute("aria-pressed", "true");
    await wareWin.click({ button: "right" });
    await expect(wareWin).toBeVisible();
    await page.getByTestId("btn-transport").click();
    const transportWin = page.getByTestId("win-transport");
    await expect(transportWin).toBeVisible();
    const zTransport = await transportWin.evaluate((el) => Number((el as HTMLElement).style.zIndex));
    await wareWin.click({ position: { x: 12, y: 420 } });
    const zWare = await wareWin.evaluate((el) => Number((el as HTMLElement).style.zIndex));
    expect(zWare).toBeGreaterThan(zTransport);
    await pinBtn.click();
    await expect(pinBtn).toHaveAttribute("aria-pressed", "false");
    await wareWin.click({ button: "right" });
    await expect(wareWin).toBeHidden();

    // Transport priorities: reorderable.
    const tpBefore = await page.evaluate(() => window.__S2_DEBUG__!.uiMeta().transport_priority.join(","));
    await page.getByTestId("prio-up-6").click(); // Bretter up
    const tpAfter = await page.evaluate(() => window.__S2_DEBUG__!.uiMeta().transport_priority.join(","));
    expect(tpAfter).not.toBe(tpBefore);
    await transportWin.click({ button: "right" });
    await expect(transportWin).toBeHidden();

    // Toolmaker: 12 tools with order counts & priority bars.
    await page.getByTestId("btn-werkzeuge").click();
    const toolWin = page.getByTestId("win-werkzeuge");
    await expect(toolWin).toBeVisible();
    const rows = toolWin.locator('[data-testid^="tool-row-"]');
    await expect(rows).toHaveCount(12);
    const hammerBefore = Number(await page.getByTestId("tool-count-4").textContent());
    await page.getByTestId("tool-inc-4").click();
    expect(Number(await page.getByTestId("tool-count-4").textContent())).toBe(hammerBefore + 1);
    const prioBefore = await page.evaluate(() => window.__S2_DEBUG__!.uiMeta().tool_priority.join(","));
    await page.getByTestId("tool-up-4").click();
    const prioAfter = await page.evaluate(() => window.__S2_DEBUG__!.uiMeta().tool_priority.join(","));
    expect(prioAfter).not.toBe(prioBefore);
    await toolWin.click({ button: "right" });

    // Military sliders (4 controls).
    await page.getByTestId("btn-militaer").click();
    const milWin = page.getByTestId("win-militaer");
    await expect(milWin).toBeVisible();
    await expect(milWin.locator('input[type="range"]')).toHaveCount(4);
    await page.getByTestId("mil-slider-0").evaluate((el) => {
      const inp = el as HTMLInputElement;
      inp.value = "80";
      inp.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await expect(page.getByTestId("mil-val-0")).toHaveText("80");
    const milSliders = await page.evaluate(() => window.__S2_DEBUG__!.militarySummary().sliders[0]?.defense_ratio);
    expect(milSliders).toBe(80);
    await milWin.click({ button: "right" });

    // Keyboard shortcut opens window, Escape closes unpinned window.
    await page.keyboard.press("KeyM");
    await expect(page.getByTestId("win-militaer")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByTestId("win-militaer")).toBeHidden();

    // ---- Tile action window + double-click centering ----
    const flagsBefore = await page.evaluate(() => window.__S2_DEBUG__!.flagCount());
    const camBefore = await page.evaluate(() => window.__S2_DEBUG__!.cameraState());
    await page.locator("#game-canvas").click({ position: { x: 640, y: 360 } });
    const tileWin = page.locator('.s2-window[data-window-id^="tile-"]').first();
    await expect(tileWin).toBeVisible();
    await expect(page.getByTestId("tile-coords")).toContainText("Knoten");
    await expect(page.getByTestId("tile-site")).toContainText("Bauplatz");
    await page.getByTestId("tile-place-flag").click();
    const flagsAfter = await page.evaluate(() => window.__S2_DEBUG__!.flagCount());
    expect(flagsAfter).toBeGreaterThanOrEqual(flagsBefore);
    await tileWin.click({ button: "right" });
    await expect(tileWin).toBeHidden();
    await page.locator("#game-canvas").dblclick({ position: { x: 520, y: 300 } });
    const camAfter = await page.evaluate(() => window.__S2_DEBUG__!.cameraState());
    expect(camAfter.centerX !== camBefore.centerX || camAfter.centerY !== camBefore.centerY).toBe(true);

    // ---- Stats + graphs + building inspector ----
    await page.getByTestId("btn-statistik").click();
    const statWin = page.getByTestId("win-statistik");
    await expect(statWin).toBeVisible();
    for (const g of ["graph-land", "graph-buildings", "graph-population", "graph-wares", "graph-military", "graph-gold"]) {
      await expect(page.getByTestId(g)).toBeVisible();
    }
    const historyLen = await page.evaluate(() => window.__S2_DEBUG__!.uiHistory().length);
    expect(historyLen).toBeGreaterThanOrEqual(2);
    const graphPixels = await page.evaluate(() => {
      const c = document.querySelector('[data-testid="graph-buildings"]') as HTMLCanvasElement;
      const ctx = c.getContext("2d")!;
      const d = ctx.getImageData(0, 0, c.width, c.height).data;
      const colors = new Set<number>();
      for (let i = 0; i < d.length; i += 4) colors.add((d[i] << 16) | (d[i + 1] << 8) | d[i + 2]);
      return colors.size;
    });
    expect(graphPixels).toBeGreaterThan(2);

    // Open building inspector from stats building list.
    const firstBuildingBtn = statWin.locator('button[data-testid^="stat-building-"]').first();
    const firstBuildingId = Number(await firstBuildingBtn.getAttribute("data-bid"));
    await firstBuildingBtn.click();
    const inspector = page.getByTestId("win-inspector");
    await expect(inspector).toBeVisible();
    await expect(page.getByTestId("inspector-productivity")).toContainText("%");
    await expect(page.getByTestId("inspector-worker")).toBeVisible();
    // Production stop toggle.
    await page.getByTestId("inspector-toggle-pause").click();
    await expect(page.getByTestId("inspector-status")).toHaveText("Angehalten");
    await page.getByTestId("inspector-toggle-pause").click();
    // Gold supply toggle.
    const goldBtn = page.getByTestId("inspector-toggle-gold");
    const goldTextBefore = await goldBtn.textContent();
    await goldBtn.click();
    expect(await goldBtn.textContent()).not.toBe(goldTextBefore);
    // Demolish confirm dialog (cancel).
    await page.getByTestId("inspector-demolish").click();
    await expect(page.getByTestId("win-demolish-confirm")).toBeVisible();
    await page.getByTestId("cancel-demolish").click();
    await expect(page.getByTestId("win-demolish-confirm")).toBeHidden();
    // Warehouse locks & releases (HQ has storage).
    await expect(page.getByTestId("inspector-ware-locks")).toBeVisible();
    await page.getByTestId("ware-lock-1").click();
    await expect(page.getByTestId("ware-lock-1")).toHaveText("Gesperrt");
    await page.getByTestId("ware-release-1").click();
    await expect(page.getByTestId("ware-release-1")).toHaveText("Lagert aus");
    const locked = await page.evaluate(
      (id) => window.__S2_DEBUG__!.buildingInspector(id).locked_wares,
      firstBuildingId
    );
    expect(locked).toContain("Bretter");
    await inspector.click({ button: "right" });

    // ---- Minimap: layer filters & camera frame dragging ----
    await page.getByTestId("btn-minimap").click();
    const mmWin = page.getByTestId("win-minimap");
    await expect(mmWin).toBeVisible();
    await expect(page.getByTestId("minimap-canvas")).toBeVisible();
    const mmBefore = await page.evaluate(() => {
      const c = document.querySelector('[data-testid="minimap-canvas"]') as HTMLCanvasElement;
      return c.toDataURL();
    });
    await page.getByTestId("mm-layer-terrain").uncheck();
    const mmNoTerrain = await page.evaluate(() => {
      const c = document.querySelector('[data-testid="minimap-canvas"]') as HTMLCanvasElement;
      return c.toDataURL();
    });
    expect(mmNoTerrain).not.toBe(mmBefore);
    await page.getByTestId("mm-layer-terrain").check();
    const camBeforeMm = await page.evaluate(() => window.__S2_DEBUG__!.cameraState());
    const mmBox = (await page.getByTestId("minimap-canvas").boundingBox())!;
    await page.mouse.move(mmBox.x + mmBox.width * 0.75, mmBox.y + mmBox.height * 0.5);
    await page.mouse.down();
    await page.mouse.move(mmBox.x + mmBox.width * 0.8, mmBox.y + mmBox.height * 0.55, { steps: 3 });
    await page.mouse.up();
    const camAfterMm = await page.evaluate(() => window.__S2_DEBUG__!.cameraState());
    expect(camAfterMm.centerX !== camBeforeMm.centerX || camAfterMm.centerY !== camBeforeMm.centerY).toBe(true);
    await mmWin.click({ button: "right" });

    // ---- Postbox with messages, "Gehe zu Ort" & rendered live magnifier ----
    await page.getByTestId("btn-postkasten").click();
    const postWin = page.getByTestId("win-postkasten");
    await expect(postWin).toBeVisible();
    const messages = await page.evaluate(() => window.__S2_DEBUG__!.postboxMessages());
    expect(messages.length).toBeGreaterThanOrEqual(1);
    const gotoBtn = postWin.locator('[data-testid^="postbox-goto-"]').first();
    await expect(gotoBtn).toBeVisible();
    const camBeforeGo = await page.evaluate(() => window.__S2_DEBUG__!.cameraState());
    await gotoBtn.click();
    const camAfterGo = await page.evaluate(() => window.__S2_DEBUG__!.cameraState());
    expect(camAfterGo.centerX !== camBeforeGo.centerX || camAfterGo.centerY !== camBeforeGo.centerY).toBe(true);
    const sampleLupe = () =>
      page.evaluate(() => {
        const c = document.querySelector('[data-testid="lupe-canvas"]') as HTMLCanvasElement;
        const ctx = c.getContext("2d")!;
        const d = ctx.getImageData(0, 0, c.width, c.height).data;
        let nonBlank = 0;
        const colors = new Set<number>();
        for (let i = 0; i < d.length; i += 4) {
          if (d[i] + d[i + 1] + d[i + 2] > 25) nonBlank++;
          colors.add((d[i] >> 3 << 10) | (d[i + 1] >> 3 << 5) | (d[i + 2] >> 3));
        }
        return { nonBlank, colors: colors.size };
      });
    await expect.poll(async () => (await sampleLupe()).nonBlank, { timeout: 5000 }).toBeGreaterThan(500);
    const lupeStats = await sampleLupe();
    expect(lupeStats.colors).toBeGreaterThan(6);

    expect(consoleErrors).toEqual([]);
  });

  test("harbor building inspector exposes expedition controls and starts an expedition", async ({ page }) => {
    await page.goto("/");
    await page.waitForFunction(() => Boolean(window.__S2_DEBUG__?.ready), undefined, {
      timeout: 20_000,
    });
    const harborId = await page.evaluate(() => {
      const api = window.__S2_DEBUG__!;
      api.startMaritimeDemo();
      const m = api.maritimeSummary();
      return m.harbors[0].building_id;
    });
    await page.evaluate((id) => {
      const ui = (window as unknown as { __S2_UI__: { openInspector: (id: number) => void } }).__S2_UI__;
      ui.openInspector(id);
    }, harborId);
    await expect(page.getByTestId("win-inspector")).toBeVisible();
    await expect(page.getByTestId("inspector-harbor")).toBeVisible();
    await expect(page.getByTestId("inspector-expedition-state")).toHaveText("Keine Expedition");
    await page.getByTestId("inspector-exp-start").click();
    await page.evaluate(() => window.__S2_DEBUG__!.stepTicks(40));
    const state = await page.getByTestId("inspector-expedition-state").textContent();
    expect(state).not.toBe("Keine Expedition");
    await expect(page.getByTestId("inspector-exp-return")).toBeVisible();
    await expect(page.getByTestId("inspector-exp-abort")).toBeVisible();
  });
});
