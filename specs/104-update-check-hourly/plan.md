# Plan: Spec 104

## Steps

- [x] 1. Living spec, README and D133 (replaces D67) updated
- [x] 2. Core types: not applicable (no new Sowel type)
- [x] 3. Core logic: `AUTO_EVERY_MS`, default on, `AutoCheck` with the catalogue step, `read_catalogue` shared
- [x] 4. Adapters: host `serve.rs` and firmware `radio_engine.rs` call `AutoCheck::run`
- [x] 5. API / WebSocket: not applicable (no new route or event)
- [x] 6. Interface: the toggle and its label (EN, FR); screenshots Hybrid and Dark
- [x] 7. Tests (below), each checked once by breaking the code
- [x] 8. What this change makes false searched for and corrected
- [x] 9. Mac demo, then the box pass (one, `--keep-storage`)

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| core `release.rs` | Setting unset (`the_automatic_check_never_runs_when_off` :2231 changed: unset and `""` are now on) | A ticket at 10 min |
| core `release.rs` | Setting `""` | A ticket at 10 min |
| core `release.rs` | Turned on again (`"false"` → unset) after 10 min | A ticket at the next ask |
| core `release.rs` | Setting `"false"` | No ticket, ever (10 min, 2 h) |
| core `release.rs` | Setting `"true"` | A ticket at 10 min (unchanged) |
| core `release.rs` | Interval (`..._then_every_24_hours` :2241 becomes `..._then_every_hour`) | No ticket before 10 min; ticket at 10 min; none at 10 min + 59 min; ticket at 1 h 10 min |
| core `release.rs` | Failed manifest read | Next ticket one hour later, not a minute, not a day |
| core `release.rs` | The check runs on a thread of its own (box without `recipe` thread) | Next ticket a day later |
| core `release.rs` | Busy or clock unset (unchanged) | Asked again a minute later |
| core `release.rs` | Fills the cache, never writes (unchanged) | As today |
| core `recipe_install.rs` | Nominal: auto check with a recipe at 1.0.0, catalogue at 1.1.0 | `GET /plugins` names `latestVersion` 1.1.0 with no refresh asked; manifest cached |
| core `recipe_install.rs` | Restart (a new home, no catalogue held) | No `latestVersion` until the automatic check, then present |
| core `recipe_install.rs` | Catalogue read fails after a good one | Last list kept (`latestVersion` still there), `catalogue.error` set, manifest cached |
| core `recipe_install.rs` | Manifest read fails | Catalogue still read |
| core `recipe_install.rs` | No recipe key | Catalogue URL never fetched, manifest fetched, no catalogue error |
| core `recipe_install.rs` | Internal RAM too low at the catalogue's turn | Catalogue URL never fetched, manifest result kept |
| core `recipe_install.rs` | Refresh right after the automatic check | 200, not 429 |
| core `recipe_install.rs` | Refresh while the automatic check holds its mark | 409 `Update check already in progress` |
| core `recipe_install.rs` | Setting `"false"` | No ticket, so no catalogue read |
| core `recipe_install.rs` | Network down (both URLs fail) | Last catalogue and cached manifest kept, `catalogue.error` set, next ticket one hour later |
| core `recipe_install.rs` | Check or pull asked while the automatic check holds its mark | Check 409 `Update check already in progress`; pull 409 `Update already in progress` |
| core `recipe_install.rs` | Restart asked while the automatic check holds its mark | `restart_refusal` answers the running check's 409 |
| firmware | No thread per check | Not testable on the Mac: code review, then the box pass (`update-check` thread never started in the log, `heap:` after two checks) |
| core build without `script-recipes` | Catalogue step absent | Builds (validate's core build without the feature) |
| host `update.rs` | Setting values (unchanged) | `"true"`, `"false"`, `""` accepted; `"yes"` 400 |
| core `memory_worst_case.rs` | Worst case (unchanged) | Green: the catalogue is already counted |
| ui `VersionPage.test.tsx` | Setting unset | Checkbox checked, new label |
| ui `VersionPage.test.tsx` | Setting `"false"` | Unchecked |
| ui `VersionPage.test.tsx` | Unchecking / checking | Sends `"false"` / `"true"` (the whole settings map, as today) |

## Validation

- [x] `sh scripts/validate.sh --pre-merge` green
- [x] Agent review done, blocking findings fixed
- [x] Mac demo seen; box pass done, result in the spec
