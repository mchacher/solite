// The logic of the Resources card's lines (specs 112 and 113): tones against the box's limits,
// the memories in % used from their totals, the fitted scale, the worst of a period, the
// verdict's text and the badge's tone. No drawing here: `ResourcesCard.tsx` and `DaysTable.tsx`
// draw what these functions compute.
import type { useTranslation } from "react-i18next";
import type { Health, HealthBand, HealthDay, HealthVerdict } from "../../api";
import { formatPercent, formatWithUnit } from "../../lib/format";
import type { Tone } from "./HealthSparkline";

type TFn = ReturnType<typeof useTranslation>["t"];

export const STEP_MS = 30 * 60_000;
const DAY_MS = 86_400_000;
/** The 30-day view's places: the 30 days kept and today. */
export const MAX_ROWS = 31;
/** A memory line's scale is never narrower than this many % (a change of 1 % must not fill it). */
export const MIN_SCALE_WIDTH = 10;

/** Lower is worse (memories, RSSI): red under `error`, orange under `warning`. */
export function toneLower(value: number | null, band: HealthBand | null): Tone | null {
  if (value === null || band === null) return null;
  if (value < band.error) return "error";
  if (value < band.warning) return "warning";
  return "success";
}

/** Higher is worse (lock wait, minutes down): red above `error`, orange from `warning`. */
export function toneHigher(value: number | null, band: HealthBand | null): Tone | null {
  if (value === null || band === null) return null;
  if (value > band.error) return "error";
  if (value >= band.warning) return "warning";
  return "success";
}

/** A day's restarts: green without an incident, orange for one, red for more. */
export function incidentsTone(incidents: number): Tone {
  if (incidents === 0) return "success";
  return incidents === 1 ? "warning" : "error";
}

/** The worst of some tones (`null`: nothing to colour). */
export function worstTone(tones: (Tone | null)[]): Tone | null {
  if (tones.includes("error")) return "error";
  if (tones.includes("warning")) return "warning";
  return tones.includes("success") ? "success" : null;
}

export const INK: Record<Tone, string> = {
  success: "text-success",
  warning: "text-warning-ink",
  error: "text-error",
};

/** `100 x (1 - free x 1024 / total)` in %, held between 0 and 100; `null` without a figure. */
export function usedPercent(
  freeKb: number | null | undefined,
  totalBytes: number | null | undefined,
): number | null {
  if (freeKb === null || freeKb === undefined) return null;
  if (totalBytes === null || totalBytes === undefined || !(totalBytes > 0)) return null;
  return Math.min(100, Math.max(0, 100 * (1 - (freeKb * 1024) / totalBytes)));
}

/** The last measured value of a series, and its index. */
export function lastIndex(values: (number | null)[]): number | null {
  for (let i = values.length - 1; i >= 0; i--) {
    if (values[i] !== null && values[i] !== undefined) return i;
  }
  return null;
}

/** The scale of a line: its points and its floor, at least `minWidth` wide, centred on them. */
export function fittedScale(
  points: (number | null)[],
  floor: number | null,
  minWidth = MIN_SCALE_WIDTH,
): { min: number; max: number } | null {
  const known = points.filter((v): v is number => v !== null);
  if (known.length === 0) return null;
  const all = floor === null ? known : [...known, floor];
  let min = Math.min(...all);
  let max = Math.max(...all);
  if (max - min < minWidth) {
    const middle = (min + max) / 2;
    min = middle - minWidth / 2;
    max = middle + minWidth / 2;
  }
  return { min, max };
}

/** `YYYY-MM-DD` of a local date, and the day before one. */
function dayText(date: Date): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}
export function dayBefore(day: string): string {
  const date = new Date(`${day}T12:00:00`);
  return dayText(new Date(date.getTime() - DAY_MS));
}

export type TableRow = { day: HealthDay } | { off: string };

/** The table's rows, newest first: the days the box sent, and "off" for each date missing between
 * the newest and the oldest (at most `MAX_ROWS` rows). */
export function tableRows(days: HealthDay[]): TableRow[] {
  const rows: TableRow[] = [];
  if (days.length === 0) return rows;
  const byDate = new Map(days.map((d) => [d.date, d]));
  const oldest = days[days.length - 1]!.date;
  let date = days[0]!.date;
  while (rows.length < MAX_ROWS) {
    const day = byDate.get(date);
    rows.push(day ? { day } : { off: date });
    if (date <= oldest) break;
    date = dayBefore(date);
  }
  return rows;
}

