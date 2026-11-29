# Architecture: Spec 070

## Overview

```
useRecipes (instances, recipes, store events) ─> ZoneRecipesSection (Sowel's, in the Behaviours Panel)
   ├─ groupZoneInstances ─> RecipeGroup | RecipeInstanceRow (alarm, summary, pills, switch, Settings)
   ├─ RecipeJournal (inline) | BottomSheet (phone)
   ├─ RecipeSettings (dialog | full page) ─ DuplicateRecipeModal, Delete
   └─ "+" ─ RecipePickerPopover (filtered) ─ AddRecipeForm (dialog)
```

Interface only: no core, host, firmware or API change.

## Data

None new. `RecipeInstance.state` (already served) gives `summary`, `alarm`, `timerExpiresAt`,
`overrideMode`; a recipe's actions of `type: "cycle"` come from its info (already served).

## Files changed

| File | Change |
| ---- | ------ |
| `ui/src/components/recipes/ZoneRecipesSection.tsx`, `RecipeInstanceRow.tsx`, `RecipePickerPopover.tsx`, `RecipeJournal.tsx` | Sowel's versions, adapted (hash links, one account, Solite's not-installed row) |
| `ui/src/components/recipes/RecipeGroup.tsx`, `RecipeIconTile.tsx`, `recipe-cycle.ts` | ports |
| `ui/src/components/recipes/RecipeSettings.tsx`, `DuplicateRecipeModal.tsx`, `AddRecipeForm.tsx` | Sowel's, adapted to host Solite's `RecipeForm` and `recipe-fields.tsx` (spec 060) instead of Sowel's `recipe-form-fields.tsx`; Sowel's `text-roles` from Solite's `ui/Modal.tsx` constants |
| `ui/src/lib/recipe-slots.ts` (`matchesEquipmentType`), `ui/src/components/recipes/useZoneOptions.ts`, `recipe-slot-helpers.ts` | ports, with Solite's `lib/recipe-i18n.ts` and `lib/api-error.ts` for Sowel's helpers |
| `ui/src/lib/recipe-rows.ts` | port |
| `ui/src/components/dashboard/BottomSheet.tsx`, `ui/src/hooks/useIsMobile.ts` | ports |
| `ui/src/components/recipes/RecipeForm.tsx`, `recipe-fields.tsx` | kept (spec 060's fields), hosted by the dialogs |
| `ui/src/components/home/ZonePage.tsx` | the Behaviours panel in the right column |
| `ui/src/i18n/messages.ts` | Sowel's `behaviors.*`, `recipes.*` strings, fr and en |
| `docs/living-spec/README.md`, `docs/decisions.md` (D97), `docs/design-system.md` (budget: about 8 KB gzip more, first load about 108 KB of 170 KB; "Recipes panel" searched there and in `docs/architecture.md`) | as the spec says |

## Reused

Sowel's files named above; Solite's `RecipeForm` and its fields (spec 060), `useRecipes`, the
journal's 5 s read, the `CountdownTimer` and override badge already in Solite's row.
