// The "Health over time" card (spec 112, R4; D140): `GET /system/health` read once when the
// Resources page opens. Kept simple, the user's decision (2026-12-07): by default the one-line
// verdict and four lines (internal RAM, PSRAM, the longest lock wait, the link), each with its
// dashed floor and the value under the pointer; a toggle shows them over 24 h (48 half hours) or
// 30 days (one point a day, the days with an incident marked); the per-day table is behind
// "Daily details", closed by default, and scrolls inside the card on a phone. A row whose figure
// the platform never reads is not shown (the Mac's memories). Colours from the limits the box
// sends (the Resources card's thresholds). Solite's own (Sowel has no such card): Sowel's `card`
// and tokens.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { getHealthTrends, type Health, type HealthBand, type HealthDay } from "../../api";
import { formErrorText } from "../../lib/form-error";
import { formatClockTime, formatDay, formatDuration, formatWithUnit } from "../../lib/format";
import { HealthSparkline, type Tone } from "./HealthSparkline";

const STEP_MS = 30 * 60_000;
const DAY_MS = 86_400_000;
/** Rows of the table at most: the 30 days kept and today. */
const MAX_ROWS = 31;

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

const INK: Record<Tone, string> = {
  success: "text-success",
  warning: "text-warning-ink",
  error: "text-error",
};

/** The last measured value of a series. */
function latest(values: (number | null)[]): number | null {
  for (let i = values.length - 1; i >= 0; i--) {
    const v = values[i];
    if (v !== null && v !== undefined) return v;
  }
  return null;
}

/** `YYYY-MM-DD` of a local date, and the day before one. */
function dayText(date: Date): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}
function dayBefore(day: string): string {
  const date = new Date(`${day}T12:00:00`);
  return dayText(new Date(date.getTime() - DAY_MS));
}

/** The table's rows, newest first: the days the box sent, and "off" for each date missing between
 * the newest and the oldest (at most `MAX_ROWS` rows). */
