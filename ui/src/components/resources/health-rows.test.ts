import { afterEach, describe, expect, it } from "vitest";
import type { Health, HealthDay } from "../../api";
import { setLanguage, t } from "../../i18n";
import { formatPercent } from "../../lib/format";
import {
  buildRows,
  fittedScale,
  incidentsTone,
  lastTones,
  monthPlaces,
  tableRows,
  toneHigher,
  toneLower,
  usedPercent,
  verdictText,
  verdictTone,
  worstOf,
  type Totals,
  worstTone,
} from "./health-rows";

afterEach(() => setLanguage("en"));

const nulls = () => Array<number | null>(48).fill(null);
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

const HEALTH: Health = {
  series: {
    internalKb: tail(100, 60, 80),
    psramKb: tail(1700, 1650),
    lockMs: tail(1.2, 25.4, 3),
    link: tail(-61, -64, -66),
  },
  step: "PT30M",
  from: "2026-12-05T10:30:00.000Z",
  linkKind: "wifi",
  limits: LIMITS,
  floors: { internalKb: 64, psramKb: 512, lockMs: 20, rssiDbm: -70 },
  days: [day("2026-12-05", { today: true })],
  verdict: { kind: "stable", days: 1 },
};

const TOTAL = 385_024; // 376 KB
const TOTALS = { internal: TOTAL, psram: 2_097_152 };
const rowsOf = (totals: Totals = TOTALS, health = HEALTH) =>
  buildRows(health, totals, "day", t, monthPlaces(health.days));
const row = (id: string, rows = rowsOf()) => rows.find((r) => r.id === id)!;

describe("usedPercent (spec 113, R2)", () => {
  it("turns the free KB of a total into a % used", () => {
    expect(usedPercent(94, TOTAL)).toBe(75);
    expect(formatPercent(usedPercent(94, TOTAL))).toMatch(/^75\s?%$/);
  });

  it("is held between 0 and 100, and null without a figure or a total", () => {
    expect(usedPercent(1000, TOTAL)).toBe(0);
    expect(usedPercent(0, TOTAL)).toBe(100);
    expect(usedPercent(94, 0)).toBeNull();
    expect(usedPercent(94, null)).toBeNull();
    expect(usedPercent(94, undefined)).toBeNull();
    expect(usedPercent(null, TOTAL)).toBeNull();
  });
});

describe("a memory row (spec 113, R2)", () => {
  it("with a total: the % series, the floor in %, the tone from the free KB", () => {
    const internal = row("internal");
    expect(internal.label).toBe("Fast memory, highest use");
    // 100 KB free is 73.4 %; 80 KB free is 78.7 % used: green, the limit is on the free KB.
    expect(internal.values.at(-3)).toBeCloseTo(100 * (1 - 100 / 376), 5);
    expect(internal.values.at(-1)).toBeCloseTo(100 * (1 - 80 / 376), 5);
    expect(internal.values.at(-1)!).toBeLessThan(79);
    expect(internal.raw.at(-1)).toBe(80);
    expect(internal.tone(internal.raw.at(-1)!)).toBe("success");
    expect(internal.tone(79)).toBe("warning");
    expect(internal.floor).toBeCloseTo(100 * (1 - 64 / 376), 5);
    expect(internal.text(47, false)).toMatch(/^79\s?%$/);
    expect(internal.text(47, true)).toMatch(/^79\s?%, 80\sKB free$/);
    // The scale is fitted around the points and the floor, at least 10 wide.
    expect(internal.scale!.max - internal.scale!.min).toBeGreaterThanOrEqual(10);
  });

  it("without a total: the KB series, spec 112's label and floor", () => {
    const internal = row("internal", rowsOf({ internal: null, psram: TOTALS.psram }));
    expect(internal.label).toBe("Fast memory, lowest");
    expect(internal.values).toEqual(HEALTH.series.internalKb);
    expect(internal.floor).toBe(64);
    expect(internal.scale).toBeNull();
    expect(internal.text(47, true)).toMatch(/^80\sKB$/);
    // The other memory keeps its %.
    expect(row("psram", rowsOf({ internal: null, psram: TOTALS.psram })).label).toBe(
      "Memory, highest use",
    );
  });
});

describe("the worst of a period", () => {
  it("is the highest % of a memory, the longest wait, the weakest RSSI, the most minutes down", () => {
    const rows = rowsOf();
    // 60 KB free is the lowest: 84 % used, red (under 64 KB).
    const memory = worstOf(row("internal", rows))!;
    expect(memory.text).toMatch(/^84\s?%$/);
    expect(memory.tone).toBe("error");
    expect(worstOf(row("lock", rows))).toEqual({
      text: expect.stringMatching(/25\.4/),
      tone: "warning",
    });
    expect(worstOf(row("link", rows))!.text).toMatch(/-66/);
    const down = buildRows(
      { ...HEALTH, linkKind: "ethernet", series: { ...HEALTH.series, link: tail(0, 4, 1) } },
      TOTALS,
      "day",
      t,
      [],
    ).find((r) => r.id === "link")!;
    expect(worstOf(down)!.text).toBe("4 min down");
    expect(worstOf(down)!.tone).toBe("warning");
  });

  it("is none while the line has no point", () => {
    const empty = rowsOf(TOTALS, { ...HEALTH, series: { ...HEALTH.series, lockMs: nulls() } });
    expect(worstOf(row("lock", empty))).toBeNull();
  });
});

