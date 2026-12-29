import { test, expect, type Page } from "@playwright/test";
import { mkdtemp, mkdir, writeFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";

function storedText(page: Page, key: string) {
  return page.evaluate(path => new Promise<string | undefined>((resolve, reject) => {
    const open = indexedDB.open("local-import-v1");
    open.onerror = () => reject(open.error);
    open.onsuccess = () => {
      const db = open.result;
      const request = db.transaction("files").objectStore("files").get(path.toUpperCase());
      request.onsuccess = () => resolve(request.result?.text());
      request.onerror = () => reject(request.error);
      db.close();
    };
  }), key);
}

test("Lokaler Import bleibt nach Reload erhalten und ersetzt atomar", async ({ page }) => {
  const dir = await mkdtemp(join(tmpdir(), "import-"));
  try {
    await mkdir(join(dir, "Maps"));
    await writeFile(join(dir, "Maps", "Test.WLD"), "synthetisch");
    await writeFile(join(dir, "skip.exe"), "ignored");
    await page.goto("/import.html");
    await page.waitForFunction(() => !!document.querySelector("main")?.ondrop);
    const requests: string[] = [];
    page.on("request", req => requests.push(req.url()));
    await page.locator("input").setInputFiles(dir);
    const status = page.locator("output");
    await expect(status).toContainText("1 Datei(en) lokal gespeichert · 11 Bytes");
    expect(requests).toEqual([]);
    await page.reload();
    await page.waitForFunction(() => !!document.querySelector("main")?.ondrop);
    const read = (key: string) => storedText(page, key);
    expect(await read("maps/test.wld")).toBe("synthetisch");
    expect(await read("skip.exe")).toBeUndefined();
    requests.length = 0;
    const drop = (names: string[]) => page.evaluate(files => {
      const dataTransfer = new DataTransfer();
      for (const name of files) dataTransfer.items.add(new File(["neu"], name));
      document.querySelector("main")!.dispatchEvent(new DragEvent("drop", { dataTransfer }));
    }, names);
    await drop(["a.dat", "A.DAT"]);
    await expect(status).toContainText("Doppelter Dateiname");
    expect(await read("maps/test.wld")).toBe("synthetisch");
    await drop(["a.dat"]);
    await expect(status).toContainText("3 Bytes");
    expect(await read("a.dat")).toBe("neu");
    expect(await read("maps/test.wld")).toBeUndefined();
    await page.locator("[data-clear]").click();
    await expect(status).toContainText("gelöscht");
    expect(await read("a.dat")).toBeUndefined();
    expect(requests).toEqual([]);
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
});

test("Directory Picker liest Unterordner ohne übergeordneten Pfad", async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(window, "showDirectoryPicker", { value: async () => ({
      async *values() {
        yield { name: "gfx", kind: "directory", async *values() {
          yield { name: "sample.lbm", kind: "file", getFile: async () => new File(["test"], "sample.lbm") };
        } };
      },
    }) });
  });
  await page.goto("/import.html");
  await page.waitForFunction(() => !!document.querySelector("main")?.ondrop);
  await page.locator("[data-picker]").click();
  await expect(page.locator("output")).toContainText("4 Bytes");
  expect(await storedText(page, "gfx/sample.lbm")).toBe("test");
});

test("WASM dekodiert ByteRun1, Farbzyklus und CP437 lokal", async ({ page }) => {
  await page.goto("/import.html");
  await page.waitForFunction(() => !!document.querySelector("main")?.ondrop);
  const requests: string[] = [];
  page.on("request", req => requests.push(req.url()));
  await page.evaluate(() => {
    const ascii = (s: string) => Array.from(new TextEncoder().encode(s));
    const chunk = (id: string, data: number[]) => [...ascii(id), 0, 0, 0, data.length, ...data];
    const header = [0, 2, 0, 1, 0, 0, 0, 0, 8, 0, 1, ...Array(9).fill(0)];
    const iff = chunk("FORM", [
      ...ascii("PBM "), ...chunk("BMHD", header),
      ...chunk("CMAP", [0, 0, 0, 11, 22, 33]),
      ...chunk("CRNG", [0, 0, 0, 4, 0, 1, 0, 1]),
      ...chunk("BODY", [255, 1]),
    ]);
    const dataTransfer = new DataTransfer();
    dataTransfer.items.add(new File([new Uint8Array(iff)], "a.lbm"));
    dataTransfer.items.add(new File([new Uint8Array([0x81])], "b.txt"));
    dataTransfer.items.add(new File(["broken"], "c.bbm"));
    document.querySelector("main")!.dispatchEvent(new DragEvent("drop", { dataTransfer }));
  });
  const preview = page.locator("pre");
  await expect(preview).toContainText("2×1 · 2 Farben · Farbzyklen: 1");
  expect(await page.locator("canvas").evaluate((el: HTMLCanvasElement) =>
    Array.from(el.getContext("2d")!.getImageData(0, 0, 2, 1).data)
  )).toEqual([11, 22, 33, 255, 11, 22, 33, 255]);
  await page.locator("select").selectOption("B.TXT");
  await expect(preview).toHaveText("ü");
  await page.locator("select").selectOption("C.BBM");
  await expect(preview).toContainText("Signatur");
  await expect(page.locator("canvas")).toBeHidden();
  expect(requests).toEqual([]);
});
