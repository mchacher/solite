# Architecture: Spec 120

## Overview

Sowel's repository (types, category table) -> extractor -> `contract/sowel-snapshot.json` ->
checks against the core's names and catalogue, with `docs/sowel-subset.md` for what differs.
The `Sowel contract` workflow runs the same test against Sowel's `main`, strict.

## Data

The snapshot gains `dataMeanings` and `orderMeanings` (every category of Sowel's two records:
`types`, `unit`, `accepts`, `whenTrue`, `counts`), so a category the box adds is already there.

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/tests/sowel_contract.rs` | left out, former names, meaning, strict mode |
| `crates/core/tests/category_table/mod.rs` | reader of Sowel's table |
| `contract/sowel-snapshot.json` | rewritten |
| `docs/sowel-subset.md` | Left out, Former names, Meaning deviations |
| `.github/workflows/contract.yml` | new, the `contract` job |
| `crates/host/tests/repo_security.rs` | the job's properties |
| `crates/core/tests/equipments.rs` | the 400 |
