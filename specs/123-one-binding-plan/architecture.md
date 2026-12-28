# Architecture: spec 123

- `crates/core/tests/fixtures/binding-plans.json`: the examples. `crates/core/tests/binding_plans.rs`
  builds them from the simulator's scenarios and compares; `ui/src/lib/binding-plans.test.ts` reads
  the same file.
- `crates/core/src/equipments/candidates.rs` (new): the channels of a device for a type, ported from
  `ui/src/lib/binding-candidates.ts`. `propose.rs` plans through it.
- `rules.rs` and `bindingUtils.ts` keep their tables: two languages, one file of examples.
- No new route, no new dependency, no stored data touched.
