import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Health, HealthDay } from "../../api";
import { setLanguage } from "../../i18n";
import { mockApi, resetStores } from "../../test-utils";
import {
  HealthTrendsCard,
  incidentsTone,
  tableRows,
  toneHigher,
  toneLower,
} from "./HealthTrendsCard";

const HEALTH = "GET /api/v1/system/health";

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

/** The box after a few days: today on top, a day off between the 4th and the 2nd. */
const BOX: Health = {
  series: {
    internalKb: tail(88, 84, 72),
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
      internalMinKb: 72,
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
  verdict: { kind: "watch", signal: "internalLow", value: 60, days: 3 },
};

/** A box that just started: nothing measured, no day. */
const EMPTY: Health = {
  ...BOX,
  series: { internalKb: nulls(), psramKb: nulls(), lockMs: nulls(), link: nulls() },
  linkKind: null,
  days: [],
  verdict: { kind: "empty" },
};

async function show(health: Health) {
  mockApi({ [HEALTH]: { body: health } });
  render(<HealthTrendsCard />);
  await waitFor(() =>
    expect(
      screen.queryByTestId("health-verdict") ?? screen.queryByTestId("health-first-day"),
    ).toBeTruthy(),
  );
}

describe("HealthTrendsCard (spec 112, R4)", () => {
  it("shows the four rows with today's value, the floor and the tone of the last point", async () => {
    await show(BOX);
    expect(screen.getByRole("heading", { level: 2, name: "Health over time" })).toBeTruthy();
    for (const id of ["internal", "psram", "lock", "link"]) {
      expect(screen.getByTestId(`health-row-${id}`)).toBeTruthy();
    }
    // The last point: 72 KB (orange, under 80), 3 ms (green), -66 dBm (green).
    expect(screen.getByTestId("health-value-internal").textContent).toContain("72");
    expect(screen.getByTestId("health-row-internal").getAttribute("data-tone")).toBe("warning");
    expect(screen.getByTestId("health-row-lock").getAttribute("data-tone")).toBe("success");
    expect(screen.getByTestId("health-row-link").getAttribute("data-tone")).toBe("success");
    // Each row with a floor draws it dashed.
    expect(screen.getAllByTestId("health-floor")).toHaveLength(4);
  });

  it("shows the half hour and its value under the pointer, and today's again when it leaves", async () => {
    await show(BOX);
    const row = screen.getByTestId("health-row-lock");
    const chart = within(row).getByRole("img");
    vi.spyOn(chart, "getBoundingClientRect").mockReturnValue({
      left: 0,
      width: 470,
      top: 0,
      height: 32,
      right: 470,
      bottom: 32,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    } as DOMRect);
    // Index 46 of 0..47 on a 470 px chart: x = 460.
    fireEvent.pointerMove(chart, { clientX: 460 });
    const value = screen.getByTestId("health-value-lock");
    expect(value.textContent).toContain("25.4");
    expect(value.className).toContain("text-warning-ink");
    fireEvent.pointerLeave(chart);
    expect(value.textContent).not.toContain("25.4");
    expect(value.textContent).toContain("3");
    // The keyboard walks the half hours too.
    fireEvent.keyDown(chart, { key: "ArrowLeft" });
    expect(value.textContent).toContain("25.4");
  });

  it("lists the days newest first, today on top, a missing day as off, cells coloured", async () => {
    await show(BOX);
    const rows = within(screen.getByTestId("health-table")).getAllByRole("row");
    // The header, then the 5th (today), the 4th, the 3rd (off), the 2nd.
    expect(rows).toHaveLength(5);
    expect(rows[1]!.textContent).toContain("Today");
    expect(screen.getByTestId("health-day-2026-12-03").textContent).toContain("Off");
    const second = screen.getByTestId("health-day-2026-12-02");
    expect(within(second).getByText("60 KB").className).toContain("text-error");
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
  });

  it("gives the verdict above the table", async () => {
    await show(BOX);
    const verdict = screen.getByTestId("health-verdict");
    expect(verdict.textContent).toBe("Watch: fast memory down to 60 KB");
    expect(verdict.getAttribute("data-tone")).toBe("warning");
    cleanup();
    await show({ ...BOX, verdict: { kind: "stable", days: 7 } });
    expect(screen.getByTestId("health-verdict").textContent).toBe("Stable over the last 7 days");
    cleanup();
    await show({
      ...BOX,
      verdict: { kind: "watch", signal: "internalDown", value: 9, days: 7 },
    });
    expect(screen.getByTestId("health-verdict").textContent).toBe(
      "Watch: fast memory down 9 KB in 7 days",
    );
  });

  it("says it is collecting and when the first day closes, with nothing measured", async () => {
    await show(EMPTY);
    expect(screen.getByTestId("health-collecting").textContent).toBe(
      "Collecting: the first point in up to 30 minutes.",
    );
    expect(screen.getByTestId("health-first-day").textContent).toBe(
      "The first day closes at midnight.",
    );
    expect(screen.queryByTestId("health-table")).toBeNull();
    expect(screen.queryByTestId("health-verdict")).toBeNull();
  });

  it("on the Mac shows only the rows it measures, and today alone waits for midnight", async () => {
    await show({
      ...EMPTY,
      series: { ...EMPTY.series, lockMs: tail(0.4) },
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
    });
    expect(screen.getByTestId("health-row-lock")).toBeTruthy();
    expect(screen.queryByTestId("health-row-internal")).toBeNull();
    expect(screen.queryByTestId("health-row-link")).toBeNull();
    expect(screen.getByTestId("health-verdict").textContent).toBe("Stable today");
    expect(screen.getByTestId("health-first-day")).toBeTruthy();
  });

  it("keeps the table inside the card on a phone: it scrolls on its own", async () => {
    vi.stubGlobal("innerWidth", 375);
    await show(BOX);
    const wrapper = screen.getByTestId("health-table");
    expect(wrapper.className).toContain("overflow-x-auto");
    const table = within(wrapper).getByRole("table");
    expect(table.className).toContain("min-w-[560px]");
    // The verdict and the rows stay outside the scrolling part.
    expect(wrapper.contains(screen.getByTestId("health-verdict"))).toBe(false);
    expect(wrapper.contains(screen.getByTestId("health-row-internal"))).toBe(false);
  });

  it("speaks French", async () => {
    setLanguage("fr");
    await show(BOX);
    expect(screen.getByRole("heading", { level: 2, name: "Santé dans le temps" })).toBeTruthy();
    expect(screen.getByTestId("health-verdict").textContent).toBe(
      "À surveiller : mémoire rapide descendue à 60 Ko",
    );
    expect(screen.getByTestId("health-day-2026-12-03").textContent).toContain("Éteint");
    expect(screen.getByText("Aujourd'hui")).toBeTruthy();
  });

  it("shows an error when the route fails, and no row or table", async () => {
    mockApi({ [HEALTH]: { status: 500, body: { error: "Internal error" } } });
    render(<HealthTrendsCard />);
    expect(await screen.findByText(/could not handle the request/)).toBeTruthy();
    expect(screen.queryByTestId("health-table")).toBeNull();
    expect(screen.queryByTestId("health-collecting")).toBeNull();
  });
});

describe("the health colours", () => {
  it("are those of the limits, at their edges", () => {
    const internal = LIMITS.internalKb;
    expect(toneLower(80, internal)).toBe("success");
    expect(toneLower(79, internal)).toBe("warning");
    expect(toneLower(64, internal)).toBe("warning");
    expect(toneLower(63, internal)).toBe("error");
    expect(toneLower(null, internal)).toBeNull();
    expect(toneLower(500, null)).toBeNull();
    const lock = LIMITS.lockMs;
    expect(toneHigher(19.9, lock)).toBe("success");
    expect(toneHigher(20, lock)).toBe("warning");
    expect(toneHigher(100, lock)).toBe("warning");
    expect(toneHigher(100.1, lock)).toBe("error");
    expect(incidentsTone(0)).toBe("success");
    expect(incidentsTone(1)).toBe("warning");
    expect(incidentsTone(2)).toBe("error");
  });

  it("the table's rows fill the days off between the newest and the oldest, 31 at most", () => {
    expect(tableRows([])).toEqual([]);
    const rows = tableRows([day("2026-12-05"), day("2026-12-01")]);
    expect(rows.map((r) => ("off" in r ? `off ${r.off}` : r.day.date))).toEqual([
      "2026-12-05",
      "off 2026-12-04",
      "off 2026-12-03",
      "off 2026-12-02",
      "2026-12-01",
    ]);
    expect(tableRows([day("2026-12-31"), day("2026-10-01")])).toHaveLength(31);
  });
});
