# Releasing Solite

How a release is made, signed and published, and how the signing key is kept. The script is
`scripts/release.sh`, the workflow `.github/workflows/release.yml` (decision D63, key custody D64).
The behaviour is in [the living spec](living-spec/README.md), "Publishing a release".

A release holds `solite-<version>.sup` (the signed update file a running box installs),
`solite-<version>-flash.bin` (the whole image for a first USB flash), `SHA256SUMS` and
`manifest.json` (which a running box reads to find the latest release, spec 039). The notes come from [release-notes.md](release-notes.md).

## The key, once

1. Make the signing key **outside the repository**:
   `cargo run -p solite-host -- --update-keygen ~/keys/solite.update-key`. It writes 64 hex
   characters (mode `0600`) and prints `public key: <64 hex>`; it refuses a path inside a git
   working tree.
2. Commit the public key: its 64 hex characters and a newline in `release/update-key.pub`, on a
   branch, through a pull request (it is not a secret; the file makes a release reproducible from
   its tag).
3. Keep the private key: an entry in a password manager and an offline copy, the encrypted archive
   of the private repository `mchacher/solite-ops` (D82, below).
   A lost key means a box can only be updated by a USB flash.

## The recipe key, once (spec 042, D78)

The script recipes a box installs are signed with a **second key**, the recipe key, never the
update key: a leak of one does not give the other. The image carries its public half; the private
half signs the recipes (the user's computer, and a secret of `mchacher/solite-recipes`' CI, never in
this repository).

1. Make it **outside the repository**, as the signing key above:
   `cargo run -p solite-host -- --update-keygen ~/keys/solite.recipe-key`.
2. Commit its public half: 64 hex characters and a newline in `release/recipe-key.pub`, on a branch,
   through a pull request. `scripts/release.sh` and the release workflow **refuse to build without
   it** (`release: the recipe key's public file ... is missing`): no release until the key is made,
   since a release that cannot install a recipe could never install any (no script is built into an
   image). `scripts/box-session.sh` builds with it when the file exists.
3. Sign a recipe: `cargo run -p solite-host -- --recipe-sign <script.js> --key
   ~/keys/solite.recipe-key --out <script.srs>` (the version and id are read from the script, which
   must declare `version: "x.y.z"`); check it with `--recipe-verify <script.srs> --public-key <64 hex>`.
4. Keep the private key as the signing key's: a password manager and an offline copy. A recipe key
   that leaks is replaced by a firmware that carries the new public key, and the scripts are signed
   again (the rotation's design is a line of the roadmap's inbox).

## The encrypted copy of the secrets (D82)

The two private keys, the box's password and its Wi-Fi settings are kept as one archive encrypted
with `gpg` in the private repository `mchacher/solite-ops`; its passphrase is in the operator's
password manager only. On a new computer: clone it beside this repository and follow its README,
which restores `~/keys/` and `~/.config/solite/` with their files in mode 600. A change of a key or
of the box's password is followed by an update of the archive (the same README). The release CI
does not read it.

## The GitHub environment and its secrets (typed by the user)

The signing key reaches the CI as an **environment secret** of the environment `release`, which only
a tag `v*` can use: a branch's workflow or a pull request cannot read it. A bridging release (below)
uses a second secret of the same environment, `SOLITE_UPDATE_KEY_PREVIOUS`, the old private key,
set just before the bridge is tagged and deleted after it. Set the environment up
**before the first tag** (GitHub creates a missing environment without protection at the first run).
With `<owner>/<repo>` the repository:

```
# The environment, then its deployment rule: tags v* only.
gh api -X PUT repos/<owner>/<repo>/environments/release \
  -F 'deployment_branch_policy[protected_branches]=false' \
  -F 'deployment_branch_policy[custom_branch_policies]=true'
gh api -X POST repos/<owner>/<repo>/environments/release/deployment-branch-policies \
  -f name='v*' -f type=tag
# The secret, read from the key file (never typed on the command line).
gh secret set SOLITE_UPDATE_KEY --env release --repo <owner>/<repo> < ~/keys/solite.update-key
gh secret list --env release --repo <owner>/<repo>
# Only for a bridging release (see "Rotating the key"), from the OLD key file; deleted after it.
gh secret set SOLITE_UPDATE_KEY_PREVIOUS --env release --repo <owner>/<repo> < ~/keys/old.update-key
gh secret delete SOLITE_UPDATE_KEY_PREVIOUS --env release --repo <owner>/<repo>
```

