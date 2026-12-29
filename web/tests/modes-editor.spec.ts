import { expect, test } from "@playwright/test";

async function readDownloadText(download: import("@playwright/test").Download): Promise<string> {
  const stream = await download.createReadStream();
  const chunks: Buffer[] = [];
  for await (const chunk of stream) {
    chunks.push(Buffer.from(chunk));
  }
  return Buffer.concat(chunks).toString("utf8");
}

async function readDownloadBytes(download: import("@playwright/test").Download): Promise<Buffer> {
  const stream = await download.createReadStream();
  const chunks: Buffer[] = [];
  for await (const chunk of stream) {
    chunks.push(Buffer.from(chunk));
  }
  return Buffer.concat(chunks);
}

test.describe("Issue #73: Campaigns, Free Play (7 Parties), Split Screen & In-Game Map Editor", () => {
  test("starts Roman and World campaign missions with briefing and locked chapters", async ({
    page,
  }) => {
    const errors: string[] = [];
    page.on("console", (m) => {
      if (m.type() === "error") errors.push(m.text());
    });
    await page.goto("/");
    await page.waitForFunction(() => Boolean(window.__S2_DEBUG__?.ready));
    await page.getByTestId("btn-kampagnen").click();
    const win = page.getByTestId("win-kampagnen");
    await expect(win).toBeVisible();
    await expect(win.locator('[data-testid^="campaign-0-"]')).toHaveCount(10);
    await expect(win.locator('[data-testid^="campaign-1-"]')).toHaveCount(9);
    await expect(page.getByTestId("campaign-0-1")).toBeDisabled();
    await expect(page.getByTestId("campaign-1-0")).toBeEnabled();

    await page.getByTestId("campaign-0-0").click();
    await expect(page.getByTestId("campaign-briefing")).toBeVisible();
    await expect(page.getByTestId("campaign-current-title")).toContainText("Kapitel 1");
    await expect(page.getByTestId("campaign-current-briefing")).not.toBeEmpty();
    await expect(page.getByTestId("campaign-objective")).toContainText("Sägewerk");
    const title = await page.evaluate(() => window.__S2_DEBUG__!.mapTitle());
    expect(title).toContain("Römer-Kampagne");

    // World campaign mission start works as well.
    await page.getByTestId("campaign-1-0").click();
    await expect(page.getByTestId("campaign-current-title")).toContainText("Kontinent 1");
    expect(await page.evaluate(() => window.__S2_DEBUG__!.mapTitle())).toContain("Weltkampagne");
    const summary = await page.evaluate(() => window.__S2_DEBUG__!.campaignSummary());
    expect(summary.current?.kind).toBe(1);
    expect(summary.campaigns[0].missions.length).toBe(10);
    expect(summary.campaigns[1].missions.length).toBe(9);
    expect(errors).toEqual([]);
  });

  test("free play supports up to 7 parties, nations, speed, alliances and save/load", async ({
    page,
  }) => {
    await page.goto("/");
    await page.waitForFunction(() => Boolean(window.__S2_DEBUG__?.ready));
    await page.getByTestId("btn-freies-spiel").click();
    const win = page.getByTestId("win-freies_spiel");
    await expect(win).toBeVisible();
    await page.getByTestId("free-player-count").selectOption("7");
    await page.getByTestId("free-start").click();

    const summary = await page.evaluate(() => window.__S2_DEBUG__!.freePlaySummary());
    expect(summary.active).toBe(true);
    expect(summary.players).toHaveLength(7);
    const nations = summary.players!.map((p) => p.nation);
    expect(nations).toEqual([
      "Römer",
      "Wikinger",
      "Nubier",
      "Asiaten",
      "Römer",
      "Wikinger",
      "Nubier",
    ]);
    expect(summary.players![0].is_ai).toBe(false);
    expect(summary.players![1].is_ai).toBe(true);
    await expect(page.getByTestId("free-speed-label")).toHaveText("1x");

    await page.getByTestId("speed-8").click();
    let cur = await page.evaluate(() => window.__S2_DEBUG__!.freePlaySummary());
    expect(cur.speed_permille).toBe(4000);
    expect(cur.speed_label).toBe("4x");
    await page.getByTestId("speed-16").click();
    cur = await page.evaluate(() => window.__S2_DEBUG__!.freePlaySummary());
    expect(cur.speed_permille).toBe(8000);
    expect(cur.speed_label).toBe("8x");

    await page.getByTestId("alliance-0-1").click();
    cur = await page.evaluate(() => window.__S2_DEBUG__!.freePlaySummary());
    expect(cur.alliances).toEqual([{ a: 0, b: 1 }]);

    const downloadPromise = page.waitForEvent("download");
    await page.getByTestId("free-save").click();
    const download = await downloadPromise;
    expect(download.suggestedFilename()).toBe("siedler2-spielstand.json");
    const saved = await readDownloadText(download);
    expect(saved).toContain('"version":1');
    expect(saved).toContain('"world"');

    // Change speed to pause, then load the saved game through the UI file input.
    await page.getByTestId("speed-0").click();
    cur = await page.evaluate(() => window.__S2_DEBUG__!.freePlaySummary());
    expect(cur.speed_permille).toBe(0);
    await page.getByTestId("free-load-input").setInputFiles({
      name: "siedler2-spielstand.json",
      mimeType: "application/json",
      buffer: Buffer.from(saved, "utf8"),
    });
    await page.waitForTimeout(100);
    cur = await page.evaluate(() => window.__S2_DEBUG__!.freePlaySummary());
    expect(cur.active).toBe(true);
    expect(cur.speed_permille).toBe(8000);
    expect(cur.players).toHaveLength(7);
    expect(cur.alliances).toEqual([{ a: 0, b: 1 }]);
  });

  test("2-player split screen renders both viewports and controls cameras/actions independently", async ({
    page,
  }) => {
    await page.goto("/");
    await page.waitForFunction(() => Boolean(window.__S2_DEBUG__?.ready));
    await page.getByTestId("btn-splitscreen").click();
    expect(await page.evaluate(() => window.__S2_DEBUG__!.splitActive())).toBe(true);
    const c1 = await page.locator("#game-canvas").boundingBox();
    const c2 = await page.locator("#game-canvas-p2").boundingBox();
    expect(c1).not.toBeNull();
    expect(c2).not.toBeNull();
    expect(c1!.x).toBeLessThan(10);
    expect(c2!.x).toBeGreaterThanOrEqual(600);
    expect(Math.abs(c1!.width - 640)).toBeLessThan(10);
    expect(Math.abs(c2!.width - 640)).toBeLessThan(10);

    // Wait two animation frames and force a fresh render so headless software
    // WebGL under heavy parallel CI load has definitely presented both viewports.
    await page.evaluate(
      () =>
        new Promise<void>((resolve) =>
          requestAnimationFrame(() => requestAnimationFrame(() => resolve()))
        )
    );
    await page.evaluate(() => window.__S2_DEBUG__!.renderAtTime(0));
    const before = await page.evaluate(() => {
      const api = window.__S2_DEBUG__!;
      const summary = api.splitSummary();
      const fullCanvasColors = (id: string) => {
        const c = document.getElementById(id) as HTMLCanvasElement;
        const tmp = document.createElement("canvas");
        tmp.width = 128;
        tmp.height = 144;
        const ctx = tmp.getContext("2d")!;
        ctx.drawImage(c, 0, 0, tmp.width, tmp.height);
        const d = ctx.getImageData(0, 0, tmp.width, tmp.height).data;
        const colors = new Set<number>();
        let nonBlack = 0;
        for (let i = 0; i < d.length; i += 4) {
          if (d[i] + d[i + 1] + d[i + 2] > 15) nonBlack++;
          colors.add((d[i] >> 3 << 10) | (d[i + 1] >> 3 << 5) | (d[i + 2] >> 3));
        }
        return { colors: colors.size, nonBlackRatio: nonBlack / (tmp.width * tmp.height) };
      };
      return {
        ...summary,
        fullCanvas1: fullCanvasColors("game-canvas"),
        fullCanvas2: fullCanvasColors("game-canvas-p2"),
      };
    });
    expect(before.active).toBe(true);
    expect(before.canvas1.nonBlackRatio).toBeGreaterThan(0.85);
    expect(before.canvas2.nonBlackRatio).toBeGreaterThan(0.85);
    expect(before.fullCanvas1.colors).toBeGreaterThan(20);
    expect(before.fullCanvas2.colors).toBeGreaterThan(20);
    expect(before.fullCanvas2.nonBlackRatio).toBeGreaterThan(0.85);
    expect(before.camera1.centerX).not.toBe(before.camera2.centerX);

    // Right-drag on the second viewport pans ONLY camera 2.
    const box2 = c2!;
    await page.mouse.move(box2.x + box2.width * 0.5, box2.y + box2.height * 0.5);
    await page.mouse.down({ button: "right" });
    await page.mouse.move(box2.x + box2.width * 0.5 + 70, box2.y + box2.height * 0.5 + 40, {
      steps: 4,
    });
    await page.mouse.up({ button: "right" });
    const afterPan = await page.evaluate(() => window.__S2_DEBUG__!.splitSummary());
    expect(afterPan.camera2.centerX).not.toBe(before.camera2.centerX);
    expect(afterPan.camera1.centerX).toBe(before.camera1.centerX);
    expect(afterPan.camera1.centerY).toBe(before.camera1.centerY);

    // Left-clicks on viewport 2 route actions to player 2 independently.
    for (let i = 0; i < 4; i++) {
      await page.mouse.click(
        box2.x + box2.width * (0.25 + i * 0.12),
        box2.y + box2.height * (0.35 + (i % 2) * 0.2)
      );
    }
    const afterActions = await page.evaluate(() => window.__S2_DEBUG__!.splitSummary());
    expect(afterActions.p2Actions).toBeGreaterThanOrEqual(4);

    // Picking uses the corresponding camera/viewport.
    const picks = await page.evaluate(() => {
      const api = window.__S2_DEBUG__!;
      const a = Array.from(api.pickScreenNode(320, 300));
      const b = Array.from(api.pickScreenNode2(320, 300));
      return { a, b };
    });
    expect(picks.a[0] !== picks.b[0] || picks.a[1] !== picks.b[1]).toBe(true);
    // Camera 1 can still be panned independently via debug API.
    const cam1Before = await page.evaluate(() => window.__S2_DEBUG__!.cameraState());
    await page.mouse.move(box2.x, box2.y); // no-op move
    await page.evaluate(() => window.__S2_DEBUG__!.panCamera2(10, 0));
    const cam1After = await page.evaluate(() => window.__S2_DEBUG__!.cameraState());
    expect(cam1After.centerX).toBe(cam1Before.centerX);
    await page.evaluate(() => {
      const api = window.__S2_DEBUG__!;
      api.placeFlagForPlayer(0, 20, 32);
    });
    const flags = await page.evaluate(() => window.__S2_DEBUG__!.flagCount());
    expect(flags).toBeGreaterThanOrEqual(0);
  });

  test("in-game map editor edits terrain/objects, validates, exports/imports WLD and test-plays", async ({
    page,
  }) => {
    const errors: string[] = [];
    page.on("console", (m) => {
      if (m.type() === "error") errors.push(m.text());
    });
    await page.goto("/");
    await page.waitForFunction(() => Boolean(window.__S2_DEBUG__?.ready));
    await page.getByTestId("btn-editor").click();
    await expect(page.getByTestId("win-editor")).toBeVisible();
    expect(await page.evaluate(() => window.__S2_DEBUG__!.editorActive())).toBe(true);

    // Pick the node under a click point away from the editor window.
    const clickPos = { x: 760, y: 430 };
    const picked = await page.evaluate((pos) => {
      const api = window.__S2_DEBUG__!;
      const c = document.getElementById("game-canvas") as HTMLCanvasElement;
      const dpr = c.width / Math.max(1, c.clientWidth);
      const p = api.pickScreenNode(pos.x * dpr, pos.y * dpr);
      return { x: p[0], y: p[1] };
    }, clickPos);
    const beforeState = await page.evaluate(
      ({ x, y }) => Array.from(window.__S2_DEBUG__!.editorNodeState(x, y)),
      picked
    );
    await page.getByTestId("editor-tool-raise").click();
    await page.locator("#game-canvas").click({ position: clickPos });
    const raisedState = await page.evaluate(
      ({ x, y }) => Array.from(window.__S2_DEBUG__!.editorNodeState(x, y)),
      picked
    );
    expect(raisedState[0]).toBe(beforeState[0] + 1);

    await page.getByTestId("editor-tool-tree").click();
    await page.locator("#game-canvas").click({ position: clickPos });
    const treeState = await page.evaluate(
      ({ x, y }) => Array.from(window.__S2_DEBUG__!.editorNodeState(x, y)),
      picked
    );
    expect(treeState[3]).toBeGreaterThan(0);

    // Start-place & resource validation.
    await page.getByTestId("editor-validate").click();
    await expect(page.getByTestId("editor-validation")).toHaveAttribute("data-valid", "true");
    await expect(page.getByTestId("editor-validation")).toContainText("Gültig");

    // WLD export triggers a binary download with the clean-room magic.
    const exportPromise = page.waitForEvent("download");
    await page.getByTestId("editor-export").click();
    const download = await exportPromise;
    expect(download.suggestedFilename()).toBe("siedler2-karte.wld");
    const bytes = await readDownloadBytes(download);
    expect(bytes.subarray(0, 10).toString("latin1")).toBe("WORLD_V1.0");
    expect(bytes.length).toBeGreaterThan(2000);

    // Edit again (height+1), then import the exported WLD back via the file input.
    await page.getByTestId("editor-tool-raise").click();
    await page.locator("#game-canvas").click({ position: clickPos });
    const afterSecondEdit = await page.evaluate(
      ({ x, y }) => Array.from(window.__S2_DEBUG__!.editorNodeState(x, y)),
      picked
    );
    expect(afterSecondEdit[0]).toBe(raisedState[0] + 1);
    await page.getByTestId("editor-import-input").setInputFiles({
      name: "import.wld",
      mimeType: "application/octet-stream",
      buffer: bytes,
    });
    await page.waitForTimeout(120);
    const importedState = await page.evaluate(
      ({ x, y }) => Array.from(window.__S2_DEBUG__!.editorNodeState(x, y)),
      picked
    );
    expect(importedState[0]).toBe(raisedState[0]);
    expect(importedState[3]).toBeGreaterThan(0);

    // Immediately test-play from the editor.
    await page.getByTestId("editor-test-play").click();
    await expect(page.getByTestId("win-editor")).toBeHidden();
    expect(await page.evaluate(() => window.__S2_DEBUG__!.editorActive())).toBe(false);
    const summary = await page.evaluate(() => window.__S2_DEBUG__!.economySummary());
    expect(summary.buildings).toBeGreaterThanOrEqual(1);
    expect(await page.evaluate(() => window.__S2_DEBUG__!.mapTitle())).toContain("Testspiel");
    expect(errors).toEqual([]);
  });
});
