# Architecture: Spec 092

## Overview

```
box: GET /api/v1/system/supervisor  (unchanged, spec 036)
        |  read when Home starts and on each open of the live socket
        v
store/useSupervisor.ts  ->  components/layout/SafeModeBanner.tsx  ->  App.tsx (Home, under TopBar)
```

The host's `--force-safe-mode` only seeds `Home::set_supervision` (existing) for the served home.

## Data

`useSupervisor`: `{ status: Supervisor | null, fetch() }` in memory, nothing stored. `Supervisor` is
the type already in `ui/src/api/supervisor.ts`. Banner texts: keys `supervisor.banner.safe`,
`supervisor.banner.safe-bare`, `supervisor.banner.health` in both languages of `i18n/messages.ts`
(the `supervisor.*` family of the Health card). Colours: `bg-error` and `text-on-status` (the
solid error colour in both themes; `AttachedBanner` is the pale `bg-primary-light`); contrast checked in the screenshots.

## Files changed

| File | Change |
| ---- | ------ |
| `ui/src/store/useSupervisor.ts` | New: the store, `fetch()` swallows errors and keeps the last status |
| `ui/src/components/layout/SafeModeBanner.tsx` | New: the banner (`role="status"`, `AlertTriangle`, admin link `#/resources`) |
| `ui/src/components/layout/SafeModeBanner.test.tsx` | New: the Vitest scenarios of the plan |
| `ui/src/App.tsx` | `Home`: `useSupervisor.fetch()` in the start-up effect, for an administrator only; `<SafeModeBanner />` above `<AttachedBanner />` |
| `ui/src/store/useLive.ts` | `refetchAll`: the supervisor read, administrator only (as `useSowel`'s, no dedupe: two reads at first load) |
| `ui/src/store/useLive.test.ts`, `ui/src/App.test.tsx` | The "not read" lists stay; new assertions for an administrator |
| `ui/src/i18n/messages.ts` (+ `messages-text.test.ts` if it checks keys) | Three keys, fr and en |
| `crates/host/src/main.rs`, `crates/host/src/serve.rs` | `--force-safe-mode safe\|safe-bare`: parsed, `--serve` only, mandatory value, passed to `serve`, which calls the public `Home::set_supervision` (`crates/core/src/home/mod.rs:352`) after `load_home`; `USAGE` text |
| `crates/host/tests/` (an existing CLI-parsing or serve test file) | Scenarios of the plan |
| `docs/living-spec/README.md` (banner, host flag, the line about 2374), `docs/architecture.md`, `docs/commands.md` | The delta; the flag in the commands page |
| `docs/specs-index.md` | The row |

Not changed: `crates/core`, `firmware/`, the route, `docs/sowel-subset.md`.

## Reused

- `AttachedBanner` (spec 064): placement, `role="status"`, admin-only link by `useAuth`.
- `useSowel` (spec 064): store shape, error swallowed, read at start and in `refetchAll`.
- `getSupervisor` and `Supervisor` (spec 065); the Health card's reason texts stay on the card.
- `Home::set_supervision` and the `Status` of `supervisor_api.rs`'s `set_mode` for the host flag.
- Test helpers: `mockApi`, `resetStores` as in `SowelCard.test.tsx`.

## Memory and size

Interface: about 1 KB gzip on 131.7 KB (budget 170). Box: no new route, no state; one more small
`GET` per socket opening (about 150 bytes of JSON), served from RAM.

## Security

No new exposure. The route stays administrators' only (D105); the banner shows nothing to a logged-out
client.
