# Spec 112: health-trends

## Context

The Resources page shows the box's memory now and its lowest since the boot; nothing shows how it
evolves. A slow leak or a box that degrades after days is only seen as a trend, which is what the
month in an annex must answer ("does it hold?"). The user asked for it on 2026-12-06, inside
release 0.14.0, "with a careful experience".

## Goals

1. The last 24 hours of the box's health as small curves on the Resources page.
2. One summary per day, kept 30 days across restarts, as a table that answers "is it degrading?"
   at a glance.
3. Nothing to install, no serial cable; readable on a phone.

## Out of scope

- Sowel reading or charting these (roadmap inbox: a Sowel issue later).
- Alerts or notifications (the "Notifications" row).
- Per-recipe history.

## Requirements

### R1: What is measured

Every half hour (the 24 h history's step, spec 067), for that half hour:
- **internal RAM**: the lowest free seen (sampled every minute by the engine's probe), in KB;
- **PSRAM**: the lowest free, in KB;
- **responsiveness**: the longest home-lock wait (the `load:` figure), in ms;
- **link**: Wi-Fi RSSI in dBm (the half hour's lowest), or Ethernet up/down (minutes down).
48 points per series, in RAM (bounded: 4 series × 48 points, about 1 KB), lost at a restart (the
day summary keeps the day).

### R2: The day summary

At the end of each local day (the home's time zone, midnight; or at the first save after the
clock is set when the box was off at midnight), one record: date; internal RAM lowest; PSRAM
lowest; longest lock wait; uptime that day (minutes); restarts that day with their reasons (the
supervisor's, at most 4 named + a count); flash writes that day; link (Wi-Fi with its worst RSSI,
or Ethernet with its minutes down). Kept in a ring of **30 records** in a file of its own written
**once a day** (a slot file, spec 089, so a power cut never loses it; about 3 KB). The current day
is shown live from RAM, flagged "today".

### R3: API

`GET /api/v1/system/health` (Solite's own, behind the token, administrators): `{"series": {"internalKb":
[...48], "psramKb": [...], "lockMs": [...], "link": [...]}, "step": "PT30M", "from": "<ISO>", "days":
[{date, internalMinKb, psramMinKb, lockMaxMs, uptimeMin, restarts: [{reason, count}], flashWrites,
link: {kind, worstRssi?|downMin?}, today?}]}`; nulls for half hours not yet measured.

### R4: The interface (Resources page)

A **"Health over time" card** under the current resources, with Sowel's card, tokens and the
existing 24 h chart component (the equipment page's history, spec 067). Simplified on the user's
decision of 2026-12-07: « Je n'afficherai pas par défaut toutes les données des jours précédents.
Point. Il faut simplifier au max en se focalisant sur la vue graphique, éventuellement donner plus
de détails en dévoilant quelque chose par la UX. »
- **By default**: the one-line verdict and the four sparkline rows, no table, no intro text.
- **A one-line verdict** at the top: "Stable over the last N days" when every day is green and
  RAM lowest has not dropped by more than 4 KB from the first to the last day; otherwise
  "Watch: <the worst signal>" (e.g. "internal RAM down 9 KB in 7 days").
- **Four sparkline rows**, each: label, the last value, a line with the floor drawn as a thin
  dashed line (internal RAM 64 KB; PSRAM the reserve), coloured like the existing bars (green /
  orange / red against the same thresholds); a tap or hover shows the point's time or date and
  its value.
- **A segmented toggle "24 h | 30 jours"** ("24 h | 30 days") switches the four rows between the
  48 half hours and one point per day from `days` (the oldest left, today right, a day off as a
  gap), with the same floors and colours; on the 30-day view a day with an incident is marked by
  a short tick at the top of each line.
- **"Détails par jour"** ("Daily details"), a disclosure closed by default (a button with
  `aria-expanded`), opens the per-day table: one row per day, newest first, today on top;
  columns date, RAM min, PSRAM min, longest wait, uptime, restarts, link; each cell coloured by
  the same thresholds; a restart cell names its reasons on hover/tap; a day the box was off shows
  "off".
- On a phone the table scrolls horizontally inside the card; the verdict and sparklines stay.
- Empty states: "Collecting: the first point in up to 30 minutes" (24 h view) / "The first day
  closes at midnight" (30-day view).
- French and English; no raw colour; the UI's gzip budget raised from 170 to 200 KB (D140: the
  5 MB slots, spec 107, freed the room; the first load stays measured).

### R5: Precisions (decided while building, the user asleep)

- **Where the samples come from**: the engine's loop takes one sample a minute (monotonic clock),
  under the home lock it already holds: the free internal RAM and PSRAM from the home's memory
  probe (the one the recipe installs read; none on the Mac), the longest lock wait of that minute
  (a second maximum in the load meter, taken and reset by the sample; the `load:` line keeps its
  maximum since boot), the flash writes since boot and the Wi-Fi RSSI from a feed the box gives
  (none on the Mac), the link kind and the Ethernet's up/down from the active link the box already
  sets (`network`, spec 109: up while it has a speed). In safe mode the engine does not run: no
  sample; that start is counted by the next run's first sample (below).
- **Half hours**: aligned on the wall clock's half hours (:00, :30, UTC). Before the clock is set
  the minutes are kept in one pending half hour, merged into the first dated one.
- **Restarts**: each start of the engine adds one restart to its day, with the supervisor's boot
  cause (`power-on` included), at its first sample. The starts that ended before theirs (a crash
  loop into the safe mode) are counted then too, from the supervisor's kept record (code review,
  B2): the file keeps the run whose restart it holds (`run`: the record's boots since the power-on
  and the supervisor clock at that boot); the first sample adds the boots between that run and
  this one, under the supervisor's last incident (`other` when it kept none). Fewer boots than the
  file's, or a supervisor clock gone back, is a new power-on: its first start counts as
  `power-on`, the others under the last incident. The Mac has no record: no such count; a day is coloured by its incidents only (the reasons the supervisor
  counts toward the safe mode): 0 green, 1 orange, 2 or more red. At most 4 reasons named, the
  rest in one `{"reason": "other", "count": n}` entry.
- **A restart mid-day**: a stop that saves (an asked restart, an update, the supervisor's last
  rung, the console's flush) also writes the day so far into the file; the next start finds that
  record with today's date and continues it (minimums, maximum, sums). A crash or a power cut
  loses the figures since the last midnight, never the closed days; the day still counts the
  restart and its reason.
- **Late clock**: the day of the minutes taken before the clock was set is the local date of the
  engine's start; when that date is not today, that day is closed at the first dated sample.
- **The file**: `health.json`, `{"version":1,"run":{"boots","clockMs"}|null,"days":[[date,
  internalMinKb, psramMinKb, lockMaxUs, uptimeMin, [[reason, count]...], flashWrites, link,
  worstRssi, downMin, wifi]...]}` (`link` the day's last kind, `"w"`, `"e"` or `null`; `downMin`
  `null` when Ethernet was not the link that day; `wifi` 1 when Wi-Fi was; compact rows: 30 days
  take about 2.5 KB, at most 5 KB), written and read typed (no JSON tree: the box would hold its
  small nodes in internal RAM; review S2), at most 8,128 bytes; on the box in `health.slots`,
  one region of two slots of 2 sectors (16 KiB), kept open like `energy.slots` (no directory
  write); FatFS's `max_files` goes from 7 to 8 (one more file slot, about 4.6 KB). Not in the
  backup; a factory reset keeps it (it is the box's, not the home's).
- **Colours**: internal RAM as the Resources card (red under 64 KB, orange under 80 KB); PSRAM as
  the Memory bar in % used (orange from 70 %, red above 85 %, from the PSRAM's total); lock wait
  orange from 20 ms (D124's threshold for step 3), red above 100 ms; Wi-Fi orange under -70 dBm,
  red under -80 dBm; Ethernet orange from 1 minute down, red above 5. The core sends these limits
  in the answer, the interface colours from them, and the verdict uses the same.
- **Dashed lines**: internal RAM 64 KB, PSRAM the install reserve (512 KB), lock wait 20 ms, Wi-Fi
  -70 dBm, Ethernet none.
- **Verdict**: computed by the core over today and the kept days; the worst signal is the reddest,
  ties in this order: restarts, internal RAM low, internal RAM down, PSRAM low, lock wait, link.
  "Internal RAM down" is orange (a trend).
- **The chart**: the equipment page's `Sparkline` is Sowel's component, ported unchanged, which
  fetches an equipment's series; the health rows draw with the same SVG (sizes, stroke, gradient)
  in a sibling component that adds the dashed line, the colour and the hover/tap, so the Sowel
  port stays unchanged.
- **The embedded interface's bound**: `crates/ui-embed/tests/embed.rs` bounds the whole
  interface packed in the image (the application, its lazy chunks and the hotspot's page) at the
  first-load budget plus 10 KB: 195 KB, 180 before (188,942 bytes with this card; the budget plus 10 KB would be 210, the lower bound keeps lazy-chunk growth seen).
- **A link changed in a day**: a lost cable restarts the box on Wi-Fi (spec 109); the day keeps
  its Ethernet minutes down beside its Wi-Fi RSSI (review S1): `link` in a day is `{kind,
  worstRssi?, downMin?}`, the kind the day's last, each figure present once that link was used;
  the table shows both ("-55 dBm, Ethernet 2 min down"), coloured by the worse, and the verdict
  sees the minutes down.
- **Answer extras**: `linkKind` (`wifi`, `ethernet` or `null`), `limits`, `floors` and `verdict`
  beside R3's fields; `lockMs` with one decimal; `link` points are the half hour's lowest RSSI on
  Wi-Fi, its minutes down on Ethernet, `null` for a half hour of the other kind.

## Living spec delta

### docs/living-spec/README.md

- New: "Shows its health over time": R1 to R4, the file and its bound, the route.
- The Resources page: the new card.
- `docs/design-system.md`: the budget 200 KB.

### No longer true

The budget figure (170 KB) wherever stated; the roadmap row "Ready for a month alone" (the trend
part built).

Corrected in this change: `docs/design-system.md` (first load under 170 KB, now 200 KB);
`docs/memory-budget.md` (the interface's budget 170 KB; the mount's 7 file slots, now 8 with
`health.slots`; the engine's worst-case figure); `docs/architecture.md` (the Resources page's
cards: the Resources and Health cards, now with Health over time between them; the saved files);
`docs/living-spec/README.md` (the Resources page's cards; the slot files, `health.slots` beside
`state.slots` and `energy.slots`); `docs/sowel-subset.md` (the administrator-only reads).
`.claude/agents/code-reviewer.md`, `.claude/agents/spec-reviewer.md` and
`.claude/skills/solite-feature/SKILL.md` (the interface's budget, 200 KB). `docs/roadmap.html` is
changed on main only (D101).

## Acceptance criteria

- [ ] Core: the half-hour lowests from minute samples; the day record at local midnight, at a late
      first save, across a restart (the day's partial figures kept? the restart starts a new partial
      merged into the same date); the starts that crashed before their first sample counted; a lost
      cable's minutes kept after the restart on Wi-Fi; the ring at 30 (the 31st drops the oldest); the verdict rules;
      JSON shape (tests).
- [ ] UI: by default the verdict and the four lines, no table; the toggle switches the lines
      between 24 h and 30 days; the disclosure opens the table; empty states, a phone width, the
      colours at the thresholds, French and English (tests and screenshots Hybrid and Dark).
- [ ] Box: after 1 hour, two points per series in the API and on the page; the file written once
      at the day's end (or forced by a test hook only in the measuring image), the flash-write
      count +1 per day.

## Edge cases

- Clock not set: points kept, dated once the clock is set; no day record before.
- A restart mid-day: the day merges the before and after (same date), restarts +1 with its reason.
- Box off over several days: those days are absent ("off" in the table).
- Time zone change: the day closes at the new midnight.
- The file corrupt: the slot's other copy (spec 089), else an empty history (logged).

## Sowel contract

None (Solite's own route and file).

## How the user will check it

Screenshots of the card (Hybrid, Dark, phone width) with real box data after an hour; the morning
after, the first day closed. Result: (to fill).
