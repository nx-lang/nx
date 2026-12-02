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

### ✅ Verified - RF1 A field "left out" with a default cannot be a static entry or default hole when the node has a `$spread` entry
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
- **Verification:** Decision 6 and the spread requirement give a precedence (spread wins), make an overridable default a conditional default hole and never a static entry, and list spread-only fields in the hole's field list. That matches `properties` then `normalize_fields` (`eval.rs:1113-1128`, `normalize.rs:509-514`). The scenario source compiles on main.

### ✅ Verified - RF2 Defaults of a declaration in another module cannot be referenced by node index, and baking them breaks link-time semantics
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
- **Verification:** A linked declaration's default is now a default hole with node `none`, resolved in the declaring module, so no foreign node index is written and nothing is frozen across modules. The `two-module` corpus program does exercise it (`root()` constructs `Card` without `Theme`, whose default lives in `shared/model.nx`).

### ✅ Verified - RF3 Static entries hold raw literal nodes, but the value a field holds is the *normalized* literal, which the spec never mentions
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
- **Verification:** Option (a) is specified in its own requirement, with the cases listed and scenarios that compile on main (`<Tags many=3 />`, `note={}` on an update record). One note, not a blocker: the Rust runtime turns an integer at a `float64`/`float32` field into a float carrier (`normalize.rs:646-667`); `values_equal` treats the two as equal, so 'static' holds for values but the expander should not compare carriers.

### ✅ Verified - RF4 "Every construction node is the node of exactly one template node" is not checkable in `NxIrImage::open` for `unionCase` nodes of linked unions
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
- **Verification:** Not complete. The approach is right (compiler classifies, linked constness confirmed by the test suite), but the open-time rules as written refuse or mis-handle valid compiler output. (1) The validation requirement says a static `unionCase` node must name 'a constant case of a local union' (design §11: 'a `unionCase` of a local constant case'), so a static entry for a *linked* constant case is refused; the `two-module` corpus has exactly this (`<Card Title="hi" Theme={Theme.dark} />` with `Theme` in `shared/model.nx`). (2) The spec says 'every construction node is the node of exactly one tnode' with no qualification, which the reader still cannot decide for a `unionCase` naming a linked union; design §11 instead says 'every construction node of a local declaration', which would also drop the coverage check for `record` and `component` nodes of linked declarations, where it is decidable. Needed: state that for a `unionCase` naming a linked union the reader accepts either a tnode or a static entry (exactly one of them) and checks constness only for local unions, keep coverage unconditional for `record`, `component` and non-bag `element` nodes, and make design §11 and the spec say the same thing.
- **Fix (round 2):** Spec and design now agree: every construction node is covered (linked records and components too); a `unionCase` of a linked union is accepted as a tnode or a static entry at open, and constness is checked only for local unions (linked ones in the test suite).
- **Verification (round 2):** Spec and design §11 now agree: coverage is unconditional for `record`, `component` and non-bag `element` nodes, a `unionCase` of a linked union is accepted as a tnode or a static entry at open, and constness is checked only for local unions, so the `two-module` case (`Theme={Theme.dark}`) opens.

### ✅ Verified - RF5 Binding bags are `element` nodes, so they become templates with a `$bindings` shape, and spread-supplied fields escape field addressing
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
- **Verification:** Bags are excluded from construction nodes and templates, spread holes carry target field references, shapes include bag-set names (scenario compiles on main and emits the `$bindings` bag as described), bag handlers set bit 30 in the field list, and stats count bags separately. A construction that is a property value of a bag is still a root under the new root definition, which is right.

### ✅ Verified - RF6 Content is specified as a list-valued field with one "one item is itself" rule; the real rule depends on the target and the field type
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
- **Verification:** The content requirement and Decision 7 now state the three binding rules, no body versus an empty written body, and content as a property, matching `bind_content` (`eval.rs:2124-2156`) and `eval_element`. The `<Panel>{n}</Panel>` scenario compiles. Two leftover ambiguities about positions and literal items are raised as RF17.

### ✅ Verified - RF7 Text bodies bound to a `string` content field are one `concat` chain, which the classification calls an "items hole" on a single-valued field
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
- **Verification:** A single-valued content body is one value hole, the concat chain is declared opaque for phase 1 and listed under Risks, and the `Card` scenario matches what main emits.

### ✅ Verified - RF8 Several scenarios are not valid NX, and two describe a different program than they intend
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
- **Verification:** All rewritten sources compile on main and emit what the scenarios say (`{"Total: "}` is the bare string, `if more { <i>more</i> }` parses, the `external component <Editor …>` handler example and `{env.space * 2}` are valid). The new *Two spreads keep written order* scenario is not valid NX; see RF16.

### ✅ Verified - RF9 The layout leaves element-shape lookup, hole order, spread position and "first-use order" undefined, so two conforming emitters can differ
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
- **Verification:** Element tnodes carry a shape index, shapes and names have a defined first-use order, hole order and spread position are defined, the second table's start is stated, and `field?` is consistent between design and spec.

### ✅ Verified - RF10 Validation rules are incomplete for defaults, hole kinds and ownership, so a damaged section can be "read as valid" while meaning something else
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
- **Verification:** The validation list now covers defaults, static/hole exclusivity, uniqueness, child-to-parent matching, root ordering and enumerated static kinds, and says `decl` ownership is left to the expander. Checks the new fixed-width layout needs are raised as RF18.

### ✅ Verified - RF11 `decl` does not identify the frame for templates in union-case defaults, handler bodies and other non-body positions, and the list of root parents is not exhaustive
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
- **Verification:** The root is defined structurally and the frame is `decl, case?, handler?`, which covers union-case frames and handler bodies (`eval.rs:1897-1928`).

### ✅ Verified - RF12 Proposal says "no runtime behavior change" but the Rust runtime gains open-time and link-time refusals the TypeScript runtime does not have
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
- **Verification:** Proposal, design and spec now say 'well-formed image', name `nx-ir-templates`, accept the TypeScript gap until phase 4 and keep linked checks in the test suite, so linking is unchanged in phase 1.

### ✅ Verified - RF13 Template nodes are variable-length and unindexed, which contradicts the "read in place" goal and will cost phase 3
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
- **Verification:** Tnodes are 9 fixed cells with static and hole runs, so tnode `k` and its entries are addressable in place. The spread field lists remain variable-length, which is fine since holes name them by index and they are few.

### ✅ Verified - RF14 Items that phases 2–3 will need are not addressable by the field scheme: `$env`, handler fields vs. props, element field order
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
- **Verification:** Decision 10 lists what templates don't describe, the `on<Emit>` rule is pinned to the runtime's (`component.rs:798-804`), field order is taken from the node's property list, and `env.` attribute elements are noted.

### ✅ Verified - RF15 Inconsistencies between proposal, design, spec and tasks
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
- **Verification:** The texts now agree on always emitting, the damage sweep task, the `(field, position)` sort key, appended strings, `#[cfg(test)]` only, and the docs task. Small leftovers that don't change meaning: the proposal still says every non-construction expression in a content list is an items hole (a single-valued body is a value hole), and task 2.3 says 'fields only a spread can set' where it means defaulted fields a spread can set.

## New Findings Discovered During 2026-12-02 05:54 Verification

### ✅ Verified - RF16 The new "Two spreads keep written order" scenario is not valid NX
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `<td if a { class="x" } colspan=2 if b { class="y" } />` is rejected on main:
  "Property 'class' on 'td' can be supplied more than once on the same path". Two independent
  conditionals cannot set the same property. This scenario becomes an emitter test (task 2.7).
