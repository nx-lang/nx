## Context

The viewer draws an inspector's element value in `writtenField` / `writeNested`
(`packages/viewer/src/source.ts`): a label column and a value cell holding a chevron, the icon, the
kind and `headValue`, and, open, a nested inspector whose fields start under the kind (the layout
pass in `index.ts` aligns them). The short-value line reading already drops the part of the kind the
property's type names (`impliedKind`). Which inspector values are open lives in the private
`#valuesOpen` (`packages/viewer/src/index.ts`), outside `folded`, which is exhaustive once set: the
first fold snapshots the defaults, `expandAll` sets it empty.

`polish-visual-values` (nx #106) is specified but not implemented. It adds case words (`labels.ts`),
summaries, deep element values read as folded groups, and selection that opens inspector values
without entering `folded`. This change modifies several of its requirements, so it is implemented
and archived after it.

## Goals / Non-Goals

Goals: one header line per element value, kinds in words or by label, visualizer-chosen starting
folds, inspector element values in host-kept fold state. Non-goals: in proposal.md.

## Decisions

**When a kind reads.** Computed from the tree: take the property's declared `type`, strip `?`;
follow an alias to what it names; compare by the last name segment (so an import alias matches).
If it is the element's own declaration, no kind reads. If it is a union and the element is one of
its cases (`Paint.color` in a `Paint` property), the case reads, in words. Otherwise (an abstract
base, any other type, an undeclared property, a type the declaration table does not hold) the kind
reads. A kind that reads where nothing else names the value is the only thing the reader needs, so
the fallback errs toward showing it. Composition rows always read their kind: a row is not a
property's value, so no type implies it.

**Words by the case rule.** Kinds read by `polish-visual-values`' rule for case words (the
property-label split and acronyms, keeping a name as written when it holds two capitals in a row or
is three characters or fewer). That keeps `NPSQuestion` and `QRCode` as written instead of `Nps
question`. A plain kind cannot collide (one name, one declaration); a case-qualified kind keeps polish's
sibling-collision exception, as its case does. Everywhere outside
code reads kinds this way, rows and group headers included, so the reading has one voice; the group
reading's property names stay as written, which is the reading's existing contract for group rows,
and the kind's hover card always gives the written name.

**Labels never inherit; `open` does.** `label="Appearance"` on a base would mislabel every derived
kind, so `label` applies only from visualizer declarations of the kind itself (still merged across
its module, other modules and host modules). `open` is a reading preference a family shares, like
`icon`, and a property visualizer's `open` inherits with the property visualizer. An empty `label`
names nothing. Cases and element functions take neither: a visualizer cannot target a union, and
`FunctionVisualizer` has no kind to name.

**One fold model: inspector values join `folded` as ordinary units.** Considered: (a) deltas (`folded`
lists start-open-now-shut, a new `opened` lists start-shut-now-open); (b) inspector openness in
`detailsState`; (c) inspector values as ordinary units of the exhaustive `folded`. Chosen (c). Deltas
mix two meanings in one property and make `expandAll`, `folded=[]` and hosts that pass `folded` alone
ambiguous. `detailsState` holds inspectors, not values, and a deep element value is both a group in
the group reading and a field in its parent's inspector: one key should fold it in both, and fold
units already follow moved items, prune dropped keys and report through `nx-fold`. Under (c) nothing
new is added to the API; a `folded` saved before this release lacks inspector values and opens them
once, which is acceptable with no compatibility promise yet.

**Which inspector values are units.** Defined from the tree, not from what is drawn, so closed
inspectors' values enter the defaults snapshot and `collapseAll` (today `collapseAll` gathers keys
from drawn fold controls; it gathers these from the tree): every property's element value an inspector reads as a field (its tag
holding properties alone, no comment among them) that does not read on its line (too long, deep or
`inline=false`). A value an inspector cannot read as a field reads as written and is no unit. A short value
read on its line stays as today: its chevron opens it for as long as the inspector is open, privately,
so `expandAll` does not turn every short value into a nested group, and `open` does not affect it.

**Defaults and precedence.** Until `folded` is set, by the host or by the reader's first fold, which
snapshots the defaults, each unit reads by its default: property `open`, else kind `open`, else the
viewer's rule (runs, their declarations, long comments, deep groups and inspector values start
folded; everything else open). Once set, `folded` is exact, as today: a visualizer's `open` does not
reach a unit an edit adds later, which reads open, as a group added later does today. Hosts that keep
`folded` keep what the reader chose; a host that never sets it sees the visualizer's starting folds on
every tree.

**Selection opens by changing `folded`.** A selection the host sets inside shut inspector values
unfolds them as it unfolds groups: they leave `folded` and `nx-fold` fires with the selection. This
replaces polish's rule that such values do not enter `folded`.

**The header line.** Label in the shared label column (the 40% rule unchanged), the chevron hanging
left of the label as fold controls do, then in the value cell the element's icon, the kind chip when
a kind reads, and, folded, what names it or its summary; the menu after. The value cell is the
element value's node: a click anywhere in it selects the element value, and its key is drawn there
once even when the cell holds nothing visible (no icon function, no chip, open). The kind's hover
card is on the icon and the chip; when neither shows, the label's hover card adds the kind's written
name after the property's. Nested fields start under the label, a step in, replacing the old
alignment under the kind.

## Migration Plan

Implement and archive after `polish-visual-values`: several modified viewer requirements are added by
it, so this delta applies only once it is archived. Then an NX release, and a ReachMe change that
raises NX and sets labels and `open` in its chat-link visualizer module.

## Risks / Trade-offs

- A derived kind's words can be long (`Focused standalone chat appearance`) until a host sets
  `label`; still words rather than a type name.
- Every multi-word kind on a row changes (`LinearGradient` reads `Linear gradient`), with its
  `aria-label`; tests and browser scripts that find rows by kind text change with it.
- A `folded` saved by an earlier release opens inspector values once.
- A unit added by an edit after `folded` is set reads open even when its visualizer says `false`,
  as groups do today.
