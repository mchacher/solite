// The bars of the Resources card (spec 068, kept by spec 113): Recipes and Storage under the lines,
// and one bar per script recipe in "Recipe details". A bar is green below 70 %, orange from 70 % to
// 85 % included, red above, from the exact value. Solite's own (Sowel has no such card): Sowel's
// tokens.
import { useTranslation } from "react-i18next";
import type { ScriptResource } from "../../api";
import { formatPercent } from "../../lib/format";
import type { Tone } from "./HealthSparkline";

const WARNING_AT = 70;
const ERROR_ABOVE = 85;

/** `part` of `whole` in %, held between 0 and 100; `null` when there is no whole to hold it to. */
export function percentOf(part: number, whole: number | null | undefined): number | null {
  if (whole === null || whole === undefined || !(whole > 0)) return null;
  return Math.min(100, Math.max(0, (part * 100) / whole));
}

/** The colour of the exact value (69.6 % is green and reads "70 %"). */
export function toneOf(value: number): Tone {
  if (value > ERROR_ABOVE) return "error";
  if (value >= WARNING_AT) return "warning";
  return "success";
}

const FILL: Record<Tone, string> = {
  success: "bg-success",
  warning: "bg-warning",
  error: "bg-error",
};
const TEXT: Record<Tone, string> = {
  success: "text-success",
  warning: "text-warning-ink",
  error: "text-error",
};

/** A bar: its label and % on one line, the filled part under, its figures under that. */
export function Bar({
  testId,
  label,
  value,
  detail,
  className = "mb-4",
}: {
  testId: string;
  label: string;
  value: number;
  detail?: string[];
  className?: string;
}) {
  const tone = toneOf(value);
  return (
    <div data-testid={testId} data-tone={tone} className={className}>
      <div className="flex justify-between text-small mb-1">
        <span className="text-text-secondary">{label}</span>
        <span className={`font-medium ${TEXT[tone]}`}>{formatPercent(value)}</span>
      </div>
      <div className="h-2 rounded-full bg-border-light overflow-hidden">
        <div
          role="progressbar"
          aria-label={label}
          aria-valuenow={Math.round(value)}
          aria-valuemin={0}
          aria-valuemax={100}
          className={`h-full ${FILL[tone]}`}
          style={{ width: `${value}%` }}
        />
      </div>
      {detail?.map((line) => (
        <p key={line} className="text-caption text-text-tertiary mt-1">
          {line}
        </p>
      ))}
    </div>
  );
}

/** One script recipe of the detail: a bar of its own limit, or its state and reason. */
export function RecipeRow({ script, name }: { script: ScriptResource; name: string }) {
  const { t } = useTranslation();
  if (script.state !== "ready") {
    return (
      <li data-testid={`script-${script.id}`} className="py-1.5">
        <div className="flex justify-between gap-2 text-small">
          <span className="text-text-secondary">{name}</span>
          <span className="text-error">
            {script.state === "failed" ? t("resources.failed") : t("resources.refused")}
          </span>
        </div>
        {script.reason && <p className="text-caption text-error">{script.reason}</p>}
      </li>
    );
  }
  const value = percentOf(script.held, script.limit);
  if (value === null) return null;
  return (
    <li data-testid={`script-${script.id}`}>
      <Bar testId={`script-bar-${script.id}`} label={name} value={value} />
    </li>
  );
}
