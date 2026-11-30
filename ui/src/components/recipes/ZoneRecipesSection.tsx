// Ported from Sowel ui/src/components/recipes/ZoneRecipesSection.tsx (Sowel commit 5da84dc1, UI
// 1.87.0; spec 070). Sowel draws the Recipes slice inside its Behaviours panel (with the Modes
// slice, spec 071: `ZoneModesSection`, above the recipes); the panel is here. Its count adds the
// modes configured for the room to the recipe instances, as Sowel's HomePage does. The "+", "Add a
// recipe", the Modes slice and its count are the administrator's, as Sowel's `isAdmin` (spec 077). Kept: the mount fetch of the recipes and the instances (an install on the Plugins page raises no event),  Solite's "No recipe is installed" line with its link to the Plugins page (the box
// installs its recipes, Sowel ships them), and the rows of instances whose recipe is not installed.
import { useEffect, useMemo, useRef, useState } from "react";
import { ChefHat } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { EquipmentWithDetails, ZoneAggregatedData } from "../../types";
import { useRecipes } from "../../store/useRecipes";
import { groupZoneInstances } from "../../lib/recipe-rows";
import { useIsMobile } from "../../hooks/useIsMobile";
import { useModes } from "../../store/useModes";
import { useAuth } from "../../store/useAuth";
import { Panel, SliceAddButton, SliceHeader } from "../home/Panel";
import { ZoneModesSection } from "../home/ZoneModesSection";
import { AddRecipeForm } from "./AddRecipeForm";
import { RecipeGroup } from "./RecipeGroup";
import { RecipeInstanceRow } from "./RecipeInstanceRow";
import { RecipePickerPopover } from "./RecipePickerPopover";

