# Plan: Spec 078

## Steps

- [ ] 1. Living spec updated
- [ ] 2. Core: not applicable but one test (the theme ignored by `PUT /me/preferences`)
- [ ] 3. Interface: `changeLanguage` and the re-render; `main.tsx`'s theme; the Preferences card; the language at login
- [ ] 4. Docs: subset, design system, D106, "No longer true" search
- [ ] 5. Screenshots: My account's Profile with the card, in English and French, Hybrid and Dark

## Test plan

| Module | Scenario | Expected |
| --- | --- | --- |
| `tests/users.rs` | `PUT /me/preferences` `{language: "en", theme: "dark"}` | 200, `language` `en`, no `theme` kept |
| `tests/users.rs` | `PUT /me/preferences` `{language: "de"}` | 400 `Invalid field: language` |
| `i18n` test | `changeLanguage("en")` | `t()` answers English, `solite_language` = `en`, listeners told |
| `SettingsPage.test.tsx` | The card | Two language buttons, three theme buttons, the current ones marked |
| `SettingsPage.test.tsx` | Click Français | The page in French at once; `PUT /me/preferences` with `language: "fr"` |
| `SettingsPage.test.tsx` | Click Dark | `data-theme` dark; `sowel_theme` = `dark` |
| `SettingsPage.test.tsx` | The request fails | Nothing shown; the language stays |
| `useAuth.test.ts` | Login with `preferences.language: "en"` | English applied, `solite_language` = `en` |
| `useAuth.test.ts` | A second refresh in the same page with `language: "fr"` | Nothing applied |
| `main` / theme test | `sowel_theme` = `dark` at start | `applyTheme("dark")` |
| `messages-text.test.ts` | The new keys | No middle dot or em dash, both languages |
| Bundle | `npm run check:bundle` | Under 170 KB; figure recorded |

## Validation

- [ ] Validate command green
- [ ] Agent review done, blocking findings fixed
- [ ] Demo seen and approved by the user
