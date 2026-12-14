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

## New Findings Discovered During 2026-12-12 08:22 Review

### Scope (implementation review)

**Reviewed artifacts:** `proposal.md`, `design.md` (D1 to D10 and *As built*, parts 1 to 4),
`tasks.md`, `golden-moves.md`, and the deltas `specs/reactive-runtime`, `specs/ir-templates`,
`specs/nx-ir-format`.

**Reviewed code:** commits `3b28831..676cc51` on top of `c76ec31`: the compiler marks
(`crates/nx-codegen/src/ir.rs`, `ir_templates.rs`), the readers and link checks
(`crates/nx-ir/src/templates.rs`, `runtime/typescript/src/templates.ts`, `link.ts`), the Rust
session (`crates/nx-ir-runtime/src/session/lean.rs`, `live.rs`, `place.rs`, `flush.rs`,
`engine.rs`, `identity.rs`, `items.rs`), the TypeScript session (`runtime/typescript/src/session/
lean.ts`, `live.ts`, `place.ts`, `flush.ts` and its deferral, `engine.ts`, `items.ts`), the corpus
programs `specs/ir-conformance/lean-live-tree*` and their scripts, the refused images,
`crates/nx-ir-runtime/tests/golden_moves.rs`, `runtime/typescript/bench/steps.mjs` and the docs.

**How it was checked:** `cargo test -p nx-ir-runtime`, `cargo test -p nx-api` and `pnpm test` in
`runtime/typescript` all pass on the branch, and the tree is clean after the TypeScript build (the
checked-in `dist` is current). Beyond reading, small NX programs were run through a session in
this tree and in an extract of `c76ec31` (same taps, same `realize_item` calls, batches and live
item counts compared, each flush also checked against the rebuild model), one program was run in
the TypeScript session, and one hand-made image was linked and run. Rows with keyed moves, a
stateless component whose body changes length, value entries beside blocks in one content list,
`if` entries that change branch to the same value, and held constructions under changing and
nested provide scopes gave identical batches and live item counts before and after. The findings
below are what did not. Nothing was changed in the tree.

### Findings

### ✅ Verified - RF22 The Rust engine reads an empty value for an alias whose source is another placement's prop cell
- **Severity:** High
- **Confidence:** High (reproduced; the TypeScript engine gives the right output for the same image)
- **Evidence:** `crates/nx-ir-runtime/src/session/engine.rs:1820-1830` builds a body's frame from
  `component.prop_cell(id, index)` and then picks the cell with
  `match origin { CellRef::Prop(..) => cell, source => live.cell(source) }`. An alias whose source
  is itself a `CellRef::Prop` of the placement above (a prop that placement computes) takes the
  first arm, so the frame holds this placement's own placeholder cell, which
  `place.rs:1938-1942` fills with `Value::empty()`, while the read is recorded against the
  source. The TypeScript engine tests `aliases[index] === undefined` instead
  (`runtime/typescript/src/session/engine.ts:2150-2158`) and is right. Program:

  ```nx
  component <Badge label:string = "none" tone?:string count:int = 7 /> = { <p class={tone}>{label} {count}</p> }
  component <Mid label:string = "mid" tone?:string /> = { <Badge label={label} tone={tone} /> }
  component <Page /> = {
    state { label:string = "" tone:string = "cool" n:int = 0 }
    <div>
      <Command label="l" onTapped=<State.Update label={label + "!"} /> />
      <Command label="t" onTapped=<State.Update tone="warm" /> />
      <Mid label={label} tone={tone + ""} />
    </div>
  }
  ```

  At `c76ec31` Rust writes `class` `"cool"`, and `SET class "warm"` after the second command. On
  the branch Rust writes `class` empty and the flush after the command writes no batch; the
  TypeScript session writes `"cool"` then `set … "warm"`. The same defect turns a valid program
  into a failed flush when the prop is a record (`<Wrap row=<R … /> … />` placing
  `<RowV row={row} />` whose body reads `row.label`: `nx-ir-boundary-type: Expected member access
  to be an object.`). The rebuild model has the same defect, so `Session::rebuilt` comparisons do
  not see it, and no corpus program passes a computed prop of one stateless component straight to
  another, so the goldens (written from Rust) and the TypeScript run agree. This breaks "batches,
  values and diagnostics unchanged for every well-formed image" and Rust and TypeScript parity for
  a pattern any component library has (a wrapper forwarding a prop).
- **Recommendation:** Pick the cell by whether the prop has an alias, not by the source's kind
  (`match component.aliases.get(index) { Some(Some(source)) => live.cell(*source), _ => cell }`),
  and add a session script to `lean-live-tree` in which a stateless component forwards a computed
  scalar prop and a computed record prop to a nested stateless component, with a handler that
  reads the forwarded prop.
- **Fix:** `frame_under` in `crates/nx-ir-runtime/src/session/engine.rs` now picks the source cell whenever `component.aliases[index]` is set, whatever the source's kind, as `engine.ts` does (the rebuild model shares the path). New script `lean-live-tree/main.nx--Forwarded`: `Forward` forwards a computed `tone` to `Tag` (`class` `"cool"`, then `"warm"`), and `Wrap` forwards a computed `row` record to `RowLabel`, whose handler reads `row.id` (the page's `seen` follows `n`); census 4 aliases, 4 placements, 3 prop cells. Rust writes the golden; the TypeScript session matches it.
- **Verification:** `frame_under` picks the source cell from `component.aliases[index]`, whatever the source's kind. The review's program run again in a session on this tree and in the `c76ec31` extract gives the same batches and live item counts (`class` `"cool"`, then `SET` `"warm"`), and so does a record forwarded through one and through two stateless components (`Wrap` and `Deep` over `RowV`, read as `row.label`); each flush also matches the rebuild. `lean-live-tree/main.nx--Forwarded` passes in both runtimes with its census step.

### ✅ Verified - RF23 A realized list does not see items that are constructions held directly, in both runtimes
- **Severity:** High
- **Confidence:** High (reproduced in Rust against `c76ec31`; the TypeScript code has the same shape)
- **Evidence:** `block_values` and `block_value` in `crates/nx-ir-runtime/src/session/items.rs:234`
  and `:275` (and `blockValues`, `blockValue` in `runtime/typescript/src/session/items.ts:123`,
  `:169`) start from `live.block(id)` and return nothing for a slot that is no block. A row body, an
  if branch or a provide body that is one construction is now a held template instance or
  placement, so the items of
  `<Bag ItemsSource={for n in names { <Label text={n} /> }} ItemTemplate={Row} />` and of
  `ItemsSource={if on { <Label text="x" /> } <Label text="y" />}` are no longer found. Before the
  change `realize_item` index 0 and 1 succeed and write `INSTANCE … ITEM_REALIZE`; on the branch
  the first program fails with `nx-session-item: Index 0 is outside the 0 items of 'ItemsSource'`,
  and the second realizes `"y"` as index 0 and refuses index 1. `match_items`, `realize_seeds` and
  `rebuild_item` read the same lists (`items.rs:1157`, `:1361`, `:1647`), so after the branch of
  the `if` changes the realized item is neither rebuilt nor released (before: `INSTANCE`,
  `LIST_SET`, `ITEM_RELEASE(1)`, three `FREE`s; after: one `SET` and one `FREE`). The
  `realized-items` corpus only has data items (inline records) under its blocks, which stay
  leaves, so every golden matched.
- **Recommendation:** In both readers, treat a held slot as the one item its leaf held:
  `Held.value` (the fragment) for a template instance or component with `held` set. Add a
  realized-items script whose items hole is a `for` and an `if` over stream-template
  constructions and over a stateless component, with a change of the list after items are
  realized.
- **Fix:** `block_values` and `block_value` (`items.rs`) and `blockValues` and `blockValue` (`items.ts`) read a slot held directly at a block position as the one item its leaf held (`Held.value`). New script `realized-items/main.nx--Holding`: realize items of a `for` of constructions and of an `if` (a construction and a stateless `Tagline`) beside a construction, append to the `for` and realize the new item, flip the branch twice (the realized item is rebuilt), release two items. Without the fix both runtimes fail it at the first `realizeItem` or release (checked).
- **Verification:** `block_values`/`block_value` and `blockValues`/`blockValue` read a held slot as one item. The two programs of the finding run again against `c76ec31`: realize, append and realize, reset, and two branch flips give identical ops and counts. Also tried, with identical results: a list whose `for` rows are a stateless component with an `if` body (not held), a stateless component forwarding to another, and an items hole that is one stateless component. `realized-items/main.nx--Holding` passes in both runtimes.

### ✅ Verified - RF24 The alias link check does not hold for an image that binds a slot twice, so an unnormalized value of another type reaches a prop
- **Severity:** Medium
- **Confidence:** High (hand-made image linked and run in Rust; the TypeScript check mirrors it)
- **Evidence:** Linking decides the source's declared type from the slot number alone:
  `leading_type` when the slot is a leading slot of the template's frame, and otherwise the first
  `for` the walk finds that binds the slot (`crates/nx-ir/src/templates.rs:1700-1730`,
  `frame_bindings` at `:1781`, `bindings.entry(item).or_insert`; `frameBindings` in
  `runtime/typescript/src/templates.ts:998`). The engine resolves the same slot through the scope
  chain, nearest first (`lean.rs:319`, `origin_of`: a row's `item_slot` before the component's
  props). Nothing in either reader says a slot has one binder. Taking
  `component <V x:int /> = { <b title={x}>{x}</b> }` and
  `let page(x:int, ss:string+) = <div>{for s in ss { <V x={x} /> }}</div>`, and changing the one
  cell of the `for` node that names its item slot from 2 to 0, gives an image that opens and
  links; `render_once` and a session then give `<b title="a">a</b><b title="b">b</b>`, a string in
  a prop declared `int`. With the alias bit cleared the same image fails as it should
  (`nx-ir-boundary-type: Expected V props.x to be a number.`). Two `for` nodes that bind one slot
  over different item types give the same result through `or_insert`. The value stays a tagged
  value, so this is a broken type guarantee and not a memory fault, but `ir-templates` promises
  that "a mark the check does not confirm SHALL fail linking", and D3a chose the link check
  because an alias skips normalization.
- **Recommendation:** Make the claim the check confirms the one the engine uses: refuse an alias
  whose slot is bound by more than one binder of the frame (a `for` or `forRange` item or index, a
  handler's action slot, a pattern binding) or by a binder and a leading slot, or have the
  engine take an alias only when the cell `origin_of` finds is of the kind linking confirmed (an
  argument, prop or state cell for a leading slot; the item or index of the row of that `for`
  node otherwise) and fall back to a prop computation when it is not. Add a refused image under
  `specs/ir-templates/refused/link/` for a rebound slot.
- **Fix:** Format kept. Both link checks (`frame_bindings` in `crates/nx-ir/src/templates.rs`, `frameBindings` in `runtime/typescript/src/templates.ts`) count each slot's binders (`for`/`forRange` item and index, handler action slot) and refuse with `nx-ir-templates-link` an alias whose slot has more than one binder or is a leading slot a node binds again ("its slot has more than one binder in the declaration"). New link pair `specs/ir-templates/refused/link/alias-of-a-slot-bound-twice` (the review's image), written by `an_alias_of_a_slot_bound_twice_fails_linking`, which also checks that the compiled pair links; both runtimes refuse it. Recorded in *As built* part 5, the `ir-templates` delta (rule and scenario) and `docs/nx-ir-format.md`.
- **Verification:** Both checks count the binders of the read's slot over the whole declaration and refuse a slot with more than one, or a leading slot a node binds again. The node kinds counted (`for`, `forRange` item and index, `actionHandler` cell 6) are all the kinds of the format that bind a slot (`ifIs` binds none), and a slot only a range loop or a handler binds has no source type and is refused as before. The refused pair `alias-of-a-slot-bound-twice` is refused by Rust and by the TypeScript corpus test, and its unedited pair links. No compiled program was refused: a page with sibling and nested loops over different item types, loops with indexes, and handlers inside and outside loops, each with alias props, links and runs with the batches of `c76ec31`.

### ✅ Verified - RF25 The scripts of task 2.9 miss the shapes RF22 and RF23 live in, and a few others the change added
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** The oracle for "batches unchanged" is the corpus compared before the goldens were
  written again, so it is only as wide as the corpus. In `specs/ir-conformance/lean-live-tree/
  main.nx` every alias reads a state cell, a row item or a root argument (never the prop cell of
  another placement); no realized list anywhere has a construction under a block in its items
  hole; no hole marked scalar holds a constant union case (the mark's second kind, where Rust
  holds `Value::Case` and TypeScript a string); and the reload scripts (`Cards.reload`,
  `Changing.reload`) run in Rust only, as task 3.3 records. `Spelled.fuel-10` pins an outcome, not
  the event (deviation 9 of part 2).
- **Recommendation:** Add the scripts named under RF22 and RF23, one with a `class` hole of a
  constant-case type, and a census check on the forwarded-prop case (`aliases`, `propCells`).
- **Fix:** Added `Forwarded` (RF22, with a `class={shade}` hole of the constant-case type `Shade`, marked scalar, changing `cool` to `warm`, and a census step) and `Holding` (RF23). The new declarations are appended to `lean-live-tree` and `.v2` alike, so no earlier golden moved. The reload scripts stay Rust-only until `add-typescript-hot-reload` (its own unmerged PR) lands, as *As built* part 5 now says; `Spelled.fuel-10` stays as part 2's deviation 9 records.
- **Verification:** `Forwarded` (computed scalar and record forwarded, handler reading the forwarded record, a `class` hole of the constant-case type `Shade`, census 4 aliases, 4 placements, 3 prop cells) and `Holding` are in the manifest and pass in Rust and TypeScript, with debug and stripped. No earlier golden changed in the fix commit. The reload scripts staying Rust-only and `Spelled.fuel-10` are recorded in *As built* part 5; accepted.

### ✅ Verified - RF26 A held computation's record is checked in the slot's own environment, not the position's
- **Severity:** Low
- **Confidence:** Medium (no differing output found)
- **Evidence:** `Live::sources` was taught that a held slot's computation stands below its parent
  (`live.rs:1163-1169`, `live.ts:1211`), but the check of a computation marked to be checked still
  uses `own = true` for every instance and component: `flush.rs:358-373` (`environment_of(at.slot,
  true)`, `around_of(at.slot, true)`) and `engine.ts:1370-1382`. For a held component `around_of`
  starts from nothing, and for a held instance it starts from the fragment's own recorded around,
  so the around inputs of the record are compared with something other than the position's. In
  the cases tried (a held element and a held stateless component with handlers under changing and
  nested provides) the result was the same as before the change, because the environment inputs
  catch the change; the two functions should still agree on where a held computation stands.
- **Recommendation:** In `take_mark` and `recordHolds`, use `own = false` when `at` is the slot's
  held computation, as `sources` does.
- **Fix:** `take_mark` (`flush.rs`) and `recordHolds` (`engine.ts`) now use `own = false` for a held slot's own computation, the environment and around under its parent, as `run_held`/`runHeld` run it and `sources_of` walks it. No golden moved; recorded in *As built* part 5.
- **Verification:** `take_mark` and `recordHolds` take `own = false` when `at` is the slot's held computation (`held_comp(at.slot) == Some(at)`, `heldComp(id) === at`, both compared by computation reference), which is the test `sources_of`/`sources` uses. No golden moved and all three suites pass; verified by reading and by the suites, since the first review found no program whose output depends on it.

### ✅ Verified - RF27 A stateless root component keeps prop cells, where the spec says aliases of the root's argument cells
- **Severity:** Low
- **Confidence:** High
- **Evidence:** "A stateless component is expanded where it is placed" says a root entrypoint that
  is a stateless component "SHALL be an expanded placement under the root whose props are aliases
  of the root's argument cells". `place.rs:2594-2606` fills `props` from the normalized arguments
  and `flush.rs:1921-1929` writes `CellRef::Prop(child, slot)` on new arguments, as before the
  change; the census counts them (`rows` of `Main` is one of the 1,001 prop cells *As built*
  reports for `app-rowview.nx`). Output is unaffected. *As built* lists no deviation for it.
- **Recommendation:** Record the deviation in *As built* and change the delta's sentence to what
  is built (prop cells written from the host's arguments), or build the aliases.
- **Fix:** Recorded as a deviation in *As built* part 5 and the `reactive-runtime` delta sentence changed to what is built (the placement's prop cells hold the host's arguments). A component root has no argument cells of its own: the host's normalized arguments are written to the component's prop cells, the only cells holding them, so an alias would only move them; output is the same.
- **Verification:** The `reactive-runtime` delta now says the placement's prop cells hold the host's arguments, and *As built* part 5 records the deviation with its reason. Accepted as resolved by the spec change.

### ✅ Verified - RF28 `golden_moves.rs` explains any fall at a non-construction node site as a value entry
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** `crates/nx-ir-runtime/tests/golden_moves.rs:79-83`: a `holeRun` count that fell at
  a `node` site is `Held` when the node is a construction and `Entry` for every other node kind,
  without checking that the node lies under a hole marked scalar. *As built* says the test "fails
  on a move that D6 does not explain"; a fall at, say, a row body's `if` that no scalar hole
  encloses would be listed as "value entry". The 70 moves it lists that way were not checked one
  by one in this review.
- **Recommendation:** Walk from the node up to the hole whose node encloses it and require the
  scalar mark, or say in `golden-moves.md` that node-site falls are attributed by node kind only.
- **Fix:** `golden_moves.rs` collects the nodes of every value or items hole marked scalar and the nodes below them, and attributes a node-site fall at a non-construction node to *value entry* only when the node is in that set; anything else is unexplained. Rerun against `882c385`: passes and `golden-moves.md` is unchanged (all 70 such moves qualify).
- **Verification:** `under_scalar` collects the node of every value or items hole marked scalar and all nodes below, and a non-construction node-site fall outside that set is `Unexplained`. Run with `NX_GOLDEN_MOVES=882c385` on this tree: passes and leaves `golden-moves.md` unchanged.

### ✅ Verified - RF29 The session reference page says more than the engine does
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `sites/website/src/content/docs/reference/concepts/sessions.md`, "Stateless
  components": "keeps no instance in the session", "its props are read where they are given" and
  "the component's props and body no longer run as computations of their own". By D3 and *As
  built* a stateless component is a slot of the tree (an expanded placement) with its captures,
  emit table and a prop computation and cell for every prop that is not an alias
  (`selected={row.id == selected}` runs 1,000 times on a selection).
- **Recommendation:** Say that it keeps no state and no instance to inspect, that a prop passed
  straight through is read from its source, and that any other prop is still computed once per
  change.
- **Fix:** `sessions.md`, "Stateless components": it keeps no state and no instance to inspect, holds a light placement, a prop passed straight through is read from its source, any other prop is still computed once per change, a body of one construction is held directly; the closing bullet names those two as what no longer runs.
- **Verification:** The section now says a stateless component keeps no state and no instance to inspect, holds a light placement, reads a prop passed straight through from its source and still computes any other prop once per change. It matches D3 and *As built*.

### Questions

- RF24: is an image that binds one slot from two binders meant to be well-formed? If the format
  should forbid it, the reader is the place, and the link check can stay as it is.
  - **Answer:** It stays well-formed; the link check refuses an alias of such a slot (RF24's fix).
- Tasks 4.3 (gate run on the owner's Mac) and 4.5 (this loop) are open, as `tasks.md` shows.

### Summary

- The model, the counting rule and the TypeScript port are consistent where the corpus looks: all
  three test suites pass, and the differential runs on rows, moves, branch changes and provide
  scopes matched the pre-change engine op for op.
- Two defects change output for well-formed programs: RF22 (Rust only, so also a parity break)
  and RF23 (both runtimes). Both sit outside what the corpus exercises, which is RF25.
- RF24 is the one untrusted-image gap found: the alias claim can be made false without linking
  noticing. The scalar mark's run-time check and the readers' placement rules held up.
- 8 findings opened: 2 High, 2 Medium, 4 Low.

## Verification of RF22 to RF29 (2026-12-12 09:08)

Verified at `a4db92d`. `cargo test -p nx-ir-runtime`, `cargo test -p nx-api` and `pnpm test` in
`runtime/typescript` (3,284 checks) all pass, and the tree is clean after the TypeScript build. The
probes of the first implementation review were run again in this tree and in the `c76ec31` extract,
with new ones for the shapes the fixes touch; every one gives the same batches, values and live
item counts on both sides, and each flush matches the rebuild.

- Verified: RF22, RF23, RF24, RF25, RF26, RF27, RF28, RF29 (8).
- Reopened: none.
- New findings: none. One wording note, not a finding: the `ir-templates` delta names "the slot
  of one `for`, `forRange` or handler node" as a slot with one binder; only a `for`'s item or index
  can be confirmed, the other two are refused for having no source type.
- Still open outside this loop: task 4.3 (the gate run on the owner's Mac).

## New Findings Discovered During 2026-12-13 02:15 Review

### Scope (the TypeScript speed pass, part 7)

**Reviewed artifacts:** `design.md` *As built*, part 7, and the requirement it works under,
`typescript-ir-runtime`'s "TypeScript session optimizations change no output".

**Reviewed code:** commits `cd65b7b..928296a` only: `runtime/typescript/src/session/engine.ts`
(`heldFragment`, `streamOf`, the `propsOf` cache, `clearScratch`), `lean.ts` (`runHeld`), `live.ts`
(`record`, `#setComp`), `place.ts` (`start`, `runProp`, `exactProp`, `componentFragment`,
`setProps`, `setEmits`, `noPlain`, the shared empty lists and the alias placeholder), and the
checked-in `dist`. Nothing else of the change was read again.

**How it was checked.** Nothing was changed in the tree; every build below is a copy under `/tmp`.

- `pnpm test` in `runtime/typescript` passes at `928296a` (3,329 `ok`, none failing), and the tree
  is clean after the build.
- The Rust stress test was run with `NX_SESSION_STRESS_EMIT` (metered, reloads included) and the
  TypeScript replay run over it: 512 of 512 scripts pass.
- A differential driver ran the metered entry of `cd65b7b` and of `928296a` over one new NX
  program (compiled with `nxlang codegen --target nx-ir`, in two revisions for reloads) with
  seeded random taps, flushes, undone flushes, resets, reloads both ways, `setEnvironment`, and
  limits (`maxFuel` 40 to 2,000, `maxLiveNodes`, `maxLiveItems`, `maxInstanceDepth`, the default
  `maxComponentDepth` under a self-placing component). The program holds exact props of each scalar
  kind beside an alias and a default that reads an earlier prop, stateless components nested in
  and outside provide scopes, a derived value read in several places, constructions held as a
  provide's body, and a stateless component beside a stateful one. Compared after every step:
  batch bytes, dispatch results, failures (code, message, limit, note), `fuelSpent`, live nodes,
  live items, the meter report, the census and the identity record. 480 runs and 12,480 steps (of
  them 1,585 failed steps, 806 reloads, 462 undone flushes) are the same byte for byte on both
  sides.
- 72 of those runs again with `$session.dump` compared after every step: the dumps differ only in
  the marks of shared objects (`$seen`), as the pass intends, and in RF30's field.
- A copy with `runHeld` making the fragment both ways and comparing every field and the reads
  (the check part 7 says was taken out) gave the numbers part 7 records, 8,332 fragments over the
  session scripts and 47,559 over the stress replay, none differing, and RF30 on the new program.
- A copy with every shared object of the pass frozen (`UNRUN` and its values, `NO_PLAIN`,
  `NO_CELLS`, `NO_EMITS`, `NO_STATE`, `NO_ALIASES`, `ALIASED` with its value and readers) passes
  every session test, the 512 stress scripts and the driver: nothing writes to one.

**What was found sound**, point by point as asked:

- *The state run skipped for a component with no state* (`place.ts:1567`): the skipped run
  charged nothing, read nothing and gave `[]`; the reload seed is still asked. The run also moved
  the build to the body's place and back, which forgets kept results found elsewhere; the body's
  first computation (a run, `exact` or `heldFragment`) is at that same place and forgets them
  the same, and the driver's meter reports agree.
- *`exactProp`* (`place.ts:1412`): the same `FieldRef` and `normalized` call as the `prop` body's
  `finishProp` for a prop with one non-content hole; anything else, and any value that is no
  boolean, number or string, falls to the run. The hole run is charged before either.
- *The lazy environment walk*: the walk has no effect of its own, and the entries a run would have
  layered are the engine's own or were checked where a host's descriptor was placed
  (`place.ts:1620`), so the skipped `bundleEntriesOf` could not have failed.
- *Streams, keys and props by number* (`engine.ts:1843`, `1887`): the lists belong to one `Engine`,
  which is made new for each program (`session.ts:534`, `1245`), so a reload or an undone reload
  never reads another program's; the module index is the statics' own; `tnode * 3 + ns` is unique
  while `Namespace` has three values (`0..2`); only streams of the program's statics are kept, so
  a derived stream taken back with a failed call is never kept.
- *`live.record` writing nothing* (`live.ts:1320`): reached only when the old record is `NO_COMP`
  and the new one would be, where both loops over cells and sources did nothing. Every caller that
  writes the slot afterwards asks for the writable slot itself. The only thing lost is a copy of
  an unchanged slot into the current generation (the metered `slotCopies` probe counts fewer); the
  462 undone flushes and 806 reloads of the driver restore the same state on both sides.
- *Shared objects*: see the frozen copy above, and RF33 for how the rule is held.

### Findings

- 4 findings opened: 1 Medium, 3 Low.

### ✅ Verified - RF30 `Engine.heldFragment` gives markup the place's environment where the run gives none
- **Severity:** Low (no batch, fuel or meter count differs today; the fragment is not the run's)
- **Confidence:** High (reproduced and counted; a one-line change removes it)
- **Evidence:** `engine.ts:2034-2047`. When kept results stand (`#memo !== NO_MEMO`) the place's
  environment is looked up for the comparison, and the same variable is then passed as the
  fragment's `environment` (`environment ?? EMPTY`) whether or not the construction is data. The
  run's `#fragment` gives markup `EMPTY` and only data the place's list (`engine.ts:1187-1194`).
  So the doc comment's and part 7's claim that the fragment is the run's does not hold in every
  case. The instrumented copy: 0 of 8,332 (scripts) and 0 of 47,559 (stress) differ, because there
  the branch is taken 42 and 444 times and never under a non-empty environment; on the new program
  604 of 62,544 held fragments differ, all markup, all in `environment` alone (2 entries against
  none). The shape is a construction held as a provide's body after a kept result was read at the
  outer place:

  ```nx
  let greeting: string = { "hi " + env.locale }
  component <Greeter name:string /> = { <Label text={greeting + ", " + name} /> }
  // in a stateful component's body:
  <Greeter name="outer" />
  {provide env.locale={loc} env.mode="fancy" { <div>…</div> }}
  ```

  What it changes: (1) `Held.value` and `Made.environment` of each such slot keep a list of the
  place's entries (the only difference `$session.dump` shows against `cd65b7b` besides sharing
  marks), which is heap the pass set out to save. (2) On a run again, `carry` compares
  `made.environment` with the new fragment's (`flush.ts:965`) and finds them different (66 of 218
  carries of the `HeldPage` runs: 2 entries against none), so `sameStamps` is false and
  `markEntries` marks every watcher of the slot that reads the environment. Today that marks
  nothing new: the held computation runs again only when a provide around it changed, the around
  differs too, and that provide already marked the same watchers because `entryKeys` always
  answers `false` (`engine.ts:1338`). Once `entryKeys` knows keys, or anything runs a held
  computation again under unchanged overrides, the extra marks are hole runs the Rust session
  does not make.
- **Recommendation:** pass `isData ? environment : EMPTY` (tried in a copy: 0 of 34,606 fragments
  differ, every carry finds the environments the same, and the driver's traces stay those of
  `cd65b7b`). Add the shape above to the corpus (RF31).
- **Fix:** `heldFragment` passes `isData ? environment! : EMPTY` (`engine.ts`), with a comment
  saying why. Answers to the two questions are under *Questions* below. With the fault put back,
  the goldens still pass but `session-shortcuts.test.mjs` fails on the new `KeptAround` script's
  start (`value.environment.length differs`).
- **Verification:** Correct. `heldFragment` passes `isData ? environment! : EMPTY` (`engine.ts:2115`).
  The driver of the review, run again at `c221abb` with `$session.dump` after every step over all
  four roots of its program (72 runs, 1,953 dumps, sharing marks resolved): no dump differs from
  `cd65b7b`'s, where 409 of 1,085 did for `HeldPage` and `HeldAfter` with the fault put back in a
  copy (all `held.environment`, 2 entries against none). In that copy the goldens pass and
  `session-shortcuts.test.mjs` fails on `KeptAround`'s start, as the fix note says.

### ✅ Verified - RF31 No test holds the new paths to the run, and no script reaches the branches where they could differ
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** Part 7 says the field-by-field check of `heldFragment` against the run "was taken
  out"; no test in `runtime/typescript/test` names `heldFragment`, `exactProp` or `streamOf`. What
  is left is the goldens. Counted in an instrumented copy, over all session scripts and all 512
  stress scripts: `heldFragment`'s kept-results branch is taken 486 times, never under a
  non-empty environment, never forgetting anything (0 resets), and never for data; so the line
  that forgets kept results and the data case under kept results are run by no test, and RF30
  sits in exactly that branch. The with-and-without check of `session-static-reads.test.mjs`
  renders the render-once entrypoints only (no flush, so no `rerunHeld`, no reload, no undo) and
  compares batches and counts, not fragments, so it would not see RF30 either. The corpus program
  `lean-live-tree` has one construction held under a provide (`Provided`) and no kept result read
  before it, no exact prop of a number or a string next to a default that reads an earlier prop,
  and no stateless component under a provide next to a derived value.
- **Recommendation:** (1) add a `lean-live-tree` root (and Rust recording) with: a derived value
  read at the outer place, then constructions held as a provide's body, one of them with a
  handler that reads the environment, a record held under the same provide, and a stateless
  component with exact props of each scalar kind, an alias, and a default that reads an earlier
  prop; step it through an override change, a reload and an undone flush. The program used here
  gives identical output on `cd65b7b` and `928296a`, so it records cleanly. (2) Keep the
  comparison of `heldFragment` and of `exactProp` against the run as a test: for example a hook of
  the metered build that makes both and throws on a difference, run over the session scripts.
- **Fix:** (2) `Engine.checkMark` and `Engine.recheck`, metered only and under
  `$session.shortcutCheck.on`: `runHeld` and `runProp` make the value made with no run, then the
  run from the same starting state (kept-results memo and reads), and fail on any difference in
  the value field by field, the reads, or whether the kept results were forgotten; the state the
  value made with no run left stands after. New `test/session-shortcuts.test.mjs` (in `pnpm test`)
  runs every session script with goldens compared and a quarter of the stress runs when
  `NX_SESSION_STRESS_DIR` is set, and requires counts above zero for each branch. (1) New root
  `lean-live-tree`'s `KeptAround` (also in `.v2`, with `Greeter` changed), script
  `main.nx--KeptAround` written from Rust (`NX_UPDATE_CORPUS=1`, metered): a derived `greeting`
  read by a `Greeter` before each of two provides; a record with markup content (`Note`, held as
  data), a handler that reads the environment and a `Panel` holding a `Greeter` are each held as a
  provide's body; a stateless `Facts` with exact boolean, int, float and string props, an alias and
  a default that reads an earlier prop; steps through an override change, an undone flush and a
  reload. A plain record (`RowData`) is not held directly (an inline record is a hole, not a
  template root), so the data case uses a record that holds content. Counts: scripts 7,121 held
  fragments and 2,664 exact props compared; kept-results branch 36 times, 4 of markup under `$env`
  entries, 8 forgetting, 4 of data. With all 516 stress runs: 39,177 and 4,644, none differing. No
  other golden moved; `cargo test -p nx-ir-runtime` (default and metered), `nx-value-stream`, and
  `nx-api --features metered --test codegen_parity` pass.
- **Verification:** Correct, with one gap left for the exact prop (RF34). The check does not change
  what a session does: the driver with `shortcutCheck.on` writes the traces of `cd65b7b` byte for
  byte (480 runs, 12,480 steps; 62,544 fragments and 58,806 props compared on `Page` and `Forest`,
  604 of the fragments under `$env` entries with kept results standing). The counts of the fix
  note were reproduced: 7,121 and 2,664 on the scripts, 39,177 and 4,644 with a fresh emit of all
  516 stress runs (all four shards), 36 / 4 / 8 / 4 for the kept-results branch on the scripts.
  Faults put into copies, one at a time: `heldFragment` never forgetting the kept results (goldens
  pass, the check fails), data's reads not `overridden` (one script and the check fail),
  `captured` always false (10 scripts fail, the check on 33). `KeptAround`'s goldens pass from
  Rust: `cargo test -p nx-ir-runtime` default and `--features metered`, `nx-value-stream`,
  `nx-codegen`, `nx-api --features metered --test codegen_parity`; and `pnpm test` of
  `packages/value-stream`, `web`, `viewer` and `previewer`. The guarded bundle holds none of the
  check.

### ✅ Verified - RF32 `Rendered.exactReads` moved, and held fragments are counted nowhere
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `exactProp` goes through `Engine.exact`, which counts in the metered build
  (`engine.ts:1982`), so `$session.render`'s `exactReads` rises with every exact prop: 44 at
  `cd65b7b` and 76 at `928296a` for the same render of the new program's `Page` (fuel 182 and the
  batch the same). Part 7 says no meter count moved; the meter report did not, this count did. The
  count also rises when `exactProp` reads a value that is no scalar and then runs the hole
  anyway. `heldFragment` counts nothing, so no test can require that it ran.
- **Recommendation:** say in part 7 that `exactReads` includes exact props, and count fragments
  made with no run beside it (metered only), so that the with-and-without check can require both
  as it requires exact reads today.
- **Fix:** `exactReads` is a test count of the package's own (`Rendered`), held by no meter report
  and with no Rust counterpart, documented as the holes and conditions run as exact reads, which an
  exact prop is; so counting it is right and part 7 now says so (and that this count moved). The
  case where `exactProp` read a value that is no scalar and then ran the hole is now taken back
  (`place.ts`). New metered `Engine.heldFragments` / `Rendered.heldFragments`;
  `session-static-reads.test.mjs` requires it above 100 with the engine's bodies and 0 without
  (149 and 0), beside exact reads (223 and 0).
- **Verification:** Correct. `$session.render` of the review's `Page` still gives 76 exact reads
  (none of its exact props falls back). On a new program whose `Tags` takes a list read by an
  exact member read (`all={row.tags}`), the count is 47 at `928296a` and 44 at `c221abb`, fuel and
  batch the same, so a read that gave no scalar is taken back; `heldFragments` is 23 with the
  engine's bodies and 0 without. `session-static-reads.test.mjs` prints 223 exact reads and 149
  held fragments and requires both. Part 7 says the count moved.

### ✅ Verified - RF33 The shared "never written" objects are held by comment only, and small defects
- **Severity:** Low
- **Confidence:** High (nothing writes to one today; the frozen copy passes everything)
- **Evidence:** `UNRUN`, `NO_PLAIN`, `NO_CELLS`, `NO_EMITS`, `NO_STATE` (`place.ts:1010`, `1012`,
  `1278`, `1279`, `1582`) are typed as ordinary mutable lists and stored in fields other code
  writes in place (`slot.plain[index] = …`, `slot.entries.push`); `ALIASED` (`place.ts:1284`) is a
  `Cell` that `Live.#cellW` would hand out as writable. One later `push` or `setCell` on any of
  them changes every placement of the session, and every session of the process, with no failure.
  Also:
  - `place.ts` now has `NO_CELLS` (`Cell[]`) and `NO_STATE` (`NxCanonicalValue[]`) where
    `engine.ts:893` and `engine.ts:2198` have constants of the same names and other types and
    meanings.
  - `engine.ts:1837`: the doc comment of `stream` now sits above `streamOf`'s own, so `streamOf`
    has two and `stream` none; `heldFragment` was put between `exact` and `run`, after the
    orphaned comment that describes `run`.
  - `engine.ts:1846`: `tnode * 3 + ns` holds the number of namespaces as a bare `3`; a fourth
    value of `Namespace` would make two nodes share an entry with no failure.
  - `tasks.md` has no task for part 7, so nothing there says the speed pass happened or what
    checked it.
- **Recommendation:** freeze the shared objects (at least in the metered build, which the tests
  run) or type the fields `readonly`; rename the two `place.ts` constants; move the comments;
  derive the `3` from `Namespace` or assert `ns < 3`; add the part 7 task with its checks.
- **Fix:** `place.ts`'s shared objects (`UNRUN` and its values, `NO_PLAIN`, `NO_SLOT_CELLS`,
  `NO_EMITS`, `NO_STATE_VALUES`, `NO_ALIASES`, `ALIASED` and its value) go through `shared`, which
  freezes them in every build: `bench/steps.mjs` showed no cost (frozen create 1k warm least
  inline 6.51 ms, `RowView` 8.85, against 6.51 to 6.82 and 8.96 to 9.76 at `fe7fc31`, other steps
  within the spread of the runs). `place.ts`'s `NO_CELLS` and `NO_STATE` are renamed
  `NO_SLOT_CELLS` and `NO_STATE_VALUES`, with comments naming the engine's constants. The doc
  comments of `stream` and `run` are back above them. `streamOf` keys by `NAMESPACES`
  (`Object.keys(Namespace).length`). `tasks.md` has 4.6 for part 7 and its checks; part 7 has a
  closing list of these fixes.
- **Verification:** Correct. Every object of the list goes through `shared` in every build; the
  cell `ALIASED` and its value are frozen (its `readers` is `live.ts`'s `NO_REFS`, which every new
  cell shares and which the speed pass did not add). With the objects frozen in the shipped build,
  `pnpm test` (3,335 `ok`), the 516 stress scripts and the driver's 12,480 steps (failures, undone
  flushes and reloads among them) pass, so nothing writes to one, a no-op write included.
  `NAMESPACES` is 3 at run time (`Namespace` is a plain object of three values, not an enum with
  reverse keys). The constants are renamed, the comments of `stream` and `run` are where they
  belong, and `tasks.md` has 4.6.

