# Plan: Spec 069

## Steps

- [x] 1. Living spec updated (the delta), decision D96
- [x] 2. Ports: MarqueeName, ShutterIcons, equipment-row-layout, row-state-icon, power-reading, thermostat-state, setpoint, useSetpointCommit, useEquipmentState, ShutterControl, ThermostatCard (no power button)
- [x] 3. CompactEquipmentCard and ZoneEquipmentsView, cut to the box's types; EquipmentRow removed
- [x] 4. ZonePage: layout, header, the "+", empty states, Recipes in the right column
- [x] 5. Pills: shutter pill; commas
- [x] 6. Zone tree as SidebarZoneTree
- [x] 7. Middle dots and em dashes of these pages replaced; their tests
- [x] 8. Resources: internal RAM's colour rule
- [x] 9. Docs; the first load measured (gzip), the shutter and thermostat controls split into a lazy chunk if it passes 110 KB
- [ ] 10. Box: the garage's rows, the tree, the internal RAM's bar

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| ZonePage | a room with equipments and recipes | two-column grid classes; Equipments left, Recipes right |
| ZonePage | header | h1 and the hero lead; no "Add equipment" button in the header |
| ZonePage | the panel's "+" | the equipment form opens with the room chosen |
| ZonePage | an empty room | "Aucun équipement", the room's message, "Créer un équipement" opens the form |
| ZonePage | no room | the empty state with the Topology link |
| CompactEquipmentCard | light_onoff | the power button toggles (`state` order) |
| CompactEquipmentCard | light_dimmable | the brightness control sends its order |
| CompactEquipmentCard | light_color | the power button and the brightness slider (Sowel's compact row has no colour control) |
| CompactEquipmentCard | light with no state order | no control, the state as the reading |
| CompactEquipmentCard | switch with a power binding | on/off control, "<n> W" |
| CompactEquipmentCard | switch with no power binding | on/off only |
| CompactEquipmentCard | sensor | the first value and the battery alert; other values as extra readings |
| CompactEquipmentCard | shutter | open, stop, close send `shutter_move`; the slider sends `set_shutter_position`; the tile shows the position |
| CompactEquipmentCard | shutter that cannot stop | no stop button |
| CompactEquipmentCard | thermostat | inside temperature; the stepper sends `set_setpoint`; no power button |
| CompactEquipmentCard | thermostat with no setpoint | temperature only |
| CompactEquipmentCard | button / no binding | the generic row |
| CompactEquipmentCard | row click | the equipment's page opens; a control's click does not navigate |
| CompactEquipmentCard | every device offline | the minimal row, no control |
| CompactEquipmentCard | degraded | the icon-only badge |
| CompactEquipmentCard | disabled | no control, not dimmed |
| CompactEquipmentCard | refused order | the box's text under the row, gone after 5 s |
| ZoneAggregationPills | shutters | the shutter pill "1/2 ouverts, 40 %"-style text with a comma; no middle dot |
| CompactEquipmentCard | disabled sensor | its values, no control, no opacity class |
| CompactEquipmentCard | refused slider or stepper order | the box's text under the row |
| CompactEquipmentCard | three stepper clicks in a burst | one `set_setpoint` order |
| CompactEquipmentCard | narrow screen class | readings carry the give-way class, controls do not |
| ZoneTree | nested zones | chevrons; a click folds and unfolds; depth 0 open; the active branch open |
| ZoneTree | one root only | the root, no chevron |
| ZoneTree | a folded branch, then the active zone moves into it | the branch opens |
| ResourcesCard | internal RAM 97 KB, 80 KB, 64 KB, 63.9 KB free | green, green, orange, red; the floor in the detail; the badge "Critique" at 63.9 KB |
| messages | the keys of these pages, fr and en | no U+00B7, no U+2014 |
| Devices list | an unbound device | no em dash in its Equipment cell |
| Device page, Equipment list and page | an empty value, a joined path | no U+00B7, no U+2014 in the rendered text |
| zone-path, format | the path separator, the empty mark | no U+00B7, no U+2014 |
| Existing | equipment page, device page, recipes panel | their tests still pass, texts aside |

## Validation

- [ ] Validate command green (`--pre-merge`)
- [ ] Agent review done (Sonnet, the risky parts: the stretched link and the controls' clicks, the orders sent, the offline row), blocking findings fixed
- [ ] Demo seen and approved by the user
