# Spec 078: language-picker

## Context

The box's interface speaks French or English after the browser's language: nothing lets a person
choose, and nothing writes `localStorage["solite_language"]` (`ui/src/i18n/index.ts`). The
roadmap's next item after local users (the user, 2026-11-29): "Each person picks French or English
in their settings, exactly as in Sowel; the choice follows them from one browser to another."

Sowel reference: v1.92.0, commit `e706a146` (`origin/main`): `ui/src/pages/SettingsPage.tsx`
(`PreferencesSection` in the Profile tab: language `en`/`fr`, theme `light`/`system`/`dark`),
`ui/src/main.tsx` (`applyTheme(localStorage.getItem("sowel_theme"))`), `ui/src/theme.ts`,
`ui/src/i18n/index.ts`, `ui/src/store/useAuth.ts` (`updatePreferences`), `src/api/routes/me.ts`
(`PUT /me/preferences`), `src/shared/types.ts` (`UserPreferences`).

## Goals

1. My account's Profile tab gains Sowel's Preferences card, unchanged: the language (English,
   Français) and the theme (Light, System, Dark).
2. The language is kept in the person's account and applied when they log in, in any browser (the
   roadmap's "follows them"; Sowel stores it but applies it only from the browser).
3. The theme is kept in the browser, as Sowel applies it.

## Out of scope

- The theme kept in the account (Sowel stores it but applies it from the browser only; keeping it
  would need a new field for the first account, whose `auth.json` an older image must still read,
  D54): it stays in the browser (`sowel_theme`).
- Other languages; Sowel's other preferences.

## Requirements

### R1: The account's language

`PUT /api/v1/me/preferences` stays as spec 077 serves it: `{preferences: {language}}`, `fr` or
`en` (else 400 `Invalid field: language`), other keys (Sowel's interface sends `theme` too)
ignored; the answer is the `User`. `language` is always present (Sowel's default `fr` for an
account that never chose). The first account's language is its existing `auth.json` field (saved
by the saver, as today), another account's is its `users.json` entry (spec 077; the same errors:
409 while a backup reads, 409 `Users file is full`, 500 `Users file unreadable`). Nothing new is
stored; the memory worst case does not move (1,045,501 bytes).

### R2: The interface

- **Preferences card**: Sowel's `PreferencesSection`, ported unchanged with its keys
  (`settings.preferences`, `settings.language`, `settings.languageEn`, `settings.languageFr`,
  `settings.theme`, `settings.themeLight`, `settings.themeSystem`, `settings.themeDark`, in French
  and English), in the Profile tab under the profile, for every account.
- **Language**: a click changes the interface's language at once (Solite's `t()` shim gains
  `changeLanguage`, and the app renders again in the new language), stores `solite_language` and
  sends `PUT /me/preferences` with the account's preferences and the new language (Sowel's
  `{...user.preferences, language}`). A failed request shows nothing (as Sowel's) and the choice
  stays in this browser.
- **Theme**: a click applies it (`applyTheme`, Sowel's), stores `sowel_theme`; the card also sends
  it with the preferences, as Sowel's, and the box ignores it. At start the interface applies
  `sowel_theme` (Sowel's `main.tsx` line; today Solite applies `system` always).
- **At login and setup, and at the first refresh of a page load**: the account's `language` is
  applied and stored in `solite_language` (so it follows the person); the later refreshes (every
  15 minutes) apply nothing, so a choice whose request failed is not reverted.
- Budget: the card and the keys, about 1 KB gzip in the first load.

## Living spec delta

- `docs/living-spec/README.md`: My account (the Preferences card); the interface's language
  (chosen in My account, applied at login, else the browser's); the theme (Light, System, Dark,
  kept in the browser, the system's by default; line ~140 "Dark theme as the system asks").
- `docs/sowel-subset.md`: `UserPreferences` (language kept, theme accepted and ignored).
- `docs/design-system.md`: the ported card (lines ~52, ~68 "no preferences"), the theme setting
  (~98-99).
- Comments: `ui/src/pages/SettingsPage.tsx:3`, `ui/src/main.tsx:7`.
- Decision D106.

### No longer true

Search: `solite_language`, `browser's language`, `prefers-color-scheme`, `no preferences`,
`PreferencesSection`, `theme` in `docs/`, `README.md`, `.claude/`, `ui/src` comments.

## Acceptance criteria

- [x] My account shows Sowel's Preferences card (language, theme).
- [x] A language click changes the whole interface at once and survives a reload.
- [x] A theme click applies at once and survives a reload.
- [x] A login in a fresh browser applies the account's language.
- [x] A later refresh (not the page's first) after a failed language request keeps this browser's choice.
- [x] `PUT /me/preferences` with `theme` and `language: "en"` stores the language, ignores the theme.

## Edge cases

- An account that never chose: `fr` (Sowel's default) at its login.
- The request fails: nothing shown, the choice stays in this browser until the next reload or
  login (the first refresh of a page applies the account's language).
- Attached to Sowel: `PUT /me/preferences` is allowed (spec 077).
- A standard user: the card is theirs, as Sowel's.

## Sowel contract

`UserPreferences.language` (`src/shared/types.ts`), `PUT /me/preferences`. Divergences (D106): the
theme is accepted and not kept; the language is applied at login.

## How the user will check it

On the Mac: My account, Profile: English, then Dark: the interface changes at once; reload: kept;
log out, log in from a private window: English again (the theme is the system's there).
Screenshots, Hybrid and Dark.

### Result (2026-11-30, on the Mac, the user away: run in autonomy)

On spec 075's demo data, with Léa (a standard account made on the Users page, in French, Sowel's
default, set to English for the run): in an English browser, My account's Profile showed Sowel's
Preferences card under the profile (English, Français; Light, System, Dark). A click on Français
turned the whole interface French at once (the menu: Accueil, Mon compte, Se déconnecter; the top
bar: Heure maison; the card: Langue, Thème), a click on Sombre turned it dark, and a reload kept
both. `POST /auth/login` then answered `preferences.language` `fr` and no theme (the box ignores
it). In a fresh English browser with nothing stored, Léa's login brought the dashboard in French
(Accueil, Marche, Arrêt, 19,0°) in the system's light theme, as specified. The box was not
flashed.
