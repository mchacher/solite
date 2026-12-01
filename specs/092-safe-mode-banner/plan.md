# Plan: Spec 092

## Steps

- [x] 1. Living spec delta applied (`docs/living-spec/README.md`), the standard user sentence too
- [x] 2. Tests written from the table (red)
- [x] 3. `useSupervisor` store, `SafeModeBanner`, three messages, `App.tsx`, `useLive.ts`
- [x] 4. Host flag `--force-safe-mode` (parse, `--serve` only, seed the status)
- [x] 5. Existing tests adjusted (the two "not read" lists)
- [x] 6. `docs/architecture.md`, `docs/commands.md`, no-longer-true sentences (grep `docs/design-system.md` for a banner or `AttachedBanner` row), a decision in `decisions.md` if wanted; one line in the roadmap inbox for the standard user's unexplained 503
- [x] 7. `check:bundle`, `validate.sh --changed`, screenshots Hybrid and Dark (desktop, phone)

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| `SafeModeBanner.test.tsx` | Mode `safe` | A `role="status"` line with "Safe mode", "automations are stopped", "updates still work", "tries again by itself" |
| `SafeModeBanner.test.tsx` | Mode `safe-bare` | The same line plus "home is not loaded" |
| `SafeModeBanner.test.tsx` | Mode `normal` | Nothing rendered |
| `SafeModeBanner.test.tsx` | Status not read yet (`null`) | Nothing rendered |
| `SafeModeBanner.test.tsx` | Administrator, safe mode | A "Health" link to `#/resources` |
| `SafeModeBanner.test.tsx` | French language | The French text ("Mode sûr") |
| `SafeModeBanner.test.tsx` | Unknown mode value | The `safe` text |
| `useSupervisor` (in `stores.test.ts`) | `fetch()` ok | `status` holds the answer |
| `useSupervisor` | `fetch()` fails (401, 403, 404, 500, network) after a good read | The last status is kept, no throw |
| `useSupervisor` | `fetch()` fails with no earlier read | `status` stays `null` |
| `App.test.tsx` | Administrator, route answers `safe` | The banner is on the dashboard and on another page (hash change) |
| `App.test.tsx` | Administrator, route answers `normal` | No banner |
| `App.test.tsx` | Login screen and setup screen with a `safe` mock | No banner, no read of the route |
| `App.test.tsx` | Standard user, route would answer `safe` | The route is not read, no banner (the existing "not read" assertion stays) |
| `App.test.tsx` | Attached to a Sowel and safe, administrator | Both banners, the safe-mode one first |
| `App.test.tsx` | A later read answers 401 | The login screen replaces the home, no banner |
| `App.test.tsx` | Older image: the route answers 404 | No banner, no error shown |
| `App.test.tsx` | The socket never opens (stays connecting) | The start-up read still shows the banner |
| `App.test.tsx` | Administrator, first load | The route is read exactly twice (start-up, first open), as `/system/sowel` |
| `useLive.test.ts` | Administrator: socket opens, drops, reopens | The route is read once per open; an answer changing `safe` then `normal` removes the banner |
| `useLive.test.ts` | Reopening after a failed read | The previous banner stays (accepted) |
| `useLive.test.ts` | Attached link and `safe` at the same open | Both stores filled, the two banners render together |
| `useLive.test.ts` | Standard session opens the socket (existing list) | `GET /system/supervisor` count 0, as today |
| `crates/host` tests | `--serve --force-safe-mode safe`, `GET /system/supervisor` | `mode` `safe`, `bootCause` `panic`, 3 restarts |
| `crates/host` tests | `--force-safe-mode safe-bare`, then a `POST` of a zone | `mode` `safe-bare`; 503 |
| `crates/host` tests | `--force-safe-mode` without `--serve` | Usage error, exit non-zero |
| `crates/host` tests | `--force-safe-mode` as the last argument (no value) | Usage error |
| `crates/host` tests | `--force-safe-mode` with a wrong value | Usage error |
| `crates/host` tests | `--serve` without the flag | `mode` `normal` (unchanged) |
| Health card tests | `SupervisorCard.test.tsx`, `ResourcesPage.test.tsx` | Unchanged and green |

30 scenarios (one row each, one test each).

## Validation

- [x] `sh scripts/validate.sh --pre-merge` green; `npm run check:bundle` under 170 KB gzip
- [x] Screenshots: safe and safe-bare, Hybrid and Dark, desktop and phone; none without the flag
- [x] Agent review done, blocking findings fixed
- [x] Demo seen and approved by the user
