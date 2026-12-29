// Écrit LICENCES-TIERCES.txt et refuse toute licence hors liste.
//   node outils/licences.mjs            écrit le fichier
//   node outils/licences.mjs --verifier contrôle les licences seulement
import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

const ACCEPTEES = new Set([
  "MIT", "MIT-0", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Zlib", "0BSD",
  "Unicode-3.0", "Unlicense", "CC0-1.0", "MPL-2.0", "Apache-2.0 WITH LLVM-exception",
]);

/** « A OR B » : une suffit. « A AND B » : toutes sont nécessaires. */
function acceptee(licence) {
  return licence.replaceAll(/[()]/g, "").replaceAll("/", " OR ").split(" AND ")
    .every((partie) => partie.split(" OR ").some((l) => ACCEPTEES.has(l.trim())));
}

const meta = JSON.parse(execFileSync("cargo",
  ["metadata", "--format-version", "1", "--locked", "--filter-platform", "x86_64-pc-windows-msvc"],
  { maxBuffer: 1 << 28 }));
const utiles = new Set(meta.resolve.nodes.map((n) => n.id));
const paquets = meta.packages.filter((p) => p.source && utiles.has(p.id))
  .sort((a, b) => a.name.localeCompare(b.name));

const refusees = paquets.filter((p) => !acceptee(p.license ?? ""));
if (refusees.length > 0) {
  for (const p of refusees) console.error(`Licence refusée : ${p.name} ${p.version} (${p.license})`);
  process.exit(1);
}
console.log(`${paquets.length} composants Rust, licences acceptées.`);
if (process.argv.includes("--verifier")) process.exit(0);

const lire = (f) => readFileSync(f, "utf8").replaceAll("\r\n", "\n").trim();
const textes = new Map(); // texte de licence -> composants
const noter = (texte, nom) => textes.set(texte, [...(textes.get(texte) ?? []), nom]);

noter(lire("outils/licence-dossierfacile.txt"), "Rendu du filigrane : MTES-MCT/DossierFacile-Backend");
noter(lire("crates/filigrane-core/assets/LiberationSans-LICENSE.txt"), "Police Liberation Sans 2.1.5");
noter(lire("vendor/pdfium/LICENSE"), "Compilation de PDFium : bblanchon/pdfium-binaries");
if (existsSync("vendor/pdfium/licenses")) {
  for (const f of readdirSync("vendor/pdfium/licenses").sort()) {
    noter(lire(join("vendor/pdfium/licenses", f)), `PDFium : ${f.replace(/\.\w+$/, "")}`);
  }
}
for (const f of readdirSync("node_modules/@tauri-apps/api").filter((f) => /^licen[cs]e/i.test(f))) {
  noter(lire(join("node_modules/@tauri-apps/api", f)), "@tauri-apps/api");
}
for (const p of paquets) {
  const dossier = dirname(p.manifest_path);
  const fichiers = readdirSync(dossier).filter((f) => /^(licen[cs]e|copying|unlicense|notice)/i.test(f) && !f.endsWith(".rs"));
  for (const f of fichiers) {
    try { noter(lire(join(dossier, f)), `${p.name} ${p.version}`); } catch { /* dossier */ }
  }
}

const trait = "=".repeat(78);
const liste = paquets.map((p) => `${p.name} ${p.version} | ${p.license} | ${p.repository ?? ""}`);
writeFileSync("LICENCES-TIERCES.txt", [
  "FILIGRANE : LICENCES DES COMPOSANTS",
  "",
  "Filigrane est distribué sous licence MIT. Il utilise les composants ci-dessous.",
  "Le code source de chacun est disponible à l'adresse indiquée.",
  "", ...liste, "",
  ...[...textes].flatMap(([texte, noms]) => [trait, [...new Set(noms)].join("\n"), trait, "", texte, ""]),
].join("\n"));
console.log(`LICENCES-TIERCES.txt : ${textes.size} textes.`);
