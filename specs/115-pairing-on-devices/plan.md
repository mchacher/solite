# Plan: Spec 115

## Steps

- [x] 1. Living spec delta applied
- [x] 2. Core, adapters, API: not applicable (interface only)
- [x] 3. UI: `PairingStrip`, `DevicesPage`, `DeviceList`, the redirect, i18n; the Discovery screen removed
- [x] 4. Tests (below); docs (D144, architecture, design system, roadmap inbox line)
- [x] 5. Validate; review; demo on the Mac with the simulated radio

## Test plan

| Module | Scenario | Expected |
| --- | --- | --- |
| DevicesPage | "Allow pairing" | `POST permit-join {"time": 180}`, the strip with the text and the countdown, the button hidden |
| DevicesPage | Stop | `POST {"time": 0}`, the strip gone, the button back |
| DevicesPage | The countdown ends | The strip gone, the button back |
| DevicesPage | Opened while pairing is open | The strip with the remaining time |
| DevicesPage | The radio refuses | Its text under the strip |
| DevicesPage | The route fails when opening | Its text in the error line, no strip, the button stays |
| DevicesPage | Stop refused | Its text under the strip |
| DevicesPage | A standard user | No button, no strip, no "Set up"; the empty text "No device yet" |
| DevicesPage | A device discovered with pairing not allowed from the page | Marked "New" too |
| DevicesPage | Tabs (two integrations) | The marked device first in its tab and in All |
| DevicesPage | Pairing allowed again after Stop | The count goes on (not reset) |
| DevicesPage | A marked device removed while its Setup dialog is open | The dialog closes, the row and the count go |
| DevicesPage | The pulsing dot | `motion-safe:animate-pulse` |
| DevicesPage | A device discovered | First, "New", highlighted; the strip's count "1 found" |
| DevicesPage | Two discovered | The latest first, then the other, then the paired ones in their order |
| DevicesPage | "Set up" on a new row | The Setup dialog for that device; the device's page not opened |
| DevicesPage | A paired row | No "Set up" |
| DevicesPage | After Stop | The marks stay |
| DevicesPage | The page left and opened again | No marks |
| DevicesPage | A marked device removed | Gone from the list and the count |
| DevicesPage | No device yet | The empty text "Allow pairing, then ...", the button there |
| DevicesPage | French | "Autoriser l'appairage", "Appairage autorisé : ...", "2 trouvés", "Arrêter", "Configurer" |
| usePairing | More than 64 found | The oldest mark drops (existing test kept) |
| App / nav | `#/discovery`, `#/discovery/solite`, the sidebar entry | `#/devices` (replaced), pairing allowed, Devices highlighted |
| App / nav | `#/discovery` while pairing is open | No new `POST`, the countdown goes on |
| App / nav | `#/discovery` by a standard user | `#/devices`, no `POST`, no error |
| Existing tests | App.test.tsx, Sidebar.test.tsx, admin-nav-items.test.ts, top-bar-context.test.ts, DevicesPage.test.tsx ("Add devices", "Pair one in Discovery"), DiscoveryPage.test.tsx | Rewritten for the shortcut and the new texts; DiscoveryPage's tests moved to DevicesPage's |
| DeviceList | Rows without marks | Unchanged (existing tests) |

## Validation checklist

- [x] `sh scripts/validate.sh --pre-merge` green
- [x] The interface's budget (200 KB gzip) held
- [x] code-reviewer ran
