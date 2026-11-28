# Plan: Spec 060

## Steps
- [x] 1. Types, `recipeGroupLabel`, `slotEquipments`, `groupSlots`.
- [x] 2. `RecipeForm`: group blocks, candidates by constraint, zone name beside a foreign equipment.
- [x] 3. Living spec, design-system table, roadmap, `sh scripts/validate.sh --changed`.

## Test plan
| Module | Scenario | Expected |
| --- | --- | --- |
| lib/recipe-form | consecutive slots of a group | one chunk each, order kept |
| RecipeForm | `crossZone`, `includeDescendants`, plain equipment slots | every room's, room and sub-rooms', room's |
| RecipeForm | a group of two slots | a titled `group` with both, others outside |
| core (existing) | `crossZone` slot accepts another room's equipment | `script_recipes` test, unchanged |
