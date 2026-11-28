# Plan 058

- [ ] 1. Core: one runtime for the engine, a context per recipe; the gate per call; the 8 / 4 / 16
      bounds; tests of 8 recipes together, removal and update.
- [ ] 2. The share: the current-recipe slot, the allocators (Mac wrapper, box `PsramAllocator`),
      the owner of a block; tests of an overrun failing one recipe only, of a loop.
- [ ] 3. Installs: the admission rule; `GET /system/resources`'s entries; the interface's
      Resources card if it shows per-recipe figures.
- [ ] 4. Memory: worst-case test with 8 recipes; QEMU's script phase with 8; memory budget, living
      spec, D88.
- [ ] 5. `validate.sh --pre-merge`; review.
- [ ] 6. On the box (a release): the 7 catalogue recipes installed, an instance each; internal RAM
      and PSRAM lowest points; a device's data reaching a recipe.

## Test plan
| Module | Scenario | Expected |
| --- | --- | --- |
| core | 8 recipes loaded, an instance each | all run; one runtime |
| core | a recipe allocating past 224 KB | that recipe failed, the 7 others answer |
| core | a recipe looping | stopped at 200 ms, others run |
| core | remove / update | share back to 0, context dropped |
| core | worst case, 8 recipes | under 1 MiB |
| QEMU | 8 scripts loaded | runtime total and shares logged, under 896 KB |
| box | 7 recipes installed | internal lowest > 64 KB, PSRAM lowest > 512 KB |
