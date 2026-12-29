/**
 * Purely local browser IndexedDB asset store for optional Settlers II Gold Edition v1.51 import.
 * Zero bytes ever leave the browser (0 network requests).
 */

export interface StoredAssetRecord {
  path: string;
  format: string;
  summary: string;
  title?: string;
  width?: number;
  height?: number;
  bytes: Uint8Array;
}

export interface LocalAssetManifest {
  totalFiles: number;
  maps: Array<{ path: string; title: string; summary: string }>;
  formatCounts: Record<string, number>;
}

const DB_NAME = "s2-gold-local-db-v1";
const STORE_NAME = "assets";

function openDb(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open(DB_NAME, 1);
    req.onupgradeneeded = () => {
      const db = req.result;
      if (!db.objectStoreNames.contains(STORE_NAME)) {
        db.createObjectStore(STORE_NAME, { keyPath: "path" });
      }
    };
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}

export class LocalGoldAssetStore {
  constructor(
    private readonly inspectFn: (fileName: string, bytes: Uint8Array) => string
  ) {}

  public async importFiles(
    files: Array<{ path: string; bytes: Uint8Array }>
  ): Promise<LocalAssetManifest> {
    const db = await openDb();
    await new Promise<void>((resolve, reject) => {
      const tx = db.transaction(STORE_NAME, "readwrite");
      const store = tx.objectStore(STORE_NAME);
      for (const f of files) {
        const normPath = f.path.replace(/\\/g, "/").replace(/^\/+/, "");
        let parsed: {
          format: string;
          summary: string;
          title?: string;
          width?: number;
          height?: number;
        } = {
          format: "RAW",
          summary: `${f.bytes.byteLength} B`,
        };
        try {
          parsed = JSON.parse(this.inspectFn(normPath, f.bytes));
        } catch {
          // Non-S2 file inside folder (e.g. DOSBox readme) -> store metadata safely as RAW
        }
        const rec: StoredAssetRecord = {
          path: normPath,
          format: parsed.format,
          summary: parsed.summary,
          title: parsed.title,
          width: parsed.width,
          height: parsed.height,
          bytes: f.bytes,
        };
        store.put(rec);
      }
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error);
    });
    db.close();
    return this.getManifest();
  }

  public async importFileList(fileList: FileList | File[]): Promise<LocalAssetManifest> {
    const arr = Array.from(fileList);
    const entries: Array<{ path: string; bytes: Uint8Array }> = [];
    for (const file of arr) {
      const rel =
        (file as File & { webkitRelativePath?: string }).webkitRelativePath || file.name;
      const buf = await file.arrayBuffer();
      entries.push({ path: rel, bytes: new Uint8Array(buf) });
    }
    return this.importFiles(entries);
  }

  public async getManifest(): Promise<LocalAssetManifest> {
    const db = await openDb();
    const records = await new Promise<StoredAssetRecord[]>((resolve, reject) => {
      const tx = db.transaction(STORE_NAME, "readonly");
      const req = tx.objectStore(STORE_NAME).getAll();
      req.onsuccess = () => resolve(req.result as StoredAssetRecord[]);
      req.onerror = () => reject(req.error);
    });
    db.close();

    const formatCounts: Record<string, number> = {};
    const maps: Array<{ path: string; title: string; summary: string }> = [];

    for (const r of records) {
      formatCounts[r.format] = (formatCounts[r.format] ?? 0) + 1;
      if (r.format === "WLD") {
        maps.push({
          path: r.path,
          title: r.title || r.path,
          summary: r.summary,
        });
      }
    }
    maps.sort((a, b) => a.path.localeCompare(b.path));

    return {
      totalFiles: records.length,
      maps,
      formatCounts,
    };
  }

  public async loadAssetBytes(path: string): Promise<Uint8Array | null> {
    const db = await openDb();
    const rec = await new Promise<StoredAssetRecord | undefined>((resolve, reject) => {
      const tx = db.transaction(STORE_NAME, "readonly");
      const req = tx.objectStore(STORE_NAME).get(path);
      req.onsuccess = () => resolve(req.result as StoredAssetRecord | undefined);
      req.onerror = () => reject(req.error);
    });
    db.close();
    return rec ? rec.bytes : null;
  }

  public async clearAll(): Promise<void> {
    const db = await openDb();
    await new Promise<void>((resolve, reject) => {
      const tx = db.transaction(STORE_NAME, "readwrite");
      tx.objectStore(STORE_NAME).clear();
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error);
    });
    db.close();
  }
}
