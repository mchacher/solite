# Architecture: Spec 113

## Overview

An interface change only. The two cards of the Resources page become one component,
`ui/src/components/resources/ResourcesCard.tsx`, which reads both routes and lays out what the two
cards showed. The box, the core and the routes do not change.

```
ResourcesPage
├── ResourcesCard (new, resources/)      GET /system/resources + GET /system/health
│   ├── title, badge, network line
│   ├── toolbar: verdict, 24 h | 30 days
│   ├── SparkRow × ≤ 4 (HealthSparkline)  memories in % from the totals
│   ├── axis
│   ├── Recipes and Storage bars
│   └── foot: Daily details (DaysTable) | Recipe details (RecipeRow, catalogue line)
└── SupervisorCard (unchanged)
```

## Data

No new data. In the browser:

- `usedPercent(freeKb, totalBytes)`: `100 × (1 − freeKb × 1024 / totalBytes)` held to 0..100,
  `null` when `freeKb` is `null` or the total missing or 0.
- A memory row keeps its free KB series for the colour (`toneLower` against `limits`) and the
  pointer's text; the drawing and the text use the % series; its floor is
  `usedPercent(floor, total)`.
- The badge: the worst tone of the verdict, the rows' last values and the two bars.

## Files changed

| File | Change |
| ---- | ------ |
| `ui/src/components/resources/ResourcesCard.tsx` | New: the one card (R1 to R4) |
| `ui/src/components/resources/health-rows.ts` | New: the rows of the lines (from `HealthTrendsCard.tsx`), the memory rows in % (`usedPercent`), the worst of a span, the fitted scale (at least 10 %), the verdict's text in %, the badge's tone |
| `ui/src/components/resources/HealthTrendsCard.tsx` | Removed; its `SparkRow`, `DaysTable`, `tableRows`, tones and verdict text move to `health-rows.ts` and `DaysTable.tsx` |
| `ui/src/components/resources/DaysTable.tsx` | New: spec 112's table, its memory cells in % when a total is given |
| `ui/src/components/resources/HealthSparkline.tsx` | A scale given by the row (`min`, `max`); the 30-day view's 31 places |
| `ui/src/components/settings/ResourcesCard.tsx` | Removed; `Bar`, `RecipeRow`, `toneOf`, `percentOf`, `fastToneOf` move to `resources/ResourcesCard.tsx` or `resources/bars.tsx` |
| `ui/src/components/resources/ResourcesPage.tsx` | One card, then the Health card |
| `ui/src/i18n/messages.ts` | The new labels: "highest use", "worst", "KB free", "Recipe details"; the unused keys removed |
| Tests | `ResourcesCard.test.tsx` (new, from the two cards' tests), `HealthTrendsCard.test.tsx` and `settings/ResourcesCard.test.tsx` removed once their scenarios are carried over |
| `docs/living-spec/README.md`, `docs/architecture.md`, `docs/design-system.md` | The delta, the History row, the "No longer true" sentences |

## Reused

- Spec 112's `HealthSparkline`, `SparkRow`, the day table, the tones and the verdict texts.
- Spec 068's bars, colours, badge texts, the recipe rows and the catalogue line; spec 109's network
  line.
- The mock's layout (Artifact "Ressources, une seule carte", version 2), with Sowel's `card` and
  tokens only.
