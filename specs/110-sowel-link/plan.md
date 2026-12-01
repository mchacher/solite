# Plan: Spec 110

A design kept for a later build: no step is started. Each increment of the box is built by
`/solite-feature` from its own spec folder, which cites 110, copies its part of this plan and
checks it against the code and Sowel's `origin/main` of that day. Sowel's slices are built in
Sowel's repository from its spec 230.

## Steps

- [ ] The user approves this design and Sowel's spec 230
- [ ] The roadmap's delta applied on `main` (the spec's "Roadmap delta")
- [ ] 110a. Attached and still editable: living spec; the interface's read-only rule and banner
      removed, the card's text and address; Sowel's token through the standard allow-list plus its
      detach; the tests; a decision that supersedes D91's read-only part; a box session (attach
      with a code, the token's rights, a sensor paired while attached)
- [ ] Sowel 230-A, 230-B, 230-C, 230-D, in Sowel's repository, each against the Mac's host, then
      against the box
- [ ] 110b. Discovery, if kept: the measure of ESP-IDF's `mdns` on the box first (flash, lowest
      internal RAM, the 1 MiB ceiling), shown to the user; then the announce; then Sowel's 230-E

## Test plan

### 110a

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| api (gate) | Sowel's token, `GET` of devices, zones, equipments, recipes, recipe instances, modes, health | 200 each |
| api (gate) | Sowel's token, an equipment's order and a zone's order | Accepted, as a standard session's |
| api (gate) | Sowel's token, `DELETE /system/sowel` | 204, the token refused at once after |
| api (gate) | Sowel's token, `DELETE /zones/:id`, `POST /equipments`, a binding, `POST /recipe-instances`, `PUT /settings`, `POST /backup`, the factory reset, the pairing window | 403 `Admin access required`, the body not read |
| api (gate) | Sowel's token, `GET /users`, `/backup`, `/settings` | 403 |
| api (gate) | An administrator's session while attached, the same writes | Accepted (unchanged) |
| api (gate) | Sowel's token, `GET /me` and `PUT /me/preferences` | As before 110a (no account behind the token) |
| api (gate) | A link made before 110a (`sowel.json` of spec 064), the token after the update | Reads and orders pass; a zone's deletion is 403 |
| live | Sowel's token on `/ws`; then a detach | Accepted; closed 4001 (unchanged, spec 064) |
| ui client | Attached, a `PUT` on a zone | Sent (no `AttachedError`) |
| ui App | Attached | No banner; the pages as detached |
| ui Dashboard | Attached, an administrator | The edit button is there |
| ui SowelCard | Not attached, a code shown | The code, its time left, the address of the page |
| ui SowelCard | Attached | The Sowel's name, address and date; the new text; Detach |
| Existing behaviour | The pairing code, the pairing, the rate limit, `sowel.json`, the rollback case | Spec 064's tests pass unchanged |

### 110b

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| firmware (box run) | The image with `mdns`, the realistic home | Flash, lowest internal RAM and the engine ceiling written in `docs/memory-budget.md`; the user decides |
| firmware (box run) | `dns-sd -B _solite._tcp` from the Mac | The box listed with its name, version and attached state |
| firmware (box run) | An attach, then a detach | The attached record follows within a minute |

## Validation

- [ ] Validate command green
- [ ] Agent review done, blocking findings fixed
- [ ] Demo seen and approved by the user
