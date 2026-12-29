// Prueft das ausgelieferte Browser-Paket auf unerwuenschte lokale Spieldaten oder Host-Pfade (Issues #2, #5, #27).
import fs from "node:fs";
import path from "node:path";

const FORBIDDEN_EXTS = new Set([
  ".wld", ".swd", ".lst", ".bob", ".lbm", ".bbm",
  ".rtx", ".ger", ".eng", ".idx", ".dat", ".smk",
  ".fnt", ".exe", ".gog", ".ins", ".iso",
]);

const distDir = path.resolve(process.cwd(), "dist");
if (!fs.existsSync(distDir)) {
  console.error("FEHLER: dist/ existiert nicht. Zuerst 'npm run build' ausfuehren.");
  process.exit(1);
}

const violations = [];
function walk(dir) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      walk(full);
    } else {
      const ext = path.extname(entry.name).toLowerCase();
      if (FORBIDDEN_EXTS.has(ext)) {
        violations.push(`Unerlaubte Spieldatei im Paket: ${full}`);
      }
      if (/\.(js|html|css|json)$/i.test(entry.name)) {
        const text = fs.readFileSync(full, "utf8");
        if (/\/home\/[a-z0-9_.-]+\//i.test(text) || /The Settlers 2 GOLD/i.test(text)) {
          violations.push(`Lokaler Host-Pfad im Build-Artefakt gefunden: ${full}`);
        }
      }
    }
  }
}

walk(distDir);

if (violations.length > 0) {
  console.error("PAKET-HYGIENE FEHLGESCHLAGEN:\n" + violations.join("\n"));
  process.exit(1);
}
console.log("Paket-Hygiene OK: keine Originaldateien und keine lokalen Pfade in dist/.");
