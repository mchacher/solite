# Design system

How the interface of Solite looks: **Sowel's design system**, adapted to a web app served by
the box (decision D4). A screen of Solite looks like a screen of Sowel. A feature that needs a
new colour, size or component adds it here and in the files below first, in the same change.

## Source

The Sowel repository (`github.com/mchacher/sowel`, usually cloned as `../sowel`), commit
`88727672` (Sowel UI 1.87.0), copied on 2026-11-20:

| Sowel file | Copied to | How |
| ---------- | --------- | --- |
| `design-system/tokens.css` (tokens v1.0, themes Hybrid and Dark) | `ui/src/styles/tokens.css` | unchanged |
| `ui/src/index.css`, its `@theme` and `@theme static` blocks | `ui/src/styles/theme.css` | unchanged, a header added |
| `ui/eslint/design-classes.js` (type scale, sentence case, radius scale) | `ui/eslint/design-classes.js` | unchanged |
| `ui/src/lib/logo.ts` (commit `5da84dc1`, Sowel spec 210: the revised mark, a master and a small weight) | `ui/src/lib/logo.ts` | derived: the house, eyes, wink and smile number for number; plus Solite's antenna (a mast from the ridge, a ball, one wave per side) in each weight |
| `ui/src/components/layout/SowelLogo.tsx` (commit `5da84dc1`) | `ui/src/components/layout/SoliteLogo.tsx` | derived: renders `logo.ts`, the weight chosen by size (small below 32 px), the same wink; the wordmark is an option |
| Nunito Bold (700), SIL Open Font License | `ui/src/lib/wordmark.ts` | the word "solite", lowercase, outlined into one SVG path; licence in `ui/src/lib/NUNITO-OFL.txt` |
| `ui/public/favicon.svg` (commit `5da84dc1`) | `ui/src/assets/favicon.svg` | derived: the small weight with the antenna; Vite publishes it as `/assets/favicon-<hash>.svg`, which the host and the box's radio image both serve; `logo-sync.test.ts` checks it against `logo.ts` |

