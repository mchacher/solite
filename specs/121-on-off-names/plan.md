# Plan: Spec 121

## Steps

- [x] 1. Living spec updated
- [x] 2. Core: the translation at the read
- [x] 3. Host, firmware, API, interface: not applicable
- [x] 4. Docs, D153

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| on_off_names | a lamp and a pump on relays, the file with Sowel's names | same answers, one light counted |
| on_off_names | the file read, then written | the box's names |
| on_off_names | other categories | kept |
