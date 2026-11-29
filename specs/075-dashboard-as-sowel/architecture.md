# Architecture: Spec 075

## Overview

```
browser ── GET/POST/PATCH/DELETE/PUT /api/v1/dashboard/widgets ──> api::dashboard (core)
                                                                       │
                                     Home::dashboard_* (home/dashboard_ops.rs)
                                                                       │ read_capped / write
                                     the storage handle of the impacts (Home::impact_files)
                                                                       │
                       host: FileStore            box: JobStorage (a thread with an internal-RAM stack)
                                                                       │
                                                         dashboard-widgets.json (≤ 8 KiB, ≤ 32)

browser: DashboardPage ── useDashboard (widgets) + useEquipments/useZones/useZoneAggregation/
         useRecipes (already live over the WebSocket) ── tiles; edit mode in a lazy chunk
```

Nothing of the widgets is held in RAM: a route reads the file (its size first), works, writes if
it changes something, and drops it, exactly as the mode impacts (D98, `home/impact_ops.rs`).

## Data

| Name | Type | Where |
| --- | --- | --- |
| `DashboardWidget` | Sowel's (`id`, `type`, `label?`, `icon?`, `config?`, `equipmentId?`, `zoneId?`, `family?`, `displayOrder`, `createdAt`) | `crates/core/src/dashboard.rs` (new), serde camelCase, `createdAt` through `devices::iso` |
| `WidgetConfig` | `visibleBindings?: Vec<String>`, `timed?: bool` | same |
| `WidgetFamily` | `lights`, `shutters`, `heating`, `sensors` | same |
| `dashboard-widgets.json` | JSON array, ≤ 32 widgets, ≤ 8 KiB | the data partition; `engine::storage::DASHBOARD_FILE`; in `backup::ARCHIVE_FILES` |
| Bounds | `MAX_WIDGETS = 32`, `MAX_WIDGETS_FILE_BYTES = 8 * 1024`, `MAX_LABEL_BYTES = 64`, `MAX_ICON_BYTES = 32`, `MAX_VISIBLE_BINDINGS = 8`, `MAX_BINDING_ALIAS_BYTES = 32` | beside the type |

The family to type map is Sowel's `WIDGET_FAMILY_TYPES` cut to the box: lights →
`light_onoff`, `light_dimmable`, `light_color`; shutters → `shutter`; heating → `thermostat`;
sensors → `sensor`. The served equipment types: those of `equipments::rules` (the eight of
`docs/sowel-subset.md`, "Equipment types with behaviour").

## Files changed

| File | Change |
| --- | --- |
| `crates/core/src/dashboard.rs` (new) | The types, bounds, validation of a create / patch / order body, pure (no I/O), as `modes/impacts.rs` |
| `crates/core/src/home/dashboard_ops.rs` (new) | `Home::list_widgets`, `create_widget`, `patch_widget`, `delete_widget`, `order_widgets`, `drop_widgets(gone)`; read and write through the impacts' storage handle, refused while a backup reads the files, orphans not counted, a warned flag of its own (as `impact_ops.rs`) |
| `crates/core/src/home/mod.rs`, `equipment_ops.rs` | `delete_zone` and `delete_equipment` call `drop_widgets`; the factory reset removes the file |
| `crates/core/src/api/dashboard.rs` (new), `api/mod.rs` | The five routes in `ROUTES`, body caps, unknown fields ignored (no attached refusal in the API, D91) |
| `ui/src/api/client.ts` | The zone orders join `WRITABLE_WHILE_ATTACHED` (the widget writes are already refused there) |
| `ui/scripts/check-bundle-budget.mjs` | Fails if `index.html` references the chunk holding dnd-kit |
| `scenarios/dashboard.json` (new), `scripts/demo-dashboard.sh` (new) | The demo's synthetic devices and the script that creates their zone and equipments |
| `crates/core/src/engine/storage.rs` | `DASHBOARD_FILE` |
| `crates/core/src/backup/mod.rs` | `dashboard-widgets.json` in `ARCHIVE_FILES` (ten files, `MAX_FILES` + 1) |
| `crates/core/tests/dashboard.rs` (new) | The route and cascade tests |
| `crates/core/tests/memory_worst_case.rs` | The widgets file filled to its cap on disk, listed, created into, refused, with everything alive |
| `crates/core/tests/full_backup.rs` | The file in and out of the archive |
| `crates/core/tests/sowel_contract.rs`, `contract/sowel-snapshot.json`, `docs/sowel-subset.md` | `DashboardWidget` in `INTERFACES`; the routes in Routes; the D103 deviations |
| `ui/package.json` | `@dnd-kit/core` 6.3.1, `@dnd-kit/sortable` 10.0.0, `@dnd-kit/utilities` 3.2.2 (Sowel's versions) |
| `ui/src/api.ts` | The five calls |
| `ui/src/store/useDashboard.ts` (new) | Ported from Sowel's `store/useDashboard.ts` |
| `ui/src/pages/DashboardPage.tsx` (new) | Ported from Sowel's, routing by hash |
| `ui/src/components/dashboard/*` (new) | Ported from Sowel's: `WidgetGrid`, `WidgetCard`, `MobileWidgetCard`, `EquipmentWidget` (light, shutter, thermostat, sensor, switch presentation, generic), `ZoneWidget` (four families), `CardModePills`, `WidgetIcons`/`widget-icons` (the box's families), `mobile-click-action`, `card-primary-action`; lazy: `DashboardEditor` (dnd-kit sortable, `IconPicker`, `BindingsPicker`, rename), `AddWidgetModal` (two tabs), `WidgetDetailSheet` (cut to the served types) |
| `ui/src/App.tsx`, `ui/src/zones.ts` | `#/dashboard` and an empty hash open the dashboard; a zone hash opens its room |
| `ui/src/components/layout/Sidebar.tsx` | Sowel's "Accueil" entry, `LayoutDashboard`, above "Maison" and a separator |
| `ui/src/i18n/messages.ts` | Sowel's `nav.dashboard` and `dashboard.*` keys, French and English |
| `ui/src/lib/page-title.ts`, `layout/TopBar` context | The page's title |
| `docs/living-spec/README.md`, `docs/design-system.md`, `docs/architecture.md`, `docs/decisions.md` (D103), `docs/memory-budget.md` | As the spec's delta and 3.4 (`docs/roadmap.html` is committed to `main` alone, D101) |

## Reused

- `home/impact_ops.rs`, `modes/impacts.rs`: the whole pattern of a file read on demand, its size
  check, its chunked write, its orphan dropping, its refusal during a backup, its storage handle
  (`set_impact_storage`, `FileStore` on the host, `JobStorage` on the box): no new wiring in
  `crates/host` or `firmware/`.
- The UI: `ZoneHeroLead`, `ZoneAggregationPills`' aggregation (`useZoneAggregation`),
  `equipments/{LightControl, ShutterControl, ThermostatCard, SetpointStepper}`, `BottomSheet`,
  `useIsMobile`, the recipe cycle of spec 070 (`CardModePills`), the D91 client guard
  (`useSowel`), `t()` and Sowel's keys, `lib/page-title.ts`.
- Specs 069 and 070's way of porting: Sowel's file and commit in the header, its classes kept, the
  cuts listed.