export function ZoneRecipesSection({
  zoneId,
  zoneName,
  equipments,
  aggregate,
}: {
  zoneId: string;
  zoneName: string;
  /** The equipments of the room (not of its sub-rooms). */
  equipments: EquipmentWithDetails[];
  aggregate: ZoneAggregatedData | undefined;
}) {
  const { t } = useTranslation();
  const isMobile = useIsMobile();
  const recipes = useRecipes((s) => s.recipes);
  const instances = useRecipes((s) => s.instances);
  const recipesLoaded = useRecipes((s) => s.recipesLoaded);
  const recipesFailed = useRecipes((s) => s.recipesFailed);
  const fetchRecipes = useRecipes((s) => s.fetchRecipes);
  const modes = useModes((s) => s.modes);
  const isAdmin = useAuth((s) => s.user?.role === "admin");
  const [showPicker, setShowPicker] = useState(false);
  const [pickedId, setPickedId] = useState<string | null>(null);
  const pickerWrap = useRef<HTMLDivElement>(null);

  // The recipes and the instances as the box holds them now: a recipe installed, updated or
  // removed on the Plugins page raises no event.
  useEffect(() => {
    void useRecipes.getState().fetchRecipes();
    void useRecipes.getState().fetchInstances();
  }, []);

  // A click outside the list closes it (on a phone the list is a sheet with its own backdrop).
  useEffect(() => {
    if (!showPicker || isMobile) return;
    const onDown = (e: MouseEvent) => {
      if (pickerWrap.current && !pickerWrap.current.contains(e.target as Node)) {
        setShowPicker(false);
      }
    };
    const doc = document; // the one the listener was added to (a late cleanup never reaches a gone global)
    doc.addEventListener("mousedown", onDown);
    return () => doc.removeEventListener("mousedown", onDown);
  }, [showPicker, isMobile]);

  const mine = useMemo(
    () => instances.filter((instance) => instance.params.zone === zoneId),
    [instances, zoneId],
  );
  // The Modes slice is the administrator's (Sowel's HomePage, spec 077): a standard user's count
  // leaves the modes out.
  const zoneModes = useMemo(
    () =>
      isAdmin
        ? modes.filter((mode) => mode.impacts.some((impact) => impact.zoneId === zoneId)).length
        : 0,
    [modes, zoneId, isAdmin],
  );
  // Instances of one recipe read as one group.
  const blocks = useMemo(() => groupZoneInstances(mine), [mine]);

  // No recipe is built in (spec 046): a box with none installed says so and points to the Plugins
  // page, below the instances it kept, which show `Recipe not installed` and can be deleted.
  // While the first read of the recipes has not succeeded, an empty list means "not read yet".
  const recipesReady = recipesLoaded || recipes.length > 0;
  const noRecipe = recipesReady && recipes.length === 0;
  const rowProps = (recipeId: string) => ({
    recipe: recipes.find((r) => r.id === recipeId),
    zoneId,
    zoneEquipments: equipments,
    aggregate,
  });

  return (
    <>
      <Panel title={t("behaviors.title")} count={mine.length + zoneModes}>
        {isAdmin && <ZoneModesSection zoneId={zoneId} />}
        {((recipesReady && !noRecipe) || mine.length > 0) && (
          <div>
            <SliceHeader
              icon={<ChefHat size={16} strokeWidth={1.5} />}
              label={t("recipes.title")}
              count={mine.length}
              action={
                !isAdmin || !recipesReady || noRecipe ? undefined : (
                  <div ref={pickerWrap} className="relative">
                    <SliceAddButton
                      onClick={() => setShowPicker((open) => !open)}
                      title={t("recipes.addRecipe")}
                    />
                    {showPicker && (
                      <RecipePickerPopover
                        recipes={recipes}
                        zoneId={zoneId}
                        onPick={(id) => {
                          setShowPicker(false);
                          setPickedId(id);
                        }}
                        onClose={() => setShowPicker(false)}
                      />
                    )}
                  </div>
                )
              }
            />

            {mine.length > 0 && (
              <div className="slice-rows">
                {blocks.map((block) =>
                  block.kind === "group" ? (
                    <RecipeGroup
                      key={`group-${block.recipeId}`}
                      recipeId={block.recipeId}
                      instances={block.instances}
                      recipes={recipes}
                      zoneId={zoneId}
                      zoneEquipments={equipments}
                      aggregate={aggregate}
                    />
                  ) : (
                    <RecipeInstanceRow
                      key={block.instance.id}
                      instance={block.instance}
                      {...rowProps(block.instance.recipeId)}
                    />
                  ),
                )}
              </div>
            )}

            {recipesReady && !noRecipe && mine.length === 0 && (
              <div className="flex items-center justify-center gap-2 px-4 py-3 text-caption text-text-tertiary">
                <span>{t("recipes.noActiveRecipes", { name: zoneName })}</span>
                {isAdmin && (
                  <button
                    type="button"
                    onClick={() => setShowPicker(true)}
                    className="text-primary hover:text-primary-hover transition-colors duration-150"
                  >
                    {t("recipes.addRecipe")}
                  </button>
                )}
              </div>
            )}
          </div>
        )}

        {recipesFailed && !recipesLoaded && (
          <div className="flex items-center justify-center gap-2 px-4 py-3 text-caption text-text-tertiary">
            <span>{t("recipes.loadFailed")}</span>
            <button
              type="button"
              onClick={() => void fetchRecipes()}
              className="text-primary hover:text-primary-hover transition-colors duration-150"
            >
              {t("common.retry")}
            </button>
          </div>
        )}

        {noRecipe && (
          <div className="flex items-center justify-center gap-2 px-4 py-3 text-caption text-text-tertiary">
            <span>{t("recipes.noneInstalled")}</span>
            {isAdmin && (
              <a
                href="#/plugins"
                className="text-primary hover:text-primary-hover transition-colors duration-150"
              >
                {t("recipes.openStore")}
              </a>
            )}
          </div>
        )}
      </Panel>
      {pickedId && (
        <AddRecipeForm
          zoneId={zoneId}
          recipes={recipes}
          initialRecipeId={pickedId}
          equipments={equipments}
          aggregate={aggregate}
          onClose={() => setPickedId(null)}
        />
      )}
    </>
  );
}
