# Review: add-template-ir

## Scope
**Reviewed artifacts:** `proposal.md`, `design.md`, `specs/ir-templates/spec.md`, `specs/nx-ir-format/spec.md`, `tasks.md`  
**Reviewed code:** No implementation exists; this is a review of the proposal against the codebase:
`docs/nx-ir-format.md`, `crates/nx-ir-runtime/src/eval.rs` (`properties`, `items`, `written`,
`eval_record`, `eval_union_case`, `eval_element`, `eval_component`, `bind_content`),
`crates/nx-ir-runtime/src/normalize.rs` (`normalize`, `normalize_fields`, `normalize_patch_fields`),
`crates/nx-ir-runtime/src/component.rs` (`split_handler_properties`),
`crates/nx-codegen/src/builder.rs` (`build_property_entries`, `build_binding_bag`),
`crates/nx-codegen/src/ir.rs` (`properties`, node emission), `crates/nx-syntax/grammar.js`.  
**How checked:** `openspec validate add-template-ir --strict` passes. Scenario sources and several
edge cases were compiled with the existing `nxlang` (main, before this change) and read with
`nxlang ir explain` / `nxlang run`; the outputs are quoted in the findings.

Each finding has a **Confidence** line: High means confirmed in code or by running the compiler,
Medium means read from code and docs but not executed, Low means a judgment call.

## Findings

### 🟡 Fixed - RF1 A field "left out" with a default cannot be a static entry or default hole when the node has a `$spread` entry
- **Severity:** High
- **Confidence:** High
- **Evidence:** The spec says "A field left out whose default is a literal SHALL be a static entry"
  (`specs/ir-templates/spec.md`, *A template describes the complete record*; `design.md` §3 table
  and §5). But a spread bag can supply any field the property list does not name, and normalization
  applies the default only when the merged input lacks the field (`eval.rs:1113-1128` merges the
  bag, `normalize.rs:509-514` then picks written value over default; `docs/nx-ir-format.md:175-181`:
  "Entries are evaluated once in order, then content, then defaults"). Compiled on main:
  `type Item = { label:string size:int = 2 }` with `<Item label="a" if more { size=5 } />` gives
  `size=5` when `more` and `size=2` otherwise. Under the spec this node gets *both* a static entry
  `size=2` and a spread hole, with no stated precedence. The same holds for a default hole (it must
  not run when the bag supplies the field: defaults can fail or cost operations) and for a required
  field the bag supplies in every branch (`if c { message=… } else { message=… }`, as in
  `examples/nx/component.nx:38-44`), which the template would show as absent.
- **Recommendation:** Define the rule for nodes with a spread hole. Simplest: on such a node, every
  field not named by a plain property entry gets a *conditional* default (a new hole kind or a flag
  on default/static entries meaning "applies only if no spread supplied the field"), and state that
  spread-supplied values win. Alternatively record per spread hole the set of field indices its
  bags can supply (the compiler knows this from the branches) so a runtime knows which
  defaults are conditional. Add a scenario and an emitter/expander test for it.
- **Fix:** Design Decision 6 and spec *A spread hole names the fields its bags can set*: spread holes list the target fields their bags can set; such fields get a conditional default hole (never static) and the spread wins. Scenario added.

### 🟡 Fixed - RF2 Defaults of a declaration in another module cannot be referenced by node index, and baking them breaks link-time semantics
- **Severity:** High
- **Confidence:** High
- **Evidence:** A static entry is `[field, position?, node]` and a default hole is
  `[kind, tnode, field, position?, node]`, where `node` is an index into *this* module's node table,
  and validation requires static nodes to be "literal kinds". A record, union case or component
  declared in a linked module keeps its default nodes in *that* module's node table: the runtime
  evaluates them with the declaring module's context (`eval.rs:1727-1731` builds `declared` from the
  resolved module; `normalize.rs:511-514` evaluates `default` in it). The constructing module has
  no node for the default. The spec has a link-time scenario for field indices but none for
  defaults, and task 2.2 says nothing about cross-module declarations. Copying the default into the
  constructing image would also freeze the callee module's default at compile time, whereas today
  "the default a program gets is the one the function's module declares at link time"
  (`docs/nx-ir-format.md:308-317`; fields behave the same way) and linking compares only version
  strings.
