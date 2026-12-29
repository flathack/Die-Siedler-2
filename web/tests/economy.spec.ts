import { expect, test } from "@playwright/test";

test.describe("Issue #64: All 4 Nations, All Buildings, Production Chains & Warehouse Logistics", () => {
  test("starts a growing settlement of all four nations and verifies production progress in the browser", async ({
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

    const initialBuildingCount = await page.evaluate(() =>
      window.__S2_DEBUG__!.startEconomyDemo()
    );
    expect(initialBuildingCount).toBeGreaterThanOrEqual(120);

    const initial = await page.evaluate(() => window.__S2_DEBUG__!.economySummary());
    expect(initial.active).toBe(true);
    expect(initial.nations).toHaveLength(4);
    expect(initial.nations.map((n) => n.nation)).toEqual([
      "Römer",
      "Wikinger",
      "Nubier",
      "Asiaten",
    ]);
    expect(initial.nations.map((n) => n.style)).toEqual([
      "Roman",
      "Viking",
      "Nubian",
      "Asian",
    ]);
    for (const nation of initial.nations) {
      expect(nation.buildings).toBeGreaterThanOrEqual(30);
      expect(nation.completed_buildings).toBe(nation.buildings);
      for (const kind of [
        "Hauptquartier",
        "Lagerhaus",
        "Holzfällerhütte",
        "Sägewerk",
        "Bauernhof",
        "Brunnen",
        "Mühle",
        "Bäckerei",
        "Brauerei",
        "Kohlebergwerk",
        "Eisenbergwerk",
        "Goldbergwerk",
        "Eisenschmelze",
        "Münzpräge",
        "Schlosserei",
        "Waffen-/Rüstungsschmiede",
        "Werft",
        "Katapult",
        "Baracke",
        "Wachstube",
        "Wachturm",
        "Festung",
        "Spähturm",
      ]) {
        expect(
          nation.buildings_by_kind[kind] ?? 0,
          `${nation.nation} is missing ${kind}`
        ).toBeGreaterThanOrEqual(1);
      }
    }

    const hashBefore = await page.evaluate(() => window.__S2_DEBUG__!.stateHash());
    expect(
      await page.evaluate(() => window.__S2_DEBUG__!.setToolOrder(0, 1, 2))
    ).toBe(true);

    // Advance 15,000 fixed 20 Hz ticks (12.5 minutes of game time) in chunks.
    for (let i = 0; i < 5; i++) {
      await page.evaluate(() => window.__S2_DEBUG__!.stepTicks(3000));
    }

    const summary = await page.evaluate(() => window.__S2_DEBUG__!.economySummary());
    expect(summary.deliveries_completed).toBeGreaterThan(0);
    expect(summary.jobs_created).toBeGreaterThan(0);
    expect(summary.buildings).toBe(initialBuildingCount);

    for (const nation of summary.nations) {
      const producedTypes = Object.keys(nation.produced).length;
      expect(
        producedTypes,
        `${nation.nation} should produce many ware types`
      ).toBeGreaterThanOrEqual(8);
      expect(nation.produced["Bretter"] ?? 0, `${nation.nation} boards`).toBeGreaterThan(0);
      expect(nation.produced["Brot"] ?? 0, `${nation.nation} bread`).toBeGreaterThan(0);
      expect(nation.produced["Getreide"] ?? 0, `${nation.nation} grain`).toBeGreaterThan(0);
      expect(nation.produced["Mehl"] ?? 0, `${nation.nation} flour`).toBeGreaterThan(0);
      expect(nation.produced["Kohle"] ?? 0, `${nation.nation} coal`).toBeGreaterThan(0);
      expect(nation.produced["Eisen"] ?? 0, `${nation.nation} iron`).toBeGreaterThan(0);
      expect(nation.produced["Bier"] ?? 0, `${nation.nation} beer`).toBeGreaterThan(0);
      expect(
        Object.keys(nation.tools_produced).length,
        `${nation.nation} toolsmith output`
      ).toBeGreaterThanOrEqual(1);
      expect(Object.keys(nation.storage_wares).length).toBeGreaterThan(0);
    }

    const hashAfter = await page.evaluate(() => window.__S2_DEBUG__!.stateHash());
    expect(hashAfter).not.toBe(hashBefore);

    const hudEconomy = await page.getByTestId("hud-economy").textContent();
    expect(hudEconomy).toContain("Gebäude");

    const canvasStats = await page.evaluate(() =>
      window.__S2_DEBUG__!.sampleCanvasStats()
    );
    expect(canvasStats.nonBlackRatio).toBeGreaterThan(0.95);
    expect(canvasStats.distinctBuckets).toBeGreaterThan(10);
    expect(consoleErrors).toEqual([]);
  });
});