A required reviewer on the environment is optional: the tag push is already the user's yes, a
reviewer adds one click before each publication.

**A ruleset on the tags** is recommended. The `main` check of the workflow guards against a
mistake, not against a person with push rights (it runs from the tagged commit's own workflow
file, and the environment's rule looks at the tag's name only), so limit who can create `v*` tags:

```
gh api -X POST repos/<owner>/<repo>/rulesets --input - <<'JSON'
{
  "name": "release tags",
  "target": "tag",
  "enforcement": "active",
  "conditions": { "ref_name": { "include": ["refs/tags/v*"], "exclude": [] } },
  "rules": [ { "type": "creation" }, { "type": "update" }, { "type": "deletion" } ],
  "bypass_actors": [ { "actor_id": 5, "actor_type": "RepositoryRole", "bypass_mode": "always" } ]
}
JSON
```

(`actor_id` 5 is the repository's admin role: only an admin creates, moves or deletes a release
tag.)

## A release

`/solite-release` does it: the version in three files and the notes in a pull request, the tag on
the merge commit of `main`, the CI. By hand, the same steps:

1. A branch `chore/release-vX.Y.Z`: the `version` of `Cargo.toml` (`[workspace.package]`),
   `firmware/Cargo.toml` and `ui/package.json`, `cargo check` for `Cargo.lock`, a section
   `## X.Y.Z (date)` at the top of `release-notes.md`. A pull request, CI green, merged.
2. On `main` at the merge commit: `git tag -a vX.Y.Z -m "<the notes>"`, then `git push origin
   vX.Y.Z`. The workflow refuses a tag that is not on `main`, an empty secret and a missing
   `release/update-key.pub` or `release/recipe-key.pub`; the tag and the public keys are checked before the build, the secret
   (the two secrets of a bridging release) by the `sign` job, after it.
3. `gh run watch`; the release is at `https://github.com/<owner>/<repo>/releases/tag/vX.Y.Z`, and
   `releases/latest/download/manifest.json` points at it.

A tag starts three jobs: `firmware` builds the radio image (no secret, no environment: it runs the
build tools), `sign` (the environment `release`, the secret; two for a bridge) signs and checks the image it is given,
`publish` makes the GitHub release. A secret is never in a job that runs build code.

**Dry run**: Actions, Release, Run workflow. It builds with a throwaway key and publishes nothing
(the artifact `dry-run-<sha>` holds `manifest.json` and `SHA256SUMS` only). Run it once before the
first tag. When `release/update-key.bridge` is in the tree (a merged bridge, before it is tagged),
the dry run makes a second throwaway key and a bridge file of its own (the tree's version, the first
key as `previous`) and runs the bridge's checks and signing with them: it reads no secret, so it
proves the bridge's mechanics, not that the two real secrets are set.

**On the Mac**, the same files: `sh scripts/release.sh <x.y.z> --key-file <file>` (the ESP32
toolchain exported, `ui/node_modules` present); they land in `target/solite-release/<x.y.z>`.

## A release that needs another one first (`release/min-version`)

The file `release/min-version` holds one version. While it is in the tree, the workflow passes it to
`scripts/release.sh --min-version`, and the manifest's `minVersion` says it: a box below that
version does not install the release from its version badge. An empty file stops the release, and so
does a version that is not lower than the release's own.

It reads **0.15.0**: the releases after it write the on/off names `on_off_state` and `toggle_power`
(D158), and a box that goes back must land on a firmware that reads them, the oldest being 0.15.0.
So 0.15.0 is tagged before the change that writes them is merged; a 0.15.0 tagged with the file in
its tree is refused.

