import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Resources, ScriptResource } from "../../api";
import { mockApi, resetStores } from "../../test-utils";
import { ResourcesCard, percentOf, toneOf } from "./ResourcesCard";

const RESOURCES = "GET /api/v1/system/resources";
const PLUGINS = "GET /api/v1/plugins";

afterEach(() => {
  cleanup();
  resetStores();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const script = (id: string, extra: Partial<ScriptResource> = {}): ScriptResource => ({
  id,
  version: "1.0.0",
  source: "installed",
  state: "ready",
  reason: null,
  held: 112_640,
  limit: 229_376,
  instances: 2,
  calls: 120,
  averageUs: 24_000,
  maxUs: 83_000,
  ...extra,
});

/** Figures of the box: the memory 43 %, the fast memory 67 % (97 KB free: green), the recipes 62 %, the storage 2 %. */
const BOX: Resources = {
  internal: { free: 99_328, minFree: 87_040, largestBlock: 40_000, total: 300_000 },
  psram: { free: 570_000, minFree: 500_000, total: 1_000_000, reserve: 524_288 },
  storage: { used: 20_000, total: 1_000_000 },
  runtime: { held: 620_000, limit: 1_000_000, recipes: 8 },
  scripts: [script("motion-light-script")],
  catalogue: { readAt: "2026-11-27T10:00:00.000Z", error: null },
};

/** The page shows the card with these figures. */
async function show(resources: Resources, plugins: unknown[] = []) {
  mockApi({ [RESOURCES]: { body: resources }, [PLUGINS]: { body: plugins } });
  render(<ResourcesCard />);
  await waitFor(() =>
    expect(
      screen.queryByTestId("bar-storage") ??
        screen.queryByTestId("bar-memory") ??
        screen.queryByTestId("bar-recipes"),
    ).toBeTruthy(),
  );
}

const tone = (id: string) => screen.getByTestId(id).getAttribute("data-tone");
const percentText = (id: string) =>
  within(screen.getByTestId(id))
    .getByText(/^\d+\s?%$/)
    .textContent?.replace(/\s/g, "");

describe("ResourcesCard, the bars (spec 068, R4)", () => {
  it("shows four bars in % of their total, all green, and the badge All good", async () => {
    await show(BOX);
    expect(percentText("bar-memory")).toBe("43%");
    expect(percentText("bar-fast")).toBe("67%");
    expect(percentText("bar-recipes")).toBe("62%");
    expect(percentText("bar-storage")).toBe("2%");
    for (const id of ["bar-memory", "bar-fast", "bar-recipes", "bar-storage"]) {
      expect(tone(id)).toBe("success");
    }
    expect(screen.getByTestId("resources-badge").textContent).toBe("All good");
    expect(
      within(screen.getByTestId("bar-memory"))
        .getByRole("progressbar")
        .getAttribute("aria-valuenow"),
    ).toBe("43");
  });

  it("is green below 70 %, orange from 70 % to 85 % included, red above, by the exact value", async () => {
    expect(toneOf(69.6)).toBe("success");
    expect(toneOf(70)).toBe("warning");
    expect(toneOf(85)).toBe("warning");
    expect(toneOf(85.01)).toBe("error");
    const storage = (used: number): Resources => ({
      ...BOX,
      internal: null,
      psram: null,
      runtime: undefined,
      storage: { used, total: 10_000 },
    });
    await show(storage(6960));
    expect(tone("bar-storage")).toBe("success");
    expect(percentText("bar-storage")).toBe("70%");
    expect(screen.getByTestId("resources-badge").textContent).toBe("All good");
    cleanup();
    await show(storage(7000));
    expect(tone("bar-storage")).toBe("warning");
    expect(screen.getByTestId("resources-badge").textContent).toBe("Watch");
    cleanup();
    await show(storage(8500));
    expect(tone("bar-storage")).toBe("warning");
    cleanup();
    await show(storage(8501));
    expect(tone("bar-storage")).toBe("error");
    expect(screen.getByTestId("resources-badge").textContent).toBe("Critical");
  });

  it("gives the badge the worst colour of the bars shown", async () => {
    await show({ ...BOX, runtime: { held: 800_000, limit: 1_000_000, recipes: 8 } });
    expect(tone("bar-recipes")).toBe("warning");
    expect(screen.getByTestId("resources-badge").textContent).toBe("Watch");
  });

  it("hides the bar of a total or a limit of 0, or without a figure", async () => {
    await show({
      ...BOX,
      psram: { ...BOX.psram!, total: 0 },
      internal: { free: 1, minFree: 1, largestBlock: 1 },
      runtime: { held: 10, limit: 0, recipes: 8 },
    });
    expect(screen.queryByTestId("bar-memory")).toBeNull();
    expect(screen.queryByTestId("bar-fast")).toBeNull();
    expect(screen.queryByTestId("bar-recipes")).toBeNull();
    expect(screen.getByTestId("bar-storage")).toBeTruthy();
  });

  it("shows the Recipes and Storage bars only on the host, which reads no memory", async () => {
    await show({ ...BOX, internal: null, psram: null });
    expect(screen.queryByTestId("bar-memory")).toBeNull();
    expect(screen.queryByTestId("bar-fast")).toBeNull();
    expect(screen.getByTestId("bar-recipes")).toBeTruthy();
    expect(screen.getByTestId("bar-storage")).toBeTruthy();
  });

  it("shows no bar and no badge when nothing is readable, and the error text", async () => {
    mockApi({ [RESOURCES]: { status: 500, body: { error: "Internal error" } } });
    render(<ResourcesCard />);
    expect(
      await screen.findByText("The server could not handle the request. Try again in a moment."),
    ).toBeTruthy();
    expect(screen.queryByTestId("resources-badge")).toBeNull();
    expect(screen.queryByTestId("bar-memory")).toBeNull();
    expect(screen.queryByRole("button", { name: "Show details" })).toBeNull();
  });

  it("shows no bar and no badge when every figure is missing", async () => {
    mockApi({
      [RESOURCES]: {
        body: {
          internal: null,
          psram: null,
          storage: { used: 2048, total: null },
          scripts: [],
          catalogue: { readAt: null, error: null },
        },
      },
      [PLUGINS]: { body: [] },
    });
    render(<ResourcesCard />);
    await screen.findByRole("heading", { name: "Resources" });
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(screen.queryByTestId("resources-badge")).toBeNull();
    expect(screen.queryByRole("progressbar")).toBeNull();
  });

  it("holds a % between 0 and 100: a total of 0, a used figure above the total", async () => {
    expect(percentOf(5, 0)).toBeNull();
    expect(percentOf(5, null)).toBeNull();
    expect(percentOf(150, 100)).toBe(100);
    expect(percentOf(-5, 100)).toBe(0);
    await show({
      ...BOX,
      internal: null,
      psram: null,
      runtime: undefined,
      storage: { used: 20_000, total: 10_000 },
    });
    expect(
      within(screen.getByTestId("bar-storage"))
        .getByRole("progressbar")
        .getAttribute("aria-valuenow"),
    ).toBe("100");
    expect(tone("bar-storage")).toBe("error");
  });
});

describe("ResourcesCard, the internal RAM's colour (spec 069, R6)", () => {
  /** The box with this much internal RAM free, in KB (1 KB = 1,024 bytes). */
  const withFree = (freeKb: number): Resources => ({
    ...BOX,
    internal: {
      free: Math.round(freeKb * 1024),
      minFree: 40_000,
      largestBlock: 40_000,
      total: 300_000,
    },
  });

  it("is green from 80 KB free, orange from 64 KB, red under it, whatever its %", async () => {
    for (const [free, expected] of [
      [97, "success"],
      [80, "success"],
      [79.9, "warning"],
      [64, "warning"],
      [63.9, "error"],
    ] as const) {
      await show(withFree(free));
      expect(tone("bar-fast")).toBe(expected);
      cleanup();
    }
  });

  it("gives the summary badge the worst colour, the internal RAM's included, and says the floor", async () => {
    await show(withFree(63.9));
    expect(screen.getByTestId("resources-badge").textContent).toBe("Critical");
    cleanup();
    await show(withFree(70));
    expect(screen.getByTestId("resources-badge").textContent).toBe("Watch");
    fireEvent.click(screen.getByRole("button", { name: "Show details" }));
    expect(within(screen.getByTestId("bar-fast")).getByText(/Safety floor: 64 KB$/)).toBeTruthy();
    cleanup();
    await show(withFree(97));
    expect(screen.getByTestId("resources-badge").textContent).toBe("All good");
  });
});

describe("ResourcesCard, the detail", () => {
  const detailed: Resources = {
    internal: { free: 102_400, minFree: 87_040, largestBlock: 40_000, total: 300_000 },
    psram: { free: 1_198_080, minFree: 1_153_434, total: 2_097_152, reserve: 524_288 },
    storage: { used: 151_552, total: 8_155_136 },
    runtime: { held: 568_320, limit: 802_816, recipes: 8 },
    scripts: [
      script("motion-light-script"),
      script("second", { held: 200_000, limit: 250_000 }),
      script("zero", { limit: 0 }),
      script("broken", { state: "refused", reason: "Invalid signature", held: 0, limit: 0 }),
      script("crashed", { state: "failed", reason: "Script error: boom" }),
    ],
    catalogue: { readAt: "2026-11-27T10:00:00.000Z", error: "no route to host" },
  };
  const PLUGIN_LIST = [{ manifest: { id: "motion-light-script", name: "Motion light" } }];

  it("opens in place with the figures of each bar, closes again", async () => {
    await show(detailed, PLUGIN_LIST);
    expect(screen.queryByText("Each recipe")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Show details" }));
    expect(
      within(screen.getByTestId("bar-memory")).getByText(
        "878 KB of 2,048 KB. Highest since start: 45%",
      ),
    ).toBeTruthy();
    expect(
      within(screen.getByTestId("bar-fast")).getByText(
        "100 KB free, 85 KB at the lowest. Safety floor: 64 KB",
      ),
    ).toBeTruthy();
    expect(
      within(screen.getByTestId("bar-recipes")).getByText(
        "555 KB of 784 KB. 5 recipes installed out of 8 possible",
      ),
    ).toBeTruthy();
    expect(within(screen.getByTestId("bar-storage")).getByText("148 KB of 7,964 KB")).toBeTruthy();
    expect(screen.getByText("Each recipe")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Hide details" }));
    expect(screen.queryByText("Each recipe")).toBeNull();
    expect(screen.queryByText("100 KB free, 85 KB at the lowest. Safety floor: 64 KB")).toBeNull();
  });

  it("shows one bar per recipe with its name, no version, hiding a limit of 0", async () => {
    await show(detailed, PLUGIN_LIST);
    fireEvent.click(screen.getByRole("button", { name: "Show details" }));
    const first = screen.getByTestId("script-bar-motion-light-script");
    expect(within(first).getByText("Motion light")).toBeTruthy();
    expect(first.textContent).not.toContain("1.0.0");
    expect(percentText("script-bar-motion-light-script")).toBe("49%");
    // No name in the plugins list: the id stands in.
    const second = screen.getByTestId("script-bar-second");
    expect(within(second).getByText("second")).toBeTruthy();
    expect(percentText("script-bar-second")).toBe("80%");
    expect(tone("script-bar-second")).toBe("warning");
    expect(screen.queryByTestId("script-bar-zero")).toBeNull();
  });

  it("shows a refused or failed recipe's state and reason in place of a bar", async () => {
    await show(detailed, PLUGIN_LIST);
    fireEvent.click(screen.getByRole("button", { name: "Show details" }));
    const refused = screen.getByTestId("script-broken");
    expect(refused.textContent).toContain("Refused");
    expect(refused.textContent).toContain("Invalid signature");
    expect(within(refused).queryByRole("progressbar")).toBeNull();
    const failed = screen.getByTestId("script-crashed");
    expect(failed.textContent).toContain("Failed");
    expect(failed.textContent).toContain("Script error: boom");
  });

  it("shows when the catalogue was read and why a read failed, at the foot of the detail", async () => {
    await show(detailed, PLUGIN_LIST);
    expect(screen.queryByTestId("catalogue-read")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Show details" }));
    expect(screen.getByTestId("catalogue-read").textContent).toContain("Recipe catalogue read:");
    expect(screen.getByTestId("catalogue-error").textContent).toBe(
      "The catalogue could not be read: no route to host",
    );
  });

  it("speaks French: Mémoire, Mémoire rapide, Recettes, Stockage, Tout va bien", async () => {
    vi.spyOn(navigator, "language", "get").mockReturnValue("fr-FR");
    const { setLanguage, detectLanguage } = await import("../../i18n");
    setLanguage(detectLanguage());
    try {
      await show(BOX);
      for (const label of ["Mémoire", "Mémoire rapide", "Recettes", "Stockage"]) {
        expect(screen.getByText(label)).toBeTruthy();
      }
      expect(screen.getByTestId("resources-badge").textContent).toBe("Tout va bien");
      expect(screen.getByRole("button", { name: "Voir le détail" })).toBeTruthy();
    } finally {
      setLanguage("en");
    }
  });

  it("names the active link: Ethernet with its speed, Wi-Fi, nothing on the Mac host", async () => {
    await show({ ...BOX, network: { link: "ethernet", speedMbps: 100 } });
    expect(screen.getByTestId("resources-network").textContent).toBe(
      "Network: Ethernet, 100 Mbit/s",
    );
    cleanup();
    await show({ ...BOX, network: { link: "ethernet" } });
    expect(screen.getByTestId("resources-network").textContent).toBe("Network: Ethernet");
    cleanup();
    await show({ ...BOX, network: { link: "wifi" } });
    expect(screen.getByTestId("resources-network").textContent).toBe("Network: Wi-Fi");
    cleanup();
    await show(BOX);
    expect(screen.queryByTestId("resources-network")).toBeNull();
  });

  it("names the active link in French", async () => {
    vi.spyOn(navigator, "language", "get").mockReturnValue("fr-FR");
    const { setLanguage, detectLanguage } = await import("../../i18n");
    setLanguage(detectLanguage());
    try {
      await show({ ...BOX, network: { link: "ethernet", speedMbps: 100 } });
      expect(screen.getByTestId("resources-network").textContent).toBe(
        "Réseau : Ethernet, 100 Mbit/s",
      );
    } finally {
      setLanguage("en");
    }
  });
});
