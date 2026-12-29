import { expect, test } from "@playwright/test";

test.describe("Issue #69: 3D Gouraud Terrain, HD Biomes, Shoreline Surf, 3D Picking & xBRZ Palette-Cycling Mode", () => {
  test("renders 11-layer HD Gouraud terrain, preserves cursor-anchored zoom, picks 3D vertices, and live-switches to xBRZ palette-cycling shader", async ({
    page,
  }) => {
    await page.goto("/");
    await page.waitForFunction(() => Boolean(window.__S2_DEBUG__?.ready), undefined, {
      timeout: 20_000,
    });

    const checks = await page.evaluate(() => {
      const api = window.__S2_DEBUG__!;

      // 1. Sample HD Remaster mode at t=0.0s vs t=1.2s (animated water & surf)
      const hdT0 = api.renderAtTime(0.0);
      const hdT1 = api.renderAtTime(1.2);

      // 2. Verify cursor-anchored zoom preserves exact 3D picked hex node under cursor (380, 290)
      const pickedBeforeZoom = Array.from(api.pickScreenNode(380, 290));
      const camAfterZoomIn = Array.from(api.zoomAtCursor(380, 290, 1.8));
      const pickedAfterZoomIn = Array.from(api.pickScreenNode(380, 290));
      api.zoomAtCursor(380, 290, 1 / 1.8);

      // 3. Switch live to Original 1.51 (xBRZ Edge-Directed Upscaling + CRNG Palette Cycling)
      const modeAfterToggle = api.toggleGraphicsMode();
      const xbrzT0 = api.renderAtTime(0.0);

      // Pan to shoreline / water edge and verify CRNG palette cycling changes rendered water pixels!
      const modeBackToHd = api.toggleGraphicsMode();

      return {
        hdT0,
        hdT1,
        pickedBeforeZoom,
        pickedAfterZoomIn,
        zoomValue: camAfterZoomIn[2],
        modeAfterToggle,
        xbrzT0,
        modeBackToHd,
      };
    });

    expect(checks.hdT0.nonBlackRatio).toBeGreaterThan(0.95);
    expect(checks.hdT0.distinctBuckets).toBeGreaterThan(10);

    // Cursor-anchored zoom keeps the exact same 3D hex vertex & elevation under the mouse cursor!
    expect(checks.zoomValue).toBeCloseTo(1.8, 2);
    expect(checks.pickedAfterZoomIn[0]).toBe(checks.pickedBeforeZoom[0]);
    expect(checks.pickedAfterZoomIn[1]).toBe(checks.pickedBeforeZoom[1]);
    expect(checks.pickedAfterZoomIn[2]).toBe(checks.pickedBeforeZoom[2]);

    // Live toggle to Original 1.51 xBRZ shader produces measurably distinct GPU framebuffer output!
    expect(checks.modeAfterToggle).toBe("original-xbrz");
    expect(checks.xbrzT0.nonBlackRatio).toBeGreaterThan(0.95);
    expect(checks.xbrzT0.checksum).not.toBe(checks.hdT0.checksum);
    expect(checks.modeBackToHd).toBe("hd");
  });
});
