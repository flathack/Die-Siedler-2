type Source = { path: string; file: File };
type Directory = FileSystemDirectoryHandle & {
  values(): AsyncIterable<Directory | FileSystemFileHandle>;
};
type PickerWindow = Window & { showDirectoryPicker?: () => Promise<Directory> };
const supported = /\.(wld|swd|lbm|bbm|idx|dat|lst|bob|gou|ger|rtx|txt|sam|sng)$/i;
const store = "files";

async function* walk(dir: Directory, prefix = ""): AsyncGenerator<Source> {
  for await (const child of dir.values()) {
    const path = prefix + child.name;
    if (child.kind === "directory") yield* walk(child, path + "/");
    else if (supported.test(path)) yield { path, file: await child.getFile() };
  }
}

async function* dropped(entry: FileSystemEntry, prefix = ""): AsyncGenerator<Source> {
  const path = prefix + entry.name;
  if (entry.isFile) {
    const file = await new Promise<File>((ok, fail) =>
      (entry as FileSystemFileEntry).file(ok, fail));
    yield { path, file };
    return;
  }
  const reader = (entry as FileSystemDirectoryEntry).createReader();
  for (;;) {
    const batch = await new Promise<FileSystemEntry[]>((ok, fail) =>
      reader.readEntries(ok, fail));
    if (!batch.length) return;
    for (const child of batch) yield* dropped(child, path + "/");
  }
}

function openDatabase(): Promise<IDBDatabase> {
  return new Promise((ok, fail) => {
    const request = indexedDB.open("local-import-v1", 1);
    request.onupgradeneeded = () => request.result.createObjectStore(store);
    request.onsuccess = () => ok(request.result);
    request.onerror = () => fail(request.error);
  });
}

async function replaceFiles(files: Map<string, Blob>) {
  const db = await openDatabase();
  try {
    await new Promise<void>((ok, fail) => {
      const tx = db.transaction(store, "readwrite");
      tx.oncomplete = () => ok();
      tx.onabort = () => fail(tx.error);
      const table = tx.objectStore(store);
      try {
        table.clear();
        for (const [path, blob] of files) table.add(blob, path);
      } catch (error) {
        tx.abort();
        fail(error);
      }
    });
  } finally {
    db.close();
  }
}

export async function readLocalFile(path: string): Promise<Blob | undefined> {
  const db = await openDatabase();
  try {
    return await new Promise<Blob | undefined>((ok, fail) => {
      const request = db.transaction(store).objectStore(store).get(path.toUpperCase());
      request.onsuccess = () => ok(request.result);
      request.onerror = () => fail(request.error);
    });
  } finally {
    db.close();
  }
}

export function mountLocalImport(root: HTMLElement) {
  const input = root.querySelector<HTMLInputElement>("input")!;
  const status = root.querySelector("output")!;
  const picker = root.querySelector<HTMLButtonElement>("[data-picker]")!;
  const clear = root.querySelector<HTMLButtonElement>("[data-clear]")!;
  let busy = false;

  async function run(action: () => Promise<string>) {
    if (busy) return;
    busy = input.disabled = picker.disabled = clear.disabled = true;
    status.textContent = "Bitte warten …";
    try {
      status.textContent = await action();
    } catch (e) {
      status.textContent = e instanceof DOMException && e.name === "AbortError"
        ? "Abgebrochen." : "Import fehlgeschlagen. " + (e instanceof Error ? e.message : "");
    } finally {
      busy = input.disabled = picker.disabled = clear.disabled = false;
    }
  }

  async function save(sources: AsyncIterable<Source> | Iterable<Source>) {
    const files = new Map<string, Blob>();
    let bytes = 0;
    for await (const { path, file } of sources) {
      if (!supported.test(path)) continue;
      if (path.includes("\\") || path.split("/").some(p => !p || p === "." || p === ".."))
        throw new Error("Ungültiger relativer Pfad.");
      const key = path.toUpperCase();
      if (files.has(key)) throw new Error("Doppelter Dateiname im selben Ordner.");
      bytes += file.size;
      if (files.size >= 20000 || bytes > 512 * 1024 * 1024)
        throw new Error("Maximal 20.000 Dateien und 512 MiB pro Import.");
      files.set(key, file.slice());
    }
    if (!files.size) throw new Error("Keine unterstützten Dateien gefunden.");
    await replaceFiles(files);
    root.dispatchEvent(new Event("stored"));
    return files.size + " Datei(en) lokal gespeichert · " + bytes + " Bytes";
  }

  picker.hidden = !(window as PickerWindow).showDirectoryPicker;
  picker.onclick = () => run(async () => save(walk(await (window as PickerWindow).showDirectoryPicker!())));
  input.onchange = () => {
    const files = Array.from(input.files ?? [], file => ({
      file, path: file.webkitRelativePath.replace(/^[^/]+\//, "") || file.name,
    }));
    input.value = "";
    void run(() => save(files));
  };
  root.ondragover = event => event.preventDefault();
  root.ondrop = event => {
    event.preventDefault();
    // DataTransfer ist nur innerhalb des synchronen Drop-Handlers lesbar.
    const entries = Array.from(event.dataTransfer?.items ?? [], item => item.webkitGetAsEntry());
    const files = Array.from(event.dataTransfer?.files ?? []);
    async function* sources() {
      if (entries.every(e => !e)) {
        for (const file of files) yield { file, path: file.name };
      } else {
        for (const entry of entries) {
          if (!entry) throw new Error("Eintrag nicht lesbar.");
          if (entry.isDirectory && entries.length === 1) {
            for await (const item of dropped(entry))
              yield { ...item, path: item.path.slice(entry.name.length + 1) };
          } else yield* dropped(entry);
        }
      }
    }
    void run(() => save(sources()));
  };
  clear.onclick = () => run(async () => {
    await replaceFiles(new Map());
    root.dispatchEvent(new Event("stored"));
    return "Lokale Dateien gelöscht.";
  });
}

export async function listLocalFiles(): Promise<string[]> {
  const db = await openDatabase();
  try {
    return await new Promise<string[]>((ok, fail) => {
      const request = db.transaction(store).objectStore(store).getAllKeys();
      request.onsuccess = () => ok(request.result.map(String));
      request.onerror = () => fail(request.error);
    });
  } finally {
    db.close();
  }
}
