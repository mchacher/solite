---
name: solite-issue
description: |
  Logs and handles GitHub issues for Solite: write a new issue from what the user saw, or take an
  existing one, qualify it, rewrite it, route it to /solite-fix or /solite-feature, and close it
  once its pull request is merged. Use when the user types /solite-issue, or says "ajoute une
  issue", "log une issue", "crée une issue", "traite l'issue 42", "regarde les issues ouvertes".
argument-hint: "[issue number, or what to log in one sentence]"
---

# Solite Issue Workflow

Issue: $ARGUMENTS

An issue is the written record of a problem or a wish; the work itself goes through
`/solite-fix` or `/solite-feature`, never around them. Follow the mode that fits, phases IN ORDER;
gates marked **STOP** wait for the user's explicit yes, whatever the permission mode. Talk in the
user's language, plainly; everything written on GitHub (title, body, comments) is in English.
Rules: `CLAUDE.md`.

**Mode A (log)**: the user describes something to record ("ajoute une issue", a screenshot).
**Mode B (handle)**: the user names an issue number, or asks to go through the open ones.

---

## Which repository

| What the issue is about | Where it goes |
| --- | --- |
| The box, its firmware, its interface, its API, the host program, the scripts | `mchacher/solite` |
| Sowel's side: its pages, its mirror of the box, its texts (spec 230 and later) | `mchacher/sowel` (`CLAUDE.md`, "Sowel contract": a Sowel need is a Sowel issue, never a change made from here) |
| Both sides | One issue per repository, each naming the other (`mchacher/<repo>#<n>`) |

Decide from where the faulty screen or code lives, not from where it was seen: a text in Sowel's
annex page is Sowel's, even when seen during a box test. Say which repository in one line before
creating.

---

## Mode A: Log a New Issue

### A.1 Locate

Find the code behind what the user describes, in a few searches: the component, route or module,
with `file:line`. For Sowel, read its branch or `origin/main` as the memory note on the Sowel
reference says (`git show origin/main:<path>`), not a checkout that may lag. Check duplicates:
`gh issue list -R mchacher/<repo> --state all --search "<keywords>"`; a duplicate gets a comment on
the existing issue instead.

### A.2 Write

- **Title**: conventional and specific, `<type>(<scope>): <what is wrong or wanted>`, scopes from
  `.claude/skills/solite-feature/reference.md` (Solite) or the plain subject (Sowel's issues use
  `<Feature>: <what>`). Example: `ui(settings): the Sowel link card looks unfinished`.
- **Body**, short: what was seen and where (screen, date, in which test); why, when the code
  reading shows it (the spec or rule behind it, `file:line`); what to do, as a proposal, with the
  user's decision quoted when they gave one ("The maintainer's decision (date): ..."); links to the
  related issues.
- **No personal data** (`CLAUDE.md`): no IP address, network name, home address, device names from
  a real home, password or token. A box's mDNS name or a screenshot's text from a test box is fine.
- No AI attribution line.

### A.3 Create

When the user asked for the issue in so many words ("ajoute une issue", "crée l'issue"), that is
their yes: create it. When the idea came from you ("tu veux que je crée l'issue ?"), wait for the
yes first.

```bash
gh issue create -R mchacher/<repo> --title "..." --body "$(cat <<'EOF'
...
EOF
)"
```

Answer with the link and the gist in two or three plain lines, in the user's language.

### A.4 The roadmap

`docs/roadmap.html` stays the only roadmap (`CLAUDE.md`): an issue on `mchacher/solite` that is a
new need also gets one line in the roadmap's inbox, naming the issue, so the next
`/solite-roadmap` review places it. Offer it in one line; the line is written on `main` and pushed
only on the user's yes (D101). A Sowel issue gets no line, unless Solite waits on it.

> **GATE A**: all true:
>
> - [ ] Right repository, said to the user
> - [ ] Code located; no duplicate, or a comment on the existing issue instead
> - [ ] Body in English, no personal data, no AI line
> - [ ] Created on the user's request or yes; link given
> - [ ] Roadmap inbox line offered for a Solite need

---

## Mode B: Handle an Existing Issue

### B.1 Qualify

```bash
gh issue view <n> -R mchacher/solite --comments
gh issue list -R mchacher/solite --state open --limit 30     # no number given: pick with the user
```

Read `CLAUDE.md`, the part of `docs/living-spec/` that describes the behaviour, and
`docs/specs-index.md` for the spec that shipped it. Classify the issue and present, in the user's
language:

```
Issue #<n>
Type: bug | feature | docs | question | duplicate of #<m> | invalid
Domaine: <core | host | firmware | ui | tools | docs | ci>
Impact: <for a bug, who it hurts and how often; for a wish, what it brings toward the true north>
Cause ou piste: <what the code reading showed, or "à déboguer">
Manque: <what to ask the reporter, if anything>
Voie: /solite-fix | /solite-feature | fermer (doublon, invalide, réponse)
```

A wish that leads away from the true north (`CLAUDE.md`): say so here.

> **GATE B1 (STOP)**: the user agrees with the qualification and the route. If the reporter must
> answer first, comment on the issue (`gh issue comment`) and stop until they do.

### B.2 Rewrite

A clear issue is the start of the fix's or the spec's context. Rewrite the title and body as in
A.2, with: context, steps to reproduce, expected, got, code pointers, acceptance criteria. An issue
written by someone else keeps their words at the bottom in
`<details><summary>Original report</summary>...</details>`. Labels with `gh issue edit --add-label`
(`bug`, `enhancement`, `documentation`).

> **GATE B2 (STOP)**: the new body shown to the user before `gh issue edit` runs, and approved.

### B.3 Do the work through its skill

- **Bug**: run `/solite-fix` with the issue as the problem; the branch is `fix/issue-<n>-<slug>`.
- **Feature or change of behaviour**: run `/solite-feature`; the spec's context links the issue.
- **Duplicate, invalid, answered**: close with a short polite comment
  (`gh issue close <n> --comment "..."`); the workflow ends here.

Those skills hold the test plan, the checks, the `code-reviewer` review, the demo and the merge
gate; nothing is skipped because the work came from an issue. Two additions:

- The commit and the pull request title end with `(#<n>)`; the pull request body has the line
  `Closes #<n>`, so the merge closes the issue.
- A Sowel issue is handled in Sowel's repository with its own `sowel-issue` skill, not from here.

### B.4 Close the loop

After the merge (the skill's own STOP gate, the user's explicit yes):

1. Check the issue closed (`gh issue view <n>`); otherwise close it with a comment.
2. Comment in one or two sentences what changed and in which pull request; if a release is
   coming, say the fix ships with it.
3. If the issue had a roadmap inbox line, remove it in the roadmap review that follows.

> **GATE B (STOP)**:
>
> - [ ] Qualification and route agreed (B1); rewrite approved (B2)
> - [ ] Work done through `/solite-fix` or `/solite-feature`, `Closes #<n>` in the pull request
> - [ ] Merged on the user's yes; issue closed with a closing comment

---

## Gate Summary

| Gate | Condition | If skipped |
| --- | --- | --- |
| A | Right repository, located, no personal data | An issue in the wrong place, a duplicate, data leaked |
| B1 | Qualification agreed | The wrong problem worked on |
| B2 | Rewrite approved | A reporter's words lost, a vague issue |
| B | Work through its skill, merge approved | Tests, review or spec skipped; an unapproved merge |
