# Spec 070: A zone's recipes as Sowel's

## Context

Third part of "the interface exactly as Sowel's" (roadmap, Next; the zone in two iterations, the
user, 2026-11-29). Spec 069 laid the zone page out as Sowel's and moved Solite's Recipes panel to
the right column unchanged. Sowel's right column is a **Comportements** / **Behaviors** panel
holding the zone's recipes as Sowel's `ZoneRecipesSection`: instances of one recipe grouped, an
alarm in red, the recipe's summary on the row, the settings in a dialog (a full page on a phone)
with Duplicate and Delete, the add form in a dialog, a picker filtered by what the zone holds, the
journal in a bottom sheet on a phone. Solite's panel has none of these.

## Goals

1. The right column holds Sowel's Behaviours panel, its Recipes slice inside.
2. The recipe rows as Sowel's `RecipeInstanceRow`, grouped as Sowel's `RecipeGroup`.
3. The settings as Sowel's `RecipeSettings` (dialog, full page on a phone) with Duplicate and Delete.
4. Adding a recipe as Sowel's: the picker filtered, the form in a dialog (`AddRecipeForm`).
5. No middle dot and no em dash in these texts.

## Out of scope

- The Modes slice of the Behaviours panel (spec 071: mode impacts the box does not have).
- The Activity panel (no activity feed on the box).
- The recipe form's fields: they are Sowel's already (spec 060), they move into the dialogs.
- Recipe proposals after a pairing (spec 063): unchanged, where they are.

## Requirements

### R1: The Behaviours panel

Sowel's `Panel` "Comportements" / "Behaviors" with the count of the zone's recipe instances (the
modes' count joins it with spec 071), in the right column of spec 069's grid. Inside, Sowel's
slice "Recettes" / "Recipes" (`SliceHeader`, the `ChefHat` icon, its count, a "+" opening the
picker). The panel is shown when the box has at least one recipe installed or the zone has an
instance (Sowel hides it otherwise); with no recipe installed and no instance, Solite's line "No
recipe is installed" with its link to Plugins stays (the box installs recipes, Sowel ships them).

### R2: The rows

- Sowel's `RecipeInstanceRow`: the grid `grid-cols-[32px_1fr_auto]`, `RecipeIconTile` (the alarm
  dot when in alarm), the name in `MarqueeName` as a button that opens the journal, the second line
  `instanceContextLine(equipments, summary)` (the equipments' names, three then `+N`, then the
  recipe's `state.summary` when it publishes one, joined by a comma), red when
  `isInstanceInAlarm` (`enabled` and `state.alarm === true`); the pills (Sowel's `CountdownTimer`
  for `timerExpiresAt`, the override badge, a `ModeCyclePill` per action of `type: "cycle"` the
  recipe declares); the switch; the "Réglages" / "Settings" button.
- Two or more instances of one recipe: Sowel's `RecipeGroup` (`groupZoneInstances`): the recipe's
  name once, then one line per instance, the group where its first instance was.
- Disabled: Sowel's look (the switch off, the row muted as Sowel's).
- An instance whose recipe is not installed: Solite's row stays (its id, "Recette non installée" /
  "Recipe not installed", its switch off and disabled, Delete confirmed), in Sowel's row layout.
- A switch refused: the box's text for 5 s, as today.
- Every `recipe.instance.*` event reads the instances again (a burst read once, then once more
  after 1 s), as today.

### R3: The journal

The name opens the journal: inline under the row on a desktop (Sowel's `RecipeJournal`, Solite's
reading every 5 s kept, with "No entries" and "The journal could not be read" when the first read
fails), in Sowel's `BottomSheet` on a phone (Sowel's `useIsMobile`, ported).

### R4: The settings