- **Recommendation:** Use different properties, e.g.
  `<td if a { class="x" } colspan=2 if b { title="y" } />` (compiles on main), and keep the
  expected positions `0` and `2`.
- **Fix (round 2):** Second conditional now sets `title="y"`.
- **Verification (round 2):** The scenario now uses `title="y"` in the second conditional; that source compiles on main.

### ✅ Verified - RF17 Content positions and literal content items are ambiguous for record, union-case and component content fields
- **Severity:** Medium
- **Confidence:** Medium
- **Evidence:** (1) The content requirement says a template node's content "SHALL be entries at
  source positions dense from `0`" for every content field, while design §7 says a single-valued
  content field's body is "one value hole or one static entry at position `none`". An emitter
  cannot satisfy both, and the validation rule "positions within content are dense" depends on
  which holds. (2) Design §7 covers a hole or static entry for a single-valued body but not a
  child template node (`<One><i/></One>` with `content child:object` compiles on main and is one
  construction item): is its `position` `none` or `0`? (3) *A static entry is the field's value*
  says "a literal at a `+` or `*` field" is a value hole. Read literally, a literal content item
  on a many-valued content field (`<Panel>{"a"}</Panel>` with `content kids?:object+`) is then a
  value hole inside a content list, which the classification does not allow (only items holes
  there) and which contradicts the element scenario where `{"Total: "}` is a static item. The
  intended rule is presumably "a literal *property* at a `+`/`*` field is a hole; a literal
  content *item* is static when it is its own value as an item".
- **Recommendation:** Pick one position rule for single-valued content (suggest `none` for the one
  entry, whatever its kind, and say so in the spec requirement and the validation list), and
  restate the static rule separately for property values and for content items. Add a scenario
  for a literal item on a many-valued record content field and one for a construction as a
  single-valued body.
- **Fix (round 2):** Positions are dense only on element content and many-valued content fields; a single-valued body is one entry at position `none` (static, child tnode or value hole, `<One><i /></One>` noted); a literal content item of a many-valued content field is static, and the `+`/`*` rule applies to property values.
- **Verification (round 2):** Positions are dense only on element content and many-valued content fields, a single-valued body is one entry at position `none` (static, child tnode or value hole), and the static rule is stated separately for property values and content items; spec and design §7 agree. One sentence in the layout requirement was not updated to match; see RF19.

### ✅ Verified - RF18 The fixed-width layout adds redundant cells and new fields that the validation list does not cover
- **Severity:** Medium
- **Confidence:** Medium
- **Evidence:** The revised layout introduced cells whose consistency nothing checks, so the
  damage sweep's "refuse or read as valid" would accept sections that mean something else:
  - `staticStart/staticCount` and `holeStart/holeCount`: only "every index inside its table" is
    required. Runs may overlap, leave entries unowned or be out of tnode order, and a hole's own
    `tnode` cell may disagree with the run that contains it.
  - `shape?`: nothing requires it to be present exactly on element tnodes, to name the shape
    whose tag is the node's tag, or the shape table to have one entry per tag.
  - `case?` / `handler?`: nothing requires `decl` to be a union when `case` is present, `case` to
    be inside its case list, or `handler` to be an `actionHandler` node.
  - Spread holes: `extra` must be inside the template's field-list list and each list should
    belong to one spread hole; listed field references must be in range for the target (local)
    and carry bit 30 only on a component.
  - Conditional flag: a defaulted field that appears in a spread hole's field list must be a
    conditional default hole and not a static entry, and a conditional flag must not appear on a
    field no spread lists. This is checkable from the section alone.
  - A default hole's `node` may be `none` only when the target declaration is in a linked module.
  - The rule "items holes and positions appear only on the content field" contradicts the layout,
    where a spread hole has a position (its property-list index) and no field.
- **Recommendation:** Add these to the validation requirement and design §11 (and to the reader
  tests of task 1.4), or drop the redundant `tnode` cell from holes so there is one source of
  truth. Reword the positions rule to "an items hole and a content position appear only on the
  content field; a spread hole's position is its property-list index".
- **Fix (round 2):** Validation now covers run bounds, overlaps, gaps and hole/tnode agreement; `shape` presence and tag match; `case`/`handler` targets; spread field-list index and conditional flags; `none` default nodes only for linked declarations; positions rule corrected for spread holes.
- **Verification (round 2):** The validation list and design §11 now cover runs (bounds, overlaps, gaps, hole/tnode agreement), `shape`, `case`/`handler`, the spread field-list index, the conditional flag's field, `none` default nodes, and the corrected positions rule. The converse conditional check is still missing; see RF19.

## New Findings Discovered During 2026-12-02 05:55 Verification

