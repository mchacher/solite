# Spec 073: The menu, Administration and Settings as Sowel's

## Context

Sowel reorganised its menu on 2026-11-29 (Sowel spec 220, issue #1345, v1.92.0, asked by the
user): the sidebar's **Administration** block describes and wires the home, in four captioned
groups; **Settings** becomes **My account** and keeps only what concerns the person. Solite's
sidebar (an Administration block holding Settings and Modes, no Home entry) and its Settings
page (spec 068's General and System tabs) follow the old Sowel. Last part of "the interface
exactly as Sowel's" (roadmap, Next); its spec 068 is replaced in part.

## Goals

1. The sidebar as Sowel's: the daily section on top (Maison with the zone tree, Modes), then the
   Administration block in Sowel's captioned groups, then the bottom entries.
2. Sowel's admin pages for what the box has: Logement (`#/house`), Version (`#/version`), and the
   existing pages under Sowel's names and groups.
3. Settings' cards go to their new pages; the Settings page and its tabs go.
4. The update dot on the Version item and the Administration header, as Sowel's.
5. Old links still land.

## Out of scope

- My account: the box has one account, no profile, no preferences, no push, no password change,
  no two-factor, no API token; Sowel's My account has nothing for it. No entry (Log out stays at
  the bottom).
- The groups and pages the box has no feature for: Énergie (contract, solar), Calendrier,
  Intégrations, Publications MQTT, Notifications, Utilisateurs, Logs: not shown.

## Requirements

### R1: The sidebar (Sowel's `Sidebar.tsx` and `admin-nav-items.ts`, v1.92.0)

- **Top**: "Maison" / "Home" (Sowel's `nav.maison`, the Home icon) heading the zone tree (spec 069's
  tree under it; the entry opens the root zone), then "Modes" (`#/modes`, moved out of
  Administration).
- **Administration** (its title toggles it, as today), Sowel's captioned groups in Sowel's order,
  with the box's items:
  - **Logement / Property**: Logement / Property (`#/house`, new), Topologie / Home Topology
    (`#/zones`), Équipements / Equipments, Appareils / Devices.
  - **Connexions / Connections**: Découverte / Discovery (Solite's), Plugins, Sowel (`#/sowel`,
    new: the "Link with Sowel" card; Sowel lists its integrations here).
  - **Système / System**: Version (`#/version`, new), Ressources / Resources (`#/resources`, new,
    Solite's), Sauvegarde / Backup (`#/backup`).
  A group with none of the box's items is not shown (Énergie). The captions are Sowel's
  (`nav.group.*`), not shown when the sidebar is collapsed.
- **Bottom**: Log out, as today. No Settings entry: Sowel's bottom entry is "Mon compte" (its
  `/settings`), which the box has nothing for (deliberate, D100).
