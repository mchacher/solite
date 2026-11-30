# Architecture: Spec 078

## Overview

```
My account, Profile ── PreferencesSection (Sowel's)
   language click ── changeLanguage (t() shim) ── re-render ── solite_language ── PUT /me/preferences
   theme click ── applyTheme ── sowel_theme ── (sent, ignored by the box)
login / setup / first refresh of a page ── User.preferences.language ── changeLanguage + solite_language
start ── main.tsx: applyTheme(sowel_theme), language from solite_language else the browser
```

## Data

Nothing new on the box: `preferences.language` is spec 077's (the first account's in `auth.json`,
the others' in `users.json`). In the browser: `solite_language` (`fr`/`en`), `sowel_theme`
(`light`/`system`/`dark`).

## Files changed

| File | Change |
| --- | --- |
| `crates/core/tests/users.rs` | A `PUT /me/preferences` with `theme` stores the language, ignores the theme (no core change expected; if the route refuses `theme`, it is made to ignore it) |
| `ui/src/i18n/{index,react-i18next}.ts` | `changeLanguage(lang)`: sets the language, stores `solite_language`, notifies the app |
| `ui/src/App.tsx` or `main.tsx` | The app renders again on a language change (a key on the root, or a store the `t` hook reads) |
| `ui/src/main.tsx` | `applyTheme(localStorage.getItem("sowel_theme"))`, Sowel's line |
| `ui/src/pages/SettingsPage.tsx` | Sowel's `PreferencesSection` in the Profile tab, with Sowel's handlers |
| `ui/src/store/useAuth.ts` | Apply the account's language at login, setup and the first refresh of a page load |
| `ui/src/i18n/messages.ts` | Sowel's eight `settings.*` keys, French and English |
| Docs | Living spec, `docs/sowel-subset.md`, `docs/design-system.md`, decision D106 |

## Reused

Sowel's `theme.ts` (already ported, spec 014), the `/me/preferences` route and `updatePreferences`
(spec 077), Sowel's `PreferencesSection` classes.