**What the user of a box on 0.14.x does.** The Version page shows the new version greyed, with no
update button, and a link to its notes ("This version cannot be installed directly from this one" is
the tooltip only, which a phone does not show). They install 0.15.0 first: download `solite-0.15.0.sup` from the `v0.15.0` release page on
GitHub, then choose it in the Updates card of the Version page. Once on 0.15.0, the button offers
the latest release. `scripts/release.sh` writes these steps at the top of the notes of every release
that has a minimum. A `.sup` carries
no minimum: a later one uploaded by hand on 0.14.x is installed, with no way back.

**Removing the file**: in the pull request of a release, once every box in use runs 0.15.0 or later.
A box below it that updates after that goes straight to the latest release.

## Rotating the key: a bridging release (spec 040)

The public key is compiled into the image (`SOLITE_UPDATE_PUBLIC_KEY`, committed as
`release/update-key.pub`) and the update file's format 1 has no field for a next key. A rotation is
one **bridging release**: built with the **new** public key compiled in, signed with the **old**
private key, which the boxes in the field still accept. A box that installs it trusts the new key
only from then on.

1. Make the new key outside the repository: `cargo run -p solite-host -- --update-keygen
   ~/keys/solite-new.update-key`. Keep it like the first one (password manager, offline copy).
2. In GitHub, just before tagging the bridge: `SOLITE_UPDATE_KEY_PREVIOUS` is the old private key,
   `SOLITE_UPDATE_KEY` the new one (the `gh secret set` commands above). A normal tag in between
   fails safely: the probe finds the new private key against the old committed public key.
3. A release pull request: the new public key in `release/update-key.pub`, a file
   `release/update-key.bridge` with the release's version and the old public key, and a notes
   section that says "bridging release" (asked, not checked):

   ```
   # A bridging release (docs/release.md): the image carries release/update-key.pub,
   # the file is signed with the private key of the public key below.
   version 0.3.0
   previous 0123...cdef
   ```

   `previous` is 64 hex characters; `version` and `previous` appear once each; the file is for one
   version only.
4. Tag as usual. With the file present, the `sign` job needs both secrets (an empty
   `SOLITE_UPDATE_KEY_PREVIOUS` is an error and no release) and runs `scripts/release.sh ...
   --key-env SOLITE_UPDATE_KEY_PREVIOUS --next-key-env SOLITE_UPDATE_KEY`. The script refuses, before
   the build: a bridge for another version, a `previous` that is not 64 hex characters or is the
   current public key, a signing key that is not `previous`'s, a missing next key (boxes must not
   move to a key nobody holds), a next key that is not `release/update-key.pub`'s. After signing it
   checks that the old key accepts the `.sup` and the new key refuses it, and prints
   `release: key bridge: signed with <old8>, the image carries <new8>`. By hand, the same:
   `sh scripts/release.sh <x.y.z> --key-file <old key> --next-key-file <new key>`.
5. In the next release's pull request, remove `release/update-key.bridge` (the script refuses to
   reuse it for another version), then delete `SOLITE_UPDATE_KEY_PREVIOUS`. Keep the old key
   offline until every box you care about is past the bridge.

**What a box does across a bridge.** On the old image it accepts the bridge (the old key) and boots
it on probation; once confirmed it trusts the new key only, and a file signed with the old key is
refused (`Invalid signature`). A bridge that fails its probation rolls back to the old image, which
still trusts the old key: such a box takes the bridge's `.sup` again (upload, or the pull while the
bridge is the latest release), never a later release signed by the new key. A box that skips the
bridge (below its version, offline) is refused every later release for its signature: it needs the
bridge's `.sup` uploaded by hand (from the bridge's GitHub release page), or a USB flash. The
manifest names the latest release only and has no field for a bridge; the release that follows a
bridge can be made with `--min-version <the bridge's version>`, so that a box below it is told to
take the bridge first rather than failing on the signature.

## A leaked key