### ✅ Verified - RF19 Two leftovers from round 2: a layout sentence contradicts position `none` on children, and a non-conditional default under a spread is not refused
- **Severity:** Low
- **Confidence:** High
- **Evidence:** (1) The layout requirement still says a tnode's "`parent`, `field` and `position`
  [are] `none` only for the root" (`specs/ir-templates/spec.md:188-189`). A child tnode that is a
  single-valued property value (`header=<Wide />`), or the body of a single-valued content field
  (the round 2 text: "one entry at position `none`: a static entry, a child template node or a
  value hole"), has a parent and a field but position `none`. (2) Validation requires a
  conditional default hole's field to be in a spread's field list on the same tnode, but not the
  converse: a static default entry, or a default hole without the conditional flag, for a field
  that a spread hole on the same tnode lists. That is the RF1 failure (a default that a bag may
  override, recorded as unconditional), and it is checkable from the section alone.
- **Recommendation:** Reword to "`parent` and `field` SHALL be `none` only for the root;
  `position` SHALL be present only for a child in element content or a many-valued content
  field". Add to the validation list and design §11: "a default entry for a field in the field
  list of a spread hole on the same tnode SHALL be a conditional default hole".
- **Fix (round 3):** Layout sentence now says `parent`/`field` are `none` only for the root and `position` is present only for children in element content or many-valued content; validation (spec and design §11) requires any default entry for a field in a spread's list on the same tnode to be a conditional default hole.
- **Verification (round 3):** Both parts are in place. The layout requirement now says `parent` and `field` are `none` only for the root and `position` is present only for a child in element content or a many-valued content field, which agrees with the content requirement and design §7. The validation requirement and design §11 now also refuse a default entry that is not a conditional default hole for a field a spread on the same tnode lists.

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
- **Verification pass:** 14 of 15 fixes verified (RF1–RF3, RF5–RF15). RF4 is reopened: the
  open-time rules still refuse or cannot classify a `unionCase` of a linked union. Three new
  findings, all Medium: RF16 (an invalid scenario), RF17 (content positions and literal content
  items) and RF18 (validation for the new fixed-width layout). None changes the overall design;
  RF4, RF17 and RF18 are wording and rule changes in the spec and design §7/§11, and RF16 is a
  one-line scenario fix. `openspec validate add-template-ir --strict` passes.
- **Verification pass, round 2:** RF4, RF16, RF17 and RF18 verified, and the two notes on RF3
  (compare by number) and RF15 (proposal and task 2.3 wording) are addressed. RF1–RF18 are all
  verified. One new Low finding, RF19: two one-sentence fixes in the layout and validation
  requirements. `openspec validate add-template-ir --strict` passes.
- **Verification pass, round 3:** RF19 verified. All 19 findings are verified and none is open.
  `openspec validate add-template-ir --strict` passes.

## Implementation review (2026-12-02)

**Reviewed artifacts:** `proposal.md`, `design.md` (Decisions 1–13 and *Implementation Notes* 1–8),
`specs/ir-templates/spec.md`, `specs/nx-ir-format/spec.md`, `tasks.md`, the PR #90 description.  
**Reviewed code:** `git diff 26373784..HEAD` at `8ffae460`, the fix commits `abe6936a` (clippy, the
`ExplainError::Templates` arms in the node and wasm bindings) and `8ffae460` (the wasm debug-image
test) included; neither raises a finding: `crates/nx-codegen/src/ir_templates.rs`,
`ir_templates_tests.rs`, `ir.rs`; `crates/nx-ir/src/templates.rs`, `image.rs`, `explain.rs`,
`model.rs`; `crates/nx-ir-runtime/src/eval/expander.rs`, `eval.rs`, `module.rs`, `tests/damage.rs`;
`crates/nx-cli/src/main.rs`; `crates/nx-api/tests/codegen/ir_corpus_tests.rs`, `ir_image_tests.rs`;
`runtime/typescript/test/corpus.test.mjs`; `docs/nx-ir-format.md`; `specs/ir-conformance/README.md`
and the regenerated corpus.  
**How checked:** Read against the spec and against `eval.rs` / `normalize.rs`. Ran
`cargo test -p nx-codegen ir_templates` (25 pass), the expander corpus test (405 runs, 680 roots, no
disagreement), `node test/corpus.test.mjs` (passes, 405 with/without comparisons). Compiled every
`.nx` file in the repo that compiles (149) to NX IR and explained each image: no extraction failure
and no refusal. Compiled about twenty edge-case programs with the built `nxlang` and compared
`ir explain` with `nxlang run`. Opened hand-mutated sections and timed `NxIrImage::open` from a
scratch crate outside the repo. Ran the Rust damage sweep in release: it passes, with 46,788
damaged templates cells refused and 11,932 read as valid over 35 programs, and no panic. Outputs
are quoted in the findings.

Each finding has a **Confidence** line as in the spec review: High means reproduced by running the
code, Medium means read from the code, Low means a judgment call.

### ✅ Verified - RF20 A `{}` content item is a static entry, but it contributes no item
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `ir_templates.rs:892-900` makes every literal in a positioned content list a static
  entry (`positioned || static_at(...)`), and `literal()` (`:338`) counts an empty `array` as a
  literal. Evaluation splices an empty sequence away (`eval.rs:1107-1119`, `place`). Compiled and
  run:
  - `<i>{true}{}{3}</i>` explains as `content[0]=true`, `content[1]={}`, `content[2]=3`, and
    evaluates to `"content": [true, 3]`.
  - `<div>{"x"}{}</div>` has statics at positions `0` and `1` and evaluates to `"content": "x"`
    (one item, bound as itself, not a list).
  - `<div>{}</div>` has one static and evaluates to a `div` with no `content` at all.
  - `type Panel = { content kids?: object+ }`, `<Panel>{}{1}</Panel>`: `kids[0]={}`, `kids[1]=1`,
    value `"kids": [1]`.

  The spec says "A literal content item of a many-valued content field is one item, so it SHALL be
  a static entry", and lists the empty `array` among static nodes. For `{}` that sentence is false,
  so the spec carries the same error. A consumer that takes a positioned static as one item gets a
  different list length, and on an element a different shape (list against single item against
  absent). The expander does not see it because it passes every content entry, statics included,
  through `place` (`expander.rs:367-368`), which is Implementation Note 6.
- **Recommendation:** Classify an empty `array` in a positioned content list as an items hole (it
  yields zero items), in `ir_templates.rs:892`. Say so in the spec's *static entry* requirement and
  Decision 7, and refuse a positioned static whose node is an empty `array` in
  `templates.rs` (`validate_static_node` needs the position). Add an emitter test for
  `<i>{true}{}{3}</i>`. In the expander, place only items-hole values and push a positioned static
  or child as exactly one item, so this class of error fails the corpus test.
- **Fix:** `ir_templates.rs` makes `{}` at a content position an items hole (it yields no item);
  every other positioned literal stays a static entry. The reader refuses an empty `array` static
  at a position (`validate_static_node` takes the position). The spec's *static entry*
  requirement, Decision 5 and 7 and the document's *Static entries*, *Layout* and *Content* say
  so, with a scenario for `<i>{true}{}{3}</i>`. The new corpus program `templates` holds `{}` in
  element and record content (`spliced`, `single`, `nothing`, `panelSpliced`), and with the old
  classification forced back on and the reader rule off, the expander reported all four (RF21).
  Its element entrypoints are cases, since generated JavaScript keeps `{}` as an element item
  (`[true,[],3]`), a codegen difference outside this change, noted in the corpus README.
- **Verification:** Re-ran the probe on `fe3d7cce`. `<i>{true}{}{3}</i>` now explains as
  `content[0]=true`, `content[1]={hole: items}`, `content[2]=3` and evaluates to `[true, 3]`;
  `<div>{"x"}{}</div>`, `<div>{}</div>`, `<Panel>{}{1}</Panel>` and `<Panel>{}</Panel>` likewise
  hold an items hole for `{}`. The reader refuses a positioned empty-array static
  (`validate_static_node`, and `a_positioned_empty_static_is_refused_by_the_reader`). Spec,
  Decisions 5 and 7 and the document agree. The JavaScript codegen difference the fix note mentions
  predates this change and is outside it.

### ✅ Verified - RF21 The expander cannot detect a static entry that is not the field's value
- **Severity:** High
- **Confidence:** High
- **Evidence:** The requirement the phase rests on is "a static entry is the field's value, so a
  consumer can use it without normalizing". The expander never uses a static that way:
  - a written static is evaluated as a node (`expander.rs:256-259`) and the whole input then goes
    through `normalize_fields` / `normalize_patch_fields` (`:428-445`, `:482-489`, `:543-550`), as
    ordinary evaluation does;
  - a default static is pushed into the input (`:639-640`) and normalized the same way;
  - a positioned static goes through `place` (`:368`).

  So if the extractor made `many=3` at an `int+` field static, or `{}` at an optional field, or any
  value on an update record, the expander would wrap, omit or patch it exactly as evaluation does
  and report no disagreement. RF20 is a live instance: a wrong static that 405 runs do not catch.
  The expander is also driven by the node, not the template: it walks the node's own property and
  content lists and looks each entry up (`:287-352`, `:355-371`), accepts a value hole where an items
  hole belongs and the reverse (`:218`), never reads the conditional flag (the comment at `:671`
  leaves it to normalization), and derives `positioned` itself (`:508-510`, `:583-584`). Those are
  covered by the reader's checks, so the gap that matters is static eligibility, which the reader
  cannot check because it does not know field types of linked declarations and does not check
  them for local ones.
- **Recommendation:** After building a template node, compare each static with the field in the
  result without normalizing it: the raw literal value must equal the output field (numbers by
  value for an integer at a float field, as the spec allows), a static on an optional field must
  not be empty, and a positioned static must be exactly one item of the list at its index. Do the
  same for default statics. Then add a test that seeds wrong sections and requires a disagreement
  (see RF25). Reword the claim in the module comment and `docs/nx-ir-format.md:631-634` until then:
  today the test proves that entries are complete and correctly addressed, not that statics are
  final values.
- **Fix:** The expander now uses each static exactly as stored. After the node is built through
  the usual path, `finalize` overwrites each static's field with the literal's raw value (keeping
  the normalized value only when it is the same number, an integer at a float field), puts back a
  field normalization dropped, and at a content position replaces the item, so a static
  normalization would wrap, omit or patch shows as a disagreement. `content` places only items-hole
  values; statics and children are pushed as exactly one item. Seeded faults in RF25 show both.
  Module comment, spec requirement, design §12 and Note 6, and the document's *Validation* updated.
- **Verification:** `finalize` (`expander.rs:361-413`) writes each static's raw value over the
  normalized field, puts back a field normalization dropped, and replaces a positioned static's
  item; `content` (`:506-536`) places only hole values.
  `a_static_that_normalization_would_wrap_is_found` and
  `an_empty_static_at_an_optional_field_is_found` seed exactly the two faults named here and both
  report a disagreement. The corpus run still passes (412 runs, 687 roots).

### ✅ Verified - RF22 Opening an image is 7 to 22 times slower, including an image with no templates
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `NxIrImage::open` now calls `templates::validate` (`image.rs:855`), and
  `Context::new` (`templates.rs:336-365`) decodes every string, type, node and declaration entry
  into heap `IrItem` lists before any check, whether or not the section holds a template. Timed in
  release, 2,000 opens each, the corpus image against the same image rewritten without the section:

  | Image | Without | With | Ratio |
  | --- | ---: | ---: | ---: |
  | question-flow `main.nx` (105 templates) | 32.0 µs | 354.0 µs | 11.1x |
  | large-catalog `input.nx` (13 templates) | 13.3 µs | 296.2 µs | 22.3x |
  | color-library `color.nx` (149 templates) | 32.4 µs | 432.8 µs | 13.4x |
  | large-catalog `catalog.nx` (0 templates) | 64.5 µs | 457.0 µs | 7.1x |

  This is paid by every `PreparedModule::prepare` in production, in a change whose proposal says
  "no runtime behavior change" and whose purpose is speed. It also sits badly with the existing
  `nx-ir-format` scenario "A name is decoded only when it is named": the reader now reads every
  string and builds `by_name` on open. Validation is also quadratic in a template's size:
  `children` scans all later tnodes per tnode (`templates.rs:687-689`) and `entries_of` scans the
  node's statics, holes and children per property and content item (`:793-812`), so one element
  with n children costs n² on an image a stranger supplies.
- **Recommendation:** Validate over the borrowed cell tables instead of `decode_entry`: the checks
  need a node's kind, its reference, its property and content lists and a declaration's field list,
  all readable in place. Return early when the template table is empty and no node is a
  construction, or at least skip the type and declaration decode. Build the child list and the
  node-to-entry map once per template. Add a prepare-time figure to the PR next to the size table.
- **Fix:** `templates::validate` now reads the section and the tables it checks in place over the
  image's cells: no `decode_entry`, no string decode (names compared as bytes through
  `string_bytes`), the declaration-name map and declarations built lazily, one sorted
  node-to-entry vector per tnode in place of the quadratic scans, reusable buffers across
  templates. Release, 2,000 opens, without the section / before / after: question-flow `main.nx`
  22.4 / 248.0 / 60.2 µs (2.5x), large-catalog `input.nx` 9.8 / 136.6 / 28.4 µs (3.0x),
  color-library `color.nx` 19.3 / 238.3 / 78.5 µs (4.0x), large-catalog `catalog.nx` (no
  templates) 43.1 / 320.8 / 46.5 µs (1.1x). What remains is proportional to the section. Recorded
  as Implementation Note 9 and in the spec (linear, no string decoded).
