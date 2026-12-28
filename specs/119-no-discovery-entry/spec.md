# Spec 119: no Discovery entry

## Context

Issue #222, whose proposal is the maintainer's decision. Since spec 115 (D144) the sidebar's
Discovery entry has no screen of its own: it does what the Devices page's "Allow pairing" does.

## Goals

1. The menu has no duplicate of "Allow pairing".

## Out of scope

- Pairing from the Devices page, unchanged.

## Requirements

### R1: no entry

The sidebar and the drawer show no Discovery entry; the Connections group holds Plugins and Sowel.

### R2: no page

No `discovery` page, route or component. `#/discovery` and `#/discovery/<integration>` open the
dashboard like any address that names no page: no redirect to Devices, no pairing.

## Living spec delta

### docs/living-spec/README.md

- Changed: the Connections group (Discovery, Plugins, Sowel) -> (Plugins, Sowel).
- Removed: the **Discovery** item.

### No longer true

- docs/living-spec/README.md: "Connections group, after Discovery" (Plugins page) -> "Connections group".
- docs/design-system.md: the box's items name Discovery -> Sowel under Connections.
- docs/architecture.md: the Discovery entry as a shortcut -> removed.
- docs/roadmap.html (spec 115's notes): "the Discovery entry stays as a shortcut" -> gone (D151).
- scripts/e2e-sim.sh, tools/e2e/src/e2e.mjs: pairing through `#/discovery` -> "Allow pairing".

## Acceptance criteria

- [x] An administrator's sidebar and drawer show no Discovery entry
- [x] No `discovery` page or component is left in `ui/src/`; `#/discovery` opens the dashboard
- [ ] The living spec and the decisions say so; `sh scripts/validate.sh --pre-merge` passes

## Edge cases

- A bookmark on `#/discovery`: the dashboard, the address kept as typed.

## Sowel contract

None. Sowel keeps its per-integration Discovery screens; the box has one integration (D151).

## How the user will check it

The host on the demo garage: the Administration menu without Discovery, `#/discovery` showing the
dashboard, "Allow pairing" on Devices working as before.
