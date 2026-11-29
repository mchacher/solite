/// <reference types="node" />
import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";

// The sources are read as text: the CSS is not loaded by Vitest, and the rule is what counts.
const read = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");
const indexCss = read("../index.css");
const zonePage = read("../components/home/ZonePage.tsx");

/** The body of the first rule whose selector is exactly `selector` (outside any media query). */
function rule(css: string, selector: string): string {
  const flat = css.replace(/\/\*[\s\S]*?\*\//g, "");
  const m = new RegExp(
    `(?:^|\\})\\s*${selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}\\s*\\{([^}]*)\\}`,
  ).exec(flat);
  if (!m) throw new Error(`no rule for ${selector}`);
  return m[1];
}

describe("base styles, as Sowel's index.css", () => {
  it("h1 is bold 22px, 28px (text-display) from lg", () => {
    const h1 = rule(indexCss, "h1");
    expect(h1).toMatch(/font-size:\s*22px/);
    expect(h1).toMatch(/font-weight:\s*600/);
    expect(h1).toMatch(/line-height:\s*1\.2/);
    expect(h1).toMatch(/letter-spacing:\s*-0\.015em/);
    expect(indexCss).toMatch(
      /@media \(min-width: 1024px\)\s*\{\s*h1\s*\{\s*font-size:\s*var\(--text-display\)/,
    );
  });

  it("the zone page's title takes the h1 rule: no class of its own sets its size or weight", () => {
    const tag = /<h1 className="([^"]*)"/.exec(zonePage);
    expect(tag).not.toBeNull();
    expect(tag![1]).not.toMatch(
      /text-(small|body|lead|caption|display)|font-(normal|medium|semibold)/,
    );
  });

  it("the body, the inputs, the scrollbars and the native controls are set", () => {
    expect(rule(indexCss, "body")).toMatch(/font-size:\s*var\(--text-body\)/);
    expect(indexCss).toMatch(
      /textarea:focus-visible\s*\{\s*outline:\s*2px solid var\(--color-primary\)/,
    );
    expect(rule(indexCss, "::-webkit-scrollbar")).toMatch(/width:\s*6px/);
    expect(rule(indexCss, ":root")).toMatch(/accent-color:\s*var\(--color-primary-fill\)/);
    expect(indexCss).toMatch(/\.animate-slide-left/);
  });
});
