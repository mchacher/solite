// The Resources card (spec 042, R5.3; four bars in spec 068, R4): the box's memories, its recipes
// and its storage as bars in % of their total, green, orange or red, a summary badge, and the
// detail one click away (the figures, a bar per script recipe). Solite's own (Sowel has no such
// card): Sowel's `card` and tokens. A bar whose figures are missing is not shown (the Mac's host
// reads no memory). The internal RAM's bar is coloured by its free RAM against the box's 64 KB
// floor, not by its % (spec 069, R6): Wi-Fi, the radio and the system hold about 74 % of it from
// the start. A line names the box's active link, Wi-Fi or Ethernet with its speed (spec 109 R6).
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { getPlugins, getResources, type Resources, type ScriptResource } from "../../api";
import { formErrorText } from "../../lib/form-error";
import { formatNumber, formatPercent } from "../../lib/format";

/** The colours of a bar: green below 70 %, orange from 70 % to 85 % included, red above. */
type Tone = "success" | "warning" | "error";
const WARNING_AT = 70;
const ERROR_ABOVE = 85;

/** The internal RAM's colours: green while 80 KB are free, orange down to the 64 KB floor, red under. */
const FAST_FLOOR_BYTES = 64 * 1024;
const FAST_WARNING_BYTES = 80 * 1024;
export function fastToneOf(free: number): Tone {
  if (free < FAST_FLOOR_BYTES) return "error";
  if (free < FAST_WARNING_BYTES) return "warning";
  return "success";
}

const kb = (bytes: number) => formatNumber(Math.round(bytes / 1024));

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
const INK: Record<Tone, string> = {
  success: "text-success",
  warning: "text-warning-ink",
  error: "text-error",
};
const BADGE: Record<Tone, string> = {
  success: "bg-success/10 text-success",
  warning: "bg-warning/10 text-warning-ink",
  error: "bg-error/10 text-error",
};
const BADGE_KEY: Record<Tone, string> = {
  success: "resources.badge.ok",
  warning: "resources.badge.watch",
  error: "resources.badge.critical",
};

/** A bar: its label and % on one line, the filled part under, the detail line when open. */
function Bar({
  testId,
  label,
  value,
  detail,
  tone = toneOf(value),
}: {
  testId: string;
  label: string;
  value: number;
  detail?: string;
  /** The colour, when it does not come from the % (the internal RAM's). */
  tone?: Tone;
}) {
  return (
    <div data-testid={testId} data-tone={tone} className="mb-4">
      <div className="flex justify-between text-small mb-1">
        <span className="text-text-secondary">{label}</span>
        <span className={`font-medium ${INK[tone]}`}>{formatPercent(value)}</span>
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
      {detail && <p className="text-caption text-text-tertiary mt-1">{detail}</p>}
    </div>
  );
}

