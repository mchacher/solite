// One health figure over 24 hours or 30 days (spec 112, R4): the equipment page's `Sparkline` drawing (Sowel's
// component, ported unchanged and bound to an equipment's series, so not reused as is) with what
// the health rows add: the values given, half hours not measured left as gaps, a thin dashed line
// for the floor, the line coloured by its tone, the 30-day view's incident marks, and the point
// under the pointer (hover, tap, or the arrow keys) handed to the row, which shows its value.
import { useMemo } from "react";

export type Tone = "success" | "warning" | "error";

const STROKE: Record<Tone | "neutral", string> = {
  success: "var(--color-success)",
  warning: "var(--color-warning)",
  error: "var(--color-error)",
  neutral: "var(--color-primary)",
};

/** The drawing's own units; the SVG stretches to the row's width. */
const WIDTH = 288;
const HEIGHT = 32;
const PADDING = 3;

interface HealthSparklineProps {
  values: (number | null)[];
  /** The dashed line, in the values' unit; none for a figure without one. */
  floor?: number | null;
  tone: Tone | null;
  label: string;
  active: number | null;
  onActive: (index: number | null) => void;
  /** The scale, in the values' unit; fitted to the values and the floor when not given (spec 113). */
  scale?: { min: number; max: number } | null;
  /** A short tick at the top of a point (the 30-day view's days with an incident). */
  marks?: (Tone | null)[];
}

export function HealthSparkline({
  values,
  floor,
  tone,
  label,
  active,
  onActive,
  scale,
  marks,
}: HealthSparklineProps) {
  const last = values.length - 1;

  const drawing = useMemo(() => {
    const known = values.filter((v): v is number => v !== null);
    if (known.length === 0) return null;
    const all = floor === null || floor === undefined ? known : [...known, floor];
    const min = scale ? scale.min : Math.min(...all);
    const max = scale ? scale.max : Math.max(...all);
    const range = max - min || 1;
    const usable = HEIGHT - PADDING * 2;
    const x = (i: number) => (last > 0 ? (i / last) * WIDTH : WIDTH / 2);
    const y = (v: number) => PADDING + usable - ((v - min) / range) * usable;
    const round = (n: number) => Math.round(n * 10) / 10;
    // One segment per run of measured half hours; a lone half hour is a short dash.
    const segments: string[] = [];
    let run: string[] = [];
    const flush = () => {
      if (run.length === 1) {
        const [px, py] = run[0]!.split(",").map(Number) as [number, number];
        segments.push(`M${round(px - 1.5)},${py} L${round(px + 1.5)},${py}`);
      } else if (run.length > 1) {
        segments.push(`M${run.join(" L")}`);
      }
      run = [];
    };
    values.forEach((v, i) => {
      if (v === null) {
        flush();
      } else {
        run.push(`${round(x(i))},${round(y(v))}`);
      }
    });
    flush();
    const floorY = floor === null || floor === undefined ? null : round(y(floor));
    return { path: segments.join(" "), floorY, x, y };
  }, [values, floor, last, scale]);

  if (!drawing) return null;

  const pick = (clientX: number, rect: DOMRect) => {
    if (rect.width <= 0) return;
    const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
    onActive(Math.round(ratio * last));
  };
  const point = active !== null ? values[active] : null;

  return (
    <svg
      role="img"
      aria-label={label}
      tabIndex={0}
      width="100%"
      height={HEIGHT}
      viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
      preserveAspectRatio="none"
      className="block touch-none cursor-crosshair focus:outline-none focus-visible:ring-2 focus-visible:ring-primary rounded-sm"
      onPointerMove={(e) => pick(e.clientX, e.currentTarget.getBoundingClientRect())}
      onPointerDown={(e) => pick(e.clientX, e.currentTarget.getBoundingClientRect())}
      onPointerLeave={() => onActive(null)}
      onBlur={() => onActive(null)}
      onKeyDown={(e) => {
        if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
        e.preventDefault();
        const from = active ?? last;
        onActive(Math.min(last, Math.max(0, from + (e.key === "ArrowLeft" ? -1 : 1))));
      }}
    >
      {drawing.floorY !== null && (
        <line
          data-testid="health-floor"
          x1={0}
          x2={WIDTH}
          y1={drawing.floorY}
          y2={drawing.floorY}
          stroke="var(--color-text-tertiary)"
          strokeWidth="1"
          strokeDasharray="3 3"
          vectorEffect="non-scaling-stroke"
        />
      )}
      {marks?.map((mark, i) =>
        mark ? (
          <line
            key={i}
            data-testid="health-mark"
            x1={drawing.x(i)}
            x2={drawing.x(i)}
            y1={0}
            y2={6}
            stroke={STROKE[mark]}
            strokeWidth="2"
            vectorEffect="non-scaling-stroke"
          />
        ) : null,
      )}
      <path
        d={drawing.path}
        fill="none"
        stroke={STROKE[tone ?? "neutral"]}
        strokeWidth="1.5"
        strokeLinecap="round"
        strokeLinejoin="round"
        vectorEffect="non-scaling-stroke"
      />
      {active !== null && (
        <line
          x1={drawing.x(active)}
          x2={drawing.x(active)}
          y1={0}
          y2={HEIGHT}
          stroke="var(--color-border)"
          strokeWidth="1"
          vectorEffect="non-scaling-stroke"
        />
      )}
      {active !== null && point !== null && point !== undefined && (
        <line
          x1={drawing.x(active)}
          x2={drawing.x(active)}
          y1={drawing.y(point)}
          y2={drawing.y(point)}
          stroke={STROKE[tone ?? "neutral"]}
          strokeWidth="5"
          strokeLinecap="round"
          vectorEffect="non-scaling-stroke"
        />
      )}
    </svg>
  );
}
