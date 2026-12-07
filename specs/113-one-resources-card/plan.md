# Plan: Spec 113

## Steps

- [x] 1. Living spec and architecture (the delta, the "No longer true" sentences)
- [x] 2. Core types and logic: not applicable (interface only)
- [x] 3. Adapters: not applicable
- [x] 4. API: not applicable (routes unchanged)
- [x] 5. Interface: `health-rows.ts`, `DaysTable.tsx`, the fixed scale of `HealthSparkline`, the
      new `ResourcesCard.tsx`, the page; the two old cards and their tests removed once carried
      over; the texts in French and English
- [x] 6. Tests (below)
- [x] 7. Validate (`--pre-merge`), screenshots in an Artifact page; the box pass comes with the next release (a build signed with the release key)

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| ui health-rows | `usedPercent(94, 385024)` (376 KB) | 75 (rounded text "75 %") |
| ui health-rows | Free above the total; free 0; total 0 or missing; free `null` | 0; 100; `null`; `null` |
| ui health-rows | A memory row with a total | the % series, the floor in %, the tone from the free KB (79 % used but 80 KB free: green) |
| ui health-rows | A memory row without a total | the KB series, spec 112's label and floor |
| ui health-rows | The worst of a span: memory, wait, RSSI, minutes down, all `null` | highest %, longest, weakest, most, none |
| ui health-rows | The badge: stable + green bars; watch orange; a red last value; a red bar; 2 incidents in a day; nothing | All good; Watch; Critical; Critical; Critical; no badge |
| ui health-rows | The verdict in %: `internalDown` 9 KB of 376 KB, `internalLow` 60 KB, `psramLow`; no total | "up 2 % in 7 days", "used up to 84 %", "used up to N %"; spec 112's KB sentence |
| ui health-rows | The scale of a memory line: points 74 to 76 %; points 20 to 80 % | at least 10 % wide around them; the points' own range |
| ui ResourcesCard | The box's figures, by default | one card: badge, network line, verdict, four lines in % with their worst, axis, Recipes and Storage bars, two closed buttons; no "Health over time" title |
| ui ResourcesCard | Pointer over a memory point | its time, "84 %, 60 KB free" (no middle dot) in place of the last value |
| ui ResourcesCard | Toggle on 30 days | one point a day, memories in %; the badge unchanged |
| ui ResourcesCard | Two recorded days, 30 days | 31 places, two points at the right end |
| ui ResourcesCard | Health answers before Resources | no memory line in KB first; drawn in % once Resources answers |
| ui ResourcesCard | Two half hours measured only | four lines with two points each, no other text |
| ui ResourcesCard | Nothing measured, no day | the collecting sentence, the bars, Recipe details; no Daily details |
| ui ResourcesCard | Daily details opened | spec 112's table, memory cells in %; closed again |
| ui ResourcesCard | Recipe details opened | a bar per recipe with its name (its id when `/plugins` fails), a refused one with its reason, the catalogue line; "Hide recipe details" |
| ui ResourcesCard | No script recipe (`scripts` empty, no `runtime`) | no Recipes bar; Recipe details says "No script recipe." and the catalogue line |
| ui ResourcesCard | Both buttons opened | both panels, Daily details first; each closes alone |
| ui ResourcesCard | Health route fails | the error under the title, the bars, Recipe details; no lines |
| ui ResourcesCard | Resources route fails | the error, the lines and verdict in KB free, no bars, no network line, no Recipe details |
| ui ResourcesCard | Both routes fail | the title and one error line; no badge |
| ui ResourcesCard | Nothing to colour (the Mac, nothing measured, no recipe) | no badge |
| ui ResourcesCard | The Mac's answers | no memory lines, no Storage bar; the wait line; the Recipes bar |
| ui ResourcesCard | `internal.total` missing | Fast memory in KB free, Memory in % |
| ui ResourcesCard | French | "Ressources", "Mémoire rapide, au plus haut", "pire : 84 %", "Détail des recettes" |
| ui ResourcesPage | The page | one Resources card, then the Health card |
| ui HealthSparkline | A scale given (`min`, `max`) | a point at its middle drawn at mid-height whatever the other points |
| ui budget | The first load | under 200 KB gzip; the figure before and after in the result |

Every scenario of the two removed test files (`HealthTrendsCard.test.tsx`,
`settings/ResourcesCard.test.tsx`) that still describes the card is carried into
`ResourcesCard.test.tsx` (tones at their edges, the table's "Off" and restart reasons, the Ethernet
day, the bar rules, the catalogue error): listed when carried, none dropped without a reason.

## Validation checklist

- [x] `sh scripts/validate.sh --pre-merge` green
- [x] Screenshots: full day, little history, watch; Hybrid and Dark; desktop and phone
- [x] Living spec and architecture say the one card in the present tense