/** One script recipe of the detail: a bar of its own limit, or its state and reason. */
function RecipeRow({ script, name }: { script: ScriptResource; name: string }) {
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

export function ResourcesCard() {
  const { t } = useTranslation();
  const [resources, setResources] = useState<Resources | null>(null);
  const [names, setNames] = useState<Record<string, string>>({});
  const [error, setError] = useState<string | null>(null);
  const [open, setOpen] = useState(false);

  useEffect(() => {
    let alive = true;
    getResources().then(
      (r) => alive && setResources(r),
      (err: unknown) => alive && setError(formErrorText(err, t)),
    );
    // The recipes' names, for the detail; the ids stand in when the list cannot be read.
    getPlugins().then(
      (plugins) =>
        alive && setNames(Object.fromEntries(plugins.map((p) => [p.manifest.id, p.manifest.name]))),
      () => {},
    );
    return () => {
      alive = false;
    };
  }, []);

  const network = resources?.network;
  const { internal, psram, storage, scripts, runtime, catalogue } = resources ?? {
    internal: null,
    psram: null,
    storage: null,
    scripts: [] as ScriptResource[],
    runtime: undefined,
    catalogue: null,
  };

  const memory = psram ? percentOf(psram.total - psram.free, psram.total) : null;
  const fast =
    internal && internal.total !== undefined
      ? percentOf(internal.total - internal.free, internal.total)
      : null;
  const recipes = runtime ? percentOf(runtime.held, runtime.limit) : null;
  const disk = storage ? percentOf(storage.used, storage.total) : null;
  const installed = scripts.filter((s) => s.source === "installed").length;

  const fastTone = fast !== null && internal ? fastToneOf(internal.free) : null;
  const shown = [memory, fast, recipes, disk].filter((v): v is number => v !== null);
  const tones = [memory, recipes, disk]
    .filter((v): v is number => v !== null)
    .map(toneOf)
    .concat(fastTone ? [fastTone] : []);
  const worst: Tone | null = tones.includes("error")
    ? "error"
    : tones.includes("warning")
      ? "warning"
      : tones.length > 0
        ? "success"
        : null;

  const line = (...parts: (string | null)[]) => parts.filter((p) => p).join(". ");

  return (
    <section className="card p-5">
      <div className="flex items-center justify-between gap-2 mb-1">
        <h2 className="text-body font-semibold text-text">{t("resources.title")}</h2>
        {worst && (
          <span
            data-testid="resources-badge"
            className={`px-2.5 py-0.5 rounded-full text-caption font-semibold ${BADGE[worst]}`}
          >
            {t(BADGE_KEY[worst])}
          </span>
        )}
      </div>
      <p className="text-caption text-text-tertiary mb-4">{t("resources.description")}</p>
      {error && <p className="text-small text-error">{error}</p>}
      {network && (
        <p data-testid="resources-network" className="text-small text-text-secondary mb-4">
          {/* The links' names are the same in both languages. */}
          {t("resources.network", {
            link:
              network.link === "wifi"
                ? "Wi-Fi"
                : `Ethernet${network.speedMbps ? `, ${network.speedMbps} Mbit/s` : ""}`,
          })}
        </p>
      )}
      {memory !== null && psram && (
        <Bar
          testId="bar-memory"
          label={t("resources.memory")}
          value={memory}
          detail={
            open
              ? line(
                  t("resources.usedOf", {
                    used: kb(psram.total - psram.free),
                    total: kb(psram.total),
                  }),
                  t("resources.peak", {
                    percent: formatPercent(percentOf(psram.total - psram.minFree, psram.total)),
                  }),
                )
              : undefined
          }
        />
      )}
      {fast !== null && internal && (
        <Bar
          testId="bar-fast"
          label={t("resources.fast")}
          value={fast}
          tone={fastTone ?? undefined}
          detail={
            open
              ? t("resources.fastDetail", {
                  free: kb(internal.free),
                  min: kb(internal.minFree),
                  floor: kb(FAST_FLOOR_BYTES),
                })
              : undefined
          }
        />
      )}
      {recipes !== null && runtime && (
        <Bar
          testId="bar-recipes"
          label={t("resources.recipes")}
          value={recipes}
          detail={
            open
              ? line(
                  t("resources.usedOf", { used: kb(runtime.held), total: kb(runtime.limit) }),
                  runtime.recipes !== undefined
                    ? t("resources.recipesInstalled", {
                        count: installed,
                        max: runtime.recipes,
                      })
                    : null,
                )
              : undefined
          }
        />
      )}
      {disk !== null && storage && storage.total !== null && (
        <Bar
          testId="bar-storage"
          label={t("resources.storage")}
          value={disk}
          detail={
            open
              ? t("resources.usedOf", { used: kb(storage.used), total: kb(storage.total) })
              : undefined
          }
        />
      )}
      {shown.length > 0 && (
        <div className="flex flex-wrap items-center justify-between gap-2 text-caption text-text-tertiary">
          <ul
            className="flex flex-wrap items-center gap-x-3 gap-y-1"
            aria-label={t("resources.legend")}
          >
            {(["success", "warning", "error"] as Tone[]).map((tone) => (
              <li key={tone} className="flex items-center gap-1.5">
                <span aria-hidden="true" className={`w-2 h-2 rounded-full ${FILL[tone]}`} />
                {t(`resources.legend.${tone}`)}
              </li>
            ))}
          </ul>
          <button
            type="button"
            aria-expanded={open}
            onClick={() => setOpen(!open)}
            className="text-small text-primary hover:underline cursor-pointer"
          >
            {open ? t("resources.hideDetail") : t("resources.showDetail")}
          </button>
        </div>
      )}
      {open && (
        <div className="mt-4 pt-4 border-t border-border-light">
          <h3 className="text-small font-semibold text-text mb-2">{t("resources.eachRecipe")}</h3>
          {scripts.length === 0 ? (
            <p className="text-small text-text-tertiary">{t("resources.noScripts")}</p>
          ) : (
            <ul>
              {scripts.map((script) => (
                <RecipeRow key={script.id} script={script} name={names[script.id] ?? script.id} />
              ))}
            </ul>
          )}
          {catalogue?.readAt && (
            <p data-testid="catalogue-read" className="text-small text-text-secondary mt-3">
              {t("resources.catalogueRead", { date: new Date(catalogue.readAt).toLocaleString() })}
            </p>
          )}
          {catalogue?.error && (
            <p data-testid="catalogue-error" className="text-small text-error mt-3">
              {t("recipeStore.readError", { reason: catalogue.error })}
            </p>
          )}
        </div>
      )}
    </section>
  );
}
