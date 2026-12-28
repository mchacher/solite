# Plan of spec 122

## Tasks

1. The core's rule and `ofPlug`, with their tests.
2. The recipes and the zone's brightness.
3. The interface's rule and its surfaces, with their tests.
4. Living spec, `docs/sowel-subset.md`, Sowel's snapshot, D154, specs index, roadmap.

## Test plan (before the code)

| Criterion | Test |
| --- | --- |
| Two modules driven, from a recipe | `crates/core/tests/light_modules.rs` |
| Second module on; offline module left out | `crates/core/tests/light_modules.rs`, `ui/src/lib/light-modules.test.ts` |
| Metering plug, both orders; `ofPlug` in the API | `crates/core/tests/light_modules.rs`, `ui/src/lib/light-modules.test.ts` |
| Share of the scale; never the minimum | both |
| One refusal, the other driven | both |
| Page, row, tile, sheet, phone | `ui/src/components/equipments/lightModules.test.tsx` |
| One module: as today | both, and every existing test unchanged |
| Budgets | `memory_worst_case`, `validate.sh` |
