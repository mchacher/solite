// Ported from Sowel ui/src/components/recipes/AddRecipeForm.tsx and the form of RecipeSettings.tsx
// (Sowel commit 5da84dc1, UI 1.87.0), as one form for create and edit (spec 024, R2). Slot groups and the equipments of other rooms are kept (spec 060). Cuts: the optional groups' add
// buttons, the zone-first equipment pickers, the
// bottom sheet and the "changed" counters. The params logic is in `lib/recipe-form.ts`. Spec 070:
// the dialogs of `RecipeSettings` and `AddRecipeForm` host it (`pinned`: the buttons stay under the
// scrolling fields), and an instance's form offers Duplicate beside Delete (`onDuplicate`).
import { useState } from "react";
import { Copy } from "lucide-react";
import { useTranslation } from "react-i18next";
import type {
  EquipmentWithDetails,
  RecipeInfo,
  RecipeInstance,
  RecipeSlotDef,
  ZoneAggregatedData,
} from "../../types";
import { useEquipments } from "../../store/useEquipments";
import { useZones } from "../../store/useZones";
import { useRecipes } from "../../store/useRecipes";
import { apiErrorText } from "../../lib/api-error";
import {
  dataKeyAliases,
  defaultValues,
  groupSlots,
  missingSlots,
  paramsFromValues,
  shownSlots,
  slotEquipments,
  valuesFromParams,
  type FormContext,
  type FormValue,
  type FormValues,
} from "../../lib/recipe-form";
import {
  recipeDescription,
  recipeGroupLabel,
  recipeSlotDescription,
  recipeSlotName,
  recipeSlotOptionLabel,
} from "../../lib/recipe-i18n";
import { BUTTON_PRIMARY, BUTTON_SECONDARY, FIELD_INPUT, FIELD_LABEL } from "../ui/Modal";
import { DurationInput, EquipmentCheckboxList } from "./recipe-fields";