### Questions

- RF30: is `Made.environment` of markup meant to be read anywhere? If not, `carry` could compare it
  for data only, which would make the comparison independent of how the fragment was made.
  - **Answer:** No. Markup's `Made.environment` is read only by `carry`'s comparison
    (`flush.ts:965`); `forced` (`engine.ts`), `environmentUnder` (`live.ts`, `slot.made.isData`)
    and the fragment run read it for data only, and `dispatch.ts` reads a handler's, not a
    fragment's. With the fix both ways of making a fragment give markup `EMPTY`, so the
    comparison already agrees; it was left as is, to stay the run's and Rust's.
- The run's `inEnvironment` raised `nextId` of the environment state for each entry layered, and
  `heldFragment`, `exactProp` and the skipped state run do not. Layer ids are only compared within
  one evaluation, so nothing was found that could see it; confirm none is kept across runs.
  - **Answer:** Confirmed. The state is made per evaluation call (`evaluate` makes `env:
    newEnvironmentState()`, `evaluate.ts:465`; the session calls `evaluate` for each call,
    `session.ts:603`). A layer's id is read only by `environmentToken`, and tokens are only
    compared with `===` against tokens taken in the same state (`KeptResult.reads` in
    `state.derived`, which `#atPlace` swaps but never carries past the call); the engine's kept
    variants hold `around`/`place` values, not ids. `nextId` only grows, so skipping some ids never
    makes two layers share one.

### Summary

- For every case probed, on failure, rollback, undo, reload, limits and the stress replay, the
  speed pass changes no batch, value, diagnostic, handler token, dispatch result, live count, fuel
  or meter report: 12,480 differential steps and 512 stress scripts agree, and nothing writes to a
  shared object.
- One real difference from the run was found, RF30: a markup fragment made by `heldFragment`
  carries the place's environment when kept results stand. It reaches no output today and is a
  one-line fix; RF31 is why the existing checks did not see it.
- 4 findings opened: 1 Medium (RF31), 3 Low (RF30, RF32, RF33).

## Verification of RF30 to RF33 (2026-12-13 03:37)

Verified at `c221abb`. Nothing was changed in the tree; every changed build was a copy under `/tmp`.

- `pnpm test` in `runtime/typescript`: 3,335 `ok`, none failing, the tree clean after the build
  (so the checked-in `dist` is the build's). `test/session-shortcuts.test.mjs` passes by itself
  and over all four shards of a fresh stress emit (516 scripts, which `session-stress.test.mjs`
  also replays with none failing).
- `cargo test -p nx-ir-runtime` passes in the default build and with `--features metered`, the new
  `KeptAround` script and corpus images among them; so do `nx-value-stream`, `nx-codegen` and
  `nx-api --features metered --test codegen_parity` (386).
- The differential driver of the review against the saved traces of `cd65b7b`: 480 runs and 12,480
  steps byte for byte the same at `c221abb`, with the check off and with it on.
- No regression was found in what the fixes touched.

- Verified: RF30, RF31, RF32, RF33 (4).
- Reopened: none.
- New findings: RF34 (Low).
- Still open outside this loop: task 4.3 (the gate run on the owner's Mac).

## New Findings Discovered During 2026-12-13 03:37 Verification

### 🟡 Fixed - RF34 No script gives an exact prop whose value normalizing changes, so `exactProp` without `normalized` passes every test
- **Severity:** Low (a gap in what RF31's check reaches; the engine is right today)
- **Confidence:** High (reproduced)
- **Evidence:** `place.ts:1465`, `exactProp`'s last line, `normalized(engine, at, false, value)`,
  is what makes its value the prop body's (`finishProp`). With that line replaced by the bare
  value in a copy, all of `pnpm test` passes, and so does `session-shortcuts.test.mjs` over all
  516 stress scripts: every exact prop the corpus and the stress roots reach (those of `KeptAround`'s
  `Facts` too) is one that normalizing gives back as it was read. A program that gives a string read exactly to a list prop
  shows the difference at once:

  ```nx
  component <Tags names?:string+ first?:string weight:float64 more:string+ /> = { … }
  // in a stateful component's body, `name:string` and `k:int` its state:
  <Tags names={name} first={name} weight={k} more={name} />
  ```

  On this program `c221abb` is right: 648 driver steps give the traces of `cd65b7b`, and the
  check compares 1,402 exact props with none differing. With the line removed, the check fails
  every start (`A value made with no run (props) is not the run's: value differs`). So the check
  works; no checked-in script takes it there, and RF31's requirement of counts above zero cannot
  see that, since it counts props, not the kinds of prop.
- **Recommendation:** give one stateless component of `lean-live-tree` (`Facts` will do) a prop of
  a list type and one optional prop, each given an exact scalar read, and record the script again
  from Rust; or count in `shortcutCheck` the exact props whose normalized value is not the value
  read, and require that count above zero as the others are.
- Also, read from the code and not reproduced: `Engine.recheck` (`engine.ts:2141`) puts the state
  back after `run()` with no `finally`, so a run that throws would leave the kept results and the
  reads at the mark and report its own failure, not the check's. No run threw in any of the above
  (the leaf's and the prop hole's runs are charged before them).
- **Fix:** Both recommendations. (1) `lean-live-tree`'s `Facts` (and its `.v2` twin) takes
  `tags:string+` and `note?:string`, which `KeptAround` gives `{loc}`, a string read exactly; the
  list prop normalizes it into a list of one string. The goldens were written again from Rust
  (`NX_UPDATE_CORPUS=1`, `codegen_parity ir_corpus`, then the metered `session_scripts` and
  `every_corpus_root`, each run twice): only `lean-live-tree`'s and `lean-live-tree.v2`'s images,
  `.txt` siblings, `operations.json`, `origins.json` and `results.json`, the `KeptAround` script
  and its expectations, and `identity/lean-live-tree.json` (node numbers of `KeptAround` moved)
  changed. (2) Metered `shortcutCheck.propsNormalized`: `exactProp` hands the value it read,
  before `normalized`, to `Engine.recheck`, which counts the exact props whose value normalizing
  changed; `session-shortcuts.test.mjs` requires it above zero beside the other counts (4 on the
  scripts; 2,672 exact props and 7,121 held fragments compared). `Engine.recheck` now puts the
  kept results and the reads back in a `finally`.
- **Verification (by the fixer, not by the reviewer):** In a copy under `/tmp` with
  `exactProp`'s last line made the bare value, `session-shortcuts.test.mjs` now fails
  (`lean-live-tree/main.nx--KeptAround start: ... A value made with no run (props) is not the
  run's: value differs`), while `session-scripts.test.mjs` alone still passes 131 of 131, so only
  the check sees it. In the tree: `pnpm test` in `runtime/typescript` (3,335 `ok`, the checked-in
  `dist` the build's), `cargo test -p nx-ir-runtime` default and `--features metered`, and the
  TypeScript replay of a fresh metered stress emit (516 of 516 scripts pass);
  `session-shortcuts.test.mjs` over each of its four shards counts 6, 14, 10 and 16 props changed
  by normalizing, none differing.

## Spec review of D10

### Scope (spec amendment, `e1eae2e`)

**Reviewed artifacts:** `design.md` D10 with its risks, gates and open questions 2 to 4, the
`reactive-runtime` delta (the fold rule, its seven scenarios and the edits to nine requirements),
`tasks.md` section 5 and the amendment paragraph of `proposal.md`. Read against *As built* parts 2,
6 and 7.

**Read for feasibility (no engine code exists for D10):** the Rust session
(`crates/nx-ir-runtime/src/session/lean.rs`, `live.rs`, `place.rs`, `flush.rs`, `engine.rs`,
`tables.rs`, `identity.rs`, `reload.rs`, `dispatch.rs`, `items.rs`) and the TypeScript session
(`runtime/typescript/src/session/lean.ts`, `live.ts`, `place.ts`, `flush.ts`, `engine.ts`,
`journal.ts`). `openspec validate add-lean-live-tree --strict` passes. Nothing was run beyond that:
every finding below is from reading, and none is reproduced. Nothing was changed in the tree but
this file.

**Verdict.** The fold is feasible: the flush order, the drop order, owners, emits, the component
depth, the reload walk and the identity steps all linearize onto one slot as D10 says, and a reload
is a rebuild, so a component that gains state or changes its body shape needs no migration. The
rule is not yet decidable as written (RF37), and the claim that nothing moves does not hold from
the text alone in two places where the engine works per slot: what watches a slot's environment
(RF35) and the around of a body's fragment (RF36). Both must be settled in D10 before section 5
starts, since a literal reading gives other marks, and in RF36's case other values.

### Note: the rule was generalized after RF35 to RF48 (2026-12-13)

After the fixes of RF46 to RF48 (`cc3f24a`), the owner chose the general rule over "elements only"
and "elements and external components": a stateless placement is never a slot of its own, and is a
level on whatever slot its body makes (a template instance, a block, or a stateful component's
instance); only a stateless root, a descriptor in data and a declaration on a cycle keep a slot.
D10, the `reactive-runtime` requirement (renamed "A stateless placement is a level on the slot its
body makes"), tasks 5.2 to 5.12 and the proposal were rewritten; nothing in this review was
re-verified against the new text, which is for task 5.13's loop. The fixes of RF35 to RF48 were
carried over as follows:

- RF35 (sources, watchers, around): D10 *Environment sources and watchers* now places the levels
  between the end slot's own part and its parent for every kind, with each own part's starting
  point (an instance's and a component instance's computations at the slot, a block's own and
  override computations at the innermost level, held records above their position, a data
  instance closing the layers, `whole` under a realized item); `carry` and `carry_around` reach a
  slot with levels through any `Placed` kind. Spec: the fold requirement's sources paragraph and
  the provide-change scenario's `if` line. Tasks 5.2, 5.4, 5.8 and 5.9.
- RF36 (`Made` per level): D10 *The `Made` each level keeps* derives a component instance own
  part's `Made` as an instance's, keeps a record or union case instance's stored (data holds its
  environment), and gives a block none. Spec: the level paragraph. Task 5.2.
- RF37 (decidable rule, fallback, failing targets): the walk with a visited set is kept for cycles
  only; an unresolved, abstract or bodyless target no longer stops the fold, and the build leaves a
  reserved slot. The six Rust forcings and five TypeScript ones are kept; the fallback leaf, which
  cannot be met at a level's body, is now an end slot like any leaf (the internal error is
  dropped; open question 7). Spec: the first paragraph and the bodyless scenario. Task 5.3.
- RF38 and RF46 (building order, instance depth): D10 *Building* keeps the order and adds where
  each own part is built into the reserved slot (instance, component instance with its own checks
  and `start`, block through `new_block` and `fill`); a slot counts as an instance only when its
  own part is a template instance, so a reserved slot, a block end and a component end count as
  none. Spec: the depth sentence of the fold requirement and of "Guards are always on". Tasks 5.3
  and 5.8.
- RF39 (root and descriptor): unchanged, now the owner's decision (open question 5).
- RF40 and RF47 (copying a written slot): the shell over the own part and per-level handles now
  covers blocks and component instances; task 5.11 adds a flush of many leaf blocks (open
  question 9).
- RF41 and RF42 (select, expected gains): unchanged for jfb; *Expected gains* adds what other apps
  gain, and task 5.11 two non-gate pages.
- RF43 (`maxStackBytes`): kept; D10 notes that more programs reach it under the general rule.
- RF44 (format, terms): the fold requirement is renamed; *end slot*, *own part* and *reserved*
  are defined beside *level* and *step*; `Placed` is given per own part.
- RF45 (scenarios and scripts): kept, and the spec and task 5.9 add an `if`, a `for`, a body of
  several roots, an `envProvide`, an external component, a stateful component, a chain ending at a
  block and an empty body, with the stress roots of task 5.10.
- RF48 (identity steps, `Held.value`, forcings, the cycle scenario): the identity row adds the own
  part's steps (`Instance`, `Component`, or a block's `Node` alone); the rest is unchanged.

### Each job of the placement slot, against the code

| Job | Moves onto a level as stated? |
| --- | --- |
| owner of handlers, emit routing, effects' names, handler-run site | Yes. `owner_of` (`engine.rs:1901`) stops at a body scope; a level in `ScopeRef` is enough. `dispatch.rs` reads the owner's module, index, name, emits and the environment of its body position, all per level |
| creating scope, captures, stamps | Yes for the outermost level. For inner levels "derived" holds for creator, captures and stamps (`heldFragment` and the run agree on 39,177 fragments) |
| around | **No as written** (RF36) |
| provide-scope watch, marks from a slot's stamps, around and carried entries | **Not stated** (RF35) |
| carried `$env`, emit table, prop entries, alias sources | Yes. An alias still needs its source list on the level, so "no entry at all" saves the cell, not the list |
| whole evaluation | Yes: one computation of the level; aliases are already ignored there |
| identity path, reload path, reload seed | Yes, with level-aware `creator_of` (its `scope.id == id` guard, `identity.rs:162`, would cut every inner creator), `enclosing_instance` and `Build.placed` (keyed by slot id today, `reload.rs:796`). Outermost step: RF44 |
| component depth, instance depth | Yes. `depth` (`place.rs:1232`) counts slots by kind and must count levels, and must not count the reserved slot as an instance above itself |
| live items, drop order | Yes: one `items_gone(1)` per held position, in the order `drop_slot` gives today |
| flush order | Yes: `visit` runs a slot's computations before its children, so the folded order is the old pre-order. `take_mark`'s `own` and `computations()` need levels (RF35) |
| journal, rollback, undo | Unaffected in shape; cost: RF40 |
| hot reload (gains state, body no longer folds) | Yes: the new tree is built by the ordinary place path and matched by path |
| realized items | Yes if the fragment rebuilt from `Made` is exact; `items.rs:237` and `:283` read `Held.value`. `Made` holds neither `depth` nor `deferred`; both are fixed for a held construction, which D10 should say |
| root component, descriptor in data | **Not stated** (RF39) |
| event order | **Stated wrongly** (RF38) |

### Findings

### ✅ Verified - RF35 Watchers, sources and the around count are per slot, and D10 gives a level no place in them
- **Severity:** High
- **Confidence:** High on the code; Medium that an implementation following D10 alone gets it wrong
- **Evidence:** A computation's environment is tracked by slot id: `Comp.sources: Vec<Id>` with
  `around: u32` (how many of the first sources give what it captures), and `Slot.watchers`
  (`live.rs:90-108`, `:445`). `sources_of` (`live.rs:1155`) walks parents by `Kind`, and
  `mark_watchers(source, …, around)` (`tables.rs:758`) marks `Run` every watcher that captured and
  has `source` among its first `around` sources. Today, for a placement `P` over its instance `I`:
  `P`'s prop computations have `[P, …]` with `around` 1; a computation under `I` has `[I, P, …]`
  with `around` 1, so `P` is a source of it but not its around (a body starts from nothing,
  `engine.rs:2063`). When a provide around a held `P` changes, `rerun_held` carries the new around
  (`flush.rs:927`), `mark_watchers(P, false, None, true)` runs, and only `P`'s own prop computations
  are marked `Run`. Folded, `P` and `I` are one slot `S`: every computation under the instance has
  `S` first in its sources, so the same call marks each of them that captured (every hole that
  makes a handler or a fragment). Those are extra hole runs, and a handler made again. The same
  holds for `mark_entries` on a level's stamps or carried entries, for `take_mark`'s
  `environment_of(at.slot, own)` (`flush.rs:372-386`), where `own` is one bit per slot, and for
  `carry_around` (`flush.rs:983`, RF64 of the earlier change), which starts from
  `live.instance(id)` and today returns at once for a placement: called on `S` with the outer
  level's around it would push that around to the components the instance's own template uses.
  D10's table names `ScopeRef` and `CellRef` only; tasks 5.2 to 5.5 do not name `sources`,
  `watchers`, `around`, `mark_watchers`, `take_mark` or `carry_around`. The TypeScript engine has
  the same shape (`live.ts:1297-1316`, `aroundUnder`).
- **Recommendation:** State in D10 that an environment source is a slot *and a level* (or the
  instance itself), that `around` counts such sources, and that a change of level `k`'s stamps,
  around or carried entries marks what a change of placement slot `k` marked: its own prop and
  handler computations for the around, and everything inside it for the entries. Say which of
  `carry`'s three writes go to the outermost level's `Made`, and that `carry_around` is reached
  only for the instance's own around. Add a script: a folded placement held as a provide's body
  whose `tr` makes a handler and places a component from its template, with the override changed.
- **Fix:** D10 gains *Environment sources and watchers*: a source is a slot or a level (named by slot and level index), each level has its own watcher set, and every upward walk (`sources_of`, `environment_under`, `around_under`, `scope_at`, `owner_of`) treats the levels as the slots they replace, with the body test moved to the level. The sources and `around` of a level's own computations, of the instance's computations and of each held record are stated, so a change at level `k` marks what placement slot `k` marked. `take_mark`'s place, `environment_of` and `around_of` take a level; `carry` writes level 0's `Made` and never reaches `carry_around` for the folded slot, which is reached only through the template's `Placed::Instance` item. Tasks 5.2, 5.4 and 5.8 name `sources`, watchers, `mark_watchers`, `mark_entries`, `take_mark`, `carry` and `carry_around`; task 5.9 and a new spec scenario cover a folded placement under a changing provide whose `tr` makes a handler and places a component.
- **Verification:** D10 *Environment sources and watchers* matches `sources_of` (`live.rs:1155`) with each placement slot read as a level: a level's own computation walks from the level (`[level, …]`, around 1), the instance's from the slot (`[instance, innermost level, …]`, around 1), and a held record from above its position, where the body test (`component.body != Some(below)`, `live.rs:1205`) leaves around 0. `carry` (`flush.rs:927`) writes captures, stamps, environment and around and then calls `carry_around`, which returns at once for a slot with no instance of its own around to carry, as D10 says. The layer order (carried inside stamps, carried only for the body) is `environment_under`'s (`engine.rs:1993-2002`). Tasks 5.2, 5.4, 5.8 and 5.9 and the new scenario follow.

### ✅ Verified - RF36 "The level above's around" is not what a body's fragment gets
- **Severity:** High
- **Confidence:** High on the code; Medium on what the sentence means
- **Evidence:** D10's table: an inner level's `Made`, and the instance's own, is derived as
  "creator the level above's body scope, no captures, no stamps, the level above's around". In
  both engines the around of a component's body position is empty: `around_under`
  (`engine.rs:2039`) sets `base` from `component.made.around` only when `component.body !=
  Some(below)`, with the doc line "A component's body starts from nothing", and `aroundUnder`
  (`live.ts:1480`) is the same. So the `tr` of `RowView` and a nested level have an empty around
  today, not `RowView`'s. Read literally, D10 gives the instance the outer fragment's around: a
  handler made in the body would then run with the overrides of the place where the `RowView`
  fragment was *made* inside the environment of the place where it was *placed*, and a fragment
  passed as content and placed under another provide would read the wrong value. Tasks 5.2
  repeats "an inner level's derived".
- **Recommendation:** Write the derived `Made` as the code has it: creator the level above's body
  scope, `through` set, no captures, no stamps, an empty around, the body node's template and
  tnode, `ns` as the position gives it, and data never (a level's body is an element or a
  component). Keep `session-shortcuts.test.mjs` comparing a derived `Made` with the run in the
  metered build, since D10 lets `Rendered.heldFragments` fall where inner fragments are not made.
- **Fix:** D10 gains *The `Made` each level keeps*: level 0 stores its placement slot's `Made`; every other level's and the instance's is derived as the code has it (the level above's declaration and body node, its template and tnode, creator the level above's body scope with `through`, no captures, no stamps, an empty around, empty environment, `is_data` false, `ns` of the position), with the reason (`around_under` and `aroundUnder` take no base at a component's body). A rebuilt fragment has call depth 0 and no `deferred`. The table row and task 5.2 follow; the new spec requirement says the inner levels and the instance have an empty around; 5.8 keeps the derived `Made` under `session-shortcuts.test.mjs`.
- **Verification:** D10 *The `Made` each level keeps* and the spec now give an empty around. Checked against `around_under` (`engine.rs:2039`) and `aroundUnder` (`live.ts:1480`): both take no base from a component whose body is the position; `run_held` (`lean.rs:216-217`) is what gives the body's fragment its around. The body position's `ns` is the component's (`place.rs:2398`), and a held fragment is made at call depth 0 with no `deferred`, as stated.

### ✅ Verified - RF37 The fold rule is not decidable as stated: cycles, the fallback, and targets that fail
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** (a) Case 2 defines "folds" by itself. For `component <Loop /> = { <Loop /> }`, or
  `A` whose body is `<B />` and `B` whose body is `<A />`, the definition has two fixed points and
  a reader that follows declarations does not end. Any such cycle is unconditional recursion (a
  body must be one construction to be in a chain), so it fails at `maxComponentDepth` or the stack
  either way, but both runtimes must decide it alike and end. Task 5.9's recursion script is
  `Tree`, whose body is `<div><Tree … /></div>`: each `Tree` folds into its own `div` and no chain
  is cyclic, so it does not reach this. (b) The last "keeps its slot" bullet (a construction that
  gives no fragment of its own when the body is built) is known only after the level's props and
  `component` event (`lean.rs:118-146` runs after `start`), while the spec says the fold "SHALL be
  decided … before any of its props runs". D10 then says the reserved slot "holds that one
  placement", which has no meaning for a chain: the levels above are already in the slot, and by
  the bullet before it no placement of that chain folds. In the code the fallback is taken only
  when `intercept` is off (`forcing > 0`, `engine.rs:1240`), and a body position has no field or
  result to normalize at, so for a component's body it may be unreachable; D10 does not say.
  (c) Deciding a chain reads the declaration the body's construction names. Today an unknown
  target, an abstract component or one with no body fails when that construction is placed, after
  the outer level's prop runs and `component` event (`place.rs:1881`, `:1812`). A decision made
  "before any prop runs" must not move that failure.
- **Recommendation:** Define the rule as the least fixed point, computed once per declaration with
  cycle detection: a declaration on a cycle of single-construction bodies does not fold. State that
  the decision reads only the image, never fails, and treats a target that does not resolve, is
  abstract or has no body as "does not fold". For (b), either show the fallback cannot happen at a
  component's body position and drop the bullet, or make it static (no fold while a forcing is
  under way) so that it is known before the slot is reserved, for the whole chain.
- **Fix:** The fold is now a property of the declaration (*element*, *chain* or *none*), computed once from the linked image by following the body's construction with a visited set: a declaration whose walk meets one already on it is *none* (least fixed point), so `<Loop />` and an `A`/`B` cycle keep their slots and fail at `maxComponentDepth` as today. An unresolved, abstract or bodyless target makes the declaration *none*; the computation never fails and the failure stays where it is. The fallback bullet is replaced by a statement that it cannot be met at a level's body (neither engine builds a block position inside a forcing, the only place the evaluator makes no fragment), and a folded build that meets it fails with an internal error. Spec, tasks 5.3 and 5.9, and two new scenarios follow.
- **Verification:** The fold is a property of the declaration, computed with a visited set; a cycle, an unresolved, abstract or bodyless target are *none*, and nothing fails at the decision. Resolving is static (`Program::resolve`). The claim that the fallback cannot be met at a level's body holds in both runtimes: every `forcing` wraps a run of the evaluator only (`dispatch.rs:132`, `engine.rs:1493`, `place.rs:1763`, `place.rs:2439`, and also `content.rs:285` and `eval.rs:1532`, which D10's list leaves out; the TypeScript sites are the same six), `intercept` returns nothing while one is under way, and a body position has neither `field` nor `result` (`place.rs:2398-2403`), so `items_of` normalizes nothing there. Small points are in RF48.

### ✅ Verified - RF38 The building order D10 states is not the engine's
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** D10, *Building*: the slot is reserved "before the `maxComponentDepth` check and the
  `component` event, at the point where the placement slot was inserted", and the events are "the
  level's `component`, its prop, default and handler hole runs in hole order, the next level's
  `component`". The engines do: the body check, the `maxComponentDepth` check, the slot insert
  (`new_component`, `place.rs:1803-1861`), then the prop, default and handler hole runs
  (`component_fragment`, `place.rs:1909-1953`), then the `component` event, the reload seed's
  lookup and the body (`start`, `place.rs:2370-2462`); `place.ts:1267-1359` and `:1579` are the
  same. So the slot is inserted after the depth check, and `component` comes after the level's
  hole runs. The spec delta has the same slip twice: "one `component` event at the point and site
  where its slot was created". A reader who builds to the text moves the event at which `maxFuel`
  fails and the order of a metered trace. The goldens would catch it, but D10 calls itself the
  statement of what must not move.
- **Recommendation:** Give the order as the code has it (per level: body check, depth check, hole
  runs, `component`, seed lookup, then the body position), say the slot is reserved after the
  first level's depth check, and in the spec say "at the point at which the placement slot's
  `component` event was charged". Say also that a build that fails between two levels leaves a
  slot with levels and no instance, which a drop must handle (a realized item whose content fails
  is dropped alone).
- **Fix:** *Building* now gives the engine's order per placement (resolve, `Made`, body check, depth check, insert/number/adopt, prop holes then defaults, emit table, then `start`: `component`, state defaults' run, seed and reload-state lookup, body position) and says the slot is reserved after level 0's depth check, each later level added after its own checks, so events are level 0's hole runs, its `component`, level 1's ... A build failing between levels leaves a slot with levels and no instance, which a drop handles. The D10 counting table, the spec's fold requirement, the Meter requirement and the chain scenario say "at the point at which the placement slot's `component` event was charged, after its prop runs".
- **Verification:** *Building* matches `component_fragment`, `new_component` and `start` (`place.rs:1803-1953`, `:2370-2462`) from the resolve on: `Made`, body check, depth check, insert, number, adopt, hole runs then defaults, emit table, `component`, state defaults, seed and reload state, body position. The spec's three places say "after its prop runs". What comes before the resolve is not stated (RF46).

### ✅ Verified - RF39 The root component and a descriptor in data are expanded placements, and D10 does not say whether they fold
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** The requirement D10 extends says a stateless root entrypoint and a descriptor in
  data are expanded placements, and the fold rule is stated for every expanded placement whose body
  holds one element. Both have no `Made` (`Component.made` is `None`, `place.rs:2530`, `:2596`), so
  "the level's `Made`", "rebuilt from the outermost level's `Made`" and the leaf match do not
  apply. The root's props are written by the host through `CellRef::Prop(child, i)`
  (`set_arguments`, `flush.rs:1933`), and `root_value` and `reset` tell the root component by
  `Kind::Component` with no `held` (`place.rs:2628`, `flush.rs:1960`). A descriptor's props are
  fixed cells and its `$env` entries are `carried`. If they fold, each of these needs a rule; if
  they do not, the rule needs the exception, and the census of every script whose root is a
  stateless component with an element body depends on the answer.
- **Recommendation:** Decide and state it. Simplest: a placement with no fragment (the root, a
  descriptor in data) keeps its slot. Add the bullet to both lists and a line to the "keeps its
  slot" scenario.
- **Fix:** Decided: they do not fold. D10 says a placement folds only when made from a fragment (`component_fragment`); a stateless root and a descriptor in data keep their slots (no `Made`, host-written props, fixed descriptor props; two placements per tree at most), and the placement their body makes folds by its own declaration. Added to the spec requirement, a new scenario, task 5.3 and 5.9, and open question 5 for the owner to confirm.
- **Verification:** Decided and stated in D10, the spec requirement, a scenario, tasks 5.3 and 5.9 and open question 5. The reasons given match the code (`Component.made` is `None` for both).

### ✅ Verified - RF40 The write barrier is per slot, so every write to a level copies the folded instance
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** Both engines copy a slot whole on its first write in a call: `Arc::make_mut`
  (`live.rs:716`) and `cloneSlot` (`live.ts:570`, which copies `made`, `plain`, `holes` and
  `entries` of an instance). Today a prop computation's record or a prop write copies the small
  placement slot. Folded, it copies the instance with its levels, value entries and holes. In Rust
  a selection runs 1,000 `selected` computations and each writes its record (`place.rs:573`), so
  it copies 1,000 instances where it copied 1,000 placements. In TypeScript the deferral avoids
  the write for the 998 rows that give the same value, so the cost shows on prop-heavy flushes
  that do change. D10's expected gains are TypeScript create and heap only.
- **Recommendation:** Add the selection and an update of every row's prop to task 5.11 for both
  runtimes (Rust has `steps` only through its own benches), and note in D10 that a level's records
  share the instance's copy.
- **Fix:** D10 gains *Copying a written slot*: levels are copied apart from the instance's own parts (Rust: each level behind its own `Arc`, shared by the slot's copy; TypeScript: `cloneSlot` copies the level list shallowly and a level on its first write), so a level's write copies the slot shell and that level, and a level's records are part of its copy. Task 5.11 measures a selection and an every-row prop update in Rust's benches and `steps.mjs`, before and after, with no regression beyond noise. A risk entry is added.
- **Verification:** The recommendation is met: task 5.11 measures a selection and an every-row prop update in both runtimes with no regression beyond noise, and D10 has the note and a risk entry. The mechanism D10 adds does not remove the cost it names, though (RF47).

