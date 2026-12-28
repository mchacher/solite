# Plan: spec 124

- [x] 1. The tile's defect in a failing test.
- [x] 2. `binding-lookup.ts` and its tests; the comparison of the former and the new rules.
- [x] 3. The screens converted; the test that refuses a rule written in a screen.
- [x] 4. The recipe engine's two lookups on one function.
- [x] 5. Docs: living spec, design system, index, roadmap, decision D156.
- [x] 6. Agent review; `--pre-merge`.

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| lookup | A category, an alias and a pattern that all match | The category's point |
| lookup | No category, an alias and a pattern | The alias's point |
| lookup | Nothing plays the role | None |
| light tile | A yes/no setting listed before the switch | The switch's order is sent, once |
| phone | The same light, tapped | The same order and value as the tile |
| screens | A file names a light's or a cover's category | The test names it |
| recipes | A light bound under other aliases | `get` and `order` find it by category (existing test) |
