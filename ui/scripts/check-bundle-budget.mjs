// The box serves the interface from its flash: the first load (index.html and every script and
// style it references) must stay under the budget, gzipped. Run after `npm run build`.
// Spec 075: the dashboard's edit mode (dnd-kit) is a lazy chunk, loaded when the administrator
// presses Edit; the check also fails when the first load holds dnd-kit, directly (index.html
// references the chunk) or through a static import of a first-load script.
// Spec 101: the setup hotspot's page (wifi.html, a second entry) has a first load of its own, under
// 25 KB gzip: a phone's sign-in sheet loads it, and the box serves it from its flash.
// D140 (spec 112): the main budget is 200 KB gzip (170 before), the 5 MB application slots of
// spec 107 (D136) having left the image room.
// The whole packed interface has a budget too, the only one that counts the lazy chunks: every file
// the box's image embeds (index.html, wifi.html and all of assets/), each gzipped at level 9, as
// `crates/ui-embed` packs them. Its number is here alone: `crates/ui-embed/tests/embed.rs` reads it.
// Another folder than ui/dist can be given as the argument (the tests of this script).
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { gzipSync } from "node:zlib";

const BUDGET_BYTES = 200 * 1024;
const WIFI_BUDGET_BYTES = 25 * 1024;
// The application's 200 KB (170 before D140, spec 112), and what the setup hotspot's page adds
// (spec 101): `wifi.html`, its script and its stylesheet, about 10 KB gzip (its shared chunk was
// split out of the application's bundle, not added). It leaves room for that and little else: the
// lazy chunks cannot grow unseen.
const TOTAL_BUDGET_BYTES = 195 * 1024;
const dist = process.argv[2]
  ? resolve(process.argv[2])
  : new URL("../dist/", import.meta.url).pathname;

// Strings of dnd-kit's own code (its accessibility announcer and instructions), which a minifier
// keeps: a chunk holding one of them holds dnd-kit.
const DND_KIT_MARKERS = ["DndDescribedBy", "DndLiveRegion"];

const html = readFileSync(join(dist, "index.html"), "utf8");
const assets = [...html.matchAll(/(?:src|href)="\/([^"]+\.(?:js|css))"/g)].map((m) => m[1]);
const files = ["index.html", ...new Set(assets)];

let total = 0;
for (const file of files) {
  const size = gzipSync(readFileSync(join(dist, file)), { level: 9 }).length;
  total += size;
  console.log(`${(size / 1024).toFixed(1).padStart(7)} KB  ${file}`);
}
const kb = (total / 1024).toFixed(1);
let failed = false;
if (total > BUDGET_BYTES) {
  console.error(`First load ${kb} KB gzip: over the budget of ${BUDGET_BYTES / 1024} KB.`);
  failed = true;
}

// The scripts the first load runs: those index.html references and what they import statically.
const firstLoad = new Set(assets.filter((f) => f.endsWith(".js")));
for (const file of firstLoad) {
  const source = readFileSync(join(dist, file), "utf8");
  for (const m of source.matchAll(/(?:from|import)\s*["'](\.\/[^"']+\.js)["']/g)) {
    const imported = join(dirname(file), m[1]).replaceAll("\\", "/");
    if (existsSync(join(dist, imported))) firstLoad.add(imported);
  }
}

const holdsDndKit = (file) =>
  DND_KIT_MARKERS.some((marker) => readFileSync(join(dist, file), "utf8").includes(marker));
const scripts = readdirSync(join(dist, "assets"))
  .filter((f) => f.endsWith(".js"))
  .map((f) => `assets/${f}`);
const dndKitChunks = scripts.filter(holdsDndKit);
if (dndKitChunks.length === 0) {
  console.error(
    "No chunk holds dnd-kit: the check cannot find its markers (update DND_KIT_MARKERS).",
  );
  failed = true;
}
for (const file of dndKitChunks) {
  if (firstLoad.has(file)) {
    console.error(`The first load holds dnd-kit (${file}): the edit mode must be a lazy chunk.`);
    failed = true;
  } else {
    console.log(`Lazy chunk holding dnd-kit: ${file}, not in the first load: OK.`);
  }
}

// The setup hotspot's page: wifi.html and every script and style it references.
const wifiHtml = readFileSync(join(dist, "wifi.html"), "utf8");
const wifiAssets = [...wifiHtml.matchAll(/(?:src|href)="\/([^"]+\.(?:js|css))"/g)].map((m) => m[1]);
let wifiTotal = 0;
for (const file of ["wifi.html", ...new Set(wifiAssets)]) {
  const size = gzipSync(readFileSync(join(dist, file)), { level: 9 }).length;
  wifiTotal += size;
  console.log(`${(size / 1024).toFixed(1).padStart(7)} KB  ${file} (wifi.html)`);
}
const wifiKb = (wifiTotal / 1024).toFixed(1);
if (wifiTotal > WIFI_BUDGET_BYTES) {
  console.error(
    `wifi.html first load ${wifiKb} KB gzip: over the budget of ${WIFI_BUDGET_BYTES / 1024} KB.`,
  );
  failed = true;
}

// Every file the image embeds, lazy chunks included.
const embedded = ["index.html", "wifi.html"].filter((f) => existsSync(join(dist, f)));
embedded.push(...readdirSync(join(dist, "assets")).map((f) => `assets/${f}`));
let packed = 0;
for (const file of embedded) {
  packed += gzipSync(readFileSync(join(dist, file)), { level: 9 }).length;
}
const packedKb = (packed / 1024).toFixed(1);
if (packed >= TOTAL_BUDGET_BYTES) {
  console.error(
    `Whole interface ${packedKb} KB gzip: over the budget of ${TOTAL_BUDGET_BYTES / 1024} KB.`,
  );
  failed = true;
}

if (failed) process.exit(1);
console.log(`First load ${kb} KB gzip, budget ${BUDGET_BYTES / 1024} KB: OK.`);
console.log(`wifi.html first load ${wifiKb} KB gzip, budget ${WIFI_BUDGET_BYTES / 1024} KB: OK.`);
console.log(
  `Whole interface ${packedKb} KB gzip (${embedded.length} files), budget ${TOTAL_BUDGET_BYTES / 1024} KB: OK.`,
);
