# Review: add-lean-live-tree

Reviewed 2026-12-12 at `da0ccef`, as a proposal: no implementation exists, so the findings are about
claims that do not hold against the engines as checked out, semantics the deltas leave open or
break, contradictions with unmodified requirements, and testability.
`openspec validate add-lean-live-tree --strict` (CLI 1.2.0) reports the change valid.

## Scope

**Reviewed artifacts:** `proposal.md`, `design.md`, `tasks.md`, and the deltas for `reactive-runtime`
and `ir-templates`.

**Reviewed code and specs:** `crates/nx-ir-runtime/src/session/` (`live.rs`, `place.rs`, `flush.rs`,
`engine.rs`, `identity.rs`), `crates/nx-ir/src/templates.rs`, `crates/nx-codegen/src/ir_templates.rs`,
`runtime/typescript/src/session/` (`flush.ts`, `static-reads.ts`, `derive.ts`, `journal.ts`,
`live.ts`), `runtime/typescript/src/templates.ts`, `packages/web/bench/jfb/spike/README.md`, and the
main specs `reactive-runtime`, `ir-templates`, `nx-ir-format` and `typescript-ir-runtime`.

**Checked and found right:**

- Every `MODIFIED` requirement's header matches the main spec, and its text is the main text whole
  with only the intended edits (each compared by word diff). No `ADDED` name repeats a main one.
- `extra` is `0` on value and items holes today: the compiler writes `0` (`ir_templates.rs:770`,
  `819`) and both readers refuse anything else (`templates.rs:1100`, `templates.ts:1236`).
- A leaf whose node is a construction is already no hole run unless it is a component's or the
  root's body (`place.rs:567-574`), which agrees with the spike's 4,001 hole runs for the inline
  row. `component` is charged in `start` (`place.rs:2352`), once per instance.
