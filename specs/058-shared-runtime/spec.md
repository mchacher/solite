# Spec 058: one script engine for all recipes, a context each (8 recipes)

Chosen by the user on 2026-11-28 from spec 057's figures ("8 to 11, one engine"), in an autonomous
run ("enchaîne en autonomie").

## Context
Each script recipe has its own QuickJS runtime and context (spec 041, D74), held to
`SCRIPT_MEMORY_LIMIT` (224 KB) by the PSRAM allocator; `MAX_SCRIPT_RECIPES` is 4 (D85). Spec 057
measured in QEMU: a runtime about 19 KB, a context with its intrinsics 34 KB, the shim 35 KB; 4
recipes with one instance each hold 474 KB with a runtime each and 354 KB with a context each in
one runtime. QuickJS bounds memory per runtime, not per context, and collects garbage per runtime.

## Goals
- Up to 8 script recipes on the box, in one QuickJS runtime, each in its own context.
- The scripts' total memory stays within today's 896 KB line of the memory budget.
- A recipe that grows past its share fails alone, as today; the others keep running.
- Sowel's recipes unchanged; the API's answers unchanged.

## Out of scope
- Several recipes in one context (spec 057's third layout).
- More than 16 instances in all (`MAX_INSTANCES` stays 16, 4 per recipe at most).

## Requirements
### R1: one runtime, a context per recipe
- The engine holds one runtime for every script recipe; each recipe loads into a context of its
  own (its globals, its intrinsics, its shim), made at load and dropped at removal; an update drops
  the old context before making the new one (today's swap rule: its memory is counted as freed).
- `MAX_SCRIPT_RECIPES` 8; `MAX_INSTANCES_PER_SCRIPT` 4; `MAX_INSTANCES` 16.
- An installed script's source is read from its file when the runtime needs it again (a rebuild
  after a failure, an update's rollback), not kept in RAM: eight kept sources took the worst case
  over its 1 MiB ceiling. A script given by `--recipe-script` keeps its text.

### R2: the memory, shared and bounded
- The runtime's limit is `SHARED_MEMORY_LIMIT`, 896 KB on the box (the line of the memory budget,
  unchanged), twice that on the Mac (as `SYSTEM_MEMORY_LIMIT` today).
- Each recipe has a share, `SCRIPT_MEMORY_LIMIT` (224 KB): the bytes allocated while its code runs
  (its load, its calls, its timers), less those freed then, are counted to it; an allocation that
  takes it past its share is refused, and the recipe fails (today's rule for a refusal), the others
  do not.
- A collection runs before a recipe is failed for its share, and when the runtime passes 85 % of
  its limit (the collector's rule today, per runtime).
### R3: the time limit and the stack
- The 200 ms limit of a call and the 1000 ms of a load stay per call; the stack limit stays
  16 KB (the wrapped sources of spec 057 are not used: each recipe is a plain context).
### R4: installs
- The install admission rule: a recipe is installed when the runtime holds under its limit less
  160 KB (room for a 32 KB script and its instances, spec 053's figures) and PSRAM keeps its 512 KB
  reserve free; the refusal says which.
- The box's Resources card and `GET /system/resources`: each recipe's held bytes (its share as
  counted), the runtime's total and limit.

## Living spec delta
### docs/living-spec/README.md
- Script recipes: one runtime, a context each, 8 recipes, the share rule, the admission rule; the
  `scripts` entries of `GET /system/resources` (a recipe's share, the runtime's total).
### docs/memory-budget.md
- The scripts' line: one runtime of 896 KB, 8 recipes, measured figures (QEMU, box).
### docs/decisions.md
- D88: one runtime, a context per recipe, the share per recipe (replaces D74's runtime per recipe
  and D85's 4 recipes); why (spec 057), what is lost (a hard bound per recipe: a share counted by
  the allocator, approximate when one recipe frees what another allocated), the 2026-11-28 choice.

## Acceptance criteria
- [ ] 8 recipes load and run together on the Mac and in QEMU, one instance each; 4 instances for 4.
- [ ] A recipe that allocates past its share fails alone; the others answer their next event.
- [ ] A recipe that loops is stopped at 200 ms; the others run.
- [ ] Removing and updating a recipe frees its context; its share returns to 0.
- [ ] The worst-case memory test (1 MiB ceiling) with 8 recipes stays under its ceiling; the
      scripts' share of the budget stays 896 KB.
- [ ] On the box: the 7 recipes of the catalogue installed together, each with an instance; the
      internal RAM's lowest point over 64 KB; PSRAM's lowest over its 512 KB reserve; a device's
      data reach a recipe.
- [ ] `validate.sh --pre-merge` green (critical: QEMU included).

## Edge cases
- A block allocated during recipe A's call and freed during B's (a shared atom, a collection):
  counted back to A where the allocator can tell, else to the runtime only; the share never goes
  below 0.
- The runtime's limit reached while no recipe is past its share: the call that allocated fails
  (its recipe), as today when a runtime is full.
- A recipe's context dropped while a timer of it is pending: the timer is dropped with it.

## How the user will check it
Install the 7 recipes of the catalogue; the Resources card shows them all, the internal RAM over its
floor; each recipe's instance works.

Box (2026-11-29, release 0.4.0 over the air from 0.3.2): the 7 recipes of the catalogue installed
together (about 5 s each); the shared runtime holds 564 KB of 896 KB (355 KB with 4 recipes, where
4 runtimes held about 449 KB at 0.3.2); the internal RAM's lowest point 82 KB (floor 64 KB);
PSRAM's lowest 1,102 KB free (reserve 512 KB); the relay's data arrive. One instance ran (the
garage's `motion-light`): the box has no equipments for the other recipes' slots. Spec 058 is done.
