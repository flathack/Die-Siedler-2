import { expect, test } from "@playwright/test";

test.describe("Issue #65: Outdoor Settlers, Sub-Tile Alpha Interpolation, Scaffolds, Nature, Geologists & Scouts", () => {
  test("runs all outdoor professions, interpolates sub-tick movement smoothly and advances fields/trees/signs/fog", async ({
    page,
  }) => {
    const consoleErrors: string[] = [];
    page.on("console", (msg) => {
      if (msg.type() === "error") {
        consoleErrors.push(msg.text());
      }
    });

    await page.goto("/");
    await page.waitForFunction(() => Boolean(window.__S2_DEBUG__?.ready), undefined, {
      timeout: 20_000,
    });

    const agentCount = await page.evaluate(() => window.__S2_DEBUG__!.startOutdoorDemo());
    expect(agentCount).toBeGreaterThanOrEqual(12);

    const initial = await page.evaluate(() => window.__S2_DEBUG__!.outdoorSummary());
    expect(initial.active).toBe(true);
    expect(initial.agent_count).toBe(agentCount);
    expect(initial.width).toBe(64);
    expect(initial.height).toBe(64);
    expect(initial.fields.length).toBeGreaterThan(0);
    expect(initial.explored_tiles).toBeGreaterThan(0);
    expect(initial.stats.tiles_revealed).toBeGreaterThan(0);

    const roleNames = new Set(initial.agents.map((a) => a.role_name));
    for (const role of [
      "Planierer",
      "Bauarbeiter",
      "Förster",
      "Holzfäller",
      "Bauer",
      "Steinmetz",
      "Fischer",
      "Jäger",
      "Geologe",
      "Kundschafter",
    ]) {
      expect(roleNames.has(role), `missing role ${role}`).toBe(true);
    }
    const dirs = new Set(initial.agents.map((a) => a.dir));
    expect(dirs.size).toBe(6);
    expect(initial.agents.some((a) => a.state === "Walking")).toBe(true);

    // Sub-tick alpha interpolation across multiple alpha samples in a single snapshot.
    // Pick a walking agent inside the same atomic evaluate so background rAF ticks
    // under heavy parallel CI load cannot let it finish its edge before sampling.
    const interpolation = await page.evaluate(() => {
      const api = window.__S2_DEBUG__!;
      const pickWalking = (snap: ReturnType<typeof api.outdoorSummary>) =>
        snap.agents.findIndex(
          (a) =>
            a.state === "Walking" &&
            (a.current[0] !== a.next[0] || a.current[1] !== a.next[1]) &&
            a.progress_permille + a.speed_permille < 1000
        );
      let snap = api.outdoorSummary();
      let walkingIdx = pickWalking(snap);
      for (let tries = 0; tries < 25 && walkingIdx < 0; tries++) {
        api.stepTicks(1);
        snap = api.outdoorSummary();
        walkingIdx = pickWalking(snap);
      }
      if (walkingIdx < 0) walkingIdx = 0;
      const alphas = [0, 0.25, 0.5, 0.75, 1.0];
      const samples = alphas.map((alpha) => api.outdoorAgentPositions(alpha));
      const before = api.entityInstances(0);
      const mid = api.entityInstances(0.5);
      let entityDiff = 0;
      const n = Math.min(before.length, mid.length);
      for (let i = 0; i < n; i++) {
        if (Math.abs(before[i] - mid[i]) > 1e-4) entityDiff++;
      }
      return { samples, entityDiff, walkingIdx };
    });
    const p0 = interpolation.samples[0];
    const p1 = interpolation.samples[1];
    const p2 = interpolation.samples[2];
    const p3 = interpolation.samples[3];
    const p4 = interpolation.samples[4];
    const ix = interpolation.walkingIdx * 6;
    const dist = (a: number[], b: number[]) =>
      Math.hypot(a[ix] - b[ix], a[ix + 1] - b[ix + 1]);
    expect(dist(p0, p1)).toBeGreaterThan(0.01);
    expect(dist(p1, p2)).toBeGreaterThan(0.01);
    expect(dist(p2, p3)).toBeGreaterThan(0.01);
    expect(dist(p3, p4)).toBeGreaterThan(0.01);
    const total = dist(p0, p4);
    for (let i = 0; i < 4; i++) {
      const stepDist =
        i === 0
          ? dist(p0, p1)
          : i === 1
            ? dist(p1, p2)
            : i === 2
              ? dist(p2, p3)
              : dist(p3, p4);
      expect(Math.abs(stepDist - total / 4)).toBeLessThan(0.5);
    }
    // The renderer's entity instance stream must also differ between alphas.
    expect(interpolation.entityDiff).toBeGreaterThan(0);

    // Advance 1,600 fixed ticks (80 s game time) in chunks and verify outdoor progress.
    for (let i = 0; i < 4; i++) {
      await page.evaluate(() => window.__S2_DEBUG__!.stepTicks(400));
    }
    const after = await page.evaluate(() => window.__S2_DEBUG__!.outdoorSummary());
    expect(after.active).toBe(true);
    expect(after.stats.fields_harvested).toBeGreaterThanOrEqual(1);
    expect(after.stats.trees_planted).toBeGreaterThanOrEqual(1);
    expect(after.stats.trees_felled).toBeGreaterThanOrEqual(1);
    expect(after.stats.signs_placed).toBeGreaterThanOrEqual(1);
    expect(after.stats.sites_leveled).toBeGreaterThanOrEqual(1);
    expect(after.stats.wildlife_hunted).toBeGreaterThanOrEqual(1);
    expect(after.explored_tiles).toBeGreaterThanOrEqual(initial.explored_tiles);
    expect(after.fields.some((f) => f.ticks_in_stage > 0 || f.stage !== 0)).toBe(true);
    expect(after.signs.length).toBeGreaterThanOrEqual(1);
    for (const sign of after.signs) {
      expect(["Leerschild", "Kohle", "Eisen", "Gold", "Granit", "Wasser"]).toContain(
        sign.resource_name
      );
      expect(["Leer", "Klein", "Mittel", "Groß"]).toContain(sign.size_name);
    }

    const hudOutdoor = await page.getByTestId("hud-outdoor").textContent();
    expect(hudOutdoor).toContain("Siedler");

    const canvasStats = await page.evaluate(() =>
      window.__S2_DEBUG__!.sampleCanvasStats()
    );
    expect(canvasStats.nonBlackRatio).toBeGreaterThan(0.9);
    expect(canvasStats.distinctBuckets).toBeGreaterThan(10);
    expect(consoleErrors).toEqual([]);
  });
});
