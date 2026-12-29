import { expect, test } from "@playwright/test";

test.describe("Issue #60: Standalone HD Boot, WebGL2 Rendering & 10k-Tick WASM Determinism", () => {
  test("renders Gouraud 3D terrain via WebGL2 and matches native x86_64 10,000-tick state hash", async ({
    page,
  }) => {
    const consoleErrors: string[] = [];
    const externalRequests: string[] = [];

    page.on("console", (msg) => {
      if (msg.type() === "error") {
        consoleErrors.push(msg.text());
      }
    });
    page.on("request", (req) => {
      const url = req.url();
      if (!url.startsWith("http://127.0.0.1:4173") && !url.startsWith("data:") && !url.startsWith("blob:")) {
        externalRequests.push(url);
      }
    });

    await page.goto("/");
    await page.waitForFunction(() => Boolean(window.__S2_DEBUG__?.ready), undefined, {
      timeout: 20_000,
    });

    expect(consoleErrors).toEqual([]);
    expect(externalRequests).toEqual([]);

    // 1. Verify active WebGL2 hardware/software shader rendering (non-black, rich Gouraud color distribution)
    const renderInfo = await page.evaluate(() => {
      const api = window.__S2_DEBUG__!;
      return {
        backend: api.rendererBackend(),
        stats: api.sampleCanvasStats(),
      };
    });
    expect(renderInfo.backend).toBe("webgl2");
    expect(renderInfo.stats.width).toBeGreaterThanOrEqual(800);
    expect(renderInfo.stats.height).toBeGreaterThanOrEqual(500);
    expect(renderInfo.stats.nonBlackRatio).toBeGreaterThan(0.95);
    expect(renderInfo.stats.distinctBuckets).toBeGreaterThan(8);

    // 2. Verify bit-identical 64-bit state hash over 10,000 ticks between wasm32 and x86_64
    const hashCheck = await page.evaluate(() => {
      const api = window.__S2_DEBUG__!;
      return {
        wasm10k: api.run10kBenchmark(),
        golden10k: api.golden10kHash(),
      };
    });
    expect(hashCheck.wasm10k).toBe("365FA923BF412D2F");
    expect(hashCheck.wasm10k).toBe(hashCheck.golden10k);

    // 3. Verify interactive 3D height picking + deterministic flag placement on canvas click
    const beforeFlags = await page.evaluate(() => window.__S2_DEBUG__!.flagCount());
    const beforeHash = await page.evaluate(() => window.__S2_DEBUG__!.stateHash());

    await page.locator("#game-canvas").click({ position: { x: 640, y: 360 } });

    const afterFlags = await page.evaluate(() => window.__S2_DEBUG__!.flagCount());
    const afterHash = await page.evaluate(() => window.__S2_DEBUG__!.stateHash());

    expect(afterFlags).toBeGreaterThanOrEqual(beforeFlags);
    expect(afterHash).not.toBe(beforeHash);
  });
});
