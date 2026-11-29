# Plan: Spec 068

## Steps

- [x] 1. Living spec updated (the delta), decision D95
- [x] 2. Core: `internal.total` in the resources; firmware probe
- [x] 3. UI ports: `settings-tab.ts`, `update-swap.ts`, `HeaderPill`, `useUpdateAvailable`, `UpdateOverlay`, `VersionBadge`
- [x] 4. UI store: update state fed by the events and the version read
- [x] 5. Settings page: tabs, header, General, System; Updates card cut; Restart through the overlay
- [x] 6. Resources: four bars, colours, badge, detail
- [x] 7. Backup page, route, Administration entry
- [x] 8. Top bar pill, sidebar dot, overlay mounted at the root
- [x] 9. Texts fr and en, no `·` or `—`; docs; budget
- [ ] 10. Box: the four bars with the real figures; an update from the badge

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| core resources JSON | box reading with a total | `internal` has `free`, `minFree`, `largestBlock`, `total` |
| core resources JSON | no reading (host) | `internal` is `null` |
| settings-tab | `system`, `general`, unknown, empty | system, general, general, general |
| update-swap | Sowel's cases (new version, later boot, same process, slow answer) | as Sowel's tests |
| SettingsPage | default | General tab: Home and Link with Sowel; no Backup card |
| SettingsPage | `?tab=system` | Resources, Health, Updates, Restart and reset |
| SettingsPage | tab click | the tab changes, the hash is not written |
| VersionBadge | version read | pill `v0.10.0`, check button, no red button |
| VersionBadge | update available | red `v0.11.0`; click opens the confirmation with the notes link |
| VersionBadge | `minVersion` above the running one | no red button, the title says why |
| VersionBadge | Update refused (409) | the server's text in the dialog, still open |
| VersionBadge | Update 200 | the overlay shows |
| VersionBadge | version read fails | nothing shown, the page works |
| VersionBadge | check refused (429) | the server's text under the header |
| UpdateOverlay | in progress, health answers a later boot | reloads |
| UpdateOverlay | health answers the same process | no reload |
| UpdateOverlay | health fails | keeps polling, no reload |
| UpdateOverlay | 3 minutes | the reload button |
| UpdateOverlay | progress event | its message shows |
| UpdateOverlay | error event | the failed overlay with the text, Close hides it |
| RestartCard | restart 200 | the overlay with the restart title |
| RestartCard | restart 409 | the server's text, no overlay |
| HeaderPill / Sidebar | update available | pill "1" linking to `#/settings?tab=system`, red dot |
| HeaderPill / Sidebar | none, or version unreadable | neither |
| ResourcesCard | box figures (43, 67, 62, 2 %) | four bars, green, "Tout va bien" |
| ResourcesCard | 69.6 %, 70.0 %, 85.0 %, 85.01 % | green "70 %", orange, orange, red; badge "Critique" |
| ResourcesCard | a recipe limit of 0 or null | that recipe's bar hidden |
| ResourcesCard | host (no memory) | Recipes and Storage only |
| ResourcesCard | nothing readable | no bar, no badge, the error text |
| ResourcesCard | total 0, used above total | % held in 0 to 100 |
| ResourcesCard | detail | the figure lines, one bar per recipe with its name and no version |
| ResourcesCard | a refused recipe | its state and reason instead of a bar |
| BackupPage | export and restore | the former card's tests, unchanged, on the page |
| Sidebar | Administration | "Sauvegarde" entry to `#/backup` |
| messages | the keys of these pages, fr and en | no U+00B7, no U+2014 |
| UpdatesCard | auto check | saved at once |
| UpdatesCard | `.sup` upload starts, then 413 | the overlay opens, then closes; the server's text under the input |
| VersionBadge | Update click | the overlay opens before the request answers |
| VersionBadge | Update request network error | the overlay stays and polls |
| VersionBadge | check finds nothing | "À jour" for 5 s |
| store | `minVersion` above the running one | no pill, no dot |
| UpdateOverlay | a progress event with no click (another browser) | the overlay shows |
| UpdateOverlay | a poll slower than 3 s | never two at once; a 5 s timeout ends it |
| UpdateOverlay | live stream reconnects | one poll |
| UpdateOverlay | Close on the failed overlay | failure and inProgress cleared |
| UpdateOverlay | shown with no session | above the login screen |
| SettingsPage | hash changes to `?tab=system` while open | System shows |
| SettingsPage | Today line | commas, no middle dot |
| Sidebar | on `#/backup` | the Sauvegarde entry is active |

## Validation

- [ ] Validate command green (`--pre-merge`)
- [ ] Agent review done, blocking findings fixed
- [ ] Demo seen and approved by the user
