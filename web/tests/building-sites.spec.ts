import { expect, test } from "@playwright/test";

test.describe("Issue #62: Hex-Triangle Building Sites & Toggleable Overlay Symbols", () => {
  test("computes Flag, Hut, House, Castle, Mine & Harbor sites and toggles WebGL2 site symbols via Spacebar & HUD", async ({
    page,
  }) => {
    await page.goto("/");
    await page.waitForFunction(() => Boolean(window.__S2_DEBUG__?.ready), undefined, {
      timeout: 20_000,
    });

    const summary = await page.evaluate(() => window.__S2_DEBUG__!.siteSummary());
    expect(summary.flag).toBeGreaterThan(20);
    expect(summary.mine).toBeGreaterThan(5);
    expect(summary.hut + summary.house).toBeGreaterThan(10);
    expect(summary.castle).toBeGreaterThan(10);
    expect(summary.harbor).toBeGreaterThanOrEqual(2);

    // Initially building-site overlay is off
    expect(await page.evaluate(() => window.__S2_DEBUG__!.showBuildingSites())).toBe(false);
    await expect(page.getByTestId("btn-sites")).toHaveText("Bauplätze: Aus");

    // Press Spacebar (classic S2 shortcut) -> enables building-site overlay symbols on WebGL2 canvas
    await page.keyboard.press("Space");
    expect(await page.evaluate(() => window.__S2_DEBUG__!.showBuildingSites())).toBe(true);
    await expect(page.getByTestId("btn-sites")).toHaveText("Bauplätze: Ein");

    const canvasStatsWithSites = await page.evaluate(() =>
      window.__S2_DEBUG__!.sampleCanvasStats()
    );
    expect(canvasStatsWithSites.nonBlackRatio).toBeGreaterThan(0.95);
    expect(canvasStatsWithSites.distinctBuckets).toBeGreaterThan(10);

    // Placing a flag dynamically enforces distance-2 flag spacing & updates building sites
    const beforePlace = await page.evaluate(() => {
      const api = window.__S2_DEBUG__!;
      // Find a buildable node near HQ
      for (let y = 26; y <= 38; y++) {
        for (let x = 18; x <= 28; x++) {
          const site = api.nodeSite(x, y);
          if (site >= 3) {
            return { x, y, site, flags: api.flagCount() };
          }
        }
      }
      throw new Error("No buildable site found");
    });

    await page.evaluate(({ x, y }) => {
      window.__S2_DEBUG__!.placeFlag(x, y);
    }, beforePlace);

    const afterSite = await page.evaluate(({ x, y }) => {
      const api = window.__S2_DEBUG__!;
      return {
        selfSite: api.nodeSite(x, y),
        eastSite: api.nodeSite(x + 1, y),
        flags: api.flagCount(),
      };
    }, beforePlace);

    expect(afterSite.flags).toBe(beforePlace.flags + 1);
    expect(afterSite.selfSite).toBe(0); // Occupied by flag
    expect(afterSite.eastSite).toBe(0); // Immediate East neighbor cannot host an adjacent flag!
  });
});
