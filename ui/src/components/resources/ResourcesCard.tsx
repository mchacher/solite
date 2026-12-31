// The Resources card (specs 042, 068, 112 and 113; D140): one card for the box's resources and its
// health over time. `GET /system/resources`, `GET /system/health` and `GET /plugins` are read once
// when the page opens. From top to bottom: the title and one badge (the worst of the verdict, the
// last value of each line over 24 h, the two bars and the radio's silence), the error line, the
// network line (spec 109), the Zigbee line (spec 114), the failed save and the files set aside,
// the verdict and the "24 h | 30 days" toggle, the lines (the memories in % used from their totals,
// in KB free without a total; they wait for the resources route so they never change unit), two
// small bars (Recipes, Storage: the box keeps no history of them) and the foot: "Daily details" and
// "Recipe details", two independent buttons, closed by default. Solite's own (Sowel has no such
// card): Sowel's `card` and tokens.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  getHealthTrends,
  getPlugins,
  getResources,
  type Health,
  type Resources,
  type ScriptResource,
} from "../../api";
import { formErrorText } from "../../lib/form-error";
import { formatClockTime, formatDay, formatNumber } from "../../lib/format";
import { RelativeTime } from "../RelativeTime";
import { Bar, RecipeRow, percentOf, toneOf } from "./bars";
import { DaysTable } from "./DaysTable";
import { HealthSparkline, type Tone } from "./HealthSparkline";
import {
  INK,
  STEP_MS,
  buildRows,
  incidentsTone,
  lastIndex,
  lastTones,
  monthPlaces,
  verdictText,
  verdictTone,
  worstOf,
  worstTone,
  type Row,
  type Span,
  type Totals,
} from "./health-rows";

const kb = (bytes: number) => formatNumber(Math.round(bytes / 1024));

const AGE = "\u0000";

/** "Zigbee: last message <age>, N in the last hour": the age is Sowel's live `RelativeTime`. */
function ZigbeeLast({ iso, perHour }: { iso: string; perHour: number }) {
  const { t } = useTranslation();
  const [before, after = ""] = t("resources.zigbee.last", {
    age: AGE,
    n: perHour,
    interpolation: { escapeValue: false },
  }).split(AGE);
  return (
    <>
      {before}
      <RelativeTime iso={iso} />
      {after}
    </>
  );
}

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
  const last = lastIndex(row.values);
  const shownIndex = active !== null ? active : last;
  const shownValue = shownIndex === null ? null : (row.values[shownIndex] ?? null);
  const tone = last === null ? null : row.tone(row.raw[last] ?? null);
  const shownTone =
    shownIndex === null || shownValue === null ? null : row.tone(row.raw[shownIndex] ?? null);
  const worst = worstOf(row);
  return (
    <div data-testid={`health-row-${row.id}`} data-tone={tone ?? "none"} className="mb-3">
      <div className="flex justify-between gap-2 text-small mb-1">
        <span className="flex flex-col min-w-0">
          <span className="text-text-secondary">{row.label}</span>
          {worst && (
            <span
              data-testid={`health-worst-${row.id}`}
              className={`text-caption ${worst.tone ? INK[worst.tone] : "text-text-tertiary"}`}
            >
              {t("resources.worst", { value: worst.text })}
            </span>
          )}
        </span>
        <span
          data-testid={`health-value-${row.id}`}
          aria-live="polite"
          className={`font-medium tabular-nums text-right ${shownTone ? INK[shownTone] : "text-text"}`}
        >
          {active !== null && (
            <span className="text-text-tertiary font-normal mr-1.5">{when(active)}</span>
          )}
          {shownIndex === null || shownValue === null
            ? t("health.notMeasured")
            : row.text(shownIndex, active !== null)}
        </span>
      </div>
      <HealthSparkline
        values={row.values}
        floor={row.floor}
        scale={row.scale}
        tone={tone}
        label={row.label}
        active={active}
        onActive={setActive}
        marks={marks}
      />
    </div>
  );
}

