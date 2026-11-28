# Spec 060: the recipe form as Sowel's (groups, equipments of every room)

Written on 2026-11-29 from the roadmap row "Recipe form as Sowel's". Sowel files read:
`src/shared/types.ts` (`RecipeSlotDef`: `group`, `constraints.crossZone`, `includeDescendants`;
`RecipeLangPack.groups`), `ui/src/components/recipes/AddRecipeForm.tsx` (`getEquipmentOptions`,
slot chunks, `recipeGroupLabel`), `ui/src/components/recipes/recipe-slot-helpers.ts`
(`groupSlots`), `ui/src/lib/recipe-i18n.ts`.

## Context
The box's form (spec 024) shows the slots in one flat list and offers an equipment slot the
room's equipments only. The core already keeps `group`, `crossZone` and `includeDescendants`
(`slots.rs`), serves them in `RecipeInfo`, and its check already accepts an equipment of another
room for a `crossZone` slot, and one below the room for `includeDescendants`
(`validate_equipments`). `state-trigger-light` declares `crossZone`; the form hides the choice.

## Goals
- Slots of one `group` (consecutive, as Sowel's `groupSlots`) sit together under the group's
  title: `i18n.<lang>.groups[key]`, else the key.
- An `equipment` slot offers: the room's equipments; with `includeDescendants`, the room's and
  its sub-rooms'; with `crossZone`, every room's. A name from another room is followed by its
  room's name.

## Out of scope
- The thermostat's mode switch on its card: Sowel's `presence-thermostat` exposes it as a recipe
  action (`actions`, `set_mode`, `RecipeActionDef`); the box has no recipe actions (script API,
  routes, `RecipeInfo.actions`). It stays a roadmap line ("Recipe actions, as Sowel's").
- Sowel's optional groups (hidden behind an add button): the box shows every group.
- Sowel's global equipment types (`weather`): the box has no such type.
- Any core change: validation already matches the form.

## Requirements
- R1: grouped slots show under a titled block; ungrouped slots as before.
- R2: the candidates of an equipment slot follow the three rules above, then `equipmentType`.
- R3: a `data-key` slot reads the aliases of an equipment chosen in another room.

## Living spec delta
The room's recipes paragraph says what the form offers (groups, equipments by constraint).