- **Recommendation:** Decide and specify one of: (a) for a cross-module target, a left-out
  defaulted field is always a default hole that names the *field index only* (node `none`), and
  the runtime resolves the default node in the declaring module; (b) give default/static entries a
  module slot. Either way state that a literal default of a linked declaration is not a static
  entry (or explain why freezing it is acceptable), add validation for it, and add a two-module
  scenario (the `two-module` corpus program is the natural test).
- **Fix:** Design Decision 8 and spec *A template describes the complete record*: a linked declaration's default is always a default hole with node `none`, resolved in the declaring module at link time; only local literal defaults are frozen. Two-module scenarios added (emitter and expander).

### 🟡 Fixed - RF3 Static entries hold raw literal nodes, but the value a field holds is the *normalized* literal, which the spec never mentions
- **Severity:** High
- **Confidence:** High
- **Evidence:** Every written property and default goes through `normalize` against the field type
  (`normalize.rs:509-528`). Confirmed on main: `tags="one"` at `tags?:string+` and `many=3` at
  `many:int+` are single literal nodes whose field value is a one-item list
  (`normalize.rs:147-190`); `{}` or an empty default at an optional field is *not stored*
  (`normalize.rs:525-527`), while the same `{}` on an update record field is stored as "cleared"
  (`normalize_patch_fields`, `normalize.rs:538-578`); an integral float at an `int` site becomes an
  integer (`normalize.rs:599-601`). `design.md` §1 says the compiler knows "which literals need no
  normalization" but neither the spec nor the layout carries that knowledge. So "static entry" does
  not mean "this is the field's value", which is what phase 2 (emit static values without
  evaluating) and phase 3 (instantiate without normalizing) need, and the expander only matches
  because it re-runs normalization.
- **Recommendation:** Specify the meaning. Either (a) a literal is a static entry only when its
  normalized value at the field's declared type is the literal itself, and anything else is a value
  hole (lists `int+`, `{}` at optional or update fields, cross-width numerics), or (b) say that a
  static entry's value is the literal normalized to the field type and list the cases a consumer
  must handle (sequence wrapping, omission of empty optional fields, "cleared" on update records).
  Add scenarios for `x:int+` given `3`, an optional field given `{}`, and an update record.
- **Fix:** Design Decision 5 and spec *A static entry is the field's value*: option (a), a literal is static only when its value at the field type is itself; `+`/`*`, `{}` at optional fields, update records, floats at int fields and checked literals are value holes. Scenarios added.

### 🟡 Fixed - RF4 "Every construction node is the node of exactly one template node" is not checkable in `NxIrImage::open` for `unionCase` nodes of linked unions
- **Severity:** High
- **Confidence:** High
- **Evidence:** A `unionCase` node is `[16, ref, str, props, content]` (`docs/nx-ir-format.md:151`).
  Whether the case is constant comes only from the union declaration (`eval.rs:1769-1783`), and a
  case with no fields in a union *with a base* is not constant (`docs/nx-ir-format.md:279-280`), so
  the node's own shape cannot tell. When the union is in another module, the reader has no
  declaration to consult, yet the spec requires the reader to (1) decide which nodes are
  constructions and need a template node, and (2) check that static entries are "literal kinds",
  which includes "a constant union case". Tasks 1.2/1.4 assume both are open-time checks.
- **Recommendation:** Split the rule: at open, check local unions; for a `unionCase` naming a
  linked union, accept either classification at open and check it at link time, next to the
  field-reference check (and say so in the requirement and in task 3.1). Or make the classification
  self-describing, e.g. list constant-case statics with a distinct marker so the link step only
  has to confirm it.
