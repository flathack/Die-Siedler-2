import { expect, test } from "@playwright/test";

test.describe("Issue #67: Harbors, Shipyard Ships, Overseas Trade & Expedition Colony Cycle", () => {
  test("controls harbors, trade ships, sailing directions, return and colony founding in the browser", async ({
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

    const shipCount = await page.evaluate(() => window.__S2_DEBUG__!.startMaritimeDemo());
    expect(shipCount).toBeGreaterThanOrEqual(2);

    const initial = await page.evaluate(() => window.__S2_DEBUG__!.maritimeSummary());
    expect(initial.active).toBe(true);
    expect(initial.harbors.length).toBeGreaterThanOrEqual(2);
    expect(initial.ships.length).toBeGreaterThanOrEqual(2);
    for (const h of initial.harbors) {
      expect(h.sea_x).not.toBeNull();
      expect(h.sea_y).not.toBeNull();
    }
    const sourceHarbor = initial.harbors.reduce((best, cur) =>
      cur.boards + cur.granite > best.boards + best.granite ? cur : best
    );
    const boardsTotal = initial.harbors.reduce((a, h) => a + h.boards, 0);
    expect(sourceHarbor.boards).toBeGreaterThan(0);

    // Automatic overseas trade: ships depart, carry wares and deliver overseas.
    await page.evaluate(() => window.__S2_DEBUG__!.stepTicks(1000));
    const afterTrade = await page.evaluate(() => window.__S2_DEBUG__!.maritimeSummary());
    expect(afterTrade.trade_voyages).toBeGreaterThanOrEqual(1);
    await page.evaluate(() => window.__S2_DEBUG__!.stepTicks(1500));
    const afterTrade2 = await page.evaluate(() => window.__S2_DEBUG__!.maritimeSummary());
    expect(afterTrade2.wares_delivered).toBeGreaterThanOrEqual(1);
    const boardsAfter = afterTrade2.harbors.reduce((a, h) => a + h.boards, 0);
    expect(boardsAfter).toBe(boardsTotal);
    expect(afterTrade2.harbors.some((h) => h.building_id !== sourceHarbor.building_id && h.boards > 0)).toBe(
      true
    );

    // Start expedition at source harbor: collects builder + 4 boards + 6 granite and embarks.
    const harborId = sourceHarbor.building_id;
    const expId = await page.evaluate((id) => window.__S2_DEBUG__!.startExpedition(id), harborId);
    expect(expId).toBeGreaterThanOrEqual(1);
    for (let i = 0; i < 12; i++) {
      await page.evaluate(() => window.__S2_DEBUG__!.stepTicks(20));
      const s = await page.evaluate(() => window.__S2_DEBUG__!.maritimeSummary());
      const exp = s.expeditions.find((e) => e.id === expId);
      if (exp && (exp.state === "Ready" || exp.state === "WaitingForShip")) break;
    }
    const readySummary = await page.evaluate(() => window.__S2_DEBUG__!.maritimeSummary());
    const exp1 = readySummary.expeditions.find((e) => e.id === expId);
    expect(exp1?.state).toBe("Ready");
    expect(exp1?.boards).toBe(4);
    expect(exp1?.granite).toBe(6);
    expect(exp1?.builder).toBe(true);
    expect(exp1?.ship_id).not.toBeNull();
    expect(readySummary.expeditions_started).toBeGreaterThanOrEqual(1);

    // Free direction control: one of the six sea directions moves the ship.
    const shipId = exp1!.ship_id!;
    let shipMoved = false;
    for (let dir = 0; dir < 6 && !shipMoved; dir++) {
      const before = await page.evaluate(() => window.__S2_DEBUG__!.maritimeSummary());
      const shipBefore = before.ships.find((s) => s.id === shipId)!;
      const ok = await page.evaluate(
        ({ id, d }) => window.__S2_DEBUG__!.commandExpedition(id, 0, d),
        { id: expId, d: dir }
      );
      expect(ok).toBe(true);
      await page.evaluate(() => window.__S2_DEBUG__!.stepTicks(24));
      const after = await page.evaluate(() => window.__S2_DEBUG__!.maritimeSummary());
      const shipAfter = after.ships.find((s) => s.id === shipId)!;
      if (shipBefore.x !== shipAfter.x || shipBefore.y !== shipAfter.y) {
        shipMoved = true;
      }
    }
    expect(shipMoved).toBe(true);
    const sailing = await page.evaluate(() => window.__S2_DEBUG__!.maritimeSummary());
    expect(sailing.expeditions.find((e) => e.id === expId)?.state).toBe("Sailing");

    // Return command sails home and returns all expedition resources.
    expect(
      await page.evaluate((id) => window.__S2_DEBUG__!.commandExpedition(id, 1, 0), expId)
    ).toBe(true);
    for (let i = 0; i < 20; i++) {
      await page.evaluate(() => window.__S2_DEBUG__!.stepTicks(40));
      const s = await page.evaluate(() => window.__S2_DEBUG__!.maritimeSummary());
      const e = s.expeditions.find((x) => x.id === expId);
      if (e?.state === "Aborted") break;
    }
    const returned = await page.evaluate(() => window.__S2_DEBUG__!.maritimeSummary());
    expect(returned.expeditions.find((e) => e.id === expId)?.state).toBe("Aborted");
    expect(returned.expeditions_returned).toBeGreaterThanOrEqual(1);

    // Second expedition: found a colony at the unclaimed harbor spot near the dock.
    const exp2 = await page.evaluate((id) => window.__S2_DEBUG__!.startExpedition(id), harborId);
    expect(exp2).toBeGreaterThanOrEqual(1);
    for (let i = 0; i < 12; i++) {
      await page.evaluate(() => window.__S2_DEBUG__!.stepTicks(20));
      const s = await page.evaluate(() => window.__S2_DEBUG__!.maritimeSummary());
      const e = s.expeditions.find((x) => x.id === exp2);
      if (e && (e.state === "Ready" || e.state === "WaitingForShip")) break;
    }
    const ready2 = await page.evaluate(() => window.__S2_DEBUG__!.maritimeSummary());
    expect(ready2.expeditions.find((e) => e.id === exp2)?.state).toBe("Ready");
    const harborsBefore = ready2.harbors.length;
    const founded = await page.evaluate(
      (id) => window.__S2_DEBUG__!.commandExpedition(id, 2, 0),
      exp2
    );
    expect(founded).toBe(true);
    const foundedSummary = await page.evaluate(() => window.__S2_DEBUG__!.maritimeSummary());
    const exp2After = foundedSummary.expeditions.find((e) => e.id === exp2);
    expect(exp2After?.state).toBe("Completed");
    expect(exp2After?.colony_harbor_id).not.toBeNull();
    expect(foundedSummary.colonies_founded).toBeGreaterThanOrEqual(1);
    expect(foundedSummary.harbors.length).toBe(harborsBefore + 1);

    const hudMaritime = await page.getByTestId("hud-maritime").textContent();
    expect(hudMaritime).toContain("Schiffe");

    const canvasStats = await page.evaluate(() => window.__S2_DEBUG__!.sampleCanvasStats());
    expect(canvasStats.nonBlackRatio).toBeGreaterThan(0.9);
    expect(canvasStats.distinctBuckets).toBeGreaterThan(10);
    expect(consoleErrors).toEqual([]);
  });
});