- **Verification:** Re-timed from the scratch crate, release, 2,000 opens, without / with the
  section: question-flow `main.nx` 35.1 / 91.0 µs (2.6x), large-catalog `input.nx` 14.0 / 31.5 µs
  (2.3x), color-library `color.nx` 19.3 / 76.3 µs (4.0x), large-catalog `catalog.nx` 45.7 / 48.8 µs
  (1.1x). The image with no templates no longer pays, and what remains scales with the section
  (about 0.4 µs per template in `color.nx`). The reader reads cells in place, compares names as
  bytes, and matches entries through one sorted vector per tnode and a counting sort for children,
  so the quadratic scans are gone. I read the new `validate_tnode` for index panics and found none.

### ✅ Verified - RF23 The format document's worked example and the corpus README describe images that no longer exist
- **Severity:** Medium
- **Confidence:** High
- **Evidence:**
  - `docs/nx-ir-format.md:1645-1654` says the snippet's stripped image "is 848 bytes" with header
    `350 6` ("848 bytes, 6 sections") and a six-entry directory with strings at `0x58`. The
    committed `specs/ir-conformance/snippet/expected/input.nx.stripped.nxir` is 1,248 bytes; its
    header is `4e0 7` and its directory has a seventh entry `7, 0x35c, 0x184`, with strings at
    `0x64`. Every offset in the dump (`0058`, `0170`, `01a8`, `01b0`, `01d8`, `0318` and the lines
    under them) is 12 bytes low, and the dump stops before the templates section. The test
    `the_snippet_image_is_laid_out_as_the_document_says` was updated to seven sections; the
    document it names was not. The explained text at `:1737-1751` also lacks the templates block
    that `input.nx.stripped.nxir.txt` now ends with.
  - `image.rs:341` ("Last, so every other section keeps the offset it has without templates") and
    the PR text ("written last so every other section keeps its offsets and bytes") are wrong about
    offsets: the directory grows by one entry, so every section moves 12 bytes. Only the bytes are
    kept. `docs/nx-ir-format.md:559` says it correctly.
  - `specs/ir-conformance/README.md:69` still gives the sweep limit as 16,384 bytes
    (`damage.rs:28` is now 20,480), and `:190` still states the size budget as "without its debug
    section" (see RF24).
  - `docs/nx-ir-format.md:701` says "A shape lists property names before `content`". That holds for
    the example only: order is first use, and `<td>x</td>` followed by `<td class="a" />` gives the
    shape `content, class` (compiled and checked).
- **Recommendation:** Regenerate the worked example's dump and explained text from the committed
  image and add the templates section's cells to it, since it is the one place a reader sees the
  layout as bytes. Fix the comment and the PR sentence, update the README's two figures, and reword
  the shape sentence to "in this module `class` is used before any content".
- **Fix:** The worked example is regenerated from the committed
  `snippet/expected/input.nx.stripped.nxir`: 1,248 bytes, 7 sections, every section's cells
  (the node table also had property order from before, now in written order), and the templates
  section's 97 cells annotated, with the explained text copied from the `.txt`.
  `the_snippet_image_is_laid_out_as_the_document_says` now pins the length and the templates
  cells. The `image.rs` comment says bytes, not offsets; the README gives 20,480 and the new
  budget; the shape sentence now says names are in first-use order, "in this module `class` is
  used before any content". PR text corrected.
- **Verification:** The worked example now gives 1,248 bytes, `4e0 7`, strings at `0x64` and the
  templates entry `7, 35c, 184`, which are the committed image's cells (`od` on the file), and its
  explained text ends with the templates block of `input.nx.stripped.nxir.txt`. `image.rs:341` says
  bytes. The README gives 20,480 and the budget without debug and templates sections. The shape
  sentence (`docs/nx-ir-format.md:719`) is scoped to the module.