- **Fix:** Design Decisions 2 and 5, spec validation: the compiler classifies linked unions from the checked declaration; open-time checks cover local unions only; linked constness and field references are checked by the test-suite expander in phase 1 and move into linking in phase 3 (`nx-ir-templates-link`).

### 🟡 Fixed - RF5 Binding bags are `element` nodes, so they become templates with a `$bindings` shape, and spread-supplied fields escape field addressing
- **Severity:** High
- **Confidence:** High
- **Evidence:** A conditional property group is emitted as `[$spread, if …]` whose branches are
  intrinsic elements tagged `$bindings` (`builder.rs:2833-2843`; `explain` on main prints
  `...=if more then <$bindings class="x" /> else <$bindings />`). By the spec's definition every
  such bag is a construction node, hence a template root (its parent is an `if`/`ifIs` branch), and
  the module gets one element shape for the tag `$bindings` that mixes the property names of every
  target in the module. Consequences: (1) a bag's field indices index the `$bindings` shape, not
  the target record/component/element, so a phase 2 consumer must map them back by name;
  (2) a property an element only ever receives through a bag (`<td if sel { class="x" } />`) is
  not in the `td` shape at all, although `td` values carry it, so the "host schema from shapes"
  claim in `design.md` §4 is false; (3) the spread hole has `field = none`, so nothing says which
  target fields it can touch (needed for RF1 and for per-hole reactivity); (4) handler properties
  inside a bag (`if c { onTapped=… }`) are `$bindings` element properties with no bit 30;
  (5) `--stats` counts bags as templates and nodes, distorting the "small templates" numbers.
  None of the artifacts mention bags as constructions; task 2.4 only lists "spread bags" as a test.
- **Recommendation:** Give bags their own treatment. Suggested: a bag node is a *bag template
  node* whose field references are resolved against the **target** of the spread (the compiler has
  it: `build_binding_bag` receives the target `element`), target element shapes include names
  used through bags, and bags are excluded from (or reported separately in) the stats. State how
  nested bags work. Add scenarios for a bag on an element, on a record and on a component with a
  conditional handler.
- **Fix:** Design Decision 6: `$bindings` bags are not construction nodes or templates; spread holes carry target field references; element shapes include bag-set names (scenario added); bag handlers set bit 30; stats count bags separately.

### 🟡 Fixed - RF6 Content is specified as a list-valued field with one "one item is itself" rule; the real rule depends on the target and the field type
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** Spec: "Content SHALL be the list-valued field the declaration marks as content";
  `design.md` §5: "one item is bound as itself and several as a list". Actual (`eval.rs:2124-2156`,
  `eval.rs:1823-1832`): an *element* binds one item as itself, several as a list, and none as no
  field; a *record/union case/component* binds a list whenever the content field admits many
  (one item included: `<Panel>{n}</Panel>` with `content kids?:object+` yields a list), binds the
  item itself only for an exactly-one or `?` field, binds the empty value when a body was written
  and produced nothing (`has_body`), and leaves the field to its default when no body was written.
  Content fields are frequently single-valued (`content body:string`). Also the content field can
  be supplied as an ordinary property instead of a body, in which case it is a value hole or static
  entry with position `none` on a field that elsewhere has positions. The count of items is
  dynamic whenever an items hole is present (a hole "yields zero or more items", and a list value
  is spliced, `eval.rs:1098-1110`), so a static `{}` item occupies a position but contributes no
  item.
- **Recommendation:** Rewrite the content paragraph: content is the declared content field (any
  occurrence) or `content` on an element; positions are source positions, not value indices; give
  the three binding rules by target kind and field occurrence; say what an empty written body
  means versus no body (and that a default static/hole applies only in the latter); say how
  content supplied as a property is represented. Add scenarios for a `+` content field with one
  child, a `string` content field, and an empty body.
