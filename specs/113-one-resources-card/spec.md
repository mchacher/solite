# Spec 113: one-resources-card

## Context

The Resources page shows two cards about the same box: "Resources" (spec 068: four bars in % of
the moment, the memories, the recipes, the storage) and, under it, "Health over time" (spec 112:
four lines over 24 h or 30 days, the memories as the lowest free KB). Seen on the box on
2026-12-07, the user found it heavy: the two memories appear twice, once in % used, once in KB
free, with nothing to tie the two figures together.

The user's decisions (2026-12-07), from a clickable mock (Artifact "Ressources, une seule carte",
version 2):

- one card;
- only the view over time; no separate view in % of the moment;
- no special design for a box that has just started: the same card, with short lines;
- the two memories in % used, as the bars were; Recipes and Storage as two small bars under the
  lines (the box keeps no history of them).

## Goals

- One "Resources" card on the Resources page, in place of the "Resources" and "Health over time"
  cards.
- The memories read in % used: the lines, their worst, the table and the verdict; the free KB
  stays as the pointer's second figure and when a total is missing (R2).
- Nothing the two cards showed that a user needs is lost: the verdict, the 24 h | 30 days toggle,
  the daily table, the active link, the recipes' and storage's figures, each recipe's share and the
  catalogue's last read. What is dropped is listed in R5.

## Out of scope

- The box, its routes and their JSON: unchanged (`GET /system/resources` and `GET /system/health`
  as specs 042, 068, 109 and 112 left them).
