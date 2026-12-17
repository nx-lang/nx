## Context

The viewer draws an inspector's element value in `writtenField` / `writeNested`
(`packages/viewer/src/source.ts`): a field with a chevron, the kind and `headValue`, and, open,
a nested inspector whose fields start under the kind. The short-value line reading already shows
only the part of the kind the property's type leaves open. Which inspector values are open lives in
the private `#valuesOpen` (`packages/viewer/src/index.ts`), outside `folded`. `polish-visual-values`
adds case words (`labels.ts`), summaries, and deep element values in groups that start folded.

## Goals / Non-Goals

Goals: one line per nested value, kinds in words, visualizer-chosen starting folds, inspector values
in host-kept fold state. Non-goals: in proposal.md.

## Decisions

**Kind shown only when the type leaves it open.** The tree gives the property's declared `type` and
the element's declaration. When the declaration is the type itself (or the type is an alias of it),
the kind carries no information and is dropped; for a base, an abstract record or a union the kind
is what the reader needs. This is the line reading's rule, so the two readings agree.

**Labels never inherit; `open` does.** `label="Appearance"` on a base would mislabel every derived
kind; `open` is a reading preference that a family of kinds shares, like `icon`.

**Words by the property-label rule.** One rule for property labels, cases and kinds, so a reader sees
one voice. `polish-visual-values`' acronym list applies (`AI`, `URL`).

**`opened` beside `folded`.** `folded` keeps meaning "what is folded"; for values that start folded
the host needs the opposite list, so a second array is simpler than an inverted meaning per key.
`undefined` means none, so a host that never sets it sees today's behavior plus the visualizer's
starting folds.

**Precedence.** Host and reader state over property `open` over kind `open` over the viewer's rule.
A property knows its context (an agent in an assistant) better than the kind does.

## Migration Plan

Archive after `polish-visual-values`: two of this change's modified viewer requirements are added by
it ("An element value on its line reads the kind its type leaves open", "The host and the reader
share the folds"), so this delta applies only once that one is archived. Then an NX release, and a
ReachMe change that raises NX and sets labels and `open` in its chat-link visualizer module.

## Risks / Trade-offs

- A derived kind's words can be long (`Focused standalone chat appearance`) until a host sets
  `label`; still words rather than a type name.
- Hosts that persisted `folded` from before see inspector values keyed in it for the first time;
  keys are node keys as before, so old lists stay valid.

## Open Questions

- Should a group's header (a row's kind in a list, such as a `MessageAction` starter) also read the
  label? Proposed yes, by "A kind reads by its label or in words"; say if rows should keep type names.
