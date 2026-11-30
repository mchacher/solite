# Security policy

Solite runs on a Zigbee coordinator in people's homes and is updated from signed releases. A flaw
in it can reach those homes: thank you for reporting one privately.

## Supported version

Only the latest release is supported. A fix ships as a new release, signed like every release
(Ed25519, decisions D52 to D54 in `docs/decisions.md`): a box takes it from its interface
(Administration, Version), or by USB with the full-flash image of the release.

## What is in scope

- The firmware of the box (`firmware/`, `crates/core`), the host program (`crates/host`) and the
  web interface (`ui/`).
- The update and recipe signatures, the backup archive, the API and its authentication.
- The release workflow (`.github/workflows/release.yml`, `scripts/release.sh`).

Not in scope: the Sonoff Dongle Max's original firmware (report to Sonoff), and Sowel itself
(report to Sowel's own repository).

## How to report

Use GitHub's private vulnerability reporting: the repository's **Security** tab, **Report a
vulnerability**. Please do not open a public issue, pull request or discussion for a flaw.

A useful report says:

- the version (Administration, Version, or `GET /api/v1/system/version`) and where it runs (the box, the
  host program);
- what an attacker needs (on the home network, a device paired, a file the user installs...);
- the steps to reproduce, and what happens;
- what you think the impact is.

## What happens next

Solite is maintained by one person. As an indication:

- an answer within 7 days;
- a fix, or a plan with a date, within 30 days;
- a release note that names the flaw once the fix is out, and credits you if you wish.

## How the project guards itself

Every pull request, push and night audits the dependencies (RustSec advisories, licences,
sources; npm's known flaws), Dependabot proposes updates weekly, every GitHub action is pinned by
its commit hash, and releases are signed with a key kept outside the repository. The details are
in `docs/living-spec/README.md`, "Audits its dependencies and takes flaw reports".
