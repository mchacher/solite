import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("./App", () => ({ App: () => null }));
vi.mock("preact", async (importOriginal) => ({
  ...(await importOriginal<typeof import("preact")>()),
  render: vi.fn(),
}));

afterEach(() => {
  localStorage.clear();
  document.documentElement.dataset.theme = "hybrid";
  vi.resetModules();
  vi.unstubAllGlobals();
});

describe("main, the theme at start (spec 078)", () => {
  it("applies the theme kept in the browser", async () => {
    localStorage.setItem("sowel_theme", "dark");
    await import("./main");
    expect(document.documentElement.dataset.theme).toBe("dark");
  });

  it("follows the system when no theme is kept", async () => {
    vi.stubGlobal("matchMedia", () => ({
      matches: true,
      addEventListener: () => undefined,
      removeEventListener: () => undefined,
    }));
    await import("./main");
    expect(document.documentElement.dataset.theme).toBe("dark");
  });
});
