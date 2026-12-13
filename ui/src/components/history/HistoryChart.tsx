// The history panel's chart (spec 116, R4). Solite's own: Sowel's `TimeSeriesChart` uses recharts,
// which is over the interface's budget. An SVG in the idiom of `resources/HealthSparkline` (a line in
// the viewBox's units, the pointer's point, the arrow keys) with a few ticks, the minimum to
// maximum band when the points carry them, and a readout of the point under the pointer. The line
// joins consecutive points and breaks only where two are further apart than `maxGapMs`.
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import type { HistoryPoint, HistoryResolution } from "../../api/history";
import { currentLocale, formatNumber, formatWithUnit } from "../../lib/format";
import { maxGapMs } from "./history-utils";

/** The width drawn before the chart is measured (and where nothing measures it, as in tests). */
const WIDTH = 320;
/** The chart's height, in pixels: the viewBox is the box's own size, so the text keeps its size. */
const HEIGHT = 180;
const LEFT = 40;
const RIGHT = 6;
const TOP = 6;
const BOTTOM = 18;
const X_TICKS = 4;
const Y_TICKS = 3;

interface HistoryChartProps {
  points: HistoryPoint[];
  resolution: HistoryResolution;
  unit?: string;
  label: string;
}

const round = (n: number) => Math.round(n * 10) / 10;

