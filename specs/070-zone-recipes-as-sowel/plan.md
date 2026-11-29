# Plan: Spec 070

## Steps

- [x] 1. Living spec updated (the delta), decision D97
- [x] 2. Ports: recipe-rows, recipe-cycle, RecipeIconTile, RecipeGroup, BottomSheet, useIsMobile
- [x] 3. RecipeInstanceRow and ZoneRecipesSection as Sowel's, in the Behaviours panel
- [x] 4. RecipeSettings with DuplicateRecipeModal and Delete
- [x] 5. RecipePickerPopover filtered, AddRecipeForm in a dialog
- [x] 6. Texts fr and en, no `·` or `—`; docs; budget measured
- [ ] 7. Box: the garage's panel, a group, Duplicate, the picker

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| recipe-rows | two instances of one recipe and one of another | one group where the first was, one single |
| recipe-rows | alarm on an enabled, on a disabled instance | true, false |
| recipe-rows | context line with and without a summary | "Lampe, Porte ouverte" / "Lampe" |
| ZoneRecipesSection | a room with instances | the Behaviours panel, the Recipes slice and its count |
| ZoneRecipesSection | no recipe installed, no instance | the "No recipe is installed" line with the Plugins link |
| ZoneRecipesSection | recipes installed, no instance | "No active recipe for <room>" and "Add a recipe" |
| RecipeInstanceRow | an instance in alarm | the red line, the alarm dot |
| RecipeInstanceRow | a cycle action | its pill; a click sends the action |
| RecipeInstanceRow | the switch refused | the box's text for 5 s |
| RecipeInstanceRow | recipe not installed | the label, the switch disabled, Delete confirmed |
| RecipeJournal | name click on a desktop / on a phone | inline / in the bottom sheet |
| RecipeSettings | open from the row and from the journal | the dialog filled from the instance; Save sends the params |
| RecipeSettings | phone | a full page |
| DuplicateRecipeModal | another zone picked | `POST /recipe-instances` with the params and the zone |
| DuplicateRecipeModal | refused | the box's text in the dialog |
| RecipeSettings | Delete confirmed | `DELETE /recipe-instances/:id` |
| RecipePickerPopover | a room with a light only | only the recipes it can serve, and the ones with no equipment slot |
| AddRecipeForm | a recipe picked | the form in a dialog; Create sends it; a refusal stays in the dialog |
| DuplicateRecipeModal | target zone lacks an equipment of a slot | that slot emptied; the box's refusal for a required one shown |
| RecipeSettings / AddRecipeForm | spec 060's behaviours inside the dialogs | a required slot left empty refused, crossZone and descendants options, lux threshold and buttons shown as before |
| ZoneRecipesSection | a burst of instance events | one read, then one more after 1 s |
| RecipeJournal | first read fails; no entries | "The journal could not be read"; "No entries" |
| ZoneRecipesSection | no instance, "Add a recipe" | opens the picker |
| RecipeInstanceRow | a recipe the host does not know | no Settings button |
| RecipePickerPopover | a zone with no equipment | only the recipes with no equipment slot |
| RecipePickerPopover | phone | a bottom sheet |
| RecipeInstanceRow | alarm on a disabled instance; no summary; one instance | not red; equipments only; a single row |
| messages | the prefixes of R6 | no U+00B7, no U+2014 |

## Validation

- [ ] Validate command green (`--pre-merge`)
- [ ] Agent review (Sonnet, the risky parts: Duplicate's params and zone, Delete, the filter), blocking findings fixed
- [ ] Demo on the box seen by the user
