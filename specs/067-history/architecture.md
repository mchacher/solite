# Architecture: Spec 067

## Files
- `crates/core/src/history/mod.rs` (new): `History` (at most `MAX_HISTORY_SERIES` series of
  `MAX_HISTORY_BUCKETS` half-hour buckets), `record`, `aliases`, `sparkline`, `query`
  (`Aggregation`, `Resolution`, `Point`), `recorded(alias, category)`. No I/O, no clock of its
  own: the time is a parameter.
- `crates/core/src/home/mod.rs`: `Home.history`; `Home::measures` records each numeric reading of a
  bound data (one scan of the equipments' bindings, as the events already do); `Home::history()`.
- `crates/core/src/api/history.rs` (new): the three routes; `api/mod.rs`: `ROUTES` (3 rows) and
  the dispatch.
- `ui/src/api/history.ts` (new, `getSparklineData`), `ui/src/components/history/Sparkline.tsx`
  (Sowel's, unchanged), `EquipmentDetailPage.tsx` (the line), `i18n/messages.ts`.
- Tests: `crates/core/tests/history.rs`, `memory_worst_case.rs` (+ `worst_case/mod.rs`),
  `EquipmentDetailPage.test.tsx`.

## Decisions
- **Mean per half hour, 8 series, 48 buckets**: the memory decides (D94). The worst case had 4.5 KB
  under the ceiling; a series is packed (48 `f32` means in a ring, the number of the last bucket, a count: about 230
  bytes), so 8 series are about 1.9 KB. A first version with a `VecDeque` of 8-byte buckets and an
  `f64` sum took 3.8 KB, leaving 1.6 KB under the ceiling: too little, so it was packed.
  Doubling a bound (16 series, or min and max kept) would exceed the ceiling, which is not raised.
- **Recording in `Home::measures`**, where the events of the clients and the recipes are made: the
  one place that sees a reading with its device data (type, category) and the equipments. The
  recorded set is a function of alias and category (`recorded`), after Sowel's defaults, not a
  stored flag.
- **`raw` means the half-hour bucket**: the finest the box keeps; Sowel's `resolution` has no
  value for it, so `raw` is the nearest and the doc says so (D94).
- **First come, first kept** for the 8 series: simple, predictable; a smarter pick (by category
  priority, by recency) would be a rule to explain. Stale series are pruned only when a place is
  wanted, so no deletion hook is needed.
- **Time and the clock**: milliseconds since the epoch as everywhere (`now`); nothing before
  `CLOCK_SET_AFTER_MS`. A bucket number is `ms / 1_800_000` as a `u32` (it holds 245,000 years).
- **Days are UTC** in `1d` (the box has the home's time zone setting, but a day bucket of a
  24-hour window crosses at most one boundary; Sowel aligns on its server's zone). A deviation
  noted in D94, to revisit if `1d` is used.

## Memory
`History` is 8 x about 230 bytes (a packed series), about 1.9 KB, in the worst
case and the realistic home alike. A query builds a `Vec` of at most 49 buckets and the points
(at most 49): about 2 KB, short-lived, on an HTTP worker.
