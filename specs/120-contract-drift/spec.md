# Spec 120: see Sowel's changes in CI, and check the meaning of the categories

## Context

Issue #238. Solite is a checked subset of Sowel, but the check saw only the snapshot checked in, so
Sowel's changes went unnoticed, and it compared names only. Design approved for this autonomous run.

## Goals

1. A new name in Sowel is reported within a day, without blocking an unrelated pull request.
2. A Sowel type or field left out on purpose is accepted by the check when listed with its reason.
3. The catalogue's types, units and directions are those of Sowel's category table.

## Out of scope

- Any new equipment type. Renaming `light_state` and `light_toggle` (issue #237). The new categories
  of issue #239.

## Requirements

### R1: the snapshot is current

Rewritten from Sowel's `main`, with its category table. Every difference is aligned or listed in
`docs/sowel-subset.md`: **Left out** (`home_battery`, `washing_machine`, `window`,
`Equipment.annexId`, `Equipment.cameraNotify`), **Former names** (`light_state`, `light_toggle`).
A row that is stale, or has no reason or issue, fails.

### R2: a type left out stays a clear 400

`POST` and `PUT /api/v1/equipments` with such a type answer `400 Invalid equipment type: <type>`;
`GET /api/v1/equipments?type=` answers `[]`; `annexId` and `cameraNotify` are ignored.

### R3: the nightly workflow

A workflow of its own, `contract.yml` (`Sowel contract`), apart from the nightly verdict of `ci.yml`:
`schedule` and `workflow_dispatch` only, Sowel's `main` checked out, `SOWEL_STRICT=1`:
any difference from the snapshot fails, named, with how to refresh. Without the repository, strict
mode fails.

### R4: meaning

Accepted types, unit and accepted ones, `whenTrue`, `counts` are in the snapshot; the catalogue is
held to them. Unit deviations listed: `voltage` in mV (battery), `brightness` without unit.
`generic` data are held by key (type, unit).

## Living spec delta

### docs/living-spec/README.md

- Changed: "every one of Sowel's 31 types" becomes 31 of Sowel's types, three left out and refused 400.
- Changed: the contract check's paragraph gains the category table, the left-out and former names,
  and the nightly strict job.

### No longer true

- living spec, architecture, `docs/sowel-subset.md`: "every Sowel type" rewritten as above.

## Acceptance criteria

- [ ] The snapshot is up to date, every difference aligned or listed with its reason.
- [ ] A new name in Sowel is reported within a day.
- [ ] Changing a unit or a type in the catalogue without the table fails a test.

## Edge cases

- A new Sowel category the box lacks: strict mode fails, the pull request check does not.
- A data without unit where the table has one: a failure, unless listed.

## Sowel contract

`src/shared/category-table.ts` (Sowel's spec 268), `src/shared/types.ts`.

## How the user will check it

`sowel_contract` green; Run workflow on `Sowel contract` shows the `contract` job.
