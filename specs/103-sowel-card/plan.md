# Plan: Spec 103

## Steps

- [x] 1. Living spec updated (the delta), « No longer true » searched and filled
- [x] 2. Core: `Reach::Lan { name, address }` and its users; `LiveHub::sowel_connected`
- [x] 3. Core: `GET /system/sowel` with `boxAddress`, `boxName`, `connected`
- [x] 4. Host adapter: not applicable (the Mac host is loopback: `null` fields, `connected` from
      the hub as on the box)
- [x] 5. Firmware: the local address of each accepted connection in `Reach::Lan`
- [x] 6. UI: `copyText`, the new `SowelLink` fields and the 10 s re-read, the card, the texts
- [x] 7. UI: « Solite » for « boîtier » / « box » in `messages.ts` and `wifi/texts.ts`
- [x] 8. Screenshots of the four states, Hybrid and Dark

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| core `api/sowel` | Lan request on port 80 with address 192.168.1.20, name `solite-a1b2c3`, detached | `boxAddress` `http://192.168.1.20`, `boxName` `solite-a1b2c3.local`, `connected` false, the four old fields as before |
| core `api/sowel` | Lan request, port 8080 | `boxAddress` `http://192.168.1.20:8080` |
| core `api/sowel` | Lan request with `address: None` | `boxAddress` null, `boxName` set |
| core `api/sowel` | Loopback request (Mac host) | `boxAddress` and `boxName` null |
| core `api/sowel` | Attached, a Sowel client seated on the hub | `connected` true |
| core `api/sowel` | Attached, no Sowel client (or only page clients) | `connected` false |
| core `api/sowel` | Attached, the Sowel client then disconnected | `connected` false |
| core `api/sowel` | Detached, a Sowel client still in the hub | `connected` false |
| core `api/sowel` | `Reach::Setup` request | `boxAddress` and `boxName` null |
| core `network` | `lan_address`: `192.168.1.20`, `::ffff:192.168.1.20`, `0.0.0.0`, `::`, `fe80::1` | `Some(192.168.1.20)` twice, then `None` three times |
| core `live` | `sowel_connected` with a replaced (told to close, not yet dropped) and a new Sowel client | true; still true with only the replaced one; false once both are dropped |
| core `api` | The `Host` rule with `Reach::Lan` and any `address` | unchanged answers (existing `lan_api` tests pass with `address: None`) |
| ui `SowelCard` | Not attached, no code | pill « Non rattaché », the one sentence, « Rattacher à Sowel » |
| ui `SowelCard` | A code, `boxAddress` and `boxName` given | address field shows `boxAddress`, « Ou par son nom » line, code digits, pill « En attente de Sowel » |
| ui `SowelCard` | A code, `boxAddress` null | the page's own address; no name line when `boxName` null |
| ui `SowelCard` | Time left 3:33 then 0:45 | bar width ~71 %; under 60 s the warning class |
| ui `SowelCard` | Code ended | the ended message and the primary « Nouveau code » |
| ui `SowelCard` | Copy with a clipboard | `writeText` called with the value; « Copié » then back after 1.5 s |
| ui `copyText` | No clipboard: `execCommand` succeeds / fails | true / the element's text left selected, false |
| ui `SowelCard` | Attached, `connected` true / false | « Connecté » success pill / « Non connecté » warning pill |
| ui `SowelCard` | Attached, `url` null | no « Adresse » line |
| ui `SowelCard` | Attached: re-read every 10 s while visible, none when hidden, at once when shown again | `fetch` called after 10 s; not called while `document.hidden`; called on `visibilitychange` to visible |
| ui `SowelCard` | The EN texts of R6 | the card in English shows them |
| ui `SowelCard` | Detach: confirmation text, Cancel, Détacher | one sentence; Cancel sends nothing; Détacher detaches (existing test kept) |
| ui `SowelCard` | Attach and detach seen by the store (`system.sowel.changed`) | the card follows (existing test kept) |
| ui `messages` | Every FR and EN text, and `wifi/texts.ts` | none contains « boîtier » nor the word « box » |
| core `auth/presence`, `backup/restore` | The refusal and restore messages (R5) | say « Solite »; their existing tests updated |

## Validation

- [x] Validate command green (`sh scripts/validate.sh --pre-merge`)
- [x] Agent review done, blocking findings fixed
- [x] Demo seen and approved by the user (Mac, then the box with the user's yes to flash)
