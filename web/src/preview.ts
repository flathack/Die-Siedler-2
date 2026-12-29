import { listLocalFiles, readLocalFile } from "./local-import";

interface Inspector extends WebAssembly.Exports {
  memory: WebAssembly.Memory;
  prepare(size: number): number;
  decode(text: number): number;
  report(): number;
  pixels(): number;
}

export async function mountPreview(section: HTMLElement) {
  const select = section.querySelector("select")!;
  const report = section.querySelector("pre")!;
  const canvas = section.querySelector("canvas")!;
  let version = 0;
  let wasm: Inspector;
  try {
    const response = await fetch("./inspector.wasm");
    const { instance } = await WebAssembly.instantiate(await response.arrayBuffer());
    wasm = instance.exports as Inspector;
  } catch {
    section.hidden = false;
    select.hidden = true;
    report.textContent = "WASM-Vorschau nicht verfügbar.";
    return;
  }

  async function show() {
    const current = ++version;
    canvas.hidden = true;
    report.textContent = "";
    const path = select.value;
    if (!path) return;
    try {
      const blob = await readLocalFile(path);
      if (!blob || blob.size > 16 * 1024 * 1024) throw Error("Datei fehlt oder überschreitet 16 MiB.");
      const bytes = await blob.arrayBuffer();
      if (current !== version) return;
      const ptr = wasm.prepare(bytes.byteLength);
      if (!ptr) throw Error("Speicherlimit erreicht.");
      new Uint8Array(wasm.memory.buffer, ptr, bytes.byteLength).set(new Uint8Array(bytes));
      const size = wasm.decode(Number(path.endsWith(".TXT")));
      const result = JSON.parse(new TextDecoder().decode(
        new Uint8Array(wasm.memory.buffer, wasm.report(), size)));
      if (result.error) throw Error(result.error);
      if (result.text !== undefined) {
        report.textContent = result.text;
        return;
      }
      const { width, height, palette_colors, cycles, form_type } = result;
      report.textContent = form_type + " · " + width + "×" + height + " · " +
        palette_colors + " Farben · " + "Farbzyklen: " + cycles.length;
      if (result.has_body) {
        canvas.width = width;
        canvas.height = height;
        const pixels = new Uint8ClampedArray(wasm.memory.buffer, wasm.pixels(), width * height * 4);
        canvas.getContext("2d")!.putImageData(new ImageData(pixels, width, height), 0, 0);
      } else {
        canvas.width = 256;
        canvas.height = Math.ceil(palette_colors / 16) * 16;
        const ctx = canvas.getContext("2d")!;
        result.palette_rgb.forEach((rgb: number[], i: number) => {
          ctx.fillStyle = "rgb(" + rgb.join(",") + ")";
          ctx.fillRect(i % 16 * 16, Math.floor(i / 16) * 16, 16, 16);
        });
      }
      canvas.hidden = false;
    } catch (e) {
      if (current === version) report.textContent = String(e);
    }
  }

  async function refresh() {
    const current = ++version;
    section.hidden = true;
    select.replaceChildren();
    canvas.width = 0;
    report.textContent = "";
    try {
      const keys = await listLocalFiles();
      if (current !== version) return;
      for (const key of keys) {
        if (/\.(LBM|BBM|TXT)$/.test(key)) select.add(new Option(key, key));
      }
      section.hidden = !select.length;
      await show();
    } catch {
      if (current === version) {
        section.hidden = false;
        report.textContent = "Lokaler Speicher nicht verfügbar.";
      }
    }
  }
  select.onchange = show;
  section.parentElement!.addEventListener("stored", refresh);
  await refresh();
}
