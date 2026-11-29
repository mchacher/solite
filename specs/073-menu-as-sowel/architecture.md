# Architecture: Spec 073

## Overview

```
admin-nav-items.ts (groups, items, the single source) ─> Sidebar + drawer (Maison + tree, Modes, Administration groups, Log out)
App's hash routes ─> HousePage | SowelPage | VersionPage | ResourcesPage | BackupPage (+ Factory reset)
                   #/settings[?tab=] ─> redirect (R4)
useUpdateEvents (spec 068) ─> dot on Version and the Administration header; pill ─> #/version
```

Interface only: no core, host, firmware or API change.

## Data

None.

## Files changed

| File | Change |
| ---- | ------ |
| `ui/src/components/layout/admin-nav-items.ts` | Sowel's groups and the box's items |
| `ui/src/components/layout/Sidebar.tsx`, the drawer, `TopBar.tsx` | Maison + tree, Modes on top, captions, the dot, the pill's link |
| `ui/src/components/settings/SettingsPage.tsx` | removed; its cards become pages |
| `ui/src/components/house/HousePage.tsx`, `ui/src/components/sowel/SowelPage.tsx`, `ui/src/components/version/VersionPage.tsx`, `ui/src/components/resources/ResourcesPage.tsx` | new pages hosting the existing cards |
| `ui/src/components/backup/BackupPage.tsx` | gains the Factory reset card |
| `ui/src/App.tsx` (or `app.tsx`) | routes and redirects |
| `ui/src/i18n/messages.ts` | Sowel's `nav.*` strings |
| `docs/living-spec/README.md`, `docs/decisions.md` (D100), `docs/design-system.md`, `README.md`, `docs/release.md` | as the spec says |

## Reused

The cards of spec 068 unchanged (Home, Sowel link, VersionBadge, Updates, Restart, Resources,
Health, Backup, Factory reset); Sowel's sidebar group captions and dot rules.
