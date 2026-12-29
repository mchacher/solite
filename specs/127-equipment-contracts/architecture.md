# Architecture: spec 127

- `crates/core/src/equipments/contracts.rs` (new): `CONTRACTS`, one `Contract` per type with rules (`kind`,
  `source`, `besides`, `roles`), all `const`, in the flash; `USUAL_NAMES`, the alias a category gives on
  a type whose contract does not have it (the "Add" dialog, the orders of a thermostat).
- `rules.rs` keeps its functions (`relevant_data`, `relevant_order`, `resolve_alias`) and reads the table.
  `candidates.rs` asks it which part of a device a type takes, `propose.rs` what a sensor reads.
- `crates/core/tests/binding_plans.rs` writes `ui/src/lib/equipment-contracts.json` from the table with
  the fixture's variable (`SOLITE_WRITE_FIXTURES=1`), and compares it otherwise. `ui/src/lib/equipment-contracts.ts`
  loads it: the tables of `bindingUtils.ts`, `binding-candidates.ts` and `equipment-type-meta.tsx` go.
- The power of a channel type is not in its channels (`candidates.rs`): `plan` adds the device's own
  readings of the contract (`own_key`) when the device has one channel, and leaves them out of a
  one-output type when it has several.
- `energy/mod.rs`: `reconcile` displaces no meter; `HOUSE_METER_PLACES` (2) are left by `switch` and the types
  whose contract has an `own_use` role.
- `gate-state.ts` reads a gate's state under both names; the end-state word of a door is also told by the
  category `opening_state`, in the core and in the interface. Nothing else reads these categories: a pool cover is
  drawn from its position.
- `crates/core/tests/sowel_contract.rs`, `category_table/mod.rs`: Sowel's `equipment-contracts.ts` is read as
  its category table is, and kept in the snapshot (`contracts`, absent from a Sowel that has none).
- No new route, no dependency, no stored field.
