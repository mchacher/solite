// Ported from Sowel ui/src/components/recipes/DuplicateRecipeModal.tsx (Sowel commit 5da84dc1, UI
// 1.87.0; spec 070). Differences: an equipment slot the target room cannot fill is left out of the
// new instance (Sowel keeps the source's equipment) and a required one is left to the box's
// refusal, shown in the dialog (Sowel checks it in the browser first).
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Loader2, X } from "lucide-react";
import { useRecipes } from "../../store/useRecipes";
import { useEquipments } from "../../store/useEquipments";
import { useZones } from "../../store/useZones";
import type { EquipmentWithDetails, RecipeInfo, RecipeInstance } from "../../types";
import { recipeName, recipeSlotName } from "../../lib/recipe-i18n";
import { slotEquipments } from "../../lib/recipe-form";
import { apiErrorText } from "../../lib/api-error";
import { FIELD_LABEL } from "../ui/Modal";
import { EquipmentOptions } from "./recipe-fields";
import { useZoneOptions } from "./useZoneOptions";

export function DuplicateRecipeModal({
  instance,
  recipe,
  sourceZoneId,
  onClose,
}: {
  instance: RecipeInstance;
  recipe: RecipeInfo;
  sourceZoneId: string;
  onClose: () => void;
}) {
  const { t, i18n } = useTranslation();
  const lang = i18n.language;
  const zoneTree = useZones((s) => s.tree);
  const equipments = useEquipments((s) => s.equipments);
  const [targetZoneId, setTargetZoneId] = useState("");
  const [equipmentMap, setEquipmentMap] = useState<Record<string, string>>({});
  const [error, setError] = useState("");
  const [submitting, setSubmitting] = useState(false);

  // The zone tree flattened to a list, each zone qualified by its ancestors.
  const { allZones, zoneChains } = useZoneOptions(zoneTree);

  // Equipment slots that need remapping.
  const equipmentSlots = useMemo(
    () =>
      recipe.slots.filter((s) => {
        const value = instance.params[s.id];
        // An optional list slot saved empty (`[]`) has nothing to remap.
        return s.type === "equipment" && value && (!Array.isArray(value) || value.length > 0);
      }),
    [recipe.slots, instance.params],
  );

  // Other zones (exclude the current one).
  const otherZones = useMemo(
    () => allZones.filter((z) => z.id !== sourceZoneId),
    [allZones, sourceZoneId],
  );

  // The equipments a slot can take in a room, with the slot's own reach (the room, its sub-rooms
  // with `includeDescendants`, every room with `crossZone`), as the form's picker offers them.
  const compatibleIn = (slotId: string, zoneId: string): EquipmentWithDetails[] => {
    const slot = recipe.slots.find((s) => s.id === slotId);
    if (!slot || !zoneId) return [];
    return slotEquipments(equipments, slot, zoneId, zoneTree);
  };

  // The target room changes: the equipment of a slot is chosen when only one fits.
  useEffect(() => {
    if (!targetZoneId) {
      setEquipmentMap({});
      return;
    }
    const map: Record<string, string> = {};
    for (const slot of equipmentSlots) {
      const compatible = compatibleIn(slot.id, targetZoneId);
      if (compatible.length === 1) map[slot.id] = compatible[0].id;
    }
    setEquipmentMap(map);
    setError("");
    // Only a new target room resets the choices: a live equipment update must not.
  }, [targetZoneId]);

  const handleSubmit = async () => {
    setError("");
    setSubmitting(true);

    // The new params: the zone is the target, an equipment slot keeps only what the target holds,
    // the others are copied.
    const newParams: Record<string, unknown> = {};
    for (const slot of recipe.slots) {
      if (slot.type === "zone" || slot.id === "zone") {
        newParams[slot.id] = targetZoneId;
      } else if (slot.type === "equipment") {
        const chosen = equipmentMap[slot.id];
        if (!chosen) continue;
        newParams[slot.id] = Array.isArray(instance.params[slot.id]) ? [chosen] : chosen;
      } else if (instance.params[slot.id] !== undefined) {
        newParams[slot.id] = instance.params[slot.id];
      }
    }

    try {
      await useRecipes.getState().createInstance(instance.recipeId, newParams);
      onClose();
    } catch (err) {
      setError(apiErrorText(err, t));
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40">
      <div
        role="dialog"
        aria-label={t("recipes.duplicateTitle")}
        className="bg-surface rounded-lg w-full max-w-[400px] flex flex-col shadow-lg"
      >
        <div className="flex items-center justify-between px-5 py-4 border-b border-border-light">
          <h2 className="text-lead font-semibold text-text">{t("recipes.duplicateTitle")}</h2>
          <button
            type="button"
            onClick={onClose}
            aria-label={t("common.close")}
            className="p-1.5 text-text-tertiary hover:text-text-secondary rounded-sm hover:bg-border-light"
          >
            <X size={16} strokeWidth={1.5} />
          </button>
        </div>

        <div className="px-5 py-4 space-y-4">
          <div className="text-caption text-text-tertiary">{recipeName(recipe, lang)}</div>

          <div>
            <label htmlFor="duplicate-target-zone" className={FIELD_LABEL}>
              {t("recipes.targetZone")}
            </label>
            <select
              id="duplicate-target-zone"
              value={targetZoneId}
              onChange={(e) => setTargetZoneId((e.target as HTMLSelectElement).value)}
              className="w-full px-3 py-1.5 text-small border border-border bg-surface rounded-sm text-text"
            >
              <option value="">{t("recipes.select")}</option>
              {otherZones.map((z) => (
                <option key={z.id} value={z.id}>
                  {z.label}
                </option>
              ))}
            </select>
          </div>

          {targetZoneId &&
            equipmentSlots.map((slot) => {
              const compatible = compatibleIn(slot.id, targetZoneId);
              const id = `duplicate-slot-${slot.id}`;
              return (
                <div key={slot.id}>
                  <label htmlFor={id} className={FIELD_LABEL}>
                    {recipeSlotName(recipe, slot, lang)}
                  </label>
                  {compatible.length === 0 ? (
                    <p className="text-caption text-error">{t("recipes.noCompatibleEquipment")}</p>
                  ) : (
                    <select
                      id={id}
                      value={equipmentMap[slot.id] ?? ""}
                      onChange={(e) =>
                        setEquipmentMap({
                          ...equipmentMap,
                          [slot.id]: (e.target as HTMLSelectElement).value,
                        })
                      }
                      className="w-full px-3 py-1.5 text-small border border-border bg-surface rounded-sm text-text"
                    >
                      {compatible.length > 1 && <option value="">{t("recipes.select")}</option>}
                      <EquipmentOptions equipments={compatible} zoneChains={zoneChains} />
                    </select>
                  )}
                </div>
              );
            })}

          {error && (
            <p role="alert" className="text-caption text-error">
              {error}
            </p>
          )}
        </div>

        <div className="flex justify-end gap-2 px-5 py-3 border-t border-border-light">
          <button
            type="button"
            onClick={onClose}
            className="px-4 py-2 text-small font-medium text-text-secondary border border-border rounded-sm hover:bg-border-light transition-colors duration-150"
          >
            {t("common.cancel")}
          </button>
          <button
            type="button"
            onClick={() => void handleSubmit()}
            disabled={!targetZoneId || submitting}
            className="flex items-center gap-1.5 px-4 py-2 text-small font-medium text-white bg-primary-fill rounded-sm hover:bg-primary-fill-hover transition-colors duration-150 disabled:opacity-50 disabled:cursor-not-allowed"
          >
            {submitting && <Loader2 size={14} className="animate-spin" />}
            {t("recipes.duplicateAction")}
          </button>
        </div>
      </div>
    </div>
  );
}