- **Fix:** Design Decision 7 and spec *Content follows the node's content list and today's binding rules*: content is any-occurrence content field; positions are source positions; the three binding rules by target and occurrence, no body vs empty body; content as a property is an ordinary entry. Scenario for a `+` field with one item.

### 🟡 Fixed - RF7 Text bodies bound to a `string` content field are one `concat` chain, which the classification calls an "items hole" on a single-valued field
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `docs/nx-ir-format.md:224-226`; confirmed on main: `<Card title="t">Hello {name}
  and {n}</Card>` with `content body:string` emits one content node
  `(((("Hello " concat name) concat " ") concat "and ") concat text<int>(n))`. The spec's rule
  "any other node in a content list → items hole, which yields zero or more items" then makes the
  whole text an items hole in a field that is not a list, and the static runs ("Hello ", "and ")
  are invisible to the template, so text that the census would count as static is counted as a
  hole. On an intrinsic element the same source instead yields separate items (`"ID: "`, `n`,
  `" done"`), so static-ness of text depends on the target. `design.md` §3 only lists `concat`
  chains as holes without discussing either point.
- **Recommendation:** State explicitly that a single-valued content field's body is one value hole
  (kind `0`, not `1`) or one static entry, and decide whether phase 1 accepts concat chains as
  opaque holes (then say so under Risks, since it affects the census and phase 3 text updates) or
  whether the emitter should keep text runs as separate items. Add the scenario.
- **Fix:** Design Decision 3 and spec: a single-valued content field's body is one value hole (kind 0); concat chains are opaque in phase 1, noted under Risks. Scenario added.

### 🟡 Fixed - RF8 Several scenarios are not valid NX, and two describe a different program than they intend
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** Compiled against main:
  - `"Total: "` then `<b>{count}</b>` then `if more { "…" }` (*Content mixes static items…*):
    a quoted string in an element body is mixed text *including the quotes and whitespace*
    (explain prints `"\"Total: \"\n    "`), and `if more { "…" }` in element content is a syntax
    error (the branch must hold elements).
  - `<h1>"NX rows"</h1>` (*One content item is bound as itself*): the content is the text
    `"NX rows"` with its quotes. Write `<h1>NX rows</h1>` or `<h1>{"NX rows"}</h1>`.
  - `component <Editor emits { Saved Cancelled } />`: "Concrete components must declare a body";
    it must be `external component …`, and `Saved`/`Cancelled` must be declared actions.
    `<State.Update open={false} />` is only valid inside a component that declares state `open`.
  - `gap:float32 = env.space * 2`: a prop default that is not a literal must be braced,
    `gap:float32 = {env.space * 2}` ("Invalid component definition" otherwise). The scenario also
    says "an element leaves `gap` out" where it means a component construction.
  - `mode={ThemeMode.light}` and `state=<LoadState.loaded count={n} />` are fine;
    `type Button = { label:string size:int = 2 }` and the `Base`/`Item` example are fine.
