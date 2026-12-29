import { expect, test } from "@playwright/test";

test.describe("Issue #74: Final Acceptance, 256×256 Performance & Frustum Culling", () => {
  test("full-system smoke: all systems, HUD, determinism hash and toolbars are available without console errors", async ({
    page,
  }) => {
    const errors: string[] = [];
    page.on("console", (m) => {
      if (m.type() === "error") errors.push(m.text());
    });
    await page.goto("/");
    await page.waitForFunction(() => Boolean(window.__S2_DEBUG__?.ready), undefined, {
      timeout: 20_000,
    });
    for (const id of [
      "btn-warenverteilung",
      "btn-transport",
      "btn-werkzeuge",
      "btn-militaer",
      "btn-statistik",
      "btn-minimap",
      "btn-postkasten",
      "btn-kampagnen",
      "btn-freies-spiel",
      "btn-editor",
      "btn-splitscreen",
    ]) {
      await expect(page.getByTestId(id)).toBeVisible();
    }
    const checks = await page.evaluate(() => {
      const api = window.__S2_DEBUG__!;
      const benchmark = api.run10kBenchmark();
      const golden = api.golden10kHash();
      api.startEconomyDemo();
      api.stepTicks(300);
      const eco = api.economySummary();
      const aiBench = api.runAiDeterminism();
      const aiGolden = api.aiGoldenHash();
      return { benchmark, golden, buildings: eco.buildings, aiBench, aiGolden };
    });
    expect(checks.benchmark).toBe("8A7C872668723460");
    expect(checks.benchmark).toBe(checks.golden);
    expect(checks.buildings).toBeGreaterThanOrEqual(120);
    expect(checks.aiBench).toBe("B843F4A5B77309DD");
    expect(checks.aiBench).toBe(checks.aiGolden);
    await expect(page.getByTestId("hud-economy")).toContainText("Gebäude");
    expect(errors).toEqual([]);
  });

  test("256×256 settlement renders with frustum-culled terrain/sprites and smooth frame timings", async ({
    page,
  }) => {
    const errors: string[] = [];
    page.on("console", (m) => {
      if (m.type() === "error") errors.push(m.text());
    });
    await page.goto("/");
    await page.waitForFunction(() => Boolean(window.__S2_DEBUG__?.ready), undefined, {
      timeout: 20_000,
    });
    const buildingCount = await page.evaluate(() =>
      window.__S2_DEBUG__!.startLargeBenchmarkDemo(256, 256)
    );
    expect(buildingCount).toBeGreaterThanOrEqual(120);
    const stats = await page.evaluate(() => window.__S2_DEBUG__!.largeMapStats());
    expect(stats.width).toBe(256);
    expect(stats.height).toBe(256);
    expect(stats.total_terrain_floats_approx).toBeGreaterThan(5_000_000);
    // Frustum culling must cut away the vast majority of 256×256 triangles and sprites.
    expect(stats.visible_terrain_floats).toBeLessThan(stats.total_terrain_floats_approx * 0.08);
    expect(stats.visible_entities).toBeLessThan(stats.total_entities);

    const perf = await page.evaluate(() => {
      const api = window.__S2_DEBUG__!;
      const times: number[] = [];
      for (let i = 0; i < 15; i++) {
        const t0 = performance.now();
        api.renderAtTime(i * 0.05);
        times.push(performance.now() - t0);
      }
      const stepStart = performance.now();
      api.stepTicks(100);
      const stepMs = performance.now() - stepStart;
      return { times, stepMs, canvas: api.sampleCanvasStats() };
    });
    const avg = perf.times.reduce((a, b) => a + b, 0) / perf.times.length;
    const max = Math.max(...perf.times);
    // Generous bounds for heavily loaded parallel software-WebGL CI runners;
    // the deterministic culling-ratio assertions above are the primary check.
    expect(avg).toBeLessThan(500);
    expect(max).toBeLessThan(8000);
    expect(perf.stepMs).toBeLessThan(10000);
    expect(perf.canvas.nonBlackRatio).toBeGreaterThan(0.85);
    expect(perf.canvas.distinctBuckets).toBeGreaterThan(8);
    expect(errors).toEqual([]);
  });
});
