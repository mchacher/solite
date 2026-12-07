# Spec 111: psram-margin

## Context

`docs/memory-budget.md` sums the PSRAM worst case: engine 1056 KB + transport 72 + workers' stacks
48 + TLS 64 + update 4 + backup 10 + scripts 784 = 2038 KB, then the three permanent stacks that
spec 099 counts (`api` 16 KB, `script` 32 KB, `health` 6 KB) make 2092 KB: **−44 KB** against the
2048 KB of PSRAM. It went below zero on 2026-12-05 when spec 099's stacks, D129's live seat (+32 KB)
and spec 095's workers (+8 KB) met on `main`. The user decided (2026-12-06, option A): lower the
scripts' ceiling just enough to be above zero again, with a margin of at least 8 KB, and touch
nothing else.

## Goals

1. The PSRAM worst case is above zero by at least 8 KB.
2. Nothing else moves: the engine, the stacks, the recipes' share, the API.

## Out of scope

- Any other line of the budget (the engine's ceiling, the stacks, the TLS session).
- The per-recipe share (`SCRIPT_MEMORY_LIMIT`, 224 KB): a script of 32 KB with 4 instances needs it
  (spec 053, D85); it does not derive from the runtime's limit.

## Requirements

### R1: The runtime's limit

`SHARED_MEMORY_LIMIT` (`crates/core/src/recipes/mod.rs`) is 732 KB, was 784 KB: 52 KB less, a
multiple of 4 KB. The sum becomes 1986 KB, then 2040 KB with the three stacks: margin **+8 KB**
(was −44 KB). The Mac's limit (`SYSTEM_SHARED_LIMIT`, twice the box's) follows: 1464 KB.

### R2: What follows from it

The install admission rule (the runtime less the smallest share at most the limit less 160 KB) now
reads 572 KB and the room a recipe may fill is smaller: at most 8 recipes still fit when each
holds what the QEMU run measures (8 scripts, 595,672 B before; the check stays). A recipe loses
nothing of its own share (224 KB); what is lost is the room the eight shares at their full size
would take together, which they never did (eight at 224 KB is 1792 KB, over both limits).
`/system/resources` reports the new limit for the runtime; each recipe's share (229,376 B) is
unchanged.

## Living spec delta

`docs/living-spec/README.md`: the three places that state 784 KB state 732 KB.

### No longer true

- `docs/memory-budget.md`: the scripts' 784 in the PSRAM sum (worst case and realistic home), the
  −44 KB margin, the `L − 54` formula, the table rows that name the 784 KB.
- Comments and tests that name 784 KB (`recipes/mod.rs`, `memory_worst_case*.rs`,
  `box_session_script.rs`' fixture).
- `docs/roadmap.html` (edited on `main` alone, D101, not in this branch): the inbox line "The PSRAM
  worst case below zero" and the mention in row 1 are closed by the session at the merge.

## Acceptance criteria

- [x] `SHARED_MEMORY_LIMIT` is 732 KB; the budget's margin reads +8 KB.
- [x] The Mac tests with script recipes are green; the QEMU script phase passes (eight scripts
      loaded under the new limit, the admission criterion kept).

## Edge cases

- The eighth recipe of the QEMU phase is refused by the admission rule: the spec stops and says
  so (the limit would need to be lower elsewhere, e.g. the recipes' admission room).
- A home with eight large installed recipes now reaches the limit earlier: the recipe is refused
  on install with the existing reason (it names the limit), nothing already installed is touched.

## Sowel contract

None: nothing exposed changes except a number in `/system/resources`.

## How the user will check it

`docs/memory-budget.md` reads +8 KB; `GET /system/resources` shows a runtime limit of 749,568 B.

**Result (2026-12-06).** QEMU (`validate.sh --pre-merge`): 8 scripts at 599,985 B of the 749,568 B limit, the 8th admitted with 41,270 B to spare; the box runs the limit from the release image 0.14.0 (its Resources card shows `limit 749568`).
The pull request's QEMU run then failed spec 098's room gate (room 149,687 B, below the 171,880 B measured at a 798,720 B limit): the gate compared rooms at two limits. Its baseline is now taken at the run's limit (`room_before_at` in `firmware/src/script_phase.rs`), so it still fails when the eight scripts take more, and passes a limit lowered on purpose.