Sowel's `RecipeSettings`: a dialog on a desktop, a full page on a phone, the instance's form (spec
060's fields, filled from the instance), Save; at its foot, away from Save, **Dupliquer** /
**Duplicate** (Sowel's `DuplicateRecipeModal`: a zone picked, then `POST /api/v1/recipe-instances` with the
recipe id and new params: the zone slot set to the chosen zone, each equipment slot kept only for
the equipments the target zone holds, as Sowel's modal remaps them; the box's refusal shown, for
example a required slot the target zone cannot fill) and **Supprimer** / **Delete**
(confirmed, `DELETE /api/v1/recipe-instances/:id`). The journal's "Settings" button opens it too.
A recipe the box does not know (Solite's built-in of the host's `--recipe-script` aside) has no
settings, as today.

### R5: Adding a recipe

The slice's "+" opens Sowel's `RecipePickerPopover` (a bottom sheet on a phone) listing the
installed recipes whose needs the zone can meet (Sowel's `matchesEquipmentType` of
`lib/recipe-slots.ts` over the zone's own equipments, as Sowel's: not its sub-zones'; a recipe with
no equipment slot is always listed), then Sowel's `AddRecipeForm` in a
dialog (today's form, inline under the panel, goes). "Aucune recette active pour <zone>" /
"No active recipe for <zone>" and "Ajouter une recette" / "Add a recipe" when the zone has none.

### R6: Texts

No middle dot (U+00B7) and no em dash (U+2014) in these components' texts and messages (prefixes
`recipes.`, `behaviors.`, `recipeSettings.`), checked by the UI test of spec 068's kind.

## Living spec delta

### docs/living-spec/README.md, "Shows the home in the browser", "The room's recipes"

- Changed: the Recipes panel → the Behaviours panel with its Recipes slice (R1); the rows (R2: the
  groups, the alarm, the summary, the cycle pills); the journal in a bottom sheet on a phone (R3);
  the settings dialog with Duplicate and Delete (R4); the picker filtered and the add form in a
  dialog (R5).

### No longer true

- Same item: "picking one opens the form under the panel" → in a dialog; the "+" "lists the
  recipes (name, description)" → lists those the room's equipments can serve; "No recipe in
  <room>" and an "Add a recipe" link → "No active recipe for <room>" and "Add a recipe"; "Settings opens the form
  in a dialog, filled from the instance, with Save and Delete (confirmed)" → with Duplicate too;
  "the **Recipes** panel with the number of instances" → the Behaviours panel.

## Acceptance criteria

- [ ] The room's right column shows "Comportements" with its Recipes slice.
- [ ] Two motion-light instances in one room read as one group.
- [ ] A state-watch instance in alarm shows its row in red with its summary.
- [ ] Settings opens as a dialog; Duplicate makes the same instance in another room.
- [ ] "+" lists only the recipes the room's equipments can serve; the form opens in a dialog.
- [ ] On a phone: the journal in a bottom sheet, the settings as a full page.

## Edge cases

- A zone with no equipment: only the recipes with no equipment slot are listed.
- Duplicate refused by the box (a slot the target zone cannot fill): its text in the dialog.
- A recipe publishing no `summary`: the line holds the equipments only.
- An alarm on a disabled instance: no alarm.
- One instance of a recipe: a single row, no group.
- The budget: about 8 KB gzip more (the settings dialog, the bottom sheet, the group), first load
  about 108 KB of the 170 KB budget.

## Decisions taken for the user (2026-11-29, overrulable)

- The picker looks at the zone's own equipments only, as Sowel's (not its sub-zones').

## Sowel contract

Mirrors Sowel's UI files (`../sowel` at build time): `ui/src/components/recipes/ZoneRecipesSection.tsx`,
`RecipeInstanceRow.tsx`, `RecipeGroup.tsx`, `RecipeIconTile.tsx`, `RecipeSettings.tsx`,
`DuplicateRecipeModal.tsx`, `AddRecipeForm.tsx`, `RecipePickerPopover.tsx`, `RecipeJournal.tsx`,
`recipe-cycle.ts`, `ui/src/lib/recipe-rows.ts`, `ui/src/components/dashboard/BottomSheet.tsx`,
`ui/src/hooks/useIsMobile.ts`, the `behaviors.*` and `recipes.*` strings. The API is Sowel's
(`/recipe-instances`, `/plugins`), unchanged. Divergences, decision D97: the "not installed" row
and the "No recipe is installed" line kept (the box installs recipes), no Modes slice until
spec 071, every user treated as admin (one account).

## How the user will check it

On the box after the release: the garage's Behaviours panel, its motion-light row, a second
instance making a group, the settings dialog and Duplicate into another room, the picker.