- The Administration header: open, it toggles the block, as today; with the sidebar collapsed,
  its icon links to `#/house` (Sowel's) and carries the dot (R3). On an administration page
  (`#/house`, `#/sowel`, `#/version`, `#/resources`, `#/backup` and the others) the block opens and
  marks its item.
- The drawer on a phone holds the same, from the same list (`ADMIN_NAV_ITEMS` stays the source).

### R2: The pages (Sowel's top-level H1 and cards, moved as they are)

| Page | Content |
| ---- | ------- |
| `#/house` (Logement) | the Home card (name, location, offsets, time zone, Today line) |
| `#/sowel` (Sowel) | the Link with Sowel card |
| `#/version` (Version) | Sowel's `VersionPage` holds one `VersionCard` (the running version, the check, the update): here the version badge row of spec 068 in that card; then Solite's additions: the Updates card (daily check, manifest address, signed file) and "Redémarrer" (the Restart part of `RestartCard.tsx`, split from its Factory reset part) |
| `#/resources` (Ressources) | the Resources card (four bars and their detail) and the Health card |
| `#/backup` (Sauvegarde) | the Backup card, then the Factory reset part of `RestartCard.tsx` in its danger style, its confirmation and its call unchanged |

The top bar names each page (Sowel's AC6). The update overlay of spec 068 is unchanged.

### R3: The update dot (Sowel's)

The red dot leaves Settings, Sowel's rules: on the **Version** item when an installable update of
the box is available; on the **Administration** header (open or closed, the collapsed sidebar's
icon too) when a box update is available or a recipe has a newer version in the catalogue (Sowel's
`updateAvailable || pluginUpdateCount > 0`; the box's recipes are its plugins); the **Plugins**
item keeps its count badge (spec 042), as Sowel's. The top bar's update pill links to `#/version`.

### R4: Old links

`#/settings` → `#/house` (the box has no My account, Sowel's `/settings` now; Logement is where
most of the old General tab went); `#/settings?tab=general` → `#/house`; `#/settings?tab=system` →
`#/version`. `ui/src/lib/settings-tab.ts` and its test go with the Settings page; its tests move to
the new pages'. Every internal link points to the new pages (the top bar's "Set the location" link →
`#/house`, the pill → `#/version`, the Plugins link of the Recipes slice unchanged).

### R5: Texts

Sowel's strings (`nav.maison`, `nav.house`, `nav.zones` "Home Topology" / "Topologie",
`nav.version`, `nav.group.*`), fr and en; no middle dot or em dash.

## Living spec delta

### docs/living-spec/README.md, "Shows the home in the browser"

- Changed: **Sidebar** → R1.
- Changed: the **Settings** item (spec 068) → the pages of R2, each its own item; the update dot
  and pill (R3); the old links (R4).
- Changed: the Top bar's "Set the location" link → `#/house`.

### No longer true

- Living spec: "the Administration section: Devices, Equipments, Topology, Discovery, Plugins
  (...), Settings" → R1; the Settings item's tabs (spec 068) → R2.
- `README.md` and `docs/release.md`: "Settings, the version badge or the System tab's Updates card"
  → "Administration, Version".
- `docs/design-system.md`: the Settings page's tabs row → the new pages.
- Searched at build time: "Settings", "Réglages", "tab=system", "SettingsPage" in `docs/`,
  `README.md`, `CLAUDE.md`, `.claude/`, and in the interface's own texts and links
  (`AttachedBanner`, `SunTimes`, `SetupModal` name Settings today).

## Acceptance criteria

- [ ] The sidebar shows Maison with the zone tree, Modes, then Administration with its three
      groups (Logement, Connexions, Système) and their captions, then Log out.
- [ ] Each page of R2 shows its cards; there is no Settings page.
- [ ] With an update available, the Version item and the Administration header carry the dot.
- [ ] `#/settings?tab=system` lands on Version.
- [ ] On the box: the menu, the Version page's update with the overlay.

## Edge cases

- The sidebar collapsed: the Administration icon carries the dot; no captions.
- The host (Mac): no update, no memory figures: Version shows the badge only, Resources only the
  Recipes bar and Health (as spec 068).
- Attached to Sowel (read-only, spec 064): the pages read only as today.

## Sowel contract

Sowel's UI v1.92.0 (`../sowel`, commit `4b261be2`, spec 220): `ui/src/components/layout/Sidebar.tsx`,
`admin-nav-items.ts`, the pages `HousePage`, `VersionPage` (names as in Sowel), the `nav.*`
strings, the dot's rules. Mirrors: `VersionPage`/`VersionCard`, `HousePage`. Divergences, decision D100: no My account
(nothing for the box's one account; Log out at the bottom instead), the Énergie group and the pages of features the box lacks absent, Solite's own items
(Discovery, Sowel, Resources) placed in Sowel's groups, the Factory reset on the Backup page, the
Restart, the manifest address and the signed file on the Version page (Sowel's holds the version
card only).

## How the user will check it

On the box after the batch's release: the menu, each page, the update from the Version page with
the overlay, an old `#/settings` bookmark landing on Logement.

## Decisions taken for the user (2026-11-29, overrulable)

- An old `#/settings` bookmark lands on Logement.
- The Administration dot also shows a recipe's newer version, as Sowel's does for plugins.
