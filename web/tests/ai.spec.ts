import { expect, test } from "@playwright/test";

test.describe("Issue #68: Deterministic Computer Opponent AI — Economy, Roads, Military, Expansion & Attacks", () => {
  test("AI builds a complete settlement, expands territory, attacks and matches the native determinism hash", async ({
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

    const initial = await page.evaluate(() => {
      const api = window.__S2_DEBUG__!;
      const built = api.startAiDemo();
      return { built, summary: api.economySummary(), military: api.militarySummary() };
    });
    expect(initial.built).toBeGreaterThanOrEqual(2);
    const aiInitial = initial.summary.nations.find((n) => n.player === 1)!;
    expect(aiInitial.nation).toBe("Wikinger");
    expect(aiInitial.buildings).toBe(1);

    // Advance 18,000 deterministic ticks (15 minutes game time) in chunks.
    for (let i = 0; i < 6; i++) {
      await page.evaluate(() => window.__S2_DEBUG__!.stepTicks(3000));
    }

    const { summary, military } = await page.evaluate(() => {
      const api = window.__S2_DEBUG__!;
      const s = api.economySummary();
      return { summary: s, military: api.militarySummary() };
    });
    const ai = summary.nations.find((n) => n.player === 1)!;
    expect(ai.buildings).toBeGreaterThanOrEqual(12);
    expect(ai.completed_buildings).toBeGreaterThanOrEqual(1);
    for (const kind of [
      "Holzfällerhütte",
      "Sägewerk",
      "Bauernhof",
      "Brunnen",
      "Mühle",
      "Bäckerei",
      "Kohlebergwerk",
      "Eisenbergwerk",
      "Eisenschmelze",
      "Schlosserei",
      "Waffen-/Rüstungsschmiede",
      "Baracke",
    ]) {
      expect(ai.buildings_by_kind[kind] ?? 0, `AI missing ${kind}`).toBeGreaterThanOrEqual(1);
    }
    for (const ware of ["Bretter", "Brot", "Eisen"]) {
      expect(ai.produced[ware] ?? 0, `AI did not produce ${ware}`).toBeGreaterThan(0);
    }
    expect((ai.produced["Kohle"] ?? 0) + (ai.produced["Eisenerz"] ?? 0)).toBeGreaterThan(0);
    expect((ai.produced["Holz"] ?? 0) + (ai.produced["Baumstämme"] ?? 0)).toBeGreaterThan(0);

    // Territory expanded via occupied military buildings, borders visible.
    expect(military.border_stones).toBeGreaterThan(0);
    expect(military.active_tiles).toBeGreaterThan(0);

    // AI launched and resolved attacks against the enemy settlement.
    expect(military.duels_started).toBeGreaterThanOrEqual(1);
    expect(military.duels_resolved).toBeGreaterThanOrEqual(1);
    expect(military.buildings_captured + military.buildings_razed).toBeGreaterThanOrEqual(1);

    // Native x86_64 and wasm32 must produce the exact same AI scenario hash.
    const hashes = await page.evaluate(() => {
      const api = window.__S2_DEBUG__!;
      return { wasm: api.runAiDeterminism(), golden: api.aiGoldenHash() };
    });
    expect(hashes.wasm).toBe("24DC65D955FCE0E5");
    expect(hashes.wasm).toBe(hashes.golden);

    const canvasStats = await page.evaluate(() => window.__S2_DEBUG__!.sampleCanvasStats());
    expect(canvasStats.nonBlackRatio).toBeGreaterThan(0.8);
    expect(canvasStats.distinctBuckets).toBeGreaterThan(10);
    expect(consoleErrors).toEqual([]);
  });
});
