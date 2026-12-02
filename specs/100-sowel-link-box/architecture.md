# Architecture: Spec 100

## Overview

```
 Sowel's token (swl_...)                        the box's interface (any account)
        |                                                   |
        v                                                   v
  auth::gate  (token valid?)                         API client: no read-only rule,
        |                                            no banner, the card shows the page's
        v                                            address with the pairing code
  users::standard_refusal(identity, request)
     Admin account ........ never refused
     Standard account ..... allow-list (spec 077)
     Sowel's token ........ allow-list (spec 077) + DELETE /system/sowel   <- new
        |
        v
  the routes, unchanged
```

One arm changes in one function of the core; the rest is the interface losing a rule.

## Data

- **`sowel.json`**: unchanged (`tokenHash`, `name`, `url`, `attachedAt`, `accountId`; spec 064).
- **No new file, collection, bound, route, event or Sowel name.**
- **Memory**: none. The gate adds no allocation (the segments of the path are already split for the
  standard account). The interface loses code (the guard, the banner, one component): its gzip
  size goes down, never up (`validate.sh`'s budget check measures it); the card adds a string.

## Files changed

Paths as of `518137f`; the build checks them again.

| File | Change |
| ---- | ------ |
| `crates/core/src/api/users.rs` | `standard_refusal`: only an administrator returns at once; `Identity::Sowel` goes on to the segments and the allow-list; a helper `sowel_own_write(method, segments)` (`DELETE`, `["system","sowel"]`) lets the token's detach through; the comment |
| `crates/core/src/api/mod.rs` | Nothing (the gate and `standard_refusal` are called in the same order, line 477) |
| `crates/core/src/api/sowel.rs`, `auth/sowel.rs` | Nothing: the detach by the token's own call and its live closing (4001) are as spec 064 |
| `crates/core/tests/sowel_link.rs` | The token test turned to the new rights; new tests of the token's reads, order, detach, refused writes and reads, the pre-110a link |
| `crates/core/tests/users.rs` | `sowels_token_keeps_its_rights_and_has_no_account` rewritten: reads `/users` 403, makes a zone 403, `/me` 401 |
| `ui/src/api/client.ts` | `readOnly`, `setReadOnly`, `WRITABLE_WHILE_ATTACHED`, `AttachedError` and the guard in `request` removed |
| `ui/src/store/useSowel.ts` | No `setReadOnly` call, header comment; `fetch` and `detach` stay |
| `ui/src/lib/api-error.ts`, `ui/src/test-utils.ts` | The `AttachedError` case and the `setReadOnly(false)` reset removed |
| `ui/src/pages/DashboardPage.tsx` | `canEdit = isAdmin`; the `useSowel` read and the comments removed |
| `ui/src/components/layout/AttachedBanner.tsx` | Removed, and its use and import in `ui/src/App.tsx` |
| `ui/src/components/settings/SowelCard.tsx` | The text; the page's address (`window.location.origin`) under the code |
| `ui/src/i18n/messages.ts` | `attached.*` (4 keys) removed in both languages; `sowel.description`, `sowel.attachedDescription`, `sowel.detachConfirm` reworded; one new key for the address's label |
| `ui/src/api/client.test.ts`, `App.test.tsx`, `SowelCard.test.tsx`, `DashboardPage.test.tsx` | The read-only cases removed or turned into "attached, the write goes"; the banner test gone |
| `docs/architecture.md` | Line 59: `AttachedBanner` removed from the sentence on the banners |
| `docs/living-spec/README.md`, `docs/sowel-subset.md`, `docs/decisions.md` | The living spec delta; decision D125 |
| `docs/specs-index.md` | The row of spec 100 (done at the end) |

`crates/core/tests/dashboard.rs:557` (`attached_to_sowel_the_api_still_accepts_the_writes`, an
administrator) stays valid, unchanged. `ui/src/components/home/CompactEquipmentCard.test.tsx` matches the search only on a test named
"Read only" about an equipment with no order binding: unrelated, untouched.

## Reused

- Spec 064 whole: the code, the token, `sowel.json`, the card, the detach that closes the live
  connection, `system.sowel.changed`.
- Spec 077's allow-list (`standard_write_allowed`, `admin_read`): the token becomes one more caller
  of it, with no list of its own.
- The tests' servers: `Server` of `tests/sowel_link.rs` and `tests/users.rs` (they already pair,
  hold a token and call with it).
- The card's existing code display and `formErrorText`.

## Not chosen

- **A third role for Sowel** (`Role::Sowel`): a list to keep in step. One arm in the gate instead.
- **The address served by the box** (a field of `GET /system/sowel`): a field Sowel's API does not
  have, and the box does not know the name the person used. The browser's origin instead.
- **A link indicator in the top bar** instead of the banner: Decided in autonomy 1 (card only).
- **Keeping the token an administrator's**: nothing in the design's decisions needs it.
- **Editing D91, D104, D105**: a replacement is a new record (D125), as the decisions' file works.
