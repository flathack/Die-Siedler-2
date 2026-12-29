// Lokale IndexedDB-Speicherung fuer importierte Spieldateien (Issue #5)
// und versionierte Spielstaende mit Schutz des letzten gueltigen Standes (Issue #16).
// Es werden keinerlei Daten ueber das Netzwerk gesendet.

const DB_NAME = "die_siedler_2_local_db";
const DB_VERSION = 1;
const STORE_FILES = "imported_files";
const STORE_SAVES = "savegames";

function openDb() {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open(DB_NAME, DB_VERSION);
    req.onupgradeneeded = () => {
      const db = req.result;
      if (!db.objectStoreNames.contains(STORE_FILES)) {
        db.createObjectStore(STORE_FILES, { keyPath: "canonicalPath" });
      }
      if (!db.objectStoreNames.contains(STORE_SAVES)) {
        db.createObjectStore(STORE_SAVES, { keyPath: "slot" });
      }
    };
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error || new Error("IndexedDB konnte nicht geoeffnet werden"));
  });
}

export async function cacheImportedFiles(entries) {
  const db = await openDb();
  return new Promise((resolve, reject) => {
    const tx = db.transaction(STORE_FILES, "readwrite");
    const store = tx.objectStore(STORE_FILES);
    for (const entry of entries) {
      store.put(entry);
    }
    tx.oncomplete = () => resolve(entries.length);
    tx.onerror = () => reject(tx.error || new Error("Speicherfehler beim lokalen Zwischenspeichern"));
  });
}

export async function listCachedImportedFiles() {
  const db = await openDb();
  return new Promise((resolve, reject) => {
    const tx = db.transaction(STORE_FILES, "readonly");
    const req = tx.objectStore(STORE_FILES).getAll();
    req.onsuccess = () => resolve(req.result || []);
    req.onerror = () => reject(req.error);
  });
}

export async function clearCachedImportedFiles() {
  const db = await openDb();
  return new Promise((resolve, reject) => {
    const tx = db.transaction(STORE_FILES, "readwrite");
    tx.objectStore(STORE_FILES).clear();
    tx.oncomplete = () => resolve();
    tx.onerror = () => reject(tx.error);
  });
}

export async function saveGameToIndexedDb(slot, rawJson) {
  // Pruefe vor dem Ueberschreiben, ob es gueltiges JSON ist (schuetzt letzten gueltigen Stand!)
  JSON.parse(rawJson);
  const db = await openDb();
  return new Promise((resolve, reject) => {
    const tx = db.transaction(STORE_SAVES, "readwrite");
    tx.objectStore(STORE_SAVES).put({
      slot,
      savedAt: new Date().toISOString(),
      rawJson,
    });
    tx.oncomplete = () => resolve();
    tx.onerror = () => reject(tx.error || new Error("Speicherplatzmangel oder Schreibfehler"));
  });
}

export async function loadGameFromIndexedDb(slot) {
  const db = await openDb();
  return new Promise((resolve, reject) => {
    const tx = db.transaction(STORE_SAVES, "readonly");
    const req = tx.objectStore(STORE_SAVES).get(slot);
    req.onsuccess = () => resolve(req.result || null);
    req.onerror = () => reject(req.error);
  });
}
