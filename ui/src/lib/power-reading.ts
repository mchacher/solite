// Subset of Sowel ui/src/lib/power-reading.ts (Sowel commit 5da84dc1, UI 1.87.0). The judgement
// of Sowel's backend module `src/shared/reading-freshness.ts` (outside ui/) is reduced to what the
// box has: an offline equipment has no current reading, a reading older than its binding's
// freshness budget (or the ten minutes of Sowel's learning budget when the binding carries none)
// is stale, a missing one is missing, any other is current.
import type { DataBindingWithValue, EquipmentWithDetails } from "../types";

/** Sowel's `BUDGET_LEARNING_MS`: ten minutes, the loose window when nothing is known of the source. */
const BUDGET_LEARNING_MS = 10 * 60 * 1000;

export type ReadingVerdict = "current" | "stale" | "missing" | "offline";

export interface PowerReading {
  /**
   * The wattage a surface may render, or null when it must not be presented as a current
   * measurement. Non-null only when the verdict is "current".
   */
  watts: number | null;
  verdict: ReadingVerdict;
  /** When the last reading dates from; null unless the verdict is "stale". */
  since: string | null;
}

/** Sowel's `parseReadingTime`: an ISO or SQLite timestamp to milliseconds, null when unparseable. */
function parseReadingTime(iso: string | null | undefined): number | null {
  if (!iso) return null;
  const normalized = iso.includes("T") ? iso : iso.replace(" ", "T").replace("Z", "") + "Z";
  const ms = Date.parse(normalized);
  return Number.isFinite(ms) ? ms : null;
}

/** Judge one power binding on behalf of a tile; `undefined` (no such binding) is `missing`. */
export function resolvePowerReading(
  equipment: EquipmentWithDetails,
  binding: DataBindingWithValue | undefined,
  now: number = Date.now(),
): PowerReading {
  let verdict: ReadingVerdict;
  if (equipment.status === "offline") verdict = "offline";
  else if (typeof binding?.value !== "number") verdict = "missing";
  else {
    const at = parseReadingTime(binding.lastUpdated);
    const budget = binding.freshnessBudgetMs ?? BUDGET_LEARNING_MS;
    verdict = at !== null && now - at > budget ? "stale" : "current";
  }
  return {
    watts: verdict === "current" && typeof binding?.value === "number" ? binding.value : null,
    verdict,
    since: verdict === "stale" ? (binding?.lastUpdated ?? null) : null,
  };
}