- **What someone holding the old private key can do**: sign an update file that every box still
  built with its public key accepts, with any version number. The no-downgrade rule does not stop
  them: they pick a version above every real one (up to 65535.65535.65535), after which such a box
  refuses every genuine release (not newer) until a USB flash. The probation and the rollback stop
  only an image that fails to start or to confirm within 300 s; a malicious image that runs and
  confirms stays, and it can carry the attacker's own key.
- **What they still need**: to get the file to the box. The upload needs the box's account (the
  local network and the password); the pull needs the manifest the box reads to name it: the GitHub
  release (write access to the repository, or the release workflow), the box's `update.manifestUrl`
  setting (the account again), or a forged TLS certificate for GitHub. The key alone does not reach
  a box.
- **What the maintainer does**: rotate at once with a bridging release (above), signed with the
  leaked key (the only key the boxes accept) and carrying a new key; tell the users to update now;
  set the next release's `minVersion` to the bridge. A box that installed the bridge no longer
  accepts the leaked key.
- **What is not protected**: a box that never updates (the automatic check only reports and is off
  by default: a box nobody updates trusts the leaked key for ever); a box the attacker reaches first
  (a high version installed before the bridge wins, and only a USB flash recovers it); a box that
  rolled back from the bridge; and the manifest itself, which is not signed (its source is trusted
  through TLS and the GitHub account, and the `.sup` it names is checked against the box's key).
- **A lost key**: no bridge can be signed; every box needs a USB flash with an image of the new key.

## What `SHA256SUMS` proves

That the files you downloaded are those of the release (`shasum -a 256 -c --ignore-missing
SHA256SUMS`), not that
the release is genuine: `SHA256SUMS` is not signed. The `.sup` is, and a box checks it. The
full-flash image is as trustworthy as the GitHub release it came from. Signing `SHA256SUMS` is in
the roadmap's inbox.

## First flash from a release

For a Dongle Max never flashed with Solite (decision D6: the box's original firmware is replaced).

**The browser installer** (Chrome or Edge, a USB cable, no terminal): https://sowel.org/en/solite/install/
(French: https://sowel.org/fr/solite/installer/). It identifies the dongle, saves a complete 16 MB
copy first, installs the release, repairs a Solite box keeping its home when the partition table
matches, and puts a copy back. The release it writes is the one pinned in sowel-site's
`solite-release.json`, which each release bumps (the release skill, phase 4). The first steps with
the box are in the user guide: https://sowel.org/en/solite/guide/.

**The terminal way**, an alternative for developers. The user types these. Download two assets of the release into one folder:
`solite-<version>-flash.bin` and `SHA256SUMS` (the `.sup` is for a box already running Solite).

1. `shasum -a 256 -c --ignore-missing SHA256SUMS` (on Linux `sha256sum -c --ignore-missing
   SHA256SUMS`): the line of the image says OK; the lines of files you did not download are
   skipped.
2. `sh scripts/box.sh identify`: it stops on a box it cannot flash (secure boot, flash encryption,
   a chip revision below 3, a flash that is not 16 MB).
3. Optional, `sh scripts/box.sh backup --out <folder>`: the way back to the original firmware
   (D35).
4. Erase the whole flash (`storage` too, which the image does not cover), then write the image at
   `0x0`:

   ```
   esptool.py --chip esp32 erase_flash
   esptool.py --chip esp32 write_flash 0x0 solite-<version>-flash.bin
   ```

   With esptool v5 (`pip install esptool`) the tool is `esptool` and the commands `erase-flash`
   and `write-flash`.
   The erase matters: the firmware formats its data partition only when it is blank (every byte
   `0xFF`), so a box whose `storage` still holds other bytes (the original firmware's) is kept
   unformatted, logs `storage: cannot mount /data ... kept, not formatted` and starts nothing else.
   The erase above is the way out.
5. The box starts. Give it its Wi-Fi network from a phone (join the hotspot `Solite-<6 hex>` within 10 minutes of plugging it in), or with `sh scripts/box.sh wifi` (see `docs/hardware.md`);
   the interface then asks for a password at the first start.

A box that already runs Solite is **never** flashed this way: it would lose its home and its
network. It takes the `.sup`: Administration, Version (the version badge or the Updates card) (or `POST /api/v1/system/update`). The one exception is the move to the 5 MB slots, which keeps the home through a backup: see "Moving a box to the 5 MB slots" below.

## Moving a box to the 5 MB slots

The partition table of spec 107 (D136) has application slots of 5 MB and a data partition of 5.9
MB. A box updated over the air keeps the table it was flashed with, 4 MB slots included, and keeps
working; an image that passes 4 MB does not reach its slot, with no harm and no update. A box on
firmware from before spec 107 rejects the manifest of such a release as `Invalid manifest:
image.size`, at every check; a box on firmware from spec 107 on refuses with 413 `Image too large
for the update slot`, before any write. The release notes of a release whose image passes 4 MB
say so (`release.sh` also warns when `app.bin` is over 4,194,304 bytes); the box then moves to the
new table over USB, once. `box.sh flash --keep-storage` refuses on a box whose table differs from
the image's, so no flash puts the home at the wrong place; the box session's step B2 (which
flashes with `--keep-storage`) stops on such a box with `box: --keep-storage needs the box's
partition table; this image changes it: move the box with docs/release.md, "Moving a box to the 5
MB slots"`, so a box is moved before a session.

1. Update the box over the air to a release that holds spec 108 (the complete backup) before
   anything else. A backup exported by an older release has no installed recipes, energy counters,
   accounts or link setting: after the erase they are lost for good, and the restore with
   `?accounts=true` answers 400 `Backup holds no account to restore`.
2. Export the backup: the Backup page, or `GET /api/v1/backup` with the password in
   `X-Backup-Password`. Keep the file outside the repository.
3. Optional, the complete way back: `sh scripts/box.sh backup --out <folder>` (a full 16 MB copy of
   the flash, run by the user in a terminal).
4. Flash over USB, **without** `--keep-storage` (the table changes, the storage is erased and
   formatted blank at the first start, D114). The browser installer can do this part (its copy, then
   "Reinstall, erasing the home"; "Repair, keeping the home" is refused when the tables differ).
   In a terminal, with a build: `sh scripts/box.sh flash --image
   radio`. From a release, with no build: `esptool.py --chip esp32 erase_flash`, then
   `esptool.py --chip esp32 write_flash 0x0 solite-<version>-flash.bin` (steps 1 to 4 of "First
   flash from a release").
5. Put the Wi-Fi back: `sh scripts/box.sh wifi --from-file <file>`, or, with the release path, the
   setup hotspot `Solite-<6 hex>` from a phone.
6. Unplug the box and plug it back. The boot opens its pairing window for 180 seconds; wait for
   it to end. Steps 6 to 8 happen in the same 10 minutes of presence after the power-on: create
   the first account (the same username as before).
7. Restore the backup with `POST /api/v1/backup?wifi=true&accounts=true`, after the 180 s pairing
   window (during it the restore answers 409 `Pairing in progress`) and within the same 10
   minutes (past them, the restore answers 403 `confirmRequired`: unplug and plug back, wait 180
   s again). The home, the Zigbee network with its keys, the installed recipes, the energy
   counters, the accounts and the link setting come back (D137).
8. Attach Sowel again, from Sowel: the link (`sowel.json`) is not in the backup. The recipes'
   state and logs are not in the backup either: they start empty.

A box already on the 5 MB table takes `--keep-storage` as before (same table).

**A release's `flash.bin` written without the erase over an old-table box that holds a home.** The
file carries the new table: the box then finds its storage at the wrong place and starts with a
blank or unreadable partition (the home is still on the flash, at the old offsets, for now). Do
not set the box up and do not update it in that state: the format at its first start and an
update write over the old home. The way out may work: write back the previous release's
`flash.bin` at `0x0`, without erasing; the home may come back. The sure way back is the full copy
of step 3 (`box.sh restore <file>`). Then move the box with the steps above.

**Recovery override.** `sh scripts/box.sh flash --image radio --keep-storage --table-change-ok`
skips the table check. It is for a box whose table cannot be read over USB or whose storage is
known to sit where this image's table puts it; typed by the user, never added by a script.
