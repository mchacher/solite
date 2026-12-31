/// <reference types="node" />
// `scripts/check-bundle-budget.mjs` run on a made-up `dist/`: besides the first loads, it holds the
// whole packed interface (every file the box's image embeds, lazy chunks included) to its budget.
import { spawnSync } from "node:child_process";
import { randomBytes } from "node:crypto";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, describe, expect, it } from "vitest";

const HERE = dirname(fileURLToPath(import.meta.url));
const SCRIPT = join(HERE, "../scripts/check-bundle-budget.mjs");
const made: string[] = [];

/** A small interface with one lazy chunk of `lazyKb` KB that gzip cannot shrink. */
function dist(lazyKb: number): string {
  const dir = mkdtempSync(join(tmpdir(), "solite-budget-"));
  made.push(dir);
  mkdirSync(join(dir, "assets"));
  const page = (script: string) => `<script type="module" src="/assets/${script}"></script>`;
  writeFileSync(join(dir, "index.html"), page("index.js"));
  writeFileSync(join(dir, "wifi.html"), page("wifi.js"));
  writeFileSync(join(dir, "assets/index.js"), "console.log(1);");
  writeFileSync(join(dir, "assets/wifi.js"), "console.log(2);");
  writeFileSync(join(dir, "assets/edit.js"), 'export const marker = "DndDescribedBy";');
  writeFileSync(join(dir, "assets/panel.js"), randomBytes(lazyKb * 1024));
  return dir;
}

const check = (folder: string) =>
  spawnSync(process.execPath, [SCRIPT, folder], { encoding: "utf8", timeout: 30_000 });

afterEach(() => {
  for (const dir of made.splice(0)) rmSync(dir, { recursive: true, force: true });
});

describe("the budget of the whole packed interface", () => {
  it("passes an interface under it, and says the figure", () => {
    const run = check(dist(10));
    expect(run.stderr).toBe("");
    expect(run.stdout).toMatch(/Whole interface 1\d\.\d KB gzip \(6 files\)/);
    expect(run.status).toBe(0);
  });

  it("refuses a lazy chunk that passes it, the first loads being fine", () => {
    const run = check(dist(200));
    expect(run.stderr).toMatch(/Whole interface 20\d\.\d KB gzip: over the budget of 195 KB/);
    expect(run.status).toBe(1);
  });
});