### ✅ Verified - RF41 Open question 3 asks for a deferral the engine already has
- **Severity:** Medium
- **Confidence:** High that the deferral covers props; Medium on where the select time goes
- **Evidence:** `runsToSame` has a component case: `propRunsToSame` (`flush.ts:255-275`) defers a
  prop hole whose node is an exact read that gives the value held, and `static-reads.ts` takes a
  strict `eq` of two exact reads as exact (it is the `if row.id == selected` case the deferral was
  written for). Task 3.2 says so ("and for prop computations whose read is exact"), and part 7
  says the 1,000 `selected` computations already go "through the deferral". So
  `selected={row.id == selected}` is not run 1,000 times in TypeScript: it is checked 1,000 times
  at the write and charged. Open question 3 and D10's *Expected gains* ("Select … is 1,000
  `selected` prop runs, which the fold does not change") explain the 1.09 to 1.10x by a cost that
  is not there, so the recommended fix would change nothing, and gate 2's select row has no lever
  in section 5. What differs from the inline row is the check itself (`propRunsToSame` looks the
  props up with `propsOf` for each reader, where `entryRunsToSame` reads the instance), 1,000
  owed charges, and noise: React's own medians moved by up to 15% in those runs and the select
  script time is 15 ms.
- **Recommendation:** Withdraw open question 3 as written. Before the Mac run, profile a selection
  on both apps in the container and say where `RowView`'s extra time is; after the fold the reader
  is a level's computation, so write the level's case of `runsToSame` to cost what the entry's
  does. If select still misses 5%, D8 needs the owner's answer before the single re-gate, not
  after.
- **Fix:** D10's *Expected gains* now says the deferral already covers the prop (`propRunsToSame`, and `static-reads` takes `==` of two exact reads as exact), what actually differs from the inline row (the per-reader `propsOf` lookup, the owed charges, noise), and that the fold's only lever is a level's `runsToSame` case costing what a value entry's does (task 5.8). Open question 3 is withdrawn as written and replaced by the owner's question of what gate 2 asks of select if it stays near 1.09x, to be answered before the single re-gate (task 5.14). Task 5.11 profiles a selection on both apps in the container before the Mac run. The spec's selection scenario says "charge the 1,000 `selected` prop runs".
- **Verification:** `propRunsToSame` (`flush.ts:256-275`) is the component case of `runsToSame` and looks the holes up with `propsOf` per reader, as D10 now says. *Expected gains*, open question 3, tasks 5.8, 5.11 and 5.14 and the selection scenario ("charge") follow.

### ✅ Verified - RF42 The expected gains are plausible for time and borderline for the heap gate
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** Part 7 gives 1.21 KB per `RowView` row over inline in Node and 0.73 KB in
  Chromium. What the fold removes is most of it: the slot object and its lists, the second `Held`,
  the kept fragment, the plain entry beside the cell, and (with the derived `Made`) the `tr`'s own
  `Made` and its scope reference. What stays per row is the level, the outer `Made` with its
  creator reference, the alias source list, and the `selected` entry with its value, its reader
  list and a record of two cells: about 0.3 to 0.45 KB by the sizes part 7 reports, so D10's 0.3
  to 0.5 MB is fair and its low end is not. Gate 2 allows 5% of 5.85 MB, 0.29 MB per 1k rows in
  Chromium. D10's Chromium figure (0.2 to 0.35 MB) is the Node figure scaled by 0.73 / 1.21, so
  the gate sits inside the predicted range: nearer even odds than "likely". Two things D10 counts
  as free are not always: the shared empty held record applies only to a construction that
  captures nothing (a row whose `tr` makes a handler keeps a record with sources), and the `tr`'s
  `Made` is derived only if RF36 is settled. The time estimate (create 1.38x to 1.2 to 1.25x in
  Node) cannot be checked from part 7: what remains per row (alias resolution, the depth walk,
  the seed lookup, the outer fragment) was not measured apart.
- **Recommendation:** Say in D10 that the heap gate may miss by the `selected` entry alone, and
  what would be done then (the entry's record shared across rows of one shape is the only part
  left). Have task 5.11 report bytes per row by part, as part 7's third finding did.
- **Fix:** Expected gains rewritten: the per-row parts that stay are listed as the review gives them (level, level 0's `Made`, alias list, the `selected` entry with value, readers and a two-cell record, about 0.3 to 0.45 KB), the Chromium figure is said to be the Node one scaled, and the heap gate is called about even odds, possibly missing by the `selected` entry alone; the two conditional savings are named, and what would follow a miss (sharing the entry's record across rows, a further change put to the owner under D8). The time estimate is marked unmeasured in parts. Task 5.11 reports bytes per row by part.
- **Verification:** *Expected gains* states the parts that stay, the scaled Chromium figure, the even odds on the heap gate, the two conditional savings and what follows a miss; task 5.11 reports bytes per row by part.

### ✅ Verified - RF43 Folding changes native stack use, and an outcome decided by `maxStackBytes` is a diagnostic
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** The spec says folding "SHALL change no … diagnostic", and D10 says stack use falls
  and "is no count". Which limit a deep stateless nest meets first (`maxStackBytes`,
  `maxComponentDepth` or `maxInstanceDepth`), and which realized item "fails alone" under a stack
  budget, depend on the stack a placement uses. Part 2's deviation 6 records that `tree` fails at
  `maxStackBytes` under the runner's defaults; with less stack per `Tree` it may reach
  `maxComponentDepth` instead. Scripts that name `maxStackBytes` exist outside the two D10
  mentions (`session-audit/main.nx--Linked.nesting`).
- **Recommendation:** Except outcomes decided by `maxStackBytes` from the SHALL, as the stack
  budget already is host-defined, and list in task 5.7 the scripts and probes that reach it, with
  what each does after the fold.
- **Fix:** D10 *Counting*, the spec's fold requirement and the "Folding writes no golden again" scenario except outcomes decided by `maxStackBytes` (host-defined budget). Task 5.7 lists `tree`, `statefulTree`, `session-audit/main.nx--Linked.nesting` and any other script or probe naming it, with what each does after the fold, in *As built*. The proposal says so too.
- **Verification:** The exception is in D10 *Counting*, the spec requirement, the "Folding writes no golden again" scenario, the risk entry and the proposal; task 5.7 lists the scripts. One scenario still names `maxComponentDepth` without it (RF48).