export function HistoryChart({ points, resolution, unit, label }: HistoryChartProps) {
  const { t } = useTranslation();
  const [active, setActive] = useState<number | null>(null);
  // The viewBox follows the chart's width in pixels: one unit is one pixel, so the ticks keep
  // their size on a phone and on a wide screen.
  const [box, setBox] = useState<HTMLDivElement | null>(null);
  const [width, setWidth] = useState(WIDTH);
  useEffect(() => {
    const el = box;
    if (!el || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(([entry]) => {
      const w = Math.round(entry?.contentRect.width ?? 0);
      if (w > 0) setWidth(Math.max(160, w));
    });
    observer.observe(el);
    return () => observer.disconnect();
  }, [box]);

  const drawing = useMemo(() => {
    if (points.length === 0) return null;
    const times = points.map((p) => Date.parse(p.time));
    const lo = Math.min(...points.map((p) => p.min ?? p.value));
    const hi = Math.max(...points.map((p) => p.max ?? p.value));
    const pad = (hi - lo || 1) * 0.08;
    const yMin = lo - pad;
    const yMax = hi + pad;
    const t0 = times[0]!;
    const t1 = times[times.length - 1]!;
    const innerW = width - LEFT - RIGHT;
    const innerH = HEIGHT - TOP - BOTTOM;
    const x = (ms: number) =>
      t1 > t0 ? LEFT + ((ms - t0) / (t1 - t0)) * innerW : LEFT + innerW / 2;
    const y = (v: number) => TOP + innerH - ((v - yMin) / (yMax - yMin)) * innerH;

    // Runs of points no further apart than the gap rule.
    const gap = maxGapMs(resolution);
    const runs: number[][] = [];
    let run: number[] = [];
    times.forEach((ms, i) => {
      if (run.length > 0 && ms - times[i - 1]! > gap) {
        runs.push(run);
        run = [];
      }
      run.push(i);
    });
    runs.push(run);

    const line: string[] = [];
    const band: string[] = [];
    const hasBand = points.some((p) => p.min !== undefined && p.max !== undefined);
    for (const r of runs) {
      const at = (i: number) => `${round(x(times[i]!))},${round(y(points[i]!.value))}`;
      if (r.length === 1) {
        const px = x(times[r[0]!]!);
        const py = round(y(points[r[0]!]!.value));
        line.push(`M${round(px - 1.5)},${py} L${round(px + 1.5)},${py}`);
      } else {
        line.push(`M${r.map(at).join(" L")}`);
      }
      if (hasBand && r.length > 1) {
        const up = r.map(
          (i) => `${round(x(times[i]!))},${round(y(points[i]!.max ?? points[i]!.value))}`,
        );
        const down = [...r]
          .reverse()
          .map((i) => `${round(x(times[i]!))},${round(y(points[i]!.min ?? points[i]!.value))}`);
        band.push(`M${up.join(" L")} L${down.join(" L")} Z`);
      }
    }

    const yTicks = Array.from(
      { length: Y_TICKS },
      (_, i) => yMin + ((yMax - yMin) * i) / (Y_TICKS - 1),
    );
    const xTicks =
      t1 > t0
        ? Array.from({ length: X_TICKS }, (_, i) => t0 + ((t1 - t0) * i) / (X_TICKS - 1))
        : [t0];
    return {
      times,
      x,
      y,
      line: line.join(" "),
      band: band.join(" "),
      yTicks,
      xTicks,
      span: t1 - t0,
    };
  }, [points, resolution, width]);

  if (!drawing) {
    return (
      <div ref={setBox} className="text-caption text-text-tertiary text-center py-8">
        {t("history.noData")}
      </div>
    );
  }

  const last = points.length - 1;
  const locale = currentLocale();
  // A daily point is a UTC day (00:00Z): shown as that date, not the local one (west of UTC the
  // local date is the day before).
  const dayZone = resolution === "1d" ? ({ timeZone: "UTC" } as const) : {};
  const tickTime = (ms: number) =>
    drawing.span <= 36 * 3600 * 1000
      ? new Date(ms).toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" })
      : new Date(ms).toLocaleDateString(locale, { day: "numeric", month: "short", ...dayZone });
  const readTime = (iso: string) =>
    resolution === "1d"
      ? new Date(iso).toLocaleDateString(locale, { dateStyle: "medium", ...dayZone })
      : new Date(iso).toLocaleString(locale, { dateStyle: "short", timeStyle: "short" });

  const pick = (clientX: number, rect: DOMRect) => {
    if (rect.width <= 0) return;
    const ux = ((clientX - rect.left) / rect.width) * width;
    let best = 0;
    let bestD = Infinity;
    drawing.times.forEach((ms, i) => {
      const d = Math.abs(drawing.x(ms) - ux);
      if (d < bestD) {
        bestD = d;
        best = i;
      }
    });
    setActive(best);
  };

  const point = active !== null ? points[active] : undefined;
  const fmt = (v: number) => formatWithUnit(v, unit);

  return (
    <div ref={setBox}>
      <svg
        role="img"
        aria-label={label}
        tabIndex={0}
        viewBox={`0 0 ${width} ${HEIGHT}`}
        width="100%"
        height={HEIGHT}
        className="block touch-none cursor-crosshair focus:outline-none focus-visible:ring-2 focus-visible:ring-primary rounded-sm"
        onPointerMove={(e) => pick(e.clientX, e.currentTarget.getBoundingClientRect())}
        onPointerDown={(e) => pick(e.clientX, e.currentTarget.getBoundingClientRect())}
        onPointerLeave={() => setActive(null)}
        onBlur={() => setActive(null)}
        onKeyDown={(e) => {
          if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
          e.preventDefault();
          const from = active ?? last;
          setActive(Math.min(last, Math.max(0, from + (e.key === "ArrowLeft" ? -1 : 1))));
        }}
      >
        {drawing.yTicks.map((v, i) => (
          <g key={`y${i}`}>
            <line
              x1={LEFT}
              x2={width - RIGHT}
              y1={round(drawing.y(v))}
              y2={round(drawing.y(v))}
              stroke="var(--color-border-light)"
              strokeWidth="1"
              vectorEffect="non-scaling-stroke"
            />
            <text
              x={LEFT - 4}
              y={round(drawing.y(v)) + 3}
              textAnchor="end"
              fontSize="11"
              fill="var(--color-text-tertiary)"
            >
              {formatNumber(v, { maxDecimals: Math.abs(v) < 10 ? 1 : 0 })}
            </text>
          </g>
        ))}
        {drawing.xTicks.map((ms, i) => (
          <text
            key={`x${i}`}
            x={round(drawing.x(ms))}
            y={HEIGHT - 4}
            textAnchor={
              i === 0 && drawing.xTicks.length > 1
                ? "start"
                : i === drawing.xTicks.length - 1 && i > 0
                  ? "end"
                  : "middle"
            }
            fontSize="11"
            fill="var(--color-text-tertiary)"
          >
            {tickTime(ms)}
          </text>
        ))}
        {drawing.band && (
          <path
            data-testid="history-band"
            d={drawing.band}
            fill="var(--color-primary)"
            fillOpacity="0.15"
            stroke="none"
          />
        )}
        <path
          data-testid="history-line"
          d={drawing.line}
          fill="none"
          stroke="var(--color-primary)"
          strokeWidth="1.5"
          strokeLinecap="round"
          strokeLinejoin="round"
          vectorEffect="non-scaling-stroke"
        />
        {active !== null && point && (
          <>
            <line
              x1={round(drawing.x(drawing.times[active]!))}
              x2={round(drawing.x(drawing.times[active]!))}
              y1={TOP}
              y2={HEIGHT - BOTTOM}
              stroke="var(--color-border)"
              strokeWidth="1"
              vectorEffect="non-scaling-stroke"
            />
            <line
              x1={round(drawing.x(drawing.times[active]!))}
              x2={round(drawing.x(drawing.times[active]!))}
              y1={round(drawing.y(point.value))}
              y2={round(drawing.y(point.value))}
              stroke="var(--color-primary)"
              strokeWidth="5"
              strokeLinecap="round"
              vectorEffect="non-scaling-stroke"
            />
          </>
        )}
      </svg>
      <div
        data-testid="history-readout"
        aria-live="polite"
        className="text-micro text-text-secondary tabular-nums min-h-4 mt-1 flex flex-wrap gap-x-3"
      >
        {point && (
          <>
            <span>{readTime(point.time)}</span>
            <span className="text-text font-medium">{fmt(point.value)}</span>
            {point.min !== undefined && (
              <span>
                {t("history.min")} {fmt(point.min)}
              </span>
            )}
            {point.max !== undefined && (
              <span>
                {t("history.max")} {fmt(point.max)}
              </span>
            )}
          </>
        )}
      </div>
    </div>
  );
}
