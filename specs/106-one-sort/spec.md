# Spec 106: one-sort

## Context

The footprint analysis of 2026-12-06 found `std`'s sort 21 times in the radio image, about 5.5 KB
of code run from flash each (94,352 bytes; 76,186 at `opt-level = "z"`): `std` copies its sort for
every element type and comparator. The code window is the ESP32's hard limit (3,342,336 bytes;
2,541,524 used after spec 105, 76 %). The user delegated the size work in autonomy (2026-12-06).

## Goals

1. One sort for the program, its body once in the image: about 55 KB less code run from flash.
2. Every list keeps exactly its order today.

## Out of scope

- The sorts inside dependencies (`serde_json`'s own maps, ESP-IDF's C code).
- Changing any order: same keys, same stability.

## Requirements

### R1: The sort

`crates/core/src/sort.rs`: `order(n, cmp)` sorts the indices `0..n` with a comparator passed as
`dyn` (a bottom-up merge sort, stable, n log n comparisons, two `Vec<usize>` of the list's length,
no stack buffer); `sort_by`, `sort_by_key` and `sort` apply that order to a slice by swaps, as
`std`'s `sort_by`, `sort_by_key` and `sort` (stable). The lists sorted are bounded (devices,
equipments, users, Wi-Fi networks, file names), so the two index vectors stay small.

### R2: Every sort goes through it

Every `sort*` call of `crates/core/src` and `firmware/src` (19, at `main` `081932a`) calls the
module instead; the unstable ones (`sort_unstable*`) become stable, which gives the same result
for their keys (each orders fully, or ties are equal values). A `BTreeMap` built by `collect()`
(which sorts with `std`) in the core's code is built by insertion instead (`zones/aggregate.rs`
twice); the error bodies' `serde_json::Map::from_iter` (`api/mod.rs`) likewise.

## Living spec delta

None: every answer, list order, log and file is the same. `Living-Spec: none — the same orders
through one sort; behaviour, API and logs unchanged`.

### No longer true

- `docs/memory-budget.md`: the size table gets a row; the levers table gets the shared sort.
- `docs/roadmap.html`: the inbox row "One shared sort instead of `std`'s per-type copies" → built
  (removed).
- `docs/decisions.md` D126's note on `optimize_for_size`'s sort stays true (std's sort is still
  built without it, and no longer called by our code).

## Acceptance criteria

- [x] The radio image's code run from flash is at least 50,000 bytes smaller than `main`'s
      (2,541,524 at spec 105).
- [x] The sort's tests: empty, one, sorted, reversed, equal, stability, the same order as `std`'s
      stable sort on 200 generated lists, 1,000 strings.
- [x] Every existing test passes unchanged (they check the lists' orders: devices, equipments,
      zones, dashboard, users, modes, Wi-Fi networks, file names).
- [x] On the box: the list answers (`/devices`, `/equipments`, `/zones`, `/users`, `/plugins`,
      `/plugins/store`, `/recipes`) identical before and after the flash; every stack at least 2 KB
      unused.

## Edge cases

- An empty list or a single element: returned as is, no allocation.
- Equal keys: kept in their first order (tested).
- A large list (1,000 items, tested): n log n; the index vectors are 8 KB on the Mac, 4 KB on the
  ESP32, in the heap, freed at once.

## Sowel contract

None: nothing exposed changes.

## How the user will check it

The box pass (autonomy; one flash with `--keep-storage`; reads only): the code size before and
after, the list answers compared, the `heap:` stack figures.

**Results (2026-12-06, the debug Dongle Max, flashed once with `--keep-storage`, reads only).**

- Size: the radio image's code run from flash 2,469,668 bytes (spec 105: 2,541,524; 71,856 less,
  74 % of the window); `validate.sh`'s size line: radio 3067 KB, 74 % of the slot (76 % before).
  3,743 bytes of `std`'s sort remain, in dependencies.
- Orders: `/devices`, `/equipments`, `/zones`, `/modes`, `/users`, `/plugins`, `/recipes` and the
  dashboard's widgets read before and after the flash: the same items in the same order; the only
  differences are dates the box had not yet set (read seconds after the boot, before the clock)
  and the Store, empty until the first automatic check reads the catalogue (spec 104).
- Stacks after the interface's 14 pages and an automatic check: engine 8 KB unused of 24, http 4 of
  12, script 19 of 32, api 12 of 16, `recipe` 12,832 of 20,480 bytes; internal RAM's lowest 84 KB;
  `load:` recipe call 61.2 ms. Every limit holds.