### ✅ Verified - RF44 Spec format and clarity
- **Severity:** Low
- **Confidence:** High
- **Evidence:** The delta validates under `--strict`. (1) The fold is appended to the ADDED
  requirement "A stateless component is expanded where it is placed", whose first paragraph still
  says an expanded placement "SHALL be one slot of the live tree" and that a body of one
  construction "SHALL be held directly by the placement"; three paragraphs later a folded
  placement "SHALL be no slot". One requirement now contradicts itself and has eleven scenarios.
  (2) "No golden SHALL be written again", while task 5.6 edits the `census` of the ten
  `lean-live-tree` scripts that count placements; those files are the goldens. (3) `held` stays
  2,001 only if it counts held positions; the census doc says it counts slots "among the above".
  `specs/value-stream/README.md:105-110` lists the census keys and is in no task. (4) "Level" is
  both a folded placement and a unit of the component depth ("each level counts one", "each level
  a level"). (5) The stamps sentence says a level's entries are "layers of its instance's
  environment"; a level's own prop computations read the levels above and their own stamps, not
  their carried entries, and the order of one level's stamps and carried entries is not given.
  (6) The identity row gives every level "the `Item` and `Node` of its held position"; the
  outermost level has none when a leaf placed it (a component in an element's template, an item
  of a list), and its `Item` step is the leaf's. (7) D10 does not say which `Placed` kind a leaf
  holds for a folded placement, though `placed_len` and `refs` differ by kind (`place.ts:693`).
- **Recommendation:** Move the fold into its own ADDED requirement ("A stateless placement whose
  body is one element is folded into that element's instance") and reword the first paragraph of
  the old one ("one slot, unless folded"). Say "census keys of existing scripts are edited by
  hand; nothing is written from a runtime". Define `held` as positions. Use another word for one
  of the two levels. Fix (5) to (7) in place.
- **Fix:** (1) The fold is its own ADDED requirement, "A stateless placement whose body is one element is folded into that element's instance", with the fold scenarios moved there; the old requirement says "one slot of the live tree, unless it is folded". (2) Goldens: the spec, D10, the risk entry, the proposal and task 5.7 say batch, count, identity and render-once goldens are unchanged and `census` keys are edited by hand, with nothing written from a runtime. (3) `held` counts held positions (D10 *Census*, spec, task 5.6), and task 5.6 adds `folded` to `specs/value-stream/README.md`'s census keys. (4) D10 defines *level* as a folded placement only; the component depth is counted in steps (D10 table, spec). (5) The stamps sentence of the environment requirement now gives the slot's order: inside a level's body, its stamps then its carried entries, inside the levels above; a level's own computations read the layers above and its stamps, not its carried entries. (6) The identity row gives level 0 the `Item` or `Node` its placement slot had (the leaf's `Item` when a leaf placed it) and later levels their body `Node`, and names `creator_of`, `enclosing_instance` and `Build.placed`. (7) A leaf holds a folded placement as `Placed::Instance` (one item, one node), and readers asking for a placement (`carry_around`, the leaf match) also take an instance slot with levels.
- **Verification:** (1) to (5) and (7) are as the fix says; the layer order of (5) is the code's. (6) is half right: the row now gives a held position a `Node` step only, where the engine writes an `Item` and a `Node` (RF48).

### ✅ Verified - RF45 Cases with no scenario or script
- **Severity:** Low
- **Confidence:** High
- **Evidence:** The seven scenarios and task 5.9 cover the row, a handler, a reload below, a
  chain, an `if` body, a drop, self-recursion through a `div`, and a gain or loss of state. Not
  covered: a body that is a construction of its own component, and a two-declaration cycle (RF37);
  a folded placement held as a provide's body whose override changes, with a handler made in the
  body (RF35, RF36); a folded placement an element's template places, whose instance's around
  changes (`carry_around`); a stamped fragment of a folded component passed as content and placed
  under another provide; a folded placement whose props are evaluated whole (a spread), with one
  prop changing; a body that goes from one element to an `if`, and back, across a reload (the
  path and report must not move; only the gain of state is listed); a folded placement as the
  body of a realized item and as an item of a realized list (the rebuilt fragment); a stateless
  root and a descriptor (RF39); a level's default that reads an earlier prop. Most of the stateless
  components of `lean-live-tree` have an external component as their body (`Card`, `RowLabel`,
  `Gains`, `Badge`, `DateLabel`, `Greeter`), so the existing corpus and the stress roots reach
  the fold mainly through `RowView`, `Tree` and `Forward` over `Tag`.
- **Recommendation:** Add these to task 5.9 and give the stress roots one folded chain under a
  provide and one inside a realized item, so that task 5.10 compares something.
- **Fix:** Task 5.9 adds scripts for every listed case (self-construction and two-declaration cycle, a bodyless target, a folded placement under a changing provide with a handler and a template-placed component, `carry_around` through a template's instance, a stamped fragment placed under another provide, a whole evaluation, a default reading an earlier prop, element to `if` and back across reloads, realized item body and realized list item, a stateless root and a descriptor). The new spec requirement adds scenarios for the cycle, the bodyless target, root and descriptor, the provide change, the stamped fragment, the realized cases, the whole evaluation, the default and the reload round trip. Task 5.10 gives the stress roots a folded chain under a provide and one inside a realized item.
- **Verification:** Task 5.9 lists every case of the finding, the spec has a scenario for each but the `carry_around` case (which 5.9 holds), and task 5.10 adds the two stress roots.

### The open questions

- **2 (fold into an external component's instance).** Agree: not in this change. The mechanism is
  the same and the reader can tell an external tnode without the schema, so it can follow. Note
  the cost of waiting: in the corpus, and in apps whose primitives are external components, most
  stateless components do not fold.
- **3 (defer a prop that compares two exact reads).** The engine already does (RF41). The question
  to put to the owner is what gate 2 asks of the select row if it stays near 1.09x.
- **4 (fold into a stateful component's instance).** Agree: no. Beyond the reason given, a
  component instance's body is a block position of its own, so the level would have to sit
  between a slot and its state, and RF35's per-level sources would be needed on a second slot
  kind.
- **Not asked, and needed:** whether the root and a descriptor fold (RF39), and what the fallback
  bullet means for a chain (RF37).

### Summary

- RF35 (High) Watchers, sources and the around count are per slot; a level has no place in them.
- RF36 (High) The derived `Made`'s around is stated as the level above's; a body's is empty.
- RF37 (Medium) The rule is circular for cycles, the fallback is decided too late, and failing
  targets are not placed.
- RF38 (Medium) The stated building order is not the engine's (`component` follows the hole runs).
- RF39 (Medium) The root component and descriptors in data: fold or not is not stated.
- RF40 (Low) Every write to a level copies the folded instance, in both runtimes.
- RF41 (Medium) Open question 3 asks for a deferral that exists; select has no lever in section 5.
- RF42 (Low) Expected gains: time plausible, the heap gate about even.
- RF43 (Low) Outcomes decided by `maxStackBytes` can move.
- RF44 (Low) Spec format and clarity: a requirement that contradicts itself, census goldens,
  terms.
- RF45 (Low) Cases with no scenario or script.

## Verification of RF35 to RF45 (2026-12-13 05:13)

Verified at `59b129d`, by reading `design.md` D10, the `reactive-runtime` delta, `tasks.md` section
5 and `proposal.md` against both sessions (`crates/nx-ir-runtime/src/session` and
`runtime/typescript/src/session`). `openspec validate add-lean-live-tree --strict` passes. Nothing
was built or run beyond that, and nothing was changed in the tree but this file. The fixes are to
the text only; no engine code for D10 exists yet.

- Verified: RF35, RF36, RF37, RF38, RF39, RF40, RF41, RF42, RF43, RF44, RF45 (11).
- Reopened: none.
- New findings: RF46 (Medium), RF47 (Low), RF48 (Low).
- Not part of this loop: RF34 (fixed in `ef04fd9`, engine and corpus) is still to be verified, and
  task 4.3 (the gate run on the owner's Mac) is open.

## New Findings Discovered During 2026-12-13 05:13 Verification

### ✅ Verified - RF46 The instance depth is checked for every placed fragment, a component's too, and *Building* leaves that check out
- **Severity:** Medium
- **Confidence:** High on the code; Medium that an implementation following D10 alone gets it wrong
- **Evidence:** D10, *Building*, gives the order "per placement" as: resolve the target, make the
  `Made`, the body check, the `maxComponentDepth` check, insert. Both engines do two things
  before any of that, for every fragment, in `instantiate` (`place.rs:1264-1286`,
  `place.ts:993-1000`): look the stream up (`self.stream(…)`, which can fail), and check
  `depth(owner, true) >= max_instance_depth`. Only then does a component's fragment go to
  `component_fragment`. So a placement is itself checked against `maxInstanceDepth`, with its
  owner as the start of the count, and that check comes before the resolve error, the body check
  and the `maxComponentDepth` check. D10 says only that "the `maxInstanceDepth` check *of the
  instance* does not count the reserved slot as an instance above itself", and that level
  `k + 1` is added "after its own body and depth checks". For level `k + 1` of a chain the owner
  is the reserved slot, which is an instance slot: today the owner is placement slot `k`, which
  `depth(…, true)` does not count. An implementation that keeps `instantiate` as it is counts the
  reserved slot once for every inner level, so a chain placed one instance below the limit fails
  at `maxInstanceDepth` where it did not, and the two runtimes need not agree. No script reaches
  the instance limit through a chain (chains are new), so no golden would show it. The counting
  table's row ("unchanged: a level is no instance") does not settle it either.
- **Recommendation:** Start the order in *Building* with the stream lookup and the
  `maxInstanceDepth` check, as `instantiate` has them. Say that the reserved slot counts as no
  instance in any instance depth check made while it is being built (each inner level's and the
  instance's own), and as one instance for everything placed under it afterwards. Add to task 5.9
  a chain of two placed at the instance limit and one below it.
- **Fix:** D10 *Building* now starts with `instantiate`'s two steps (the stream lookup, which can
  fail, then the `maxInstanceDepth` check counting instance slots from the owner, the owner
  included, no component slot), for every level and the instance, before each resolve. It says
  which owner each check counts: level 0's from the slot's parent as today; each inner level's and
  the instance's from the reserved slot, counted as no instance whenever such a check is made (today
  their owner is a component slot, which the count skips); what is placed under the instance counts
  the reserved slot as one. So every check of a chain counts what level 0's counts, a chain fails
  at level 0's check before its resolve, as today, and no inner check can fail where level 0's
  passed. The counting table's `maxInstanceDepth` row says the same. The spec requirement gains the
  rule, and a scenario "A folded chain at the instance depth limit" (at the limit: fails at the
  outer placement's check, before resolve, prop runs or `component`; one below: builds, and a
  template instance in a hole of the `td` fails); tasks 5.3 and 5.9 carry both.
- **Self-check:** Checked by the fixer against `place.rs:1232-1287` (`depth`, `instantiate`),
  `place.ts:993-1004`, `component_fragment` (`place.rs:1864`) and `start`, whose body position is
  built with the component slot as owner; not independently verified.
- **Verification:** The general review's table (*The fixes of RF35 to RF48, as carried over*) checked this against `start` (`place.rs:2370`), `component_fragment` (`:1864`) and `depth(owner, true)` for every end slot kind, and `c1827ab` leaves the text in place: *Building* still starts with the stream lookup and the instance depth check, and the spec scenario "A folded chain at the instance depth limit" stands.

### ✅ Verified - RF47 Copying the levels apart does not remove the copy RF40 named
- **Severity:** Low
- **Confidence:** High
- **Evidence:** D10, *Copying a written slot*, says a level's write "would copy the instance with
  its holes, value entries and every level … So the levels are copied apart", and then "a level's
  write copies the slot's shell and that level". The slot is still copied on its first write
  (`Arc::make_mut` on the `Slot`, `live.rs:716`; `cloneSlot`, `live.ts:570`), and that copy is the
  instance's own record: `Instance` is cloned with `made`, `plain`, `holes` and `entries`
  (`live.rs:181-200`), and `cloneSlot` copies `made`, `plain`, `holes`, `entries` and the watchers
  (`live.ts:579-583`). So "the slot's shell" holds the holes and value entries the paragraph set
  out to spare. For the case RF40 measured, one level per row and 1,000 `selected` records
  written, the copy is the instance's own parts and the one level: exactly what it was before
  the levels were put apart. Putting them apart saves the other levels of a chain, and the levels
  when the instance's own part is written, nothing else. Task 5.11's rule (no regression beyond
  noise) stands and would show it, but D10 reads as if the design had dealt with it.
- **Recommendation:** Say what the shell is. Either hold the instance's own lists behind their own
  share as well (so a level's write copies a few references and the level), or say that a level's
  write copies the instance's own lists and that task 5.11 decides whether that is acceptable.
- **Fix:** D10 *Copying a written slot* now says what an instance slot's copy holds (Rust:
  `made`, `plain`, `holes`, `entries`, `held`, `realized`, `keyed`; TypeScript: `made`, `plain`,
  `holes`, `entries`, watchers), and that holding the levels apart alone saves nothing for one
  level per row. It takes the first option, as the recommended one: the slot is a shell (its own
  fields, the instance part's watchers, the list of level handles) over the instance's own parts
  behind one handle and each level behind its own (Rust `Arc`s; TypeScript copied on first write
  in the call, as a cell is). A level's write copies the shell, the handle list and that level; a
  write to the instance's parts copies no level. Every instance slot has this shape, so an
  unfolded instance's write copies the shell too, a few words more; task 5.11 stays the guard and
  now names the inline app as well as `RowView`. The risk entry and tasks 5.2 and 5.8 follow.
  Owner decision, if wanted: the alternative (accept the copy, 5.11 decides) is named as not taken.
- **Self-check:** Checked by the fixer against `live.rs:181-200` (`Instance`), `live.rs:716`
  (`get_mut`) and `cloneSlot` (`live.ts:570-590`); not independently verified.
- **Verification:** The shell over per-part handles is what D10 states for both runtimes, and it holds in Rust as the general review's table says (`get_mut` copies the shell, `Arc::make_mut` the one part). The TypeScript wording this fix used ("as a cell is") was wrong and is replaced under RF52, verified below.

### ✅ Verified - RF48 Small inaccuracies the rewrite left or brought
- **Severity:** Low
- **Confidence:** High
- **Evidence:** (1) Identity row (the fix of RF44, 6): "the `Item` of the leaf that placed it, or
  the `Node` of the held position it stands at". A held position writes both an `Item` (index 0,
  the slot's `ordinal`, the creator's path) and a `Node` (`identity.rs:172-181`), and the same
  for each later level and the instance. `ordinal` is per slot today: the placement slot has the
  one `number` gave it, and a slot held at a component's body has 0, since `number` counts only
  under a leaf (`flush.rs:1721`). Folded there is one slot and one `ordinal`, which is level 0's;
  the row does not say the inner steps keep 0. (2) The table's fragment row lists "the leaf match
  of a placement a leaf placed" among the readers of a rebuilt fragment, and says a rebuilt
  fragment has call depth 0 and no `deferred`. A placement a leaf placed has no `Held`: the leaf's
  item keeps the fragment (`carry_around` reads and writes it there, `flush.rs:1004-1030`), and
  that fragment may have a call depth and a `deferred` node. Only `Held.value` goes. (3) The
  fallback paragraph lists four forcings; there are six (equality's `place_output`, `eval.rs:1532`,
  and a read of markup content, `content.rs:285`). The conclusion holds. It also says a folded
  build that meets the fallback fails "as `build_position` already does": `build_position` makes a
  leaf there today, and its internal error is for another case; and the outer position of level 0
  keeps the fallback (it can have a `field` or a `result`), in which case the leaf places the
  folded slot. (4) The scenario "A self-construction and a cycle of two keep their slots" says
  each script SHALL fail naming `maxComponentDepth`; D10 says "or the stack", and part 2's
  deviation 6 has `tree` fail at `maxStackBytes` under the runner's defaults.
- **Recommendation:** (1) Write the row as `Item` and `Node` for a held position, the leaf's `Item`
  alone for a leaf's, and say each inner step's `ordinal` is 0 and level 0's is the slot's.
  (2) Limit the rebuilt fragment to `Held.value` and say a leaf's item keeps its own. (3) List
  the six forcings, say "fails with an internal error where an unfolded held position makes a
  leaf", and that the outer position keeps the fallback. (4) Give the scenario the options it
  needs (`maxStackBytes` raised, as `tree` runs) or the stack exception.
- **Fix:** (1) The identity row gives a leaf-placed level 0 the leaf's `Item` (index, data, the
  slot's `ordinal`, creator) and `Component`, a held one the construction's `Node`, an `Item`
  (index 0, no data, the slot's `ordinal`, creator) and `Component`; each inner level and the
  instance a `Node` and an `Item` with ordinal 0, and says the folded slot's one `ordinal` is level
  0's. (2) The fragment row is limited to `Held.value` (read by `block_values` and `block_value`),
  and says a leaf's item keeps its own fragment, call depth and `deferred` included, read by
  `carry_around` and matched through `kept_made`. (3) The fallback paragraph lists Rust's six
  forcings; TypeScript has five, since `runIfContent` reads markup content with no forcing (the
  earlier verification's "the same six" is not quite so). It says a folded build that meets the
  fallback at a level's body fails with an internal error where an unfolded held position makes a
  leaf, and that level 0's outer position keeps the fallback, the leaf then placing the folded
  slot. (4) The cycle scenario now runs with `maxStackBytes` raised to 128 MiB, as `tree` runs;
  task 5.9 says so.
- **Self-check:** Checked by the fixer against `identity.rs:168-260` (`path_within`: a held slot
  pushes `Item` then `Node` innermost first, so `Node`, `Item`, `Component` outermost first),
  `flush.rs:1721` (`number`), `items.rs:238,283`, `flush.rs:907` and `:1004-1030`, the forcing
  sites in both runtimes, and `build_position` (`lean.rs:103-175`); not independently verified.
- **Verification:** Checked in the general review's table against `path_within` (`identity.rs:168`) and still so after `c1827ab`: the identity row, the `Held.value` row (now pointing to *Which position a slot answers for*), the fallback paragraph (six forcings in Rust, five in TypeScript, no internal error) and the 128 MiB cycle scenario are in place.

## Spec review of the general D10

### Scope (spec amendment, `6b7d292`)

**Reviewed artifacts:** `design.md` D10 as rewritten for the general rule, with open questions 2
to 10; the `reactive-runtime` delta (the requirement "A stateless placement is a level on the slot
its body makes", its 25 scenarios, and the fold sentences in the modified requirements);
`tasks.md` section 5; the amendment paragraph of `proposal.md`.

**Read for feasibility (no engine code exists for D10):** the Rust session (`live.rs`, `lean.rs`,
`place.rs`, `flush.rs`, `engine.rs`, `tables.rs`, `identity.rs`, `reload.rs`, `dispatch.rs`,
`items.rs`) and, less deeply, the TypeScript session (`live.ts`, `journal.ts`, `flush.ts`,
`items.ts`, `identity.ts`, `place.ts`). `OPENSPEC_TELEMETRY=0 openspec validate
add-lean-live-tree --strict` passes. Nothing was built or run beyond that: every finding is from
reading, and none is reproduced. Nothing was changed in the tree but this file.

**Verdict.** The generalization holds. A block, a template instance and a stateful component
instance can each carry levels without moving an event, a count, a flush or drop order, an
identity step or a reload step, and the fixes of RF35 to RF48 were carried over correctly to every
end slot kind (below). One thing the first text never had to say is now missing: with a block or
a component instance as the end slot, one slot id stands for two positions whose answers differ
today (RF49). Read literally, D10 gives another value for a list of one row. That should be
settled in D10 before section 5 starts. The other findings are Low.

### The fixes of RF35 to RF48, as carried over

| Finding | Carried over correctly? |
| --- | --- |
| RF35 sources, watchers, around | Yes. Checked against `sources_of` (`live.rs:1155`), `environment_under` and `around_under` (`engine.rs:1967`, `:2039`) for each own part: a block's own computation and a provide's overrides start at the innermost level with around 0 (`component.body == Some(below)` holds there); an instance's and a component instance's own computations start at the slot with around 1; a data instance closes the layers; `whole` under a realized item makes the levels around. A provide block end is a source of its body and no source of its levels, so no level computation watches it |
| RF36 `Made` per level | Yes. A component instance held at a body has an empty around today (`around_under` breaks at the component whose body is the position), so deriving it is right; a record or union case keeps its stored `Made` because `fragment` stores `made_in` (`engine.rs:1291`) |
| RF37 decidable rule, fallback, failing targets | Yes. A folding declaration's body never constructs a declaration that keeps its slot (its walk is a suffix), so a chain never meets a kept slot below level 0. No block position is built inside a forcing |
| RF38, RF46 building order, instance depth | Yes. `start` (`place.rs:2370`) and `component_fragment` (`:1864`) give the order stated; a block end goes through no `instantiate`, and `depth(owner, true)` skips blocks and components today, so "a block or a component instance end counts as none" is what the engine counts |
| RF39 root and descriptor | Yes |
| RF40, RF47 copying | Yes in Rust. Imprecise for TypeScript (RF52) |
| RF41, RF42 select, gains | Yes for jfb. The shell's own bytes are not in the account (RF52) |
| RF43 `maxStackBytes` | Yes |
| RF44 terms | Yes: *end slot*, *own part*, *reserved*, *held position* are defined and used consistently |
| RF45 scenarios | Yes, with two that do not say what the engine does (RF54) |
| RF48 identity steps, `Held.value`, forcings | Yes. `path_within` (`identity.rs:168`) gives a body block its `Node` alone and a held slot `Node`, `Item`, then its kind step, as the row says |

### Does "no count moves" follow, by end slot kind?

| End slot | Events and counts | Flush and drop order | What needs a rule D10 does not give |
| --- | --- | --- | --- |
| template instance (element, external) | Yes: the first text's case | Yes | nothing new |
| template instance (record, union case) | Yes | Yes | nothing new: the stored `Made` and the closed layers are stated |
| stateful component instance | Yes: its `component`, state defaults, seed lookup and body position are built by the same calls; `depth` counts it and each level | Yes: `rerun` runs a component's held record and props before its body is visited | which `listed` a leaf or a parent reads for it (RF49) |
| if, for, sequence, provide block | Yes: the block is built by `new_block` and `fill` with its own sites, and its rerun works on its children only (`rerun_block`, `flush.rs:572`); `adjust` and `sink_of` already skip component slots on the way up | Yes | `listed`, and the values a realized list reads (RF49) |
| leaf block | Yes: its items are placed with the slot as owner, and `number` gives ordinals only under a leaf, as today | Yes | as for a block |
| empty block | Yes | Yes | nothing |
| reserved slot (a build that fails) | Yes | no drop ever sees it (RF50) | what a walk finds below the innermost level while its body is being built (RF50) |

Checked and found right as written: owners (`owner_of` stops at a body scope; a handler made in a
component instance's construction has the innermost level's body as its scope, one made in its
body has the instance's own), emit routing through each level's table, the environment a handler
runs in, state ownership (`patch` and `CellRef::State` name the slot with no level), reload
matching (`reload_state` asks `enclosing_instance`, which becomes a slot and a level), the
marks a level puts on the own part in the same visit (`Journaled::mark` does not mark the slot
again while `live.running` is that slot, and the own part's computations are taken after the
levels'), and that a level, its end slot and the slot's own part always live and die together, so
a `ScopeRef` stays alive exactly as long as it did.

### Findings

### ✅ Verified - RF49 One slot id now stands for two positions that answer differently, and D10 gives the rule only for a leaf's item
- **Severity:** Medium
- **Confidence:** High on the code; Medium that an implementation following D10 alone moves a value
- **Evidence:** Today a placement slot and the slot its body makes are two ids, and several
  functions answer by the kind of the slot they are given. Folded, both are one id, and with a
  block or a component instance as the own part the two answers differ. D10 says which answer a
  leaf's item takes (`Placed`, `placed_len`, `refs`, `refs_into`, the offset walk, `again_block`:
  "they read the block itself") and nothing for the other readers. Three cases:
  1. *`listed` at the outer position.* `listed_of` (`live.rs:939`; `listedOf`, `live.ts:1138`)
     gives a block its own `listed` and a held instance or component its `Held.listed`. A provide
     block, an if block, the root and a realized item read it for their content
     (`place.rs:290`, `:352`, `:2638`, `items.rs:1584`), and `compose` (`place.rs:1020`) writes one
     item as itself only when `listed` is false. With `if c { <Items items={xs} /> }` and `Items`
     a `for` body, the if block's `listed` is today the placement's `Held.listed`, which is false
     (its value is one fragment, `items_of`, `place.rs:690`). Folded, the content of the branch is
     a for block whose own `listed` is true. With one row, a value hole above writes the node
     today and a list of one node if `listed_of` answers by kind.
  2. *`listed` of a level's body, for a chain or a component instance end.* `refs` of
     `Placed::Component` (`place.rs:918`) composes the component's body, so it reads `listed_of`
     of the body's content. For a chain `Outer` over `Items` (a `for` body), or `Frame` over a
     stateful `Counter` whose body is a `for`, the body of the outer placement is a held slot
     today, whose `Held.listed` is false. D10's row ("for a component instance: its body's items,
     as today"; "for a block: they read the block itself") reads the component instance's own
     body block, or the block, whose `listed` is true. `refs` gives the value of a `LIST_SET`
     when one item replaces one (`flush.rs:1110`) and of a data field that holds the placement
     (`place.rs:1044`): one row is the node today, and a list of one node by D10's text. Only a
     single level on a block reads the block's flag today.
  3. *The values of a realized list.* `block_values` and `block_value` (`items.rs:235`, `:280`;
     `blockValues`, `items.ts:132`) ask `live.block(id)` first and take a held slot's
     `Held.value` only when the id is no block. A row body `<Items … />` is one value today, the
     `Items` fragment. Folded onto its for block, the same test descends into the block's rows
     and gives the rows' values: other items, other keys, another count. D10's fragment row names
     these two functions as readers of the rebuilt fragment but not that the block test must come
     second.

  The same question reaches every function that takes a slot or a scope and branches on its
  kind: `frame_of` fails with "A block is no scope." (`engine.rs:1857`) and `item_of` returns
  `None` for a block (`:1938`), where a level's scope on a block end is now a scope;
  `fail_item` asks `component(slot)` to learn whether a failed item's content held a component
  (`items.rs:1071`), which a placement slot answers yes today. Both runtimes have the same shape.
  No script in the corpus is known to reach cases 1 to 3 (chains are new, and they need a list of
  exactly one item), and task 5.9's scripts for a chain that ends at a block and for `Frame` over
  `Counter` do not ask for one row.
- **Recommendation:** State one rule in D10 and the requirement: *asked as the content of a
  position, a slot answers as what that position holds.* The outer position holds level 0: its
  `listed` is level 0's held record's (true when a leaf placed it, as `listed_of` gives a
  component with no `Held` today), its one value is level 0's fragment, and it is a placement to
  `carry_around` and the leaf match. The body position of level `k` holds level `k + 1` or the
  own part: its `listed` is that held record's when the position is held, and the block's own
  when the own part is a block and the position is not held. So `refs` of a leaf's item composes
  level 0's body, which reads the block's `listed` only when the slot has one level and a block
  end. Give the precedence for `block_values`, `block_value`, `listed_of`, `frame_of`, `item_of`
  and `fail_item` (a level first, then the own part's kind). Add to task 5.9: a chain of two that
  ends at a `for` with one row, placed by a leaf and replaced by another item; `Frame` over a
  stateful component whose body is a `for` with one row, the same; a folded `Items` held as the
  branch of an `if` in a value hole, with one row and with two; and a folded `Items` as a row
  body whose hole a realized list reads.
- **Fix:** D10 gains *Which position a slot answers for*: position 0 (the outer position) holds level 0, position `k + 1` (level `k`'s body) holds level `k + 1` or the own part, and a table gives, per kind of content (a held level, a leaf-placed level 0, a template instance, a component instance, a block), the `listed` flag, the one value of `block_values`/`block_value`, whether it is a placement (`carry_around`, the leaf match, `fail_item`) and the scope (`frame_of`, `item_of`). Every function that branches on a slot's kind tests a level first and the own part's kind second, and the position each caller asks is fixed (a parent asks position 0; a leaf's `Placed::Component` readers compose level 0's body, position 1; a held position composes the next). The four cases are worked through in the text. The `Held.value` and leaf rows of the table point to it, and the leaf row no longer says a component instance end reads its own body's items (it reads position 1, the instance as a held construction). Requirement: a paragraph that one slot id answers per position as the slot that filled it did. Scenario "A folded slot answers for the position it fills" (a chain `Outer` over `Items` and `Frame` over a stateful `List` with a `for` body placed by a leaf with one row and replaced; `Items` as an `if` branch in a value hole with one and two rows; `Items` as a row body read by a realized list). Task 5.2 lists the readers and the precedence; 5.9 adds the four scripts.
- **Verification:** The rule is right against both runtimes. `listed_of` (`live.rs:939`; `listedOf`, `live.ts:1138`) gives a held slot its `Held.listed`, which is false for every held construction (`items_of` sets it only for a `Value::Seq`, `place.rs:717`, and a held position's value is one fragment, `lean.rs:125-157`), and a for block its own flag, true for a list or a range (`loop_items`, `eval.rs:1964-1975`). `refs` of `Placed::Component` composes the component's body (`place.rs:918-928`), so position 1 is what a leaf's item reads; `block_refs` passes through a held component without reading `listed` (`place.rs:981`), so only the composed position's flag counts, as the table gives. `block_values` and `block_value` (`items.rs:235`, `:280`; `blockValues`, `blockValue`, `items.ts:132`, `:185`) are reached only through block positions, never for a leaf's item, so "not asked" is right, and a level before the block test gives one value per row. `frame_of` and `item_of` follow the reference's level. `len_of` is not in the list and needs no rule: it gives the same number at every position of a slot. The four worked cases are what the engine writes today. The requirement paragraph and tasks 5.2, 5.8 and 5.9 carry the rule. The scenario and the task 5.9 scripts for it do not quite reach the case and include one placement the rule answers the other way: RF55.

### ✅ Verified - RF50 No drop ever sees a reserved slot, and what a walk finds below a level whose body is being built is not stated
- **Severity:** Low
- **Confidence:** High for Rust, Medium for TypeScript (read less)
- **Evidence:** D10 (*Building*, last paragraph), the requirement ("A build that fails between
  levels SHALL leave a slot with levels and no own part, which a drop SHALL handle") and task 5.3
  say a drop handles a reserved slot "where the failure is caught, as a realized item whose
  content fails". Every caught failure is undone by putting a snapshot back, not by a drop:
  `guarded` (`items.rs:1013`; `items.ts:665`) restores the tree it copied before the step, and
  `fail_item` then drops the body the restored tree holds, which is whole (`visit_item`), or
  none (`rebuild_item` drops the old body before the guarded build). `realize_seeds` is the
  same, and the two other error matches in `items.rs` catch a `normalize`, which places nothing.
  Any other failure fails the whole call, which is rolled back. So the drop of a reserved slot
  is a requirement no program reaches and no test can show, and the scenario "A body that names
  a bodyless component" already says the rollback removes it. What does need a sentence is the
  time the slot is reserved: the body position of the innermost level is built while nothing is
  below it. Today the component names `PENDING` as its body (`place.rs:2408`, `lean.rs:116`), so
  `environment_under(Some(id), PENDING)` takes the carried entries and `around_under` takes no
  base, for the state defaults and for the held construction's run. D10 gives the body test as
  "level `k`'s body is level `k + 1`, or the own part for the innermost level", which has no
  answer while neither exists. A test that fails there gives the body's fragment the level's own
  around and drops its carried entries.
- **Recommendation:** Replace "a drop SHALL handle" with what holds: a reserved slot is removed
  by the rollback or the snapshot that undoes the failing step, and no drop, census, flush or
  reload walk meets one. Say that the innermost level's body is pending until the next level or
  the own part is built into the slot, and that the body test holds for a pending body, as it
  does for `PENDING` today. Drop the reserved case from *Dropping* and from task 5.3.
- **Fix:** D10 *Building*: a new *A pending body* paragraph (a level's body is pending until the next level or the own part is in the slot; the walks' body test holds for it as for `PENDING`; a reserved slot has exactly one pending level), and the drop clause is replaced by what holds: a reserved slot lasts only for the rest of the failing step, the rollback or the snapshot of `guarded`/`realize_seeds` removes it, and no drop, census, flush or reload walk meets one. The requirement says the same (pending body; no walk meets a reserved slot). Task 5.2 states the pending body; 5.3 drops "which a drop handles". *Dropping* had no reserved case to remove.
- **Verification:** `guarded` puts the tree back from its snapshot (`items.rs:1013-1060`; `items.ts:670`, `:690`), and `PENDING` is what a component names as its body during `start` (`place.rs:2408-2410`) and a parent during `run_held` (`lean.rs:116-124`); `environment_under` pushes the carried entries only where `component.body == Some(below)` (`engine.rs:1998`), so the pending body paragraph says what the walk needs. A level is added where its placement slot was inserted, so a body stops being pending at the same point as today. The requirement, *Building* and tasks 5.2 and 5.3 agree; *Dropping* has no reserved case.

### ✅ Verified - RF51 A level index is added to cell, scope and source references with no bound and no encoding
- **Severity:** Low
- **Confidence:** High on the code
- **Evidence:** D10 names a level's cells, scopes and sources by "the slot and the level's index".
  TypeScript packs a cell reference into one number, `(id * 0x10000 + index) * 8 + kind`
  (`live.ts:89`), a computation into `slot * 0x100000 + index` (`journal.ts:31`), and a source
  is a bare slot id; none has room for a level as written. The number of levels on one slot is
  bounded only by the number of stateless declarations and by `maxComponentDepth`, a host option
  of 32 bits (default 100), so a fixed field of a few bits is not safe without a rule. A
  `ScopeRef` gains a field in every fragment and handler value of both runtimes, and it is
  compared in `kept_made` and `sameScope`; in Rust `CellRef` grows from 12 to 16 bytes in every
  record's `cells`. None of this is in *Expected gains* or in task 5.2 or 5.8.
- **Recommendation:** Say how each reference names a level. One way that keeps the packings: a
  slot's level cells are numbered through the levels, as D10 already numbers its computations,
  which is stable because levels are only added while the slot is built. Otherwise give the bit
  layout, the bound it implies for slots and levels, and what happens past it.
- **Fix:** D10 gains *References to a level*: `ScopeRef.level` (Rust `u16` in the padding, 12 bytes kept; TypeScript a field, `-1` for the own part; compared in `kept_made`/`sameScope`); a new cell kind `Level(slot, n)` (Rust `CellRef::Level(Id, u32)`, still 12 bytes; TypeScript `CellKind.level = 7`, the free kind value, `n` in the 16-bit index field), numbered through the levels (level 0's captures, then each level's prop entries, aliases skipped), each level storing its first number; level computations from `LEVEL = 0x80000` so own part indices stay today's (metered/debug assertion below it); sources as Rust `Source { id, level: u16 }` and TypeScript `slot * 0x10000 + (level + 1)` (exact, below 2^50). Bounds per slot: `0xFFFE` levels, `0x10000` level cells, `0x80000` level computations, the same in both runtimes. Past one: the whole chain is tested before level 0 reserves its slot (everything is known there: the walk, the declarations, the tnodes, level 0's captures); the outer placement keeps its slot (a fourth keep case) and the placement its body makes is tested as a chain of its own, so a kept slot is never an own part. Requirement, census text, open question 10, *Expected gains* (the added bytes), proposal, tasks 5.2, 5.3, 5.8 and a bound scenario with a test-only lowered bound.
- **Verification:** The encodings fit. Rust: `ScopeRef { id: u32, generation: u32, body: bool }` (`value.rs:99`) is 12 bytes with 3 of padding, so a `u16` after `body` keeps 12; `CellRef` (`live.rs:39`) is a 4-byte tag and at most two `u32`, so `Level(Id, u32)` keeps 12; `Comp.sources` is `Vec<Id>` (`live.rs:104`), so 8 bytes for 4 per source is right. TypeScript: `CellKind` holds 0 to 6 (`live.ts:73`) and the kind is `cell % 8`, so 7 is free and unused; the index field is `% 0x10000` (`live.ts:95`); `compRef` is `slot * 0x100000 + index` with no check anywhere (`journal.ts:29-41`); a slot id below 2^34 keeps the cell packing exact, and `slot * 0x10000 + level + 1` is far below 2^53. `LEVEL = 0x80000` halves nothing a program approaches: an own part's indices are a template's hole computations, its value entries and one held record (`plain.length + entries.length`, `live.ts:1185`), a component's props and one held record, or 1 plus a provide's entries, all fixed by the program text and nowhere near 524,288; the marks are hash maps keyed by the reference (`tables.rs:189-193`), so a sparse index costs nothing, and the order of the indices is not seen (the readers of a written cell are marked or deferred in ascending order, but the flush visits by tree order and a deferred run only adds to a count, `flush.ts:76-90`, `:282-295`). The bound test is decidable where D10 puts it: the walk is static, and a chain built is never longer than its walk. The fourth keep case, the census text, open question 10, the proposal and the scenario with a lowered bound agree. Three things the new text leaves open are RF56 and RF57.

### ✅ Verified - RF52 Copying a written slot: the TypeScript account is imprecise, and the shell's own cost is not counted
- **Severity:** Low
- **Confidence:** High
- **Evidence:** (1) "a level, or the own part, is copied on its first write in the call, as a cell
  is, with the call's generation". A cell has no generation and is not copied on its own write:
  `cloneSlot` copies every cell with its slot (`live.ts:570-590`), and the barrier is the slot's
  `generation` (`writable`, `live.ts:903`). So each level and each own part needs a generation
  of its own and a barrier of its own, and every site that writes `made`, `plain`, `holes` or
  `entries` after `writableInstance(id)` must go through it. Nothing but the types holds that; a
  write that skips it corrupts the snapshot a failed step or an undo puts back, silently.
  `session-api.test.mjs:1016` lints that `writable` is the one way in and counts its copies; task
  5.8 does not extend it. (2) *Expected gains* counts what a `RowView` row loses and not what
  every slot gains: in TypeScript an object for each instance's and component's own part, a
  level list field and a generation per part, on the inline app too. That is small against the
  0.29 MB the heap gate allows, but D10 puts that gate at about even odds, and the inline app's
  heap is reported against React's. (3) Open question 9 asks about blocks. In TypeScript a
  block's content is replaced whole and its copy is a spread of its fields, as D10 says, so a
  level on a for block of 1,000 rows never copies the rows there; the question is Rust's alone.
  In Rust a `Block`, `Instance` and `Component` are already boxed inside the slot
  (`Kind`, `live.rs:435`), so the handle costs two reference counts and the level list's header
  per slot, no allocation. (4) The test-only copy probes (`Copies.slot_pages` in Rust, `slotCopy`
  and `pageCopy` in TypeScript) will move with the slot ids and the new copies; "no count moves"
  does not cover them, and task 5.7 does not say so. (5) Journal, undo and hot reload are
  otherwise sound with per-part copies: Rust restores a clone of the page table and
  `Arc::make_mut` cannot write a shared part; TypeScript's `snapshot` and `restore` only change
  which generation may write in place, which holds part by part once each part has its own.
- **Recommendation:** Reword (1) and add to task 5.8 the part barriers, the lint for them, and a
  metered or test build that freezes the parts of a snapshot so a write past a barrier throws.
  Add the shell's bytes per slot to task 5.11's report for both apps. Say in task 5.7 that the
  copy probes may be re-pinned. Answer open question 9 per runtime (below).
- **Fix:** *Copying a written slot* rewritten for TypeScript: today's barrier is the slot's (`writable`, `cloneSlot` copies cells with the slot; a cell has no generation); folded, each level and each instance's or component instance's own part has a `generation`, `writableLevel(id, k)` and `writableOwn(id)` make the shell writable and then copy the part, a cell is copied with the part that holds it, every write site moves to the part barriers, a block's own part stays the spread, the `session-api.test.mjs` lint is extended to the part barriers and counts their copies, and the metered build freezes a snapshot's parts so a skipped barrier throws. A new paragraph counts the shell's own bytes per runtime (inline app too) and says the copy probes (`Copies.slot_pages`, `slotCopy`, `pageCopy`) may be pinned again. Open question 9 answered per runtime. Tasks: 5.8 (part generations, barriers, lint, frozen parts), 5.11 (shell bytes per slot, both apps, both runtimes), 5.7 (copy probes re-pinned with reasons).
- **Verification:** The TypeScript account is now the code's: `writable` is the one barrier and compares the slot's `generation` (`live.ts:903-915`), `cloneSlot` copies cells, `made`, `plain`, `holes` and `entries` with the slot (`live.ts:570-590`), and a cell write goes through `writable(id)` (`#cellW`, `live.ts:1027-1035`). Part generations are sound with `snapshot` and `restore`: a snapshot is a fork with a generation of its own and the tree goes on under a new one (`live.ts:690-697`), so a part the snapshot keeps is never the tree's generation again, before or after a `restore` (`:703-706`). That also makes the frozen parts of the metered build safe: a frozen part is always copied before it is written. The lint that exists is as the fix says (`session-api.test.mjs:980-1021`). The shell's bytes, the copy probes and open question 9 per runtime are in D10 and in tasks 5.7, 5.8 and 5.11; `Kind` boxes `Block`, `Instance` and `Component` (`live.rs:435-442`).

### ✅ Verified - RF53 The lists that name every component by path must list levels, and nothing says so
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `states` (`identity.rs:286`; `identity.ts:282`) walks every slot id and takes the
  component slots; `reload_states` (`identity.rs:497`) pushes one entry per component slot in
  tree order. Both list stateless placements today, with no state: the identity goldens hold
  `"Cards#0/Card#0", []` under `instances` and a key for it under `states`
  (`specs/value-stream/identity/lean-live-tree.json`). D10 says the paths and the goldens are
  unchanged and gives the steps, but not that these two lists, and the seed map of the rebuild
  model built from `states`, hold an entry per level. An implementation that enumerates slots
  loses every folded entry; task 5.7 would show it, as a golden that moved.
- **Recommendation:** One sentence in D10 (*Journal, undo and reload* or the identity row) and in
  task 5.5: every enumeration of component instances by path lists each level as an entry with no
  state, at the place in tree order its placement slot had.
- **Fix:** D10 *Journal, undo and reload* gains a bullet: `states`, `reload_states`/`reloadStates` and the rebuild model's seed map list each level as an entry with no state, outermost first, at the place in tree order its placement slot had, then a component instance own part, so the identity goldens (`"Cards#0/Card#0", []`) and reload entries are unchanged. Requirement sentence, scenario "Enumerations by path list every level", task 5.5 and a 5.9 script.
- **Verification:** `states` (`identity.rs:286-301`; `identity.ts:282`) takes every component slot and gives a map by path, `reload_states` (`identity.rs:497`; `reloadStates`, `identity.ts:369`) walks the tree in order, and the rebuild's seeds are built from the states (`reload.ts:388-394`). The identity golden holds `Cards#0/Card#0` entries with no state. The bullet in *Journal, undo and reload*, the requirement sentence, the scenario and tasks 5.5 and 5.9 say what is needed. (For `states` the order is no part of the result, since it is a map; that is harmless.)

### ✅ Verified - RF54 Small inaccuracies in the scenarios and tasks
- **Severity:** Low
- **Confidence:** High
- **Evidence:** (1) "A provide's change around a folded placement marks only its own level" ends:
  "with `Maybe` in place of `RowView`, its if block's condition SHALL be checked and not run".
  `Maybe`'s condition is `shown`, a prop. It reads no environment value, so it is no watcher of
  any source (`record` computes sources only for a record that reads or captures the
  environment, `live.rs:1255`) and is neither checked nor run. A condition that does read
  `env.colorMode` is marked `Check` and then runs, since its input no longer holds
  (`take_mark`). What the line means to pin is that a block's own computation has around 0, so
  it is never marked `Run` for having captured. (2) Task 5.9 writes the new scripts' goldens
  from the folded engine and then checks them "with the fold switched off"; each script carries
  its `census`, which differs by the fold, and the task does not except it. Under the general
  rule that comparison is the only evidence for the new end kinds, so the switch (or writing
  the goldens at the commit of 5.1 first) should not be an alternative left open. (3) D10's
  *empty body* is a body that makes no item. A declaration with no body is another thing: it
  fails with `nx-ir-component` (`new_component`, `place.rs:1813`). The scenario is right; the
  decision's first sentence could say so. (4) The scenario "A body that names a bodyless
  component fails where it failed" uses an abstract `Missing`; both are covered by the
  requirement, but the title and the body should agree.
- **Recommendation:** (1) Give the `Maybe` variant a condition that reads the override and say
  it is marked as a reader, not as a capturer; or drop the line. (2) Say the census keys are
  excepted, and make the fold-off comparison a required step. (3), (4) Reword.
- **Fix:** (1) The provide scenario's last line now uses a folded `Dark` whose `if` condition reads `env.colorMode`: marked as a reader of the changed entry, never to run for having captured (a block's own computation has around 0 at its level); task 5.9's line changed to match. (2) Task 5.9 makes the comparison required and fixes its order: the new scripts and goldens are written at the commit of 5.1 with the unfolded engine (task 5.1 says so too), and after the fold only their `census` keys are edited by hand; the lowered-bound script is compared with the bound off, census keys excepted. (3) D10's *An empty body* now says first that it is a body node that makes no item, not a declaration with no body (which fails with `nx-ir-component` in `new_component`). (4) The scenario is retitled "A body that names an abstract component fails where it failed".
- **Verification:** (1) The `Dark` line is right: the condition reads `env.colorMode`, so it is a reader of the changed entry, and a block's own computation captures nothing and has around 0. Both marks end in one run of the condition, so a script sees the same counts either way; the line pins the mark, which only a unit test of the marks can show. (2) Task 5.9 now requires the comparison and fixes its order (goldens at the commit of 5.1 with the unfolded engine, then only `census` keys by hand), and 5.1 says so. (3) *An empty body* is told from a declaration with no body, which fails in `new_component` (`place.rs:1813-1818`). (4) The scenario's title and body agree.

### The open questions

- **6 (an empty body).** Agree. The block exists today, writes nothing and counts nothing; a
  kept slot would be the only body shape with an exception. The level on it still has its
  sources, watchers and props, which is all a level is.
- **7 (the fallback at a level's body).** Agree. It cannot be met, and under the general rule
  the leaf it would make is an end slot like any leaf, so no rule and no internal error is
  needed. The outer position of level 0 keeps today's fallback.
- **8 (a declaration in front of a cycle).** Agree: no. Folding `A` onto `B`'s kept slot would
  make a placement slot a fourth kind of end slot, for programs that only ever fail.
- **9 (the shell on every block).** Agree for Rust, where it is nearly free (RF52, 3) and gives
  one shape. For TypeScript the question does not arise for blocks; there the cost is on
  instances and component instances, and it is heap, not time. Task 5.11 should report bytes
  per slot for the inline app before and after, not only the flush of many leaf blocks.
- **10 (the `placements` key).** Agree: keep the key and its meaning. `placements`, `folded`
  and `components` together still count every component placed.

### Summary

- RF49 (Medium) One slot id stands for two positions: `listed` and the values a realized list
  reads differ for a block or component instance end, and D10's text moves a list of one row.
- RF50 (Low) No drop ever sees a reserved slot; the pending body of the innermost level is not
  stated.
- RF51 (Low) The level index in cell, scope and source references has no bound and no encoding.
- RF52 (Low) Copying: "as a cell is" is not how TypeScript copies; part barriers, the shell's
  bytes and the copy probes are not in the tasks.
- RF53 (Low) `states`, `reload_states` and the seed map must list levels as entries.
- RF54 (Low) The `Maybe` line of the provide scenario, the fold-off check of task 5.9, and two
  wordings.

## Verification of RF49 to RF54 (2026-12-13 06:27)

**Checked:** the fixes of `c1827ab` in `design.md` D10 (*Which position a slot answers for*,
*References to a level*, *A pending body*, *Copying a written slot*, the new bullet of *Journal,
undo and reload*, the fourth keep case, open questions 9 and 10, *Expected gains*), the
`reactive-runtime` delta (the requirement's new paragraphs and the scenarios added or changed),
`tasks.md` section 5 and the proposal's paragraph. Each claim about the engine was read against
the Rust session (`live.rs`, `items.rs`, `place.rs`, `lean.rs`, `flush.rs`, `engine.rs`,
`tables.rs`, `identity.rs`, `value.rs`, `eval.rs`) and the TypeScript session (`live.ts`,
`journal.ts`, `items.ts`, `flush.ts`, `place.ts`, `identity.ts`, `reload.ts`,
`session-api.test.mjs`). `OPENSPEC_TELEMETRY=0 openspec validate add-lean-live-tree --strict`
passes. Nothing was built or run beyond that, and nothing was changed in the tree but this file.

- Verified as fixed: 6 (RF49, RF50, RF51, RF52, RF53, RF54).
- Also closed: RF46, RF47 and RF48, which the general review had checked as carried over and
  which `c1827ab` leaves in place (RF47's TypeScript wording is replaced under RF52).
- Reopened: none.
- New findings: RF55 (Low), RF56 (Low), RF57 (Low). None blocks section 5; RF55 should be
  settled before the scripts of task 5.9 are written at the commit of 5.1, since their goldens
  come from the unfolded engine and a script that misses the case passes without showing it.
- Not part of this loop: RF34 (engine and corpus, fixed in `ef04fd9`) is still to be verified.

## New Findings Discovered During 2026-12-13 06:27 Verification

### ✅ Verified - RF55 The scenario and scripts for RF49 include a placement the rule answers the other way, and do not say which item is the placement
- **Severity:** Low
- **Confidence:** High on the code
- **Evidence:** The scenario "A folded slot answers for the position it fills" reads: `Items`,
  `Outer` and `Frame` "are each placed by a leaf … with one row, and the leaf's item is then
  replaced by another item", and "each replacement SHALL write … the placement's one node as the
  item and not a list of one node". Two things are off.
  1. *`Items` alone is among "each".* For `Outer` over `Items` and for `Frame` over a stateful
     component the composed position is held, `listed` false, and one row is the node. For
     `Items` placed alone by a leaf, `refs` composes the for block itself (`place.rs:918-928`,
     `:1020-1028`), whose `listed` is true for a list (`eval.rs:1973`), so one row is a list of
     one node today. D10's worked text says exactly that ("a leaf that placed `Items` alone reads
     position 1, which is the for block, whose own `listed` (true) is what it read"). Read as
     written, the scenario requires the opposite for `Items`. The fix note in RF49 names only the
     two chains, so the sentence is meant for two placements and lists three.
  2. *Which item replaces which.* The value of a `LIST_SET` is `refs` of the item that comes in
     (`Change::Set { value: self.refs(&placed) }`, `flush.rs:1107-1110`; a new leaf's value is
     flattened by `block_refs` and never reads the placement's `listed`). So the case is reached
     only when the folded placement is the item that replaces another item of one node. "The
     leaf's item is then replaced by another item" reads as the placement going out, and then
     the op holds the other item's value and nothing of RF49 is shown. Task 5.9 has the same
     words ("placed by a leaf whose item is then replaced by another item"). "A value hole that
     holds the placement" also reads as a hole whose node is the construction, which is a held
     position and no leaf; a leaf places a fragment that arrives as a value (a prop, a binding,
     an item of a list).

  Since task 5.9 takes these goldens from the unfolded engine, a script that follows the words
  passes before and after the fold and pins nothing. My recommendation in RF49 had the same
  loose wording.
- **Recommendation:** In the scenario and in task 5.9: the fragment reaches the hole as a value;
  the leaf first holds some other item of one node, and the item that replaces it is the folded
  placement with one row (or a second placement of the same component from another site, so that
  it is not kept); the op's value is the node for `Outer` over `Items` and for `Frame` over the
  stateful component. Either leave `Items` alone out of that sentence or give it as the contrast:
  its value there is a list of one node, as with the placement slot. The other reader of `refs`,
  a data record's field that holds the placement (`create`, `place.rs:1044`), would make a second
  script that needs no replacement.
- **Fix:** The scenario "A folded slot answers for the position it fills" now says how the leaf is reached and which item is the placement: the fragment reaches a hole as a value (a prop of the enclosing component, so the hole is a leaf and no held position; the parenthetical "a value hole that holds the placement" is gone), the leaf first holds another item of one node (`<b>none</b>`), and an event replaces it with the placement made with one row, so the `LIST_SET`'s value is the incoming placement's. The node is required for `Outer` and `Frame` only; `Items` alone is an `AND` of its own, as the contrast, whose value is a list of one node as the placement slot's body block gave. A second `AND` adds the other reader of `refs`: a data record placed by a leaf whose field holds `Outer` with one row, whose `CREATE` holds the node. Task 5.9's scripts say the same (with the code references) and list the record script. Self-checked by the fixer: `Change::Set { value: self.refs(&placed) }` is the incoming item (`flush.rs:1105-1110`, `placed` from `place_item` of the new value, reached only when `same` is false, so the old `<b>` item and the placement differ); `refs` of `Placed::Component` composes the body (`place.rs:917-928`) and `compose` gives a list for one item only when `block_listed` is true (`place.rs:1020-1028`), so `Items` alone is a list of one node and the two chains the node by D10's table (position 1 held, `listed` false); `create` maps each field through `refs` (`place.rs:1044-1050`) and a record placed by `data` is created when a field is not inline (`place.rs:1087-1092`), so the record script reaches the same reader with no replacement.
- **Verification:** The scenario and task 5.9 now say how the leaf is reached (the fragment arrives as a prop, so the hole is a leaf), which item comes in (the placement replaces `<b>none</b>`), and require the node for `Outer` and `Frame` only. Read against `flush.rs:1104-1110` (`Change::Set { value: self.refs(&placed) }` of the incoming item), `place.rs:917-928` and `:1018-1028`. Probed on the unfolded TypeScript engine with a program of these components: for `Outer` over `Items` and for `Frame` over a stateful `List`, the replacement writes `listSet` of the `div`'s children at position 1 with the one node; the record script writes `create` with the field as the node and no list. The `Items`-alone contrast is true of the engine and is not a batch a decoder accepts: RF68.

### ✅ Verified - RF56 A slot's computations are now two index ranges, and `computations(id)` is a count that two loops trust
- **Severity:** Low
- **Confidence:** High on the code
- **Evidence:** *References to a level* numbers a level's computations from `LEVEL = 0x80000`
  and the own part's from 0, and says "`computations()` and the marks still list the levels'
  first, then the own part's". `computations(id)` returns a count (`live.rs:1129`;
  `live.ts:1182`), and its callers loop `0..count`: `Marks::holds` and `clear_slot`
  (`tables.rs:213-217`, `:795-803`) and the two loops of `journal.ts` (`:473`, `:658`). With the
  count as it is, neither loop reaches an index from `LEVEL` up. `clear_slot` is the one that
  matters: it clears the marks of a slot about to be freed "so that a slot that takes the id
  later inherits nothing", and a level's mark left behind would be taken by the next slot with
  that id and a level, as a run nobody asked for. *Flushing* still says the marks "index the
  levels' computations and then the own part's in that order", which was written when the
  indices were contiguous and now reads against "the index is a name, not the order". Nothing
  observable depends on the order of the indices (the verification of RF51), so this is only
  about enumerating them.
- **Recommendation:** Say in *References to a level* that a slot's computations are enumerated
  as two ranges (the levels' from `LEVEL`, by the level count each level stores, then the own
  part's from 0), name `Marks::holds`, `clear_slot` and the TypeScript loops in tasks 5.4 and
  5.8, and reword the sentence of *Flushing* to "list" for "index". A script in task 5.9 that
  frees a folded slot with a marked level computation and places another folded slot in the same
  call would show a mark left behind.
- **Fix:** D10's *References to a level* gains *Enumerating a slot's computations*: a slot's computations are two index ranges, the levels' from `LEVEL` (each level stores its first index and the slot the total) and the own part's from 0; `computations(id)` returns the two counts (Rust `Computations { own, levels }`, TypeScript `ownComputations(id)` and `levelComputations(id)` on `MarkedTree`), never one count, and every loop that walks a slot's computations walks both, by name `Marks::holds` and `clear_slot` (`tables.rs:213`, `:795`) and `holdsMark` and `clearSlot` (`journal.ts:469`, `:655`, the latter clearing mark and deferral), so `clear_slot` leaves no level mark for the next slot with the id. The *Computations* bullet no longer says the marks list the levels first, and *Flushing*'s sentence now says the order is one of running, not of indices, and points to the new bullet. The requirement says that dropping the end slot clears the mark of every computation of the slot, its levels' and its own part's. Tasks 5.2 (`Live::computations` returns the pair), 5.4 (the two Rust loops), 5.8 (the two TypeScript loops and the `MarkedTree` methods) and 5.9 (a script that drops a folded `Badge` with a marked prop computation and places another folded `Badge` that takes the freed id in the same flush), and a scenario "A freed slot leaves no level mark behind". Self-checked by the fixer: the four loops are the only callers of `Live::computations`/`live.computations` in either runtime (a grep of both trees finds no other; `place.rs:1899` is `Holes::computations`, another function); each loops `0..count` (`tables.rs:215`, `:799`; `journal.ts:473-478`, `:658-662`); `free_slot` calls `clear_slot` before `remove` (`flush.rs:164-168`), and both runtimes reuse a freed id last in, first out (`live.rs:808` with the pop at `:773`; `live.ts:963`, `:983`), so the scenario's second `Badge` can take the id in the same flush.
- **Verification:** *Enumerating a slot's computations* is in D10, the requirement and tasks 5.2, 5.4, 5.8 and 5.9. The four loops are the only callers of `computations(id)` in either runtime (`tables.rs:215`, `:799`; `journal.ts:473`, `:658`; `engine.rs:573` and `place.rs:1899` are `PropHoles::computations`), each loops `0..count`, and `clearSlot` clears mark and deferral per index (`journal.ts:661`). *Flushing* now calls the order one of running. The scenario is reachable: the dropped slot's prop computation is marked by the write before the `if` above it runs.

### ✅ Verified - RF57 Small points in the new text
- **Severity:** Low
- **Confidence:** High for (1) to (3), Medium for (4)
- **Evidence:** (1) The requirement's keep sentence now ends "…and the test SHALL never be made
  inside a chain. The placement their body makes SHALL fold or not by its own declaration."
  "Their" was the root's and the descriptor's and now follows the bound case, for which the
  sentence before says something else (tested again as a chain, so not by its declaration
  alone). D10's *Which placements fold* still opens "Every expanded placement made from a
  fragment … folds, except a placement of a declaration on a cycle", three lines above the list
  of four cases. (2) The bound test is made for every placement of a folding declaration, the
  1,000 rows of `RowView` among them, and D10 says only that the chain "is known" there. All of
  it but level 0's part is fixed per declaration; if the sums of a declaration's suffix (levels,
  prop entries, computations of the body constructions) are not stored with its fold, the test
  walks the chain once per row. Task 5.3 does not say where the sums come from. (3) An own part
  with `LEVEL` computations or more is caught by an assertion of the metered build and a debug
  assertion in Rust only. Rust's index is a `u32` today, so this is a new bound there, and in a
  release build passing it would name a level's computation with no error. An own part's count
  is fixed by the program (a template's holes and entries, a declaration's props, a provide's
  entries), so it can be refused once, when the program is prepared, in every build. No program
  comes near it. (4) TypeScript's packed source, `slot * 0x10000 + (level + 1)`, is no small
  integer from slot 16,384 on in Chromium (31-bit), where a bare slot id is one up to 2^30. A
  `sources` list then holds doubles, 8 bytes an element for 4. `compRef` and `cellRef` have long
  been past that range, and the jfb pages of 1,000 rows stay below it, so the heap gate is not
  touched; *Expected gains* counts Rust's 4 bytes per source and nothing for TypeScript.
- **Recommendation:** (1) Reword both sentences: the placement a kept slot's body makes folds by
  its own declaration and its own bound test. (2) Say in D10 and task 5.3 that the per-declaration
  sums are computed with the fold, so the test at a placement is a few additions. (3) Check the
  own part's bound when the program is prepared, or say why an assertion is enough. (4) Add the
  sources of the larger pages to task 5.11's report, or note the cost in *Expected gains*.
- **Fix:** (1) The requirement's keep paragraph is rewritten: the placement that the body of a kept slot makes (a stateless root's, a descriptor's, or the outer placement's past a bound) folds or not by its own declaration and, when it folds, by its own bound test as the outer placement of its own chain. D10's *Which placements fold* now opens with the exceptions (a declaration that keeps its slot, on a cycle or with an end past `LEVEL`, and the outer placement of a chain past a bound) and points to the four cases; the paragraph after the cases and open question 5 say the same as the requirement. (2) D10 and task 5.3: each folding declaration stores, with its fold at prepare, the sums over its walk from itself on (levels, prop entries of every level, computations of every level after the first, from the body nodes); the test at a placement adds level 0's captures and its site's computations to them and compares with the three bounds, walking no chain, and a kept slot's body placement uses its own declaration's sums, the suffix's. The requirement says the test is decided from these sums. (3) The own part's `LEVEL` bound is a rule decided at prepare, in every build: a declaration whose walk ends at an own part with `LEVEL` computations or more (counted from the end's tnode or construction: a template instance's holes, entries and held record, a component instance's prop computations and held record, a block's one computation or 1 plus a provide's entries) keeps its slot, so no program fails for it and only a slot with no levels holds such an own part; the metered and debug assertions stay as a check of the rule. A requirement paragraph, D10 (*Which placements fold*, *Computations*), the census text, open question 10, the proposal and tasks 5.2, 5.3 and 5.6 carry it. (4) TypeScript's packed source is now `slot * 0x100 + (level + 1)`, a small integer while the slot id is below 2^22 (31-bit small integers in Chromium), so `sources` keeps 4 bytes an element; the level bound becomes `0xFF` per slot in both runtimes (requirement, D10, task 5.3), which a chain reaches only with `maxComponentDepth` raised past its default of 100, since every level is a component step. Past 2^22 slot ids the number is still exact (below 2^42) and costs 8 bytes an element, which D10 states and accepts; *Expected gains* says the TypeScript source adds nothing below that. Self-checked by the fixer: `Live::computations` and `computations` (`live.rs:1129-1147`; `live.ts:1182-1195`) count from the slot's own lists only (a template instance's `plain`, `entries` and `held`, a component's `plain` and `held`, a provide's `comps` plus 1, else 1), all fixed by the program, so the prepare test is decidable; `max_component_depth` defaults to 100 (`session/mod.rs:2042`); 0x10000 times 16,384 is 2^30, the first value past a 31-bit small integer, and `slot * 0x100 + 0xFF` stays below 2^30 exactly while the slot is below 2^22; slot ids come from a free list (`live.rs:773`, `:808`; `live.ts:963`, `:983`), so they track live slots; `sources` is kept as a list of numbers nearest first with `around` a prefix count and `includes(source)` comparing whole values (`live.ts:181-184`, `journal.ts:640`), which a packed number of either width serves. The `0xFF` bound replaces RF51's `0xFFFE`; `ScopeRef.level` and Rust's `Source.level` stay `u16` with `u16::MAX` for none, held to the same bound.
- **Verification:** (1) The keep paragraph and *Which placements fold* say the same: a kept slot's body placement folds by its own declaration and its own bound test. (2) The sums are stored with the fold and the test at a placement adds level 0's parts (see RF59 for what is summed). (3) The `LEVEL` test is a prepare-time rule in D10, the requirement, the census text, open question 10 and tasks 5.2, 5.3 and 5.6; the counts it uses are those of `Live::computations` (`live.rs:1129-1147`; `live.ts:1182-1195`), fixed by the program. Its list for a component instance end leaves out that end's fixed group (RF69, 4). (4) `slot * 0x100 + (level + 1)` is below 2^30 exactly while the slot is below 2^22; the level bound `0xFF` is the same in D10, the requirement and task 5.3, and no `0xFFFE` is left in the change. `maxComponentDepth` defaults to 100 (`mod.rs:2042`; `options.ts:72`).

## Codex review of the general D10

An independent Codex pass (`gpt-6.3-astra`, high effort) over D10 at `016ec6e`, made without
reading this file, is in `review-codex.md`; each of its ten findings was checked against both
runtimes in `review-comparison.md`, which gives the verdicts and the severities used here (Codex's
own run about one notch high). They are numbered in Codex's order, #1 as RF58 to #10 as RF67. The
evidence and the code references are in those two files and are not repeated here.

### ✅ Verified - RF58 A held construction can be listed (Codex #1)
- **Severity:** Medium–High
- **Summary:** D10's position table says a held level's `listed` is always false, but a held
  value is normalized at its field or function result first, so `Framed`'s held `Box` at
  `Panel.children: object+` is listed; the shared empty held record would also lose the flag. It
  also overturns RF49's verified "false for every held construction".
- **See:** `review-codex.md` #1; `review-comparison.md` row 1.
- **Fix:** D10's position table now gives a held level's `listed` as the held position's flag,
  what `items_of`/`itemsOf` gave on normalizing at the position's field or result: possibly true
  at position 0 (a sequence of one), always false at a body position, which has no field and no
  result; the own part rows say "false: it is a body position". The held record row says the
  position's flag (and level 0's `ctx` and `within`) is held by the level beside the record's
  handle, never in the shared empty record, and a rerun writes it again as `rerun_held` writes
  `Held.listed`. The worked text adds `Framed`'s `Box` (position 0 true, position 1 false) and a
  root function with a sequence result. The requirement says the flag is the normalization's and
  is kept for the position when the record is shared. Task 5.2 holds the flag on the level; 5.9
  and the scenario "A folded slot answers for the position it fills" add the `object+` field and
  the sequence-returning root, with a rerun. RF49's verification note stands as written, with this
  finding as its correction.
- **Verification:** The table gives a held level's `listed` as the position's flag, true at position 0 where the value is normalized to a sequence, false at a body position. Code: `items_of` sets `listed` from the normalized value (`place.rs:698-720`), `rerun_held` writes `held.listed` again (`lean.rs:258-271`), and a component's body position has no `field` and no `result` (`place.rs:2391-2403`). Probed on the TypeScript engine: in `Framed` the held `Box` has `held.listed` true and the `Panel` at its body false, and the provide block above reads `listed` true; a root function `let seq(): object* = { <Outer … /> }` holds `Outer` with `listed` true and its inner positions false, and the same body with result `object` gives false. The flag on the level beside the record's handle is in D10, the requirement and task 5.2. The rerun the scenario asks for has no trigger in the two cases it names: RF69 (1).

### ✅ Verified - RF59 The bound test's per-declaration entry sums cannot be exact (Codex #2)
- **Severity:** Low–Medium
- **Summary:** Whether a prop is an alias (no entry) depends on the site, so one declaration takes
  different entry counts (`Badge` in `Shown`: one entry; in `Spread`: two), and a stored
  "prop entries of every level" per declaration is not well defined.
- **See:** `review-codex.md` #2; `review-comparison.md` row 2.
- **Fix:** The level-cell test now counts level 0's captures plus, for every level, the props its
  declaration declares, aliases included: an upper bound of the numbers taken, decided by the
  declarations alone, so it decides no alias, stays a few additions per placement from the stored
  per-declaration sums, and gives the same answer at every site and in both runtimes (D10's bounds
  paragraph, which also spells out level 0's site computations; the requirement; task 5.3). A
  chain whose entries fit but whose declared props do not keeps its outer slot, which no program
  comes near. Task 5.9 and the bound scenario add lowered cell and computation bounds, each just
  below and at the chain's count, beside the level bound, and `Badge` in `Shown` and `Spread`
  under one lowered cell bound.
- **Verification:** The cell test counts level 0's captures and every level's declared props. That is an upper bound in the code: a component's prop cells are exactly its declaration's props (`setProps`, `place.ts:1553-1554`; `cells = new Array(props.props.length)`, `place.ts:1341-1343`), and an alias takes one of them. Probed: `Badge` has aliases `[cell, none]` and 2 plain computations under `Shown`, and none and 1 under `Spread`; both fragments have no capture, so both count 2 cells. D10, the requirement, task 5.3, the bound scenario and task 5.9 agree. Two wordings are loose: RF69 (3).

### ✅ Verified - RF60 The fixed group computation is missing from the prop-entry model (Codex #3)
- **Severity:** Medium
- **Summary:** Both engines have one uncharged plain computation per placement for the tnode's
  fixed nodes (`PropHoles.fixed`: static entries and inline constructions) that records reads and
  reruns; D10's prop entries and bound sums leave it out (`Forwarded`'s `Wrap` reads `n` there).
- **See:** `review-codex.md` #3; `review-comparison.md` row 3.
- **Fix:** D10's *Prop entries* gains the fixed group: one computation of the level when the
  construction has fixed nodes, evaluated in the level's creating scope, recording its reads,
  holding one value per fixed node, charged no hole run; props with a fixed part take its values
  and, on its rerun, are recombined and written with the cutoff before the defaults, as `rerun`'s
  `Props::Holes` branch does. A static entry's value comes from it. A whole evaluation stays
  charged one hole run per IR hole and has no group. *Flushing* places the group in the level's
  running order, the *Counting* table gains its row (no event), and the bound sums and level 0's
  site count include it. The requirement states it, tasks 5.2, 5.3, 5.4 and 5.8 carry it, and a
  scenario and a 5.9 script dispatch `Next` and `Picked` on `Forwarded`'s `Wrap`.
- **Verification:** The fixed group is in *Prop entries*, *Flushing*, the *Counting* table, the bound sums, the requirement and tasks 5.2 to 5.4 and 5.8. Code: `PropHoles::computations` is the holes plus one when `fixed` is not empty (`engine.rs:573-577`), the group is evaluated with no hole run and its reads are recorded (`place.rs:2080-2100`; `place.ts:1389-1394`, `sites: []`), a whole evaluation has one computation and no group (`place.rs:1897-1900`; `place.ts:1321-1323`), and a rerun recombines every prop with a fixed part before the defaults (`rerunProps`, `flush.ts:563-592`). Probed: `Wrap`'s second plain computation in `Forwarded` holds the `RowData` and reads the cell of `n`; after `Next` the row is written again and the meter holds hole runs at `RowLabel`'s `Command` template only, none for `Wrap`. Wording: RF69 (4).

### ✅ Verified - RF61 TypeScript's identity reporter keys reload paths by slot id (Codex #4)
- **Severity:** Low–Medium
- **Summary:** `session.ts`'s `identity` maps `ReloadState.id` to the written path and looks up
  `enclosing` by id; the levels and own part of one slot share an id, so later paths overwrite
  earlier ones.
- **See:** `review-codex.md` #4; `review-comparison.md` row 4.
- **Fix:** D10's *Journal, undo and reload* gains a bullet: a reader that keys enumeration entries
  keys them by slot and level; `ReloadState` carries its level, `written` is keyed by the pair, and
  `enclosingInstance` returns a slot and a level (Rust's one such lookup, `Build.placed` in
  `reload_state`, already takes the pair). The requirement says every reader keys by slot and
  level; task 5.8 names `session.ts`; the enumerations scenario and the `Frame` over `Counter`
  script of 5.9 assert TypeScript's `instances` and `enclosing`.
- **Verification:** `session.ts:1472-1479` is as described: `written` is a `Map` keyed by `held.id`, read for `instances` and, after `enclosingInstance`, for `enclosing`. The bullet, the requirement's sentence, task 5.8 and the `Frame` over `Counter` assertions key by slot and level. Rust's `Build.placed` is a `HashMap<Id, Placed>` today (`reload.rs:589`), which D10's table already moves to the pair.

### ✅ Verified - RF62 D10 let a stateful component end take an alias (Codex #5)
- **Severity:** Low
- **Summary:** A wording slip: "an alias of a nested level or of a component instance end may name
  it" contradicts both engines, where a component that declares state has no alias; the next
  sentence already kept the end's own prop cells and computations.
- **See:** `review-codex.md` #5; `review-comparison.md` row 5.
- **Fix:** D10 now says only a nested level's alias may name a prop entry, and that a component
  instance end takes no alias (`aliases`, `lean.rs`; `lean.ts`): `Counter`'s `step={step}` stays a
  prop computation that reads the level's entry, normalizes and writes the `Counter`'s own prop
  cell, one hole run each time. The requirement says the same, and the `Frame` scenario and its
  5.9 script pin one prop run and one hole charge per change of `step`.
- **Verification:** D10 and the requirement give an alias to a level only. Both engines return no alias for a component that declares state (`lean.rs:289-291`; `lean.ts:203`), so `Counter`'s `step={step}` stays a prop computation charged one hole run. The `Frame` scenario and task 5.9 pin it.

### ✅ Verified - RF63 TypeScript's deferral is keyed by the physical slot (Codex #6)
- **Severity:** Medium
- **Summary:** `runsToSame`'s guard `live.running === id` would stop deferral between levels of one
  slot, and `deferredSite` switches on the slot's kind, so a level's index from `LEVEL` would get a
  block's site or fall through to `internal(...)`.
- **See:** `review-codex.md` #6; `review-comparison.md` row 6.
- **Fix:** D10's *Flushing* gains *TypeScript's deferral*: the guard compares the reader's slot
  and level with a running position (`runningLevel` beside `live.running`), so a reader in another
  level or the own part of the running slot stays eligible; `runsToSame` and `deferredSite`
  resolve an index from `LEVEL` through the level record (its entry, and its construction's IR
  hole for the charge) before switching on the own part's kind. The requirement states the rule;
  task 5.8 names both; a scenario and a 5.9 script run an inner level's exact read with deferral
  on and off.
- **Verification:** `runsToSame` refuses a reader whose slot is `live.running` and switches on the slot's kind (`flush.ts:117-134`); `deferredSite` switches on the kind and ends in `internal(...)` (`flush.ts:299-324`). D10's *TypeScript's deferral*, the requirement, task 5.8 and the scenario cover both. The other use of `live.running` (`journal.ts:601`, which does not mark the running slot again) needs no level: D10's *Flushing* already has a level's mark on the own part taken in the same visit. Charges are made at the end of the flush from `takeDeferred` (`flush.ts:282-295`), so their order moves no count.

### ✅ Verified - RF64 The stack exception does not cover TypeScript (Codex #7; sharpens RF43)
- **Severity:** Low–Medium
- **Summary:** TypeScript validates `maxStackBytes` and ignores it; its stack exhaustion is a
  `RangeError` reported as `nx-ir-resource-limit` naming `engine`, which the exception, written in
  terms of `maxStackBytes` only, does not cover.
- **See:** `review-codex.md` #7; `review-comparison.md` row 7.
- **Fix:** The exception is now native stack exhaustion in each runtime: `maxStackBytes` in Rust,
  the JavaScript engine's stack `RangeError` reported as the `engine` limit in TypeScript (for a
  whole call, or one realized item through `guarded`); any other `RangeError` behind the `engine`
  limit is not excepted. Changed together in D10 (the opening guarantee, *Counting* with a bullet
  per runtime, the risk), the proposal, the requirement and the "Folding writes no golden again"
  scenario, and task 5.7, which lists the affected scripts per runtime.
- **Verification:** TypeScript validates `maxStackBytes` and reads it nowhere else (`session.ts:271-274`); a `RangeError` becomes the `engine` limit for a call (`evaluate.ts:405-414`, `:496`) or for one realized item (`items.ts:679-685`). The exception is worded per runtime in D10 (opening, *Counting*, the risk), the proposal, the requirement, the scenario and task 5.7, and no place is left that names `maxStackBytes` alone for it.

### ✅ Verified - RF65 The abstract-component scenario cannot be authored (Codex #8)
- **Severity:** Medium
- **Summary:** The compiler refuses a construction of an abstract component (`infer.rs`,
  `builder.rs`), so task 5.9's unfolded goldens from source cannot be made; the scenario needs a
  hand-made IR fixture. Codex's sub-claim that a bodyless external target conflicts with "no own
  part" misreads the walk (an external construction is its template instance end), but the text
  did not say so.
- **See:** `review-codex.md` #8; `review-comparison.md` row 8.
- **Fix:** D10 says only a hand-made image reaches the case, and defines *bodyless* as an authored
  component whose declaration has no body: an external component, though bodyless, is never such
  a target and ends the walk at its template instance, whose computations the `LEVEL` test counts.
  The scenario now starts from a hand-made image and requires the diagnostic, the charges before
  it and the tree after the rollback to match the unfolded engine's. Task 5.9 makes it as the
  false scalar mark is made (`ir_templates_tests.rs`, `specs/ir-templates/run/` and its
  `run.json`, checked by `templates.test.mjs`), recorded at 5.1.
- **Verification:** `infer.rs:4179` and `builder.rs:3242-3247` refuse the construction, and both runtimes refuse it again where the component is placed (`place.rs:1813`), so a hand-made image reaches the case and fails there. The files task 5.9 names exist (`crates/nx-codegen/src/ir_templates_tests.rs`, `specs/ir-templates/run/run.json`, `templates.test.mjs`). D10 defines *bodyless* and sets an external component apart as a template instance end.

### ✅ Verified - RF66 The `LIST_SET` scenario names the wrong op for a value hole (Codex #9)
- **Severity:** Medium
- **Summary:** A value hole writes list ops only while its length was and stays at least two, so
  a leaf holding one item writes `SET` of the whole field, composed by the leaf's own `listed`,
  and the RF49 case is not shown.
- **See:** `review-codex.md` #9; `review-comparison.md` row 9.
- **Fix:** The scenario and task 5.9 put the leaf in an items hole beside a static sibling
  (`<div><p>head</p>{content}</div>`), a list sink, and pin the op: one `LIST_SET` of the `div`'s
  children at offset 1 whose value is the incoming placement's `refs` (the node for `Outer` and
  `Frame`, a list of one node for `Items` alone). The value-hole placement stays as a check only,
  expected to write `SET` of the whole field.
- **Verification:** Probed on the unfolded TypeScript engine. Beside a static sibling (`<div><p>head</p>{content}</div>`) the replacement writes one `listSet` of the `div`'s children at position 1 whose value is the node, for `Outer` over `Items` and for `Frame` over a stateful `List`. With the hole as the whole of a property (`<Panel extra={content} />`) it writes one `set` of the field with the node, for all three placements. `changed` chooses as the fix says (`flush.rs:1380-1404`). One thing to know when writing the script: a hole that is an element's only child (`<div>{content}</div>`) is a list sink too and writes `listSet` at position 0, so "a value hole whose leaf is the field's only content" has to be a property hole. `Items` alone beside the sibling: RF68.

### ✅ Verified - RF67 The realized-item scenario conflates a leaf with a held fragment (Codex #10)
- **Severity:** Low–Medium
- **Summary:** `build_item` builds a realized item's function body as a block and fills it, so a
  construction there is a leaf's item that keeps its fragment; the scenario said its fragment is
  rebuilt from the outermost level, against D10's own `Held.value` row.
- **See:** `review-codex.md` #10; `review-comparison.md` row 10.
- **Fix:** The scenario separates the two paths: as a realized item's whole body, the function's
  body is a leaf block whose one item places the `RowView` and keeps its fragment, with no
  fragment rebuilt and no held position counted; as the row body of a `for` read by a realized
  list, the construction is held and the list reads the fragment rebuilt from level 0's `Made`,
  counted in `held`. Task 5.9 says the same, so the census tells which path ran; values, batches
  and counts are compared in each script.
- **Verification:** `build_item` makes the function's body with `new_block` and `fill`, not as a block position (`items.rs:708-735`), so a construction there is a leaf's item; the scenario and task 5.9 now keep the two paths apart. One phrase can be misread: RF69 (6).

## Verification of RF55 to RF67 (2026-12-13 07:07)

**Checked:** the fixes of `016ec6e` (RF55 to RF57) and `1d06909` (RF58 to RF67) in `design.md`
D10, read once from end to end, the `reactive-runtime` delta, `tasks.md` section 5 and the
proposal. Each claim about the engine was read against the Rust session (`live.rs`, `lean.rs`,
`place.rs`, `flush.rs`, `items.rs`, `tables.rs`, `engine.rs`, `encode.rs`, `reload.rs`), the
TypeScript session (`live.ts`, `lean.ts`, `place.ts`, `flush.ts`, `journal.ts`, `items.ts`,
`session.ts`, `evaluate.ts`) and `nx-codegen` and `nx-types` for the abstract construction. Where
a claim could be observed, the TypeScript engine was run (`node build.mjs`, the metered entry, the
existing images of `environment-placed-handlers` and `lean-live-tree`, and one NX program compiled
for the purpose with `target/debug/nxlang`). The Rust engine was read and not run. No probe was
kept, and nothing was changed in the tree but this file.
`OPENSPEC_TELEMETRY=0 openspec validate add-lean-live-tree --strict` passes.

- Verified as fixed: 13 (RF55, RF56, RF57, RF58, RF59, RF60, RF61, RF62, RF63, RF64, RF65, RF66,
  RF67).
- Reopened: none.
- New findings: RF68 (Medium), RF69 (Low). RF68 should be settled before the scripts of task 5.9
  are written at the commit of 5.1, since one of them cannot be recorded as the scenario states
  it.
- D10 read whole: no contradiction was found between its sections after these rounds, beyond the
  wordings listed in RF69.
- Not part of this loop: RF34 (engine and corpus, fixed in `ef04fd9`) is still to be verified.

## New Findings Discovered During 2026-12-13 07:07 Verification

### ✅ Verified - RF68 The `Items`-alone contrast requires a batch no decoder accepts
- **Severity:** Medium
- **Confidence:** High for TypeScript (run); High on the code for Rust (read, not run)
- **Evidence:** The scenario "A folded slot answers for the position it fills" has, since RF55
  and RF66: "with `Items` placed alone the same way, the `LIST_SET`'s value SHALL be a list of one
  node, as the placement slot's body block gave it", and task 5.9 lists the script ("`Items`
  alone, as the contrast (a list of one node …)"). The sentence is true of the engine, and what
  the engine writes there is not a valid batch. Run on the unfolded TypeScript engine:
  `component <Items items?:RowData+ /> = { for row in items { <p>{row.label}</p> } }`, placed by
  the leaf of `<div><p>head</p>{content}</div>` in place of `<b>none</b>`, with one row. The
  flush returns a batch that `decodeBatch` and `HostMirror.apply` both refuse: "a list item at
  cell 36 is empty or a list" (`packages/value-stream/src/wire.ts:670`). A list item is never a
  list on the wire, in either decoder (`crates/nx-value-stream/src/wire.rs:1129-1131`). The cause
  is the path RF55 named: with one item removed and one added the leaf writes `Change::Set` with
  `refs` of the incoming item, and `refs` of a `Placed::Component` composes the body block, which
  is a list for a for block of one row (`flush.rs:1104-1110`, `place.rs:917-928`, `:1018-1028`;
  the TypeScript code is the same). Rust's encoder passes the list through (`encode.rs:208`,
  `:365-375`). With two rows the counts differ, the leaf writes a splice from `refs_into`, and
  the batch is valid. With the hole as a whole property the leaf writes `SET` of the field and
  the value is the node. So this is a defect of the engine today, in both runtimes by the code,
  and it has nothing to do with the fold. For this change it means three things. The contrast
  script cannot be recorded at 5.1: the runner applies every batch to a mirror
  (`session-runner.mjs`, `wrote`), which throws. The requirement would hold a folded engine to
  writing the same invalid batch. And RF49's rule for this case ("a leaf's item reads position
  1, the for block's own `listed`") is what carries the defect over.
- **Recommendation:** Take the `Items`-alone sentence out of the scenario and out of task 5.9 as
  a required op, and say in D10 that a leaf's `Change::Set` of a placement whose body block is
  listed is a known defect, outside this change: the fold keeps what the engine does and no
  golden pins it. Raise the defect on its own (the fix is probably that a replacement by a
  `Placed::Component` writes a splice from `refs_into`, as it does for any other count), and when
  it is fixed add the contrast script with the valid op. If the owner wants it fixed first, it
  goes in before 5.1 so that the baseline holds the valid batch.
- **Fix:** Spec text only; no engine change. The `Items`-alone sentence is gone from the scenario
  "A folded slot answers for the position it fills", and task 5.9 no longer lists the contrast as
  a required script: it says why (one row writes a `LIST_SET` whose value is a list) and that the
  script is added with the valid op if the defect is fixed in this change. D10 gains *A leaf's
  `LIST_SET` of a listed body (outside the fold)*, after the worked cases of *Which position a
  slot answers for*: the defect, its path (`Change::Set` with `refs` of a `Placed::Component`,
  `compose` of a listed body block of one item), the two decoders that refuse it, that two rows
  (a splice from `refs_into`) and a whole-property hole (`SET`) are valid, and that the fold keeps
  the engine's behavior and no golden pins it; the worked case of `Items` alone points to it. Open
  question 11 asks the owner to fix it in this change or file it separately, recommending a small
  part of its own before section 5 (before the baseline of 5.1), with the likely fix in both
  runtimes (take `Set` only when the incoming value is one node, else a splice from `refs_into`,
  which flattens as with two rows), Rust writing the golden, and a regression script (`Items`
  alone beside a static sibling with one row and two, applied to the host mirror by both
  runners). The proposal names the defect as outside the fold and points to the question.
  Self-checked by the fixer: `flush.rs:1107-1110` writes `Change::Set { value: self.refs(&placed) }`
  when removed and added are both 1, else a splice from `refs_into`; TypeScript does the same
  (`flush.ts:1077-1081`); `refs` of `Placed::Component` is `compose(body)` (`place.rs:917-927`),
  and `compose` returns `Sv::List` for one item when `block_listed` is true (`place.rs:1018-1028`);
  `refs_into` of `Placed::Component` appends `block_refs` of the body, one entry per item
  (`place.rs:943-957`); `wire.rs:1129-1131` and `wire.ts:669-671` refuse an empty or list item.
- **Engine fix:** The owner chose to fix the defect in this change (open question 11, 2026-12-13).
  Commit 0e2135c, before section 5: the leaf builds a replaced item's ops from `refs_into` and
  writes `Set` only when that gives exactly one entry, in `flush.rs` and `flush.ts`; the
  `leaf-listed-body` program's `Picked` and `Shapes` scripts pin the valid ops (tasks, section 4b),
  and the `Items`-alone contrast is back in the D10 scenario and task 5.9 with the valid op.
- **Verification:** `reconcile` builds the replaced item's ops from `refs_into` and writes `Set` only
  when one item was removed and `refs_into` gave exactly one entry, the same in `flush.rs:1145-1160`
  and `flush.ts:1168-1176`; a `Placed::Component` over a listed block of one row is now its one node.
  The `leaf-listed-body` scripts `Picked` and `Shapes` and the unit test
  `a_leaf_replaced_by_a_listed_body_of_one_item_sets_the_item` are in the suites, which are green in
  both runtimes (each runner applies every batch to a host mirror, so a list as a list item would
  fail them). The scenario (`specs/reactive-runtime/spec.md:421`), the requirement "A leaf's list
  op holds the items of the stream its new item is", D10's paragraph (`design.md:490`), task 5.9
  and section 4b say the valid op. Not mutated again in this round.

### ✅ Verified - RF69 Small points in the text of RF55 to RF67
- **Severity:** Low
- **Confidence:** High for (2) to (6), Medium for (1)
- **Evidence:** (1) *The rerun that RF58's scenario asks for.* The scenario and task 5.9 want
  `listed` true at position 0 "before and after a rerun of the held record", for `Framed`'s `Box`
  "as … in `environment-placed-handlers`" and for a root function with a sequence result. A held
  record runs again only when a source around its position changes. In that fixture the provide
  above the `Box` is `env.surface="page"`, a constant, so nothing reruns it; the script needs a
  page of its own whose override changes. For the root function the probe shows the held record
  of a plain construction with no sources and the root with no watchers, which is the shared
  empty record and never runs again; whether a construction that captures can be rerun there by
  `setEnvironment` was not tried. (2) *The lowered bounds in Rust.* D10 says "a test-only lowered
  bound in both runtimes (task 5.8)". Task 5.8 is TypeScript's; no Rust task has the switch, and
  the goldens of a session script come from Rust. RF59 made it three bounds. Nothing says how a
  script turns it on (an option of the script, a feature, an environment variable). (3) *What the
  bound test counts.* The scenario's last line says `Badge` folds "alike under the same lowered
  bound" straight after a line about the cell bound and the computation bound. It holds for the
  cell bound only: under `Shown` the level has a held record and two holes, under `Spread` one
  whole evaluation and no held record, so the computation counts differ. And the computation
  count is given as "its prop hole computations", which "decides no alias" implies is every hole
  of the tnode, an alias's and a default's included (as `plain` is sized today:
  `Badge` under `Shown` has 2 with one alias), but the text says so only for cells. The
  scenario tests one below and at the count, so the two runtimes must agree on it. (4) *The fixed
  group.* It is "evaluated in the level's creating scope"; the code evaluates it in the
  placement's own fragment scope (`scopeRef(id, false)`, `place.ts:1387`), which D10's table
  calls the level's fragment scope, the one that reads its captures. And the `LEVEL` test's list
  for a component instance end ("prop computations or whole evaluation and held record", in
  *Which placements fold*, the requirement and task 5.3) leaves out that end's fixed group,
  which `Live::computations` counts in `plain` and *Prop entries* now names. (5) *A worked case
  that RF58 qualifies.* "With `if c { <Items items={xs} /> }` … the if block reads position 0 …
  `listed` false" is true where the hole's field does not normalize to a sequence (an element's
  children; `Shown`'s `Badge` is so in the probe). At a field typed `object+` position 0 is
  listed, as the `Framed` paragraph below it says. (6) *RF67's first path.* "No held position
  counted for it in the census" means the outer position; the `tr` at the level's body is still
  a held position and counts one in `held`, as it does today under a placement a leaf placed.
- **Recommendation:** (1) Name the trigger in the scenario and in 5.9: a new page that holds the
  `Box` at an `object+` field under a provide whose override changes; for the root function,
  either a trigger that is shown to work or no rerun. (2) Add the switch to a Rust task (5.3) and
  say how a script sets it. (3) Write "the lowered level-cell bound" in the scenario, and say in
  D10's bounds paragraph and the requirement that the computation test counts every hole of each
  level's tnode, aliases and defaults included. (4) Write "fragment scope", and add the fixed
  group to the three lists. (5) Add "at a field that is no sequence" to the worked case. (6) Say
  "no held position for the outer position; the level's body position counts one, as today".
- **Fix:** (1) The scenario and task 5.9 now name the trigger for `Box`: a page of its own like
  `Framed` whose `provide` above the `Box` reads a state cell (`env.surface={saved}`) that an event
  changes, `listed` asserted at the build and after the event, which marks the held record through
  the provide scope and reruns it. The root function is asserted at the build only, as a separate
  AND, with the reason (no provide around it, so its held record watches no scope and nothing marks
  it). (2) Task 5.3 adds Rust's test-only switch (compiled only for tests, `cfg(test)` or a
  test-only feature `nx-ir-runtime`'s tests enable) set by `session_scripts.rs` from a script's
  `foldBounds` key in `options` (`levels`, `levelCells`, `levelComputations`), and lists it as
  test-only in the README's `options` row; task 5.8 has TypeScript's switch as an internal session
  option the public `SessionOptions` does not list, set by `session-runner.mjs` from the same key;
  D10's bounds paragraph says the same and points to tasks 5.3 and 5.8, and the bound scenario says
  how a script lowers the bound. (3) The scenario's `Badge` line says "the same lowered level-cell
  bound" and that the computation bound is not compared across `Shown` and `Spread`, whose level
  computations differ; D10's bounds paragraph, the requirement and task 5.3 say the computation
  test counts every prop hole of each level's tnode, an alias's and a default's included, deciding
  no alias. (4) The fixed group is evaluated in the level's fragment scope, the one that reads its
  captures (D10 *Prop entries*, citing `scopeRef(id, false)`; the requirement), and the `LEVEL`
  test's list for a component instance end adds its fixed group in D10's *Which placements fold*,
  the requirement and task 5.3 (which now spells out the list for every end kind). (5) D10's worked
  case and the scenario condition the `if c { <Items … /> }` claim on a field that is no sequence
  (an element's children), and D10 adds that at an `object+` field position 0 is listed; task 5.9's
  if-branch script says the same. (6) The realized-item scenario and task 5.9 say no held position
  is counted for the outer position and the level's body position, the `tr`, counts one in `held`,
  as under a placement a leaf placed today. Self-checked by the fixer: (1) `rerun_held` runs only
  when the held computation is marked (`flush.rs:413-418`), and the held run's reads are the
  provide scopes around the position (`run_held` with `environment_under` and `around_under`,
  `lean.rs:205-229`; the module comment `lean.rs:5-9`), and it writes `listed` again from `items_of`
  (`lean.rs:259`); `Framed`'s provide is the constant `env.surface="page"`
  (`specs/ir-conformance/environment-placed-handlers/main.nx:33`), and `Framed` has a `saved`
  state cell to read. (2) Scripts already carry `options` read by both runners
  (`session_scripts.rs:141`; `session-runner.mjs:304`, `limits: script.options`). (3) RF59's
  verification probe: `Badge` has two plain computations, one an alias, under `Shown` and one under
  `Spread`. (4) `runProp` evaluates the fixed group in `live.scopeRef(id, false)`
  (`place.ts:1387-1392`); `PropHoles::computations` counts the group in `plain`
  (`engine.rs:573-577`). (6) `Census.held` counts template instances and placements held directly
  at a block position (`lean.rs:52-55`), which the `tr` at the level's body is.
  `OPENSPEC_TELEMETRY=0 openspec validate add-lean-live-tree --strict` passes.

- **Verification:** Read at `3ee80333` and at the head. (1) The scenario and task 5.9 name the
  trigger (`env.surface={saved}`, asserted at the build and after the event) and assert the root
  function at the build only (`spec.md:437-446`, `tasks.md:346`). (2) Task 5.3 has Rust's test-only
  switch and 5.8 TypeScript's; both runners read `options.foldBounds`
  (`tests/common/scripts.rs:73-100`, `session-runner.mjs:302-322`) and
  `specs/value-stream/README.md:100` lists the key as test-only. (3) "the level-cell bound" and the
  note that the computation bound is not compared across `Shown` and `Spread` are in the scenario
  (`spec.md:465-475`), and D10 counts every prop hole, an alias's and a default's included
  (`design.md:700-702`). (4) The fixed group is evaluated "in the level's fragment scope"
  (`spec.md:150`, `design.md:758`) and is in the `LEVEL` lists (`design.md:281`, `:681`). (5) "at a
  field that is no sequence" is in the scenario (`spec.md:430`) and task 5.9. (6) "no held position
  counted for the outer position" with the body position counting one (`spec.md:400`,
  `tasks.md:324-325`). The change validates with `--strict`.

## Implementation review of RF68's engine fix and the fold (tasks 4b and 5)

**Reviewed artifacts:** `design.md` D10 and *As built* parts 8, 9 and 10, the `reactive-runtime`
delta, `tasks.md` sections 4b and 5.
**Reviewed code:** `0e2135c8` and `d8f5444a` (section 4b); `43492334` to `12e60a9c` (section 5,
diff base `d8f5444a`): `crates/nx-ir-runtime/src/session`, `runtime/typescript/src/session`, the
scripts under `specs/value-stream/runtime/`, `specs/ir-templates/`, the bench and the docs.
**How it was probed.** Nothing in the tree was changed but this file; the probes were kept outside
the repository and are described so that they can be written again.

- *Rust, folded against unfolded.* Two scratch worktrees, at `d8f5444a` and at `12e60a9c`, each
  given one more corpus program of seven roots written for this review (below) and a script for
  each. `session_scripts` (release, `--features metered`) wrote the goldens in the unfolded
  worktree; the folded one wrote the same bytes, the same expected files and the same identity
  record. `session_stress` with `NX_SESSION_STRESS_SEEDS=12`, `NX_SESSION_STRESS_ITERATIONS=80` and
  `NX_SESSION_STRESS_EMIT` passes in both (rebuild model, undo, reloads, tight limits, realized
  items), and all 4,968 files the two emits have in common are equal byte for byte (the folded
  emit has 5,940: the roots of `43492334` are not in the older worktree). The default build's
  `session_scripts` batches and `session_stress` pass at `12e60a9c` too.
- *Rust, lowered bounds.* 126 of the emitted stress scripts of the new roots (seeds 1 to 6), each
  copied with `foldBounds` of `levels: 1`, `levelCells: 1` and `levelComputations: 3`, write the
  recorded batches and expected files of the unbounded runs, and the same identity records.
- *TypeScript, folded against unfolded.* A driver outside the repository starts the metered entry
  of two builds (the `dist` of `d8f5444a` and of `12e60a9c`) on one image and takes the same
  random taps, flushes and resets, comparing after every call the batch, `fuelSpent`, live nodes,
  live items, the meter report, the failure's diagnostics and, in a second driver, the identity
  record and the report of reloads between two revisions of the program in which a level in the
  middle of a chain gains state, a stateful end loses it, an element body becomes an `if`, a `for`
  body an element and a body a provide. About 300 runs of 40 to 70 calls over eleven roots, also
  under `maxLiveNodes`, `maxLiveItems`, `maxFuel`, `maxComponentDepth` and `maxInstanceDepth`,
  and under `$session.setFoldBounds` of `levels: 1`, `cells: 0`, `cells: 1`, `comps: 3`: no
  difference in any run.
- *Rust against TypeScript.* The replay of the folded emit (1,980 scripts, 604,426 steps on three
  runs): 1,948 pass. The 32 that differ are 12 starts of one probe root (RF72, not the fold) and
  20 with `the state after the failure differs at /undo` (RF75, the difference part 9 already
  reports; one of them fails the same way on the TypeScript build of `d8f5444a`).
- *The repository's own suites at `12e60a9c`:* `session-scripts` (165 of 165), `session-api`,
  `session-audit`, `session-shortcuts`, `session-journal`, `session-meter`, `templates`;
  `node build.mjs` leaves `dist` as committed; `bench/steps.mjs` twice on each build.

The probe roots: three levels with an alias through each, a default that reads an earlier prop
and a handler at each level, in keyed rows that are swapped, removed, selected and cleared; one
declaration placed outside a provide, under one and under two, alone, in a chain and from an
element's template; a leaf in a list sink (`<div><p>head</p>{content}<p>tail</p></div>`) whose
item goes between `<b>`, a level on a `Label`, a chain of two, a chain over a stateful end, a
level on a `for` of 0 to 3 rows (section 4b's case, with a sibling after it) and a stateful
component; a chain of two over a stateful end in keyed rows; realized items whose template is a
chain, a block end, a stateful end and a recursion that fails at `maxComponentDepth` inside the
item; content passed through a level whose body is a provide; branches exchanged in one flush
between chains of different end kinds; a division by zero in an inner level's prop, in a block
end's condition, in a default and in an outer level's prop; descriptors in data replaced by one
another; a fragment of a chain compared with `==` and held as a state default; one declaration
folded in HTML and inside an `svg`.

**Result.** No probe found a batch, value, diagnostic, token, count, identity path or reload
report that the fold moves, in either runtime, and none found a difference between the runtimes
that the fold makes. Section 4b's fix is right as written: `placed_len` and `refs_into` agree for
every item the probes replaced (zero, one and several rows, with a sibling on each side), every
batch applies to the mirror, and no finding is opened on it. The findings below are a TypeScript
speed regression that the text says does not exist, places where the delta spec and the ticked
tasks state a design that was not built, a defect of the TypeScript engine beside the fold, and
gaps in the tests and in *As built*.

## New Findings Discovered During 2026-12-13 13:20 Review

### ✅ Verified - RF70 TypeScript no longer defers an exact read in the slot a level runs in, and a prop update of every row is about a quarter slower
- **Severity:** Medium
- **Confidence:** High on the code and on the direction of the measurement; Medium on its size
  (one container, least of 300 flushes, three runs of each build)
- **Evidence:** D10 (*Flushing*, *TypeScript's deferral*), the requirement ("whether a reader may
  be deferred SHALL be decided by the running slot and level, so that a reader in another level
  of the running slot stays eligible", `specs/reactive-runtime/spec.md:206-210`), the scenario "A
  deferred exact read of a level" ("with deferral on the inner read SHALL be deferred, though its
  slot is the one running", `spec.md:491-499`) and task 5.8 (`runningLevel` beside
  `live.running`, `tasks.md:270-271`, ticked) all ask for a guard by slot and level. The code
  has the guard by slot only: `runsToSame` returns false when `live.running === id`
  (`runtime/typescript/src/session/flush.ts:121`), there is no `runningLevel`, and `visit` sets
  `live.running = id` around the whole `rerun` of the slot (`flush.ts:396-401`). Part 9's
  deviation 4 (`design.md:1912`) says so for "a level computation whose slot is running". It does
  not say that the own part is caught too: before the fold a placement slot's prop write deferred
  the exact reads of the `tr` instance below it, which was another slot, and now the `tr` is the
  running slot. The counts are the same, as the deviation says (`fuelSpent` 4,000 in every run
  below), so no golden shows it. The time is not. Probe, on the guarded entry in Node, 2,000 rows,
  one selection per flush: `component <R id:int sel:int /> = { <tr class={if id == sel { "on" }
  else { "off" }}><td>{id}</td></tr> }` placed as `<R id={row.id} sel={sel + 0} />` (every row's
  prop changes, two rows' class changes) takes 9.0 to 9.6 ms on the build of `d8f5444a` and 11.6
  to 11.8 ms on `12e60a9c`; with `Outer` over `Inner` and `sel={sel + 0}` on the inner
  construction, 10.9 to 11.1 ms against 13.4 to 13.5 ms. With the test `|| live.running === id`
  taken out of a copy of `dist/src/session/index.readable.js` the two take 10.5 and 12.1 ms, so
  the guard is about half of the loss. `bench/steps.mjs`'s `select` does not see it, because
  `RowView`'s `selected={row.id == selected}` changes for two rows only. Task 5.11 asks for "an
  update of every row's prop ... with no regression beyond noise", and part 10's table has no
  such row. The scenario also asks for a run "with TypeScript's deferral on and, in another run,
  off"; the runtime has no such switch (part 9 says so), so that clause is untested.
- **Recommendation:** Build the guard D10 gives (a running level beside `live.running`, set by
  `rerun` as it goes from level to level and to the own part), or, if the slot-wide guard is to
  stay, change D10, the requirement, the scenario and task 5.8 to say so, name the own part in
  deviation 4, and record the cost. Either way add the page above (a prop computation whose value
  changes for every row, read by an exact read in the body) to `steps.mjs`, and find the other
  half of the loss before the Mac gate.
- **Fix:** Built the guard D10 gives: `Live.runningLevel` beside `live.running`, set by `rerun` per level
  and `-1` for the own part, so `runsToSame` refuses only a reader in the running position
  (`flush.ts`). The other half of the loss was the own part's scan of a visited row whose reads
  were all deferred: the tables now keep the slots whose own part may hold a mark
  (`Journaled.#ownMarked`, a superset kept by `mark` and undo, cleared after the own part ran), and
  `rerun`, the entries loop and `holdsMark` skip an own part not in it. The metered build gains
  `$session.setDeferral` and `$session.deferredRuns`; `session-api.test.mjs` runs
  `lean-live-tree-cases`' `Deferring` (inner level over an outer prop computation) and `Deep` (the
  `tr` over its level's prop computation) with deferral on and off: same batches, fuel and meter,
  4 and 3 runs deferred on, none off; with either half of the slot-wide guard put back it fails.
  `bench/steps.mjs` gains `rowprop` (this page) and `steps-rowchain.nx`. Measured fresh: the
  review's probe (2,000 rows, 300 selections, least) is 11.39/12.25 ms before, 13.30/13.76 as
  built, 11.31/11.58 after; `steps.mjs` `rowprop` select 5.69 / 7.35 / 6.08 ms warm and 28.98 /
  37.84 / 32.01 cold. No golden moved. *As built* part 11; commit `906bab7d`.
- **Verification:** Read and run. `runsToSame` refuses a reader only in the position that runs (`flush.ts:138-151`), `rerun` sets `runningLevel` per level and `-1` for the own part, and `Live`'s two copies carry it. The own-part skip rests on `#ownMarked` being a superset, and every way a mark of an index below `LEVEL` comes to be goes through it: `mark` (before its early return for the running slot), the undo of a `comp` record that puts a mark back, and the copy of the tables; `ownRan` is called only after `holdsMark` found none, and every own run in `rerun` and the entries loop was already behind `takeMark`, so a skip changes no run. Probes, on scratch builds outside the tree: (1) with a full scan added wherever the set says "no mark" (in `holdsMark`, `rerun` and the entries loop, throwing if a marked own computation is found), `session-api`, `session-scripts`, `session-shortcuts`, `session-journal` and the thorough stress replay (2,100 scripts, 651,117 steps, 15,685 failing steps with their rollbacks, undos and reloads) pass with no throw; (2) with the re-add in the undo taken out, 5 `session-api` checks and 18 scripts fail, and with the copy taken out 8 `session-api` checks fail, so both are held by tests; (3) with either half of the slot-wide guard put back the new `session-api` check fails. Bench, two interleaved runs per build here: `rowprop` select 6.18 and 6.37 ms before, 7.30 and 7.90 as built, 6.19 and 6.48 after (cold 28.8 and 32.6, 38.7 and 38.7, 32.1 and 32.9), so the loss is gone within this container's noise. No golden moved (`git status` clean after `node build.mjs` and the suites). The loop probe of part 11 and `rowchain` were not run again.

### ✅ Verified - RF71 The delta spec and the ticked tasks still state parts of D10 that were not built
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** *As built* parts 8 to 10 record the deviations, but `design.md` D10,
  `specs/reactive-runtime/spec.md` and `tasks.md` were not changed to match, and the delta spec is
  what is synced into the main spec. (1) *Prop entries.* "Each prop SHALL be a *prop entry* ...
  An alias SHALL be no entry" (`spec.md:139-142`), and task 5.2 (ticked): "prop entries (value,
  readers and computation record in one; no entry for an alias)", level cells numbered "aliases
  skipped". Built: a level keeps the `Component` record, a cell beside a plain computation, with a
  placeholder cell for an alias that takes a number (part 8, deviation 2, `design.md:1830`; part
  10 says the merged entries are not built). (2) *The level-computation bound.* The requirement
  counts "its held record when its position is held, every prop hole computation of its
  construction's tnode ... and its fixed group when its construction has fixed nodes"
  (`spec.md:99-103`). The code counts the tnode's `hole_count + 2` for every level, always
  (deviation 5, `design.md:1843`; `engine.ts` `#foldStep`, `levelComps`). The difference can be
  seen: `Chained` (`<Cell2 v={n} />` over `<Cell1 v={v} />`, no fixed nodes) counts 4 by the
  requirement and 6 by the code, and the goldens pin the code:
  `main.nx--Chained.fold-comps-5.json` has `placements` 1 and `fold-comps-6` has 0, where the
  requirement's count folds the chain whole under a bound of 5. The `LEVEL` end test is an upper
  bound too (`2 × holes + 1` for a template instance), where the requirement says "counted from
  the program". (3) *When the fold is decided.* "SHALL be decided with the fold, when the program
  is prepared" (`spec.md:88`) and "from sums each folding declaration stores for its walk when the
  program is prepared"; built on first use (`Statics::fold`, `Statics.fold`; deviation 4). Not
  observable. (4) *The leaf's item.* D10's table and task 5.2 say `Placed::Instance` for a
  template instance end; built `Placed::Component` for every chain (deviation 3). (5) *The
  deferral guard* (RF70) and, in task 5.8, "the metered build freezing the parts a snapshot keeps,
  so that a write past a barrier throws" (not built: part 9, deviation 3, a lint instead).
  (6) *Derived `Made`.* Tasks 5.2 and D10 say every level after the first has a derived `Made`
  and no captures; built, an inner level whose fragment is not the plain one keeps a stored
  `Made` (`derivedMade` returns `undefined`, `place.ts:1028-1058`), which is right but is not what
  the level-cell rule ("only level 0 has captures") assumes.
- **Recommendation:** Before 5.13 closes, bring the three texts to the code: in the requirement,
  say that a level's props are cells and plain computations as a placement slot's were (or take
  the sentence about entries out, since it is no behaviour), give the computation count the code
  uses (`hole_count + 2` per level, and the end test's bounds), and drop "when the program is
  prepared"; in D10 mark each superseded paragraph with a pointer to its deviation; in the tasks,
  untick or reword 5.2, 5.3 and 5.8 where they name what was not built.
- **Fix:** The delta spec now says what was built: props as cells and computations (no prop entries;
  an alias keeps a placeholder cell with a number), a level's computations counted as its
  construction tnode's IR hole count plus two (so `Chained` counts six, as `fold-comps-5` and `-6`
  pin), the end test's upper bound, the fold computed once per declaration from the image (no "when
  the program is prepared"), a later level's `Made` derived only where its fragment is plain and
  kept with its captures otherwise, and the deferral scenario's own-part case. D10 has an *As
  built (review RF71)* pointer at each superseded paragraph (end test, leaf `Placed`, the `Made`
  each level keeps, cell numbering, bounds, prop entries, metered freezing, deferral). Tasks 5.2,
  5.3 and 5.8 are reworded to what was built with pointers (the deferral guard of 5.8 is now built,
  RF70). The level-cell count's gap (a later level's captures are not counted) is stated in
  *As built* part 11.
- **Verification:** Read against the code. The delta has no prop entries left (props are cells and computations, an alias keeps a placeholder cell, `spec.md:146`), counts a level's computations as the tnode's hole count plus two (`spec.md:87`, `:101`), no longer says "when the program is prepared", and words the later levels' `Made` and the deferral's own-part case as built (`spec.md:137-142`, `:506`). D10 has the seven *As built (review RF71)* pointers, tasks 5.2, 5.3 and 5.8 are reworded, and part 11 states the level-cell gap. `openspec validate add-lean-live-tree --strict` passes. The delta was spot-checked at the six points of the finding, not read whole again.

### ✅ Verified - RF72 TypeScript overflows the stack on a descriptor in data whose prop holds markup (not caused by the fold)
- **Severity:** Medium
- **Confidence:** High for TypeScript, on the builds of `d8f5444a` and `12e60a9c` alike (run);
  High that Rust does not (the Rust stress run starts the same root and passes); not checked on
  `main`, whose runtime does not read this change's images
- **Evidence:** Probe: `component <Plain content:object /> = { <div>{content}</div> }` and a page
  with state `on` that holds `<Plain content={<Plain content={if on { <b>a</b> } else { <i>b</i>
  }} />} />`. `startSession` fails with `nx-ir-resource-limit`, limit `engine`, "Maximum call
  stack size exceeded"; Rust starts the page. The inner construction is evaluated whole, so it is
  a descriptor in data, and `create` passes its fields to `resolveParentHandlersInProps`
  (`runtime/typescript/src/session/place.ts:1820`), which walks every object it is given
  (`src/lifecycle.ts:580-606`). The field holds the fragment of the `if`'s branch, whose object
  graph evidently leads back to itself, and the walk never ends (the stack is `resolveParentHandlers` on itself
  through `Array.map`). The same descriptor with a scalar prop, or the same `if` in a prop of a
  construction held directly, is fine. This is outside the fold, but it is one of D10's four
  cases of a kept slot ("a descriptor in data"), and the only script of that case, `InData`,
  holds a descriptor with an `int` prop. D10's stack exception does not cover it: this is no deep
  program, it is an endless walk.
- **Recommendation:** Fix it on its own: the walk for `ActionHandler` records should not descend
  into a fragment (or any value that is not a plain record or list). Add the page above as a
  session script, in both runtimes, and give `InData` a descriptor whose prop holds markup.
- **Fix:** `resolveParentHandlers` (`lifecycle.ts`) walks lists and plain records only and keeps a value
  of the runtime's classes (a fragment, a handler) as it is, so the review's page starts in
  TypeScript as in Rust. `lean-live-tree-cases`' `Described` holds that page and a descriptor in
  data (`<Holding content={<b>held</b>} />`) replaced by another; Rust wrote its goldens and
  TypeScript matches. `InData` is left as it was so that no golden moves; `Described` is its
  markup case. Commit `3d23ead1`.
- **Verification:** Verified for the case reported. The review's page (`Described`) starts in TypeScript and matches Rust's goldens, and with `isPlainRecord` taken out again the script fails at start with the `engine` limit, so it is held. Rust's walk enters `Value::Seq` and `Value::Record` only and passes `Value::Fragment` and `Value::Handler` by (`component.rs:208-250`), so for a fragment the narrowed walk skips nothing Rust resolves; a record a host wrote is a plain object after `readHostRecord`, so `ActionHandler` records in host props are still found. One claim of the fix does not hold: a handler is not "a value of the runtime's classes". It is a plain object noted in `madeHandlers` (`evaluate.ts:1406-1422`), the walk still enters it, and the same overflow is there for a descriptor in data whose prop holds a handler: RF77.

### ✅ Verified - RF73 The TypeScript shortcut that places a level's body from its derived `Made` is checked by nothing but the batches, and part 10 misstates the count
- **Severity:** Low
- **Confidence:** High
- **Evidence:** Part 10 adds, in TypeScript only, `Engine.heldBody`, `holdBody` and `placeBody`
  (`engine.ts:2227`, `lean.ts:93-98`, `:149-170`, `place.ts:1065`): once a level's body gave its
  derived `Made`, the next construction there is placed with no run and no fragment. The path
  goes around both checks the metered build has for such shortcuts: `runHeld`'s `recheck` of
  `heldFragment` against the leaf's run (`lean.ts:213-221`), and `sameRebuilt`
  (`lean.ts:138-140`). What it must reproduce by hand is the record of the held computation
  (`engine.reads`, the forgetting of kept results at another place) and `listed: false`; a wrong
  record would show only where a later change failed to mark, which a script meets by chance.
  `session-shortcuts` at `12e60a9c` reports 7,305 held fragments compared, against 8,473 at
  `3408e1c6` (both run for this review): 1,168 placements of the scripts are no longer compared.
  Part 10's *Tests* says the opposite for the scripts ("`session-shortcuts` compares 8,473 held
  fragments", `design.md`, part 10) and gives the fall only for the stress replay; task 5.8 asks
  that any fall of `Rendered.heldFragments` be stated. The differential runs of this review found
  nothing wrong on the path.
- **Recommendation:** In the metered build, have `holdBody` run the leaf under `recheck` as
  `runHeld` does (comparing the reads and the fragment rebuilt from the `Made`), and count those
  placements in `heldFragments` so that the number does not fall. Correct part 10's count.
- **Fix:** In the metered build `holdBody` takes the check mark before `heldBody`, makes the fragment the
  derived `Made` gives at the position and `recheck`s it against the leaf's run, reads and kept
  results, as `runHeld` does, and counts the placement in `heldFragments` (`lean.ts`). On part
  10's scripts `session-shortcuts` compares 8,509 held fragments (8,473 at `3408e1c6`, 7,305 at
  `12e60a9c`), 9,163 with the new scripts; a wrong creator fails the check at once. Part 11 corrects
  part 10's count. Commit `401008c2`.
- **Verification:** Read and run. `holdBody` counts the placement and, under the check, makes the fragment from the body's `Made` and `recheck`s it against `runLeaf` with the mark taken before `heldBody` (`lean.ts:94`, `:154-166`); a mark taken and not used (the test fails and `runHeld` runs) costs nothing, since `checkMark` only reads. `session-shortcuts` here compares 9,163 held fragments and passes; with the creator replaced by `undefined` in a scratch build it fails in 101 scripts with `value.scope differs`. The 8,509 of part 10's scripts alone was not counted again.

### ✅ Verified - RF74 Tasks 5.7 and 5.11 are ticked with parts not done, and two sentences say more than the bench shows
- **Severity:** Low
- **Confidence:** High on the tasks; Medium on the timings (two runs of each build in one container)
- **Evidence:** (1) Task 5.11 asks for a selection, an update of every row's prop and a flush of
  many leaf blocks "in Rust's own engine-steps benches", and the shell's bytes per slot in both
  runtimes; part 9 says "Not done" for both (`design.md:2022`) and part 10 says the Rust heap per
  row was not measured. The task is ticked. (2) Task 5.7 asks *As built* to list every script and
  probe that reaches native stack exhaustion in each runtime; part 8 lists Rust's, and nothing
  lists TypeScript's `engine` outcomes. (3) Checked and found as stated: the bundle sizes (205,391
  and 65,900 bytes; 189,246 and 60,619 before), the Rust struct sizes (`Component` 176, `Level`
  216, `Instance` 168, `Held` 184, measured with `size_of` in a scratch test), the census, and
  the heap (`RowView` 3.21 and 3.26 MB before, 2.59 and 2.56 MB after; inline 2.08 and 2.11
  before, 1.89 and 1.91 after). (4) Not as stated: "`RowView` create is back to before ... cold
  (+1%)" (`design.md:2132`); two runs of `steps.mjs` here give 59.41 and 58.67 ms before and
  63.48 and 62.87 ms after, +7% both times, with cold append +5 to +10% and cold select +7 to
  +10%. (5) The reference page says "a row written as a component costs about what the same
  markup written inline costs" (`sites/website/src/content/docs/reference/concepts/sessions.md:252`).
  After the fold `RowView` is 9.3 to 9.6 ms against inline's 7.1 to 7.3 ms on create (+30%) and
  2.57 against 1.90 MB on the heap (+35%); part 10 itself says the 10% heap target is not reached.
  The page's list of what keeps a slot also leaves out the per-slot bound and words the `LEVEL`
  test as a stateful end only.
- **Recommendation:** Untick the parts of 5.7 and 5.11 that are open, or record in the tasks that
  the owner waived them; give the cold create as measured; soften the page's sentence to what the
  numbers support (no slot and no instance, a smaller heap than before, still dearer than inline).
- **Fix:** 5.11's Rust engine-steps benches and the shell's bytes per slot are split into 5.11a,
  unticked and deferred with the reason (no steps bench in `nx-ir-runtime`; tracked in
  `specs/future.md`, *A Steps Bench For The Rust Session Engine*); 5.11's every-row prop update is
  `rowprop`. 5.7's TypeScript list is given in part 11: no script, record, probe or replayed stress
  script ends with the `engine` limit, and the Rust `maxStackBytes` scripts end alike in both. Fresh
  numbers (two interleaved runs per build): `RowView` create 9.47 / 9.51 / 9.88 ms warm and 61.52 /
  62.12 / 63.56 cold (before / as built / after), so part 10's +1% cold held for its build and is
  +3% now; part 11 records them. The reference page now says a component row costs more than inline
  with the numbers (9.9 against 7.2 ms create, 2.6 against 1.9 MB), and its list of what keeps a
  slot names the end past `LEVEL` and the per-slot bounds.
- **Verification:** Tasks: 5.11a is unticked with its reason, `specs/future.md` has *A Steps Bench For The Rust Session Engine*, and part 11 gives 5.7's TypeScript list; no script, probe or replayed stress script here ended with the `engine` limit (but see RF77 for a page that does). Bench, `steps.mjs` on the builds of `d8f5444a`, `12e60a9c` and this one, two interleaved runs each in this container (least; before / as built / after): `RowView` create 9.58 and 10.29 / 9.47 and 9.83 / 9.52 and 9.98 ms warm, 63.42 and 61.46 / 63.49 and 62.00 / 63.66 and 65.69 cold; inline create 7.3 to 8.8 warm and 44 to 47 cold on all three; heap `RowView` 3.22 and 3.29 / 2.57 and 2.50 / 2.34 and 2.56 MB, inline 2.09 and 2.14 / 2.00 and 1.94 / 1.98 and 1.97. So part 11's table is reproduced to within the noise: create is level with before warm and 0 to 5% over it cold, and the reference page's "about 9.9 ms against 7.2 ms" and "2.6 MB against 1.9 MB" stand (the heap came out between 2.3 and 2.6 MB). The page names the end past `LEVEL` and the per-slot bounds.

### ✅ Verified - RF75 The `/undo` difference of the TypeScript replay is reached at 80 iterations, on the fold's own roots, and looks like the runner's model
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** Part 9 leaves 16 replay failures of a thorough run ("the state after the failure
  differs at /undo") for their own fix, as a difference "that the default 40-step runs do not
  reach". With 12 seeds of 80 iterations it is 20 of 1,980 scripts, among them
  `lean-live-tree/main.nx--Exchanged.seed-9` and `Switching.seed-9`, roots of task 5.9, so the
  replay cannot vouch for those runs past the failing step. The one of them that could be run on
  the build of `d8f5444a` (a probe root) fails there the same way, so the fold is not the cause.
  In that script the steps before the failure are a reload, a dispatch, an `undoFlush` that undoes
  the reload, an `undoFlush` that fails with `nx-session-undo`, and then a flush that fails on
  `maxLiveNodes`; the runner expects the dump of the last flushed state, which still held an undo
  record, and the session, rightly by the look of it, holds none after the undone reload. So the
  expectation in `session-runner.mjs` (the state after a failed flush) is probably what is wrong,
  not the engine. No task or issue holds this.
- **Recommendation:** Settle whether the runner or the engine is right for a failed flush after an
  undone reload, fix that one, and then run the thorough replay again so that the fold's roots
  are compared to the end.
- **Fix:** The runner was wrong: after an `undoFlush` that undoes a reload the session holds no undo
  (D6), so `session-runner.mjs` now settles on the pre-reload state with `undo: null`. The thorough
  replay (12 seeds of 80 iterations, 2,100 scripts with the new roots) passes 2,100 of 2,100,
  651,117 steps, `Exchanged.seed-9` and `Switching.seed-9` included. Commit `dd78fa2a`.
- **Verification:** The runner's change is narrow: after an undone reload the dump is still compared whole with the pre-reload state (`session-runner.mjs:684-691`), and the new line changes only the `undo` field of the state a later failed flush must go back to. It cannot hide a difference between the engines, since whether an undo is left shows in the outcome of the next `undoFlush`, which the replay compares with Rust's recorded outcome (the failing scripts have Rust's own `nx-session-undo` there). Run here: `session_stress` with 12 seeds of 80 iterations (metered, release) emitted 2,100 scripts, and the TypeScript replay passes 2,100 of 2,100, 651,117 steps on three runs, the count the fix gives.

### ✅ Verified - RF76 The cases the fold is most exposed in have no script of their own
- **Severity:** Low
- **Confidence:** High that the scripts are missing; the cases themselves pass
- **Evidence:** Every case below was run for this review, folded against unfolded in both
  runtimes, and passes; none is pinned by a script, a stress root or a unit test, so a later
  change to the fold is not held to them. (1) Lowered bounds under change: the bound scripts
  build `Chained`, `Shown` and `Spread` once each; no script takes a kept outer slot over a folded
  inner chain through a prop write, a row move, a branch switch, a drop or a reload. (2) A reload
  that splits or joins a chain in the middle: a level between two levels gains state (the chain
  becomes a level on a component slot and a level below it), and a stateful end loses its state
  (the chain grows by a level and moves to the element); `Reshaping` changes ends only. (3) A
  failure inside a level after the build: a prop computation of an inner level, a default and a
  block end's condition that fail in a flush, with the rollback and the next flush. (4) Three
  levels with an alias through each and a handler at each, in keyed rows that move. (5) One
  declaration folded in two namespaces (the level's shared record and its derived `Made` are kept
  per declaration and namespace). (6) A leaf in a list sink whose item goes from a chain over a
  stateful end to a level on a `for` of no rows and back, with a sibling after it (section 4b's
  path with nothing to set).
- **Recommendation:** Add the probe roots listed at the top of this section as a corpus program
  (they are stress roots as soon as they have scripts), a `.v2` of it for (2), and bound variants
  of two or three of its scripts with steps for (1).
- **Fix:** New corpus program `lean-live-tree-cases` and `.v2` with ten roots and scripts (Rust wrote the
  goldens): (1) `Deep.fold-levels-1`, `Deep.fold-comps-4`, `Sinking.fold-levels-1`,
  `Exchanging.fold-cells-1` and `Splitting.fold-levels-1.reload` (a kept outer slot over a folded
  chain through prop writes, row moves, branch switches, drops and a reload); (2) `Splitting.reload`
  (a middle level gains state, a stateful end loses it, in keyed rows, with the undo); (3)
  `Failing`; (4) `Deep`; (5) `Namespaced`; (6) `Sinking`; plus `Placing`, `Exchanging`,
  `Described`, `Compared` and `Deferring` from the probe list. They are stress roots. No earlier
  golden moved.
- **Verification:** The program, its `.v2` and the scripts are there and pass in both runtimes (`cargo test -p nx-ir-runtime --release`, with and without `--features metered`; `session-scripts` 182 of 182 with 3,516 identity comparisons). The bound variants pin that the bound bites by a census at start (`Deep.fold-levels-1`: 8 placements, 4 folded; `Deep.fold-comps-4`: 12 and 0; `Exchanging.fold-cells-1`: 1 and 2; `Splitting.fold-levels-1.reload`: 6 and 6 against 0 and 12 unbounded), and the `.v2` gives `SplitMid` a state field and takes `JoinEnd`'s away. `Sinking.fold-levels-1` has no census; its start holds no chain, so a census after the step that places one would be needed to pin it, which is a nicety.

## Questions
- RF70: is the slot-wide deferral guard a decision (then the spec changes) or a shortcut to be
  finished before the Mac gate?
- RF72: should the descriptor defect be fixed in this change, since it sits in one of D10's
  kept-slot cases, or raised on its own?
- Answered by the fix, on the owner's standing preference to fix small known gaps in the current
  change: the guard by slot and level is built (RF70), and the descriptor defect is fixed here
  (RF72).

## Summary
- The fold holds what D10 promises wherever it could be observed: 4,968 stress files equal
  between the unfolded and the folded Rust engine, about 400 differential runs equal between the
  two TypeScript builds, lowered bounds included, and the TypeScript replay of the folded emit
  differing only where it differed before the fold. Section 4b's fix is right.
- Open: RF70 (Medium, a TypeScript speed regression of an every-row prop update, and a scenario
  clause that is not met), RF71 (Medium, spec and tasks ahead of the code, one of them visible in
  the bound goldens), RF72 (Medium, a TypeScript stack overflow beside the fold), RF73 to RF76
  (Low).

## Verification of RF70 to RF76 (2026-12-13 15:10)

**Checked:** the fixes of `906bab7d`, `3d23ead1`, `401008c2`, `dd78fa2a`, `311f981a` and `6a1a8a53`
against the review at `dc16c4a5`: the TypeScript sources (`flush.ts`, `journal.ts`, `live.ts`,
`lean.ts`, `engine.ts`, `session.ts`, `lifecycle.ts`), the runner, the new corpus program and its
scripts, part 11 of *As built*, the delta spec and the tasks.
**Run:** `node build.mjs` (leaves `dist` as committed); `session-api` (93), `session-scripts`
(182 of 182), `session-shortcuts`, `session-journal`, `session-meter`, `session-audit`,
`templates`, `session-static-reads`, `session-bundles`, `render-once`, `corpus` and `session`;
`cargo test -p nx-ir-runtime --release` and again with `--features metered`, both green;
`session_stress` with 12 seeds of 80 iterations emitted and replayed in TypeScript (2,100 of
2,100); `bench/steps.mjs` twice on each of three builds. Mutations and probes were made in a
scratch worktree and a scratch directory outside the repository; nothing in the tree was changed
but this file. `OPENSPEC_TELEMETRY=0 openspec validate add-lean-live-tree --strict` passes.

- Verified as fixed: 7 (RF70, RF71, RF72, RF73, RF74, RF75, RF76).
- Reopened: none. RF72 is verified for the case it reported (markup in a descriptor's prop); the
  same walk still overflows on a handler there, which is RF77.
- New findings: RF77 (Medium), RF78 (Low).
- What was asked about the fixes in particular. *RF70, could a marked own computation be skipped,
  and is the tracking undone rightly:* no case was found by reading or by a build that scans
  wherever the set answers "none" (the suites and 651,117 replayed stress steps, rollbacks, undos
  and reloads among them), and the undo's and the copy's parts of the tracking are each held by
  failing tests when removed. *RF72, does the narrowed walk skip what Rust resolves:* no; Rust
  enters sequences and records only. It enters too much, not too little (RF77). *RF73:* the
  recheck runs and catches a wrong creator. *RF75, does the runner hide an engine difference:* no;
  only the `undo` field of the expected state changed, and whether an undo is left is compared
  with Rust through the outcome of the next `undoFlush`. *RF74:* the bench numbers are reproduced
  to within this container's noise.
- Not part of this loop: RF68 and RF69 are still marked fixed and unverified.

## New Findings Discovered During 2026-12-13 15:10 Verification

### ✅ Verified - RF77 TypeScript still overflows the stack on a descriptor in data whose prop holds a handler
- **Severity:** Medium
- **Confidence:** High (run in both runtimes)
- **Evidence:** RF72's fix keeps the walk of `resolveParentHandlers` out of objects of a class,
  and its comment and part 11 say a handler is one ("a value of a class of the runtime's (a
  fragment, a handler)", `runtime/typescript/src/lifecycle.ts:580-583`). A handler is a plain
  object literal that `evalActionHandler` notes in `madeHandlers`
  (`runtime/typescript/src/evaluate.ts:1406-1422`), so `isPlainRecord` is true for it and the walk
  enters its `linked`, `declaration`, `action` and `captured` fields as before. Probe: with
  `component <Holding content:object /> = { <div>{content}</div> }` and
  `component <Btn label:string emits { Go { } } /> = { <Command label={label} onTapped=<Btn.Go /> /> }`,
  a root with state `n` that holds
  `<Holding content={<Btn label="x" onGo=<State.Update n={n + 1} /> />} />` (and the same one
  `Holding` deeper) fails `startSession` with `nx-ir-resource-limit`, limit `engine`, "Maximum
  call stack size exceeded". Rust renders both pages, in `render_once` and in a session (a scratch
  test beside `ir_session_tests.rs`), since its walk passes `Value::Handler` by
  (`crates/nx-ir-runtime/src/component.rs:208-250`). With `|| isActionHandler(value)` added to the
  walk's early return in a scratch build both pages start in TypeScript. Were the walk to end, it
  would also hand `splitHandlerProperties` a copy that is no handler. This is the defect RF72
  reported with a handler in the fragment's place, so it was there before the fold and before the
  fix; it stays in one of D10's kept-slot cases, and part 11's sentence for task 5.7 ("the one
  `engine` outcome the review found was RF72's endless walk, now fixed") holds for the scripts
  only. A handler passed to `pick(<Command … onTapped=… />)` and placed is not affected.
- **Recommendation:** Return a value for which `isActionHandler` holds as it is, before the
  plain-record test (a function reference is already a class). Correct the comment. Add the page
  above as a root of `lean-live-tree-cases` beside `Described`, with a tap of the handler, so that
  both runtimes are held to it.

- **Fix:** `resolveParentHandlers` (`runtime/typescript/src/lifecycle.ts`) returns a value for which
  `isActionHandler` holds as it is, beside the plain-record test, and the comment names handlers as
  values the runtime made. `Described` in `lean-live-tree-cases` (and `.v2`) gains a stateless `Btn`
  that emits `Go` through a `Command`, held by `Holding` once and by a `Holding` in a `Holding`, each
  with `onGo=<State.Update … />`, and its script taps both. Rust wrote the goldens; only template
  numbers moved in the program's other scripts. Self-checked by the fixer: without the fix the
  TypeScript runner fails `Described` (181 of 182), with it 182 of 182 pass and `npm test` exits 0.
  Observation for the verifier (not changed here): both runtimes report the tapped `Btn.Go` as an
  effect to the host rather than running the `onGo` update; see RF79.
- **Verification:** `resolveParentHandlers` returns a value for which `isActionHandler` holds before it
  walks (`lifecycle.ts:593`); `isActionHandler` is membership of `madeHandlers`, a `WeakSet` only
  `evalActionHandler` adds to, so no record a host wrote passes for one. With the test removed in a
  scratch build, `Described` fails at its start with `nx-ir-resource-limit`, limit `engine`, as do
  most scripts of the probe program of RF79's verification, which hold handlers in descriptors one
  and two records deep; with it, `npm test` exits 0 (182 of 182 scripts). Rust needs
  no change (`component.rs:208-250` passes `Value::Handler` by). One sentence is now short by one:
  `design.md:2312-2313` still says the one `engine` outcome the review found was RF72's (RF81, 3).

### ✅ Verified - RF78 `dist/src/session/index.readable.js` was committed, and is already stale
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `906bab7d` adds `runtime/typescript/dist/src/session/index.readable.js` (481,972
  bytes, 13,855 lines), the unminified guarded bundle that `build.mjs` writes only under
  `NX_SESSION_READABLE` (`build.mjs:132-139`), used for part 11's CPU profile. It is under `dist`,
  which the package's `files` publishes. A plain `node build.mjs` does not write it, so nothing
  keeps it in step: the committed file has no `ownMarked` in it (it was written before the second
  half of RF70's fix), and building with `NX_SESSION_READABLE=1` at this commit changes it. No
  test, script or document reads it.
- **Recommendation:** Remove the file from the tree and ignore it (`.gitignore`, and
  `!dist/src/session/index.readable.js` in the package's `files` if it is ever to be kept).
- **Fix:** The file is removed from the tree (`git rm`). Nothing else writes or reads it; a build
  with `NX_SESSION_READABLE=1` writes it as an ignored file (`dist/` is ignored; it had been force-added).
- **Verification:** No `index.readable.js` is tracked, `runtime/typescript/.gitignore:1` ignores it, and
  after `NX_SESSION_READABLE=1 node build.mjs` in a scratch clone `git status` shows nothing. A plain
  `node build.mjs` at the head leaves the tree clean, so `dist` is in step with `src`. One thing is
  left of the recommendation's second half: `npm pack --dry-run` after such a build lists the file
  (485 kB), since `files` names `dist` (RF81, 4).

### ✅ Verified - RF79 A handler prop of a stateless component held in data escapes to the host
- **Severity:** Medium (the handler is dropped without a diagnostic and its action reaches the host;
  older than this change)
- **Confidence:** High (traced to `descriptor` in both engines; probed at `main` and `d8f5444a`)
- **Evidence:** In `Described`, `<Holding content={<Btn label="Inner" onGo=<State.Update on={!on} /> />} />`:
  tapping the `Command` inside `Btn` (which emits `Btn.Go`) gives, in both runtimes, an effect
  `{ action: Btn.Go, component: Btn }` and no batch, so `onGo`'s update does not run
  (`main.nx--Described.expected.json`, the last four steps). Whether a descriptor held in data
  keeps the handlers written on it, and whether this predates the fold, is not checked.
- **Recommendation:** Compare with the same `Btn` placed directly and with the build at `d8f5444a`
  and `main`; if it predates the fold, raise it on its own; if the fold changed it, fix it here.
- **Analysis:** A defect, older than the fold and this change. The semantics are not open: data that
  holds a descriptor places "a component instance there … with the descriptor's fields as props"
  (`reactive-runtime`, "A construction that yields a node is a fragment until it is placed"), and
  of every instance "a handler property SHALL NOT be a prop: the instance SHALL hold it in a table by
  emit" ("An authored component is an instance with prop and state cells"); a dispatch runs an
  emitted action through that table "against that handler's own owner" ("A dispatch runs each
  handler against its owner and routes what it returns"). A handler keeps where it was written, whoever places the markup (`environment-values`, "A handler
  placed by another body sees where it is written"; `component-action-handlers`, "A handler made by
  deferred markup captures the overrides where the markup was written"), and nothing says a
  descriptor drops it. Both engines' `descriptor` placement (`place.rs`, `place.ts`) split the
  handler properties off the descriptor's fields and discarded them, so the placed instance's emit
  table stayed empty and `Btn.Go` fell through to the host. The same `Btn` placed where it is written
  runs `onGo` (the `Deep` chain of this program is that shape and pins it). A probe program with a
  `Btn` placed directly and one held by `Holding`, run in scratch worktrees, gives at `origin/main`
  (`9f4dfd16`) and at `d8f5444a` an update for the direct one and the `Btn.Go` effect for the held one,
  as at this change's head before the fix; the code is the same at all three. `renderOnce` and
  `evaluate` dispatch nothing, and the instance lifecycle (`initialize_component`) keeps the handler
  in the descriptor it reports, as an `ActionHandler` token the host resolves through the parent
  (`results.json`: `Btn … onGo: { $type: ActionHandler, token: h1-3 }`), so only the session was
  affected.
- **Fix:** On the owner's standing preference to fix small known gaps here, both engines' `descriptor`
  placement now writes the placed instance's emit table from the handlers the descriptor's
  construction bound (`place.rs`: from `split_handler_properties`; `place.ts`: from the resolved
  props, as `setProps` does), so the handler runs against the instance whose body wrote it, reading
  its state live. `Described`'s script taps `Inner` once more after `Deeper`: its goldens now show the
  update and the `Holding` flipping between `<b>a</b>` and `<i>b</i>` on each tap, with no effect; Rust
  wrote them and TypeScript writes them byte for byte (182 of 182). Only `Described`'s goldens and its
  entries in `identity/lean-live-tree-cases.json` moved. The unit test
  `a_handler_on_a_component_use_held_in_data_runs_when_the_use_is_placed` (`session/mod.rs`) taps
  `Inner`, `Deeper`, `Inner` and fails without the fix with the `Btn.Go` effect.
- **Verification:** Both engines write the placed instance's emit table from the handlers the
  descriptor holds, by emit, after the same checks (`place.rs:2688-2699`, `:2726`;
  `place.ts:1823-1836`), and nothing else of the placement changed. Without the write, in scratch
  builds, Rust fails the unit test and `Described`'s golden, and TypeScript fails `Described` at
  step 6, each with the `Btn.Go` effect. Probed with a scratch corpus program of nine roots and 16
  scripts, written by Rust (whose runner also checks every step against the rebuild model) and
  replayed by TypeScript's guarded, metered and in-process runs byte for byte (207 of 207 with the
  corpus). The handler runs against the instance whose body wrote it, reading its state live, with:
  a descriptor a state default made, placed at once and a second time later by an `if` (both
  instances patch the root); keyed rows whose handler captures the row, reversed and replaced (each
  tap sets the tapped row's id); a prop the handler captures by value, changed twice (the next tap
  emits the new value, so the placed instance is replaced with the descriptor); a chain (`Btn2`
  over `Btn`) in a descriptor, alone and inside `Holding`; a descriptor a child's body made, carried
  to the parent's state by an emit and placed by the parent (the tap patches the child, not the
  parent); realized items whose items are a state-held descriptor and a `Holding` of one; after an
  undo of a flush and of a replacement of the owner; and after a reload, one that keeps the state
  (`Rows`, `Capture`) and one that does not, with an undo of a flush after it. A reload starts over every instance whose state holds a handler, so no
  handler of the old program is run. Of these, the state-held, keyed, captured-prop, chain,
  carried and state-fed realized cases gave the emit to the host on the build before the fix; the
  others (`pick`, a function that wraps its argument, a `for` in a function, realized items whose
  items a body wrote) place fragments, never went through `descriptor`, and worked before. No other
  placement drops handlers: `descriptor` is the one caller that places a component from a record
  (`place.rs:902-911`, `place.ts:770`), and the other calls that discard the split
  (`component.rs:997`, `lifecycle.ts:239`, `rootProps` at `place.ts:1877`) take a host's props,
  which hold no handler. What is not sensible is a handler that has no live owner when it runs: a
  descriptor a handler's run made, which is how a held descriptor is swapped, and one whose owner
  was since replaced. Both runtimes give its state update to the host. That is older than the fix
  and the same for a handler on an external element, so it does not reopen this finding: RF80. The
  pins cover one shape: RF81.

## Verification of RF77 to RF79, RF68 and RF69 (2026-12-13 18:45)

**Checked:** the fixes of `882b6457` (RF77, RF78), `2b1dd53f` (the producer goldens) and `967b87b3`
(RF79) against the review at `af92b296`, and RF68's engine fix (`0e2135c8`) and RF69's text
(`3ee80333`), which were still marked fixed: `lifecycle.ts`, `place.ts`, `place.rs`, `dispatch.rs`,
`dispatch.ts`, `engine.rs`, `flush.rs`, `flush.ts`, the corpus program and its scripts, the delta
spec, the design and the tasks.
**Run:** `node build.mjs` (leaves `dist` as committed) and `npm test` in `runtime/typescript` (exit
0; 182 of 182 session scripts); `cargo test -p nx-ir-runtime --release` and again with
`--features metered`, both green; `OPENSPEC_TELEMETRY=0 openspec validate add-lean-live-tree
--strict` passes. In a scratch clone outside the repository: a corpus program `rf79-probe` (and a
`.v2` for reloads) emitted by `ir_corpus`, its scripts recorded from TypeScript runs, the goldens
written by Rust with `NX_UPDATE_CORPUS=1` (no golden of the repository moved) and replayed by
TypeScript (207 of 207); the same probes on the `dist` of `2b1dd53f`; and three mutations (the
RF77 test removed, the emit table left empty in TypeScript and in Rust). Nothing in the tree was
changed but this file.

- Verified as fixed: 5 (RF68, RF69, RF77, RF78, RF79).
- Reopened: none.
- New findings: RF80 (Medium), RF81 (Low).
- What was asked about RF79 in particular. *Are Rust and TypeScript identical:* yes, byte for byte
  on every probe script, and their outcomes agree in the two cases the script runner cannot record
  (RF80). *The right owner:* yes wherever the handler has a live owner: held in state and placed
  later, placed twice, in keyed rows, in a realized item, through a chain, written by a child and
  placed by the parent, and across an undo and a reload. *A handler of a since-replaced owner:* it
  is not reported stale and does not fail; it runs with no owner and its `State.Update` reaches the
  host with no component name (RF80). A descriptor a handler's run made behaves the same, which
  means a held descriptor that a tap swaps for another loses its handlers' owner. *The same drop
  elsewhere:* none found; `descriptor` is the only placement of a component from data, and realized
  items, levels and `pick` either reach it or place fragments, which always kept their handlers.

## New Findings Discovered During 2026-12-13 18:45 Verification

### ⏭️ Deferred - RF80 A handler with no live owner gives its owner's state update to the host
- **Severity:** Medium (an update is lost without a diagnostic and an internal record reaches the
  host; older than this change, and RF79's fix puts component descriptors on this path)
- **Confidence:** High (run in both runtimes, on the head and on the build before RF79's fix)
- **Evidence:** A handler's owner is found from the scope that made it
  (`dispatch.rs:41`, `dispatch.ts:117`). A handler made while a handler runs has no scope
  (`eval.rs:2418`, `scope_now` outside a computation; `evaluate.ts:1420`), and `owner_of` gives none
  for a scope whose slot is gone (`engine.rs:2263-2265`). With no owner every value the handler
  returns is an effect with no component name (`dispatch.rs:149-152`, `dispatch.ts:168`), a state
  update included. Probes, the same in Rust and TypeScript:
  (1) `state { n:int = 0 held:object = <Btn label="default" onGo=<State.Update n={n + 1} /> /> }`
  with `{held}` and
  `<Command label="Swap" onTapped=<State.Update held=<Btn label="swapped" onGo=<State.Update n={n + 10} /> /> /> />`:
  the default's `Btn` patches `n`; after `Swap`, with `n` 3, each tap of `swapped` gives the effect
  `{ component: null, action: { $type: "Stored.State.Update", n: 13 } }`, no batch, and `n` stays 3.
  (2) A stateful `Maker` writes `<Btn … onGo=<State.Update k={k + 1} /> />` as a prop of a child
  that emits it to the root, which holds it in state and places it. While that `Maker` lives the
  tap patches its `k`. After the root's `if` replaces it with another `Maker`, the tap gives
  `{ component: null, action: { $type: "Maker.State.Update", k: 1 } }` on every tap; an undo of the
  replacement makes it patch again. (3) The same without a component descriptor, on the build
  before RF79's fix too: `<State.Update held=<Command label="made2" onTapped=<State.Update n={n + 10} /> /> />`
  then a tap of `made2` gives `Analog.State.Update` with no component. Before RF79's fix (1) and (2)
  gave `Btn.Go` with component `Btn`; now they give an update record of a component the host never
  named, marked as the root's. The spec gives no rule: "A dispatch runs each handler against its
  owner and routes what it returns" names no owner only for the root entrypoint and a realized
  item's function body, and "an update record of its owner's state" has no case for no owner. The
  rebuild model cannot hold case (2): Rust's script runner stops at the flush that replaces the
  owner (`tests/common/model.rs:129`, "handler 2 leaves other effects than the rebuild model's":
  the session gives the effect, the model none), so no golden can pin it as it stands.
- **Recommendation:** Decide the rule and write it in `reactive-runtime` beside the dispatch
  requirement. For a handler a handler's run makes, the least surprising rule is the owner of the
  running handler when the new handler's node names that owner's declaration (`Handler.owner`),
  so that a swapped descriptor and a swapped external element behave as the default's do. For a
  handler whose owner is gone, either report its token's dispatch as stale or fail it with a
  diagnostic, and in no case give a `State.Update` to the host. Then teach the rebuild model to
  carry a state-held handler's owner (or exempt such handlers from its tap), and pin (1) to (3).
  It predates the fold; under the owner's preference to fix small known gaps here it fits this
  change, otherwise raise it on its own.
- **Decision:** The owner chose a separate change (2026-12-13): the rule is older than this
  change and the fold does not touch it. Filed in `specs/future.md` under *A handler with no live
  owner*, with this finding's probes and recommendation. Codex's implementation review reports the
  same defect (its finding 2).

### ✅ Verified - RF81 Small points left by RF77 to RF79
- **Severity:** Low
- **Confidence:** High
- **Evidence:** (1) *RF79's pins.* `Described` and the unit test hold one shape: a descriptor a body
  wrote as `Holding`'s `content`, once and one `Holding` deeper, with a handler that reads state.
  Nothing in the corpus places a descriptor from state (at once, later, twice), in keyed rows with
  a captured row, with a captured prop that changes, with a chain as the descriptor's component,
  carried by an emit to another instance, or as a realized item's item, nor takes one through an
  undo or a reload. Each of these went through `descriptor` and gave the emit to the host before
  the fix, and each passes in both runtimes now (RF79's verification). (2) *No scenario.* The delta
  spec has no scenario for a handler on a descriptor placed from data; RF79's analysis derives it
  from three requirements. (3) `design.md:2312-2313`: "The one `engine` outcome the review found
  was RF72's endless walk, now fixed"; RF77 was a second. (4) After a build with
  `NX_SESSION_READABLE=1`, `npm pack --dry-run` in `runtime/typescript` lists
  `dist/src/session/index.readable.js` (485 kB): `package.json`'s `files` names `dist` and excludes
  only `dist/test`, and `build.mjs:131-133` says the file "is no part of the package".
- **Recommendation:** (1) Add a root or two to `lean-live-tree-cases` with scripts: a descriptor
  with a handler as a state default placed directly and under an `if`; a keyed `for` whose body is
  `<Holding content={<Val … onSet=<State.Update sel={row.id} /> />} />` with a reorder; a stateless
  component whose held descriptor's handler captures a prop that the root changes; and one
  `undoFlush` and one reload among the steps. (2) Add a scenario to "A dispatch runs each handler
  against its owner and routes what it returns", or to the fragment requirement, for a component
  use held in data and tapped after it is placed. (3) Name RF77 in the sentence. (4) Add
  `!dist/src/session/index.readable.js` to `files`.
- **Fix:** (1) `lean-live-tree-cases` (and `.v2`, the same text appended) gains five roots, each
  of whose handlers has a live owner when it runs, so none reaches RF80: `HeldDescriptor` (a
  descriptor held by a state default, placed at once and a second time under an `if`, and a chain,
  `Btn2` over `Btn`, inside `Holding` held by another default), `KeyedHeld` (keyed rows whose
  `Holding` holds a `Val` whose handler captures the row, reversed and replaced), `CapturedProp` (a
  stateless `Mid` whose descriptor's handler captures its prop `p`, which the root changes),
  `Carried` (a descriptor `Maker`'s body writes, carried by `Emitter`'s emit to `Carried`'s state and
  placed there: its tap patches `Maker`'s `k`) and `HeldItems` (a realized `List` whose items are a
  state-held descriptor and a `Holding` of a chain). Ten scripts, recorded from TypeScript runs:
  one per root, `HeldDescriptor.undo` and `Carried.undo` (undos of a flush), and
  `HeldDescriptor.reload` (its state holds a handler, so the reload starts it over),
  `KeyedHeld.reload` and `CapturedProp.reload` (state kept), each with an undo of a flush after the
  reload. Rust wrote the goldens (`ir_corpus`, metered `session_scripts`; the producer goldens of
  `nx-value-stream` did not move) and every step's effects are empty, so every tap patches its
  writer's state. Moved: `lean-live-tree-cases`'s and `.v2`'s images and explained text,
  `operations.json`, `origins.json` and `results.json` (new entries), `manifest.json` (the program
  now has a realized list, among other features) and `identity/lean-live-tree-cases.json` (new
  entries only; every existing entry is as it was). No existing script's golden moved. TypeScript
  writes the new goldens byte for byte (192 of 192 session scripts). `corpus.test.mjs`'s
  `stableJson` writes a handler by what names it and what it captured: comparing the state of a
  lifecycle whose state holds a handler (`HeldDescriptor`, `HeldItems`) entered the linked
  program, which refers to itself, and overflowed the test's stack. The Rust stress test's reload
  check (`session_stress.rs`) compared every instance of the new build with the clone's; below an
  instance that starts over the instances follow its initial state (`Carried` placed the `Btn` its
  state held and starts over with `<b>none</b>`), so it now compares the instances outside those
  that started over. 12 seeds of 80 steps pass, and 740 of 740 emitted stress scripts (4 seeds)
  replay in TypeScript. (2) The delta spec's dispatch
  requirement gains "A handler on a component descriptor placed from data runs against its
  writer". (3) `design.md` names RF72's and RF77's `engine` outcomes. (4) `files` in
  `runtime/typescript/package.json` excludes `dist/src/session/index.readable.js`; after
  `NX_SESSION_READABLE=1 node build.mjs`, `npm pack --dry-run` lists 84 files and not the readable
  build (which was then removed and the package built again).
- **Verification:** All four parts hold at `6643d681`. (1) The five roots and ten scripts are in
  `lean-live-tree-cases` and pass in both runtimes (Rust default and metered; TypeScript 201 of 201).
  With RF79's fix taken out of TypeScript in a scratch clone (the emit table of `place.ts` left
  empty) all ten new scripts fail, with `Described`, so they pin it. (2) The scenario "A handler on a
  component descriptor placed from data runs against its writer" is in the delta spec
  (`spec.md:1222-1231`) and `openspec validate --strict` passes. (3) `design.md:2313` names RF72's
  and RF77's outcomes. (4) After `NX_SESSION_READABLE=1 node build.mjs`, `npm pack --dry-run` lists
  84 files and no `index.readable.js`.

## Codex implementation review of D10 and RF68

An independent Codex pass (`gpt-6.3-astra`, high effort) over the implementation at `62ee1cd1`,
made without reading this file, is in `review-codex-impl.md`. Each of its eight findings was
checked again against the head it was given at (`a9f28e4e`, the same engine code) in both
runtimes, by reading and by running: the probes below are corpus scripts of a new program,
`lean-live-tree-fixes`, whose goldens Rust wrote, replayed by TypeScript before and after each fix.
They are numbered in Codex's order, #1 as RF82 to #8 as RF89; #2 is RF80, which the owner deferred
to its own change, and is recorded as its duplicate.

### ✅ Verified - RF82 TypeScript's `carry` gives a written slot the saved tree's capture cells (Codex impl #1)
- **Severity:** High (a computation goes stale after a failed flush or an undo; TypeScript only)
- **Confidence:** High (run in both runtimes)
- **Evidence:** `carry` (`runtime/typescript/src/session/flush.ts:1034-1072`) writes each capture
  through `write`, which returns at once for an equal value (`flush.ts:79`) and so takes no
  writable part. It then reads `made = live.madeAt(id)`, the `Made` of the tree the flush forked,
  and when the stamps, environment or around differ builds `now = { ...made, … }` (`flush.ts:1052`)
  and assigns it to `writableLevel(id).made`, `writableInstance(...).made` or
  `writableComponent(...).made`. The barrier had just copied that part's capture cells
  (`cloneMade`, `live.ts:756-757`); the assignment puts the shared ones back. A later `record` of a
  reader of the capture (`live.ts:1308-1330`) then joins or leaves the readers of the saved tree's
  cell. The own-part case is older than the fold (`d8f5444a`); D10 adds the level case. Rust writes
  the writable `Made` in place (`made_at_mut`, `session/flush.rs:986-995`, through
  `Arc::make_mut`), so it keeps its copy. Probe (`lean-live-tree-fixes`' `Stamping`): `wrapped(k)`
  and `shown(k)` make a `<b>` and a `Shows` whose hole or prop reads the captured `k` only under
  `env.mode == "use"`, placed by `Holding` under `provide env.mode={m}`. A flush that sets `m` to
  `"skip"` and fails (`Fail`, a division by zero in `Divides` after it), or that succeeds and is
  undone (`Mode`, then `undoFlush`), leaves both holes reading `k` in their records and absent from
  `k`'s readers; the next `Next` (`p` to 2) then shows `1` in both in TypeScript and `2` in Rust.
  The undo script's state check names the difference first: the saved slot's capture cell has lost
  its reader (`/flushed/live/slots/6/made/6/0/1/1/0`).
- **Recommendation:** Take the writable part first and build the new `Made` from its own `made`.
- **Fix:** `carry` takes the writable level, instance or component first and writes
  `{ ...part.made, around, environment, stamps }`, so the copied capture cells stay; the old `made`
  is kept for the watcher and entry marks (`flush.ts`). Rust needed nothing. Regression:
  `lean-live-tree-fixes`' `Stamping`, `Stamping.fail` (a failed flush, then the capture changes, the
  stamp changes back and forth, a second failure, a mend) and `Stamping.undo` (an undone flush, then
  the capture changes); before the fix TypeScript fails `Stamping.fail` and `Stamping.undo`, after it
  every script matches Rust's goldens byte for byte.
- **Verification:** The fix is right: `carry` (`flush.ts:1053-1066`) takes the writable level,
  instance or component and spreads that part's own `made`, so the cells `cloneMade` copied stay,
  and the `made` read before is used only for the comparisons and the marks. Rust's `made_at_mut`
  needed nothing. With the old assignment put back in a scratch clone, `Stamping.fail` and
  `Stamping.undo` fail as claimed (`/flushed/live/slots/6/made/6/0/1/1/0: found undefined`) and
  nothing else does; on the head all three scripts match Rust byte for byte. Put back one branch at
  a time, the level branch and the instance branch each fail both scripts, and the component branch
  fails no script of the corpus: the own part of a stateful component is fixed and not pinned
  (RF90).

### ⏭️ Deferred - RF83 A descriptor constructed during dispatch loses its handler's owner (Codex impl #2)
- **Severity:** Medium (as RF80)
- **Evidence:** Codex's finding is RF80's defect: a handler made while a handler runs has no scope
  (`eval.rs:2418`, `evaluate.ts:1418-1420`), so no owner, and its `State.Update` reaches the host.
  Its probe is RF80's probe (1) with `Btn` in place of `Command`.
- **Decision:** A duplicate of RF80, which the owner moved to its own change (`specs/future.md`,
  *A handler with no live owner*). Not fixed here.
- **Verification:** Recorded as RF80's duplicate and not fixed here, as decided: Codex's probe is
  RF80's probe (1), and `specs/future.md` holds the entry (*A Handler With No Live Owner*).

### ✅ Verified - RF84 A slot with no levels loses its computations from `LEVEL` on (Codex impl #3)
- **Severity:** Medium (no program comes near `0x80000` computations in one slot, but the rule that
  such a slot names any index was not kept)
- **Confidence:** High (run in both runtimes)
- **Evidence:** D10 (`design.md:278-286`) and the delta spec let a slot with no levels name any
  computation index. Rust's `comp` and `comp_mut` (`session/live.rs:1482-1490`, `1531-1543`) take
  every index from `LEVEL` for a level's and return `None` through `?` when the slot holds none;
  `comp_place` falls back to the own part. TypeScript's `compOf` and `#setComp` (`live.ts:1542-1552`,
  `1573-1582`; `#setComp` returns without writing) do the same, `runsToSame` and `deferredSite`
  (`flush.ts:140`, `331`) read such an index as a level's, and the journal adds a slot to
  `#ownMarked` only for an index below `LEVEL` (`journal.ts:632-634`, `735-738`). Probe: a provide
  block of `0x80000` overrides (computations 0 to `0x80000`, no levels): the record of `0x80000`
  is not found, a run's `record` and `verify` write nothing and a mark is not taken, in both
  runtimes; `0x7ffff` is found.
- **Recommendation:** Read the level range only on a slot that holds levels, in every lookup,
  write, mark, deferral and undo.
- **Fix:** Rust's `Live::names_level` (an index from `LEVEL` on a slot with levels) guards `comp`,
  `comp_mut` and `comp_place`. TypeScript's `Live.namesLevel` guards `#setComp` and `deferredSite`,
  `compOf` and `runsToSame` test the slot's levels inline, `mark` adds the slot to `#ownMarked` for
  an index from `LEVEL` on a slot with no levels, and an undo that puts a mark back adds its slot
  whatever the index (the set is a superset, as before). Regression, at the real boundary in both
  runtimes: `a_slot_with_no_levels_holds_computations_at_level_and_past_it_as_its_own_parts`
  (`session/mod.rs`) and the `RF84` check of `session-api.test.mjs`, each over a provide block of
  `0x80000` overrides: lookup, place, `record`, a write of `verified` and a mark at `0x7ffff` and
  `0x80000`. Both fail before the fix at `0x80000`. Left as it was: TypeScript packs a computation
  reference as `slot * 0x100000 + index`, so a slot of `0x100000` computations or more would alias
  the next slot's; Rust has no such bound. No program comes near either.
- **Verification:** Every test of `LEVEL` in both runtimes was read again: Rust's `comp`,
  `comp_mut` and `comp_place` go through `names_level` (`live.rs:1484-1489`), and TypeScript's
  `compOf`, `#setComp`, `compPlace`, `levelOfComp`, `runsToSame`, `deferredSite` and the journal's
  `mark`, undo, `holdsMark` and `clearSlot` all read the level range only on a slot with levels (the
  last two loop `levelComputations`, which is 0 there, and then the own part's whole count). With
  the guards taken out in a scratch clone, Rust's
  `a_slot_with_no_levels_holds_computations_at_level_and_past_it_as_its_own_parts` and
  TypeScript's `RF84` check both fail at `0x80000`; both pass on the head. The delta spec states the
  rule.

### ✅ Verified - RF85 Equal data that holds fragments is replaced (Codex impl #4)
- **Severity:** Medium (state and handler tokens inside the data are dropped; older than the fold)
- **Confidence:** High (run in both runtimes)
- **Evidence:** The delta spec (`spec.md:741-746`, `899-915`) compares a fragment inside data, and
  every cell, as *the same fragment*. TypeScript's `sameWritten` returns `false` for any fragment
  (`engine.ts:2767-2769`), and Rust's `Engine::same` (`session/flush.rs:65-73`, whose comment says
  "with fragments compared as the same fragment") calls `kept::same_written`, which has no fragment
  case and reaches `_ => false` (`kept.rs:445`). A component written as another's prop is a
  descriptor record whose `content` field holds a fragment, so every rerun of the prop rebuilt it.
  Probe (`lean-live-tree-fixes`' `Equaling`): `Holding`s of `<Holding content={if on { tapper() }
  else { tapper() }} />`, of `if on { heldTapper() } else { heldTapper() }` and of a `<b>` alike;
  after a tap of each `Tapper` (`t 1`, `h 1`), `Flip` writes a 192-byte batch that builds every
  `Tapper` again at `t 0` and `h 0`, with new handler tokens, in both runtimes.
- **Recommendation:** Compare fragments in session data as the spec's *same fragment*.
- **Fix:** Contained to what the session compares: Rust's `kept::same_data` (`Engine::same`) and
  TypeScript's `sameData`, used at every place Rust's `Engine::same` was (a cell write, a prop or
  stamp entry, a provide's override, `carry`'s stamps, environment and around, a leaf's tail and
  items, a branch leaf's value, a descriptor's carried entries), compare two fragments by module,
  declaration, node, template, tnode, namespace, deferred formula, creating scope and `through`,
  then their captures slot by slot, stamps, around and data environment, each part again as
  `same_data`. `same_written` and `sameWritten`, which the kept-result store and the meter-charged
  comparisons use, are unchanged, as is `==`. Regression: `Equaling` flips three times with taps
  between: before the fix every `Flip` rebuilds the `Tapper`s (both runtimes); after it every `Flip`
  writes no batch and the taps count on (`t 2`, `h 2`). Golden moves: fuel and meter only, no batch:
  `leaf-listed-body`'s `Picked` (steps 3 and 5, fuel 10 to 9 and 6 to 5) and `Shapes` (29 to 27, 17
  to 15), `lean-live-tree`'s `Positions` (48 to 45, 28 to 25) and `realized-items`' `Holding`
  (steps 6, 10 and 12: 9 to 7, 11 to 10, 7 to 6): a prop or cell that held a fragment and was
  written the same one no longer reruns its readers. TypeScript matches the moved goldens.
- **Verification:** Read and probed for a value wrongly taken as the same, and for a difference
  between the runtimes; none found. *The test.* `same_fragment` (`kept.rs:406-452`) and
  `sameFragment` (`engine.ts:2772-2789`) compare the same parts in the same way: module (Rust's
  index, TypeScript's linked module), declaration, node, template, tnode, namespace, deferred
  formula, `through`, the creating scope with its generation and level, every capture by slot (a
  slot held on one side only differs), the stamps, the around and the data environment, each as
  `same_data`, so `-0`, a NaN and a handler are compared as in a cell before. That is the delta
  spec's *same fragment* and stricter (RF92, 1). Everything a placement reads from a fragment is in
  the test but its call depth (RF92, 2), and a slot it did not capture is read live from the same
  scope. *The call sites.* The uses of Rust's `Engine::same` and of TypeScript's `sameData` pair off
  one for one (cell write, plain hole, override, `carry`, tail, item, held position, carried
  entries); `same_written`, `sameWritten` and `==` are as they were. *Probes*, roots added to
  `lean-live-tree-fixes` in a scratch clone, goldens written by Rust and replayed by TypeScript byte
  for byte: two functions with the same text (`if on { tapA() } else { tapB() }`) are not the same
  fragment and the `Tapper` is rebuilt at 0 on every flip; a capture that changes (`capped(p)`)
  writes the capture and keeps the instance's state as a leaf's item, and replaces the record with
  its `Tapper` when held in data, while a flip that leaves `p` writes no batch; a stamp that changes
  (`provide env.mode={m}`) is carried to the kept instance (`skip 2`) and replaces the data-held one
  (`skip 0`); an around that changes reaches a handler made in the fragment (its effect reads `skip`
  after the change); 3,000 nested wraps of a state-held fragment in one dispatch fail with
  `maxValueNesting` in both. With the fix taken out, `Equaling` and the four moved goldens fail in
  TypeScript, and Rust's script test fails at the first of them. *The nine moved steps* are right:
  each is the leaf of a component whose prop is written the same fragment again, which no longer
  runs: `Slot`'s `{content}` in `Picked` (steps 3 and 5), `Only`'s and `Kids`' in `Shapes`, the
  three `Slotted` in `Positions`, and `BoxRow`'s `{Item}` in `Holding` (two kept items at step 6, one
  at 10 and 12). In each the fragment reads the changed cell through its scope, so the placed
  component's own prop computation still runs, and no batch byte moved. A stress run (6 seeds of 60
  steps from seed 9001, 1,164 scripts) replays in TypeScript but for one script, whose difference
  is the runner's and older than this fix (RF91).

### ✅ Verified - RF86 A later level's captures are not counted by the cell bound (Codex impl #5)
- **Severity:** Low (no program reaches it) – Medium (where one did, TypeScript's packed cell
  reference would alias the next slot's)
- **Confidence:** High for the gap, High that nothing reaches it today
- **Evidence:** The bound test counts level 0's captures and every level's declared props
  (`place.rs:2092-2120`, `place.ts:1396-1409`), and returns at once for a placement under a reserved
  slot, so a later level whose `Made` is its own keeps its captures as level cells past the count
  (`design.md:2282-2285` says so). TypeScript packs a level cell as `(id * 0x10000 + index) * 8 +
  kind` (`live.ts:125-131`), so an index of `0x10000` is the next slot's 0. Re-checked by running:
  an instrumented build that notes every later level added with captures ran every session script,
  limit probe and the stress test in TypeScript: none, as Codex found none.
- **Recommendation:** Count later captures in the bound, or make their absence an invariant, and
  assert the level cells.
- **Fix:** Both runtimes check a later level again as it is added (`FoldBounds::cells_fit`,
  `cellsFit`): the level cells the levels before it took, its own captures and the props its
  declaration and those after it declare must fit the cell bound; one that does not is placed as the
  reserved slot's own part, a component instance, which ends the chain. For level 0 the test is the
  old one, and with no later captures a later level always fits, so nothing moves. Rust's debug
  build and TypeScript's metered build assert, as each level is added, that its cells end within
  the bound. The delta spec's "the test SHALL never be made inside a chain" gains this exception.
  Regression: the same table of cases in both runtimes (`the_cell_bound_counts_a_later_levels_captures`,
  `session-api.test.mjs`' `RF86`), and the assertions over every script. A script cannot reach the
  case, since no program makes a later level's fragment with captures.
- **Verification:** `folds` in both runtimes (`place.rs:2113-2123`, `place.ts:1414-1419`) makes
  the same test for a placement under a reserved slot: the cells the last level ends at, the
  fragment's captures and `fold.props`; with no later captures it is level 0's sum again, so nothing
  moves, and a level that does not fit takes the path a declaration that does not fold already took.
  The delta spec has the exception. Rust's debug assertion held over every script and the probes of
  this verification (a debug, metered run of `session_scripts`). The two unit tests check only the
  arithmetic of `cells_fit` and `cellsFit`: with `folds` made to return `true` under a reserved
  slot, as before, every TypeScript test still passes. No program reaches the case, which is what
  the finding said; noted in RF92 (3).

### ✅ Verified - RF87 The fuel a failed flush reports differs between the runtimes (Codex impl #6)
- **Severity:** Low (older than the fold)
- **Confidence:** High (run in both runtimes)
- **Evidence:** Rust sets the fuel only when a call's run ends (`session/mod.rs:411-413`), so a
  failed flush reports the call before it; TypeScript sets it in a `finally` (`session.ts:628`), so
  it reports the failed run's. `body-naming-an-abstract-component`: 0 in Rust, 2 in TypeScript
  (`design.md:2002-2005`). TypeScript's own reload already kept the fuel of the call before on
  failure (`session.ts:1182-1191`), and its script runner checks it.
- **Recommendation:** One contract in both runtimes.
- **Fix:** The fuel a session reports is the last call's whose run ended: TypeScript sets it after
  the run, as Rust does, so a failed flush, reset or dispatch leaves it where the call before it left
  it, as a failed reload already did. What the failed run charged is reported only by the metered
  build's test hooks (RF89). The delta spec's guards requirement says so, with a scenario; Rust's
  `fuel_spent` doc too. Regression: both script runners now check, at every failed flush and reset
  of every script (a batch refused for its size excepted, since it comes after a run that ended),
  that the fuel did not move. With TypeScript's old assignment put back, 15 scripts fail on it
  (among them `lean-live-tree`'s `Spelled.fuel-10`, `realized-items`' `Roster`, `rows`'
  `Page.deferred-fuel`, `session-audit`'s `Owed.fuel-96`, the `Toggle.below-peak-*` pairs and the
  new `Stamping.fail` and `Depthed.depth-2`); Rust passes as it was. `failed-call.json` (RF89)
  records 0 after the failure.
- **Verification:** TypeScript sets `#fuel` after `work` and `endCall` (`session.ts:629`) and Rust
  on `Ok` of `call` (`mod.rs:436-438`); a flush with no input sets 0 in both, and a failed reload
  keeps it in both. With the `finally` put back, exactly 15 corpus scripts fail on the runner's
  check and `templates.test.mjs` fails on `failed-call.json`. Beyond the runners' check, the fuel
  before every step of every script (5,559 steps, after failed dispatches, realizations and reloads
  too) was logged from both runners in a scratch clone: every value TypeScript reports is one Rust
  reports at that step of that root. *The `maxBatchCells` exception* is right and was run: a probe
  script whose flush is refused for its size (`maxBatchCells` 200, a batch of 289 cells) reports
  121 afterwards in both runtimes, the fuel of the run that ended, and neither notes a failed call.
  No script of the corpus has such a step (RF92, 4).

### ✅ Verified - RF88 Rust copies a shared empty held record on every record (Codex impl #7)
- **Severity:** Low (memory and allocation only)
- **Confidence:** High (run)
- **Evidence:** `share_held` (`engine.rs:1590-1619`) keeps one record for alike positions, and
  `Live::record` keeps it when nothing changed, but `Engine::record` (`place.rs:582-605`) then
  always takes `comp_mut(at)` to write `verified`, and for a held record that is `Arc::make_mut`,
  which copies it since the cache holds a second reference, even when `verified` is already the
  revision. TypeScript writes only a changed `verified` (`live.ts:1936-1943`). Probe: after
  `lean-live-tree`'s `Rows` is built, none of its 9 held records is shared.
- **Recommendation:** Skip the write when the revision is already recorded.
- **Fix:** `Engine::record` writes `verified` only when it differs. Regression:
  `alike_held_records_stay_shared_until_one_is_written` (`session/mod.rs`): after `Rows` is built
  its rows' alike positions share records (`Arc::ptr_eq`), and a write of one position's record
  copies that one only. It fails before the fix (0 of 9 shared). No golden moves.
- **Verification:** `Engine::record` reads `verified` through `comp` and takes `comp_mut` only
  when it differs (`place.rs:602-608`). With the unconditional write put back,
  `alike_held_records_stay_shared_until_one_is_written` fails; it passes on the head, and no golden
  moved.

### ✅ Verified - RF89 The depth boundary and the events charged before a failure are not pinned (Codex impl #8)
- **Severity:** Low
- **Confidence:** High
- **Evidence:** Task 5.9 and the scenarios "A folded chain at the instance depth limit" and "A body
  that names an abstract component fails where it failed" ask for a folded chain at the exact
  `maxInstanceDepth`, one below it with a template instance in a hole of the `td`, and the fuel and
  meter events the abstract-component fixture's failed flush charged, each against the unfolded
  engine. No script sets `maxInstanceDepth`, and `run.json` records the start's fuel, the
  diagnostic and the tree after the rollback, not what the failed run charged, which both runtimes
  threw away with the run (RF87).
- **Recommendation:** Add the depth cases and a test-only trace of the failed run, compared with
  the unfolded engine in both runtimes.
- **Fix:** (1) `lean-live-tree-fixes`' `Depthed` places, under the root's one template instance,
  `DepthChain` over `DepthEnd` (one `td`) and `DepthHeldChain` over `DepthHeld`, whose `td` holds
  an `if` whose branch is a template instance. `Depthed.depth-1` (`maxInstanceDepth` 1) fails both
  placements with `maxInstanceDepth` at the outer placement, with no prop run or `component` event
  in the step; `Depthed.depth-2` builds the first chain (two levels and the `td`) and fails the second
  at the template instance in the `td`'s hole. `.unfolded` twins run the same steps with folding off
  (`foldBounds.levels` 0): their goldens are byte for byte those of the folded scripts, meter
  included. (2) A test-only hook gives what the last failed run charged: Rust's metered
  `Session::take_failed_call` (from a thread-local the call writes when its run fails) and
  TypeScript's metered `$session.takeFailedCall` (the meter's counts past the call's saved ones,
  taken before they are put back). `a_failed_flush_charges_what_the_unfolded_engine_charged`
  (`session_scripts.rs`) runs the abstract-component fixture folded and with folding off, checks they
  agree, and writes `specs/ir-templates/run/failed-call.json`: the diagnostic, 2 fuel, the meter
  sites (one hole run of the `if`'s template, one `component` event of `Shell`), the start's 3 fuel,
  0 fuel reported after the failure and 3 live nodes after the rollback. `templates.test.mjs` checks
  the same, folded and unfolded, in TypeScript's metered build.
- **Verification:** The `.unfolded` twins are byte for byte the folded goldens (`cmp` of the
  `.expected.json` and `.nxcs` pairs), and `failed-call.json` is checked by both runtimes, folded
  and unfolded. The hooks were then run over every failed step of the corpus in a scratch clone
  (46 steps): the fuel and the sites TypeScript's `takeFailedCall` gives are those Rust's
  `take_failed_call` gives at each. For `Depthed.depth-1` both failed runs charged 1 fuel, the
  `if`'s hole run of `Depthed`, with no prop run and no `component` event, folded and unfolded
  alike; `depth-2`'s failure charged 5 fuel with the same sites either way. The goldens themselves
  do not show that, since a failed step records no meter (RF92, 5).

## Verification of RF81 to RF89 (2026-12-13 22:20)

**Checked:** the fixes of `e304732d` (RF81), `b6508257` (RF82, RF84 to RF88), `7f5f401c` (the corpus
program `lean-live-tree-fixes` and `failed-call.json`) and `6643d681` (the record of RF82 to RF89),
against `review-codex-impl.md`, the delta spec and the design: `kept.rs`, `flush.rs`, `live.rs`,
`place.rs`, `engine.rs`, `session/mod.rs`, `engine.ts`, `flush.ts`, `live.ts`, `journal.ts`,
`place.ts`, `session.ts`, both script runners and the new tests.
**Run:** `cargo test -p nx-ir-runtime --release` and again with `--features metered`, both green
(after `cargo clean` of the three crates); `npm test` in `runtime/typescript`, exit 0 with `dist`
left as committed (201 of 201 session scripts, 95 session API checks); `OPENSPEC_TELEMETRY=0
openspec validate add-lean-live-tree --strict` passes. In a scratch clone outside the repository:
each fix taken out in turn and the tests run again (TypeScript: RF79's emit table, `carry` whole
and one branch at a time, `sameData`, the `LEVEL` guards, the `finally`, `folds` under a reserved
slot; Rust: `names_level`, `same_data`, the write of `verified`); nine probe roots added to
`lean-live-tree-fixes` with their scripts, the goldens written by Rust (`NX_UPDATE_CORPUS=1`, a
debug metered build, so RF86's assertion ran) and replayed by TypeScript byte for byte; both runners
made to log the fuel before every step and what each failed step's run charged, and the logs
compared; and a stress run (6 seeds of 60 steps from seed 9001) emitted by Rust and replayed by
TypeScript. Nothing in the tree was changed but this file.

- Verified as fixed: 8 (RF81, RF82, RF84, RF85, RF86, RF87, RF88, RF89).
- Reopened: none.
- RF83 is recorded as the duplicate of the deferred RF80 and is left deferred.
- New findings: RF90 (Low), RF91 (Low), RF92 (Low). None is a defect of an engine.
- Each regression test fails on the old code where the fix says so: `Stamping.fail` and
  `Stamping.undo` (RF82, TypeScript), the two `LEVEL` tests (RF84, both runtimes), `Equaling` and
  the four moved goldens (RF85, both runtimes), 15 scripts and `failed-call.json` (RF87,
  TypeScript), the sharing test (RF88, Rust), and RF81's ten scripts with RF79's fix taken out. RF86
  and RF89 claim no test that failed before; RF86's tests hold the arithmetic only (RF92, 3).
- What was asked about RF85 in particular. *Two different values taken as the same:* not found.
  The test compares everything a placement reads from a fragment but its call depth, a different
  construction with the same text is rebuilt, and a changed capture, stamp or around is written or
  replaces the data as the spec gives, the same in both runtimes. *Rust against TypeScript:* the two
  tests compare the same parts, their nine call sites pair off, and every probe's goldens are equal
  byte for byte. *The nine moved steps:* each is a leaf that was run again for a prop written the
  same fragment and reconciled to nothing; the batches did not move.
- What was asked about RF87 in particular. The fuel is set only when a run ends, in both runtimes,
  and agrees at every step of every script. A batch refused for its size comes after its run
  ended, so the fuel is that run's in both (121 in the probe): the exception in the runners is
  right, and no corpus script reaches it.

## New Findings Discovered During 2026-12-13 22:20 Verification

### ✅ Verified - RF90 RF82's fix of a stateful component's own part is pinned by no script
- **Severity:** Low (a test gap; the code is right)
- **Confidence:** High (run)
- **Evidence:** `carry` writes the new `Made` to one of three parts (`flush.ts:1054-1065`).
  `Stamping` places `wrapped(p)`, a template instance, and `shown(p)`, a level. With the old
  assignment put back for the component branch alone (`component.made = { ...made, … }`,
  `flush.ts:1064`) every session script of the corpus passes in a scratch clone, where the same change to the
  level branch or to the instance branch fails `Stamping.fail` and `Stamping.undo`. A probe root
  with a stateful end, `component <SShows q:int /> = { state { z:int = 0 } <p>{q + z}</p> }`,
  `let counted(k:int): object = { <SShows q={if env.mode == "use" { k } else { 0 }} /> }` and
  `<Holding content={provide env.mode={m} { counted(p) }} />` in `Stamping`'s place, run with
  `Stamping.fail`'s and `Stamping.undo`'s steps, passes on the head and fails with that branch put
  back (`/flushed/live/slots/6/made/6/0/1/1/0: found undefined`), so the defect was there and the
  fix mends it.
- **Recommendation:** Add the stateful placement to `Stamping` (or a root beside it) with the two
  scripts.
- **Fix:** `lean-live-tree-fixes` has the verifier's probe as a root beside `Stamping`:
  `StampingStateful` places `counted(p)`, a fragment of the stateful `SShows`, under
  `provide env.mode={m}`, with `Divides` beside it, and `StampingStateful.fail` and
  `StampingStateful.undo` run `Stamping.fail`'s and `Stamping.undo`'s steps (Rust wrote the goldens,
  TypeScript replays them). With the component branch of `carry` put back to the old assignment
  (`component.made = { ...made, … }`, `flush.ts:1064`) both fail in TypeScript, as the verifier
  found: `StampingStateful.fail` step 1 at `/flushed/live/slots/6/made/6/0/1/1/0: found undefined,
  expected 6291456`, and `StampingStateful.undo` at the same path after its undo. No engine source
  changed.
- **Verification:** Verified. `StampingStateful.fail` and `.undo` are `Stamping.fail`'s and
  `.undo`'s steps with the root's name changed, and nothing else. With the component branch of
  `carry` put back (`component.made = { ...made, … }`, `flush.ts:1064`) in a scratch clone, both
  fail in TypeScript at `/flushed/live/slots/6/made/6/0/1/1/0: found undefined, expected 6291456`
  (14 of the program's 16 scripts pass); on the head all 16 pass.

### ✅ Verified - RF91 The TypeScript replay's state after a failed flush is spliced from two dumps whose object numbers differ
- **Severity:** Low (the runner's model; the engines agree. A thorough replay reports a script as
  differing that does not)
- **Confidence:** High (run, and the same on the builds of `a9f28e4e` and `d8f5444a`)
- **Evidence:** After a failed flush or reset `session-runner.mjs:675` expects
  `{ ...settled, inbound, caches: held.caches, itemFailures: held.itemFailures }`: the dump taken
  at the last flush, with two sections of the dump taken before the step. `$session.dump` numbers
  every object in the order it walks them and writes a later holding as `{ $seen: n }`
  (`session.ts:355-405`), and `caches` and `itemFailures` are walked before `undo`. When the
  spliced section holds another number of objects than the one it replaces, every `$seen` in
  `undo` that names an object first seen after it is off by the difference. Stress script
  `realized-items/main.nx--Shaded.seed-9003` (6 seeds of 60 steps from seed 9001; 1,163 of 1,164
  pass): step 72's failed flush "differs at
  `/undo/held/live/slots/9/content/items/0/value/stamps/$seen`: found 364, expected 366". The two
  dumps differ in four `$seen` numbers under `/undo`, each by 2, and in nothing else;
  `settled.itemFailures` is `[[1, ["nx-ir-division-by-zero"]]]` (three objects) and the one before
  the step is `[]` (one). The difference is the same with RF82's and RF85's fixes taken out and on
  the source of `a9f28e4e`, and `d8f5444a` gives the same kind at another path, so it is older than
  these fixes and than the fold. RF75's runs (12 seeds of 80 from seed 1) did not meet it.
- **Recommendation:** Compare what is spliced apart from the rest (dump `caches` and
  `itemFailures` with numbers of their own, or walk them last), or number the expected state again
  after the splice. Then run the thorough replay from more than one base seed.
- **Fix:** The runner numbers no object any more: `seenByPath` (`session-runner.mjs`) rewrites
  every dump it takes, as it parses it, with each `{ $seen: n }` naming the path of the object it
  holds again (the dump's own walk: an array, a map, a set, bytes and an object take a number when
  first met, `{ $program: n }` none), so a state spliced from two dumps names each object as the
  dump after the step does whatever the spliced sections hold. `$session.dump` is unchanged. The
  failed script, `realized-items/main.nx--Shaded.seed-9003` of 6 seeds of 60 steps from seed 9001,
  differed at step 72 on the head as the finding says and passes with the fix. The thorough replay
  then ran from two base seeds, each emitted by the metered release build with every fix here in:
  6 seeds of 60 steps from 9001 and from 5001, 1,206 scripts each, all pass in TypeScript (2,412
  scripts, 574,650 steps on three runs). No engine source changed.
- **Verification:** Verified. The 9001 run was emitted again by a metered release build of the
  head (6 seeds of 60 steps, 1,206 scripts): `Shaded.seed-9003` passes, and fails at step 72 with
  `dumpOf` put back (`found 364, expected 366`); all 1,206 pass. *Could the rewrite hide a
  difference:* no. A number and the path of the first place name the same object within one dump,
  so two whole dumps compare as before; only the splice changes, where the numbers were wrong.
  `seenByPath` repeats the dump's walk (`session.ts:355-405`) outside the engine, so it was
  checked against the engine: with `plain` made to write, beside each `$seen`, the path at which
  it first wrote that object, every reference agrees (1,260,286 in the corpus scripts, 82 million
  in the stress replay), and a reference the walk cannot name throws. The dumps are TypeScript's
  alone (Rust has none), so nothing compared across runtimes moved. What is left as it was: a
  reference from a settled section into `caches` or `itemFailures` is compared by where it points,
  not by what the spliced section holds there; the numbers did the same.

### ✅ Verified - RF92 Small points left by RF82 to RF89
- **Severity:** Low
- **Confidence:** High
- **Evidence:** (1) *The spec's definition is narrower than the test.* "Two fragments SHALL be
  *the same fragment* when…" (`spec.md:749-752`) names the template, the module, the creating
  scope, the captures, the stamps and the around. Both engines also compare the construction node
  and tnode, the namespace, the deferred formula, `through` and, for a record or union root, the
  data environment (`kept.rs:412-451`, `engine.ts:2773-2788`); only `design.md:2376-2379` lists
  them. (2) *The call depth is not compared* (`Fragment.depth`, `NxFragment.depth`), in either
  runtime, and a kept fragment's depth is where its holes' calls start counting
  (`engine.rs:2611`). Two fragments of one construction in one scope with equal captures can differ
  in it only when a recursive function makes the construction at two depths, and then only
  `maxCallDepth` could tell them apart. (3) *RF86's wiring has no test.* The unit tests call
  `cells_fit` and `cellsFit` with a table; `folds` made to return `true` under a reserved slot
  passes every TypeScript test. The assertions as each level is added are the only check, and no
  program has a later level with captures. (4) *No script has a batch refused for its size*, so
  the runners' `maxBatchCells` exception (`scripts.rs:234`, `session-runner.mjs:642`) is never
  taken, and the fuel both runtimes report after one (the run's) is pinned nowhere. (5) *RF89's
  "with no prop run or `component` event"* is true of `Depthed.depth-1` and shown only by the
  hooks: a failed step's golden records no meter, so the twins would stay equal if both engines
  charged an event before the check.
- **Recommendation:** (1) Name the other parts in the requirement, or say "made by the same
  construction". (2) Compare the depth too, or say in the design why it need not be. (3) Leave as
  it is, or drive `folds` from a unit test with a hand-made reserved slot. (4) Add one script with
  `maxBatchCells` below a flush's batch and have the runners check the fuel there against the
  failed run's. (5) Add the `Depthed.depth-1` failures to `failed-call.json`, or record what a
  failed step's run charged in the metered goldens.
- **Fix:** (1) The requirement now names every part both engines compare: the same declaration
  of the same module, construction node, template and template node, namespace, deferred formula
  and `through`, the same creating scope, equal captures, stamped overrides and around, and an
  equal data environment. (2) The call depth is left out, and the requirement says why: it is no
  part of the fragment's value, only where its holes' calls start counting toward the call depth;
  a held fragment the lean tree makes again already has depth 0 (design, part 10); a fragment kept
  for a same one keeps its own depth, so the two differ only where `maxCallDepth` is met, for a
  recursive function that makes one construction at two depths in one scope, and no value differs.
  Comparing it would also need `kept_made` / `keptMade` and the `Made` to carry it, an engine
  change for a guard's boundary alone, so neither runtime changed. (3) `folds` (`place.ts`) is
  exported, and a session API test drives it with a reserved slot made by hand (one or two levels
  that took cells, a lowered cell bound, 0 or 1 captures): with `folds` made to return `true` under
  a reserved slot it fails (`a bound of 7 cells, 1 level(s), 1 captures: found true, expected
  false`). No program reaches that branch with a level that does not fit: a later level's fragment
  is its level's body construction, with no captures. The corpus root `Capped` shows the case
  nearest it: a run's fragment with a capture below a chain (`CapMid`'s body is a call) starts a
  chain of its own and, under `foldBounds.levelCells` 2, keeps its slot (census `folded` 2,
  `placements` 1, against 3 and 0 unbounded, the same in both runtimes). (4) `Growing.cap` sets
  `maxBatchCells` 200 below a flush's batch (the verifier's probe). Rust's runner records the fuel
  after a batch refused for its size in the failed step (`fuel` 121, the run's), and TypeScript's
  runner compares its own with it in place of skipping the check. (5) Both runners record and
  compare what the run of a failed step charged: Rust's metered runner writes it as the step's
  `failedRun` (`take_failed_call`: fuel and meter sites; none when the run charged nothing, and
  none for a call that ended, though a run inside it may have failed and been made again), and
  TypeScript's metered runner compares `$session.takeFailedCall` with it. `Depthed.depth-1`'s two
  failed flushes record 1 fuel, one hole run of `Depthed`'s template, with no prop run and no
  `component` event, and its `.unfolded` twin is still byte for byte the same; a site added to the
  golden fails the replay. 22 goldens gain `failedRun` on their failed steps, nothing else in them
  moved. Engine source: only the `export` of `folds` (no behaviour change). With the three new roots
  the program's stripped image (24,460 bytes) is above the damage sweep's limit, so
  `lean-live-tree-fixes` joins `LEFT_OUT_OF_THE_SWEEP` (`damage.rs`).
- **Verification:** Verified, with RF93 and RF94 opened for wording. (1) The requirement names
  what `same_fragment` (`kept.rs:406-451`) and `sameFragment` (`engine.ts:2773-2790`) compare, part
  for part. (2) The decision is sound, and no outcome moves with it in any probe: see RF93 for what
  was run and for two phrases of the sentence that are not what the engines do. (3) With `folds`
  made to return `true` under a reserved slot the new check fails (1 of 96) and every session
  script still passes. The test is TypeScript's alone: the same change to Rust's `folds`
  (`place.rs:2122`) passes the whole metered release suite, so there only the debug assertion
  holds it, which the finding allowed. (4) With the golden's `fuel` changed to 120, `Growing.cap`
  fails in TypeScript (`the fuel after a batch refused for its size is 121, expected 120`); its
  failed step has no `failedRun`, since no run failed. (5) A `component` site added to
  `Depthed.depth-1`'s first `failedRun` fails the replay (`what the failed run charged differs at
  /sites/1`). 33 failed steps of 23 goldens hold a `failedRun`, and 207 of the stress run's.
  The two hook differences the fix names are looked at in RF94; neither hides anything.

## Verification of RF90 to RF92 (2026-12-14 00:00)

**Checked:** the fixes of `8dac58ab` against the delta spec, the design (part 13) and the code:
`scripts.rs`, `damage.rs`, `place.ts`, `session-api.test.mjs`, `session-runner.mjs`, the new roots
of `lean-live-tree-fixes` and their goldens, and the hooks (`session/mod.rs:66-126` and
`1403-1419`, `session.ts:603-644` and `1475-1480`).
**Run:** `cargo test -p nx-ir-runtime --release` and again with `--features metered`, both green
(after `cargo clean` of the three crates); `npm test` in `runtime/typescript`, exit 0 with `dist`
left as committed (208 of 208 session scripts, 96 session API checks); `OPENSPEC_TELEMETRY=0
openspec validate add-lean-live-tree --strict` passes. In a scratch clone outside the repository:
each fix taken out in turn (the lines above), the 9001 stress run emitted and replayed, the dump
made to write its own paths, four probe programs for the call depth with a sweep of `maxCallDepth`
written by Rust and replayed by TypeScript, and both runners made to record a failed run on steps
that ended too. Nothing in the tree was changed but this file.

- Verified as fixed: 3 (RF90, RF91, RF92).
- Reopened: none.
- New findings: RF93 (Low) and RF94 (Low). Neither is a defect of an engine, and neither changes
  what a test compares.
- Each regression check fails on the old code where the fix says so: `StampingStateful.fail` and
  `.undo` (RF90), `Shaded.seed-9003` (RF91), the `folds` check, `Growing.cap`'s fuel and
  `Depthed.depth-1`'s `failedRun` (RF92).
- Task 5.13 can stay ticked: RF93 and RF94 ask for words, not for code.

## New Findings Discovered During 2026-12-14 00:00 Verification

### 🟡 Fixed - RF93 The sentence on a fragment's call depth says more than the engines do
- **Severity:** Low (the decision not to compare the depth is right; two phrases of the
  requirement are not)
- **Confidence:** High for the two phrases (code and run); Medium that no outcome can move (four
  probes and a reading, no proof)
- **Evidence:** `spec.md:756-760`, repeated in `design.md:2437-2441` and in RF92's fix (2).
  (a) *"only where the calls of its holes start counting toward the call depth".* The depth is
  read in two places: where a fragment is forced (`engine.rs:1813` and `2607-2613`,
  `engine.ts:1536`), and in the lean form's test that it is 0 (`lean.rs:963-964`,
  `lean.ts:294-295`). A placed fragment's holes are computations of their own and count from 0:
  `Made` holds no depth (`live.rs:169-191`). Probe: `let dMade(k:int): object = { <Shows q={…
  k + deepen(3) …} /> }` placed directly and through `let dVia(k:int): object = { dMade(k) }`
  needs `maxCallDepth` 4 either way. (b) *"only for a recursive function".* A wrapper is enough:
  `dRec(1)` and `dRecVia(1)`, one record construction in one scope with equal captures, are forced
  at depths 1 and 2 (the build passes from `maxCallDepth` 5 and from 6). (c) *Can keeping the
  older depth change an outcome?* Not in any probe. Markup placed, a typed record read by a
  stateless and by a stateful child, a record in an items source, and markup a handler writes to
  state: after a flip between the direct call and the wrapper the session passes and fails at the
  limits a new build does, for every `maxCallDepth` from 3 to 8, in Rust, and TypeScript replays
  the last probe's 24 scripts the same. A typed record is forced in the run that makes it, so its
  depth is spent before the same test can keep another. By the code, a difference needs a fragment
  the test kept in a cell and a later forcing of that cell (a member read `eval.rs:1333`, a pattern
  `eval.rs:1252`, a key `items.rs:539`); I reached none. It would be a `maxCallDepth` failure where
  a new build has none, or the reverse, and no other value. One thing the requirement leaves out:
  inside a realized item `maxCallDepth` is the item's failure, not the call's
  (`items.rs:87-96`; the first probe's item is emptied with `itemFailures` at limits 2 and 3 and
  the flush succeeds), so there the outcome would be an emptied item. The main spec already keeps
  `maxCallDepth` out of the model's comparison (`openspec/specs/reactive-runtime/spec.md:1331`).
- **Recommendation:** Reword, with no code change: the depth is where a *forced* fragment's
  construction is evaluated, a placed fragment's holes count from 0, and two same fragments can
  differ in it when one function is reached at two call depths from one computation (a recursion or
  a wrapper). Say that the difference can only be a `maxCallDepth` failure, the item's when it is
  inside a realized item. The same words in part 13 of the design.
- **Fix:** The requirement's sentence and design part 13 now say the depth is read only when a fragment is forced (a placed fragment's holes count from 0), that the difference arises for any construction made at two call depths in one scope (a recursive function or a plain wrapper), and that inside a realized item such a limit failure is the item's failure. Wording only.

### 🟡 Fixed - RF94 Rust's failed-run hook is per thread, and the runner's stated reason for dropping it on a step that ended is not what happens
- **Severity:** Low (test-only; nothing compared is wrong)
- **Confidence:** High (run)
- **Evidence:** `FAILED_CALL` is a thread local set by any session's failed run
  (`session/mod.rs:91-97`, `120-126`), and `take_failed_call` takes it whatever session it is
  called on (`mod.rs:1411-1412`). `with_failed_run` drops it for a step that ended, "though a run
  inside it may have failed and been made again" (`scripts.rs:286-287`). With the runner made to
  keep it there, 13 steps of 6 goldens hold one (held-records `Holder` 1, 3, 5, 8, 9; hot-reload
  `Fixed` 1; question-flow `Flow` 1, 4, 5; rows-function `Page` 7 and `fourRows` 7; session-audit
  `Linked.nesting` 255, 257), each 1 fuel and one `handlerRun`: the handler the rebuild check taps
  on a clone of the session (`model.rs:126-128`), on the same thread. None is a run inside the
  step's call. TypeScript's hook is the session's own (`session.ts:449-450`) and reports nothing
  at those steps. *Does it matter:* not for what is compared. The rebuild check runs only after a
  step that ended (`scripts.rs:595-613`), so a failed step's `failedRun` is its own run's, and the
  runner empties the hook before each step. But the drop is needed, not a choice, and what a
  failed first run charged in a flush that was run again and ended (`session.ts:660-680`) is
  compared nowhere. *The other difference:* TypeScript refuses root values inside the run
  (`session.ts:620-622`), so a refused `setEnvironment` leaves a run of 0 fuel and no site, where
  Rust refuses before any run (`mod.rs:571-577`) and leaves none. Both runners read "charged
  nothing" as none (`scripts.rs:297`, `session-runner.mjs:450`), and an empty run has nothing to
  compare, so nothing is hidden.
- **Recommendation:** Say in `scripts.rs` that the hook is the thread's (its doc comment does,
  `mod.rs:1403`) and that the rebuild check's clones set it. If a failed first run is to be
  compared, take the hook before `rebuilt` runs, or keep it in the session as TypeScript does.
- **Fix:** The comment at `scripts.rs:282-290` now says the hook is per thread and that after an ended step it holds what the rebuild check's taps on a clone charged, so dropping it there is required; it names the gap (a failed first run of a retried flush is compared nowhere). Comment only; inner runs are left uncompared.