/** The 30-day view's places, the oldest first: always `MAX_ROWS`, the newest day at the right, a
 * day not recorded an empty place (`off`). Nothing recorded: no place. */
export function monthPlaces(days: HealthDay[]): TableRow[] {
  if (days.length === 0) return [];
  const byDate = new Map(days.map((d) => [d.date, d]));
  const places: TableRow[] = [];
  let date = days[0]!.date;
  for (let i = 0; i < MAX_ROWS; i++) {
    const day = byDate.get(date);
    places.push(day ? { day } : { off: date });
    date = dayBefore(date);
  }
  return places.reverse();
}

/** The two views of the rows: the 48 half hours, or one point a day (spec 112, R4). */
export type Span = "day" | "month";

/** The memories' totals in bytes (`null`: not given, so the line stays in KB free). */
export interface Totals {
  internal: number | null;
  psram: number | null;
}

export interface Row {
  id: string;
  label: string;
  /** What is drawn: the % used for a memory with a total, else the figure itself. */
  values: (number | null)[];
  /** The figures the limits speak (the memories' free KB), for the colours. */
  raw: (number | null)[];
  floor: number | null;
  scale: { min: number; max: number } | null;
  tone: (raw: number | null) => Tone | null;
  /** The point's text; `pointer`: under the pointer, a memory in % adds its free KB. */
  text: (index: number, pointer: boolean) => string;
  /** Which end of the period is the worst. */
  worst: "max" | "min";
}

/** The worst of the period shown: its text and its colour; `null` while no point. */
export function worstOf(row: Row): { text: string; tone: Tone | null } | null {
  let pick: number | null = null;
  for (let i = 0; i < row.values.length; i++) {
    const v = row.values[i];
    if (v === null || v === undefined) continue;
    const best = pick === null ? null : row.values[pick]!;
    if (best === null || (row.worst === "max" ? v > best : v < best)) pick = i;
  }
  if (pick === null) return null;
  return { text: row.text(pick, false), tone: row.tone(row.raw[pick] ?? null) };
}

/** The lines of the card for a span; the memories in % when their total is known. */
export function buildRows(
  health: Health,
  totals: Totals,
  span: Span,
  t: TFn,
  places: TableRow[],
): Row[] {
  const { series, limits, floors } = health;
  const month = span === "month";
  const daily = (pick: (d: HealthDay) => number | null) =>
    places.map((r) => ("day" in r ? pick(r.day) : null));
  const kb = (v: number | null) => formatWithUnit(v, t("health.unitKb"));
  const ms = (v: number | null) => formatWithUnit(v, "ms");

  const memory = (
    id: string,
    kbLabel: string,
    pctLabel: string,
    raw: (number | null)[],
    total: number | null,
    floorKb: number,
    band: HealthBand | null,
  ): Row => {
    const tone = (v: number | null) => toneLower(v, band);
    if (total === null) {
      const floor = floorKb;
      return {
        id,
        label: kbLabel,
        values: raw,
        raw,
        floor,
        scale: null,
        tone,
        text: (i) => kb(raw[i] ?? null),
        worst: "min",
      };
    }
    const values = raw.map((v) => usedPercent(v, total));
    const floor = usedPercent(floorKb, total);
    return {
      id,
      label: pctLabel,
      values,
      raw,
      floor,
      scale: fittedScale(values, floor),
      tone,
      text: (i, pointer) =>
        pointer
          ? t("resources.pointerFree", {
              value: formatPercent(values[i] ?? null),
              free: kb(raw[i] ?? null),
            })
          : formatPercent(values[i] ?? null),
      worst: "max",
    };
  };

  const rows: Row[] = [
    memory(
      "internal",
      t("health.internal"),
      t("resources.fastUse"),
      month ? daily((d) => d.internalMinKb) : series.internalKb,
      totals.internal,
      floors.internalKb,
      limits.internalKb,
    ),
    memory(
      "psram",
      t("health.psram"),
      t("resources.memoryUse"),
      month ? daily((d) => d.psramMinKb) : series.psramKb,
      totals.psram,
      floors.psramKb,
      limits.psramKb,
    ),
  ];
  const plain = (
    id: string,
    label: string,
    values: (number | null)[],
    floor: number | null,
    tone: (v: number | null) => Tone | null,
    text: (v: number | null) => string,
    worst: "max" | "min",
  ): Row => ({
    id,
    label,
    values,
    raw: values,
    floor,
    scale: null,
    tone,
    text: (i) => text(values[i] ?? null),
    worst,
  });
  rows.push(
    plain(
      "lock",
      t("health.lock"),
      month ? daily((d) => d.lockMaxMs) : series.lockMs,
      floors.lockMs,
      (v) => toneHigher(v, limits.lockMs),
      ms,
      "max",
    ),
  );
  if (health.linkKind === "wifi") {
    rows.push(
      plain(
        "link",
        t("health.wifi"),
        month ? daily((d) => d.link?.worstRssi ?? null) : series.link,
        floors.rssiDbm,
        (v) => toneLower(v, limits.rssiDbm),
        (v) => formatWithUnit(v, "dBm"),
        "min",
      ),
    );
  } else if (health.linkKind === "ethernet") {
    rows.push(
      plain(
        "link",
        t("health.ethernet"),
        month ? daily((d) => d.link?.downMin ?? null) : series.link,
        null,
        (v) => toneHigher(v, limits.downMin),
        (v) => t("health.downValue", { value: formatWithUnit(v, "") }),
        "max",
      ),
    );
  }
  return rows;
}

