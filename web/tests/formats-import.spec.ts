import { expect, test } from "@playwright/test";

test.describe("Issue #61: Local Browser Asset Import (IndexedDB, 0 Bytes Upload) & WLD WASM Decoding", () => {
  test("imports binary WLD + RTX assets purely into IndexedDB without network uploads and renders imported map", async ({
    page,
  }) => {
    const networkUploads: string[] = [];
    page.on("request", (req) => {
      if (req.method() !== "GET" && req.method() !== "HEAD") {
        networkUploads.push(`${req.method()} ${req.url()}`);
      }
    });

    await page.goto("/");
    await page.waitForFunction(() => Boolean(window.__S2_DEBUG__?.ready), undefined, {
      timeout: 20_000,
    });

    const result = await page.evaluate(async () => {
      const api = window.__S2_DEBUG__!;
      // Generate a clean-room binary WORLD_V1.0 map in WASM and import it + an RTX script into IndexedDB
      const wldBytes = api.buildSampleWld("Römerbucht Test", 48, 48);
      const rtxText = new TextEncoder().encode(
        "[GLOBAL_MAP_SETTINGS]\r\n!GLOBAL_SET_MAP 200\r\n!LOAD_MISSION_TEXTS 1\r\n"
      );
      const manifest = await api.importLocalAssets([
        { path: "DATA/MAPS/TEST_BUCHT.WLD", bytes: wldBytes },
        { path: "DATA/MISSIONS/MIS_0000.RTX", bytes: rtxText },
      ]);
      const loadedTitle = await api.loadImportedMap("DATA/MAPS/TEST_BUCHT.WLD");
      const size = api.mapSize();
      const canvasStats = api.sampleCanvasStats();
      const toggledMode = api.toggleGraphicsMode();
      return {
        manifest,
        loadedTitle,
        size,
        canvasStats,
        toggledMode,
      };
    });

    expect(networkUploads).toEqual([]);
    expect(result.manifest.totalFiles).toBe(2);
    expect(result.manifest.maps.length).toBe(1);
    expect(result.manifest.formatCounts["WLD"]).toBe(1);
    expect(result.manifest.formatCounts["RTX"]).toBe(1);
    expect(result.loadedTitle).toBe("Römerbucht Test");
    expect(result.size).toEqual({ width: 48, height: 48 });
    expect(result.canvasStats.nonBlackRatio).toBeGreaterThan(0.95);
    expect(result.toggledMode).toBe("original-xbrz");

    await expect(page.getByTestId("hud-map-title")).toHaveText("Römerbucht Test");
    await expect(page.getByTestId("hud-assets")).toContainText("1 Karten / 2 Dateien");
  });
});