export function RecipeForm({
  recipe,
  zoneId,
  equipments,
  aggregate,
  instance,
  onClose,
  onDuplicate,
  pinned = false,
}: {
  recipe: RecipeInfo;
  zoneId: string;
  /** The equipments of the room (not of its sub-rooms). */
  equipments: EquipmentWithDetails[];
  aggregate: ZoneAggregatedData | undefined;
  /** Set to edit this instance; absent to create one. */
  instance?: RecipeInstance;
  onClose: () => void;
  /** Shows Duplicate beside Delete, away from Save (the settings dialog). */
  onDuplicate?: () => void;
  /** In a dialog: the fields scroll, the error and the buttons stay under them. */
  pinned?: boolean;
}) {
  const { t, i18n } = useTranslation();
  const lang = i18n.language;
  const homeEquipments = useEquipments((s) => s.equipments);
  const hasButton = homeEquipments.some((eq) => eq.type === "button");
  const ctx: FormContext = {
    hasLuminosity: aggregate?.luminosity !== undefined && aggregate?.luminosity !== null,
    hasButton,
  };

  const tree = useZones((s) => s.tree);
  // The room's equipments and the home's: a slot reaches the home's by `crossZone`.
  const everyEquipment = [
    ...equipments,
    ...homeEquipments.filter((eq) => !equipments.some((r) => r.id === eq.id)),
  ];
  const zoneNames = new Map<string, string>();
  const nameZones = (zones: typeof tree) => {
    for (const z of zones) {
      zoneNames.set(z.id, z.name);
      nameZones(z.children ?? []);
    }
  };
  nameZones(tree);
  const candidates = (slot: RecipeSlotDef) =>
    slotEquipments(everyEquipment, slot, zoneId, tree).map((eq) => ({
      id: eq.id,
      name: eq.name,
      zoneName: eq.zoneId !== zoneId ? zoneNames.get(eq.zoneId) : undefined,
    }));
  const [values, setValues] = useState<FormValues>(() =>
    instance
      ? valuesFromParams(
          recipe,
          instance.params,
          zoneId,
          // Kept: every equipment the home still has (one outside the room, such as a button
          // set through the API, goes back unchanged); dropped: an id the home no longer has.
          () => new Set([...homeEquipments, ...equipments].map((eq) => eq.id)),
        )
      : defaultValues(recipe, zoneId),
  );
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  const set = (slot: RecipeSlotDef, value: FormValue) =>
    setValues((previous) => ({ ...previous, [slot.id]: value }));

  const submit = async (event: Event) => {
    event.preventDefault();
    const missing = missingSlots(recipe, values, ctx)[0];
    if (missing) {
      setError(t("recipes.slotRequired", { name: recipeSlotName(recipe, missing, lang) }));
      return;
    }
    setError("");
    setBusy(true);
    const params = paramsFromValues(recipe, values, zoneId, ctx, instance?.params);
    try {
      if (instance) await useRecipes.getState().updateInstance(instance.id, params);
      else await useRecipes.getState().createInstance(recipe.id, params);
      onClose();
    } catch (err) {
      setError(apiErrorText(err, t));
      setBusy(false);
    }
  };

  const remove = async () => {
    if (!instance || !window.confirm(t("recipes.deleteConfirm"))) return;
    setBusy(true);
    try {
      await useRecipes.getState().deleteInstance(instance.id);
      onClose();
    } catch (err) {
      setError(apiErrorText(err, t));
      setBusy(false);
    }
  };

  const field = (slot: RecipeSlotDef) => {
    const id = `recipe-slot-${slot.id}`;
    const value = values[slot.id];
    const text = typeof value === "string" ? value : "";
    if (slot.type === "equipment" && slot.list) {
      return (
        <EquipmentCheckboxList
          equipments={candidates(slot)}
          value={Array.isArray(value) ? value : []}
          onChange={(ids) => set(slot, ids)}
        />
      );
    }
    if (slot.type === "equipment") {
      return (
        <select
          id={id}
          value={text}
          onChange={(e) => set(slot, (e.target as HTMLSelectElement).value)}
          className={FIELD_INPUT}
        >
          <option value="">{t("recipes.select")}</option>
          {candidates(slot).map((eq) => (
            <option key={eq.id} value={eq.id}>
              {eq.name}
              {eq.zoneName ? ` (${eq.zoneName})` : ""}
            </option>
          ))}
        </select>
      );
    }
    if (slot.type === "data-key") {
      return (
        <select
          id={id}
          value={text}
          onChange={(e) => set(slot, (e.target as HTMLSelectElement).value)}
          className={FIELD_INPUT}
        >
          <option value="">{t("recipes.select")}</option>
          {dataKeyAliases(recipe, values, everyEquipment).map((alias) => (
            <option key={alias} value={alias}>
              {alias}
            </option>
          ))}
        </select>
      );
    }
    if (slot.type === "duration") {
      return (
        <DurationInput
          id={id}
          value={text}
          onChange={(v) => set(slot, v)}
          placeholder={
            slot.defaultValue !== undefined ? durationPlaceholder(slot.defaultValue) : undefined
          }
        />
      );
    }
    if (slot.type === "boolean") {
      return (
        <label className="flex items-center gap-2 text-small text-text cursor-pointer">
          <input
            id={id}
            type="checkbox"
            checked={value === true}
            onChange={(e) => set(slot, (e.target as HTMLInputElement).checked)}
          />
          {recipeSlotName(recipe, slot, lang)}
        </label>
      );
    }
    if (slot.type === "select") {
      return (
        <select
          id={id}
          value={text}
          onChange={(e) => set(slot, (e.target as HTMLSelectElement).value)}
          className={FIELD_INPUT}
        >
          {(slot.options ?? []).map((o) => (
            <option key={o.value} value={o.value}>
              {recipeSlotOptionLabel(recipe, slot, o.value, lang)}
            </option>
          ))}
        </select>
      );
    }
    if (slot.type === "number") {
      return (
        <input
          id={id}
          type="number"
          min={slot.constraints?.min}
          max={slot.constraints?.max}
          step="any"
          value={text}
          onInput={(e) => set(slot, (e.target as HTMLInputElement).value)}
          className={FIELD_INPUT}
        />
      );
    }
    if (slot.type === "time") {
      // `HH:MM`, the format the host reads.
      return (
        <input
          id={id}
          type="time"
          value={text}
          onInput={(e) => set(slot, (e.target as HTMLInputElement).value)}
          className={FIELD_INPUT}
        />
      );
    }
    return (
      <input
        id={id}
        type="text"
        value={text}
        onInput={(e) => set(slot, (e.target as HTMLInputElement).value)}
        className={FIELD_INPUT}
      />
    );
  };

  return (
    <form
      onSubmit={(e) => void submit(e)}
      noValidate
      className={pinned ? "flex flex-col flex-1 min-h-0" : "space-y-3"}
    >
      <div className={pinned ? "flex-1 min-h-0 overflow-y-auto px-5 py-4 space-y-3" : "space-y-3"}>
        <p className="text-small text-text-secondary">{recipeDescription(recipe, lang)}</p>
        {groupSlots(shownSlots(recipe, ctx, values)).map((chunk, n) => {
          const fields = chunk.slots.map((slot) => (
            <div key={slot.id}>
              {slot.type !== "boolean" && (
                <label htmlFor={`recipe-slot-${slot.id}`} className={FIELD_LABEL}>
                  {recipeSlotName(recipe, slot, lang)}
                  {slot.required && <span className="text-error"> *</span>}
                </label>
              )}
              {slot.type === "boolean" && slot.required && <span className="sr-only">*</span>}
              {field(slot)}
              {recipeSlotDescription(recipe, slot, lang) && (
                <p className="mt-1 text-caption text-text-tertiary">
                  {recipeSlotDescription(recipe, slot, lang)}
                </p>
              )}
            </div>
          ));
          if (chunk.group === null) return fields;
          return (
            <div
              key={`${chunk.group}-${n}`}
              role="group"
              aria-label={recipeGroupLabel(recipe, chunk.group, lang)}
              className="space-y-3 pl-2 border-l-2 border-border"
            >
              <span className="block text-small font-medium text-text-secondary">
                {recipeGroupLabel(recipe, chunk.group, lang)}
              </span>
              {fields}
            </div>
          );
        })}
      </div>
      <div
        className={
          pinned ? "border-t border-border-light px-5 py-3 space-y-2 flex-shrink-0" : "space-y-3"
        }
      >
        {error && (
          <p role="alert" className="text-small text-error">
            {error}
          </p>
        )}
        <div className="flex items-center gap-2 pt-1">
          {instance && onDuplicate && (
            <button
              type="button"
              onClick={onDuplicate}
              disabled={busy}
              className="inline-flex items-center gap-1 px-2 py-2 text-small font-medium text-text-secondary rounded-sm hover:text-primary hover:bg-primary/5 transition-colors duration-150 disabled:opacity-50"
            >
              <Copy size={14} strokeWidth={1.5} aria-hidden="true" />
              {t("recipes.duplicateAction")}
            </button>
          )}
          {instance && (
            <button
              type="button"
              onClick={() => void remove()}
              disabled={busy}
              className="px-4 py-2 text-small font-medium text-error border border-border rounded-sm hover:bg-border-light transition-colors duration-150 disabled:opacity-50"
            >
              {t("common.delete")}
            </button>
          )}
          <div className="ml-auto flex items-center gap-2">
            <button type="button" onClick={onClose} className={BUTTON_SECONDARY}>
              {t("common.cancel")}
            </button>
            <button type="submit" disabled={busy} className={BUTTON_PRIMARY}>
              {instance ? t("common.save") : t("common.create")}
            </button>
          </div>
        </div>
      </div>
    </form>
  );
}

/** The default `"10m"` of a duration slot, as the minutes shown in the empty field. */
function durationPlaceholder(defaultValue: unknown): string | undefined {
  const text = typeof defaultValue === "string" ? defaultValue : "";
  const match = /^(\d+)m$/.exec(text);
  return match ? match[1] : undefined;
}
