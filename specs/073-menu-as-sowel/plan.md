# Plan: Spec 073

## Steps

- [ ] 1. Living spec, D100
- [ ] 2. admin-nav-items: groups and items; Sidebar and drawer
- [ ] 3. The pages of R2; Settings removed; routes and redirects
- [ ] 4. The dot and the pill's link
- [ ] 5. Texts; docs; budget
- [ ] 6. Box: the menu and the Version page's update

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| Sidebar | default | Maison with the tree, Modes, Administration with Logement, Connexions, Système captions and their items in Sowel's order, Log out; no Settings, no Énergie |
| Sidebar | collapsed | no captions; the Administration icon carries the dot when an update is available |
| Sidebar | update available | the dot on Version and on the Administration header; none otherwise |
| Sidebar | Maison click | the root zone |
| drawer | phone | the same entries from the same list |
| HousePage | open | the Home card; Save as before |
| SowelPage | open | the Link with Sowel card |
| VersionPage | open | the badge row, the Updates card, Restart |
| ResourcesPage | open | the Resources bars and Health |
| BackupPage | open | Backup, then Factory reset |
| routes | `#/settings`, `?tab=general`, `?tab=system` | `#/house`, `#/house`, `#/version` |
| TopBar | the pill; "Set the location" | `#/version`; `#/house` |
| TopBar | each new page | its title |
| messages | the new keys | no U+00B7, no U+2014 |

## Validation

- [ ] Validate command green (`--pre-merge`)
- [ ] Agent review (Sonnet: routes, redirects, the dot), blocking findings fixed
- [ ] Box run with the batch's release
