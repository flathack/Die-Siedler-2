import { expect, test } from "@playwright/test";

test.describe("Issue #66: Military, Border Stones, 3-Stage Fog, 5 Ranks, 1v1 Flag Duels & Catapults", () => {
  test("renders border stones/fog and performs promotions, duels, conquest and catapult fire in the browser", async ({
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

    const viewCount = await page.evaluate(() => window.__S2_DEBUG__!.startMilitaryDemo());
    expect(viewCount).toBeGreaterThanOrEqual(2);

    const initial = await page.evaluate(() => window.__S2_DEBUG__!.militarySummary());
    expect(initial.active).toBe(true);
    expect(initial.border_stones).toBeGreaterThan(0);
    expect(initial.unknown_tiles).toBeGreaterThan(0);
    expect(initial.explored_tiles).toBeGreaterThan(0);
    expect(initial.active_tiles).toBeGreaterThan(0);
    expect(initial.ghost_buildings).toBeGreaterThanOrEqual(1);
    expect(initial.sliders).toHaveLength(4);
    expect(initial.sliders[0].defense_ratio).toBe(50);

    // Border stones are physically flagged on the map and fog has all 3 stages.
    const mapProbe = await page.evaluate(() => {
      const api = window.__S2_DEBUG__!;
      const size = api.mapSize();
      let borderAt: [number, number] | null = null;
      const levels = new Set<number>();
      for (let y = 0; y < size.height; y += 2) {
        for (let x = 0; x < size.width; x += 2) {
          if (!borderAt && api.borderStoneAt(x, y)) {
            borderAt = [x, y];
          }
          levels.add(api.visibilityLevelAt(0, x, y));
        }
      }
      return { borderAt, levels: [...levels].sort() };
    });
    expect(mapProbe.borderAt).not.toBeNull();
    expect(mapProbe.levels).toEqual([0, 1, 2]);

    // 4 classic military sliders clamp to 0..100.
    expect(
      await page.evaluate(() => window.__S2_DEBUG__!.setMilitarySliders(0, 0, 200))
    ).toBe(true);
    const sliderCheck = await page.evaluate(() => window.__S2_DEBUG__!.militarySummary());
    expect(sliderCheck.sliders[0].defense_ratio).toBe(100);

    // Gold promotions advance through ranks; disabling gold supply stops them.
    await page.evaluate(() => window.__S2_DEBUG__!.stepTicks(200));
    const afterPromo = await page.evaluate(() => window.__S2_DEBUG__!.militarySummary());
    expect(afterPromo.promotions).toBeGreaterThanOrEqual(1);
    const ownMil = afterPromo.buildings.find(
      (b) => b.player === 0 && !b.is_catapult && b.garrison.length > 0
    );
    expect(ownMil).toBeTruthy();
    const targetId = ownMil!.id;
    const ranksBefore = ownMil!.garrison.reduce((a, b) => a + b, 0);
    expect(
      await page.evaluate((id) => window.__S2_DEBUG__!.setGoldSupply(id, false), targetId)
    ).toBe(true);
    await page.evaluate(() => window.__S2_DEBUG__!.stepTicks(200));
    const afterStop = await page.evaluate(() => window.__S2_DEBUG__!.militarySummary());
    const stopped = afterStop.buildings.find((b) => b.id === targetId)!;
    expect(stopped.gold_supply).toBe(false);
    expect(stopped.garrison.reduce((a, b) => a + b, 0)).toBe(ranksBefore);
    await page.evaluate((id) => window.__S2_DEBUG__!.setGoldSupply(id, true), targetId);

    // 1v1 duel against the adjacent enemy barracks ends in conquest.
    const enemyBarracksList = afterStop.buildings.filter(
      (b) => b.player === 1 && b.kind_name === "Baracke"
    );
    expect(enemyBarracksList.length).toBeGreaterThan(0);
    const enemyBarracks = enemyBarracksList.reduce((best, cur) => {
      const dBest = Math.abs(best.x - ownMil!.x) + Math.abs(best.y - ownMil!.y);
      const dCur = Math.abs(cur.x - ownMil!.x) + Math.abs(cur.y - ownMil!.y);
      return dCur < dBest ? cur : best;
    });
    const launched = await page.evaluate(
      (id) => window.__S2_DEBUG__!.launchAttack(0, id),
      enemyBarracks!.id
    );
    expect(launched).toBe(true);
    await page.evaluate(() => window.__S2_DEBUG__!.stepTicks(300));
    const afterDuel = await page.evaluate(() => window.__S2_DEBUG__!.militarySummary());
    expect(afterDuel.duels_started).toBeGreaterThanOrEqual(1);
    expect(afterDuel.duels_resolved).toBeGreaterThanOrEqual(1);
    expect(afterDuel.buildings_captured).toBeGreaterThanOrEqual(1);
    const resolvedDuel = afterDuel.duels.find((d) => d.target_building === enemyBarracks!.id);
    expect(resolvedDuel?.resolved).toBe(true);
    expect(resolvedDuel?.outcome).toBe("AttackerWonCapture");
    const capturedBuilding = afterDuel.buildings.find((b) => b.id === enemyBarracks!.id);
    expect(capturedBuilding?.player).toBe(0);

    // Catapult fire: consume stones, create ballistic shots, deterministic hit/miss stats.
    const catapult = afterDuel.buildings.find((b) => b.player === 0 && b.is_catapult);
    expect(catapult).toBeTruthy();
    const outposts = afterDuel.buildings.filter(
      (b) => b.player === 1 && b.kind_name === "Wachturm"
    );
    expect(outposts.length).toBeGreaterThan(0);
    const outpost = outposts.reduce((best, cur) => {
      const dBest = Math.abs(best.x - catapult!.x) + Math.abs(best.y - catapult!.y);
      const dCur = Math.abs(cur.x - catapult!.x) + Math.abs(cur.y - catapult!.y);
      return dCur < dBest ? cur : best;
    });
    let firedAny = false;
    for (let i = 0; i < 4; i++) {
      const hasShot = await page.evaluate(
        ({ c, o }) => {
          const api = window.__S2_DEBUG__!;
          api.loadCatapultAmmo(c, 1);
          return api.fireCatapult(c, o);
        },
        { c: catapult!.id, o: outpost!.id }
      );
      if (!hasShot) break;
      firedAny = true;
      await page.evaluate(() => window.__S2_DEBUG__!.stepTicks(260));
    }
    expect(firedAny).toBe(true);
    const afterCatapult = await page.evaluate(() => window.__S2_DEBUG__!.militarySummary());
    expect(afterCatapult.catapult_shots).toBeGreaterThanOrEqual(1);
    expect(afterCatapult.catapult_hits).toBeGreaterThanOrEqual(1);
    expect(afterCatapult.catapult_hits + afterCatapult.catapult_misses).toBe(
      afterCatapult.catapult_shots
    );

    const hudMilitary = await page.getByTestId("hud-military").textContent();
    expect(hudMilitary).toContain("Grenzsteine");

    const canvasStats = await page.evaluate(() => window.__S2_DEBUG__!.sampleCanvasStats());
    expect(canvasStats.nonBlackRatio).toBeGreaterThan(0.75);
    expect(canvasStats.distinctBuckets).toBeGreaterThan(10);
    expect(consoleErrors).toEqual([]);
  });
});
