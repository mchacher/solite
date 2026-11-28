# Architecture: Spec 060

Interface only. `ui/src/types.ts`: `RecipeSlotDef.group`, `constraints.crossZone`,
`constraints.includeDescendants`, `RecipeLangPack.groups` (Sowel's fields).
`ui/src/lib/recipe-i18n.ts`: `recipeGroupLabel`. `ui/src/lib/recipe-form.ts`: `slotEquipments`
(the room's, the room's and below from the zone tree, or all), `groupSlots`.
`components/recipes/RecipeForm.tsx` merges the room's equipments with the home's
(`useEquipments`) and reads the tree (`useZones`); `recipe-fields.tsx` shows the room's name beside
an equipment of another room. Core and API unchanged: `validate_equipments` (`slots.rs`) already
accepts what the form offers.
