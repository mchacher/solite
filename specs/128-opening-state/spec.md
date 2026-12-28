# Spec 128: the box says `opening_state`

## Context

Sowel's spec 271 has one category, `opening_state`, for the state of a gate, a pool cover, a door and a
window. Spec 127 taught the interface to read it. The box still sends `gate_state` and `cover_state` on
the virtual bindings of a gate and of a pool cover.

## Requirement

The two virtual bindings have the category `opening_state`. Nothing else of them changes: id, key, alias,
type, values.

## Compatibility

- To merge one release after spec 127, never in the same one. A page left open in a browser during the
  update is the interface of the release before: without spec 127 it would show a gate as unknown.
- A box that goes back to the release of spec 127 sends `gate_state` again; the interface reads both.
- Nothing is stored: the bindings are built at each read.
- No Sowel sees them: its mirror skips a binding without a device and derives its own.
- A client of the box's API that looks for `gate_state` finds the state by the alias `state`.

## Out of scope

The on/off names, `on_off_state` and `toggle_power`: second part of issue #237, spec 126.

## Living spec delta

### docs/living-spec/README.md

- Changed: the category of the two virtual bindings.

### No longer true

- `docs/sowel-subset.md`: the rows of `gate_state` and `cover_state`, among the categories and the former names.

## Acceptance criteria

- [x] The API gives `opening_state` for both, and the same id, key, alias and values as before.
- [x] The interface shows a gate the same under both names.
