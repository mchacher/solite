# Plan: Spec 075

## Steps

- [ ] 1. Living spec updated (the delta of `spec.md`)
- [ ] 2. Core types and rules: `crates/core/src/dashboard.rs`
- [ ] 3. Core operations: `home/dashboard_ops.rs`, cascades in `delete_zone` / `delete_equipment`, factory reset, backup's archive list
- [ ] 4. Adapters: not applicable (the impacts' storage handle is reused on the host and the box)
- [ ] 5. API: `api/dashboard.rs`, `ROUTES`, body caps, unknown fields ignored; contract test, snapshot, `docs/sowel-subset.md`; the zone orders added to `WRITABLE_WHILE_ATTACHED` (`ui/src/api/client.ts`)
- [ ] 6. Memory worst case: the file filled to its cap, the routes run with everything alive; `docs/memory-budget.md`
- [ ] 7. Interface: `useDashboard`, the API calls, `DashboardPage`, the tiles, the zone tiles, the phone card; the hash route and the menu entry; the texts
- [ ] 8. Interface, lazy chunk: the edit mode (dnd-kit), `AddWidgetModal`, `IconPicker`, `BindingsPicker`, `WidgetDetailSheet`; budget measured and written in `docs/design-system.md`
- [ ] 9. Docs: architecture, design system, decision D103, "No longer true" search (the roadmap row and inbox go to `main` alone, D101)
- [ ] 9b. Demo data: `scenarios/dashboard.json` (synthetic, one device per served kind) and `scripts/demo-dashboard.sh` (a zone, one equipment per device, through the API)
- [ ] 10. Screenshots (e2e or the dev server): empty state, a filled grid, edit mode, the Add window, phone width, Hybrid and Dark

## Test plan

| Module | Scenario | Expected |
| --- | --- | --- |
| `dashboard` (core, unit) | A widget serialised | Sowel's JSON: camelCase, absent optionals omitted, `createdAt` ISO |
| `dashboard` (core, unit) | Create body: equipment without `equipmentId`, zone without `family`, unknown `type`, family `awnings` | 400 each |
| `dashboard` (core, unit) | Label of 65 characters, icon of 33, 9 bindings, a binding of 33 characters | 400 each |
| `dashboard` (core, unit) | `config` with an unknown key | The key dropped, the rest kept |
| `tests/dashboard.rs` | `GET` with no file | 200 `[]` |
| `tests/dashboard.rs` | `POST` equipment, then zone | 201, `displayOrder` 0 then 1; `GET` lists both in order |
| `tests/dashboard.rs` | `POST` for an unknown equipment, an unknown zone | 400 `Equipment not found`, 400 `Zone not found` |
| `tests/dashboard.rs` | `POST` recipe with an unknown instance, with a known one | 400 `Recipe instance not found`, 400 `Recipe declares no tile` |
| `tests/dashboard.rs` | `POST` for an equipment of type `water_heater` | 400 `Equipment type not supported on the dashboard` |
| `tests/dashboard.rs` | The 33rd widget | 409 `Dashboard is full`, the file unchanged |
| `tests/dashboard.rs` | Long labels until the file would pass 8 KiB | 409 `Dashboard is full` |
| `tests/dashboard.rs` | `PATCH` label, then `label: null`, then an empty body | Label set, then omitted, then unchanged |
| `tests/dashboard.rs` | `PATCH` / `DELETE` an unknown id | 404 `Widget not found` |
| `tests/dashboard.rs` | `DELETE` | 204, gone from `GET` |
| `tests/dashboard.rs` | `PUT /order` reversed, with an unknown id, with 33 ids, with a number | Order reversed and unknown ignored; 400; 400 |
| `tests/dashboard.rs` | Delete the equipment of a widget, delete the zone of a zone widget | Their widgets gone from `GET` and from the file |
| `tests/dashboard.rs` | A widget whose equipment is missing from the file (written by hand) | Left out of `GET`, dropped at the next write |
| `tests/dashboard.rs` | A corrupt file, an oversized file | `GET` 200 `[]`, logged; the next `POST` writes a good file |
| `tests/dashboard.rs` | Attached to Sowel: `POST` | Accepted by the API (D91: the guard is the client's) |
| `tests/dashboard.rs` | `PATCH` whose longer label would pass 8 KiB | 409 `Dashboard is full`, the file unchanged |
| `tests/dashboard.rs` | A body with an unknown field; `label: ""`; `config: {}` | Ignored; stored, omitted in the answer; answered `{}` |
| `tests/dashboard.rs` | `PUT /order` with a partial list; an id listed twice | Listed ids get their index, the others keep theirs; the last index wins |
| `tests/dashboard.rs` | A body past 8 KiB | 413 |
| `tests/dashboard.rs` | Orphan widgets in a file with 32 entries | A new `POST` is accepted (orphans do not count) |
| `tests/dashboard.rs` | No storage handle | `GET` `[]`, `POST` 500 |
| `tests/dashboard.rs` | A binding of 32 accented characters (more than 32 bytes) | Accepted; 33 characters: 400 |
| `client.test.ts` | Attached: the four widget writes; a zone order | Refused by the client; the zone order sent |
| `tests/dashboard.rs` | A write while a backup reads the files | Refused as the impacts' |
| `tests/dashboard.rs` | Factory reset | The file removed, `GET` `[]` |
| `tests/full_backup.rs` | Export with widgets, restore on an empty box; restore an archive without the file | The same widgets; `[]` |
| `tests/sowel_contract.rs` | `DashboardWidget` from the API against Sowel's interface | Fields and casing match |
| `tests/memory_worst_case.rs` | The file at its cap with everything alive: list, create (refused), patch | Under the unchanged 1 MiB ceiling |
| Existing tests | Impacts, backup, zones, equipments | Unchanged and green |
| `DashboardPage.test.tsx` | Loading, error with Retry, empty (admin), grid | Spinner, Retry calls again, empty state with "add first widget", the tiles in order |
| `DashboardPage.test.tsx` | Attached to Sowel | No Edit, no Customize; tiles still act |
| `EquipmentWidget.test.tsx` | A light tile clicked; a dimmable's slider; a shutter's stop; a thermostat's +; a sensor with `visibleBindings`; a switch; a button | The order sent; only the chosen values shown; the generic tile for the button |
| `EquipmentWidget.test.tsx` | An offline equipment; an equipment whose type is not served | Sowel's offline look; the generic tile |
| `MobileWidgetCard.test.tsx` | Phone width: a light's tap, a shutter's tap | The light toggles; the detail sheet opens with the shutter's controls |
| `DashboardPage.test.tsx` | `equipment.removed` for a shown tile | The tile disappears |
| `ZoneWidget.test.tsx` | Lights 2 of 3 on: All on, All off, brightness when all dimmable (none when one is not) | "2 / 3", `allLightsOn` / `allLightsOff` / `allLightsBrightness` sent |
| `ZoneWidget.test.tsx` | Shutters: mean position, open / close; Stop shown only when every shutter can stop | The means; `allShuttersStop` only then |
| `ZoneWidget.test.tsx` | Heating: mean temperature, power on / off, setpoint + | `allThermostatsPowerOn` / `PowerOff` / `allThermostatsSetpoint` sent |
| `ZoneWidget.test.tsx` | Sensors; a zone with nothing of the family | The aggregated values; `dashboard.noEquipments` |
| `WidgetGrid.test.tsx` | Edit mode: delete, rename; a drop | `DELETE`, `PATCH` label; `PUT /order` with the new list |
| `AddWidgetModal.test.tsx` | Equipment tab lists only the served types of the zone; Zone tab with four families | A `water_heater` is not listed; no awnings |
| `App.test.tsx` / `zones` | Empty hash, `#/dashboard`, `#/zone/<id>` | Dashboard, dashboard, the room |
| `Sidebar.test.tsx` | The menu | "Accueil" first, then "Maison" |
| `messages-text.test.ts` | The new texts | No middle dot, no em dash |
| Bundle | `npm run check:bundle` | First load under 170 KB; it fails if `index.html` references the chunk holding dnd-kit |

## Validation

- [ ] Validate command green
- [ ] Agent review done, blocking findings fixed
- [ ] Demo seen and approved by the user
