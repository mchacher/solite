# inputs

The documents Solite started from, and the notes the author wrote later on the code as it stood.
Kept in git: they are the project's origin. A document with confidential or real personal data
does not go here, or is listed in `.gitignore`.

| Document | What it brought |
| -------- | --------------- |
| [note-de-cadrage-mini-sowel.md](note-de-cadrage-mini-sowel.md) | The framing note (in French, 2026-11-20): the objective, the scope kept from Sowel, the architecture (ESP32 in Rust, EFR32MG24 radio over EZSP), the key functions (recipe proposals, WebAssembly recipes, Zigbee2MQTT definitions, link with Sowel), the interface budget, signed updates with rollback, the hardware (Sonoff Dongle Max), development on the Mac, the risks and the steps. Source of the true north, of decisions D1 to D6 and of the roadmap inbox |
| [note-durcissement-ci.md](note-durcissement-ci.md) | CI hardening (in French, 2026-11-29): dependency audit, Dependabot, actions pinned by hash, `SECURITY.md`, fuzzing, SBOM, a security checklist for the code review, a nightly macOS job. Source of milestone K's first increment and of later lines of the roadmap |
| [note-shim-natif.md](note-shim-natif.md) | The recipes' shim in native code (in French, 2026-11-29): its memory per context (35 KB measured), what moves to Rust and what stays in JavaScript, the precautions. Source of an increment of milestone K |
| [note-trois-points-solite.md](note-trois-points-solite.md) | Three points read in the code (in French, 2026-11-30): `devices.json` rewritten whole at each save, a watchdog that sees only the engine thread, documentation hard to follow over time. Source of increments of milestone K and of a later line of the roadmap |
| [note-architecture-taches-messages.md](note-architecture-taches-messages.md) | Tasks and messages (in French, 2026-11-30): from one shared home lock to tasks that own their data, bounded queues and explicit priorities; the internal RAM budget, the migration steps, the risks. Source of an increment of milestone K and of a decision to write |
| [note-sauvegardes.md](note-sauvegardes.md) | Saves: when and how (in French, 2026-12-01): what a save rewrites on the FAT, the risk of a power cut during the directory sector's rewrite, flash wear, the cadences by kind of data, A/B slots. Source of specs 085 onward and of decision D113 |

Also used at setup, outside this folder: the Sowel repository (`github.com/mchacher/sowel`): its
model and API (`src/shared/types.ts`, `docs/technical/`) for the Sowel contract (decision D3), and
its design system (`design-system/`, `ui/`) for `docs/design-system.md` (decision D4).
