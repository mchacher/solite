// Ported from Sowel ui/src/components/history/HistoryPanel.tsx (Sowel commit e706a146). Cut: the
// history-status check (the box has none: the page reads `GET /history/:id` and the panel shows when it returns aliases),
// the bar chart of the cumulative categories (the box records none), the binding states and the
// override flags, `binding-label`. Changes: the rows are the aliases the box answers, their label
// and unit those of the Values card (the category's label, the binding's unit); the chart is
// `HistoryChart` (SVG) in place of recharts; the range selector keeps showing while a range loads;
// the first row is open on arrival. Added: the "1 year" range (spec 116).
import { useState, useEffect } from "react";
import { useTranslation } from "react-i18next";
import { Loader2, BarChart3, ChevronDown, ChevronRight } from "lucide-react";
import { getHistoryData } from "../../api";
import type { HistoryPoint, HistoryResolution } from "../../api";
import type { DataBindingWithValue } from "../../types";
import { getSensorCategoryLabel } from "../equipments/sensorUtils";
import { apiErrorText } from "../../lib/api-error";
import { TimeRangeSelector } from "./TimeRangeSelector";
import { HistoryChart } from "./HistoryChart";
import { CATEGORY_UNITS, rangeToFrom } from "./history-utils";
import type { TimeRange } from "./history-utils";

interface HistoryPanelProps {
  equipmentId: string;
  /** The equipment's data bindings: they give each alias its label and unit. */
  bindings: DataBindingWithValue[];
  /** The aliases `GET /history/:id` returned: the rows. None, no panel. */
  aliases: string[];
}

interface ChartState {
  points: HistoryPoint[];
  resolution: HistoryResolution;
  loading: boolean;
  error: string | null;
}

const RESOLUTION_I18N: Record<string, string> = {
  raw: "history.raw",
  "1h": "history.hourly",
  "1d": "history.daily",
};

export function HistoryPanel({ equipmentId, bindings, aliases }: HistoryPanelProps) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(true);
  const [range, setRange] = useState<TimeRange>("24h");
  // `undefined` until the user opens or closes a row: the first one shows meanwhile.
  const [chosen, setChosen] = useState<string | null | undefined>(undefined);
  const [chart, setChart] = useState<ChartState | null>(null);

  const expanded = chosen === undefined ? (aliases[0] ?? null) : chosen;

  useEffect(() => {
    if (!expanded) return;
    let live = true;
    setChart({ points: [], resolution: "raw", loading: true, error: null });
    getHistoryData(equipmentId, expanded, { from: rangeToFrom(range), aggregation: "auto" })
      .then((r) => {
        if (live)
          setChart({ points: r.points, resolution: r.resolution, loading: false, error: null });
      })
      .catch((err) => {
        if (live)
          setChart({ points: [], resolution: "raw", loading: false, error: apiErrorText(err) });
      });
    return () => {
      live = false;
    };
  }, [equipmentId, expanded, range]);

  if (aliases.length === 0) return null;

  const rows = aliases.map((alias) => {
    const binding = bindings.find((b) => b.alias === alias);
    const category = binding?.category;
    const unit = binding?.unit || (category ? CATEGORY_UNITS[category] : undefined);
    const base = category ? getSensorCategoryLabel(category, t) : alias;
    // Two series of one category (two temperatures) are told apart by their alias.
    const twin = bindings.some((b) => b.alias !== alias && b.category === category);
    return { alias, unit, label: twin && category ? `${base} (${alias})` : base };
  });

  return (
    <div className="card mb-6">
      <button
        type="button"
        onClick={() => setOpen(!open)}
        className="flex items-center gap-2 w-full p-4 text-left cursor-pointer"
      >
        {open ? (
          <ChevronDown size={14} strokeWidth={1.5} className="text-text-tertiary" />
        ) : (
          <ChevronRight size={14} strokeWidth={1.5} className="text-text-tertiary" />
        )}
        <BarChart3 size={16} strokeWidth={1.5} className="text-text-tertiary" />
        <span className="text-body font-semibold text-text">{t("history.chart")}</span>
        <span className="text-micro text-text-tertiary">{rows.length}</span>
      </button>

      {open && (
        <div className="px-4 pb-4 space-y-1">
          {rows.map((row) => {
            const isOpen = expanded === row.alias;
            return (
              <div key={row.alias}>
                <button
                  type="button"
                  aria-expanded={isOpen}
                  onClick={() => setChosen(isOpen ? null : row.alias)}
                  className={`flex items-center justify-between w-full px-2.5 py-1.5 rounded-sm text-caption cursor-pointer transition-colors ${
                    isOpen ? "bg-primary-light" : "bg-border-light/50 hover:bg-border-light"
                  }`}
                >
                  <div className="flex items-center gap-2">
                    <span className="font-medium text-primary" title={row.alias}>
                      {row.label}
                    </span>
                    {row.unit && <span className="text-text-tertiary">({row.unit})</span>}
                  </div>
                  <BarChart3
                    size={12}
                    strokeWidth={1.5}
                    className={isOpen ? "text-primary" : "text-text-tertiary"}
                  />
                </button>

                {isOpen && (
                  <div className="mt-2 mb-3 px-1">
                    <div className="flex justify-end mb-2">
                      <TimeRangeSelector value={range} onChange={setRange} />
                    </div>
                    {!chart || chart.loading ? (
                      <div className="flex items-center justify-center py-8">
                        <Loader2 size={16} className="animate-spin text-text-tertiary" />
                        <span className="ml-2 text-caption text-text-tertiary">
                          {t("history.loading")}
                        </span>
                      </div>
                    ) : chart.error ? (
                      <div className="text-caption text-error text-center py-8">{chart.error}</div>
                    ) : (
                      <>
                        <HistoryChart
                          points={chart.points}
                          resolution={chart.resolution}
                          unit={row.unit}
                          label={row.label}
                        />
                        {chart.points.length > 0 && (
                          <div className="text-micro text-text-tertiary text-right mt-1">
                            {t("history.resolution")}
                            {t("common.colon")}{" "}
                            {t(RESOLUTION_I18N[chart.resolution] ?? "history.raw")}
                          </div>
                        )}
                      </>
                    )}
                  </div>
                )}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
