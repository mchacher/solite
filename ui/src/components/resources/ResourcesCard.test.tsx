import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Health, HealthDay, Resources, ScriptResource } from "../../api";
import { setLanguage } from "../../i18n";
import { mockApi, resetStores } from "../../test-utils";
import { percentOf, toneOf } from "./bars";
import { ResourcesCard } from "./ResourcesCard";

const RESOURCES = "GET /api/v1/system/resources";
const HEALTH = "GET /api/v1/system/health";
const PLUGINS = "GET /api/v1/plugins";

afterEach(() => {
  cleanup();
  resetStores();
  setLanguage("en");
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const nulls = () => Array<number | null>(48).fill(null);
/** 48 half hours, the last `values.length` of them measured. */
const tail = (...values: number[]) => [...nulls().slice(values.length), ...values];

const LIMITS: Health["limits"] = {
  internalKb: { warning: 80, error: 64 },
  psramKb: { warning: 615, error: 307 },
  lockMs: { warning: 20, error: 100 },
  rssiDbm: { warning: -70, error: -80 },
  downMin: { warning: 1, error: 5 },
};

const day = (date: string, extra: Partial<HealthDay> = {}): HealthDay => ({
  date,
  internalMinKb: 90,
  psramMinKb: 1700,
  lockMaxMs: 2.5,
  uptimeMin: 1440,
  restarts: [],
  incidents: 0,
  flashWrites: 3,
  link: { kind: "wifi", worstRssi: -62 },
  ...extra,
});

/** The box after a few days: today on top, a day off between the 4th and the 2nd. The fast memory
 * is at 72 KB free now (orange), went down to 60 KB (84 % used, red) in the day. */
const BOX_HEALTH: Health = {
  series: {
    internalKb: tail(88, 60, 72),
    psramKb: tail(1700, 1690, 1650),
    lockMs: tail(1.2, 25.4, 3),
    link: tail(-61, -64, -66),
  },
  step: "PT30M",
  from: "2026-12-05T10:30:00.000Z",
  linkKind: "wifi",
  limits: LIMITS,
  floors: { internalKb: 64, psramKb: 512, lockMs: 20, rssiDbm: -70 },
  days: [
    day("2026-12-05", {
      today: true,
      internalMinKb: 60,
      uptimeMin: 630,
      restarts: [{ reason: "power-on", count: 1 }],
    }),
    day("2026-12-04", {
      restarts: [
        { reason: "watchdog", count: 1 },
        { reason: "asked", count: 1 },
      ],
      incidents: 1,
    }),
    day("2026-12-02", { internalMinKb: 60, link: { kind: "wifi", worstRssi: -82 } }),
  ],
  verdict: { kind: "watch", signal: "internalDown", value: 9, days: 7 },
};

/** A box that just started: nothing measured, no day. */
const EMPTY_HEALTH: Health = {
  ...BOX_HEALTH,
  series: { internalKb: nulls(), psramKb: nulls(), lockMs: nulls(), link: nulls() },
  linkKind: null,
  days: [],
  verdict: { kind: "empty" },
};

/** Everything green: 100 KB free, 1700 KB, 3 ms, -66 dBm; stable. */
const GREEN_HEALTH: Health = {
  ...BOX_HEALTH,
  series: {
    internalKb: tail(100, 100, 100),
    psramKb: tail(1700, 1700, 1700),
    lockMs: tail(1, 2, 3),
    link: tail(-61, -64, -66),
  },
  days: [day("2026-12-05", { today: true })],
  verdict: { kind: "stable", days: 1 },
};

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

/** The box's figures: the fast memory 376 KB in all, the memory 2,048 KB, the recipes 62 %, the
 * storage 2 %, on Wi-Fi. */
const BOX_RES: Resources = {
  internal: { free: 73_728, minFree: 61_440, largestBlock: 40_000, total: 385_024 },
  psram: { free: 1_689_600, minFree: 1_600_000, total: 2_097_152, reserve: 524_288 },
  storage: { used: 20_000, total: 1_000_000 },
  runtime: { held: 620_000, limit: 1_000_000, recipes: 8 },
  scripts: [script("motion-light-script")],
  catalogue: { readAt: "2026-11-27T10:00:00.000Z", error: null },
  network: { link: "wifi" },
};

const FAIL = { status: 500, body: { error: "Internal error" } };
const SERVER_ERROR = "The server could not handle the request. Try again in a moment.";

interface Answers {
  resources?: Resources | "fail";
  health?: Health | "fail";
  plugins?: unknown[] | "fail";
}

/** The answers of the three routes (the box's by default), the card rendered and settled. */
async function show({ resources = BOX_RES, health = BOX_HEALTH, plugins = [] }: Answers = {}) {
  const api = mockApi({
    [RESOURCES]: resources === "fail" ? FAIL : { body: resources },
    [HEALTH]: health === "fail" ? FAIL : { body: health },
    [PLUGINS]: plugins === "fail" ? FAIL : { body: plugins },
  });
  render(<ResourcesCard />);
  await waitFor(() => {
    expect(api.count(RESOURCES)).toBe(1);
    expect(api.count(HEALTH)).toBe(1);
    expect(api.count(PLUGINS)).toBe(1);
  });
  await new Promise((resolve) => setTimeout(resolve, 30));
  return api;
}

const rect = (width: number) =>
  ({
    left: 0,
    width,
    top: 0,
    height: 32,
    right: width,
    bottom: 32,
    x: 0,
    y: 0,
    toJSON: () => ({}),
  }) as DOMRect;
const chartOf = (id: string, width = 300) => {
  const chart = within(screen.getByTestId(`health-row-${id}`)).getByRole("img");
  vi.spyOn(chart, "getBoundingClientRect").mockReturnValue(rect(width));
  return chart;
};

const button = (name: string) => screen.getByRole("button", { name });
const toMonth = () => fireEvent.click(button("30 days"));
const tone = (id: string) => screen.getByTestId(id).getAttribute("data-tone");
const badge = () => screen.queryByTestId("resources-badge")?.textContent ?? null;
const percentText = (id: string) =>
  within(screen.getByTestId(id))
    .getByText(/^\d+\s?%$/)
    .textContent?.replace(/\s/g, "");

describe("ResourcesCard (spec 113, R1)", () => {
  it("shows with the box's figures one card: badge, network, verdict, four lines, bars, closed buttons", async () => {
    await show();
    expect(screen.getAllByRole("heading", { level: 2 }).map((h) => h.textContent)).toEqual([
      "Resources",
    ]);
    expect(screen.queryByText("Health over time")).toBeNull();
    expect(badge()).toBe("Watch");
    expect(screen.getByTestId("resources-network").textContent).toBe("Network: Wi-Fi");
    expect(screen.getByTestId("health-verdict").textContent).toMatch(
      /^Watch: fast memory up 2\s?% in 7 days$/,
    );
    expect(screen.getByTestId("health-verdict").getAttribute("data-tone")).toBe("warning");
    expect(screen.getByRole("button", { name: "24 h" }).getAttribute("aria-pressed")).toBe("true");
    // The four lines, the memories in % used, each with its worst under its label.
    expect(screen.getByTestId("health-rows-day")).toBeTruthy();
    expect(screen.getByText("Fast memory, highest use")).toBeTruthy();
    expect(screen.getByText("Memory, highest use")).toBeTruthy();
    expect(screen.getByText("Responsiveness, longest wait")).toBeTruthy();
    expect(screen.getByText("Wi-Fi signal, weakest")).toBeTruthy();
    // 72 KB free of 376 KB: 80.9 % used, drawn in %, coloured orange from the free KB.
    expect(screen.getByTestId("health-value-internal").textContent).toMatch(/^81\s?%$/);
    expect(tone("health-row-internal")).toBe("warning");
    expect(screen.getByTestId("health-worst-internal").textContent).toMatch(/^worst: 84\s?%$/);
    expect(screen.getByTestId("health-worst-internal").className).toContain("text-error");
    expect(screen.getByTestId("health-worst-lock").textContent).toMatch(/^worst: 25\.4/);
    expect(tone("health-row-lock")).toBe("success");
    expect(tone("health-row-link")).toBe("success");
    expect(screen.getAllByTestId("health-floor")).toHaveLength(4);
    expect(screen.getByText("24 h ago")).toBeTruthy();
    expect(screen.getByText("Now")).toBeTruthy();
    // The two bars, with their figures.
    expect(percentText("bar-recipes")).toBe("62%");
    expect(percentText("bar-storage")).toBe("2%");
    expect(within(screen.getByTestId("bar-recipes")).getByText("605 KB of 977 KB")).toBeTruthy();
    expect(
      within(screen.getByTestId("bar-recipes")).getByText("1 recipe installed out of 8 possible"),
    ).toBeTruthy();
    expect(within(screen.getByTestId("bar-storage")).getByText("20 KB of 977 KB")).toBeTruthy();
    // The foot: two closed buttons, no panel.
    expect(button("Daily details").getAttribute("aria-expanded")).toBe("false");
    expect(button("Recipe details").getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByTestId("health-table")).toBeNull();
    expect(screen.queryByTestId("recipe-details")).toBeNull();
  });

  it("shows the half hour, its % and its free KB under the pointer, without a middle dot", async () => {
    await show();
    const chart = chartOf("internal");
    // Index 46 of 0..47 on a 300 px chart.
    fireEvent.pointerMove(chart, { clientX: 293.6 });
    const value = screen.getByTestId("health-value-internal");
    expect(value.textContent).toMatch(/84\s?%, 60\sKB free/);
    expect(value.textContent).not.toContain("·");
    expect(value.className).toContain("text-error");
    fireEvent.pointerLeave(chart);
    expect(value.textContent).toMatch(/^81\s?%$/);
    // The keyboard walks the half hours too; a line in its own unit shows its value only.
    fireEvent.keyDown(chart, { key: "ArrowLeft" });
    expect(value.textContent).toMatch(/84\s?%, 60\sKB free/);
    const lock = chartOf("lock", 470);
    fireEvent.pointerMove(lock, { clientX: 460 });
    const wait = screen.getByTestId("health-value-lock");
    expect(wait.textContent).toContain("25.4");
    expect(wait.className).toContain("text-warning-ink");
    fireEvent.pointerLeave(lock);
    expect(wait.textContent).not.toContain("25.4");
  });

  it("switches to 30 days: a point a day, the memories in %, the incident days marked, the badge unchanged", async () => {
    await show();
    expect(badge()).toBe("Watch");
    toMonth();
    expect(screen.getByRole("button", { name: "30 days" }).getAttribute("aria-pressed")).toBe(
      "true",
    );
    expect(screen.getByTestId("health-rows-month")).toBeTruthy();
    expect(screen.queryByTestId("health-rows-day")).toBeNull();
    // Today's fast memory went down to 60 KB free: 84 % used, red; the badge keeps the 24 h.
    expect(screen.getByTestId("health-value-internal").textContent).toMatch(/^84\s?%$/);
    expect(tone("health-row-internal")).toBe("error");
    expect(badge()).toBe("Watch");
    expect(screen.getByTestId("health-value-lock").textContent).toContain("2.5");
    expect(screen.getAllByTestId("health-mark")).toHaveLength(4);
    expect(screen.getByText("30 days ago")).toBeTruthy();
    // The 2nd is the 28th of 31 places (index 27).
    const chart = chartOf("internal");
    fireEvent.pointerMove(chart, { clientX: 270 });
    const value = screen.getByTestId("health-value-internal");
    expect(value.textContent).toContain("Dec 2, 2026");
    expect(value.textContent).toMatch(/84\s?%, 60\sKB free/);
    fireEvent.click(screen.getByRole("button", { name: "24 h" }));
    expect(screen.getByTestId("health-rows-day")).toBeTruthy();
    expect(badge()).toBe("Watch");
  });

  it("draws two recorded days over 30 days as two points at the right end of 31 places", async () => {
    await show({
      health: {
        ...BOX_HEALTH,
        days: [day("2026-12-05", { today: true }), day("2026-12-04", { internalMinKb: 90 })],
      },
    });
    toMonth();
    const path = within(screen.getByTestId("health-row-lock"))
      .getByRole("img")
      .querySelector("path")!
      .getAttribute("d")!;
    const xs = [...path.matchAll(/(-?[\d.]+),(-?[\d.]+)/g)].map((m) => Number(m[1]));
    // 288 units wide, 30 steps: the last two places are at 278.4 and 288.
    expect(xs).toHaveLength(2);
    expect(xs[0]).toBeCloseTo(278.4, 1);
    expect(xs[1]).toBe(288);
  });

  it("waits for the resources route before drawing the memories, never KB first then %", async () => {
    let release: () => void = () => {};
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    const api = mockApi({
      [RESOURCES]: async () => {
        await gate;
        return { body: BOX_RES };
      },
      [HEALTH]: { body: BOX_HEALTH },
      [PLUGINS]: { body: [] },
    });
    render(<ResourcesCard />);
    await waitFor(() => expect(api.count(HEALTH)).toBe(1));
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(screen.queryByTestId("health-row-internal")).toBeNull();
    expect(screen.queryByText("Fast memory, lowest")).toBeNull();
    release();
    expect(await screen.findByText("Fast memory, highest use")).toBeTruthy();
    expect(screen.queryByText("Fast memory, lowest")).toBeNull();
  });

  it("draws two half hours measured only: four lines of two points, no other text", async () => {
    await show({
      health: {
        ...BOX_HEALTH,
        series: {
          internalKb: tail(88, 72),
          psramKb: tail(1700, 1650),
          lockMs: tail(1.2, 3),
          link: tail(-61, -66),
        },
      },
    });
    expect(screen.queryByTestId("health-empty")).toBeNull();
    for (const id of ["internal", "psram", "lock", "link"]) {
      const path = within(screen.getByTestId(`health-row-${id}`))
        .getByRole("img")
        .querySelector("path")!
        .getAttribute("d")!;
      expect(path.match(/M/g)).toHaveLength(1);
      expect(path.match(/L/g)).toHaveLength(1);
      // Drawn at the right end of 48 places: the last at 288, the one before at 288 / 47 less.
      expect(path).toMatch(/L288,/);
    }
  });

  it("says it is collecting with nothing measured, the bars and Recipe details still there", async () => {
    await show({ health: EMPTY_HEALTH });
    expect(screen.getByTestId("health-empty").textContent).toBe(
      "Collecting: the first point in up to 30 minutes.",
    );
    expect(screen.queryByTestId("health-verdict")).toBeNull();
    expect(screen.queryByRole("button", { name: "Daily details" })).toBeNull();
    expect(screen.getByTestId("bar-recipes")).toBeTruthy();
    expect(screen.getByTestId("bar-storage")).toBeTruthy();
    expect(button("Recipe details")).toBeTruthy();
    toMonth();
    expect(screen.getByTestId("health-empty").textContent).toBe(
      "The first day closes at midnight.",
    );
  });

  it("opens the daily details: newest first, today on top, a missing day off, the memories in %", async () => {
    await show();
    fireEvent.click(button("Daily details"));
    expect(button("Hide daily details").getAttribute("aria-expanded")).toBe("true");
    const rows = within(screen.getByTestId("health-table")).getAllByRole("row");
    // The header, then the 5th (today), the 4th, the 3rd (off), the 2nd.
    expect(rows).toHaveLength(5);
    expect(rows[1]!.textContent).toContain("Today");
    expect(screen.getByTestId("health-day-2026-12-03").textContent).toContain("Off");
    const second = screen.getByTestId("health-day-2026-12-02");
    // 60 KB free of 376 KB is 84 % used; 1,700 KB of 2,048 KB is 17 %.
    expect(within(second).getByText(/^84\s?%$/).className).toContain("text-error");
    expect(within(second).getByText(/^17\s?%$/).className).toContain("text-success");
    expect(within(second).getByText("-82 dBm").className).toContain("text-error");
    expect(within(second).getByText("24 h")).toBeTruthy();
    // One incident: the restart cell is orange and names its reasons on a tap.
    const fourth = screen.getByTestId("health-day-2026-12-04");
    const restarts = within(fourth).getByRole("button");
    expect(restarts.textContent).toBe("2");
    expect(restarts.className).toContain("text-warning-ink");
    expect(restarts.getAttribute("title")).toContain("The watchdog restarted it (1)");
    fireEvent.click(restarts);
    expect(within(fourth).getByTestId("health-reasons").textContent).toContain("Restart asked (1)");
    fireEvent.click(button("Hide daily details"));
    expect(screen.queryByTestId("health-table")).toBeNull();
  });

  it("keeps the table's memory cells in KB free when a total is missing", async () => {
    await show({ resources: { ...BOX_RES, internal: { ...BOX_RES.internal!, total: undefined } } });
    fireEvent.click(button("Daily details"));
    const second = screen.getByTestId("health-day-2026-12-02");
    expect(within(second).getByText(/^60\sKB$/).className).toContain("text-error");
    expect(within(second).getByText(/^17\s?%$/)).toBeTruthy();
  });

  it("keeps a lost cable's minutes beside the Wi-Fi of the same day", async () => {
    await show({
      health: {
        ...BOX_HEALTH,
        days: [
          day("2026-12-05", {
            today: true,
            link: { kind: "wifi", worstRssi: -55, downMin: 2 },
            restarts: [{ reason: "cable-lost", count: 1 }],
          }),
        ],
      },
    });
    fireEvent.click(button("Daily details"));
    const today = screen.getByTestId("health-day-2026-12-05");
    const cell = within(today).getByText("-55 dBm, Ethernet 2 min down");
    expect(cell.className).toContain("text-warning-ink");
    expect(within(today).getByRole("button").getAttribute("title")).toBe(
      "The Ethernet cable was lost (1)",
    );
  });

  it("shows an Ethernet link's minutes down, and no floor for it", async () => {
    await show({
      health: {
        ...BOX_HEALTH,
        linkKind: "ethernet",
        series: { ...BOX_HEALTH.series, link: tail(0, 0, 2) },
      },
    });
    expect(screen.getByText("Ethernet, time down")).toBeTruthy();
    expect(screen.getByTestId("health-value-link").textContent).toBe("2 min down");
    expect(screen.getAllByTestId("health-floor")).toHaveLength(3);
  });

  it("opens Recipe details: a bar per recipe with its name, a refused one with its reason, the catalogue line", async () => {
    await show({
      resources: {
        ...BOX_RES,
        scripts: [
          script("motion-light-script"),
          script("second", { held: 200_000, limit: 250_000 }),
          script("zero", { limit: 0 }),
          script("broken", { state: "refused", reason: "Invalid signature", held: 0, limit: 0 }),
          script("crashed", { state: "failed", reason: "Script error: boom" }),
        ],
        catalogue: { readAt: "2026-11-27T10:00:00.000Z", error: "no route to host" },
      },
      plugins: [{ manifest: { id: "motion-light-script", name: "Motion light" } }],
    });
    expect(screen.queryByText("Each recipe")).toBeNull();
    fireEvent.click(button("Recipe details"));
    expect(button("Hide recipe details").getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByText("Each recipe")).toBeTruthy();
    const first = screen.getByTestId("script-bar-motion-light-script");
    expect(within(first).getByText("Motion light")).toBeTruthy();
    expect(first.textContent).not.toContain("1.0.0");
    expect(percentText("script-bar-motion-light-script")).toBe("49%");
    // No name in the plugins list: the id stands in. A limit of 0 shows no bar.
    expect(within(screen.getByTestId("script-bar-second")).getByText("second")).toBeTruthy();
    expect(percentText("script-bar-second")).toBe("80%");
    expect(tone("script-bar-second")).toBe("warning");
    expect(screen.queryByTestId("script-bar-zero")).toBeNull();
    const refused = screen.getByTestId("script-broken");
    expect(refused.textContent).toContain("Refused");
    expect(refused.textContent).toContain("Invalid signature");
    expect(within(refused).queryByRole("progressbar")).toBeNull();
    const failed = screen.getByTestId("script-crashed");
    expect(failed.textContent).toContain("Failed");
    expect(failed.textContent).toContain("Script error: boom");
    expect(screen.getByTestId("catalogue-read").textContent).toContain("Recipe catalogue read:");
    expect(screen.getByTestId("catalogue-error").textContent).toBe(
      "The catalogue could not be read: no route to host",
    );
    fireEvent.click(button("Hide recipe details"));
    expect(screen.queryByTestId("recipe-details")).toBeNull();
  });

  it("shows a recipe's id when the plugins list cannot be read", async () => {
    await show({ plugins: "fail" });
    fireEvent.click(button("Recipe details"));
    expect(
      within(screen.getByTestId("script-bar-motion-light-script")).getByText("motion-light-script"),
    ).toBeTruthy();
  });

  it("has no Recipes bar without a script recipe, and says so in Recipe details with the catalogue", async () => {
    await show({ resources: { ...BOX_RES, runtime: undefined, scripts: [] } });
    expect(screen.queryByTestId("bar-recipes")).toBeNull();
    expect(screen.getByTestId("bar-storage")).toBeTruthy();
    fireEvent.click(button("Recipe details"));
    expect(screen.getByText("No script recipe.")).toBeTruthy();
    expect(screen.getByTestId("catalogue-read")).toBeTruthy();
  });

  it("opens both panels independently, Daily details first", async () => {
    await show();
    fireEvent.click(button("Recipe details"));
    fireEvent.click(button("Daily details"));
    const table = screen.getByTestId("health-table");
    const recipes = screen.getByTestId("recipe-details");
    expect(table.compareDocumentPosition(recipes) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    fireEvent.click(button("Hide daily details"));
    expect(screen.queryByTestId("health-table")).toBeNull();
    expect(screen.getByTestId("recipe-details")).toBeTruthy();
    fireEvent.click(button("Daily details"));
    fireEvent.click(button("Hide recipe details"));
    expect(screen.getByTestId("health-table")).toBeTruthy();
    expect(screen.queryByTestId("recipe-details")).toBeNull();
  });

  it("keeps the table inside the card on a phone: it scrolls on its own", async () => {
    vi.stubGlobal("innerWidth", 375);
    await show();
    fireEvent.click(button("Daily details"));
    const wrapper = screen.getByTestId("health-table");
    expect(wrapper.className).toContain("overflow-x-auto");
    expect(within(wrapper).getByRole("table").className).toContain("min-w-[560px]");
    expect(wrapper.contains(screen.getByTestId("health-verdict"))).toBe(false);
    expect(wrapper.contains(screen.getByTestId("health-row-internal"))).toBe(false);
  });
});

describe("ResourcesCard, the verdict (carried from spec 112)", () => {
  it("gives a stable verdict, and a watch in orange", async () => {
    await show({ health: { ...BOX_HEALTH, verdict: { kind: "stable", days: 7 } } });
    expect(screen.getByTestId("health-verdict").textContent).toBe("Stable over the last 7 days");
    expect(screen.getByTestId("health-verdict").getAttribute("data-tone")).toBe("success");
    cleanup();
    await show({
      health: { ...BOX_HEALTH, verdict: { kind: "watch", signal: "restarts", value: 1, days: 1 } },
    });
    expect(screen.getByTestId("health-verdict").textContent).toBe(
      "Watch: 1 restart after an incident",
    );
  });

  it("gives the fast memory's fall and the memory's low in %", async () => {
    await show({
      health: {
        ...BOX_HEALTH,
        verdict: { kind: "watch", signal: "internalLow", value: 60, days: 3 },
      },
    });
    expect(screen.getByTestId("health-verdict").textContent).toMatch(
      /^Watch: fast memory used up to 84\s?%$/,
    );
    cleanup();
    await show({
      health: {
        ...BOX_HEALTH,
        verdict: { kind: "watch", signal: "psramLow", value: 250, days: 3 },
      },
    });
    expect(screen.getByTestId("health-verdict").textContent).toMatch(
      /^Watch: memory used up to 88\s?%$/,
    );
  });
});

describe("ResourcesCard, the platforms and the failures (spec 113, R3)", () => {
  it("on the Mac shows no memory line and no Storage bar, the wait line and the Recipes bar", async () => {
    await show({
      resources: {
        ...BOX_RES,
        internal: null,
        psram: null,
        storage: { used: 2048, total: null },
        network: undefined,
      },
      health: {
        ...EMPTY_HEALTH,
        series: { ...EMPTY_HEALTH.series, lockMs: tail(0.4) },
        days: [
          day("2026-12-05", {
            today: true,
            internalMinKb: null,
            psramMinKb: null,
            flashWrites: null,
            link: null,
          }),
        ],
        limits: { ...LIMITS, psramKb: null },
        verdict: { kind: "stable", days: 1 },
      },
    });
    expect(screen.getByTestId("health-row-lock")).toBeTruthy();
    expect(screen.queryByTestId("health-row-internal")).toBeNull();
    expect(screen.queryByTestId("health-row-psram")).toBeNull();
    expect(screen.queryByTestId("health-row-link")).toBeNull();
    expect(screen.queryByTestId("bar-storage")).toBeNull();
    expect(screen.getByTestId("bar-recipes")).toBeTruthy();
    expect(screen.queryByTestId("resources-network")).toBeNull();
    expect(screen.getByTestId("health-verdict").textContent).toBe("Stable today");
  });

  it("keeps the fast memory in KB free without its total, the memory in %", async () => {
    await show({ resources: { ...BOX_RES, internal: { ...BOX_RES.internal!, total: undefined } } });
    expect(screen.getByText("Fast memory, lowest")).toBeTruthy();
    expect(screen.getByTestId("health-value-internal").textContent).toMatch(/^72\sKB$/);
    expect(screen.getByText("Memory, highest use")).toBeTruthy();
  });

  it("when health fails: the error, the network line, the bars and Recipe details, no line", async () => {
    await show({ health: "fail" });
    expect(screen.getByText(SERVER_ERROR)).toBeTruthy();
    expect(screen.queryByRole("group", { name: "Period" })).toBeNull();
    expect(screen.queryByTestId("health-rows-day")).toBeNull();
    expect(screen.queryByTestId("health-empty")).toBeNull();
    expect(screen.queryByRole("button", { name: "Daily details" })).toBeNull();
    expect(screen.getByTestId("resources-network")).toBeTruthy();
    expect(screen.getByTestId("bar-recipes")).toBeTruthy();
    expect(badge()).toBe("All good");
    fireEvent.click(button("Recipe details"));
    expect(screen.getByTestId("recipe-details")).toBeTruthy();
  });

  it("when resources fails: the error, the lines and the verdict in KB free, no bars, no network, no Recipe details", async () => {
    await show({ resources: "fail" });
    expect(screen.getByText(SERVER_ERROR)).toBeTruthy();
    expect(screen.queryByTestId("resources-network")).toBeNull();
    expect(screen.queryByTestId("bar-recipes")).toBeNull();
    expect(screen.queryByTestId("bar-storage")).toBeNull();
    expect(screen.queryByRole("button", { name: "Recipe details" })).toBeNull();
    expect(screen.getByText("Fast memory, lowest")).toBeTruthy();
    expect(screen.getByText("Memory, lowest")).toBeTruthy();
    expect(screen.getByTestId("health-verdict").textContent).toBe(
      "Watch: fast memory down 9 KB in 7 days",
    );
    // The badge from the verdict and the lines.
    expect(badge()).toBe("Watch");
    expect(button("Daily details")).toBeTruthy();
  });

  it("when both fail: the title and one error line, nothing else, no badge", async () => {
    await show({ resources: "fail", health: "fail" });
    expect(screen.getAllByText(SERVER_ERROR)).toHaveLength(1);
    expect(screen.getByRole("heading", { level: 2, name: "Resources" })).toBeTruthy();
    expect(badge()).toBeNull();
    expect(screen.queryByRole("button")).toBeNull();
    expect(screen.queryByRole("progressbar")).toBeNull();
    expect(screen.queryByRole("img")).toBeNull();
  });

  it("has no badge when there is nothing to colour: no figure, nothing measured, no recipe", async () => {
    await show({
      resources: {
        internal: null,
        psram: null,
        storage: { used: 2048, total: null },
        scripts: [],
        catalogue: { readAt: null, error: null },
      },
      health: EMPTY_HEALTH,
    });
    expect(badge()).toBeNull();
    expect(screen.queryByRole("progressbar")).toBeNull();
  });
});

describe("ResourcesCard, the badge (spec 113, R4)", () => {
  it("is All good for a stable verdict, green lines and green bars", async () => {
    await show({ health: GREEN_HEALTH });
    expect(badge()).toBe("All good");
  });

  it("is Critical for a red last value, a red bar or two incidents in a day", async () => {
    await show({
      health: { ...GREEN_HEALTH, series: { ...GREEN_HEALTH.series, lockMs: tail(1, 2, 150) } },
    });
    expect(badge()).toBe("Critical");
    cleanup();
    await show({
      health: GREEN_HEALTH,
      resources: { ...BOX_RES, storage: { used: 8501, total: 10_000 } },
    });
    expect(badge()).toBe("Critical");
    cleanup();
    await show({
      health: {
        ...GREEN_HEALTH,
        verdict: { kind: "watch", signal: "restarts", value: 2, days: 1 },
        days: [day("2026-12-05", { today: true, incidents: 2 })],
      },
    });
    expect(badge()).toBe("Critical");
    cleanup();
    // One incident on each of two days: the verdict's value is 2, but no day has two: Watch.
    await show({
      health: {
        ...GREEN_HEALTH,
        verdict: { kind: "watch", signal: "restarts", value: 2, days: 2 },
        days: [
          day("2026-12-05", { today: true, incidents: 1 }),
          day("2026-12-04", { incidents: 1 }),
        ],
      },
    });
    expect(badge()).toBe("Watch");
  });

  it("is Watch for a weak Wi-Fi, which the bars' badge did not count", async () => {
    await show({
      health: { ...GREEN_HEALTH, series: { ...GREEN_HEALTH.series, link: tail(-61, -64, -75) } },
    });
    expect(badge()).toBe("Watch");
  });

  it("gives the worst colour of the bars shown", async () => {
    await show({
      health: GREEN_HEALTH,
      resources: { ...BOX_RES, runtime: { held: 800_000, limit: 1_000_000, recipes: 8 } },
    });
    expect(tone("bar-recipes")).toBe("warning");
    expect(badge()).toBe("Watch");
  });
});

describe("ResourcesCard, the bars (carried from spec 068)", () => {
  const storage = (used: number): Resources => ({
    ...BOX_RES,
    internal: null,
    psram: null,
    runtime: undefined,
    storage: { used, total: 10_000 },
  });

  it("is green below 70 %, orange from 70 % to 85 % included, red above, by the exact value", async () => {
    expect(toneOf(69.6)).toBe("success");
    expect(toneOf(70)).toBe("warning");
    expect(toneOf(85)).toBe("warning");
    expect(toneOf(85.01)).toBe("error");
    await show({ resources: storage(6960), health: GREEN_HEALTH });
    expect(tone("bar-storage")).toBe("success");
    expect(percentText("bar-storage")).toBe("70%");
    cleanup();
    await show({ resources: storage(7000), health: GREEN_HEALTH });
    expect(tone("bar-storage")).toBe("warning");
    cleanup();
    await show({ resources: storage(8500), health: GREEN_HEALTH });
    expect(tone("bar-storage")).toBe("warning");
    cleanup();
    await show({ resources: storage(8501), health: GREEN_HEALTH });
    expect(tone("bar-storage")).toBe("error");
  });

  it("hides the bar of a total or a limit of 0, or without a figure", async () => {
    await show({
      resources: {
        ...BOX_RES,
        storage: { used: 10, total: 0 },
        runtime: { held: 10, limit: 0, recipes: 8 },
      },
    });
    expect(screen.queryByTestId("bar-recipes")).toBeNull();
    expect(screen.queryByTestId("bar-storage")).toBeNull();
  });

  it("holds a % between 0 and 100: a total of 0, a used figure above the total", async () => {
    expect(percentOf(5, 0)).toBeNull();
    expect(percentOf(5, null)).toBeNull();
    expect(percentOf(150, 100)).toBe(100);
    expect(percentOf(-5, 100)).toBe(0);
    await show({ resources: storage(20_000), health: GREEN_HEALTH });
    expect(
      within(screen.getByTestId("bar-storage"))
        .getByRole("progressbar")
        .getAttribute("aria-valuenow"),
    ).toBe("100");
    expect(tone("bar-storage")).toBe("error");
  });
});

describe("ResourcesCard, the fast memory's colour (carried from spec 069)", () => {
  it("is green from 80 KB free, orange from 64 KB, red under it, whatever its %", async () => {
    for (const [free, expected] of [
      [97, "success"],
      [80, "success"],
      [79, "warning"],
      [64, "warning"],
      [63, "error"],
    ] as const) {
      await show({
        health: { ...GREEN_HEALTH, series: { ...GREEN_HEALTH.series, internalKb: tail(free) } },
      });
      expect(tone("health-row-internal")).toBe(expected);
      cleanup();
    }
  });
});

describe("ResourcesCard, the network line (carried from spec 109)", () => {
  it("names the active link: Ethernet with its speed, Wi-Fi, nothing on the Mac host", async () => {
    await show({ resources: { ...BOX_RES, network: { link: "ethernet", speedMbps: 100 } } });
    expect(screen.getByTestId("resources-network").textContent).toBe(
      "Network: Ethernet, 100 Mbit/s",
    );
    cleanup();
    await show({ resources: { ...BOX_RES, network: { link: "ethernet" } } });
    expect(screen.getByTestId("resources-network").textContent).toBe("Network: Ethernet");
    cleanup();
    await show();
    expect(screen.getByTestId("resources-network").textContent).toBe("Network: Wi-Fi");
    cleanup();
    await show({ resources: { ...BOX_RES, network: undefined } });
    expect(screen.queryByTestId("resources-network")).toBeNull();
  });
});

const RADIO_OK: NonNullable<Resources["radio"]> = {
  lastMessageAt: null,
  perHour: 85,
  devices: 3,
  silentAfterMin: 10,
  silent: false,
};
const zigbee = () => screen.getByTestId("resources-zigbee");
const secondsAgo = (s: number) => new Date(Date.now() - s * 1000).toISOString();

describe("ResourcesCard, the Zigbee line (spec 114, R3)", () => {
  it("says when the radio last heard a device and how many in the hour", async () => {
    await show({
      health: GREEN_HEALTH,
      resources: { ...BOX_RES, radio: { ...RADIO_OK, lastMessageAt: secondsAgo(12) } },
    });
    expect(zigbee().textContent).toMatch(/^Zigbee: last message 1\d\ss ago, 85 in the last hour$/);
    expect(zigbee().getAttribute("data-tone")).toBeNull();
    expect(zigbee().className).toContain("text-text-secondary");
    expect(badge()).toBe("All good");
  });

  it("says no message since the start", async () => {
    await show({ health: GREEN_HEALTH, resources: { ...BOX_RES, radio: RADIO_OK } });
    expect(zigbee().textContent).toBe("Zigbee: no message since the start");
    expect(zigbee().className).not.toContain("text-warning-ink");
    expect(badge()).toBe("All good");
  });

  it("says no device paired, never orange", async () => {
    await show({
      health: GREEN_HEALTH,
      resources: {
        ...BOX_RES,
        radio: { ...RADIO_OK, devices: 0, perHour: 0, silentAfterMin: null },
      },
    });
    expect(zigbee().textContent).toBe("Zigbee: no device paired");
    expect(zigbee().className).not.toContain("text-warning-ink");
    expect(badge()).toBe("All good");
  });

  it("is orange with the same words when silent, and the badge is Watch", async () => {
    await show({
      health: GREEN_HEALTH,
      resources: {
        ...BOX_RES,
        radio: { ...RADIO_OK, lastMessageAt: secondsAgo(1200), perHour: 0, silent: true },
      },
    });
    expect(zigbee().textContent).toMatch(/^Zigbee: last message 20\smin ago, 0 in the last hour$/);
    expect(zigbee().className).toContain("text-warning-ink");
    expect(badge()).toBe("Watch");
  });

  it("has no line without the radio field", async () => {
    await show({ health: GREEN_HEALTH });
    expect(screen.queryByTestId("resources-zigbee")).toBeNull();
    expect(badge()).toBe("All good");
  });

  it("speaks French", async () => {
    setLanguage("fr");
    await show({
      health: GREEN_HEALTH,
      resources: { ...BOX_RES, radio: { ...RADIO_OK, lastMessageAt: secondsAgo(125) } },
    });
    expect(zigbee().textContent).toMatch(
      /^Zigbee : dernier message il y a 2.*, 85 sur la dernière heure$/,
    );
    cleanup();
    await show({ health: GREEN_HEALTH, resources: { ...BOX_RES, radio: RADIO_OK } });
    expect(zigbee().textContent).toBe("Zigbee : aucun message depuis le démarrage");
    cleanup();
    await show({
      health: GREEN_HEALTH,
      resources: { ...BOX_RES, radio: { ...RADIO_OK, devices: 0, silentAfterMin: null } },
    });
    expect(zigbee().textContent).toBe("Zigbee : aucun appareil appairé");
  });
});

describe("ResourcesCard in French", () => {
  it("speaks French: the title, the lines, the worst, the buttons, the badge, the network", async () => {
    setLanguage("fr");
    await show({ resources: { ...BOX_RES, network: { link: "ethernet", speedMbps: 100 } } });
    expect(screen.getByRole("heading", { level: 2, name: "Ressources" })).toBeTruthy();
    expect(screen.getByText("Mémoire rapide, au plus haut")).toBeTruthy();
    expect(screen.getByText("Mémoire, au plus haut")).toBeTruthy();
    expect(screen.getByTestId("health-worst-internal").textContent).toMatch(/^pire : 84\s%$/);
    expect(screen.getByTestId("health-verdict").textContent).toMatch(
      /^À surveiller : mémoire rapide en hausse de 2\s%/,
    );
    expect(screen.getByTestId("resources-badge").textContent).toBe("À surveiller");
    expect(screen.getByTestId("resources-network").textContent).toBe(
      "Réseau : Ethernet, 100 Mbit/s",
    );
    expect(screen.getByRole("button", { name: "30 jours" })).toBeTruthy();
    expect(screen.getByText("Recettes")).toBeTruthy();
    expect(screen.getByText("Stockage")).toBeTruthy();
    expect(button("Détails par jour")).toBeTruthy();
    fireEvent.click(button("Détail des recettes"));
    expect(button("Masquer le détail des recettes")).toBeTruthy();
    fireEvent.pointerMove(chartOf("internal"), { clientX: 293.6 });
    expect(screen.getByTestId("health-value-internal").textContent).toMatch(/84\s%, 60\sKo libres/);
    fireEvent.click(button("Détails par jour"));
    expect(screen.getByTestId("health-day-2026-12-03").textContent).toContain("Éteint");
    expect(screen.getByText("Aujourd'hui")).toBeTruthy();
  });
});

describe("ResourcesCard: the home's files", () => {
  const faults = () => screen.queryByTestId("resources-save-failure");
  const aside = () => screen.queryByTestId("resources-set-aside");

  it("says nothing while every file is saved and none was set aside", async () => {
    await show({ health: GREEN_HEALTH });
    expect(faults()).toBeNull();
    expect(aside()).toBeNull();
    expect(badge()).toBe("All good");
  });

  it("says a save that fails and the files set aside, in both languages", async () => {
    const resources: Resources = {
      ...BOX_RES,
      saveFailure: { file: "zones.json", at: "2026-12-05T10:30:00.000Z" },
      setAside: ["recipes.json", "modes.json"],
    };
    await show({ health: GREEN_HEALTH, resources });
    expect(faults()?.textContent).toMatch(/^Saving zones\.json fails since /);
    expect(aside()?.textContent).toBe(
      "Damaged and set aside, started empty: recipes.json, modes.json",
    );
    expect(badge()).toBe("Critical");
    cleanup();
    setLanguage("fr");
    await show({ health: GREEN_HEALTH, resources });
    expect(faults()?.textContent).toMatch(/^L'enregistrement de zones\.json échoue depuis /);
    expect(aside()?.textContent).toBe(
      "Abîmés et mis de côté, repartis à vide : recipes.json, modes.json",
    );
  });
});