- **Recommendation:** Fix the sources (they become task 2.4's emitter tests verbatim). For mixed
  content use e.g. `<p:>Total: <b>{count}</b></p>` plus an `if more { <i/> }` child, or braced
  values `{"Total: "}`.
- **Fix:** Scenarios rewritten: `{"Total: "}` and `if more { <i>more</i> }`, `<h1>{"NX rows"}</h1>`, `external component <Editor …>` with declared actions and a state-holding parent, braced `{env.space * 2}` on a component construction.

### 🟡 Fixed - RF9 The layout leaves element-shape lookup, hole order, spread position and "first-use order" undefined, so two conforming emitters can differ
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** (1) An element template node has no shape index; a reader must find the shape by
  the node's tag, but the spec does not say the shape table has one entry per tag, how it is
  ordered, or that lookup is by tag string. (2) "First-use order" of property names is not tied to
  a traversal (node-table order and source order differ, since children precede parents), nor is
  where `content` goes in the shape. (3) The order of a template's holes is unspecified, though
  `explain` prints `hole k` and determinism is required. (4) A spread hole has neither field nor
  position, so two spreads on one node (`<td if a {…} colspan=2 if b {…} />`, valid on main) are
  not ordered relative to each other or to plain properties; the emitter today moves spreads
  after plain properties, and for elements written order is field order (`eval.rs:1113-1128`).
  (5) The section "holds two tables" but the spec does not say how the second table is located
  (the other sections hold one table each). (6) Design §6 writes `hole: [kind, tnode, field, …]`,
  the spec `field?`.
- **Recommendation:** Add to the layout requirement: shapes sorted by tag string index (or give
  each element tnode a shape index cell); first-use = ascending node index over the property
  lists, with `content` appended when first seen; holes ordered by `(tnode, property-list
  position)` with defaults after, in field order; a spread hole's `position` is its index in the
  node's property list; the second table starts at the next cell after the first table's pool.
- **Fix:** Design Decision 4 and 9, spec layout: element tnodes carry a shape index; shapes one per tag in first-use order with first use defined by node index then property lists then bags then `content`; hole order defined; spread position is its property-list index; the template table starts after the shape table's pool; `field?` used consistently.

### 🟡 Fixed - RF10 Validation rules are incomplete for defaults, hole kinds and ownership, so a damaged section can be "read as valid" while meaning something else
- **Severity:** Medium
- **Confidence:** Medium
- **Evidence:** The listed checks cover only what the node already contains. Missing:
  that a default static/hole names a field the node does not set and, for a local declaration,
  that its node *is* that field's declared default; that every left-out defaulted field is present
  ("complete record"); that a field is not both static and a hole, and value/default holes are
  unique per field; that an items hole or a position appears only on the content field; that bit
  30 appears only on component nodes and only on value holes; that a child tnode's
  `(field, position)` matches the parent node's property/content entry holding that child; that
  templates are strictly increasing by root and `root` equals tnode 0's node; that a hole's `tnode`
  is inside *its* template; and that `decl` really owns the nodes (nodes carry no owner, so this
  needs a reachability walk from the declaration, or should be dropped from the claims). "Their
  nodes SHALL be literal kinds" should enumerate: `bool`, `string`, `number`, an `array` with no
  elements, and a constant `unionCase` (see RF4). The rule "each tnode accounts for each property
  entry … exactly once" needs a definition of how an entry is matched (by index into the node's
  property list, since two entries can share a name only via spreads).
- **Recommendation:** Extend the requirement's list and task 1.2/1.4 with these checks, or state
  for each one why it is deliberately left to the expander test.
- **Fix:** Design Decision 11 and spec validation list extended: defaults present and matching declared nodes, field not both static and hole, unique value/default holes, items/positions only on content, bit 30 only on components, child entry matching, roots increasing and equal to tnode 0, static kinds enumerated; `decl` ownership explicitly left to the expander.

### 🟡 Fixed - RF11 `decl` does not identify the frame for templates in union-case defaults, handler bodies and other non-body positions, and the list of root parents is not exhaustive
- **Severity:** Medium
- **Confidence:** Medium
- **Evidence:** "`decl` is the declaration whose frame owns the template, so a runtime knows the
  slots a hole may read." But each *union case* is its own frame (`docs/nx-ir-format.md:296-301`),
  so a construction in a case field's default has `decl` = the union and no case; a construction
  in an action handler body runs in the handler's captured frame plus the `action` slot
  (`eval.rs:1897-1928`), not the declaration's; a formula override's value is captured where
  written. The root-parent list ("a declaration body, a `for` body, …, a handler body") reads as
  exhaustive but omits field/prop/state/parameter defaults, `value` and `environment`
  declarations, the `$provides` declaration, `envProvide`/`envUpdate` override values, `coalesce`,
  `member` bases, `ifIs` patterns, `namedCall` arguments and intrinsic (`apply`) arguments.
