# Spec 103: The Sowel link card, redone

## Context

The first test with a real Sowel (2026-12-06) showed two problems with the card « Lien avec
Sowel » (Settings → Sowel, `ui/src/components/settings/SowelCard.tsx`):

- it looks unfinished: the code is plain spaced text glued to the next line, there is no copy
  button, the countdown is a number inside a sentence, the text repeats itself three times
  (issue mchacher/solite#190);
- the address it tells the user to type is the page's own (`window.location.origin`). Opened by
  its name, the card shows `http://solite-<6 hex>.local`, and a lookup of that name takes 5 s on
  macOS (the box answers mDNS `A` but not `AAAA`, and ESP-IDF's `mdns` 1.8.2 sends no negative
  answer), so Sowel's pairing, which gives up at 5 s, always fails with it (issue
  mchacher/solite#191). The box's IPv4 address works.

The user approved a mock-up of the four states (2026-12-06, artifact « Carte Lien avec Sowel »,
version 4), with a « Connexion » line in the attached state, and asked that the interface say
« Solite », never « boîtier » / « box ». Sowel's side mirrors this card with its page « Lien avec
Solite » (Sowel's spec 230, issues mchacher/sowel#1371 and #1372, on its branch
`feat/230-solite-annexes`).

## Goals

1. The card shows the two values Sowel's form asks for, in its order and with its words: the
   box's IPv4 address first, its name under it, then the code, each with a Copy button.
2. The attached card names the Sowel, says whether it is connected now, and detaches with a short
   confirmation.
3. The interface calls the device « Solite » (FR and EN).

## Decisions taken with the user (2026-12-06)

1. The server's messages shown by the interface say « Solite » too (R5).
2. A cut network leaves « Connecté » until the keep-alive drops Sowel's client (about 45 s on the
   box): accepted (R2).
3. At the box check, Copy must really put the value in the clipboard on the plain `http://` page.

## Out of scope