export function ResourcesCard() {
  const { t } = useTranslation();
  const [resources, setResources] = useState<Resources | null>(null);
  const [resourcesFailed, setResourcesFailed] = useState(false);
  const [health, setHealth] = useState<Health | null>(null);
  const [names, setNames] = useState<Record<string, string>>({});
  const [error, setError] = useState<string | null>(null);
  const [span, setSpan] = useState<Span>("day");
  const [daily, setDaily] = useState(false);
  const [recipeDetails, setRecipeDetails] = useState(false);

  useEffect(() => {
    let alive = true;
    // One error line: the first failure's text, even when both routes fail.
    const fail = (err: unknown) => setError((first) => first ?? formErrorText(err, t));
    getResources().then(
      (r) => alive && setResources(r),
      (err: unknown) => {
        if (!alive) return;
        setResourcesFailed(true);
        fail(err);
      },
    );
    getHealthTrends().then(
      (h) => alive && setHealth(h),
      (err: unknown) => alive && fail(err),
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
  const radio = resources?.radio;
  const scripts: ScriptResource[] = resources?.scripts ?? [];
  const runtime = resources?.runtime;
  const storage = resources?.storage;
  const catalogue = resources?.catalogue;
  const recipes = runtime ? percentOf(runtime.held, runtime.limit) : null;
  const disk = storage ? percentOf(storage.used, storage.total) : null;
  const installed = scripts.filter((s) => s.source === "installed").length;

  // The memories' totals: a line is in % only with one. Without the resources route, in KB.
  const totals: Totals = {
    internal:
      resources?.internal?.total && resources.internal.total > 0 ? resources.internal.total : null,
    psram: resources?.psram?.total && resources.psram.total > 0 ? resources.psram.total : null,
  };
  const resourcesSettled = resources !== null || resourcesFailed;
  // The memory lines wait for the resources route: never first in KB then in %.
  const healthReady = health !== null && resourcesSettled;

  const places = health ? monthPlaces(health.days) : [];
  const rows = healthReady ? buildRows(health, totals, span, t, places) : [];
  // A figure the platform never reads (the Mac's memories) has no row; all empty: the empty state.
  const measured = rows.filter((row) => row.values.some((v) => v !== null));
  // The badge counts the last value of each line over 24 h, whatever the toggle shows.
  const dayRows = healthReady ? buildRows(health, totals, "day", t, places) : [];
  const saveFailure = resources?.saveFailure;
  const setAside = resources?.setAside ?? [];
  const barTones = [recipes, disk].filter((v): v is number => v !== null).map(toneOf);
  const worst = worstTone([
    ...barTones,
    // The radio's silence (spec 114): orange only; no device or no message yet add nothing.
    ...(radio?.silent ? (["warning"] as Tone[]) : []),
    // What is not saved is lost at the next power cut; a file set aside is something to redo.
    ...(saveFailure ? (["error"] as Tone[]) : []),
    ...(setAside.length > 0 ? (["warning"] as Tone[]) : []),
    ...(healthReady ? [verdictTone(health.verdict, health.days), ...lastTones(dayRows)] : []),
  ]);

  const from = health ? Date.parse(health.from) : 0;
  const when =
    span === "day"
      ? (i: number) => formatClockTime(from + i * STEP_MS)
      : (i: number) => {
          const r = places[i];
          if (!r) return "";
          return "day" in r && r.day.today
            ? t("health.today")
            : formatDay("day" in r ? r.day.date : r.off);
        };
  // The restarts as marks on the 30-day lines: a day with an incident.
  const marks =
    span === "month"
      ? places.map((r) =>
          "day" in r && r.day.incidents > 0 ? incidentsTone(r.day.incidents) : null,
        )
      : undefined;
  const days = health?.days ?? [];
  const verdict = healthReady ? verdictText(health, totals, t) : null;
  const verdictColour: Tone = health?.verdict.kind === "watch" ? "warning" : "success";
  const spans: Span[] = ["day", "month"];

  return (
    <section data-testid="resources-card" className="card p-5">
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
      {error && <p className="text-small text-error mb-2">{error}</p>}
      {network && (
        <p
          data-testid="resources-network"
          className={`text-small text-text-secondary ${radio ? "mb-1" : "mb-3"}`}
        >
          {/* The links' names are the same in both languages. */}
          {t("resources.network", {
            link:
              network.link === "wifi"
                ? "Wi-Fi"
                : `Ethernet${network.speedMbps ? `, ${network.speedMbps} Mbit/s` : ""}`,
          })}
        </p>
      )}
      {radio && (
        <p
          data-testid="resources-zigbee"
          data-tone={radio.silent ? "warning" : undefined}
          className={`text-small mb-3 ${radio.silent ? "text-warning-ink" : "text-text-secondary"}`}
        >
          {radio.devices === 0 ? (
            t("resources.zigbee.noDevice")
          ) : radio.lastMessageAt === null ? (
            t("resources.zigbee.none")
          ) : (
            <ZigbeeLast iso={radio.lastMessageAt} perHour={radio.perHour} />
          )}
        </p>
      )}
      {saveFailure && (
        <p data-testid="resources-save-failure" className="text-small text-error mb-3">
          {t("resources.saveFailure", {
            file: saveFailure.file,
            date: new Date(saveFailure.at).toLocaleString(),
            interpolation: { escapeValue: false },
          })}
        </p>
      )}
      {setAside.length > 0 && (
        <p data-testid="resources-set-aside" className="text-small text-warning-ink mb-3">
          {t("resources.setAside", { files: setAside.join(", ") })}
        </p>
      )}
      {healthReady && (
        <>
          <div className="flex flex-wrap items-center justify-between gap-2 mb-4">
            {verdict ? (
              <p
                data-testid="health-verdict"
                data-tone={verdictColour}
                className={`text-small font-medium ${INK[verdictColour]}`}
              >
                {verdict}
              </p>
            ) : (
              <span />
            )}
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
                    span === s
                      ? "bg-primary-light text-primary font-semibold"
                      : "text-text-secondary"
                  }`}
                >
                  {t(`health.span.${s}`)}
                </button>
              ))}
            </div>
          </div>
          {measured.length === 0 ? (
            <p data-testid="health-empty" className="text-small text-text-secondary mb-4">
              {span === "day" ? t("health.collecting") : t("health.firstDay")}
            </p>
          ) : (
            <div data-testid={`health-rows-${span}`} className="mb-4">
              {measured.map((row) => (
                <SparkRow key={`${span}-${row.id}`} row={row} when={when} marks={marks} />
              ))}
              <div className="flex justify-between text-caption text-text-tertiary">
                <span>{span === "day" ? t("health.axisStart") : t("health.axisStartMonth")}</span>
                <span>{t("health.axisEnd")}</span>
              </div>
            </div>
          )}
        </>
      )}
      {(recipes !== null || disk !== null) && (
        <div className="grid grid-cols-1 min-[480px]:grid-cols-2 gap-x-6 gap-y-3 mb-4">
          {recipes !== null && runtime && (
            <Bar
              testId="bar-recipes"
              label={t("resources.recipes")}
              value={recipes}
              className=""
              detail={[
                t("resources.usedOf", { used: kb(runtime.held), total: kb(runtime.limit) }),
                ...(runtime.recipes !== undefined
                  ? [t("resources.recipesInstalled", { count: installed, max: runtime.recipes })]
                  : []),
              ]}
            />
          )}
          {disk !== null && storage && storage.total !== null && (
            <Bar
              testId="bar-storage"
              label={t("resources.storage")}
              value={disk}
              className=""
              detail={[t("resources.usedOf", { used: kb(storage.used), total: kb(storage.total) })]}
            />
          )}
        </div>
      )}
      {(healthReady && days.length > 0) || resources ? (
        <div className="flex flex-wrap gap-x-5 gap-y-1 pt-3 border-t border-border-light">
          {healthReady && days.length > 0 && (
            <button
              type="button"
              aria-expanded={daily}
              onClick={() => setDaily(!daily)}
              className="text-small text-primary hover:underline cursor-pointer"
            >
              {daily ? t("health.hideDetails") : t("health.details")}
            </button>
          )}
          {resources && (
            <button
              type="button"
              aria-expanded={recipeDetails}
              onClick={() => setRecipeDetails(!recipeDetails)}
              className="text-small text-primary hover:underline cursor-pointer"
            >
              {recipeDetails ? t("resources.hideRecipeDetails") : t("resources.recipeDetails")}
            </button>
          )}
        </div>
      ) : null}
      {daily && healthReady && days.length > 0 && (
        <div className="mt-3">
          <DaysTable health={health} totals={totals} />
        </div>
      )}
      {recipeDetails && resources && (
        <div data-testid="recipe-details" className="mt-4 pt-4 border-t border-border-light">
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