### ✅ Verified - RF24 The size budget requirement is unchanged in the spec while the test and the images no longer meet it
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `openspec/specs/nx-ir-format/spec.md:664-665` requires "the artifact emitted without
  a debug section SHALL be at most six times the UTF-8 length of the program's own module source",
  with the scenario at `:691-693`. `ir_corpus_tests.rs:1236-1241` now measures an artifact with
  `templates: None`, an artifact the compiler never emits, and Implementation Note 4 says
  color-library would be 7.5x and math-library 6.0x with the section. The delta
  `specs/nx-ir-format/spec.md` modifies only the flat-tables requirement, so after archiving the
  main spec will state a budget the shipped images break. `docs/nx-ir-format.md:1933` was changed
  to "without its debug and templates sections"; the spec and the README were not. The numbers
  behind it: `@nx/color/color.nx` grows 26,740 to 51,800 bytes (+94%) for 149 one-node templates
  with 596 value holes and no static entry, so the section there restates the node table and says
  nothing a runtime could not read from it. The design estimated "about a third" overall; the
  corpus total matches that (+34.1%), but UI-free library modules pay the most.
- **Recommendation:** The departure is reasonable for this phase, but it has to be a spec change:
  add a MODIFIED *corpus* requirement to the `nx-ir-format` delta that excludes the templates
  section from the budget and either sets a separate bound for the section or records the measured
  growth. Update the README. Consider, as a follow-up, not writing a template for a one-node
  construction with no static entry and no default (the reader would have to accept that), which
  would remove most of the growth in `color.nx`.
- **Fix:** The `nx-ir-format` delta now MODIFIES *A conformance corpus defines NX IR behavior*:
  the budget is measured with the templates section left out, the section's size has no bound in
  this phase and its growth is recorded, with a scenario for `color.nx` (26,740 to 51,800 bytes).
  One-node templates with no static and no default are still written (phase 3 needs every
  construction in one template; phase 6 removes the duplication): 671 of the corpus's 860. Stripped
  corpus 446,908 to 599,548 bytes (+34.2%); large-catalog `input.nx` +64.7%, question-flow
  `main.nx` +62.0%. Note 4 and the README updated.
- **Verification:** The `nx-ir-format` delta MODIFIES *A conformance corpus defines NX IR behavior*:
  the budget is measured without the templates section, with the scenario "The templates section is
  outside the budget" citing `color.nx`. Test, document, README and Note 4 agree. One-node templates
  are still written, by the coordinator's decision (every construction belongs to a template; phase
  6 removes the duplication); accepted.

### ✅ Verified - RF25 The expander has no test that it fails, no coverage figure, and no test of its linked-module checks
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `expander.rs` has one test, the corpus run, which asserts `runs > 0 && roots > 0`
  (`:879`) and no disagreement. Nothing shows that a wrong section produces a disagreement. That
  matters most for the checks only the expander makes: field references into linked declarations
  (`:300-302` with `entry`), the spread list against what a bag sets (`:324-334`), linked default
  holes (`:656-670`) and constness of a linked case (`:267-283`, `:461-464`). The spec assigns
  those to "the test suite in this change", and the reader accepts anything there. Also:
  - 680 roots were expanded, but the test does not say how many of the corpus's templates that is.
    A template in a branch no entrypoint takes is never compared, and nobody would know.
  - `template.case` and `template.handler` are never read. Only `declaration` is compared with the
    running frame (`:134-139`). Design §11 says the expander covers ownership.
  - The three expander scenarios (one element content item bound as itself, a two-module default
    from the declaring module, one item on a many-valued content field bound as a list) have no
    assertion of their own. They hold only if some corpus program happens to exercise them.
- **Recommendation:** Add seeded-fault tests: take a corpus module's decoded section, change one
  thing (a linked field index, a static's node, a missing default hole, a spread list without a
  field a bag sets, a linked constant case as a tnode), rebuild the image and require a
  disagreement. Count distinct templates expanded against templates present, print it, and fail or
  list the ones never reached. Check `handler` against the innermost enclosing `actionHandler` and
  `case` against the case whose defaults are running, or drop the claim from design §11. Give the
  three scenarios direct tests on small two-module programs.
- **Fix:** Seeded-fault tests in `expander.rs`, each on a section the reader accepts: a static that
  normalization would wrap (`many=3` at `int+`), `{}` static at an optional field, swapped linked
  field references, a hole moved to another linked field, a missing linked default hole, a wrong
  handler; a positioned `{}` static is shown refused by the reader. Each requires a disagreement.
  The expander checks `case` and `handler` against the frame the runtime's own module walk
  finds. The corpus test prints templates reached by module (319 of 860 over 412 runs and 687
  roots, most unreached ones in `color.nx`). The three scenarios have direct tests (one element
  item bound as itself, one item on a `+` content field as a list, a two-module default from the
  declaring module) plus `{}` items yielding nothing.
- **Verification:** Seeded-fault tests exist and pass for a wrapped static, an empty static at an
  optional field, a swapped linked field reference, a hole on the wrong linked field, a missing
  linked default hole and a wrong handler; the three scenarios and `{}` items have direct tests. The
  corpus test now prints coverage: 319 of 860 templates reached, with the unreached ones listed by
  module (447 of the 541 are the three copies of `color.nx`). That figure is modest, but it is now
  visible, which is what was asked. Constness of a linked case has no seeded fault of its own; the
  reader test `a_linked_union_case_is_accepted_...` and the expander's check cover the two halves.

### ✅ Verified - RF26 The reader accepts sections that break the layout rules a consumer will index by
- **Severity:** Low
- **Confidence:** High
- **Evidence:** Opened corpus images with one change to the decoded section (conditional-properties
  `main.nx`, large-catalog `input.nx`); each of these was accepted:
  - two static entries of a tnode swapped, so they are no longer sorted by `(field, position)`;
  - two value/items holes of a tnode swapped, and a default hole moved before a value hole, against
    "value, items and spread holes SHALL follow the order of their entries … and default holes SHALL
    follow in field order";
  - a field repeated in a spread hole's field list. The list is checked for range only
    (`templates.rs:755-761`), never against the names the spread's bags set, although the bags are
    local nodes;
  - a child tnode cut out into a template of its own, with a hole naming the construction node in
    its parent. Coverage counts the node once, so "a child template node, when it is a
    construction node" and "its root SHALL be a construction node that is not a property value or
    content item of another construction node" are not enforced. Pre-order is not checked either,
    only parent-before-child (`:615`).

  None of these is in the validation requirement's list, so the code matches the spec. But a
  phase 3 runtime that binary-searches statics by field, or stops at the first default hole, will
  misread a section the reader called valid, which is what RF10 and RF18 set out to prevent.
- **Recommendation:** Check static order, hole order, that a value or items hole's node is not a
  local construction, and that a spread list equals the resolved names of its bags when the target
  is an element or a local declaration. Add the four rules to the validation requirement. Each is a
  few lines in `validate_tnode`.
- **Fix:** The reader now refuses statics out of `(field, position)` order, holes out of entry
  order or default holes before others or out of field order, a node held by two entries, tnodes
  out of pre-order, a root that is an item of another construction, a value or items hole on a
  local construction node, and a spread list that is not exactly the deduplicated names its bags
  set (element or local target). Added to the validation requirement (with a scenario), design §11
  and the document. Tests: `the_reader_refuses_entries_out_of_order`,
  `..._a_spread_list_its_bags_do_not_set`, `..._a_child_cut_out_into_a_template_of_its_own`,
  `..._template_nodes_out_of_pre_order`.
