# Plan: Spec 067

One pull request.

## Steps
- [x] 1. Spec files, the index row, the roadmap rows, D94, the living spec.
- [x] 2. Core: `history/`, the hook in `Home::measures`, `api/history.rs`, `ROUTES`.
- [x] 3. Host and firmware: not applicable (the core's `Home` carries it; no adapter).
- [x] 4. API: the three routes (step 2).
- [x] 5. Interface: `Sparkline`, `getSparklineData`, the equipment page's line.
- [x] 6. Tests: `history.rs`, `memory_worst_case.rs`, `EquipmentDetailPage.test.tsx`; the
      subset table and the memory budget.
- [x] 7. `sh scripts/validate.sh --changed` (green); the full run with QEMU before the merge: to do.
- [ ] 8. Box: after the next release, the equipment page of a real sensor shows its curve after a
      few hours (nothing to flash for it).