/** The tone of each line's last measured value. */
export function lastTones(rows: Row[]): (Tone | null)[] {
  return rows.map((row) => {
    const i = lastIndex(row.values);
    return i === null ? null : row.tone(row.raw[i] ?? null);
  });
}

/** The verdict's colour for the badge: green when stable, else the signal's own colour against
 * the limits, at least orange; for restarts the worst day's (one incident in a day orange, two or
 * more red): the verdict's value is the incidents of all the days, not of one. */
export function verdictTone(
  verdict: HealthVerdict,
  limits: Health["limits"],
  days: HealthDay[],
): Tone | null {
  if (verdict.kind === "empty") return null;
  if (verdict.kind === "stable") return "success";
  const v = verdict.value;
  let signal: Tone | null = null;
  switch (verdict.signal) {
    case "restarts":
      return (
        worstTone(days.filter((d) => d.incidents > 0).map((d) => incidentsTone(d.incidents))) ??
        "warning"
      );
    case "internalLow":
      signal = toneLower(v, limits.internalKb);
      break;
    case "psramLow":
      signal = toneLower(v, limits.psramKb);
      break;
    case "lockSlow":
      signal = toneHigher(v, limits.lockMs);
      break;
    case "wifiWeak":
      signal = toneLower(v, limits.rssiDbm);
      break;
    case "ethernetDown":
      signal = toneHigher(v, limits.downMin);
      break;
    case "internalDown":
      break;
  }
  return signal === "error" ? "error" : "warning";
}

/** The verdict's sentence; the memories in % of their total, in KB free without one. */
export function verdictText(health: Health, totals: Totals, t: TFn): string | null {
  const v = health.verdict;
  if (v.kind === "empty") return null;
  if (v.kind === "stable") return t("health.verdict.stable", { count: v.days });
  const kbSignal = () =>
    t(`health.signal.${v.signal}`, {
      value: formatWithUnit(v.value, ""),
      count: v.value,
      days: v.days,
    });
  let signal: string;
  if (v.signal === "internalDown" && totals.internal !== null) {
    const rise = Math.max(1, Math.round((v.value * 1024 * 100) / totals.internal));
    signal = t("health.signal.internalDownPct", {
      value: formatPercent(rise),
      days: v.days,
    });
  } else if (v.signal === "internalLow" && totals.internal !== null) {
    signal = t("health.signal.internalLowPct", {
      value: formatPercent(Math.round(usedPercent(v.value, totals.internal) ?? 0)),
    });
  } else if (v.signal === "psramLow" && totals.psram !== null) {
    signal = t("health.signal.psramLowPct", {
      value: formatPercent(Math.round(usedPercent(v.value, totals.psram) ?? 0)),
    });
  } else {
    signal = kbSignal();
  }
  return t("health.verdict.watch", { signal });
}