- **Verification:** Re-ran the mutated-image probe on both images. Swapped statics: refused ("static
  entry 1 is not after the one before it by field and position"). Swapped holes and a default hole
  before a value hole: refused ("out of the order of the entries the holes hold"). Repeated spread
  field: refused ("field list is not the fields its bags set"). Child cut out under a hole: refused
  ("the root … is a property value or content item of another construction"). Pre-order is checked
  with a stack. A program with nested spreads and two spreads on one element still opens, and all
  150 compilable `.nx` files in the repo still compile and explain.

### ✅ Verified - RF27 Reader and scenario tests are missing for rules the tasks say are covered
- **Severity:** Low
- **Confidence:** High
- **Evidence:** Task 1.4 says "each validation failure with its diagnostic". `ir_templates_tests.rs`
  (`:607-760`) has no case for: a node described by two tnodes; a tnode on a node that is not a
  construction; a field set twice or both static and hole; a value hole turned into an items hole
  on a property; a static `unionCase` of a local case that is not constant; a default entry on an
  element or an update record; a tnode whose child holds no entry; a section with trailing cells or
  a short entry; a linked `unionCase` accepted both as a tnode and as a static. The damage sweep
  reaches some of these by chance and asserts only "refused or valid". For scenarios:
  - "Other sections keep their indices" is argued by construction
    (`compilation_is_deterministic_and_appends_template_strings_last` checks that `content` is the
    last string), with no comparison of the other sections' bytes.
  - "Statistics reproduce the static census" names large-catalog; the test
    (`stats_count_templates_nodes_statics_and_holes`) checks `contains("holes ")` on `RowView`. The
    numbers in the document's example are pinned by no test.
  - "The TypeScript runtime skips the section" is tested for a well-formed section only. The
    requirement that a malformed section is skipped until phase 4 has no TypeScript test; the
    existing sweep asserts "refused or valid", not "same value".
  - Implementation Note 1 (no default entry on an update record) has a reader rule
    (`templates.rs:1001-1005`) and no test.
- **Recommendation:** Add the missing `assert_refused` cases; they are one closure each. Compare
  the non-template sections of an artifact with the same artifact built with extraction skipped.
  Assert the exact `--stats` text for `RowView` (the document's block) and for the large-catalog
  image. In `corpus.test.mjs`, overwrite a few cells inside the templates section and require the
  same outcome as the intact image.
- **Fix:** `the_reader_refuses_each_remaining_entry_rule` covers a non-constant local union static,
  a field both static and hole, an items hole on a property, a tnode on a non-construction, a
  default on an element and on an update record, and a child its parent does not hold; a node
  described twice is refused through the cut-out test. `a_linked_union_case_is_accepted_...`
  covers the linked case both ways; `templates.rs` unit tests cover trailing cells and short or
  long entries. `other_sections_keep_their_indices` compares every other section with an artifact
  built with extraction skipped. The stats tests assert the exact text for `RowView` and
  large-catalog. `corpus.test.mjs` adds a damaged-templates variant that must evaluate as the
  intact image.
- **Verification:** The named tests exist and pass (`cargo test -p nx-codegen ir_templates`: 34;
  `cargo test -p nx-ir`: the layout unit tests). `other_sections_keep_their_indices` compares
  against an artifact built with extraction skipped. `corpus.test.mjs` now compares three variants,
  with the section, without it and with it damaged, over 412 runs, and passes.

### ✅ Verified - RF28 The multi-item branch for a single-valued content field is unreachable from the compiler and untested
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** Implementation Note 2 changed the spec, the extractor (`ir_templates.rs:886`), the
  reader (`templates.rs:895-909`), the expander and the document for `<One>{a}{b}</One>`, "which
  evaluation rejects at run time". The type checker rejects it first. Tried `{x}{y}`,
  `{f()}{f()}`, `<a/><b/>`, text with an element, two `object?` calls on a `?` field, two function
  references, and `{if c {1}}{if d {2}}`: each fails with "Content for 'One' binds to 'body'
  expects object, found object+" (or `object*`). A `string` content field folds its items into one
  `concat`. No test in the diff builds such a node. Medium confidence because a form I did not try
  may get through.
- **Recommendation:** If a source form reaches it, add that program as an emitter test and to the
  corpus. If none does, keep the branch as a defence for hand-built images, say so in the note, and
  cover it with a reader test on a hand-built node so the rule is exercised at least once.
- **Fix:** No source form found reaches it either, so the branch stays as a defence for
  hand-built images; Note 2 says so, and
  `several_items_on_a_single_valued_content_field_are_positioned` exercises it on a hand-built
  node.
- **Verification:** Note 2 now says the branch is a defence for hand-built images, and
  `several_items_on_a_single_valued_content_field_are_positioned` exercises it.

### ✅ Verified - RF29 What a template assumes about a linked declaration is wider than the link check planned for it
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** For a construction of a linked declaration the extractor reads the declaration it
  compiled against (`ir_templates.rs:272-284`, `:460-464`) and bakes in more than field indices and
  case constness: whether each literal is static at the field's *type* (`:802-808`), which field is
  the content field and whether it admits many (`:877-881`, which decides positions and hole
  kinds), which left-out fields *have* a default (`:913-947`), and the emit list (`:610-617`). The
  snippet image shows it: `#0="Column"`, `#1=8`, `#2[0]=<SkiaLabel>` against `drawnui.nx`.
  `LinkOptions::allow_version_mismatch` (`program.rs:24-27`) lets a program link a module that
  differs from the one it was compiled against. Design §2 and §11 list only "field references into
  it, and whether its union case is constant" for phase 3's `nx-ir-templates-link`. Nothing is wrong
  in phase 1, where nothing consumes the section, but the list is what phase 3 will implement.
- **Recommendation:** Extend the design's list of link-time checks to field type (for static
  eligibility), the content mark and occurrence, default presence, and emits, or decide that a
  template of a linked declaration is trusted only when the linked module's fingerprint is the
  recorded one. Record the decision in Decision 2.
- **Fix:** Decision 2 now lists every link-time assumption (field references, case constness,
  static eligibility at the field's type, content field and occurrence, default presence, emits)
  and says phase 3 must check them all or trust a linked declaration's template only at the
  recorded fingerprint, since `allow_version_mismatch` exists. §11 and the spec point to it.
- **Verification:** Decision 2 lists the assumptions (field references, constness, static
  eligibility at the field's type, content field and occurrence, default presence, emits), names
  `allow_version_mismatch`, and requires phase 3 to check them all or trust a linked template only
  at the recorded fingerprint.

### ✅ Resolved - RF30 Node walking and target resolution are written four times, and the extractor looks names up linearly
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** The children of each node kind are listed by operand position in
  `ir_templates.rs:133-203`, again in the runtime's `Node::children` (`module.rs:561`) and again in
  `image.rs`'s `visit_references`. A node kind added to the format and missed in the extractor's
  copy makes `frames()` miss its subtree, and a valid program then fails to compile with
  "construction node N is written in no declaration" (`:744-745`). Bag walking exists as
  `bag_names` (`ir_templates.rs:511`) and `count_bags` (`templates.rs:1111`); "what does this node
  construct" as `Extractor::target`, `Context::target`, the explainer's `local_field_name` and the
  expander's `resolve_field`. In the extractor, `string_index` (`:240-252`), `declaration` (`:272`)
  and `ir_declaration` (`:287`, which allocates a `String` per call) scan the whole string or
  declaration list per lookup, and `is_construction` runs them several times per node.
- **Recommendation:** Put one child visitor and one bag visitor in `nx-ir` (over cells or `IrItem`)
  and use them from the extractor, the stats and the reader. Build name-to-index maps once in
  `Extractor`. Add a test that every node kind with a node operand is walked by the extractor, so a
  new kind fails a test and not a user's build.
- **Fix:** `nx_ir::node_operands` walks a node's operands from the format's own layouts and replaces
  the extractor's hand list; `every_node_operand_of_every_node_kind_is_walked` covers every kind.
  `nx_ir::for_each_binding_bag` serves both the extractor's `bag_names` and the stats. The
  extractor builds string and declaration name maps once.
- **Status:** Partly open. The four "what does this node construct" copies (extractor, reader,
  explainer, expander) and the runtime's `Node::children` remain: they work over different
  representations (codegen model, image cells, decoded items, the runtime's prepared module), and
  sharing them is a refactor of its own, best done in phase 3 when the runtime reads templates.
- **Verification:** The part that could break a user's build is fixed: the extractor's child walk is
  `nx_ir::node_operands`, driven by the format's layouts, with
  `every_node_operand_of_every_node_kind_is_walked`; bag walking is shared; the extractor's lookups
  are maps. Deferring the remaining "what a node constructs" copies to phase 3 is acceptable. They
  sit over four different representations, and they check one another: a disagreement between the
  extractor and the reader is a refusal, and between either and the runtime an expander
  disagreement. Phase 3 rewrites the runtime's side anyway. Carry it as a phase 3 task so it is not
  lost.

### ✅ Verified - RF31 Explain prints a template node's entries out of source order
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `explain.rs:267-325` prints a tnode's statics, then its holes, then its children.
  For `<div><td>x</td><td class="a" />text {x} more</div>` the block reads `content[2]="text "`,
  `content[4]="more\n"`, `content[3]={hole 0: items @6}`, `content[0]=<td>`, `content[1]=<td>`.
  The committed `.nxir.txt` files are meant for review ("so a review reads text"), and a content
  list in the order 2, 4, 3, 0, 1 is hard to read against the source.
- **Recommendation:** Merge the three lists and print properties in property-list order, then
  content by position, then defaults. The corpus texts regenerate.
- **Fix:** `explain.rs` merges a tnode's statics, holes and children and prints properties in
  property-list order (spreads at their index), then content by position, then defaults by field.
  The corpus texts are regenerated.
- **Verification:** The probe now prints `content[0]=<td>`, `content[1]=<td>`, `content[2]="text "`,
  `content[3]={hole}`, `content[4]="more\n"`, and spreads print at their property index between
  plain properties.

**Departures (design *Implementation Notes*):**

| Note | Verdict |
| --- | --- |
| 1. Update records get no default entries | Sound. Matches `normalize_patch_fields`; spec and reader agree. Needs a reader test (RF27). |
| 2. Several content items on a single-valued field are positioned | Harmless, but unreachable from source as far as I could find, and untested (RF28). |
| 3. Literals normalization would change are holes | Sound and conservative. The compiler already folds numeric literals to the field's type (`a=3` at `float64` is the constant `3.0`), so these cases are mostly unreachable too. |
| 4. Size budget measured without the section | Acceptable, but it is an unrecorded change to an existing requirement (RF24). |
| 5. Code placement | Sound. `tasks.md` still names `ir.rs` and `image.rs`. |
| 6. Expander splices `{}` and compares each root | Comparing each root is good. Splicing every entry hides RF20 and is part of RF21. |
| 7. Explain prints the block only with templates; `--stats` replaces the explanation | Sound. |
| 8. Sweep limit 16 KiB to 20 KiB | Sound; the README was not updated (RF23). |

**Questions:**
- Should a one-node template with no static and no default be written at all (RF24)? It is most of
  the growth in library modules.
- Is 0.3–0.45 ms per `prepare` acceptable until phase 3, or is RF22 to be fixed in this change?

**Summary:**
- 12 findings: 1 High, 5 Medium, 6 Low. None open from the spec review.
- Extraction is in good shape. Classification, field references, spreads, conditional defaults,
  frames and content positions matched evaluation in every program I compiled, with one exception:
  an empty `{}` content item is a static that contributes nothing (RF20). The section encoding and
  the reader's structural checks are careful, and I found no panic path.
- The weak part is the proof. The expander shows that every entry is present and addressed
  correctly, and that is worth having. It does not show that a static entry is a final value,
  because it normalizes and splices statics like any other input (RF21), and it has no test that it
  can fail (RF25). RF20 passing 405 runs is the evidence.
- Opening an image got an order of magnitude slower (RF22), which should be fixed or accepted
  explicitly before merge.
- The worked example in the format document is stale (RF23) and the size budget change is not in
  the spec (RF24).
- Recommended before merge: RF20, RF21, RF22, RF23, RF24, RF25. RF26–RF31 can follow.
- **Verification pass (2026-12-02, on `fe3d7cce`):** RF20–RF29 and RF31 verified, RF30 resolved by
  deferral of its remaining part to phase 3. None reopened and no new finding. Re-ran: the RF20
  `{}` probe, the RF22 open timings (now 1.1x to 4.0x, from 7x to 22x), the RF26 mutated images
  (all refused), the edge-case programs, the whole-repo compile-and-explain sweep (150 files),
  `cargo test -p nx-codegen ir_templates` (34 pass), `cargo test -p nx-ir`, the expander tests
  (corpus run plus seeded faults), `cargo test -p nx-api ir_` (259 pass), and
  `node test/corpus.test.mjs`. The Rust damage sweep in release
  passes over 36 programs with no panic (48,292 damaged templates cells refused,
  12,180 read as valid). All 31 findings of this report are now verified or
  resolved.

## Float32 statics review (2026-12-02, on `941f1a00`)

**Scope:** commits `9c29f32d`, `536a8944` and `941f1a00` only (after `57d39f1f`): a number literal
at a `float32` field is a static entry read rounded, a constrained field counts as its base type,
the reader's `float32` check, the expander's rounding and its seeded fault, the new conformance
programs (`templates` gains `swatch()` and `ramp()`, `color-library` gains `named()` and
`operations()`), and the spec, design and docs text for them.

**How I checked:** read the three diffs; compiled probe programs for every place a literal meets a
`float32` or constrained type (property, default, single content, content list, union case,
component) and compared `nxlang ir explain` with `nxlang run`; ran
`cargo test -p nx-codegen ir_templates` (36 pass), the expander tests (416 corpus runs, 856 roots,
no disagreement, 470 of 862 templates reached; 14 pass), `cargo test -p nx-api ir_` (259 pass) and
`node test/corpus.test.mjs` (1,794 ok); summed `ir explain --stats` over the stripped corpus
(862 templates, 2,718 statics, 917 holes, matching the documented counts); ran `toHsl` and
`toOklch` over the 14 colors of `named()` on both runtimes.

### ✅ Verified - RF32 A literal in a content list with a constrained item type is static without a compile-time check

**Severity:** High
**Confidence:** High

**Evidence:**
- `design.md:166-167` and `specs/ir-templates/spec.md:72-73` justify "a constrained field counts
  as its base type" by saying that a literal bound to one is checked when the program compiles.
  That holds for a property value, a default and single-valued content. It does not hold for the
  items of a many-valued content field.
- Probe, on `941f1a00`:

  ```nx
  type M = { content xs?: (int where in 1..=8)+ }
  let root() = <M>{3}{9}</M>
  ```

  It compiles. `nxlang ir explain` shows static entries `xs[0]=3` and `xs[1]=9`. `nxlang run`
  fails with `[nx-ir-boundary-constraint] Expected M.xs[1] to be in 1..=8, got 9.` The same
  happens with `(float32 where >= 0.0)+` and `<M>{0.1}{-1}{2}</M>`: static `xs[1]=-1.0`, and the
  run fails with `Expected M.xs[1] to be in >= 0.0, got -1.`
- The property form `<M xs={3 9} />` and single-valued content `<M>{9}</M>` are both refused at
  compile time, so the gap is the content-list path of the type checker
  (`check_constant_constraint` has one call site, `crates/nx-types/src/infer.rs:7127`). The
  representability check does run there: `<M>{16777217}</M>` at `float32+` is refused.
- The emitter does not look at the field type for a positioned literal:
  `crates/nx-codegen/src/ir_templates.rs:852-858` makes every positioned literal except `{}` a
  static. The reader checks no constraint, and the expander cannot see it, because the expansion
  and the evaluation both normalize and fail in the same way.
- Result: a phase 3 consumer that uses a static entry as the field's final value builds
  `xs = [3, 9]` where evaluation fails. That is the property static entries exist to guarantee.
  The positioned bypass predates these commits, but before them the design did not claim that a
  constrained literal is proven at compile time. This round's rule rests on that claim.

**Recommendation:**
- Preferred: check content-list literals against the item constraint in the type checker, as the
  property form already is. Then the claim in Decision 5 is true and the emitter needs no change.
- Until that lands, or if it belongs to another change: make a positioned literal at a constrained
  item type a hole in `ir_templates.rs`, and say so in Decision 5 and the spec.
- Either way add an emitter test with a constrained content list, and a compile-fail test for an
  out-of-range content item.

- **Fix:** Took the preferred route. `check_content_binding` (`crates/nx-types/src/infer.rs`) now
  runs `check_constant_constraint` on each item of a many-valued content list whose item type is
  constrained, as a braced list at a property is, so `<M>{3}{9}</M>` at `(int where in 1..=8)+` and
  `<M>{0.1}{-1}{2}</M>` at `(float32 where >= 0.0)+` are `constraint-violation` at `9` and `-1`
  (new test `each_content_list_literal_is_checked_against_the_item_constraint` in
  `crates/nx-types/tests/value_constraints.rs`, which also checks that in-range lists stay clean).
  The `value-constraints` spec already requires this for sequence items, so no spec delta is
  needed there. Decision 5 now says content-list items are included. The emitter is unchanged; new
  emitter test `an_in_range_literal_in_a_constrained_content_list_is_static` shows in-range items
  stay static. Nothing relied on the old behavior: the corpus regenerates unchanged (except the
  RF33 comment) and every workspace test passes.
- **Verification:** On `495ac5a4`, with `nxlang` rebuilt. Both original probes are now compile
  errors: `` `9` is outside the constraint for `content`: `int where in 1..=8` `` and
  `` `-1.0` is outside the constraint for `content`: `float32 where >= 0.0` ``. So are the
  variants: a braced list inside the content (`{3 9}{2}`, `{2}{3 9}`), a literal next to a call
  (`{3}{n()}{9}`), a literal after `{}`, a parenthesized literal, a constant expression
  (`{4 + 5}`), an alias item type (`Lvl+`), an int literal at a constrained `float32` list, a
  nested record inside another content list, a component's content parameter and a union case
  (`<U.mc>{3}{9}</U.mc>`). In-range lists compile and stay static (`xs[0]=3`, `xs[1]=4`,
  `xs[2]=8`). A non-constant item (`{ys()}`, `{if true { 9 } else { 2 }}`) is an items hole and
  fails at run time with `nx-ir-boundary-constraint`, which is correct. Content has no spread
  syntax (`{...ys()}` is a syntax error), so that case does not apply. Decision 5 in `design.md`
  now names content-list items. `cargo test -p nx-types` (50 pass in `value_constraints`),
  `cargo test -p nx-codegen ir_templates` (37 pass), the expander tests (14 pass),
  `cargo test -p nx-api ir_` (259 pass) and `node test/corpus.test.mjs` (1,794 ok) pass.

### ✅ Verified - RF33 The `toHsl` and `toOklch` difference between the runtimes is recorded only as a source comment

**Severity:** Medium
**Confidence:** High

**Evidence:**
- `specs/ir-conformance/color-library/main.nx:41` says the two conversions "can differ in the last
  digit between the Rust and TypeScript runtimes, so they are left out" of `operations()`.
- I reproduced it. Over the 14 colors of `named()`, 11 fields differ. Examples:
  `toHsl(cornflowerBlue).h` is 218.54014384752267 in Rust and 218.5401438475227 in TypeScript;
  `toHsl(tomato).h` is 9.130434405502271 and 9.130434405502285; `toOklch(darkOrange).h` is
  154.949139974142 and 154.9491399741421.
- `toHsl` uses only `+ - * /`, `min` and `max`, so the cause is not a math library. The two
  runtimes evaluate the same expression in a different order or with a different intermediate
  width. That is a parity defect in the IR runtimes, which the conformance suite exists to find.
- It predates this change and these commits did not cause it. But the only record is that
  comment. `specs/future.md` has no entry, and its line 325 states parity between the two IR
  runtimes as a requirement.

**Recommendation:**
- Record it where it will be found: an entry in `specs/future.md` (or an issue) with the two
  functions, one failing input and the expected follow-up, and point the comment at it.
- Fix it in a separate change. Start with `toHsl`, where an arithmetic-only difference should be
  quick to locate; a likely cause is the intermediate `float32` rounding of a channel in one
  runtime only. Then add both functions to `operations()`.

- **Fix:** Added the entry "`@nx/color`'s `toHsl` and `toOklch` differ in the last digit between
  the IR runtimes" to `specs/future.md`, with the three example values above and a note that it
  needs its own change, after which both functions go back into `operations()`. The comment above
  `operations()` in `specs/ir-conformance/color-library/main.nx` now points at that entry. The
  parity bug itself is not fixed here.
- **Verification:** `specs/future.md` has the entry, with what was observed, why it matters and
  what would settle it, and the three example values match my measurements. The comment in
  `color-library/main.nx` names the entry. The regenerated images differ only by that comment's
  source text. Recording it was what this finding asked for; the parity defect stays open in
  `specs/future.md`.

**Questions the coordinator asked:**
- **Is treating a constrained field as its base type safe?** Yes for property values, defaults
  and single-valued content: an out-of-range literal there is a compile error (`2.0` is outside
  the constraint for `b`, and so on), and a literal never carries a `check` node, so no checked
  value becomes static. No for a content list (RF32).
- **Is the rounding rule exact and the same everywhere?** Yes. The emitter
  (`ir_templates.rs`, `is_static_at`), the reader (`crates/nx-ir/src/templates.rs:669-700`), the
  expander (`at_field_type`), the spec and the docs agree: round to nearest `float32`, ties to
  even; an integral value is static only when it is exactly a `float32`. The compiler already
  folds every float literal at a `float32` site, so on a compiled image the consumer's rounding
  changes nothing, as the design says. Two limits, neither a finding: only hand-built images
  exercise the rule, and the reader checks local fields only.
- **Do the seeded faults catch a missing rounding?** Yes. `unrounded()` rewrites the static
  constants to their shortest decimal; the expander agrees with rounding on and reports a
  disagreement with `ROUNDS` off. 0.25 would not show it, but 0.623, 0.1 and 0.7 do.
- **Is leaving out `toHsl` and `toOklch` hiding a real parity bug?** Yes (RF33).

**Summary:**
- 2 new findings: 1 High (RF32), 1 Medium (RF33). Both open.
- The rounding rule, the reader check, the expander and the documented counts are correct and
  consistent. Tests pass.
- RF32 should be fixed, or the content-list case made a hole, before merge. RF33 needs a record
  now and a fix in its own change.
- **Verification pass (2026-12-02, on `495ac5a4`):** RF32 and RF33 verified. None reopened and no
  new finding. All 33 findings of this report are now verified or resolved.
