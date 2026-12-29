import { expect, test } from "@playwright/test";

test.describe("Issue #63: Flags (8 Slots), Roads, Carriers, Automatic Donkey Roads & Routing", () => {
  test("builds multi-segment roads, physically transports wares via carriers, and auto-upgrades busy road to Eselstraße", async ({
    page,
  }) => {
    await page.goto("/");
    await page.waitForFunction(() => Boolean(window.__S2_DEBUG__?.ready), undefined, {
      timeout: 20_000,
    });

    const outcome = await page.evaluate(() => {
      const api = window.__S2_DEBUG__!;
      // HQ 0 is at (21, 32), so HQ 0's entrance flag (#1) is at SE(21, 32) = (21, 33)
      const hqFlagId = api.flagIdAt(21, 33);
      if (hqFlagId === 0) {
        throw new Error("Expected HQ 0 entrance flag at (21, 33)");
      }

      // Build two chained road segments inside the HQ courtyard: (19,33) <-> (21,33) <-> (23,33)
      const r1 = api.buildRoadSteps(hqFlagId, [0, 0]); // West, West -> (19, 33)
      const westFlagId = api.flagIdAt(19, 33);
      const r2 = api.buildRoadSteps(hqFlagId, [3, 3]); // East, East -> (23, 33)
      const endFlagId = api.flagIdAt(23, 33);

      // Feed 18 wares across r1 -> hqFlag -> r2 so both roads physically deliver all 18 wares and upgrade to Eselstraße!
      let injected = 0;
      for (let tickBatch = 0; tickBatch < 130; tickBatch++) {
        while (injected < 18 && api.spawnWareBetweenFlags(westFlagId, endFlagId, 1)) {
          injected++;
        }
        api.stepTicks(10);
      }

      return {
        r1,
        r2,
        midFlagId: hqFlagId,
        endFlagId,
        injected,
        roads: api.roadCount(),
        donkeyRoads: api.donkeyRoadCount(),
        delivered: api.deliveredWareCount(),
        canvas: api.sampleCanvasStats(),
      };
    });

    expect(outcome.r1).toBeGreaterThan(0);
    expect(outcome.r2).toBeGreaterThan(0);
    expect(outcome.injected).toBe(18);
    expect(outcome.delivered).toBe(18);
    expect(outcome.roads).toBeGreaterThanOrEqual(2);
    expect(outcome.donkeyRoads).toBeGreaterThanOrEqual(2);
    expect(outcome.canvas.nonBlackRatio).toBeGreaterThan(0.95);

    await expect(page.getByTestId("hud-roads")).toContainText("Esel:");
  });
});