The Solite mark (Sowel's smiling house with an antenna and a radio wave on each side of the roof)
is the one the sidebar, the drawer and the browser tab show. The house is the
ink (`--color-primary`), the face, the ball and the waves the mid-blue (`--color-primary-mid`);
the favicon, an image, holds the same two values as hex. The wordmark is a path, not text: no web
font is loaded.

The interface's components, stores and helpers are ported from Sowel's `ui/src` at commit
`5da84dc1` (UI 1.87.0), read on 2026-11-21 (spec 014); each ported file starts with a header
naming its Sowel source and commit:

| Sowel file (`ui/src/`) | In Solite | How |
| ---------------------- | ------------- | --- |
| `lib/{format,locale,equipment-family,api-error,brightness,coalesce-calls}.ts`, `i18n/translate.ts`, `hooks/useSliderOverride.ts` | same paths | unchanged |
| `components/equipments/{SensorValues,sensorUtils,EquipmentStatusBadge}.tsx`, `components/home/{ZoneHeroLead,Panel}.tsx`, `store/useZoneAggregation.ts` | same paths | unchanged |
| `components/equipments/LightControl.tsx` | same | three type-only changes for Preact's event types |
| `theme.ts` | same | one line sets `data-theme`; the `theme-color` metas cut; the setting kept in the browser (`sowel_theme`), applied at start by `main.tsx`, Sowel's line (spec 078, D106) |
| `lib/format-relative.ts` | same | `parseReadingTime` copied locally (it came from Sowel's backend) |
| `components/home/ZoneAggregationPills.tsx` | same | the sparkline (a zone's: the box serves an equipment's only), the history flag cut |
| `store/useZones.ts`, `store/useEquipments.ts` | same | `reorderZones` and the order timing cut; the four binding actions ported (spec 030); the actions read the tree or the list again after their own request |
| `api/client.ts`, `api/zones.ts`, `api/equipments.ts`, `api/index.ts` | same | no token or refresh; a GET answered 503 retried once after 1 s; only the calls used (zones: get, aggregation, create, update, delete; equipments: get, create, add a data binding, add an order binding, remove a data binding, remove an order binding, update, delete, order; devices: get one, get all, update, delete) |
| `types.ts`, `components/equipments/bindingUtils.ts`, `components/equipments/useEquipmentState.ts` | same | the named subsets the ported files use, copied unchanged except `RecipeInstance.state` (the state keys of `GET /recipe-instances`, spec 024); `bindingUtils.ts` plus the binding plan for the twenty-one types with rules (specs 019, 027, 084, 091, 094; a ventilation's `low` and `high` roles as Sowel's `vmcAlias`); `isSensor` is true for a `button` too, as Sowel's |
| `index.css` utilities `card`, `panel-lid`, `slices`, `slice-rows` | `styles/utilities.css` | unchanged |
| `index.css` base styles (the body, the `h1` rule and `text-h1`, the form inputs, `color-scheme` and `accent-color`, the scrollbars, `.font-mono`, `animate-slide-left`) | `index.css` | copied unchanged from Sowel 1.92.0, after the imports; the zone page's `<h1>` takes the `h1` rule (bold, 22 px, 28 px from `lg`), checked by `styles/base.test.ts` |
| `components/ErrorBoundary.tsx` | same | ported: the texts come from `messages.ts`; `App.tsx` wraps the page in it, keyed by the address, so a page that fails to render shows its error and another address clears it |
| `i18n/index.ts` (i18next, 67 KB of locales) | `i18n/{index,messages,react-i18next}.ts` | replaced: a `t()` with Sowel's keys, French and English, and `changeLanguage` (spec 078: stores `solite_language`, the hook `useTranslation` renders the component again) |
| `components/layout/SidebarZoneTree.tsx` | `components/layout/ZoneTree.tsx` | ported (spec 069): same classes, icons, chevrons and fold state; links in the hash; the root is labelled with the root zone's name, and the empty tree shows Sowel's caption |
| `components/home/{ZoneEquipmentsView,CompactEquipmentCard,equipment-row-layout,row-state-icon}.tsx`, `components/ui/MarqueeName.tsx`, `components/equipments/{ShutterControl,ThermostatCard,SetpointStepper}.tsx`, `components/icons/ShutterIcons.tsx` | same names | ported (spec 069), cut to the box's types (no power button on the thermostat, no door, gate or awning); a disabled equipment shows its icon and name only (sensors keep their values) |
| `pages/HomePage.tsx` | `components/home/ZonePage.tsx`, `App.tsx` | replaced (its `NoZonesState`, `ZoneNotFound` and loading spinner kept, with a link in place of the router's button): Sowel's layout (header, pills, two columns, the "+" in the panel) with Sowel's zone commands under the pills (spec 072), without the modes and Activity |
| `components/home/ZoneCommands.tsx` | same | ported (spec 072): the heaters' mode menu and its props cut (the box does not send a zone's heater mode), the `allHeatersMode` key out |
| `store/useWebSocket.ts` | `store/useLive.ts` | replaced: four topics, Sowel's reconnection |
| `pages/SetupPage.tsx`, `pages/LoginPage.tsx`, `store/useAuth.ts`, `api/auth.ts` | `components/auth/{SetupPage,LoginPage,AuthScreen}.tsx`, `store/useAuth.ts`, `api/auth.ts` | ported (spec 029): no router (the App shows the screen), no second factor or trusted device, the account's language applied at login and at setup (spec 078) and no other preference; password 8 to 128 code points; one refresh in flight; `AuthScreen` is Solite's own frame (Solite mark, one `card`) shared by the two screens |
| `api/client.ts` (token, refresh on 401) | `api/client.ts` | ported (spec 029): a 403 with `setupRequired` calls the auth store; `fetchSession` (token, no refresh) for the logout |
| `lib/zone-path.ts` and its test | same | unchanged |
| `components/layout/PageHeader.tsx` (`PageHeader`, `PageHeaderButton`) | same | ported unchanged except the `TOP_LEVEL_H1` import path; the header of Zones, Equipments, Devices, Modes and Plugins (title hidden below `lg`, subtitle, 40 px icon button below `sm`, count chip from `sm` on Zones, Equipments and Devices); the primary buttons are `bg-primary-fill`, never `bg-primary text-white` |
| `pages/ZonesPage.tsx`, `components/zones/{ZoneTree,ZoneForm}.tsx` | `components/zones/{ZonesPage,ZoneTree,ZoneForm}.tsx` | ported (spec 018): no auth, reorder or expand/collapse; names at most 64; no "None" parent; edit and delete in the rows; the modal is `components/ui/Modal.tsx` (Escape and click outside close it) |
| `pages/EquipmentsPage.tsx`, `components/equipments/{EquipmentForm,DeviceSelector,equipment-type-meta}.tsx` | `components/equipments/{EquipmentsPage,EquipmentForm,DeviceSelector,equipment-type-meta}.tsx` | ported (spec 018): the twenty-one types with rules (`light_color` since spec 027, the water heater, heater and water valve since spec 084, the three energy meters, the appliance, the awning, the door, the gate, the pool pump and the pool cover since spec 091, the ventilation since spec 094), a type outside them kept and shown as written; Sowel's candidates for lights, switches and shutters, and its channel picker (`deviceSelector.pickChannel`, ported unchanged without the solar-panel labels, spec 093) and the thermostat contract; no search; a row (a `card`, a 36 px icon tile from `useEquipmentState`'s `iconColor`, the type under the name) instead of `EquipmentCard`; the plan and one request per binding, no device required (spec 030: an equipment can be created alone and completed on its page); check boxes, 64 devices at most, a warning past 8 values |
| `components/layout/{admin-nav-items,SidebarItem}.tsx`, the Administration block of `Sidebar.tsx` | `components/layout/{admin-nav-items,SidebarItem,Sidebar}.tsx` | ported (spec 019, spec 073 as Sowel's v1.92.0): Home heading the tree and Modes on top, the Administration block in captioned groups (Property, Connections, System) with the box's items (Discovery, a shortcut that opens Devices with pairing allowed, and Sowel under Connections, Resources under System; no Energy group, no My account); the red dot on Version and on the Administration title; hash links instead of `NavLink`; no collapsed mode or roles; a Log out button under Administration (spec 029, Solite's own); Administration and Modes drawn with Sowel's `SidebarSectionHeader` and `SidebarSeparator` (ported, hash links), a separator between the tree and Modes; pinned under the scrolling zone tree in a bottom block, Sowel's `border-t border-border-light py-2 px-2` (spec 047), which scrolls itself in a very short window |
| `components/layout/{TopBarFrame,SunTimes,HomeTimeNote,ConnectionStatus}.tsx` and their tests, `hooks/useTopBarState.ts`, `store/useTimezone.ts`, the header of `AppLayout.tsx` (`TopbarBreadcrumb`, `MobileTopbarTitle`, `HomeNameSkeleton`) | `components/layout/{TopBarFrame,SunTimes,HomeTimeNote,ConnectionStatus,TopBar}.tsx`, `hooks/useTopBarState.ts`, `store/useTimezone.ts` | ported at Sowel commit `2d360726` (spec 037, D62): `md` in the place of `lg`; no shadow mode or takeover banner, no alarms, updates or restart pills, no user block, `hit-group` on the right-hand group and the link indicator before the pills, as Sowel's header; the link indicator reads `useLive` (`open` is `connected`, `closed` `disconnected`); no router, so `TopBar` takes the page and the zone shown as props, the parts of the context are made by `top-bar-context.ts` (Solite's own); the home's name and whether a location is set come from `store/useHomeSettings.ts` (Solite's own); `SunLocationHint`, a "Set the location" link to Property (`#/house`) where Sowel shows nothing, is Solite's own; `SunTimes`, `HomeTimeNote`, `useTimezone` unchanged |
| `pages/DevicesPage.tsx`, `components/devices/DeviceList.tsx` | `components/devices/{DevicesPage,DeviceList,EquipmentCell}.tsx` | ported, cut (spec 019): the table with the Equipment column, the last-seen column (spec 114) and delete; no search, sort, source, battery or LQI columns; a row opens the device page (spec 030); `TabButton` in `components/ui/`; spec 115 (Solite's own layout, Sowel has no pairing screen, D144): `PairingStrip` shows while pairing is open, between the header and the list, built from Sowel's tokens only (`bg-primary-light` and `border-primary/20` as Sowel's info banners, `rounded-md`, a `bg-primary` dot with `motion-safe:animate-pulse`, `tabular-nums` countdown, a `border-border` Stop button); a row marked "New" is `bg-primary-light/40` with a bordered "Set up" button beside delete; the header's "Allow pairing" is a `PageHeaderButton` with the `Radio` icon |
| `pages/EquipmentDetailPage.tsx` (with `DevicesSection`, `ChangeDeviceModal`), `components/equipments/{AddBindingModal,MissingBindingsModal,ConfigRow}.tsx` | `components/equipments/{EquipmentDetailPage,AddBindingModal,MissingBindingsModal,ConfigRow}.tsx` | ported (spec 030; spec 094 adds the ventilation's `VmcControl`, segmented, in the Controls card): no history section (a 24 h sparkline line in the Values card, spec 067), no panels of the other types, no type change on edit, no router (the page reads the equipment from the store); dialogs on `Modal`, a refusal stops the writing and shows the host's text; `ConfigRow` unchanged; `EnabledRow` is Solite's own (Sowel has no control for `enabled`) |
| `pages/DeviceDetailPage.tsx`, `components/devices/DeviceDataTable.tsx`, `components/RelativeTime.tsx` | `components/devices/{DeviceDetailPage,DeviceDataTable}.tsx`, `components/RelativeTime.tsx` | ported (spec 030): no raw expose section, source badge or admin test; the data come from `store/useDeviceDetail.ts` (Solite's own, followed by `device.data.updated`); `DeviceDataTable` and `RelativeTime` unchanged |
| `src/shared/binding-candidates.ts`, `thermostat-contract.ts` | `lib/binding-candidates.ts` | ported (spec 019): the candidates of the lights (`light_color` since spec 027), switches and shutters (category fallback for shutters), the ventilation's one candidate for all the on/off channels of a device (spec 094) and `isThermostatDevice`; `computeBindingPlan` takes the picked candidate per device (`candidateByDevice`, spec 093) |
| `api/recipes.ts`, `store/useRecipes.ts`, `lib/recipe-i18n.ts`, `lib/coalesce-calls.ts` | same paths | ported (spec 024): only the routes of spec 012 and the action call (spec 070); no `getLog` in the store; the group label is kept (spec 060); the instance refetch on `recipe.instance.*` is coalesced (1 s) in `store/useLive.ts` |
| `pages/PluginsPage.tsx`, `components/layout/usePluginUpdates.ts` | `components/plugins/PluginsPage.tsx`, `components/layout/useRecipeUpdates.ts` | ported, cut (spec 042): script recipes only, no category filter, integration rows, detail sheet, confirmations, personal sources or update-all banner; Solite's own `/recipes/*` routes; the update count is read from the held catalogue |
| `components/recipes/{ZoneRecipesSection,RecipePickerPopover,RecipeInstanceRow,RecipeGroup,RecipeIconTile,RecipeJournal,RecipeSettings,DuplicateRecipeModal,AddRecipeForm}.tsx`, `recipe-cycle.ts`, `useZoneOptions.ts`, `lib/recipe-rows.ts`, `lib/recipe-slots.ts` (`matchesEquipmentType`), `components/dashboard/BottomSheet.tsx`, `hooks/useIsMobile.ts` | same paths | ported, cut (spec 070, as Sowel's): the Behaviours panel with its Recipes slice, the groups, the alarm dot and the summary, the cycle pills, the journal in a bottom sheet on a phone, the settings as a dialog or a full page with Duplicate and Delete, the picker filtered by what the room can serve and the add form in a dialog; the administrator's controls are hidden from a standard user as Sowel's are (spec 077); the Modes slice above the recipes is `home/ZoneModesSection.tsx` (spec 071, Sowel's file with its ModeRow, ImpactEditor, ActionRow, SmartOrderPicker and AddActionForm, a comma where Sowel has a middle dot, the box's refusal shown in the editor, a Delete button); the tile is `Lightbulb` or `ChefHat` by name; the settings and the add form host `RecipeForm` (below); `useIsMobile` is false where `matchMedia` is missing |
| `pages/DashboardPage.tsx`, `store/useDashboard.ts`, `components/dashboard/{WidgetGrid,WidgetCard,MobileWidgetCard,EquipmentWidget,ZoneWidget,CardModePills,WidgetIcons,widget-icons,mobile-click-action,card-primary-action,IconPicker,BindingsPicker,AddWidgetModal,WidgetDetailSheet}`, `presentation/` (switch), `lib/{recipe-target-modes,recipe-mode-colors}.ts` (commit `e706a146`) | `pages/DashboardPage.tsx`, `store/useDashboard.ts`, `components/dashboard/` (the edit mode, its pickers, the Add window and the phone's sheet behind `DashboardEditor.tsx`, a lazy chunk) | ported, cut (spec 075, D104): the tiles of the twenty-one types with rules (light, shutter, thermostat, sensor, the switch presentation, the sensor tile for the button, as Sowel's `isSensor`; the water heater, the heater and the water valve with their row's control, spec 084; the three energy meters, which show the live power and never an energy, and the appliance, through the presentation descriptor, spec 091; the awning and the door as the shutter's tile with their words and drawings, the gate with its state pill and one button, without Sowel's confirmation and multi-action buttons, the pool cover, and the pool pump through the descriptor, spec 091; the ventilation with a fan, its speed pill and `VmcControl`'s three buttons, a sheet for the phone, spec 094), the zone tiles of four families (Sowel's heater mode menu cut), no recipe, weather or timed tile, no energy view (the meters' tile shows the live power only), the Add window with two tabs; Sowel's `@dnd-kit` for drag and drop; the tile's title link carries `?from=dashboard` (hash routing) so the equipment page's Back returns to the dashboard; a line above the grid that names a refused write (409, or a refused rename, icon or shown-values change) |
| `pages/UsersPage.tsx`, `components/settings/UserManagementSection.tsx`, `pages/SettingsPage.tsx` (`ProfileSection`, `PreferencesSection`, `ChangePasswordSection`), `lib/settings-tab.ts`, `components/auth/AdminRoute.tsx` (commit `e706a146`) | same paths | ported, cut (spec 077, D105): no shared access, no MFA reset, no Notifications tab, no two-factor or API tokens; `PreferencesSection` unchanged (spec 078: language and theme, D106); the forms check 8 characters; the first account's row fixed; `AdminRoute` redirects by hash to `#/dashboard` |
| `components/recipes/recipe-form-fields.tsx`'s fields, `recipe-slot-helpers.ts` | `components/recipes/RecipeForm.tsx`, `lib/recipe-form.ts` | replaced (spec 024): one form for create and edit, built from the slots (hosted by the dialogs of `RecipeSettings` and `AddRecipeForm`, spec 070); `hiddenWhen` kept (spec 055); `data-key` is a select of the chosen equipment's data aliases; slot groups and `crossZone`/`includeDescendants` equipments kept (spec 060, without the optional groups' add buttons); `time` is an `input type=time`; the params logic is pure functions |
| `components/recipes/recipe-form-fields.tsx` | `components/recipes/recipe-fields.tsx` | ported, cut (spec 024): `EquipmentCheckboxList` (an array of ids, with the zone beside the name of another room's equipment), `DurationInput` (minutes rounded to 2 decimals), `CountdownTimer`, and since spec 070 `ModeCyclePill` and `EquipmentOptions` only |
| `components/history/Sparkline.tsx`, `api/history.ts` | same | ported (spec 067): `Sparkline` unchanged; `api/history.ts` keeps `getSparklineData` only |
| (none: Sowel has no resources card) | `components/resources/{ResourcesCard,HealthSparkline,DaysTable}.tsx` | Solite's own (specs 112 and 113): `HealthSparkline` draws as `Sparkline` (an SVG line, its stroke, no axes) the values it is given, with gaps, a thin dashed floor in `--color-text-tertiary`, the line in `--color-success`, `--color-warning` or `--color-error`, the 30-day view's incident ticks and the pointer's point; the one "Resources" card is a badge, a verdict, a `24 h \| 30 days` segmented toggle, the lines (the memories in % used, a fitted scale of at least 10 %, the worst of the period under each label), two small bars (Recipes, Storage) and, behind two closed buttons, the per-day table and the recipe details (spec 113, the user's decision of 2026-12-07); `Sparkline` stays unchanged |
| `components/ui/Switch.tsx` | same | ported (spec 024): the click event's type for Preact; `hit-44` kept (the utility is in `utilities.css`) |

The rules, the colour roles, the components and the contrast measurements are Sowel's, and are not
repeated here: read them in Sowel's `design-system/` folder.

| To know... | Read in Sowel |
| ---------- | ------------- |
| Philosophy, naming, themes | `design-system/README.md` |
| Every token and its role (one meaning per colour: amber is "on or running now") | `design-system/tokens.md` |
| Components: anatomy, states, accessibility | `design-system/components.md`, `design-system/components/*.md` |
| Motion | `design-system/motion.md` |
| Contrast pairs, touch targets, focus, ARIA | `design-system/accessibility.md` |
| How a component is written with Tailwind | `ui/src/components/` |

## Files

| File | What it holds |
| ---- | ------------- |
| [`ui/src/styles/tokens.css`](../ui/src/styles/tokens.css) | The **single source** of every colour, radius, shadow, spacing and type size, as CSS variables, for the Hybrid (light) and Dark themes |
| [`ui/src/styles/embedded.css`](../ui/src/styles/embedded.css) | What Solite changes in the tokens for the box, loaded after them |
| [`ui/src/styles/theme.css`](../ui/src/styles/theme.css) | The Tailwind 4 theme: the tokens as utilities (`bg-surface`, `text-primary`, `text-small`, `rounded-md`...) |
| [`ui/src/styles/utilities.css`](../ui/src/styles/utilities.css) | Sowel's utility classes the ported components use (`card`, `panel-lid`, `slices`, `slice-rows`) |
| [`ui/src/index.css`](../ui/src/index.css) | Loads Tailwind, then `tokens.css`, `embedded.css`, `theme.css` and `utilities.css` in this order |
| [`ui/eslint/design-classes.js`](../ui/eslint/design-classes.js) | Sowel's design rules, run by ESLint |
| [`ui/scripts/check-bundle-budget.mjs`](../ui/scripts/check-bundle-budget.mjs) | The first-load budget |

The theme is chosen by `data-theme="hybrid"` or `data-theme="dark"` on `<html>`, set by the
ported `theme.ts` from the setting kept in the browser (`sowel_theme`: Light, System or Dark; the
system's `prefers-color-scheme` and its changes when it is System or missing); `index.html` holds
`hybrid` until it runs.

## Embedded: what changes from Sowel

| Sowel | Solite | Why |
| ----- | ---------- | --- |
| Inter (variable) and JetBrains Mono, served from `@fontsource` | System fonts: `system-ui` for text, `ui-monospace` for code (`embedded.css`) | The box serves its pages from its flash: no room for web fonts |
| React 19 | Preact, with `preact/compat`: Sowel's React components work unchanged | About 4 KB instead of about 45 KB gzip |
| Lucide icons by name, one rule against the whole set | The same rule; icons by name only | Every icon counts in the budget |
| First load under 1.4 MB raw | First load under **200 KB gzip**, checked by `npm run check:bundle` in the validate command | The framing note: 100 to 170 KB gzip, served from flash; 200 KB since the 5 MB slots of spec 107 left the image room (D140) |
| One page | A second page, `wifi.html` (the setup hotspot's, spec 101): its own Vite entry and stylesheet (Tailwind reads only `ui/src/wifi/`), first load under **25 KB gzip**, checked by the same command; the main page's first load is unchanged | A phone's sign-in sheet loads it from the box's flash; the application would cost it 145 KB |
| Sidebar: logo and "sowel" in Nunito (web font) | Mark and "solite" in Nunito Bold, lowercase, outlined into an SVG path | No web font: the outlined word costs about 3 KB |
| i18next with its locale files | A `t()` with Sowel's keys, French and English, `react-i18next` aliased to it | About 21 KB of library and 67 KB of locales |
| React Router | The page in the address's hash (`#/dashboard`, `#/zone/<id>`, the administration pages); an address with no page opens the dashboard | About 28 KB |
| `useWebSocket`, eleven stores | `useLive`: zones, equipments and modes, Sowel's reconnection | The tool has no energy or activity |
| The Modes page (a card per mode, groups as headers) | A group as one segmented choice (a tap on the active mode clears it), ungrouped modes as switches, editing in a modal (spec 061) | One tap per change; the user found Sowel's page heavy |
| Zone pills with sparklines | Without them (the shutter, water valve and door pills are kept: open of total, specs 084 and 091) | No zone history (the box serves an equipment's 24 h only, spec 067) |
| `CompactEquipmentCard` and its 35 controls | The same card with the controls of the twenty-one types the box serves (lights, switch, sensor, shutter, thermostat, button, water heater, heater with Sowel's eco and comfort buttons for the relay wiring, water valve as a plain toggle; the energy meters' power and the appliance's state, read only; the awning, door and pool cover with the shutter's control and their words, the gate with its state pill and one button, the pool pump as a plain toggle; the ventilation with `VmcControl`, Off / V1 / V2, spec 094); the text of a refused order under the row | The equipments the tool serves; the box answers with a reason Sowel's engine has not |

Everything else (colours, roles, scales, radii, shadows, motion, components) is Sowel's, unchanged.

## Layout

Sowel's application layout: a sidebar on the left (260 px, `bg-surface`, right border), the mark
and the wordmark in a 49 px header, the rooms' tree below, the Administration section pinned at the bottom of the column, under the scrolling room tree; on the right the page on the
`bg-background` tint: the dashboard (spec 075), Sowel's grid of same-height tiles (two, three, four columns), or a room: its name as the title (from `lg`), Sowel's lights line and pills beneath it, then two columns (one on a phone) in a 1,200 px block: the equipments by family on the left, the Behaviours panel (its Recipes slice, spec 070) on the right. Above the room, a top bar on every page of the home (spec 037): the home's
name and where you are on the left, the home's time, the sun times and the link indicator on the
right; 56 px (`h-topbar`) below `md`, where it is fixed at the top over a safe-area band and holds
a menu button that opens the whole sidebar as a drawer (280 px, `shadow-lg`, `animate-slide-left`, a 30 % backdrop), and
49 px from `md` up, level with the sidebar's header. Code:
`ui/src/components/layout/{Sidebar,ZoneTree,TopBar,TopBarFrame,top-bar-context}.tsx`,
`ui/src/components/home/{ZonePage,CompactEquipmentCard}.tsx`, `ui/src/pages/DashboardPage.tsx`, `ui/src/components/dashboard/`, `ui/src/App.tsx`.

Below `md`, one burger opens the whole sidebar as a drawer (280 px). Sowel's bottom tab bar and
its More sheet are not ported: one navigation, the same entries as the column, on every width.

## Rules

- **Tokens only**: colours through the Tailwind theme classes or `var(--token)`; ESLint refuses a
  raw hex colour in a component. `tokens.css` is the only file with colour values.
- **Sowel's scales**: type sizes `text-micro` … `text-value`, radii `rounded-xs/sm/md/lg/full`,
  sentence case (uppercase only in table headers); ESLint refuses the rest.
- **One meaning per colour**, as in Sowel's `tokens.md` §1.2: amber is "on or running now" and
  nothing else; orange asks for attention, red reports a fault, green says it works.
- **A Sowel component is ported, not redrawn**: copy it from Sowel's `ui/src/components/`, keep
  its classes, adapt only what the box lacks (routing, stores, i18n), and say what changed in the
  spec.
- **A token or component Sowel lacks** is added here first, with its reason; when it would serve
  Sowel too, it becomes a Sowel issue.
- **Icons**: Lucide (`lucide-react` through `preact/compat`), imported by name, 16 px in lists and
  buttons, `strokeWidth={1.5}` as in Sowel; ported files keep Sowel's sizes.
- **Updating from Sowel**: copy the files of the two tables under Source again from a newer Sowel
  commit, compare each with the commit in its header, apply the cuts listed again, update the
  commits and dates, and check the budget (first load 77.9 KB gzip after spec 040, 83.0 KB after spec 042: the Resources card and the Plugins page of Administration, which replaced the Recipes card, add 3.6 KB gzip over spec 040, the page 1.8 KB over the card; spec 068 adds about 4 KB gzip: the update overlay, the version badge, the pill and the tab bar (gone in spec 073, with the Settings page), less the old update card; spec 069 brings it to 100.4 KB gzip: the equipment rows' controls and their helpers, no lazy chunk under the 110 KB line; spec 070 brings it to 105.2 KB gzip: the settings dialog, the duplicate dialog, the bottom sheet and the group, still no lazy chunk); spec 075 brings it to 127.8 KB gzip: the dashboard is the home page, so its tiles are in the first load (a shared chunk of 26.9 KB), and the edit mode with `@dnd-kit` (16.2 KB), the phone's sheet (3.7 KB) and the Add window (1.2 KB) are lazy chunks; `check-bundle-budget.mjs` fails if the first load holds `@dnd-kit`); spec 077 brings it to 130.9 KB gzip: the Users page and My account (about 2 KB in the first load, under the 8 KB line of a lazy chunk) and the role checks; spec 078 brings it to 131.7 KB gzip: the Preferences card, its eight keys and the language store (0.8 KB); the specs after it (to 088) bring it to 134.6 KB gzip; spec 092 to 135.0 KB gzip: the safe mode's banner and its store (0.4 KB); spec 091 (the energy meters and the appliance: one icon, two descriptors, two row readings, the appliance panel; the awning, door, gate, pool pump and pool cover: six icons, the gate control, the door pill, the cover tile, their rows, sheet branches and texts; the gate's confirmation, its multi-action buttons and the awnings zone tile are not ported) brings it to 142.8 KB gzip (+7.8 KB), under the 150 KB line that would move the detail panels to a lazy chunk; spec 094 (the ventilation: `VmcControl` and `vmcSpeed` ported unchanged, about 2 KB raw, its tile, card and sheet branches, the binding roles and the texts) brings it to 143.9 KB gzip (+1.1 KB, measured 142.8 KB before), the control staying in the tile's chunk; spec 093 (the channel picker of the equipment form, the output's labels) brings it to 144.5 KB gzip (+0.6 KB); spec 096 (the energy counters: `EnergyDataPanel` and `ElectricalMeteringPanel` ported unchanged, `metering.ts`, the pickers of `energy-meter-display.ts`, the page's Energy card and the texts) brings it to about 146.9 KB gzip (+2.4 KB, measured before spec 093), under the 150 KB line.
