# Plan: Spec 065

One pull request.

## Steps
- [x] 1. Living spec and docs: D92, subset, roadmap, index.
- [x] 2. Core: the three events, `UpdateEvents`, the sends in the update path, `/health`.
- [x] 3. Interface: the Supervisor card, the update events on the Firmware update card.
- [x] 4. Tests, `sh scripts/validate.sh --changed`.
- [ ] 5. Box (the user): an update shows its progress; `curl /health` with and without a token.

## Test plan
| Module | Scenario | Expected |
| --- | --- | --- |
| health | no token, a bad token, no account | 200, `status` and `uptime` only |
| health | a live token, two devices | adds `integrations`, `devices`, `version` |
| health | safe mode | integration `error`, still 200 |
| health | POST, PUT, DELETE; `ROUTES` | 405; the route is listed |
| health | the uptime text | Sowel's `formatUptime` |
| events | every variant | serialised, named, in `NAMES` (`events.rs`, `sowel_contract.rs`) |
| release | a check finds 9.9.0; one finds nothing newer | one `available`; none |
| release | a pull | progress at most about every 10 %, `verifying`, `installed` |
| release | a failed check in a pull; an up-to-date pull | one `error`; none |
| update | an upload, then a truncated one | 12 progress events; one `error` |
| ui | Supervisor card: normal, safe, unknown reason, error | texts, the safe line |
| ui | live events; the update card | the store is fed; the message, the error, a new read |
| contract | `sowel_contract.rs` | green, Deviations unchanged |
