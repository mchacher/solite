// Ported from Sowel ui/src/components/recipes/RecipePickerPopover.tsx (Sowel commit 5da84dc1, UI
// 1.87.0; spec 070). The recipes listed are those whose required equipment slots the room can fill
// (`slotEquipments` of `lib/recipe-form.ts`: the room's own equipments, its sub-rooms' with
// `includeDescendants`, every room's with `crossZone`, then the type). Differences: on a phone the
// list is Sowel's `BottomSheet` (Sowel writes a second sheet of its own), and a light already
// driven by another instance does not hide a recipe (Sowel's `usedLightIds`).
import { ChefHat } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { RecipeInfo } from "../../types";
import { useEquipments } from "../../store/useEquipments";
import { useZones } from "../../store/useZones";
import { recipeDescription, recipeName } from "../../lib/recipe-i18n";
import { slotEquipments } from "../../lib/recipe-form";
import { useIsMobile } from "../../hooks/useIsMobile";
import { BottomSheet } from "../dashboard/BottomSheet";

export function RecipePickerPopover({
  recipes,
  zoneId,
  onPick,
  onClose,
}: {
  recipes: RecipeInfo[];
  zoneId: string;
  onPick: (recipeId: string) => void;
  onClose: () => void;
}) {
  const { t, i18n } = useTranslation();
  const lang = i18n.language;
  const isMobile = useIsMobile();
  const equipments = useEquipments((s) => s.equipments);
  const tree = useZones((s) => s.tree);

  // A recipe with no required equipment slot is always listed.
  const available = recipes.filter((recipe) =>
    recipe.slots.every(
      (slot) =>
        slot.type !== "equipment" ||
        !slot.required ||
        slotEquipments(equipments, slot, zoneId, tree).length > 0,
    ),
  );

  const list =
    available.length === 0 ? (
      <div className="px-3 py-4 text-center text-caption text-text-tertiary">
        {t("recipes.noRecipesAvailable")}
      </div>
    ) : (
      available.map((recipe) => (
        <button
          key={recipe.id}
          type="button"
          onClick={() => onPick(recipe.id)}
          className="w-full flex items-center gap-2.5 px-2.5 py-2 rounded-sm hover:bg-border-light/60 transition-colors duration-150 text-left"
        >
          <div className="w-7 h-7 rounded-sm bg-border-light text-text-secondary flex items-center justify-center flex-shrink-0">
            <ChefHat size={14} strokeWidth={1.5} />
          </div>
          <div className="min-w-0 flex-1">
            <div className="text-small font-medium text-text leading-tight">
              {recipeName(recipe, lang)}
            </div>
            <div
              className="text-micro text-text-tertiary leading-snug mt-0.5 overflow-hidden"
              style={{ display: "-webkit-box", WebkitLineClamp: 2, WebkitBoxOrient: "vertical" }}
            >
              {recipeDescription(recipe, lang)}
            </div>
          </div>
        </button>
      ))
    );

  if (isMobile) {
    return (
      <BottomSheet open onClose={onClose} title={t("recipes.addRecipe")}>
        {list}
      </BottomSheet>
    );
  }
  return (
    <div className="absolute right-0 top-full mt-1 z-20 w-[320px] max-w-[90vw] max-h-[360px] overflow-y-auto bg-surface border border-border rounded-md shadow-lg p-1">
      {list}
    </div>
  );
}