- A handler captures the slots it reads by value when its computation runs ("A handler is made by a
  computation that reads exactly what the handler captures"), so an alias of a state field does
  not change what a handler of an expanded component reads between two flushes.
- For a single-valued value hole (the jfb `class`), an if block's change and a leaf's change both
  end in one whole `SET` (`flush.rs:1300-1311`), so that case of "batches unchanged" holds.
- `2026-12-11-2.json` is a run on the owner's Mac, and `bench-jfb.mjs` has `--gate` and `--apps`.

## Findings

### RF1 A scalar value entry changes batches, a diagnostic and live-item counts wherever its `if` or `for` is a block today in a list
- **Severity:** High
- **Confidence:** High
- **Location:** `specs/ir-templates/spec.md` (scalar mark: "sequences or optional values of these");
  `specs/reactive-runtime/spec.md`, "A hole is an entry…" ("an `if`, `ifIs` or `for` inside it
  included, and SHALL write one op") and "Expansion and entries change no batch…"; design D4, D6.
- **Problem:** The mark covers items holes and sequence types, where today's blocks write other ops
  than a leaf does. An if block that changes branch writes one `LIST_SPLICE`
  (`flush.rs:533-553`, `Change::Splice`); a leaf writes a `LIST_SET` for each replaced position
  (`flush.rs` `reconcile`, `Change::Set`; main spec "a leaf by one `LIST_SET` … an if block by its
  one splice; a for block by its rule"). So `<td>{if done { "yes" } else { "no" }}</td>` is a
  splice today and would be a `LIST_SET` (or "one op") as a value entry. A keyed `for` of strings
  writes `LIST_MOVE` and placed splices today and cannot as an entry that keeps no rows; the same
  holds for a value hole of two or more items. A for block also refuses a repeated key with
  `nx-ir-duplicate-key` (`place.rs:416-441`); ordinary evaluation does not, so a diagnostic
  changes. `maxLiveItems` counts a row and a leaf item per iteration; the Guards delta counts "one
  for each item its value holds", half of today's, while saying "the counts … are as they were".
- **Recommendation:** Narrow the scalar mark to a single-valued value hole whose static type is one
  scalar (no sequence), where every change is a whole `SET`; or keep the wider mark and specify,
  per shape, the ops, the key check and the item count the entry must reproduce. Add a corpus
  script for a scalar `if` and a keyed scalar `for` in element content, checked byte-identical.

### RF2 An expanded placement has nowhere to keep what a component's fragment carries, and "the placing instance" does not exist in the gate's own case
- **Severity:** High
- **Confidence:** High
- **Location:** `specs/reactive-runtime/spec.md`, "A stateless component is expanded where it is
  placed" ("no component instance, no scope, no prop cell", "a tracked computation on the placing
  instance"), "The live tree…" ("holds no slot", scenario "A keyed row is two slots"); design D1-D3.
- **Problem:** Today the component slot holds everything the fragment brought: its creating scope,
  its captures as cells (`CellRef::Capture(Id, _)`, `live.rs:44-47`, `Made.captures`), its stamps
  and around, the prop computations (`Component.plain`), the emit table and `carried`
  (`live.rs:160-181`). Prop computations are on the component, not on a placing template instance
  (`place.rs:1849-1921`). In `for row in rows { <RowView … /> }` the construction is the root of its
  own template and is placed by the row body's leaf: there is no placing instance. The same is true
  of a fragment a function returns (`let f(row) = <RowView row={row} />`, whose captures a leaf
  rerun writes: `flush.rs:838-847`), of content items and of a descriptor in data. With the body
  also held directly, the placement has no slot at all, yet it must be an owner compared by
  identity (provide scopes "whose scope has the handler's owner"), a reload step with an ordinal, a
  level of `maxComponentDepth` (`place.rs:1813`, counted by walking slots) and the holder of the
  `selected` entry the scenario counts. "No scope" contradicts "A fragment's scope SHALL hold the
  slots it captured".
- **Recommendation:** Say where an expanded placement's record lives (for example on its body's
  block or on the template instance its body holds) and what it keeps: creating scope, capture and
  stamp cells, around, prop and handler entries, component identity. Restate the slot count of the
  `RowView` scenario from that, and define "placing instance" for a root tnode, a leaf item and a
  descriptor.

### RF3 Marking exact entries "through a dirty set kept per holder" is not defined for reads that cross holders, which is the jfb selection
- **Severity:** High
- **Confidence:** High
- **Location:** design D5; `specs/reactive-runtime/spec.md`, "A hole is an entry…", second paragraph.
- **Problem:** D5: "a cell keeps no list of exact readers; a write sets a bit in its holder's dirty
  set for each entry that the derivation says reads the cell (one table per template)". In the rows
  app `selected` is a cell of the page and its readers are entries under 1,000 other holders (the
  rows). A per-template table gives hole indexes, not which rows or instances exist, so with no
  reader list the write must walk every row or keep a list after all. The same holds inside one
  holder for instances under if blocks and for fragments placed from another scope. The spec does
  not say whose dirty set (the cell's holder or the entry's) takes the bit.
- **Recommendation:** Design the cross-holder case before the spec promises "no list": for example
  exact marking only for cells of the entry's own holder (item, index, captures), with reader lists
  (or holder lists) for cells above it. State the expected saving for `selected` accordingly.

### RF4 "Exact entry" is undefined in the spec, the `class` entry is not exact by part C1's rule, and the requirement cannot be observed
- **Severity:** Medium
- **Confidence:** High
- **Location:** `specs/reactive-runtime/spec.md`, "A hole is an entry…" ("An entry whose reads are
  all static", scenario "A row's holes are entries"); design D5; tasks 2.4, 3.2.
- **Problem:** C1's exact reads exclude "every conditional, loop, call" (`static-reads.ts:62-68`),
  and an exact read can still answer `INEXACT` at run time and fall back to a recorded run. A value
  entry holding the `if` of `class` is therefore not exact today; `typescript-ir-runtime`
  ("TypeScript session optimizations change no output") requires that "a hole whose reads depend
  on a condition … SHALL keep its run-time record", with a scenario that such a hole does not run
  when the unread cell changes, and says "MAY be marked through its instance's dirty bitmask", not
  per holder. Rust has no exact-read derivation at all. `runsToSame` defers only a block's own
  computation (`flush.ts:113-116`, index 0; an `if` with an exact condition or a one-item leaf), so
  task 3.2 needs a new exact form for an `if` over literal branches. "SHALL hold no list of the
  cells it read" and "SHALL hold no component instance" have no host-visible effect.
- **Recommendation:** Define exact in the spec (same cells on every successful run; an `if` only
  when its branches read nothing more than its condition), keep it a MAY, add a `typescript-ir-runtime`
  delta for the changed wording, and test structure through a census hook both runtimes expose to
  their tests (the spike's `census.mjs` is TypeScript only). Add the Rust derivation to the tasks.

### RF5 Dirty sets are marks, and the design does not say how they are stored, rolled back or undone
- **Severity:** Medium
- **Confidence:** Medium
- **Location:** design D5, D9; tasks 2.4, 3.1.
- **Problem:** Unmodified requirements bind marks: "A call … SHALL NOT copy any page of the live
  tree to set or clear a mark", "A failed dispatch leaves no marks", and `undo_flush` restores
  "with no mark". Marks live beside the tables and are journaled for that reason (`live.rs`
  `Comp` doc; `journal.ts`). A dirty set kept on its holder's slot is copied with the slot page on
  each mark; one kept elsewhere needs journal records. Neither is designed, and the TypeScript
  session dump used to prove restores does not know of them.
- **Recommendation:** Add to D5 where the sets live and how a failed call, a failed flush and an
  undo restore them, and a task for the dump and the `rollback.rs`/`undo.rs` ports.

### RF6 The counting rule is not complete enough for two runtimes to agree
- **Severity:** Medium
- **Confidence:** High
- **Location:** `specs/reactive-runtime/spec.md`, "Expansion and entries change no batch and are
  charged by one new rule"; design D6.
- **Problem:** The rule names one case ("a value entry is one hole run where an if block and its
  branch's leaf were one each"). Not stated: nested `if`s (three or more runs become one); a `for`
  in a value entry, where today's for block charges its own run, a `key` event per item
  (`place.rs:438-439`), an iteration per row at the block's site and a leaf run per row, and reruns
  only changed rows, while an entry charges iterations at another site ("else the site of the
  computation that runs it"), no key events, and all iterations on every rerun; a component whose
  props are one evaluation (`Props::Whole`, charged one hole run per hole, `place.rs:2247-2254`);
  and where the alias check and the scalar check stand in the order of charges. The body run of a
  component or root whose body is one construction (charged today, `place.rs:568`) disappears for
  stateful components too; the rule covers it only by implication.
- **Recommendation:** Write the rule as a table of every event today against the event after, per
  shape, or make RF1's narrowing so that `for` never occurs in an entry. Say that a held body
  construction is no event for stateful components and the root as well.

### RF7 A template instance held directly drops the leaf's item from `maxLiveItems`, and live items are in the goldens
- **Severity:** Medium
- **Confidence:** High
- **Location:** `specs/reactive-runtime/spec.md`, "Guards are always on" (MODIFIED) and "`if`, `for`,
  `provide`…" (held directly); task 2.7 ("`maxLiveItems` counted as before").
- **Problem:** A leaf counts its fragment as one item (`place.rs:790`, `fill_leaf`), so a row with a
  `tr` body counts two. The delta removes that leaf and adds a counting sentence only for value
  entries; "one for each item a leaf holds" then gives one per row. The TypeScript conformance
  compares live items step by step with the expected files, and the proposal says only fuel and
  meter counts change.
- **Recommendation:** State that a directly held instance counts as the one item its leaf held, or
  list live items among what the goldens rewrite changes and fix the limit scenarios.

### RF8 Holding an instance directly removes the computation that carries the fragment's around and stamps
- **Severity:** Medium
- **Confidence:** Medium
- **Location:** `specs/reactive-runtime/spec.md`, "`if`, `for`, `provide`…", new bullet; design D4
  ("the leaf around it would always keep it").
- **Problem:** The leaf does more than keep the instance. A construction that can make a handler or
  a formula sets `captured` (`engine.rs:1272`), so its leaf watches the provide scopes around it,
  reruns when an override changes, and `carry` writes the new around and stamps and marks what
  captured them (`flush.rs:838-888`). The unmodified scenario "A flagged handler follows the
  provide scope around it" (`provide env.mode={label} { <Button onTapped=… /> }`) is exactly a
  construction alone at a block position. The bullet also says "a construction node that the
  templates section gives a template", which every construction has: an inline record (data, made
  with its environment) and an authored component are not template instances.
- **Recommendation:** Limit the bullet to constructions whose derivation is a stream template, and
  say what follows the written overrides in the leaf's place (the handler entries read the
  override cells themselves, or the instance is the watcher), with a script for the scenario above.

### RF9 The three prop forms do not cover how props are given today
- **Severity:** Medium
- **Confidence:** High
- **Location:** `specs/reactive-runtime/spec.md`, "A stateless component is expanded…" ("one of
  three ways", "A fragment that carries `$env` entries…"); `specs/ir-templates/spec.md` (alias).
- **Problem:** (a) A component tnode with a spread, a conditional default, a default that reads a
  later slot or a prop with several entries is one evaluation of the whole construction
  (`engine.rs:1588-1700`, `Props::Whole`), which also gives the emits and the `$env` entries
  (`place.rs:2275-2330`). That is none of alias, static entry or prop entry. (b) Whether such a
  descriptor carries `$env` is known only after that evaluation and can differ on a later run, so
  "placed as a component instance, stateless or not" cannot be decided at placement. (c) A
  descriptor in data has constant props normalized once and refuses handler properties
  (`place.rs:2439-2515`). (d) A root component entrypoint gets its props from the host
  (`place.rs:2562-2583`); the delta does not say whether a stateless root component is expanded or
  whose cells its props are. (e) The reader is not told to refuse an alias mark on a field a spread
  on the same tnode can set.
- **Recommendation:** Add the whole-evaluation form, the data form and the root form to the
  requirement; decide the `$env` rule by something static (for example: a descriptor from data, or
  a tnode evaluated whole, keeps an instance); refuse an alias on a field with several sources.

### RF10 Unmodified requirements still require a component instance or its cells
- **Severity:** Medium
- **Confidence:** High
- **Location:** main `reactive-runtime`: "A construction that yields a node is a fragment until it
  is placed", "Every position has an environment…", "A component's boundary carries only values…",
  "A reload reports every instance that started over".
- **Problem:** "Data that holds an authored component's descriptor, when it is placed, SHALL place a
  component instance there" contradicts the delta's "SHALL be expanded by the same rule". "A
  stamped override SHALL be a cell of the instance" and "A component instance's body SHALL run in
  the environment of the place…" have no subject for an expanded placement, whose fragment can be
  stamped (the scenario `extra={provide env.locale="fr-FR" { <DateLabel /> }}`). The boundary
  requirement speaks of "prop values written to its prop cells". The report requirement lists
  "instances" whose component declares state "in the old program or in the new one" (scenario "A
  stateless component that gains state"), so old expanded placements must be enumerated, matched
  and listed in `changed` or `unmatched`; the MODIFIED matching sentence still begins "each
  component instance of the new build", which leaves out a component that loses its state.
- **Recommendation:** Add these four requirements as MODIFIED with the expanded case stated, and
  reword the reload matching to "each component instance or expanded placement".

### RF11 The alias check has no defined place, call or cost, and the claim it rests on is a link-time fact
- **Severity:** Medium
- **Confidence:** Medium
- **Location:** `specs/ir-templates/spec.md`, last paragraph; design D3, open question 2.
- **Problem:** "Each runtime SHALL check an alias's value when it first reads the cell and whenever
  the cell changes", but an alias "SHALL be no computation". A state cell changes in `dispatch` and
  an item cell in the flush, so the spec does not say which call fails, at which point of the
  visit order, or after how much fuel; two runtimes can differ, and a failed dispatch has other
  rollback rules than a failed flush. The check is a normalization and a comparison of the whole
  value on every change (a record walk per row on replace), close to the prop computation it
  removes. The prop's declared type may be in a linked module of another revision
  (`allow_version_mismatch`), which `ir-templates` already checks at link time with
  `nx-ir-templates-link`; the delta does not use it.
- **Recommendation:** Decide open question 2 in the design. Where the source's declared type is in
  the image (parameter, prop, state field, typed loop), check type equality when linking and make
  no run-time check; otherwise drop the mark. If a run-time check stays, pin it to the flush, at
  the first entry that reads the alias, and give it an event or say it has none.

### RF12 The scalar mark's place and the compiler's means are underspecified
- **Severity:** Medium
- **Confidence:** High
- **Location:** `specs/ir-templates/spec.md` (bit 0); `specs/reactive-runtime/spec.md`, "Every hole
  is a tracked computation…", first bullet; task 1.1.
- **Problem:** Task 1.1 sets bit 0 on every value and items hole of scalar type, prop holes of
  authored components and holes of inline-record tnodes included, and the reader refuses it only on
  default and spread holes. The mapping bullet then reads "a *value entry* when the compiler marked
  it scalar" before the component cases, so a scalar prop hole of a stateful component is, by the
  text, a value entry that "writes one op". The template extractor works from the finished node
  table (`ir_templates.rs:1-2`), which holds no expression types, and the codegen model's types are
  optional (`model.rs`, `ty: Option<Type>`); the spec does not say that an unknown type gets no
  mark. Neither reader can check either mark's type claim, only its place.
- **Recommendation:** Allow bit 0 only on holes of stream tnodes (refused elsewhere), order the
  mapping bullet by tnode kind first, say "no mark when the compiler has no static type", and add
  to task 1.1 the channel that brings node types to the extractor.

### RF13 A marked image is refused by every runtime released so far, and the format decision is missing
- **Severity:** Medium
- **Confidence:** High
- **Location:** proposal "Impact" and design "Migration Plan"; `specs/ir-templates/spec.md`.
- **Problem:** Today's readers fail `hole N has no node or carries flags` on any non-zero `extra`
  (`templates.rs:1100-1102`, `templates.ts:1236`). The migration plan covers old images on the new
  runtime only. `nx-ir-format` puts every new encoding behind a required feature so an older
  runtime refuses by name, and says the templates section "lists no required feature". The layout
  requirement ("`extra` SHALL be the conditional flag of a default hole and, for a spread hole…")
  and the reader's check list are not MODIFIED, and `nxlang ir explain` ("Explain prints the
  templates") is not told to print the marks.
- **Recommendation:** Decide and record: a required feature for images that carry a mark, or an
  accepted `nx-ir-templates` refusal. Modify the layout and validation requirements rather than
  only adding one, and add tasks for `explain` and `nx-ir-format`.

### RF14 Open questions 1 to 3 change the goldens or the format and should be decisions; some gates and tasks are thin
- **Severity:** Low
- **Confidence:** High
- **Location:** design "Open Questions", D8; `tasks.md`.
- **Problem:** Question 1 (charging `component`) contradicts nothing but is already a SHALL in the
  spec and in D6; question 3 (record-valued holes) changes the mark's definition. Each would force a
  second golden rewrite if answered later. Gate 4 compares against a file of another day at 3%,
  inside day-to-day drift for a 20 ms row. The TypeScript runner stops each script at its first
  `reload`, so task 2.9's reload scripts cover Rust only. No task covers: the deltas RF4, RF10 and
  RF13 ask for, a structure census in both runtimes, or refused images for a mark on a prop of a
  component with a spread.
- **Recommendation:** Turn questions 1 to 3 into decisions in the design, run the baseline again in
  the gate session for gate 4, and add the missing tasks.

## Summary

3 High, 10 Medium, 1 Low.

- RF1 (High) A scalar value entry changes batches, a diagnostic and live-item counts where its `if` or `for` is a block today in a list.
- RF2 (High) An expanded placement has nowhere to keep what a component's fragment carries, and "the placing instance" does not exist in the gate's own case.
- RF3 (High) Per-holder dirty sets are not defined for reads that cross holders, which is the jfb selection.
- RF4 (Medium) "Exact entry" is undefined, the `class` entry is not exact by C1's rule, and the requirement cannot be observed.
- RF5 (Medium) Dirty sets are marks, with no design for storage, rollback or undo.
- RF6 (Medium) The counting rule is not complete enough for two runtimes to agree.
- RF7 (Medium) A directly held instance drops the leaf's item from `maxLiveItems`, which the goldens record.
- RF8 (Medium) Holding an instance directly removes the computation that carries the fragment's around and stamps.
- RF9 (Medium) The three prop forms do not cover whole-evaluated props, data descriptors, the root component or a changing `$env`.
- RF10 (Medium) Four unmodified requirements still require a component instance or its cells.
- RF11 (Medium) The alias check has no defined place, call or cost, and rests on a link-time fact.
- RF12 (Medium) The scalar mark's place and the compiler's means are underspecified.
- RF13 (Medium) A marked image is refused by every released runtime, and the format decision is missing.
- RF14 (Low) Open questions 1 to 3 should be decisions; gate 4 and some tasks are thin.

## Verification (round 1)

Checked 2026-12-12 against the working tree (fixes uncommitted on `da0ccef`): the three deltas,
`proposal.md`, `design.md`, `tasks.md`, the main specs and the engine code named under Scope, plus
`crates/nx-value-stream/src/templates.rs` and `runtime/typescript/src/session/derive.ts` for the
stream-template derivation. `openspec validate add-lean-live-tree --strict` (CLI 1.2.0) reports the
change valid. All 17 `MODIFIED` headers match a main-spec header exactly, and no `ADDED` name
repeats a main one. Each `MODIFIED` text is the main text plus the intended edits (compared by word
diff), with one accidental deletion: "A component's boundary…" lost "of the session" after "the
rest" (RF20).

- RF1: Verified — the scalar mark is narrowed to a single-valued value hole of one scalar and to an
  items hole of exactly one scalar whose node is not block-forming, where today's change is one
  `SET` (`flush.rs:1297-1311`) or one `LIST_SET`; live items are counted as the leaf's. One gap in
  the narrowed rule is RF19.
- RF2: Partly resolved — the placement is now a slot that keeps what the fragment carries, the slot
  counts are restated and "the placing instance" is gone; but the fix says the placement holds "no
  body block of its own", which is false for any body that is not one construction (RF17).
- RF3: Verified — marking without reader lists is moved to Non-Goals with the cross-holder problem
  stated (design Non-Goals, D5); no dirty set remains in the deltas.
- RF4: Verified — "exact entry" is gone from the spec; D5 keeps the deferral a TypeScript
  optimization under the unmodified "TypeScript session optimizations change no output" (the
  `class` entry's reads are all in its condition, so no conditional read loses its record), Rust
  runs the entry, and task 2.10 adds the census in both runtimes.
- RF5: Verified — no new mark exists, since dirty sets are out of the change.
- RF6: Partly resolved — the Meter requirement and D6 now state the rule event by event, and the
  narrowed mark keeps a block-level `for` out of an entry; but an alias-marked prop on a tnode
  evaluated whole is "no event" by one row and "unchanged" by the next (RF15).
- RF7: Verified — "Guards are always on" counts a slot held directly as the one item its leaf held,
  and a value entry as none or one.
- RF8: Partly resolved — the bullet is limited to stream-template and authored-component
  derivations, the held slot takes over the leaf's watch of the provide scopes, and a scenario and a
  script (task 2.9) cover it; but the positions the bullet lists leave out the provide body its own
  scenario uses (RF18).
- RF9: Partly resolved — whole evaluation, descriptors in data, the root component and `$env` (kept
  by the placement, so no run-time choice) are stated, and the reader refuses an alias on a field a
  spread sets; but a tnode can carry an alias mark and be evaluated whole, and the requirement gives
  such a prop two forms (RF15).
- RF10: Verified — the four requirements are `MODIFIED` with the expanded case, and both reload
  requirements define *instance* as a component instance or an expanded placement, so a component
  that loses its state is matched. The boundary requirement lost three words by accident (RF20).
- RF11: Verified — the run-time check is replaced by a link-time check of declared types
  (`nx-ir-templates-link`, which both runtimes already raise: `program.rs`, `link.ts`), the mark is
  limited to sources whose declared type the image names, and open question 2 is a decision (D3a).
  Parameters are normalized when bound (`eval.rs` `bind_parameters`), so equal declared types do
  make the prop's normalization a no-op.
- RF12: Partly resolved — the mapping bullet is ordered by tnode kind, "no mark without a static
  type" is stated and task 1.1 names the channel; but "only on a hole of a stream tnode" is not
  something either reader can decide for a record or union-case tnode (RF16).
- RF13: Verified — `template-marks-v1` is a required feature (`nx-ir-format` delta), the layout,
  validation and `explain` requirements are `MODIFIED`, the migration plan and proposal state the
  refusal by older runtimes, and tasks 1.2, 1.5 and 1.8 cover them.
- RF14: Verified — questions 1 to 3 are decisions, gate 4 compares with a baseline of `main` run in
  the same session, task 3.3 states the reload scripts are Rust-only until
  `add-typescript-hot-reload`, and tasks 1.6 and 2.10 add the refused images and the census.

## Findings (round 2)

### RF15 An alias-marked prop on a tnode that is evaluated whole has two forms and two charges
- **Severity:** Medium
- **Confidence:** High
- **Location:** `specs/reactive-runtime/spec.md`, "A stateless component is expanded where it is
  placed" (the four prop forms); "The engine is specialized…" ("A prop that its placement reads as
  an alias SHALL be no event"); design D3a, D6 table; `specs/ir-templates/spec.md` (alias mark).
- **Problem:** The compiler may mark `row={row}` alias whenever no spread and no other hole sets
  `row`. The tnode is still evaluated whole when *another* field has a spread, a conditional
  default or a default that reads a later slot (`engine.rs` `derive_props` returns `None`, so
  `Props::Whole`, for the whole tnode), as in `<RowView row={row} if pick { selected={true} } />`.
  The requirement then says both that the prop is an alias ("no computation … normalized nowhere")
  and that "one computation … SHALL … give every prop … charged as it is charged today". Today a
  whole evaluation charges one hole run for each hole of the tnode (`place.rs:2245-2250`), the
  alias-marked one included; D6's table says "no event" for a prop marked alias and "unchanged" for
  a whole evaluation. Two runtimes can differ by one fuel unit per placement, and in whether the
  prop is normalized. D6's row also reads as if a stateful component's alias-marked prop were no
  event, while the mapping bullet keeps it a computation that writes a prop cell.
- **Recommendation:** State the precedence: a tnode evaluated whole ignores alias marks (every prop
  comes from the whole evaluation, charged as today), or the compiler sets no alias mark on a tnode
  with a spread hole or a conditional default and the reader refuses one. Word D6's alias row as
  "a prop an expanded placement reads as an alias". Add a script for the case to task 2.9.

### RF16 Neither reader can tell whether a record or union-case tnode is a stream tnode
- **Severity:** Medium
- **Confidence:** High
- **Location:** `specs/ir-templates/spec.md`, "The compiler marks…" ("on a hole of a stream tnode")
  and "A reader validates the templates section" ("the scalar mark appears only on a hole of a
  stream tnode"); tasks 1.2, 1.3.
- **Problem:** *Stream tnode* is a result of the `value-stream` derivation, which resolves each
  tnode against a session's `Schema` (`nx-value-stream/src/templates.rs:668-676`,
  `derive.ts:270-330`): a record that holds an element, component or markup value at any depth is a
  node, any other record is inline, and a record or union case "the schema does not hold" (a
  prelude `Range`) is one hole filled whole. `crates/nx-ir/src/templates.rs` and
  `runtime/typescript/src/templates.ts` hold no schema and no such rule, validate "before answering
  any question about the image", and see a linked declaration only when linking. So for a record or
  union-case tnode the check cannot be made where the spec puts it, the compiler cannot know which
  records a session's schema holds, and the spec does not say what a runtime does with a scalar
  mark on a hole of a tnode the derivation makes inline (whose holes "SHALL NOT be computations of
  their own"). For element and component tnodes the node kind decides, so the jfb case is fine.
- **Recommendation:** Allow the scalar mark only on holes of element tnodes and of external
  component tnodes (decided by node kind and declaration, the latter at link time for a linked
  one), or define the reader's test in `ir-templates` terms and say the engine ignores a scalar mark
  on a hole the derivation folds into an inline record. Add a refused image for the excluded place.

### RF17 "No body block of its own" contradicts the body being a block position
- **Severity:** Low
- **Confidence:** High
- **Location:** `specs/reactive-runtime/spec.md`, "A stateless component is expanded…" ("It SHALL
  hold no state cell and no body block of its own: its body SHALL be a block position"); "The live
  tree…" (expanded placements bullet); design D3; tasks 2.1, 2.10.
- **Problem:** A body that is an `if`, a `for`, a `provide`, a sequence or a call is a block at a
  block position, for an expanded placement as for an instance: the unmodified scenario "A
  component body that is an `if` has a node site" uses `Gate`, which declares no state, and expects
  the if block's run. Only a body that is one construction has no block, and by the held-directly
  bullet that holds for a stateful component too. So the sentence is false in general and does not
  tell the two apart; the census of task 2.10 (slots by kind) would be written against it.
- **Recommendation:** Say "no state cell", and that the body is a block position whose one
  construction is held directly, as for a component instance; drop "no body block".

### RF18 The positions that hold a construction directly leave out the provide body the new scenario uses
- **Severity:** Low
- **Confidence:** High
- **Location:** `specs/reactive-runtime/spec.md`, "`if`, `for`, `provide`…", held-directly bullet
  ("the position is a row body, a body, or a branch's body") and scenario "A held construction
  follows the provide scope around it".
- **Problem:** The requirement names a block position's kinds as a hole's node, a component's or
  root's body, a branch, a `for` body, an `envProvide` body and an `array` element. The bullet's
  list has no `envProvide` body unless "a body" means every one of these, in which case the list
  says nothing; the scenario holds `<Button … />` directly in a `provide` body. A reader that takes
  the list as written keeps a leaf there, and counts one more or one fewer body hole run than the
  other runtime.
- **Recommendation:** Replace the parenthesis with the rule: any block position whose node is the
  construction itself, the node of a hole excepted (a hole's node is never a local construction).

### RF19 The scalar mark is not excluded on a value hole whose field a spread also sets
- **Severity:** Low
- **Confidence:** Medium
- **Location:** `specs/ir-templates/spec.md` (scalar mark, and its validation bullet);
  `specs/reactive-runtime/spec.md`, "A scalar hole is a value entry…" ("one `SET` of the field").
- **Problem:** A plain property and a spread's bag may set one field (`ir-templates`: "A field that
  a spread hole can set and no plain property sets SHALL be conditional"), and the derivation then
  gives the field one stream hole merged from its sources (`nx-value-stream/src/templates.rs:869-893`,
  `HoleSource::Merged`), which the unmodified bullet "a field with several sources SHALL keep one
  computation for each IR hole" describes. The alias mark excludes such a field; the scalar mark
  does not, so a value entry that "writes one `SET` of the field" from its own value is not defined
  when a bag's value wins. Not checked: what today's engine writes for each interleaving.
- **Recommendation:** Give the scalar mark the alias mark's exclusion (no spread hole's field list
  holds the field), in the compiler rule and in the reader's bullet, with a refused image.

### RF20 Small defects left by the fixes
- **Severity:** Low
- **Confidence:** High
- **Location:** `tasks.md` 1.6; `specs/reactive-runtime/spec.md`, "The live tree…" (holders
  bullet), "A component's boundary…", "The engine is specialized…"; design D1, D6.
- **Problem:** (a) Task 1.6 asks for a refused image with "a mark on a default or spread hole", but
  there `extra` is the conditional flag (`CONDITIONAL = 1`, bit 0) and a field-list index, so no
  cell value is "a mark"; the fixed spec no longer asks for the refusal. (b) *Holders* is defined in
  the live-tree bullet and used by no other sentence of the deltas now that dirty sets are gone,
  and the main requirement "Reloads and undone flushes are checked…" already uses *holders* for
  "the instances … whose state holds a handler or function". (c) The boundary requirement reads
  "and the rest SHALL be", having lost "of the session". (d) The last row of D6's table runs into
  the paragraph after it ("| unchanged | The Rust runtime"). (e) The Meter sentence and D6's first
  row name only "its if blocks and their branches' leaves", but a scalar value hole may hold an
  `envProvide`, whose block and override runs (`place.rs:266-284`, `547`) ordinary evaluation does
  not charge.
- **Recommendation:** Drop the item from task 1.6; remove the holders bullet or rename the term;
  restore the three words; break the table from the paragraph; say "every block and override run
  below it".

## Summary (round 2)

9 of 14 verified; 5 partly resolved (RF2, RF6, RF8, RF9 and RF12, for the reasons in RF15 to RF18).
New: 2 Medium, 4 Low.

- RF15 (Medium) An alias-marked prop on a tnode that is evaluated whole has two forms and two charges.
- RF16 (Medium) Neither reader can tell whether a record or union-case tnode is a stream tnode.
- RF17 (Low) "No body block of its own" contradicts the body being a block position.
- RF18 (Low) The positions that hold a construction directly leave out the provide body the new scenario uses.
- RF19 (Low) The scalar mark is not excluded on a value hole whose field a spread also sets.
- RF20 (Low) Small defects left by the fixes.

## Verification (round 2)

Checked 2026-12-12 against the working tree (second round of fixes, uncommitted on `da0ccef`): the
three deltas, `proposal.md`, `design.md`, `tasks.md`, the main specs, and `engine.rs`
(`derive_props`), `place.rs` (`run_leaf`), `crates/nx-ir/src/templates.rs`,
`crates/nx-codegen/src/ir_templates.rs` and `crates/nx-value-stream/src/templates.rs`.
`openspec validate add-lean-live-tree --strict` (CLI 1.2.0) reports the change valid. All 17
`MODIFIED` headers match a main-spec header and no `ADDED` name repeats one. By word diff no
`MODIFIED` text lost words it should keep, and "of the session" is back; one clause is lost in a
reworded bullet, which a word diff does not show (RF21). The round-1 verified findings (RF1, RF3,
RF4, RF5, RF7, RF10, RF11, RF13, RF14) still hold: the narrowed marks, the absence of dirty sets and
of "exact entry", the live item rule, the four `MODIFIED` requirements, the link-time alias check and
`template-marks-v1` are unchanged.

- RF2: Verified — the requirement now says "no state cell", the body is a block position as a
  component instance's is, and one construction is held directly; what is left of "no body block" is
  outside the spec (RF17).
- RF6: Verified — an alias mark on a tnode evaluated whole has no effect, the Meter sentence says "a
  prop of an expanded placement that it reads as an alias", and a value entry stands for every
  block, leaf and override run below its hole.
- RF8: Verified — the held-directly bullet names a provide scope's body, and leaves out only a
  hole's node and an `array` element, which stay leaves with today's charge (`place.rs:567-574`).
- RF9: Verified — the alias form applies only when the engine does not evaluate the tnode whole, so
  each prop has one form; the conditions listed are those of `derive_props` (`engine.rs:1627-1691`).
- RF12: Verified — the scalar mark is allowed only on an element tnode, which a reader tells by its
  `shape`, and the mapping bullet is ordered by tnode kind (but see RF21 for that bullet).
- RF15: Verified — precedence is stated in the requirement, D3, D3a and D6; task 2.9 has a script
  for a stateless component with a spread.
- RF16: Verified — "element tnode (one with a `shape`)" in the compiler rule and the reader's
  bullet; an element is always a node of the derivation (`nx-value-stream/src/templates.rs:544-549`),
  its content holes are always items holes and its properties single-valued
  (`ir_templates.rs:775-818`), and task 1.6 refuses the mark on a component or record tnode.
- RF17: Partly resolved — the requirement, the live-tree bullet and D3 are right, but `proposal.md`
  ("no state cells and no body block") and task 2.1 ("no state cells, no body block") still say it.
- RF18: Verified — see RF8; the scenario's provide body is in the list.
- RF19: Verified — the scalar mark is excluded where a spread's field list or another hole sets the
  field, in the compiler rule and the reader's bullet, with a refused image in task 1.6.
- RF20: Partly resolved — (a), (c) and (d) are fixed, and the spec no longer uses *holders*; but D1
  still ends "so the spec says *holder* for the new idea" (and D2 says "under any holder"), and the
  first row of D6's table still names only if blocks and branch leaves where the Meter sentence now
  names provide scopes and overrides too.

### RF21 The reordered mapping bullet drops the items holes of an authored component's tnode
- **Severity:** Medium
- **Confidence:** High
- **Location:** `specs/reactive-runtime/spec.md`, "Every hole is a tracked computation with an
  equality cutoff" (MODIFIED), second bullet of "The IR holes of one instance SHALL map…".
- **Problem:** The main text reads "a value hole or an items hole SHALL be one computation, at a
  block position when its tnode is a stream tnode, and a plain computation that writes a prop cell
  when its tnode is an authored component". The delta's second bullet reads "on an authored
  component's tnode, a value hole SHALL be a plain computation that writes a prop cell…", so an
  items hole there (a use's content of several items, as in `<Card>{a}<b />{c}</Card>`) maps to
  nothing. The engine makes it a prop part of the content prop (`engine.rs:1635`,
  `VALUE | ITEMS | DEFAULT`), and "The content prop SHALL hold … the items of its items holes"
  depends on it. The clause went with the round-1 reordering (the committed delta still had it) and
  the words survive in the first bullet, so a word diff shows no loss. Archiving would remove the
  rule from the main spec, and the expanded placement's prop forms ("a tracked computation … that
  evaluates the hole's node") do not say what a content prop of several parts is either.
- **Recommendation:** Write "a value hole or an items hole SHALL be a plain computation that writes
  a prop cell of the component instance (an items hole, its part of the content prop), or …", and
  say in "A stateless component is expanded…" that the content prop is built from its entries as a
  component instance's is.

### Nits (Low)

- `proposal.md`, first bullet of "What Changes": "Only the root, component instances, loop rows and
  realized items hold cells", but an expanded placement holds capture and stamp cells by the spec.
- `ir-templates`, alias rule: the parenthesis names no declared type for the item of a `for` over a
  bare read (`for row in rows` with `rows` a prop), where the item type of the prop's type is meant.
- Task 2.9: "a stateless component with a spread" does not say that the tnode also carries an
  alias-marked prop, which is the case RF15 asked a script for.
- The deltas do not say that a scalar mark has no effect, and its check does not run, where no
  instance is built: a forced fragment, or an element below a record the schema does not hold.
- D4 gives "its value merges several sources" as the reason for no mark on a field a second hole
  sets; for two items holes in one element's content (`<td>{a} {b}</td>`) nothing merges, the mark
  is only withheld.

### Summary (round 2 verification)

9 of 11 verified; 2 partly resolved (RF17, RF20), both Low and outside the spec text. New: 1 Medium
(RF21).

## Fixes after round 2 (author)

Checked by the author against the change text; not re-verified by a separate reviewer.

- RF21: "a value hole or an items hole" restored on an authored component's tnode (an items hole
  giving its part of the content prop), and "A stateless component is expanded…" now says how the
  content prop is built and that an items hole there is a prop computation.
- RF17: `proposal.md` and task 2.1 no longer say "no body block"; both say the body is a block
  position, held directly when it is one construction.
- RF20: D1 and D2 no longer use *holder*; D6's first row names every block, leaf and override run
  below a scalar hole, as the Meter sentence does.
- Nits: the proposal says expanded placements hold cells for what their fragment carries; the alias
  rule names the loop item's declared type for a `for` over a bare read; task 2.9's spread script
  carries an alias-marked prop; a scalar mark has no effect where no instance is built; two items
  holes at different positions of one content field are each marked on their own, and D4 says why
  only spreads and a value hole's second source withhold the mark.

`openspec validate add-lean-live-tree --strict` passes.
