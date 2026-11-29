// Ported from Sowel ui/src/components/recipes/recipe-form-fields.tsx (Sowel commit 5da84dc1, UI 1.87.0).
// Cuts: everything but `EquipmentCheckboxList`, `DurationInput` and `CountdownTimer`. The checkbox
// list holds an array of ids (not a comma-joined text) and shows the zone beside the name of an
// equipment of another room (spec 060); the duration field shows the minutes of the stored text,
// rounded to 2 decimals (`lib/recipe-form.ts`). Added (spec 070): `ModeCyclePill` and `EquipmentOptions`.
import { useEffect, useState } from "react";
import { Timer } from "lucide-react";
import { useTranslation } from "react-i18next";
import { formatDuration } from "../../lib/format";
import { durationFromMinutes, durationMinutesText } from "../../lib/recipe-form";
import { equipmentLabelMap } from "../../lib/zone-path";
import type {
  EquipmentWithDetails,
  RecipeActionDef,
  RecipeInfo,
  RecipeInstance,
} from "../../types";
import { cycleOptionLabel, resolveCycle } from "./recipe-cycle";

const MODE_PILL_COLORS: Record<string, { bg: string; text: string }> = {
  eco: {
    bg: "color-mix(in srgb, var(--color-success) 10%, transparent)",
    text: "var(--color-success)",
  },
  comfort: { bg: "var(--color-primary-light)", text: "var(--color-primary)" },
  cocoon: { bg: "var(--color-border-light)", text: "var(--color-text-secondary)" },
  night: { bg: "var(--color-border-light)", text: "var(--color-text-secondary)" },
};
const DEFAULT_PILL = { bg: "var(--color-border-light)", text: "var(--color-text-secondary)" };

/** A recipe action of type `cycle` as a pill: a click sends the next option (Sowel's `ModeCyclePill`). */
export function ModeCyclePill({
  instance,
  recipe,
  action,
  lang,
  sendAction,
  className = "",
}: {
  instance: RecipeInstance;
  recipe: RecipeInfo;
  action: RecipeActionDef;
  lang: string;
  sendAction: (
    instanceId: string,
    action: string,
    payload?: Record<string, unknown>,
  ) => Promise<void>;
  /** Extra classes from the host, e.g. a larger hit area on a phone row. */
  className?: string;
}) {
  const { t } = useTranslation();
  const [sending, setSending] = useState(false);

  const cycle = resolveCycle(instance, action);
  if (!cycle) return null;

  const colors = MODE_PILL_COLORS[cycle.value] ?? DEFAULT_PILL;
  const displayLabel = cycleOptionLabel(recipe, action, cycle.current, lang, t);

  const handleClick = async () => {
    if (sending) return;
    setSending(true);
    try {
      await sendAction(instance.id, action.id, { mode: cycle.next.value });
    } catch {
      // The state comes back through the live connection.
    } finally {
      setSending(false);
    }
  };

  return (
    <button
      type="button"
      onClick={() => void handleClick()}
      disabled={sending}
      className={`inline-flex items-center gap-1 px-2 py-[1.5px] rounded-full text-micro leading-tight font-semibold transition-all duration-150 cursor-pointer disabled:opacity-50 disabled:cursor-default hover:brightness-95 active:scale-95 flex-shrink-0 ${className}`}
      style={{ backgroundColor: colors.bg, color: colors.text }}
      title={t("recipes.actions.cycleTo", { mode: cycle.next.label })}
    >
      {displayLabel}
    </button>
  );
}

export function CountdownTimer({ expiresAt }: { expiresAt: string }) {
  const [remaining, setRemaining] = useState(() => computeRemaining(expiresAt));

  useEffect(() => {
    setRemaining(computeRemaining(expiresAt));
    const id = setInterval(() => setRemaining(computeRemaining(expiresAt)), 1000);
    return () => clearInterval(id);
  }, [expiresAt]);

  if (remaining <= 0) return null;

  return (
    <span
      data-testid="recipe-countdown"
      className="flex items-center gap-1 text-micro font-medium text-active-ink tabular-nums flex-shrink-0"
    >
      <Timer size={12} strokeWidth={1.5} />
      {formatDuration(remaining)}
    </span>
  );
}

function computeRemaining(iso: string): number {
  return Math.max(0, Math.floor((new Date(iso).getTime() - Date.now()) / 1000));
}

/** A number of minutes, with « min » after it; the form stores `"<n>m"`. */
export function DurationInput({
  value,
  onChange,
  placeholder,
  id,
}: {
  value: string;
  onChange: (durationText: string) => void;
  placeholder?: string;
  id?: string;
}) {
  const { t } = useTranslation();
  return (
    <div className="flex items-center gap-1.5">
      <input
        id={id}
        type="number"
        min={1}
        step="any"
        value={durationMinutesText(value)}
        onInput={(e) => onChange(durationFromMinutes((e.target as HTMLInputElement).value))}
        placeholder={placeholder ?? "10"}
        className="flex-1 px-3 py-1.5 text-small border border-border bg-surface rounded-sm text-text placeholder:text-text-tertiary"
      />
      <span className="text-caption text-text-tertiary font-medium">{t("time.min")}</span>
    </div>
  );
}

/** A checkbox per equipment: the value is the ids ticked, in the order they were ticked. */
export function EquipmentCheckboxList({
  equipments,
  value,
  onChange,
}: {
  equipments: { id: string; name: string; zoneName?: string }[];
  value: string[];
  onChange: (value: string[]) => void;
}) {
  return (
    <div className="space-y-1">
      {equipments.map((eq) => {
        const checked = value.includes(eq.id);
        return (
          <label
            key={eq.id}
            className="flex items-center gap-2 px-3 py-1.5 text-small border border-border bg-surface rounded-sm text-text cursor-pointer hover:bg-border-light/30 transition-colors duration-150"
          >
            <input
              type="checkbox"
              checked={checked}
              onChange={() =>
                onChange(checked ? value.filter((id) => id !== eq.id) : [...value, eq.id])
              }
            />
            <span className="truncate">{eq.name}</span>
            {eq.zoneName && (
              <span className="ml-auto text-caption text-text-tertiary">{eq.zoneName}</span>
            )}
          </label>
        );
      })}
    </div>
  );
}

/**
 * The `<option>`s of an equipment dropdown: the name, with the shortest zone qualifier that tells
 * two equipments of the same name apart (Sowel's `EquipmentOptions`).
 */
export function EquipmentOptions({
  equipments,
  zoneChains,
}: {
  equipments: EquipmentWithDetails[];
  zoneChains: Map<string, string[]>;
}) {
  const labels = equipmentLabelMap(equipments, zoneChains);
  return (
    <>
      {equipments.map((eq) => (
        <option key={eq.id} value={eq.id}>
          {labels.get(eq.id) ?? eq.name}
        </option>
      ))}
    </>
  );
}