- The "Health" card (spec 065, the supervisor's mode and restarts): stays as it is, under the new
  card.
- A history of the recipes' share or of the storage.

## Requirements

### R1: One card

The Resources page shows, in this order, the "Resources" card (this spec) and the "Health" card
(spec 065). The "Health over time" card is no longer a card of its own. The new card reads, once
each when the page opens, `GET /system/resources`, `GET /system/health` and `GET /plugins` (the
recipes' names; when it fails, a recipe shows its id, as today).

From top to bottom:

1. **The title** "Resources" ("Ressources") and, at its right, **the badge** (R4).
2. **The error line**, under the title, when a route fails: one line, the first failure's text
   (`formErrorText`), even when both fail.
3. **The network line** (spec 109, unchanged): "Network: Wi-Fi", "Network: Ethernet, 100 Mbit/s"...;
   none when `network` is absent.
4. **A toolbar**: at its left the verdict's sentence (R2, "The verdict"), coloured as spec 112
   colours it; none for `empty`; at its right the segmented toggle "24 h | 30 days"
   ("24 h | 30 jours"), 24 h by default.
5. **The lines** (R2): Fast memory, Memory, Responsiveness, Wi-Fi signal (or Ethernet), then the
   axis ("24 h ago" ... "Now", or "30 days ago" ... "Now").
6. **Two small bars** side by side (one under the other below 480 px): Recipes and Storage, each
   with its % at the right and, under the bar, its figures as today ("555 KB of 784 KB"; for
   Recipes also "7 recipes installed out of 8 possible"), coloured as the Resources card coloured
   them (green below 70 %, orange 70 to 85 % included, red above, from the exact value), with the
   same rules for a missing figure (a bar whose figures are missing, `null` or a total or limit of
   0, is not shown).
7. **The foot**: two buttons side by side, each opening its panel in place under the foot, both
   closed by default (`aria-expanded`), independent (both can be open; Daily details' panel
   first):
   - "Daily details" / "Hide daily details" ("Détails par jour" / "Masquer les détails par jour"):
     spec 112's table (R2); shown when there is a day.
   - "Recipe details" / "Hide recipe details" ("Détail des recettes" / "Masquer le détail des
     recettes"): "Each recipe", one bar per script recipe with its name and the % of its own
     limit, a refused or failed recipe with its state and reason in the error colour, "No script
     recipe." when there is none, then the catalogue's last read and why a read failed (spec 068's
     "Show details", less what R5 drops); shown once the resources route has answered.

### R2: The lines

Spec 112's lines, with these changes:

- **The two memories in % used**: a point is `100 × (1 − lowestFreeKb × 1024 / total)`, held
  between 0 and 100, with `total` from `GET /system/resources` (`internal.total` for Fast memory,
  `psram.total` for Memory); the text shows the % rounded ("75 %"). Their labels: "Fast memory,
  highest use" and "Memory, highest use" ("Mémoire rapide, au plus haut", "Mémoire, au plus
  haut"). When the total is missing (`internal` or `psram` `null`, a total of 0, the resources
  route failed), that line stays in KB free as spec 112 drew it, with spec 112's label.
- **The memory lines wait for the resources route**: they are drawn once it has answered or
  failed, never first in KB then in %.
- **The colours do not change**: a point's colour still comes from its free KB against `limits`
  (`internalKb` 80 / 64, `psramKb` 30 % / 15 % of the total free); only the text and the drawing
  are in %. The dashed floor is the same floor (`floors.internalKb`, `floors.psramKb`) turned into
  % used the same way.
- **The scale of a memory line**: fitted to its points and its floor, as the other lines are, but
  never narrower than 10 % (centred on the points and the floor), so that a change of 1 % does not fill the
  line.
- **The worst of the period shown** under each line's label, in the line's unit, coloured by
  `limits`: "worst: 84 %" ("pire : 84 %"); the highest % for the memories, the longest wait, the
  weakest RSSI, the most minutes down; it follows the toggle (the 48 half hours, or the days
  shown). None while the line has no point.
- **The pointer** (spec 112's behaviour): the value of the point under the pointer, a tap or the
  arrow keys replaces the last value at the right, with its time or date; for a memory in %, also
  its free KB: "84 %, 60 KB free" ("84 %, 60 Ko libres"; no middle dot, D95).
- **Little history, 24 h**: the same card as with a full day; a line drawn from its first measured
  half hour, the half hours before it empty (spec 112's gaps).
- **Little history, 30 days**: the 30-day view always has 31 places, today at the right, the 30
  days before it to its left; a day not recorded is an empty place. Two recorded days are two
  points at the right end.
- **Nothing to draw**: when no line has a point, spec 112's "Collecting: the first point in up to
  30 minutes." (24 h) or "The first day closes at midnight." (30 days) in place of the lines; the
  bars and the foot still shown.
- **The table** (Daily details): the two memory columns in % used too, with the same totals; in KB
  free when the total is missing.
- **The verdict**: spec 112's sentences, with the memories' figures in %: "Watch: fast memory up
  2 % in 7 days" for `internalDown`, "Watch: fast memory used up to 84 %" for `internalLow`,
  "Watch: memory used up to 88 %" for `psramLow` (the verdict's KB turned into % of the total, the
  rise rounded to at least 1 %); in KB, spec 112's sentence, when the total is missing. (Open
  question 2.)

### R3: Platforms and failures

- **The Mac** (host): no memories (`internal` and `psram` `null`, the series all `null`): those
  two lines are not shown (spec 112's rule); the storage's total is `null`, so the Storage bar is
  not shown (spec 068's rule); the Recipes bar when script recipes are loaded.
- **Health fails**: the error line; no toolbar, no lines, no Daily details; the network line, the
  bars and Recipe details still there; the badge from the bars only.
- **Resources fails**: the error line; no network line, no bars, no Recipe details; the memory
  lines in KB free; the badge from the verdict and the lines.
- **Both fail**: the title and one error line, nothing else; no badge.

### R4: The badge

One badge at the right of the title, the worst of:

- the verdict: `stable` green; `watch` the colour of its signal (its value against `limits`;
  `restarts`: 1 incident in a day orange, 2 or more red);
- the last value of each line over the **24 h** (the last measured half hour), whatever the toggle
  shows, so the toggle never changes the badge;
- the Recipes and Storage bars.

"All good" ("Tout va bien") green, "Watch" ("À surveiller") orange, "Critical" ("Critique") red,
as the Resources card wrote them; no badge while nothing has answered, or when there is nothing to
colour. The badge now also counts the wait, the link and the restarts, which the bars' badge did
not (a weak Wi-Fi gives "Watch").

### R5: What the two cards showed and the one card does not

- The card's description ("The fill of Solite's memory, recipes and storage") and the bars' colour
  legend.
- The bars of the two memories: replaced by their lines.
- In "Show details": the Memory figures ("X KB of Y KB", "Highest since start: Z KB", the PSRAM's
  peak since the boot) and the Fast memory figures ("N KB free, M KB at the lowest. Safety floor:
  64 KB"): the lines carry the highest use over 24 h and 30 days, the dashed floor the safety
  floor, the pointer the free KB.
- The keys no longer used are removed from `messages.ts` (among them `resources.description`,
  `resources.legend*`, `resources.peak`, `resources.fastDetail`, `resources.showDetail`,
  `resources.hideDetail`, `health.title`); the implementer lists them in the report.

## Living spec delta

### docs/living-spec/README.md

- "Shows its resources", the last paragraph: the Resources page has one "Resources" card (the
  lines over time, the recipes and storage bars, the recipe detail; see "Shows its health over
  time") and the Health card; no separate "Health over time" card.
- The interface section: the paragraphs **The Resources card** (spec 068) and **The Health over
  time card** (spec 112) become one paragraph, **The Resources card**, saying R1 to R5 in the
  present tense: title, badge (what it counts), error line, network line, verdict in % and toggle,
  the four lines (memories in % used from the totals, colours from the free KB, the fitted scale,
  the worst of the period, the pointer with the KB free, the 30 places of the 30 days), the two
  bars with their figures, Daily details and Recipe details; the Mac and the failing routes; French
  and English.
- The History table: a row for 113.

### No longer true

To find and rewrite (feature skill 3.4): every sentence that names a "Health over time" card, a
"Resources card" with four bars, or "Show details" on that card:

- `docs/living-spec/README.md`: "Shows its resources", the interface's Resources page;
- `docs/architecture.md`: the Health over time row (line 47), the Interface row (line 61: "the
  Resources, Health over time and Health cards", "the Resources card shows four bars", "the cards
  are in `components/settings/`" for this card);
- `docs/design-system.md`: line 72, `components/resources/{HealthTrendsCard,HealthSparkline}.tsx`
  and its description of the card;
- the comments of `ui/src/components/resources/ResourcesPage.tsx`;
- the specs' index row of spec 112 is left as history.

## Acceptance criteria

- [x] The Resources page shows one "Resources" card, then the "Health" card; no "Health over time"
      card.
- [x] With the box's figures: the badge, the network line, the verdict in %, four lines with the
      memories in %, the worst under each label, the axis, the Recipes and Storage bars with their
      figures, the two closed buttons.
- [x] A memory point's % is `100 × (1 − free / total)`, held to 0..100; its colour is the one its
      free KB gives against `limits`; its floor is drawn at the floor's %; its scale at least 10 %
      wide.
- [x] Without a total, a memory line, its table column and the verdict are in KB free as in spec
      112; the memory lines never switch from KB to % while the page is open.
- [x] The pointer shows the point's % and its free KB, without a middle dot.
- [x] Two half hours only: the lines drawn at the right, the rest empty. Two days only, 30 days:
      two points at the right end.
- [x] Nothing measured: spec 112's collecting sentence, the bars and the foot still there.
- [x] Daily details and Recipe details open and close independently, with their labels; Recipe
      details on a box without script recipe says "No script recipe." and shows the catalogue line.
- [x] Health fails / Resources fails / both fail: as R3, one error line.
- [x] The badge is the worst of the verdict, the 24 h lines' last values and the two bars; the
      toggle does not change it.
- [x] The Mac: no memory line, no Storage bar.
- [x] French and English; Hybrid and Dark themes; at a phone's width no sideways scroll but the
      table's.
- [x] The interface's first load stays under its budget (200 KB gzip, D140), expected about equal
      or smaller (two cards made one, the legend and the memory bars gone); measured before and
      after, written in the result.

## Edge cases

- `internal.total` absent from a box that does not give it: Fast memory in KB free (R2).
- A free KB above the total (a figure read at another moment): the % held at 0.
- A memory line all `null` (the Mac): not shown.
- `scripts` empty and `runtime` absent: no Recipes bar; Recipe details says "No script recipe."
  and the catalogue line.
- No day yet: no Daily details button (spec 112's rule).
- Health answers before Resources: the memory lines wait.
- Both routes fail: the title, one error line, nothing else.

## Sowel contract

Nothing: the routes are Solite's own (specs 042, 112) and unchanged; Sowel has no such card.

## Decided with the user (2026-12-07)

1. The memory lines' scale is fitted, at least 10 % wide (a fixed 0 to 100 % would hide a 9 KB
   drop).
2. The verdict is in %.
3. The badge counts the wait, the link and the restarts too.

## How the user will check it

1. On the Mac, the host with the garage scenario: the Resources page with one card (no memory
   lines on the Mac, the Recipes bar); screenshots in an Artifact page with the box's figures
   mocked (full day, little history, a watch), Hybrid and Dark, desktop and phone.
2. On the box, after its update to this build: the page, the lines in %, the two buttons.

## Result (2026-12-07)

- `sh scripts/validate.sh --pre-merge` green; the interface's first load 153.3 KB gzip on main,
  153.9 KB with this change (budget 200 KB).
- Demo on the Mac (the host with the garage scenario, the box's figures mocked: 376 KB internal,
  2 MB PSRAM, Wi-Fi): a normal day, two half hours only, an incident, 24 h and 30 days, both
  details open, Hybrid and Dark, desktop and phone; approved by the user the same day.
- Code review: one blocking finding fixed (the badge read the verdict's incidents of all days as
  one day's), one should-fix done (the inbox line moved to `main`).
- The box: its page checked once the next release carries this build (the debug box runs signed
  releases).