export function tableRows(days: HealthDay[]): ({ day: HealthDay } | { off: string })[] {
  const rows: ({ day: HealthDay } | { off: string })[] = [];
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

/** The two views of the rows: the 48 half hours, or one point a day (spec 112, R4). */
type Span = "day" | "month";

interface Row {
  id: string;
  label: string;
  values: (number | null)[];
  floor: number | null;
  tone: (v: number | null) => Tone | null;
  text: (v: number | null) => string;
}

function SparkRow({
  row,
  when,
  marks,
}: {
  row: Row;
  /** The time or the date of a point, for the pointer's value. */
  when: (index: number) => string;
  marks?: (Tone | null)[];
}) {
  const { t } = useTranslation();
  const [active, setActive] = useState<number | null>(null);
  const now = latest(row.values);
  const shown = active !== null ? (row.values[active] ?? null) : now;
  const tone = row.tone(now);
  const shownTone = row.tone(shown);
  return (
    <div data-testid={`health-row-${row.id}`} data-tone={tone ?? "none"} className="mb-3">
      <div className="flex justify-between gap-2 text-small mb-1">
        <span className="text-text-secondary">{row.label}</span>
        <span
          data-testid={`health-value-${row.id}`}
          aria-live="polite"
          className={`font-medium tabular-nums ${shownTone ? INK[shownTone] : "text-text"}`}
        >
          {active !== null && (
            <span className="text-text-tertiary font-normal mr-1.5">{when(active)}</span>
          )}
          {shown === null ? t("health.notMeasured") : row.text(shown)}
        </span>
      </div>
      <HealthSparkline
        values={row.values}
        floor={row.floor}
        tone={tone}
        label={row.label}
        active={active}
        onActive={setActive}
        marks={marks}
      />
    </div>
  );
}

/** A restart cell: the count, coloured by the incidents; its reasons on hover, and on a tap. */
function RestartsCell({ day }: { day: HealthDay }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const count = day.restarts.reduce((sum, r) => sum + r.count, 0);
  const tone = incidentsTone(day.incidents);
  if (count === 0) return <span className={INK[tone]}>0</span>;
  const name = (reason: string) =>
    reason === "other"
      ? t("health.reason.other")
      : t(`supervisor.reason.${reason}`, { defaultValue: reason });
  const reasons = day.restarts.map((r) => `${name(r.reason)} (${r.count})`).join(", ");
  return (
    <span className="inline-flex flex-col items-end">
      <button
        type="button"
        title={reasons}
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className={`font-medium underline decoration-dotted underline-offset-2 cursor-pointer ${INK[tone]}`}
      >
        {count}
      </button>
      {open && (
        <span
          data-testid="health-reasons"
          className="text-caption text-text-tertiary whitespace-normal text-right max-w-[160px]"
        >
          {reasons}
        </span>
      )}
    </span>
  );
}

function verdictText(health: Health, t: ReturnType<typeof useTranslation>["t"]): string | null {
  const v = health.verdict;
  if (v.kind === "empty") return null;
  if (v.kind === "stable") return t("health.verdict.stable", { count: v.days });
  const value = formatWithUnit(v.value, "");
  const signal = t(`health.signal.${v.signal}`, { value, count: v.value, days: v.days });
  return t("health.verdict.watch", { signal });
}

export function HealthTrendsCard() {
  const { t } = useTranslation();
  const [health, setHealth] = useState<Health | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [span, setSpan] = useState<Span>("day");
  const [details, setDetails] = useState(false);

  useEffect(() => {
    let alive = true;
    getHealthTrends().then(
      (h) => alive && setHealth(h),
      (err: unknown) => alive && setError(formErrorText(err, t)),
    );
    return () => {
      alive = false;
    };
  }, []);

  const kb = (v: number | null) => formatWithUnit(v, t("health.unitKb"));
  const ms = (v: number | null) => formatWithUnit(v, "ms");

  // The 30-day view: one point a day, the oldest left, today right, a day off as a gap.
  const calendar = health ? tableRows(health.days).reverse() : [];
  const daily = (pick: (d: HealthDay) => number | null) =>
    calendar.map((r) => ("day" in r ? pick(r.day) : null));

  const rows: Row[] = [];
  if (health) {
    const { series, limits, floors } = health;
    const month = span === "month";
    rows.push(
      {
        id: "internal",
        label: t("health.internal"),
        values: month ? daily((d) => d.internalMinKb) : series.internalKb,
        floor: floors.internalKb,
        tone: (v) => toneLower(v, limits.internalKb),
        text: kb,
      },
      {
        id: "psram",
        label: t("health.psram"),
        values: month ? daily((d) => d.psramMinKb) : series.psramKb,
        floor: floors.psramKb,
        tone: (v) => toneLower(v, limits.psramKb),
        text: kb,
      },
      {
        id: "lock",
        label: t("health.lock"),
        values: month ? daily((d) => d.lockMaxMs) : series.lockMs,
        floor: floors.lockMs,
        tone: (v) => toneHigher(v, limits.lockMs),
        text: ms,
      },
    );
    if (health.linkKind === "wifi") {
      rows.push({
        id: "link",
        label: t("health.wifi"),
        values: month ? daily((d) => d.link?.worstRssi ?? null) : series.link,
        floor: floors.rssiDbm,
        tone: (v) => toneLower(v, limits.rssiDbm),
        text: (v) => formatWithUnit(v, "dBm"),
      });
    } else if (health.linkKind === "ethernet") {
      rows.push({
        id: "link",
        label: t("health.ethernet"),
        values: month ? daily((d) => d.link?.downMin ?? null) : series.link,
        floor: null,
        tone: (v) => toneHigher(v, limits.downMin),
        text: (v) => t("health.downValue", { value: formatWithUnit(v, "") }),
      });
    }
  }
  // A figure the platform never reads (the Mac's memories) has no row; all empty: the empty state.
  const measured = rows.filter((row) => row.values.some((v) => v !== null));
  const from = health ? Date.parse(health.from) : 0;
  const when =
    span === "day"
      ? (i: number) => formatClockTime(from + i * STEP_MS)
      : (i: number) => {
          const r = calendar[i];
          if (!r) return "";
          return "day" in r && r.day.today
            ? t("health.today")
            : formatDay("day" in r ? r.day.date : r.off);
        };
  // The restarts as marks on the 30-day lines: a day with an incident.
  const marks =
    span === "month"
      ? calendar.map((r) =>
          "day" in r && r.day.incidents > 0 ? incidentsTone(r.day.incidents) : null,
        )
      : undefined;
  const days = health?.days ?? [];
  const verdict = health ? verdictText(health, t) : null;
  const verdictTone: Tone = health?.verdict.kind === "watch" ? "warning" : "success";
  const spans: Span[] = ["day", "month"];

  return (
    <section data-testid="health-trends" className="card p-5">
      <div className="flex items-center justify-between gap-2 mb-1">
        <h2 className="text-body font-semibold text-text">{t("health.title")}</h2>
        {health && (
          <div
            role="group"
            aria-label={t("health.span")}
            className="inline-flex rounded-md border border-border-light p-0.5"
          >
            {spans.map((s) => (
              <button
                key={s}
                type="button"
                aria-pressed={span === s}
                onClick={() => setSpan(s)}
                className={`px-2.5 py-0.5 rounded-sm text-caption cursor-pointer ${
                  span === s ? "bg-primary-light text-primary font-semibold" : "text-text-secondary"
                }`}
              >
                {t(`health.span.${s}`)}
              </button>
            ))}
          </div>
        )}
      </div>
      {error && <p className="text-small text-error">{error}</p>}
      {health && (
        <>
          {verdict && (
            <p
              data-testid="health-verdict"
              data-tone={verdictTone}
              className={`text-small font-medium mb-4 ${INK[verdictTone]}`}
            >
              {verdict}
            </p>
          )}
          {measured.length === 0 ? (
            <p data-testid="health-empty" className="text-small text-text-secondary mb-2">
              {span === "day" ? t("health.collecting") : t("health.firstDay")}
            </p>
          ) : (
            <div data-testid={`health-rows-${span}`} className="mb-2">
              {measured.map((row) => (
                <SparkRow key={`${span}-${row.id}`} row={row} when={when} marks={marks} />
              ))}
              <div className="flex justify-between text-caption text-text-tertiary">
                <span>{span === "day" ? t("health.axisStart") : t("health.axisStartMonth")}</span>
                <span>{t("health.axisEnd")}</span>
              </div>
            </div>
          )}
          {days.length > 0 && (
            <div className="pt-3 mt-3 border-t border-border-light">
              <button
                type="button"
                aria-expanded={details}
                onClick={() => setDetails(!details)}
                className="text-small text-primary hover:underline cursor-pointer"
              >
                {details ? t("health.hideDetails") : t("health.details")}
              </button>
              {details && (
                <div className="mt-3">
                  <DaysTable health={health} />
                </div>
              )}
            </div>
          )}
        </>
      )}
    </section>
  );
}

function DaysTable({ health }: { health: Health }) {
  const { t } = useTranslation();
  const { limits } = health;
  const kb = (v: number | null) => formatWithUnit(v, t("health.unitKb"));
  // A whole day reads « 24 h », not « 1 d ».
  const uptime = (minutes: number) =>
    minutes >= 1440 ? t("health.fullDay") : formatDuration(minutes * 60);
  const cell = (text: string, tone: Tone | null) => (
    <td className={`py-1.5 px-2 text-right tabular-nums ${tone ? INK[tone] : "text-text"}`}>
      {text}
    </td>
  );
  const linkCell = (day: HealthDay) => {
    const link = day.link;
    if (link === null) return cell(formatWithUnit(null, ""), null);
    const rssi = link.worstRssi ?? null;
    const down = link.downMin ?? null;
    const rssiText = formatWithUnit(rssi, "dBm");
    const downText = t("health.downValue", { value: formatWithUnit(down, "") });
    const tones = [toneLower(rssi, limits.rssiDbm), toneHigher(down, limits.downMin)];
    const worst: Tone | null = tones.includes("error")
      ? "error"
      : tones.includes("warning")
        ? "warning"
        : tones.includes("success")
          ? "success"
          : null;
    // A day that lost its cable and went on over Wi-Fi shows both.
    const text =
      link.kind === "wifi"
        ? down !== null
          ? t("health.linkBoth", { rssi: rssiText, down: downText })
          : rssiText
        : downText;
    return cell(text, worst);
  };
  return (
    <div data-testid="health-table" className="overflow-x-auto -mx-5 px-5">
      <table className="w-full min-w-[560px] text-small whitespace-nowrap">
        <thead>
          <tr className="text-caption text-text-tertiary border-b border-border-light">
            <th scope="col" className="py-1.5 pr-2 text-left font-medium">
              {t("health.col.date")}
            </th>
            <th scope="col" className="py-1.5 px-2 text-right font-medium">
              {t("health.col.internal")}
            </th>
            <th scope="col" className="py-1.5 px-2 text-right font-medium">
              {t("health.col.psram")}
            </th>
            <th scope="col" className="py-1.5 px-2 text-right font-medium">
              {t("health.col.lock")}
            </th>
            <th scope="col" className="py-1.5 px-2 text-right font-medium">
              {t("health.col.uptime")}
            </th>
            <th scope="col" className="py-1.5 px-2 text-right font-medium">
              {t("health.col.restarts")}
            </th>
            <th scope="col" className="py-1.5 pl-2 text-right font-medium">
              {t("health.col.link")}
            </th>
          </tr>
        </thead>
        <tbody>
          {tableRows(health.days).map((row) =>
            "off" in row ? (
              <tr
                key={row.off}
                data-testid={`health-day-${row.off}`}
                className="border-b border-border-light last:border-0"
              >
                <th scope="row" className="py-1.5 pr-2 text-left font-normal text-text-secondary">
                  {formatDay(row.off)}
                </th>
                <td colSpan={6} className="py-1.5 px-2 text-left text-text-tertiary">
                  {t("health.off")}
                </td>
              </tr>
            ) : (
              <tr
                key={row.day.date}
                data-testid={`health-day-${row.day.date}`}
                className="border-b border-border-light last:border-0 align-top"
              >
                <th scope="row" className="py-1.5 pr-2 text-left font-normal text-text-secondary">
                  {row.day.today ? (
                    <span className="font-medium text-text">{t("health.today")}</span>
                  ) : (
                    formatDay(row.day.date)
                  )}
                </th>
                {cell(
                  kb(row.day.internalMinKb),
                  toneLower(row.day.internalMinKb, limits.internalKb),
                )}
                {cell(kb(row.day.psramMinKb), toneLower(row.day.psramMinKb, limits.psramKb))}
                {cell(
                  formatWithUnit(row.day.lockMaxMs, "ms"),
                  toneHigher(row.day.lockMaxMs, limits.lockMs),
                )}
                {cell(uptime(row.day.uptimeMin), null)}
                <td className="py-1.5 px-2 text-right tabular-nums">
                  <RestartsCell day={row.day} />
                </td>
                {linkCell(row.day)}
              </tr>
            ),
          )}
        </tbody>
      </table>
    </div>
  );
}