- A negative mDNS answer for `AAAA` (#191, part 1): not offered by ESP-IDF's `mdns` 1.8.2, and an
  IPv6 address goes against the radio image's IPv4-only network; Sowel resolves the name over IPv4
  instead (mchacher/sowel#1374). Left in the roadmap inbox.
- Sowel's texts (done on Sowel's branch).
- The setup hotspot's own page keeps its layout; only its words change (R5).

## Requirements

### R1: The box's address and name in the link's state

`GET /api/v1/system/sowel` answers `{attached, name, url, attachedAt, boxAddress, boxName,
connected}`; the three new fields are added at the end, the others unchanged.

- `boxAddress`: `http://<IPv4>` of the box on the home network, read on the request's own
  connection (the socket's local address, `getsockname`), with `:<port>` when the server's port is
  not 80; `null` when the request did not come over the home network (the Mac host's loopback, the
  setup hotspot) or the address cannot be read. The firmware hands the raw address to the core,
  whose `lan_address(IpAddr) -> Option<Ipv4Addr>` keeps an IPv4 address, reads an IPv4-mapped IPv6
  address (`::ffff:a.b.c.d`, lwIP's dual-stack sockets) as IPv4, and gives `None` for the
  unspecified address or a true IPv6 address. Every `Reach::Lan` built by `firmware/src/http_server.rs`
  (the API jobs, the static files, the guarded requests) carries it; `live_ws.rs` and the QEMU
  script phase pass `None` (no route there reads it).
- `boxName`: `solite-<6 hex>.local`, the box's mDNS name, on the home network; `null` on the Mac
  host.
- Neither is stored: each request reads them again (an address renewed by DHCP shows at the next
  read).

### R2: Whether Sowel is connected now

`connected` is `true` when the box is attached and the live hub holds at least one client opened
with Sowel's token (D129) at the time of the request, `false` otherwise. Not attached, it is
`false` even while a Sowel client is still in the hub (right after a detach, before its 4001
close). A client already told to close (replaced by a newer socket, or its queue overflowed) still
counts until the hub drops it: at most one turn of its thread.

How fast it falls to `false`: when Sowel closes its socket (Sowel stopped cleanly), at once; when
the network is cut or Sowel's machine loses power, once the box's TCP keep-alive declares the
client dead (about 45 s on the box, 60 s of silence on the host, see « Live events »). The card
adds at most 10 s (R4). Accepted by the user (2026-12-06): a faster detection needs a ping, out of
scope.

### R3: The card, not attached

- Title « Lien avec Sowel », a status pill « Non rattaché », one sentence: « Rattaché, Sowel
  affiche et pilote les équipements de Solite. Ils se règlent toujours ici. », the primary button
  « Rattacher à Sowel » (the label Sowel's form help cites, unchanged).
- With a code: the pill « En attente de Sowel » (warning colours); one sentence « Saisissez ces
  deux valeurs dans Sowel, page « Lien avec Solite ». »; the field « Adresse du Solite » with
  `boxAddress` (or the page's own address when `boxAddress` is `null`) and a Copy button, the line
  « Ou par son nom : `<boxName>` » under it when `boxName` is not `null`; the field « Code
  d'appairage » with the 6 digits in large monospace and a Copy button; a bar of the time left
  (full at 5 minutes), in the warning colour under 60 s, with « Expire dans m:ss » and a discreet
  « Nouveau code » link.
- The code ended unused: a message « Le code a expiré sans que Sowel l'utilise. Demandez-en un
  nouveau : il est valable 5 minutes. » and the primary button « Nouveau code ».
- Copy: the value goes to the clipboard and the button reads « Copié » for 1.5 s. Where the
  browser offers no clipboard (a plain `http://` page on the home network is not a secure
  context), the copy goes through a selection and the browser's copy command; when that fails too,
  the value is left selected for the user to copy.

### R4: The card, attached

- The pill « Rattaché » (success colours); the Sowel's name in a lead line with the sentence
  « Sowel affiche et pilote les équipements de Solite. Ils se règlent toujours ici. »;
- a list: « Connexion » with « Connecté » (success) or « Non connecté » (warning) from
  `connected`; « Adresse » with the Sowel's `url` as a link opening a new tab (the line left out
  when Sowel gave none); « Depuis le » with the date and time;
- the button « Détacher de Sowel » (error colour, outlined); its confirmation: title « Détacher de
  Sowel ? », text « Sowel n'aura plus accès à Solite. », buttons « Annuler » and « Détacher » (error
  fill).
- While attached and the page visible, the card reads the state again every 10 s, and at once
  when the page becomes visible again (`visibilitychange`); none while hidden. An attach or detach
  still follows at once through `system.sowel.changed`. The 3 s read while a code shows is
  unchanged.
- « Depuis le » shows the date and time with the browser's locale (`toLocaleString`, as today).

### R5: « Solite », not « boîtier »

Every text of the interface's translation files (`ui/src/i18n/messages.ts`, FR and EN, and the
setup page's `ui/src/wifi/texts.ts`) says « Solite » where it said « boîtier » / « box », with the
grammar adjusted (« Redémarrer Solite ? », « Solite redémarre »). No `.tsx` file holds such a
text (searched: the only `box` words are variables). Code identifiers, keys and the docs' technical
English (« the box ») are unchanged. The server's own messages shown by the interface
(`crates/core/src/auth/presence.rs`: « Unplug the box... », « Press the button on the box... »,
« Confirmation at the box is not available »; `crates/core/src/backup/restore.rs:138`: « Backup
restored: the box restarts... ») say « Solite » too (the user's decision, 2026-12-06).

### R6: The card's texts, FR and EN

| Key | FR | EN |
| --- | --- | --- |
| title | Lien avec Sowel | Link with Sowel |
| notAttached | Non rattaché | Not attached |
| description | Rattaché, Sowel affiche et pilote les équipements de Solite. Ils se règlent toujours ici. | Once attached, Sowel shows and operates Solite's equipments. They are still set here. |
| attach | Rattacher à Sowel | Attach to Sowel |
| waiting | En attente de Sowel | Waiting for Sowel |
| typeIn | Saisissez ces deux valeurs dans Sowel, page « Lien avec Solite ». | Type these two values in Sowel, page "Link with Solite". |
| address | Adresse du Solite | Solite's address |
| byName | Ou par son nom : {{name}} | Or by its name: {{name}} |
| code | Code d'appairage | Pairing code |
| copy / copied | Copier / Copié | Copy / Copied |
| expiresIn | Expire dans {{time}} | Expires in {{time}} |
| newCode | Nouveau code | New code |
| codeEnded | Le code a expiré sans que Sowel l'utilise. Demandez-en un nouveau : il est valable 5 minutes. | The code ended before Sowel used it. Ask for a new one: it is valid for 5 minutes. |
| attached | Rattaché | Attached |
| attachedDescription | Sowel affiche et pilote les équipements de Solite. Ils se règlent toujours ici. | Sowel shows and operates Solite's equipments. They are still set here. |
| connection | Connexion | Connection |
| connected / notConnected | Connecté / Non connecté | Connected / Not connected |
| sowelAddress | Adresse | Address |
| since | Depuis le | Since |
| detach | Détacher de Sowel | Detach from Sowel |
| detachTitle | Détacher de Sowel ? | Detach from Sowel? |
| detachConfirm | Sowel n'aura plus accès à Solite. | Sowel will no longer have access to Solite. |
| detachAction | Détacher | Detach |

The EN words match Sowel's English page (« Link with Solite », « Pairing code »).

### R7: Bounds

No new state on the box: the address is read per request (one `getsockname` call, no
allocation), `connected` scans the hub's at most `MAX_CLIENTS + SOWEL_SEATS + 1` clients. The
firmware grows by the few hundred bytes of the helper call (under the 90 % ceiling, D131, checked
by `validate.sh`); the interface by the card's new texts and `copyText`, a few KB at most before
gzip, checked against the 170 KB gzip budget by `validate.sh`.

## Living spec delta

### docs/living-spec/README.md, « Attaches to Sowel »

- Changed: « The state: `GET /api/v1/system/sowel` answers `{attached, name, url, attachedAt}` » →
  answers `{attached, name, url, attachedAt, boxAddress, boxName, connected}`, with R1 and R2's
  meaning.
- Changed: « The interface » paragraph → the card of R3 and R4: the IPv4 address first with the
  name under it and Copy buttons, the time-left bar, the attached card's Connexion line and its
  10 s refresh, the short detach confirmation.
- Changed: the announce's last sentence « The card keeps showing the address: typing it in Sowel
  works as before. » → the card shows the IPv4 address first: a lookup of the `.local` name by any
  family waits 5 s on macOS, the box sending no negative answer for `AAAA`.

### docs/living-spec/README.md, the interface's language

- New: the interface names the device « Solite » (FR and EN), never « boîtier » / « box ».

### No longer true

Searched for `window.location.origin`, « page's address », « address of the page », « boîtier »,
« the box » in quoted interface texts:

- `docs/living-spec/README.md`, « Attaches to Sowel », the interface paragraph (« the address of
  the page (`window.location.origin`) to type in Sowel ») → rewritten by the delta above.
- `docs/living-spec/README.md`, the update overlay's quoted text « The box still runs the previous
  version. » → « Solite still runs the previous version. ».
- `docs/living-spec/README.md`, the Restart card's quoted texts « Restart the box? It is back in
  about a minute. » and « The box is restarting. ... » → « Restart Solite? ... », « Solite is
  restarting. ... ».
- `docs/living-spec/README.md`, the presence check's quoted refusal « Unplug the box and ... » →
  « Unplug Solite and ... » (with R5's server messages).
- `docs/decisions.md`, D125's sentence « The card shows the address to type in Sowel with the code:
  the page's `window.location.origin` ... no route is added » → not edited (history): a new
  decision D132 replaces that sentence (the card shows the box's IPv4 address from
  `GET /system/sowel`, read on the request's socket; why: the `.local` lookup's 5 s on macOS).
- `docs/living-spec/README.md`, the specs table's row 100 (« the card shows the page's address ») →
  left: it records what spec 100 did.

Any other sentence found at build is added here.

## Acceptance criteria

- [x] On the box opened by its name, the card with a code shows `http://<the box's IPv4>` as the
      address to type, the name under it; Sowel attaches with it at the first try.
- [x] Copy puts each value in the clipboard on the box's plain `http://` page (or leaves it
      selected), and says « Copié ».
- [x] The time-left bar empties over 5 minutes and turns orange under one minute; the ended code
      shows its message and « Nouveau code ».
- [x] Attached, « Connexion » says « Connecté » while Sowel runs, « Non connecté » within 10 s
      of Sowel stopped cleanly, and within about a minute of its network cut.
- [x] The detach confirmation has one sentence; detaching works as before.
- [x] No user-facing text says « boîtier » or « box ».
- [x] Both themes (Hybrid and Dark) match the approved mock-up, kept as
      `specs/103-sowel-card/mockup.html` (version 4).

## Edge cases

- `boxAddress` `null` (Mac host, unreadable socket): the card shows the page's own address, as
  today; `boxName` `null`: no « Ou par son nom » line.
- A port other than 80 (the Mac host on 8080 is loopback, so `null`; a box never has another
  port, kept for correctness): `:<port>` in `boxAddress`.
- A request over the setup hotspot (`Reach::Setup`) never reaches this route (the hotspot serves
  only its own routes); the status function still answers `boxAddress` and `boxName` `null` for
  it (tested).
- Sowel connected then replaced by a newer socket (D129): still `connected` (one seated).
- Sowel's socket closed cleanly (Sowel stopped): `connected` `false` at once, the card within
  10 s. Network cut or Sowel's power lost: `false` once the keep-alive drops the client (about
  45 s on the box, 60 s on the host), the card 10 s after (R2).
- Detached, a Sowel client still in the hub before its 4001 close: `connected` `false`.
- The page hidden then shown: the state is read at once, not after 10 s.
- The clipboard refused and the copy command failing: the value selected, the button unchanged.
- A code asked while the page is in the background: the timer counts from the code's `expiresAt`,
  not from ticks, so it is right when the page comes back (unchanged behaviour).
- Detached from Sowel's side while the card shows attached: `system.sowel.changed` turns it back
  at once (unchanged).

## Sowel contract

None: `/system/sowel` is Solite's own route (spec 064); the three fields are Solite's own. The
card's words mirror Sowel's « Lien avec Solite » page (Sowel's `ui/src/i18n/locales/fr.json`,
`annexes.form.address`, `annexes.form.code`, `annexes.form.help` on `feat/230-solite-annexes`).

## How the user will check it

On the Mac (`cargo run -p solite-host -- --sim scenarios/garage.json --serve`, `cd ui && npm run
dev`): screenshots of the four states in Hybrid and Dark, the Copy buttons, the bar. Then on the
box, with the user's yes to flash (its storage kept): open it by its name, ask a code, attach the
test Sowel with the shown address (Copy must put it in the clipboard: the `execCommand` path works
on a plain `http://` page); stop the test Sowel and see « Non connecté » within 10 s.

**Result (2026-12-06, the Dongle Max, flashed with `box.sh flash --image radio --keep-storage`,
its home kept):** `GET /system/sowel` through `solite-b5a42c.local` answered `boxAddress`
`http://<the box's IPv4>` and `boxName` `solite-b5a42c.local`; the user opened the card by the
name, copied the address and the code, and the test Sowel (Sowel's `feat/230-solite-annexes`,
`53abbe45`) attached at the first try; « Connecté » shown; the test Sowel stopped, `connected`
read `false` at once (the card follows within its 10 s). The user: « tout marche c'est nickel ».
Mac screenshots of the seven states, both themes, matched the mock-up.
