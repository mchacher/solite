// The per-day table of the Resources card's "Daily details" (spec 112, R4; spec 113): newest first,
// today on top, a missing date as "Off". The memories read in % used when their total is known, in
// KB free otherwise; the colours always come from the free KB against the box's limits.
import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { Health, HealthDay } from "../../api";
import { formatDay, formatDuration, formatPercent, formatWithUnit } from "../../lib/format";
import type { Tone } from "./HealthSparkline";
import {
  INK,
  incidentsTone,
  tableRows,
  toneHigher,
  toneLower,
  usedPercent,
  type Totals,
} from "./health-rows";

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

export function DaysTable({ health, totals }: { health: Health; totals: Totals }) {
  const { t } = useTranslation();
  const { limits } = health;
  const kb = (v: number | null) => formatWithUnit(v, t("health.unitKb"));
  const memory = (v: number | null, total: number | null) =>
    total === null ? kb(v) : formatPercent(usedPercent(v, total));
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
                  memory(row.day.internalMinKb, totals.internal),
                  toneLower(row.day.internalMinKb, limits.internalKb),
                )}
                {cell(
                  memory(row.day.psramMinKb, totals.psram),
                  toneLower(row.day.psramMinKb, limits.psramKb),
                )}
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
