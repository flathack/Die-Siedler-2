import { test, expect } from "@playwright/test";
import { mkdtemp, mkdir, writeFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";

test("Lokaler Import bleibt nach Reload erhalten und ersetzt atomar", async ({ page }) => {
  const dir = await mkdtemp(join(tmpdir(), "import-"));
  try {
    await mkdir(join(dir, "Maps"));
    await writeFile(join(dir, "Maps", "Test.WLD"), "synthetisch");
    await writeFile(join(dir, "skip.exe"), "ignored");
    await page.goto("/import.html");
    const requests: string[] = [];
    page.on("request", req => requests.push(req.url()));
    await page.locator("input").setInputFiles(dir);
    const status = page.locator("output");
    await expect(status).toContainText("1 Datei(en) lokal gespeichert · 11 Bytes");
    expect(requests).toEqual([]);
    await page.reload();
    const read = (key: string) => page.evaluate(async path => {
      const modulePath = "/src/local-import.ts";
      const { readLocalFile } = await import(modulePath);
      return (await readLocalFile(path))?.text();
    }, key);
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
  await page.locator("[data-picker]").click();
  await expect(page.locator("output")).toContainText("4 Bytes");
  expect(await page.evaluate(async () => {
    const modulePath = "/src/local-import.ts";
    const { readLocalFile } = await import(modulePath);
    return (await readLocalFile("gfx/sample.lbm")).text();
  })).toBe("test");
});
