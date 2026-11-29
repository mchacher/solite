// Ported from Sowel ui/src/components/recipes/AddRecipeForm.tsx (Sowel commit 5da84dc1, UI 1.87.0;
// spec 070). Sowel's form opens under its panel; here it is a dialog (`Modal`), and the fields are
// Solite's `RecipeForm` (spec 060), not Sowel's `recipe-form-fields`. A refusal stays in the dialog.
import { useTranslation } from "react-i18next";
import type { EquipmentWithDetails, RecipeInfo, ZoneAggregatedData } from "../../types";
import { recipeName } from "../../lib/recipe-i18n";
import { Modal } from "../ui/Modal";
import { RecipeForm } from "./RecipeForm";

export function AddRecipeForm({
  zoneId,
  recipes,
  initialRecipeId,
  equipments,
  aggregate,
  onClose,
}: {
  zoneId: string;
  recipes: RecipeInfo[];
  initialRecipeId: string;
  /** The equipments of the room (not of its sub-rooms). */
  equipments: EquipmentWithDetails[];
  aggregate: ZoneAggregatedData | undefined;
  onClose: () => void;
}) {
  const { i18n } = useTranslation();
  const recipe = recipes.find((r) => r.id === initialRecipeId);
  if (!recipe) return null;
  return (
    <Modal title={recipeName(recipe, i18n.language)} onClose={onClose} maxWidth="max-w-[560px]">
      <RecipeForm
        key={recipe.id}
        recipe={recipe}
        zoneId={zoneId}
        equipments={equipments}
        aggregate={aggregate}
        onClose={onClose}
        pinned
      />
    </Modal>
  );
}
