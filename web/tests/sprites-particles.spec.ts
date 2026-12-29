import { expect, test } from "@playwright/test";

test.describe("Issue #70: Isometric HD Sprite Atlases (4 Nations, 4 Scaffold Stages, 5 Soldier Ranks), Particles & Original .LST/.BOB xBRZ Pipeline", () => {
  test("verifies 100% HD sprite atlas coverage, renders all 5 particle types, and decodes/renders .LST & .BOB sprites with player-color remapping & xBRZ", async ({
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

    // 1. Exhaustive pixel-level atlas coverage verification across all 8 HD layers
    const coverage = await page.evaluate(() => window.__S2_DEBUG__!.verifySpriteAtlasCoverage());
    expect(coverage.emptyOrFlatCells).toEqual([]);
    expect(coverage.valid).toBe(true);
    expect(coverage.checkedBuildingCells).toBe(4 * 32 * 6); // 768 (4 nations x 32 buildings x [finished + 4 stages + ruin])
    expect(coverage.checkedProfessionCells).toBe(27 * 6 * 4); // 648
    expect(coverage.checkedSoldierCells).toBe(5 * 6 * 4); // 120
    expect(coverage.checkedWareCells).toBe(32);
    expect(coverage.checkedSignCells).toBe(16);
    expect(coverage.checkedNatureAndMaritimeCells).toBeGreaterThanOrEqual(150);

    // 2. Live WebGL2 rendering of 4 nations' architecture, 4 construction stages, 5 soldier ranks, ships & all 5 particle categories
    const beforeScene = await page.evaluate(() => window.__S2_DEBUG__!.renderAtTime(1.0));
    const entityCount = await page.evaluate(() => window.__S2_DEBUG__!.spawnShowcaseScene());
    expect(entityCount).toBeGreaterThan(25);

    const pStats = await page.evaluate(() => window.__S2_DEBUG__!.stepParticles(0.45));
    expect(pStats.activeEmitters).toBeGreaterThanOrEqual(8);
    expect(pStats.activeParticles).toBeGreaterThan(20);
    expect(pStats.countsByKind.woodchips).toBeGreaterThan(0);
    expect(pStats.countsByKind.sparks).toBeGreaterThan(0);
    expect(pStats.countsByKind.stonedust).toBeGreaterThan(0);
    expect(pStats.countsByKind.chimneysmoke).toBeGreaterThan(0);
    expect(pStats.countsByKind.ruinsmoke).toBeGreaterThan(0);

    const hdSceneStats = await page.evaluate(() => window.__S2_DEBUG__!.renderAtTime(1.5));
    expect(hdSceneStats.nonBlackRatio).toBeGreaterThan(0.85);
    expect(hdSceneStats.distinctBuckets).toBeGreaterThan(20);
    expect(hdSceneStats.checksum).not.toBe(beforeScene.checksum);

    // 3. Original .LST & .BOB Sprite Pipeline with Player-Color Remapping & GPU xBRZ Upscaling
    const origPipeline = await page.evaluate(() => {
      const api = window.__S2_DEBUG__!;
      const lst = api.buildSampleLst();
      const bob = api.buildSampleBob();

      // Verify player color remapping differs between Player 0 (Blue) and Player 1 (Yellow)
      const playerDiffPixels = api.decodeLstSpritePlayerDiff(lst, 1);

      // Upload .LST sprite into Roman HQ slot (layer 0, cell 0) & .BOB 6-dir frames into Carrier (prof 25)
      const lstOk = api.importOriginalLstSprite(lst, 1, 0, 0, 128);
      const bobFramesUploaded = api.importOriginalBobFrames(bob, 0, 25);

      const mode = api.toggleGraphicsMode(); // -> "original-xbrz"
      const xbrzStats = api.renderAtTime(2.0);
      const modeBack = api.toggleGraphicsMode(); // -> "hd"

      return {
        playerDiffPixels,
        lstOk,
        bobFramesUploaded,
        totalImportedSlots: api.importedOriginalSpriteCount(),
        mode,
        modeBack,
        xbrzStats,
      };
    });

    expect(origPipeline.playerDiffPixels).toBeGreaterThan(150);
    expect(origPipeline.lstOk).toBe(true);
    expect(origPipeline.bobFramesUploaded).toBe(24); // 6 directions x 4 animation frames
    expect(origPipeline.totalImportedSlots).toBe(25);
    expect(origPipeline.mode).toBe("original-xbrz");
    expect(origPipeline.modeBack).toBe("hd");
    expect(origPipeline.xbrzStats.nonBlackRatio).toBeGreaterThan(0.85);
    expect(origPipeline.xbrzStats.checksum).not.toBe(hdSceneStats.checksum);

    expect(consoleErrors).toEqual([]);
  });
});
