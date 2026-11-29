# Plan: Spec 073

## Steps

- [x] 1. Living spec, D100
- [x] 2. admin-nav-items: groups and items; Sidebar and drawer
- [x] 3. The pages of R2; `RestartCard.tsx` split into its Restart and Factory reset parts; Settings, `settings-tab.ts` and their tests removed (tests moved to the pages); routes and redirects
- [x] 4. The dot and the pill's link
- [x] 5. Texts; docs; budget
- [x] 6. Box: the menu and the Version page's update

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| Sidebar | default | Maison with the tree, Modes, Administration with Logement, Connexions, Système captions and their items in Sowel's order, Log out; no Settings, no Énergie |
| Sidebar | collapsed | no captions; the Administration icon carries the dot when an update is available |
| Sidebar | box update available | the dot on Version and on the Administration header |
| Sidebar | a recipe update only | the dot on the Administration header, not on Version; Plugins' badge |
| Sidebar | collapsed, header click | `#/house` |
| Sidebar | on `#/house`, `#/sowel`, `#/version`, `#/resources` | the block open, the item marked |
| host | no update, no memory | no dot; Version the badge only; Resources the Recipes bar and Health |
| Sidebar | Maison click | the root zone |
| drawer | phone | the same entries from the same list |
| HousePage | open | the Home card; Save as before |
| SowelPage | open | the Link with Sowel card |
| VersionPage | open | the badge row, the Updates card, Restart |
| ResourcesPage | open | the Resources bars and Health |
| BackupPage | open | Backup, then Factory reset; the reset's confirmation and its call as before |
| pages | attached to Sowel (spec 064) | read only as before |
| routes | `#/version` loaded directly | the Version page |
| routes | `#/settings`, `?tab=general`, `?tab=system` | `#/house`, `#/house`, `#/version` |
| TopBar | the pill; "Set the location" | `#/version`; `#/house` |
| TopBar | each new page | its title |
| messages | the new keys | no U+00B7, no U+2014 |

## Validation

- [x] Validate command green (`--pre-merge`)
- [x] Agent review (Sonnet: routes, redirects, the dot), blocking findings fixed
- [x] Box run with the batch's release