- **Recommendation:** Define the root as "a construction node that is not a property value or
  content item of another construction node" and drop the enumeration (keep it as examples). For
  `decl`, either add a case index for union cases and a flag/owner for handler bodies, or weaken
  the claim to "the declaration the template was emitted from".
- **Fix:** Root defined as a construction node that is not a property value or content item of another (list kept as examples). Template frame is `decl, case?, handler?`.

### 🟡 Fixed - RF12 Proposal says "no runtime behavior change" but the Rust runtime gains open-time and link-time refusals the TypeScript runtime does not have
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `proposal.md` ("No … runtime behavior change"; "Rust IR runtime … validates links
  between template field references and linked declarations"), spec *A reader validates…* ("a
  runtime SHALL refuse the module at link time"), and `PreparedModule::prepare` reads through
  `NxIrImage::open` (`docs/nx-ir-format.md:501-502`). So an image with a malformed templates
  section, or a stale linked module whose field list shrank, is refused by Rust and evaluated by
  TypeScript, with no diagnostic code named. The requirement *Templates change no runtime behavior*
  only covers well-formed images.
- **Recommendation:** Say so explicitly (proposal + spec), name the diagnostic codes for the
  open-time and link-time refusals, and either accept the parity gap until phase 4 or make the
  link-time check test-only in phase 1.
- **Fix:** Proposal, design Decision 2 and spec: no behavior change for well-formed images; Rust refuses a malformed section with `nx-ir-templates`, TS skips it until phase 4 (accepted gap); linked checks test-only in phase 1, `nx-ir-templates-link` in phase 3.

### 🟡 Fixed - RF13 Template nodes are variable-length and unindexed, which contradicts the "read in place" goal and will cost phase 3
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** A tnode embeds its static list, so tnode `k` of a template (which holes name by
  index) is reachable only by scanning tnodes `0..k`; a tnode's children and its holes are found
  only by scanning for `parent == k` / `tnode == k`; and only roots are binary-searchable, so the
  expander's "which tnode is construction node n" needs a side table. `design.md` Goals: "a form a
  runtime reads in place without decoding".
- **Recommendation:** Consider fixed-width tnodes `[node, parent?, field?, position?, staticStart,
  staticCount, holeStart, holeCount]` over per-template static and hole runs (holes sorted by
  tnode), or state that a runtime builds an index at prepare time. Cheap to change now, a section
  layout change later ("a section whose layout changes is a schema change",
  `docs/nx-ir-format.md:338-340`).
- **Fix:** Layout now uses fixed-width 9-cell tnodes with static and hole runs (start, count), so tnode k and its entries are indexed in place.

### 🟡 Fixed - RF14 Items that phases 2–3 will need are not addressable by the field scheme: `$env`, handler fields vs. props, element field order
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** `envProvide` stamps `$env` on component descriptors inside its body
  (`environment.rs`, "`$env` of every component descriptor it reaches"); it has no field index and
  is produced by a hole *around* the descriptor, not by the descriptor's template. Elements written
  with `env.` attributes are wrapped in an `envProvide`, so such an element always starts a new
  template under an items hole (worth stating, since it affects the stats). Handler vs. prop is
  decided by name at run time (`component.rs:798-804`: `on<Emit>` for a declared emit), so the
  compiler must apply exactly the same rule when it sets bit 30, including for a prop that happens
  to be named `on<Emit>`. For elements, static entries sorted by shape index lose the written
  property order that the value has; equality "including field order" then requires the expander
  to go back to the node table (canonical output is sorted, so this is only an internal-order
  concern).
- **Recommendation:** Add a short "what templates do not describe" note to the design (the `$env`
  stamp, `$type`, origins), a scenario pinning the handler-versus-prop rule, and either drop "field
  order" from the expander equality for elements or say the expander orders by the node's property
  list.
- **Fix:** Design Decision 10 lists what templates don't describe (`$type`, origins, `$env` stamp); Decision 4 and the spec pin the runtime's `on<Emit>` rule; the expander compares field order as the node's property list gives it; `env.` attribute elements noted as new templates.

### 🟡 Fixed - RF15 Inconsistencies between proposal, design, spec and tasks
- **Severity:** Low
- **Confidence:** High
- **Evidence:**
  - `specs/nx-ir-format/spec.md` and the first `ir-templates` requirement say the compiler *always*
    writes the section "from the CLI and the SDKs alike"; `design.md` Risks/Open Questions and task
    5.3 leave "whether the SDKs keep the section by default" open. A normative SHALL should not
    be pending a measurement.
  - `design.md` §7: "The corpus damage tests already sweep every cell … so they cover the new
    section"; task 3.4: "Extend the corpus damage sweep so it covers the templates section".
  - Proposal: static fields "sorted by field index"; design/spec: sorted by `(field, position)`.
  - *Other sections are unchanged … except for strings that only the templates section names*: the
    string table is in first-use order followed by the module-section strings
    (`docs/nx-ir-format.md:79-82`); a new string (e.g. `content`) must be appended after those or
    every later index, and so the module section's bytes, shifts. The spec should say where new
    strings go; "byte-identical" should also exclude the header/directory.
  - Design §8 allows a `template-check` cargo feature; the spec says the expander "is not part of
    any evaluation API" and lives in the test suite. Pick one.
  - Design Risks: "static entries are three cells and holes five, so … roughly a quarter" omits
    the 5+ cells per tnode, per-template header and offsets; fine as an estimate but say so.
  - The modified `nx-ir-format` requirement puts the templates sentence inside the paragraph about
    table storage; the docs' section table (`docs/nx-ir-format.md:328-340`, "Kinds `0` to `5` are
    required") and the "emitter writes the sections in kind order" rule are not mentioned in task
    5.5 beyond "the section-kind row".
- **Recommendation:** Align the texts; make the "always emits" requirement conditional on the SDK
  option if that option may exist, or drop the option from the design.
- **Fix:** Aligned: always emits (SDK opt-out moved to a possible later change); damage sweep is an explicit task; sort key `(field, position)` everywhere; new strings appended after all others, byte-identical claim limited accordingly; expander is `#[cfg(test)]` only; size estimate recomputed and labelled rough; docs task covers the section table and required-kinds sentence.

## Questions

Answers (author): local literal defaults stay frozen, since declaration and construction compile together; hole read sets are derived at prepare time in phase 3 (non-goal added); bags are not templates; the link-time refusal is test-only in phase 1.

- Should a literal default of a *local* declaration really be frozen into every construction site
  as a static entry, given that phase 2's host schema could carry declaration defaults once per
  type instead (smaller images, and no RF1/RF2 interaction)?
- Do holes need to record which slots/environment values they read for phase 3, or is that derived
  at prepare time? If derived, the "extraction lives in the compiler only" argument of design §1
  weakens for that part.
- Are `$bindings` bags meant to be templates at all (RF5)? The answer changes the stats that task
  5.4 records.
- Is the Rust link-time refusal (RF12) wanted in phase 1, before anything consumes the indices?

## Summary
- 15 findings: 5 High, 7 Medium, 3 Low. The section design (additive, kind `7`, no schema bump,
  splitting at dynamic structure, an expander as proof) is sound and matches how readers skip
  unknown sections. The gaps are in the places where construction is *not* a pure function of the
  node's own entries: spread bags (RF1, RF5), defaults that live in another module (RF2),
  normalization of literals (RF3), union-case constness across modules (RF4) and the content
  binding rules (RF6, RF7). RF1–RF5 should be settled before implementation because each changes
  the layout or the classification, and a layout change after release is a schema change.
  RF8 matters because the scenarios become the emitter tests.