describe("the badge's tones (spec 113, R4)", () => {
  it("the worst of the tones, none when there is nothing to colour", () => {
    expect(worstTone([])).toBeNull();
    expect(worstTone([null, null])).toBeNull();
    expect(worstTone(["success", null])).toBe("success");
    expect(worstTone(["success", "warning"])).toBe("warning");
    expect(worstTone(["warning", "error", "success"])).toBe("error");
  });

  it("a stable verdict is green, a watch orange, two incidents in a day red", () => {
    expect(verdictTone({ kind: "stable", days: 7 }, [])).toBe("success");
    expect(verdictTone({ kind: "empty" }, [])).toBeNull();
    expect(verdictTone({ kind: "watch", signal: "internalLow", value: 70, days: 3 }, [])).toBe(
      "warning",
    );
    expect(verdictTone({ kind: "watch", signal: "internalLow", value: 60, days: 3 }, [])).toBe(
      "warning",
    );
    // A watch is orange whatever its value: the line says "Watch", the badge does not shout louder.
    expect(verdictTone({ kind: "watch", signal: "lockSlow", value: 300, days: 1 }, [])).toBe(
      "warning",
    );
    expect(verdictTone({ kind: "watch", signal: "internalDown", value: 9, days: 7 }, [])).toBe(
      "warning",
    );
    const oneEach = [day("2026-12-05", { incidents: 1 }), day("2026-12-04", { incidents: 1 })];
    expect(verdictTone({ kind: "watch", signal: "restarts", value: 2, days: 2 }, oneEach)).toBe(
      "warning",
    );
    const twoInADay = [day("2026-12-05", { incidents: 2 }), day("2026-12-04")];
    expect(verdictTone({ kind: "watch", signal: "restarts", value: 2, days: 2 }, twoInADay)).toBe(
      "error",
    );
  });

  it("the last value of each line gives its tone, the last measured half hour", () => {
    // 80 KB free is green, 1650 KB green, 3 ms green, -66 dBm green.
    expect(lastTones(rowsOf())).toEqual(["success", "success", "success", "success"]);
    const red = rowsOf(TOTALS, {
      ...HEALTH,
      series: { ...HEALTH.series, internalKb: tail(100, 60) },
    });
    expect(worstTone(lastTones(red))).toBe("error");
    const none = rowsOf(TOTALS, {
      ...HEALTH,
      series: { internalKb: nulls(), psramKb: nulls(), lockMs: nulls(), link: nulls() },
    });
    expect(lastTones(none)).toEqual([null, null, null, null]);
  });
});

describe("the verdict in % (spec 113, R2)", () => {
  const watch = (signal: "internalDown" | "internalLow" | "psramLow", value: number): Health => ({
    ...HEALTH,
    verdict: { kind: "watch", signal, value, days: 7 },
  });

  it("turns the memories' KB into % of their total", () => {
    expect(verdictText(watch("internalDown", 9), TOTALS, t)).toMatch(
      /^Watch: fast memory up 2\s?% in 7 days$/,
    );
    expect(verdictText(watch("internalLow", 60), TOTALS, t)).toMatch(
      /^Watch: fast memory used up to 84\s?%$/,
    );
    // 2048 KB, 250 KB free: 87.8 % used.
    expect(verdictText(watch("psramLow", 250), TOTALS, t)).toMatch(
      /^Watch: memory used up to 88\s?%$/,
    );
    // The rise is at least 1 %.
    expect(verdictText(watch("internalDown", 1), TOTALS, t)).toMatch(/up 1\s?% in 7 days/);
  });

  it("stays in KB without a total, as spec 112 said it", () => {
    const none = { internal: null, psram: null };
    expect(verdictText(watch("internalDown", 9), none, t)).toBe(
      "Watch: fast memory down 9 KB in 7 days",
    );
    expect(verdictText(watch("internalLow", 60), none, t)).toBe("Watch: fast memory down to 60 KB");
    expect(verdictText(watch("psramLow", 250), none, t)).toBe("Watch: memory down to 250 KB");
    expect(verdictText({ ...HEALTH, verdict: { kind: "empty" } }, none, t)).toBeNull();
  });
});

describe("the scale of a memory line (spec 113, R2)", () => {
  it("is at least 10 % wide, centred on the points", () => {
    expect(fittedScale([74, 75, 76], null)).toEqual({ min: 70, max: 80 });
    const s = fittedScale([74, null, 76], 80)!;
    expect(s.max - s.min).toBeGreaterThanOrEqual(10);
    expect(fittedScale([null, null], null)).toBeNull();
  });

  it("is the points' own range when it is wider", () => {
    expect(fittedScale([20, 50, 80], null)).toEqual({ min: 20, max: 80 });
  });
});

describe("the health colours (carried from spec 112)", () => {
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

  it("the 30-day places are always 31, the newest day at the right", () => {
    expect(monthPlaces([])).toEqual([]);
    const places = monthPlaces([day("2026-12-05"), day("2026-12-04")]);
    expect(places).toHaveLength(31);
    expect("day" in places[30]!).toBe(true);
    expect("day" in places[29]!).toBe(true);
    expect("off" in places[28]!).toBe(true);
    expect("off" in places[0]!).toBe(true);
  });
});
