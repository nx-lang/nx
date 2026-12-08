# Review: add-change-stream

## Scope
**Reviewed artifacts:** `proposal.md`, `design.md`, `specs/change-stream/spec.md`, `specs/dom-applier/spec.md`, `tasks.md`  
**Reviewed code:** None. This is a spec-only review, and no implementation exists. The artifacts were checked against:
- `crates/nx-ir-runtime/src/eval.rs` (`eval_element`, `bind_content`, `eval_handler`), `normalize.rs`, `value.rs` (`to_host`), `tree.rs`
- `crates/nx-value/src/lib.rs`
- `specs/ir-conformance/*/expected/results.json`
- `add-template-ir` (`design.md` and `specs/ir-templates/spec.md` on `origin/claude/add-template-ir`)
- the spike (`spikes/binary-runtime/core/src/ops.rs`, `web/bench.js`, `rows.nx` on `origin/claude/project-thread-zpy43m`)

`openspec validate add-change-stream --strict` passes.

## Findings

### ✅ Verified - RF1 The batch layout is not specified to the cell, so two encoders cannot be byte-identical
- **Severity:** High
- **Confidence:** High
- **Evidence:**
  - The header is "magic `NXCS`, version `1`, sequence number and cell count" (`specs/change-stream/spec.md:5-6`). Nothing says whether the magic is one cell or what its byte order is, or whether the cell count includes the header.
  - The spec says every section is "present and an empty one written as a count of `0`" (`spec.md:6-7`). The design says the op section is "the rest" with no count (`design.md` §1).
  - A type entry is written as `[type id, kind, name, [field...], [case...]]` (`spec.md:38`). The encoding of the nested lists is never given. It could be count-prefixed, or the offset-table-plus-pool shape of the IR, which design §1 hints at with "Cells match the IR's own encoding".
  - The string section layout (first id, count, byte length, end offsets, zero-padded blob) is only in `design.md` §1. The spec does not state the padding bytes, whether offsets are cumulative, or what the first id is when the count is `0`.
  - The type and template sections come before the string section, but their entries name strings that the same batch defines.
  - The value kinds of a field have no numbers. The design lists "string, int, float, bool, node, list, any" (§3), and the specs also use a "handler-kind" (`spec.md:42`, `dom-applier/spec.md:191`).
  - `none` is used at `spec.md:108` and never defined.
  - The `(field, value)` pairs of `CREATE` and of an inline record have no required order.
  - The float's word order is not stated. The int says "low word first" (`spec.md:58`).
- **Recommendation:** Add a normative cell-level grammar to the spec, not only to the design:
  - the header cells in order, with the magic as the constant `0x5343584E`, and a flags or reserved cell;
  - one list encoding used everywhere;
  - `none = 0xFFFFFFFF`;
  - numbered value kinds, including case, record and handler;
  - an explicit count or length for the op section;
  - the string section before the type and template sections, or a statement that names resolve after the whole batch is read;
  - pairs in ascending field order;
  - both 64-bit payloads low word first;
  - a batch length that is a multiple of 4 bytes.
- **Fix:** Spec rewritten as the normative wire format: 6-cell header (magic 0x5343584E, version, flags, direction, sequence, cell count incl. header), sections strings→types→templates→ops→frees each a list, one list encoding, `none`, numbered value kinds and value tags, pairs ascending, 64-bit low word first, padded string blob with cumulative offsets, first id `none` when empty.
- **Verification:** Verified. The spec now gives the six header cells, the section order, one list encoding, `none`, numbered value kinds and tags, and low-word-first 64-bit payloads (`spec.md:3-19`, `31-44`, `81-87`, `111-127`). What is still loose at the byte level is tracked as RF24 and RF25.

### ✅ Verified - RF2 The template entry cannot be encoded as written, and it drops positions that phase 1 keeps
- **Severity:** High
- **Confidence:** High
- **Evidence:** `spec.md:105-112` and `design.md` §6 describe a template entry in prose only.
  - The entry has no template id, no node count, no static count and no hole count.
  - The root's parent is not said to be `none`, and nothing says the root is always id `base`.
  - Static fields are `(field, value)` pairs with no position. Phase 1 static entries are `[field, position?, node]`, because a static content item can sit between a child node and a hole, as in `<td>Total: {n}</td>`. Without a position, a static item in a list field cannot be placed.
  - An items hole's `position` is in template coordinates. The rule for the final index is missing. It has to say that holes are filled in order and each is shifted by the item counts of earlier holes in the same field.
  - `INSTANCE` has no hole count, so a relay or validator cannot skip it without the template.
  - The spec says "the template's hole order". Phase 1 does not define a hole order.
- **Recommendation:** Specify the entry as cells, for example `[template id, node count, hole count, tnode..., hole...]`, with:
  - a tnode of `[type, parent|none, field|none, position|none, static count, (field, position|none, value)...]`;
  - a normative hole order, such as by `(tnode, field, position)`;
  - the placement rule for several static items and holes in one list field;
  - a hole count on `INSTANCE`.
- **Fix:** Template entry specified as cells with tnodes (type, addressable, parent?, field?, position?, statics with positions) and holes sorted by (tnode, field, position); list-field placement rule; `INSTANCE` carries a hole count.
- **Verification:** Verified. The entry has an id, counted tnode and hole lists, statics with positions, a hole sort order, a list-field placement rule and a hole count on `INSTANCE` (`spec.md:182-191`). One new contradiction in the tnode's `position` is RF26.

### ✅ Verified - RF3 Phase 1 templates contain authored-component nodes and spread holes, and the stream does not say how either becomes a stream template
- **Severity:** High
- **Confidence:** Medium
- **Evidence:**
  - In `add-template-ir`, a `component` construction is a template node, and its content children are tnodes of the same template. This spec makes authored components transparent (`spec.md:144-152`). A stream template therefore cannot mirror an IR template that holds an authored component. The component tnode has to become a hole, and its content subtree has to become separate templates or hole values. No rule says how.
  - The spec says "Default holes and spread holes ... SHALL be resolved by the producer, so a host sees only value holes and items holes" (`spec.md:109-110`). A spread sets a set of fields that is not known when the template is sent, so it cannot be a fixed value hole.
  - There is no way to leave a field absent in an `INSTANCE` hole (see RF5).
  - Determinism requires the "type and template order" to be fixed (`spec.md:155-156`). The numbering of stream templates is not defined: per IR template, per split, per module order, or first use.
- **Recommendation:** Add a "stream templates from IR templates" requirement that covers:
  - splitting at authored-component tnodes;
  - how a spread becomes ops, for example one value hole per field of the bag's declared shape with an "absent" value, or `SET`s after the `INSTANCE`;
  - a deterministic template id assignment.

  This is the main item that could block phase 3.
- **Fix:** New requirement *Stream templates are derived from IR templates by a fixed rule*: authored-component tnodes become holes with content subtrees as separate templates, spreads become per-field value holes with `absent`, defaults become value holes, one template per namespace context, ids by first instantiation.
- **Verification:** Verified. The derivation requirement exists and covers authored components, spreads, defaults, namespaces and template ids (`spec.md:201-215`). Cases it does not cover are RF27.

### ✅ Verified - RF4 "Authored components are transparent" contradicts the golden and round-trip requirements, and the reference producer cannot do it with its stated inputs
- **Severity:** High
- **Confidence:** High
- **Evidence:**
  - `spec.md:171-173` requires the mirror's value to equal each corpus function entrypoint's result. Function results contain authored-component descriptors that were never rendered. `specs/ir-conformance/components/main.nx` `root()` returns `<Stack ...><Greeting name="Ada" /></Stack>`, and `expected/results.json` holds `{"$type":"Greeting","name":"Ada"}`. `Greeting` is authored.
  - `spec.md:149-152` says the stream "SHALL contain a `div` node, not a `Card` node". Both requirements cannot hold for the same stream.
  - Design §9 says the reference producer substitutes "each component's render" from lifecycle values. That needs `nx-ir-runtime` and `InstanceTree`. The crate depends only on `nx-value` and `nx-ir` (`proposal.md` Impact), and `diff_values(old, new)` takes two values and no program.
  - Nothing covers a component that renders a sequence or the empty value into a single-valued field.
- **Recommendation:** Pick one of these.
  1. Phase 2 goldens encode values as given, with authored descriptors as ordinary records. Transparency becomes a requirement on the phase 3 producer only, and the scenario is reworded.
  2. The producer takes an already-composed value, and the spec says who composes it and from what.

  Either way, state what the mirror reads back for a transparent component and what happens when a render yields zero or several items.
- **Fix:** Option 1: phase 2 goldens encode values as given; authored descriptors are nodes of kind `authored component` and round-trip unrendered. Transparency is a requirement on a rendering producer (phase 3), including renders of several or no items.
- **Verification:** Verified. Option 1 was taken: the reference producer encodes authored descriptors unrendered as nodes of kind `4`, and transparency is a requirement on a rendering producer only (`spec.md:213-215`, `266-268`, `286-288`; design §10). The `$env` stamp on descriptors is RF28.

### ✅ Verified - RF5 List fields, the one-item content rule and absent-versus-empty cannot be read back from the schema
- **Severity:** High
- **Confidence:** High
- **Evidence:** The value model is this.
  - An element with one child binds `content` to the child itself, with several binds a list, and with none has no `content` field at all (`eval.rs:1826-1832`).
  - A declared content field of `+` or `*` is always a list, and `?` or exactly-one is the item (`bind_content`, `eval.rs:2124-2158`; `normalize.rs:129-134`).
  - A field left out with no default is absent from the map. A `.Update` record separates a present-empty field (`null`) from an absent one (`value.rs:766-770`).
  - `NxValue::Null` and `NxValue::Array([])` are not equal.

  The schema carries only `[name, value kind]`. It has no occurrence, no content-field marker and no item kind. So the mirror cannot know whether a one-item list reads back as the item or as a list (`spec.md:164-166`, design §5: "still follows the declaration's occurrence"). The DOM applier cannot find "the content field" of an external component. Tag `0`, empty, cannot say "field absent", so `SET n f empty` is ambiguous between removing the key and setting the empty sequence. It is also unstated whether `SET` is legal on a list field, and whether list ops are legal on a field that currently holds one item.
- **Recommendation:**
  - Add per-field occurrence (one, `?`, `+`, `*`) and a content flag to the type entry.
  - Define the read-back rule per field kind, including the element's absent `content` at zero children.
  - Add an explicit "absent" value, or an `UNSET` op. It is also needed for `INSTANCE` holes and for the DOM rule "removed when its value is empty".
  - Say what `Null` reads back as.
- **Fix:** Fields carry occurrence and a content flag; read-back rules per occurrence and for element content; new `absent` value tag removes a field; `empty` reads back as the empty sequence.
- **Verification:** Verified. Fields carry occurrence and a content flag, `absent` is tag `0`, and the read-back rules are stated per occurrence and for element content (`spec.md:81-87`, `115`, `269-272`). `Null` on update records is covered in RF28.

### ✅ Verified - RF6 Node versus inline is left to the producer's intent, so golden bytes are not determined
- **Severity:** High
- **Confidence:** High
- **Evidence:** "A record SHALL be sent as a node when the producer may later change its fields, and inline otherwise" (`spec.md:61-62`) is not testable. The reference producer sees only `NxValue`s. It cannot tell "a construction a template instantiates" from "data passed through" (design §4). Other things are also unspecified:
  - whether an element can be an inline record. The DOM applier then has children with no node id;
  - whether an inline record may contain nodes, and who owns them;
  - how a diff treats a change inside an inline record. Presumably it re-sends the enclosing field.
- **Recommendation:** Make the choice a rule over the type kind and the site. For example: element and external-component values are always nodes; record and union-case values are always inline in the reference producer; an inline record never contains a node. Let phase 3 promote records to nodes only under a stated rule.
- **Fix:** Node vs inline fixed by type: element, external and authored component values (and records containing them) are nodes; all other records inline and never contain nodes.
- **Verification:** Verified. Node versus inline follows from the type (`spec.md:130-132`). The clash with record-rooted templates is in RF27.

### ✅ Verified - RF7 Several corpus values have no encoding
- **Severity:** High
- **Confidence:** High
- **Evidence:** The round-trip of "every function entrypoint result" (`spec.md:166-167`) needs encodings that do not exist.
  - **Untyped records** (`type_name: None`, host `object` data). Tag `8` and `CREATE` both require a type id. `SET_NAMED` needs a node, and a node needs a type.
  - **Function values.** `{"$type":"Function","module","name"}` appears 24 times in the corpus results (`value.rs:720-728`).
  - **`ActionHandler` records.** Today they carry `action` and a string token such as `h2-1`. The handler tag carries a u32 token and a side, so neither field can be read back equal.
  - **Constant cases.** In `NxValue` a constant case is a plain `String` that is "distinguishable only against the target schema" (`nx-value/src/lib.rs:42-44`). `diff_values` gets no schema, so it cannot pick tag `5` over tag `4`.
  - **Union cases with fields** (`$type: "Color.oklch"`). The type entry has `[case...]` names only. Whether a case with fields is its own type, and how it relates to the union's entry, is not stated.
  - **`NxValue::Int32` and `Float32`** have no tag.
- **Recommendation:**
  - Give `diff_values` and the mirror the schema or a typed value. Add a task for it.
  - Add an untyped or open record form: a type of `none` with `(string, value)` pairs, and a node kind for open records.
  - Add a function tag, or exclude function values and say so.
  - Say how case-with-fields types are entered.
  - Define what a handler reads back as, and how today's `h<gen>-<n>` tokens map to u32.
  - State that `Int32` and `Float32` are widened.
- **Fix:** Added open records (tag 10, `CREATE` with type `none`), function values (tag 12), handler with action type, union-case type kind, widening of int32/float32; reference producer takes the program schema so constant cases are distinguishable; handler tokens compared by first appearance in goldens.
- **Verification:** Verified. Open records (tag `10`, `CREATE` with type `none`), functions (tag `12`), handlers with an action type, the union-case kind and widening are all specified, and the reference producer takes the schema (`spec.md:72-77`, `125-129`, `158`, `266`).

### ✅ Verified - RF8 Dispatch is not encodable: no op code, no JS encoder, no id space for host-made strings or types
- **Severity:** High
- **Confidence:** High
- **Evidence:** `spec.md:137-138` says a dispatch is "a batch with the same header whose op section holds `DISPATCH token value`".
  - `DISPATCH` has no code in the op table.
  - The sequence numbering of the reverse direction is undefined.
  - The action value is an inline record that needs a type id. Types are "sent before first use" by the producer, but an action type is first used by the host. The host therefore has no id for `Saved` unless the producer sent it ahead of time.
  - A host-made string, such as an input's text, needs a string id. "Strings SHALL be referred to only by u32 ids the producer assigns" (`spec.md:23`).
  - The package exports only `decodeBatch`, `HostMirror` and `DomApplier` (`dom-applier/spec.md:181`). There is no dispatch encoder. `tasks.md` has no JS encoder task and no Rust dispatch decoder test beyond "dispatch batches" in the goldens.
- **Recommendation:** Define the dispatch batch fully.
  - Give it a code and its own sequence counter.
  - Give it a batch-local string section whose ids never enter the session table.
  - Require the producer to send a handler's action type in or before the batch that sends the handler.
  - Put the action type id on the schema's handler field (see RF9).
  - Export `encodeDispatch` from the JS package, and add Rust and JS golden tests for it.
- **Fix:** Dispatch batches fully specified: direction 1, own sequence, batch-local strings, `DISPATCH` code 16, action type sent before handlers; JS `encodeDispatch` and dispatch goldens added.
- **Verification:** Verified. Direction `1`, separate sequence numbers, batch-local strings, `DISPATCH` code `16`, the action-type-first rule and `encodeDispatch` with goldens are specified (`spec.md:232-238`, `dom-applier/spec.md:3-15`, tasks 1.6 and 3.1). The section layout of a dispatch batch and resets are RF30.

### ✅ Verified - RF9 The handler model does not match NX: elements have no `on<Emit>` handlers, and `onClick` to `click` is not a defined mapping
- **Severity:** High
- **Confidence:** Medium
- **Evidence:**
  - In NX a handler is bound only by `on<ActionName>` on a component that emits `ActionName` (`openspec/specs/component-syntax/spec.md:142-166`; `eval_handler` resolves `handler.component` and `handler.emit`).
  - On anything else, `onClick` is an ordinary prop (`component-syntax/spec.md:169-170`).
  - Phase 1 sets bit 30 only for `component` nodes. An element shape has no emits.

  So the scenarios "a `button` node's `onClick` field holds `handler 12 0`" (`dom-applier/spec.md:202-204`, `spec.md:140-142`) describe a value NX does not produce for a lowercase element, unless a handler can be forwarded as a property value. I did not confirm whether it can.

  Real handler fields are named for actions: `onTapped`, `onValueChanged`, `onSearchSubmitted`. The rule "`on<Event>` SHALL become an event listener" does not say how the DOM event name is derived (`valuechanged`?). It also does not say what action record the applier builds from a DOM `Event`. The applier "holds no NX logic", and the handler tag drops the `action` name that today's `ActionHandler` record carries.
- **Recommendation:** Decide and state how DOM events reach NX. Two candidates:
  - intrinsic elements get a declared emit catalog, such as `Click` or `Input { value }`, with a specified mapping from name to DOM event and from event to action fields;
  - only external components emit, and the DOM host's factory dispatches.

  Then put the action type id on handler-kind schema fields, and rewrite the scenarios with valid NX, for example `<Button onTapped=<Add /> />`.
- **Fix:** Design Decision 9 and dom-applier spec: NX intrinsic elements have no handlers; DOM events reach NX through external components rendered by host factories; scenarios rewritten with `external component <Button … emits { Tapped } />`; intrinsic event catalog left as an open question for Bret.
- **Verification:** Verified. Intrinsic elements have no handlers, and DOM events go through external-component factories (`dom-applier/spec.md:52-64`, design §9). The scenario's NX is valid against `specs/ir-conformance/handlers/main.nx`.

### ✅ Verified - RF10 Handler tokens have no lifetime, reuse or stability rules, so a late dispatch can run the wrong handler
- **Severity:** High
- **Confidence:** High
- **Evidence:** Nothing says when a token dies, whether a token is reused, or whether an unchanged handler keeps its token across re-renders. Today's tokens are scoped to an instance and a generation (`h{generation}-{n}`, `value.rs:586-588`), so a stale one can be recognized. With u32 tokens and an asynchronous transport, which is the server-component case, a `DISPATCH 12` in flight can arrive after the producer has replaced the handler. If tokens are reused, it runs another handler. Determinism (`spec.md:155-156`) also needs a token assignment rule.
- **Recommendation:** Specify these:
  - tokens are unique per session and never reused, or `DISPATCH` carries the last sequence number the host applied and the producer rejects stale tokens;
  - an equal handler keeps its token, so a re-render emits no `SET`;
  - the deterministic assignment order;
  - what the producer answers to an unknown token.
- **Fix:** Tokens unique per session and never reused, equal handler keeps its token, deterministic assignment, stale dispatch ignored and reported (scenario added).
- **Verification:** Verified. Tokens are unique and never reused, an equal handler keeps its token, and a stale dispatch is ignored and reported (`spec.md:56-57`, `236-242`). A dispatch that crosses a reset is RF30.

### ✅ Verified - RF11 Ownership and `FREE` are under-defined
- **Severity:** High
- **Confidence:** High
- **Evidence:** "A node SHALL be owned by the field it was last placed in" (`spec.md:88-89`) leaves these open:
  - whether a node may be placed in two fields at once;
  - whether `FREE` of a node that is still placed is an error, or detaches it;
  - whether `LIST_REMOVE`, or a `SET` that replaces a list or a node, leaves the old nodes live and unowned. The scenario at `spec.md:99-102` implies it does. If so, what bounds the leaks, and whether a host should refuse a batch that ends with unowned nodes;
  - whether `ROOT` owns its value and what replacing it does;
  - whether nodes inside lists and inline records in a field are owned transitively;
  - whether `FREE` of one node of an `INSTANCE` is allowed;
  - whether a freed id can be reused later in the same batch.
- **Recommendation:** State these invariants:
  - a node has at most one placement;
  - `FREE` requires a detached node, or defines the detach;
  - `FREE` cascades through fields, lists and inline records;
  - a batch SHALL NOT end with a live node that is neither placed nor the root. Otherwise define a pending set;
  - a freed id is reusable from the next op, or from the next batch. Pick one.
- **Fix:** Single placement, detach on replace, `FREE` only on detached nodes and cascading, end-of-batch rule (live nodes placed or root), re-placement within a batch allowed.
- **Verification:** Verified. Single placement, detach on replace, `FREE` only on a detached node with a cascade, and the end-of-batch rule are stated (`spec.md:160-164`, `176-179`).

### ✅ Verified - RF12 Id assignment rules are incomplete for `INSTANCE` runs and contradictory for strings
- **Severity:** High
- **Confidence:** High
- **Evidence:**
  - Node ids are "the lowest free ids in order" (`spec.md:25-26`), but `INSTANCE` needs `n` consecutive ids. The rule for runs is not given: the first fit of a free run of `n`, or always the high-water mark.
  - It is not stated whether node `0` is valid or reserved. The spike used `0` for the container.
  - String ids "SHALL be consecutive from the section's first id" (`spec.md:122-123`), and the producer "SHALL reuse freed ids". One `(first id, count)` section cannot fill non-contiguous freed ids. No assignment rule for strings exists at all, yet "string ids" must be byte-deterministic (`spec.md:156`).
  - The order of effects inside a batch is undefined: new strings, freed ranges, ops. Whether a batch may free id `5` and define a new id `5` is not stated.
  - "Ids stay below `2^31`" (design §7) is unexplained and is not in the spec.
- **Recommendation:**
  - Define run allocation exactly. The lowest first-fit run of `n` free ids is deterministic, but it needs a specified algorithm.
  - Allow several string runs per batch, or drop string id reuse in favour of append-only ids with range frees plus a compaction or reset.
  - State that frees take effect after the batch's ops, and that hosts resolve string ids when they apply an op and never hold them.
- **Fix:** Lowest-starting run rule for `INSTANCE`, node 0 valid, freed node ids reusable from the next batch, string/type/template/token ids append-only, effect order (strings, types, templates before ops; frees after).
- **Verification:** Verified. Runs take the lowest-starting free run, node `0` is valid, freed node ids return in the next batch, the other ids are append-only, and the effect order is stated (`spec.md:40`, `53-57`). The meaning of "first use" is RF24.

### ✅ Verified - RF13 There is no op to replace a list item, or to insert or remove a run
- **Severity:** Medium
- **Confidence:** High
- **Evidence:**
  - `<a class="lbl">{row.label}</a>` is an items hole in a content list (phase 1). Updating a label is therefore `LIST_REMOVE` plus `LIST_INSERT`. In the DOM that destroys and recreates a text node, where the spike used one `SET_TEXT`.
  - Clearing 1,000 rows is 1,000 `LIST_REMOVE` ops and 1,000 `FREE` ops, where the spike used `CLEAR`.
  - Appending 1,000 rows is 1,000 `INSTANCE` ops and 1,000 `LIST_INSERT` ops.
  - `LIST_INSERT` with a list value is ambiguous: one item that is a list, or a splice.
  - The semantics of `LIST_MOVE`'s `to` are not stated: an index before the removal or after it. The "two moves" swap scenario depends on the answer.
  - Task 3.4 benchmarks create, select, swap and update against the spike with this op set.
- **Recommendation:** Add `LIST_SET node field position value`. Give the list ops a run form, such as `LIST_SPLICE node field position removeCount values...` or count operands. Define `LIST_MOVE` as "remove at `from`, then insert at `to` in the resulting list". Say that `LIST_INSERT` inserts exactly one item.
- **Fix:** Replaced insert/remove with `LIST_SPLICE` (runs), added `LIST_SET`, defined `LIST_MOVE` as remove-then-insert.
- **Verification:** Verified. `LIST_SPLICE` and `LIST_SET` were added, and `LIST_MOVE` is remove-then-insert (`spec.md:153-160`).

### ✅ Verified - RF14 Whole-batch validation before any op is not practical for the DOM applier as specified
- **Severity:** Medium
- **Confidence:** Medium
- **Evidence:** `spec.md:8-10` and `spec.md:17-20` require any host to refuse a batch whose third op names an unknown node without having applied the first two. Node liveness depends on earlier ops in the same batch, so validation is a full dry run of the node and string tables. For `DomApplier` that means two passes over every batch, or a rollback of DOM mutations. The performance target is "within about 10% of plain JS". `dom-applier/spec.md:182` says only that `decodeBatch` validates "completely", without saying whether that includes node liveness.
- **Recommendation:** Split validation into two levels. Structural validation covers the header, sections, op codes, operand shapes and id bounds, and is always done. Semantic validation covers node, type and field liveness, and is required of `HostMirror`. For `DomApplier`, make it optional, behind a strict mode that runs a mirror ahead of the DOM. State what a host does after a semantic failure it finds midway: the session is dead and is rebuilt.
- **Fix:** Two validation levels: structural for every host, semantic for the mirror; a host finding a semantic error while applying requests a reset.
- **Verification:** Verified. Validation has a structural level for every host and a semantic level for the mirror (`spec.md:244-253`, `dom-applier/spec.md:5-6`).

### ✅ Verified - RF15 A session cannot be restarted or extended: no session id or reset, a type is sent only once, and id spaces are per producer
- **Severity:** Medium
- **Confidence:** Medium
- **Evidence:**
  - Recovery is "a fresh session (`ROOT` of a full build)" (design, Risks). A host that expects sequence `n` must refuse sequence `0`, and nothing marks a reset.
  - A type is sent "only once per session" (`spec.md:40`). An element type's fields are "the property names the program uses ... across all its modules". A module linked later, or a remote peer's program, that uses a new property on `td` cannot extend the type.
  - For server components, two producers feed one host. Node, type, template, string and token ids from the two collide. Only the handler has a side bit. The proposal's claim that routing can be added "without changing the format" holds only if a relay rewrites every id. That is possible, because values tag themselves, but the relay then needs the template table to parse `INSTANCE`.
  - The header has no flags or reserved cell for a later version.
- **Recommendation:**
  - Add a session id or a reset flag to the header.
  - Allow an append-only type extension, by an op or a re-sent entry with more fields.
  - Either reserve an id-space or stream-id field now, or state that a relay remaps ids, and add the hole count from RF2 to make that cheap.
  - Reserve a flags cell.
- **Fix:** Reset flag and reserved flags in the header, type extension by re-sending with appended fields, design states relays remap ids (helped by `INSTANCE` hole count); routing design left to server components.
- **Verification:** Verified. The header has a reset flag and reserved flags, a type can be extended by appending fields, and the design states that relays remap ids (`spec.md:9`, `15-16`, `93-95`).

### ✅ Verified - RF16 The merged element schema is underdetermined, and it differs between the two producers
- **Severity:** Medium
- **Confidence:** Medium
- **Evidence:**
  - "First-use order" across modules (`spec.md:42-43`) depends on a module order that is not named: link order, or the order instances are created.
  - Phase 1 puts `content` in the element shape "when an element of that tag has content". The stream spec does not say where `content` lands in the merged list, or how a host knows which field it is.
  - The reference producer works from values, whose properties are a `BTreeMap` in alphabetical order. Task 1.2 builds the schema from linked IR. `diff_values(old, new)` takes no schema.
  - A type entry carries only a bare name. Two modules may each declare a record of the same name.
- **Recommendation:** Define the merge order as modules in link order, then each module's shape order. Mark the content field (see RF5). Pass the schema to the reference producer. Define type names as qualified, or state the uniqueness rule.
- **Fix:** Element field merge order: modules in link order, then each module's shape order; content flag; schema passed to the reference producer; types carry module identity.
- **Verification:** Verified. Merge order is modules in link order and then each shape's order, `content` is flagged, types carry a module, and the reference producer takes the schema (`spec.md:89-93`). The kind and occurrence of element fields are in RF24.

### ✅ Verified - RF17 Element namespaces cannot be decided when a node is created, so SVG and MathML break
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** Nodes are created detached and bottom-up (`CREATE`, then placed by a later op), and the tag comes from the type alone (`dom-applier/spec.md:190`). `document.createElement("path")` gives an `HTMLUnknownElement`. `a`, `title`, `style` and `script` exist in both HTML and SVG. A `template` element built for a template whose root is `<circle>` parses in the HTML namespace.
- **Recommendation:** Make the namespace part of the element type, as a schema field or a rule from the producer's static context, so that `svg:a` and `html:a` are different types. Otherwise specify that the applier creates elements only when they are placed. This choice affects the schema, so decide it in this change.
- **Fix:** Namespace is part of the element type (one per namespace and tag), decided by the producer from the element's place in the output; templates per namespace context.
- **Verification:** Verified. The namespace is part of the element type, and templates are per namespace context (`spec.md:79-80`, `91`, `106-108`, `210`).

### ✅ Verified - RF18 The DOM setter rules are too thin to implement consistently
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `dom-applier/spec.md:190-195`.
  - **Booleans.** `disabled={false}` set as the attribute `"false"` still disables. A bool needs "present or removed".
  - **"Removed when its value is empty".** This is undefined for property fields and listeners. `class=""` in the row scenario must stay an empty attribute, not be removed.
  - **Non-string values** as attributes are unspecified: int, float, case, list, record.
  - **`value`, `checked` and `selected` as properties for every tag.** That is wrong for `<li value>` and for a `<select>` whose `value` is set before its options exist. `CREATE` sets fields before children.
  - **A handler field** that is set again must replace the listener, and set to empty must remove it.
  - **Node-valued fields** other than content are unspecified, as is `ROOT` for the applier: the mount point, and a root that is a list or a string.
  - **Position mapping.** A list position maps to a DOM child index only if every item is exactly one DOM node. Bools, empty items, nested lists and inline non-element records break that.
  - **Attribute names** that are not NX identifiers, such as `aria-label` and `data-*`, have no mapping.
  - The design says a string-valued `style` is an attribute and strings are text nodes. The spec says "strings and numbers" and does not mention `style`.
- **Recommendation:** Add a setter table by `(tag, field name, value kind)`:
  - a bool is presence;
  - an int or float is `String`;
  - a case is its name;
  - other kinds are refused or ignored. Say which.

  Define the removal value (see RF5), handler replacement and removal, `ROOT` mounting, and one DOM node per list item, with a comment placeholder for items that cannot be rendered. Order property sets after children for `select`.
- **Fix:** Setter table in the dom-applier spec (bool presence, numbers and cases as text, absent/empty remove, form-element properties, deferred select value), root mounting, one DOM node per content item with comment placeholders, verbatim attribute names.
- **Verification:** Verified. The setter table, root mounting, one DOM node per content item and verbatim attribute names are specified (`dom-applier/spec.md:17-50`). Small gaps are RF31.

### ✅ Verified - RF19 One `TextDecoder` call per batch has a BOM hazard, and it constrains invalid input
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** The default `new TextDecoder()` strips a leading U+FEFF. The spike does this (`web/bench.js:18,38`). If the first new string of a batch starts with U+FEFF, the decoded text is one code unit short and every UTF-16 end offset is shifted. Without `fatal`, invalid UTF-8 becomes U+FFFD and also changes lengths. A batch that arrives in an unaligned `ArrayBuffer` view cannot be read through a `Uint32Array` without a copy.
- **Recommendation:** Require `new TextDecoder("utf-8", { ignoreBOM: true, fatal: true })`. Require the decoder to check that the last end offset equals the decoded length. Add a golden whose first string starts with U+FEFF and one with astral characters. Say how unaligned input is handled.
- **Fix:** `TextDecoder("utf-8", { ignoreBOM: true, fatal: true })`, last-offset check, copy for unaligned input; goldens for U+FEFF and astral strings.
- **Verification:** Verified. `ignoreBOM` and `fatal` are required, with the last-offset check, the copy for unaligned input and goldens for U+FEFF and astral strings (`spec.md:221-230`, task 2.1).

### ✅ Verified - RF20 Number fidelity in JavaScript and in the goldens' recorded values is not defined
- **Severity:** Medium
- **Confidence:** High
- **Evidence:**
  - Int and float are different tags, but both read as a JS `number`. A JS mirror cannot tell `Int(2)` from `Float(2.0)`. The Rust mirror's `NxValue` can, and `NxValue` equality does.
  - The format of the "recorded values" is not specified (`spec.md:169`). JSON cannot hold `9007199254740993` exactly, and it cannot hold NaN or the infinities.
  - A field that is sometimes a `number` and sometimes a `BigInt` is awkward for hosts.
  - NaN bit patterns and `-0.0` are not canonicalized, which matters for byte parity in phase 4.
  - A `.NET` `float` property gets an f64.
- **Recommendation:**
  - Define the recorded-value format and the comparison, for example a canonical text form that both mirrors print, with the int or float kind kept.
  - Require the JS mirror to keep the kind.
  - Canonicalize NaN to one bit pattern, and say whether `-0.0` is preserved.
  - Add goldens for i64 minimum and maximum, the safe-range edges, NaN, `-0.0` and a widened `float32`.
- **Fix:** Tagged read-back keeping int/float, tagged JSON goldens (ints as decimal strings, floats as hex bits), canonical NaN, `-0.0` preserved, edge-case goldens.
- **Verification:** Verified. Read-back and goldens use a tagged form with ints as decimal strings and floats as hex bits, NaN is canonical and `-0.0` is preserved (`spec.md:119`, `129`, `269`, `282-284`).

### ✅ Verified - RF21 `INSTANCE` gives every template node an id, though only hole-bearing nodes are ever addressed
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** `RowView` has 8 nodes (`tr`, four `td`, two `a`, one `span`) and 3 holes. Each row uses 8 ids, and the applier has to resolve 8 cloned elements per row. The spike gave ids to the clone root and the hole nodes only (`ops.rs`, `CLONE`). At 10,000 rows that is 80,000 host table slots and the walks to fill them.
- **Recommendation:** Let a template mark which nodes are addressable: the root, the nodes with holes and the nodes with list fields. `INSTANCE` then uses ids for only those. Otherwise, measure in task 3.4 and record the decision.
- **Fix:** Addressable tnodes only get ids (root, hole holders, list-field nodes); scenario updated to 3 ids per row.
- **Verification:** Reopened. The rule and its scenario disagree. `spec.md:187` makes a tnode addressable when it "has a list field". Every `td` and `a` in `RowView` has one, because the `td` and `a` element types have a `content` field. By the rule, a row takes 7 ids: every node except the `span`. The scenario at `spec.md:198-199` and design §6 say 3. Two producers would number nodes differently. The "nodes with list fields" wording came from my own recommendation and was wrong: a list with no hole never changes after `INSTANCE`. Make a tnode addressable only when it is the root or holds a hole.
- **Fix (round 2):** Addressable is now exactly the root or a tnode holding a hole (`spec.md` Templates requirement); design §6 says the same, so a `RowView` row takes 3 ids.
- **Verification (round 2):** Verified. A tnode is addressable "exactly when it is the root or holds a hole" (Templates requirement), and design §6 agrees, so a `RowView` row takes 3 ids as the scenario says.

### ✅ Verified - RF22 The artifacts disagree on what the goldens contain and on several format details
- **Severity:** Medium
- **Confidence:** High
- **Evidence:**
  - **Goldens.** The proposal and design §10 say hand-written value pairs "whose diffs cover every op, including moves". `spec.md:167-168` adds "template instantiation". The reference producer is positional and uses no templates, so it never emits `LIST_MOVE` or `INSTANCE`. `tasks.md` 2.1 says "`INSTANCE` with a hand-built template ... and dispatch batches", which means hand-built streams.
  - **Op section.** "the rest" in the design against "a count of `0`" in the spec.
  - **Hole position.** `position?` in the design against `position` being `none` in the spec.
  - **Spec gaps.** The string section layout, the padding and the `2^31` bound are only in the design.
  - **Value kinds.** The design's list has no handler, case or record kind.
  - **Crate dependencies** against design §9 (see RF4).
  - **Field numbering.** The proposal says "Field indices follow `ir-templates`". Element indices are in fact re-mapped per session, and handler fields move from bit 30 to "after the props".
  - **Keys.** `spec.md:99` relies on "a producer that matches items by key". NX has no keyed `for` yet, and the reference producer is positional.
  - **Scenario wording.** `spec.md:96-97` says the ops "SHALL be" two `SET`s without an order, though bytes must be deterministic.
- **Recommendation:** Make the spec the single normative source for the layout. Split the goldens into three kinds: producer-generated (builds and positional diffs), hand-built streams (`INSTANCE`, `LIST_MOVE`, named fields, string frees) and dispatch batches. State the order of ops in the selection scenario.
- **Fix:** Goldens split into producer, hand-built and dispatch kinds; op section is a list; hole position consistent; spec is the normative source; keyed-swap scenario removed in favour of a hand-built `LIST_MOVE` golden; selection scenario states op order.
- **Verification:** Verified. The goldens are split into three kinds, the op section is a list, the spec is the normative source and the keyed-swap scenario is gone. The rewritten selection scenario has its own problem, in RF29.

### ✅ Verified - RF23 `SET_NAMED` overlaps with elements and has no removal or ordering rule
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** "`SET_NAMED` SHALL be used only for `object`-typed values and records whose fields are not declared" (`spec.md:90`). Elements are records whose fields are not declared, yet they get indexed fields. The rule needs to exclude them. A named field cannot be removed, and the order of named fields on read-back is not stated. `NxValue` uses a `BTreeMap`. It is also unclear whether a node can have both indexed and named fields.
- **Recommendation:** Tie `SET_NAMED` to an explicit open-record node kind (see RF7). Add removal through the absent value from RF5. State that the read-back order is by name.
- **Fix:** `SET_NAMED` only on open-record nodes (`CREATE` with type `none`); removal via `absent`; open-record read-back by name order.
- **Verification:** Verified. `SET_NAMED` is limited to open-record nodes, `absent` removes a field, and open records are in name order (`spec.md:125`, `158`).

## New Findings Discovered During 2026-12-02 05:54 Verification

### ✅ Verified - RF24 "Order of first use" and the contents of a type entry are not pinned, so type and string ids can differ between encoders
- **Severity:** High
- **Confidence:** High
- **Evidence:** Type, template and string ids are "assigned from `0` in order of first use" (`spec.md:55-56`). The traversal that defines "first" is not stated.
  - **Types that name types.** A kind `2` entry names its union's type id, and a handler field names its action's type id (`spec.md:74`, `87`). Nothing says whether the union or the action type gets its id before or after the type that names it. For `<Button onTapped=… />`, `Button` could be `0` and `Tapped` `1`, or the reverse.
  - **Strings.** The string section comes first, but the order in which strings are interned is not given. It could be the order of first reference in the batch's cells, or the order the producer walks its value.
  - **Entry notation.** `[type id, kind, …]` and `[name str, value kind, …]` are in brackets, and the tnode and hole are not (`spec.md:69`, `81`, `183-185`). "A list SHALL be written as a count followed by its elements" then leaves it open whether a bracketed fixed tuple has a count cell.
  - **Entry contents.** These are not stated:
    - the name of a union-case type (`oklch` or `Color.oklch`);
    - the text of a module's "identity";
    - whether an authored component's fields include its emits. Only the external component's do (`spec.md:89-90`), yet descriptors of authored components carry handlers;
    - the value kind and occurrence of an element's fields, which have no declaration;
    - whether a union's entry lists every case or only constant ones.
- **Recommendation:**
  - Define first use as the order of first reference when the batch's sections are read in order, cell by cell, and require a type that an entry names to be sent before that entry.
  - State that a bracketed tuple is a fixed run of cells with no count, and that an optional member is always one cell, `none` when absent.
  - Fix the entry contents: the case type's name, the module identity string, emits on authored components, and element fields as kind `0` with a stated occurrence.
- **Fix (round 2):** Tuples vs lists are defined (`[x...]` is a count-prefixed list, comma runs are fixed tuples). The type entry is `type id, kind, flags, module?, name, ns, union?, case?`, fields list, case list; flags bit 0 marks update records. Module is the IR module-table identity, a union case is named `Union.case`, authored-component fields are props then emits (plus `$env`), element fields are kind any / occurrence one except `content` (`*`). First-use order is the encoder's walk of ops in order, values depth-first left to right (including INSTANCE hole values); a type's referenced types get ids first; a type's strings are met in entry order, a template's statics in entry order.
- **Verification (round 2):** Verified. Lists and fixed tuples are told apart, the type entry and field cells are listed, and the entry contents are fixed: `Union.case` names, the IR module-table identity, emits on authored components, and element fields as kind any with occurrence one (`content` is `*`). First use is the encoder's walk of the ops in order, with named types first and a type's strings in entry order. One small point is left to the implementer: the spec does not say that a union's case list holds every case in declaration order, though the case index implies it.

### ✅ Verified - RF25 Several values have two valid encodings, and two orders are not defined
- **Severity:** Medium
- **Confidence:** High
- **Evidence:**
  - The empty sequence can be tag `1` or a list of count `0` (`8 0`). The spec says `empty` reads back as the empty sequence (`spec.md:269-270`) and does not forbid `8 0`.
  - A field left out of a `CREATE` or an inline record can be omitted or written as a pair with `absent`. Tag `0` is allowed "only as a field's value" (`spec.md:115`), which covers both.
  - A tnode's statics `[(field, position?, value)...]` have no required order (`spec.md:183`). Phase 1 sorts them by `(field, position)`.
  - An open record's pairs are "in ascending name order" (`spec.md:125`). Rust's `BTreeMap<String, _>` orders by code point. A JavaScript sort orders by UTF-16 code unit. The two differ for names with astral characters, and `encodeDispatch` must match the Rust encoder byte for byte.
  - The order of the pairs of a `CREATE` with type `none` is not stated (`spec.md:158-159`).
- **Recommendation:** State these rules:
  - a list of no items is always tag `1`;
  - `absent` appears only in `SET`, `SET_NAMED` and `INSTANCE` hole values, and never in `CREATE`, a record, a list or a template static;
  - statics are sorted by `(field, position)`;
  - names are ordered by code point, for open records and for `CREATE` with type `none`.
- **Fix (round 2):** Empty sequence is always tag 1 and a list has at least one item; absent fields are omitted from CREATE and record values, and `absent` appears only in SET, SET_NAMED, LIST_SET and value holes; statics are sorted by (field, position) with `none` first; open-record names are ordered by UTF-8 bytes.
- **Verification (round 2):** Verified. The empty sequence is always tag `1` and a list holds at least one item, absent fields are left out of `CREATE` and record values, statics are sorted by field and then position with `none` first, and open-record names are ordered by UTF-8 bytes. Allowing `absent` in `LIST_SET` is a new slip, in RF32.

### ✅ Verified - RF26 A child tnode in a single-valued field has position `none`, which the spec forbids
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `spec.md:184-185` says `parent`, `field` and `position` "SHALL be `none` only for the root". In `add-template-ir`, a single-valued field's entry has position `none` (design §7 on `origin/claude/add-template-ir`). A child such as `header=<div />`, or the body of a single-valued content field, therefore has a parent and a field but no position. A decoder that follows the spec would refuse a correct template.
- **Recommendation:** Say that `parent` and `field` are `none` only for the root, and that `position` is `none` for the root and for a child in a single-valued field.
- **Fix (round 2):** `position` is `none` for the root and for a child in a single-valued field; `parent` and `field` are `none` only for the root.
- **Verification (round 2):** Verified. `position` is `none` for the root and for a child in a single-valued field, and `parent` and `field` are `none` only for the root.

### ✅ Verified - RF27 The derivation of stream templates leaves out four cases
- **Severity:** Medium
- **Confidence:** Medium
- **Evidence:** `spec.md:201-215`.
  - **An authored component at the root of an IR template.** This is common, for example a `for` body of `<Row … />`. It has no parent to hold a hole. The rule should say that no stream template exists for it and the render is placed directly.
  - **Subtrees in an authored component's props.** Only "its content subtrees" become separate templates. A construction in a prop, such as `header=<div />`, is not mentioned.
  - **Templates of plain records.** IR templates cover every construction, including data records and union cases with fields. `spec.md:131` says "Every other record SHALL be inline", and an inline record is never a node. A record tnode therefore cannot get an id from `INSTANCE`. The rule does not say whether a record-rooted IR template gives a stream template, or how a record tnode with a hole inside an element template is addressed.
  - **Several sources for one field.** A spread hole becomes a value hole per field. In phase 1 a field can also have a plain property, a second spread or a conditional default hole (`add-template-ir` design §6). The stream template would then hold two holes, or a static and a hole, for one `(tnode, field)`. The hole sort has ties, and the host cannot know which wins.
- **Recommendation:** Add these rules:
  - an IR template whose root is an authored component, or a record that is not a node, has no stream template;
  - constructions in an authored component's props are treated like its content subtrees;
  - a record tnode inside a stream template is folded into its parent's static or hole value;
  - each `(tnode, field)` has at most one static or value hole, and the producer resolves precedence between spreads, plain properties and defaults.
- **Fix (round 2):** Derivation now covers: a field with several sources gets one value hole computed in evaluation order; constructions in authored-component props are not stream structure; an authored component at an IR template root has no stream template and its body templates are instantiated in its place; all-inline-record templates have no stream template and are sent inline. Design §6 updated.
- **Verification (round 2):** Reopened, for one of the four cases. Three are fixed: a field with several sources gets one value hole, constructions in an authored component's props are not stream structure, and an IR template rooted at an authored component has no stream template. The record case is only half covered. The new rule handles "an IR template whose tnodes are all inline records". It says nothing about an inline-record tnode inside a template that also has elements or external components, such as `<Chart options=<Options color={c} /> />`. `Options` is an inline record ("Every other record SHALL be inline"), so it cannot be a tnode with an id, yet it holds a hole. State that such a tnode is folded into its parent: the parent's field becomes a static record value when the subtree has no hole, and one value hole carrying the whole record when it has one.
- **Fix (round 3):** An inline-record tnode inside an element or component template is not a stream tnode: with no holes at any depth it becomes a static value of its parent's field, otherwise one value hole whose value is the whole record (`<Chart options=<Options color={c} /> />` gives one value hole for `options`).
- **Verification (round 3):** Verified. An inline-record tnode inside an element or component template is not a stream tnode. With no holes at any depth it becomes a static value of its parent's field, and otherwise one value hole whose value is the whole record. Together with the round-2 rules, all four cases are covered.

### ✅ Verified - RF28 Two shapes in the corpus results still do not round-trip: `$env` on descriptors and `null` on update records
- **Severity:** Medium
- **Confidence:** Medium
- **Evidence:**
  - A component descriptor inside an `envProvide` carries a `$env` field. `specs/ir-conformance/environment-formulas/expected/results.json:3-4` has it on the function result `main.nx::card`. `add-template-ir` says `$env` is "not a field" (design §10). A node of an authored-component type has only declared fields, and `SET_NAMED` is limited to open-record nodes, so `$env` has no place in the stream. `spec.md:286-288` requires the result to round-trip.
  - A `.Update` record writes a present empty field as `NxValue::Null` (`crates/nx-ir-runtime/src/value.rs:766-770`). The stream sends `empty`, which reads back as the empty sequence (`spec.md:269-270`), and that is not equal to `Null`.
- **Recommendation:** Give `$env` an encoding, for example a reserved trailing field on authored-component types, or exclude it from the comparison and say so. State that the tagged read-back form has one spelling for the empty value and that `Null` in a recorded result is normalized to it.
- **Fix (round 2):** Authored-component types get a trailing `$env` field (record, `?`, open record) when the program uses environment values. Update-record types carry flags bit 0, and `empty` on them reads back as present-empty (Null).
- **Verification (round 2):** Reopened, for `$env`. The update-record flag fixes the `Null` case. The `$env` field is specified as "kind record and occurrence `?`, holding its stamped overrides as an open record". The real value is a sequence of records: `specs/ir-conformance/environment-formulas/expected/results.json:4-15` has `"$env": [ { "formula": …, "path": [], "value": … } ]`, and the runtime builds it with `Value::seq(carried)` (`crates/nx-ir-runtime/src/environment.rs:1739`). With occurrence `?`, the read-back rule binds one item as itself, so a one-entry `$env` reads back as a record and not as a one-item list, and the round-trip of `main.nx::card` fails. Give the field occurrence `*` (or `+`), with each item an open record.
- **Fix (round 3):** `$env` is now kind record, occurrence `*`: stamped override entries as open records in stamp order, so a one-entry `$env` reads back as a one-item list.
- **Verification (round 3):** Verified. `$env` now has occurrence `*` and holds its entries as open records in stamp order, so a one-entry `$env` reads back as a one-item list. That matches `Value::seq(carried)` and the `environment-formulas` result.

### ✅ Verified - RF29 The reference producer's op order cannot be "pre-order" as written, and the selection scenario uses a different order
- **Severity:** Medium
- **Confidence:** Medium
- **Evidence:**
  - `spec.md:257-258` requires ops "in pre-order of the output value". A `CREATE` carries its fields, and a field that names a child node needs that node to be live (`spec.md:246-248`). Children must therefore be created before their parent, which is post-order. Nothing says whether node ids are assigned in pre-order or in the order of the `CREATE` ops.
  - `spec.md:169-170` says the two `SET`s are "ordered by node id", and it puts `m` first without saying that `m < n`. Node id order and pre-order of the output differ once ids are reused.
  - Where a `FREE` goes relative to the op that detached the node is not stated.
- **Recommendation:** State the order exactly. For example: node ids are assigned in pre-order, `CREATE` ops are written children first, changes to existing nodes follow in pre-order with fields ascending, and each `FREE` directly follows the op that detached its node. Reword the scenario to use that rule.
- **Fix (round 2):** The reference producer creates children before parents, then writes SET/SET_NAMED/LIST_SPLICE/LIST_SET in document order of the new value, then FREEs in ascending id. The selection scenario now says document order. Design §11 updated.
- **Verification (round 2):** Verified. New nodes are created children first, then `SET`, `SET_NAMED`, `LIST_SPLICE` and `LIST_SET` follow in document order of the new value, then the `FREE`s in ascending id order. The selection scenario now says document order. The place of `ROOT` in that order is not stated; it has to follow the root's `CREATE`, and the goldens will pin it.

### ✅ Verified - RF30 The dispatch batch has no stated section layout, and a dispatch that crosses a reset can hit the wrong handler
- **Severity:** Medium
- **Confidence:** High
- **Evidence:**
  - `spec.md:233-235` gives a dispatch batch "a string section … and an op section". It does not say whether the type, template and free sections are present as empty lists, or what the string section's first id is. Batch-local ids presumably start at `0`. `encodeDispatch` must be byte-identical to the Rust encoder (`dom-applier/spec.md:7`).
  - It is not stated that every string id in a dispatch value is local, or that a dispatch value cannot hold a node or a handler.
  - Tokens are unique "within a session" (`spec.md:56-57`), and a reset starts a new session at token `0`. A dispatch sent before the reset and received after it names a token that the new session may have given to another handler. That is the stale-dispatch problem of RF10, moved to the reset. The dispatch direction's sequence numbers after a reset are also undefined.
- **Recommendation:**
  - Give the dispatch batch an exact layout: header, strings with first id `0`, then ops.
  - State that all its string ids are local and that its values hold no nodes or handlers.
  - Add a session epoch that the producer raises on each reset and that a dispatch echoes, for example in the reserved flags or as a `DISPATCH` operand. The producer ignores a dispatch from an earlier epoch. Also say that a reset restarts the dispatch sequence.
- **Fix (round 2):** The header gains a 7th cell, `epoch` (resets so far); a reset increments it. A dispatch batch is the header, a producer-layout string section with first id 0 and batch-local ids, then a DISPATCH op list; it carries the host's epoch, and a dispatch with an older epoch is ignored and reported stale. Design §1 updated.
- **Verification (round 2):** Reopened, for the string section of a dispatch with no strings. The epoch fixes the reset problem. The dispatch layout is now header, strings, then a `DISPATCH` list. The string section is "in the producer layout whose first id is `0`", and the producer layout says "When the count is `0`, the first id SHALL be `none`". A dispatch with no strings, which is the common case (`Tapped { }`), can therefore start with `0, 0` or with `none, 0`. `encodeDispatch` has to match the Rust encoder byte for byte. Pick one. Two smaller points are still unstated: whether the dispatch direction's sequence restarts at `0` after a reset, and that a dispatch value holds no nodes or handlers.
- **Fix (round 3):** Dispatch strings: ids local, starting at 0; with no strings the section is first id `none` and count 0, exactly as in a producer batch. Dispatch values hold no nodes, handlers or functions. Dispatch sequence numbers restart at 0 after the host applies a reset.
- **Verification (round 3):** Verified. With no strings, the dispatch string section is first id `none` and count `0`, as in a producer batch, and local ids otherwise start at `0`. A dispatch value holds no nodes, handlers or functions, and dispatch sequence numbers restart at `0` after the host applies a reset.

### ✅ Verified - RF31 Small gaps remain in the DOM applier
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:**
  - "Its decimal text" for an int or float is not defined (`dom-applier/spec.md:23`, `44`). JavaScript prints the float `1.0` as `1` and large values in exponent form, and an int beyond 2^53 needs `BigInt` to print exactly. A .NET host would print differently unless the text form is fixed.
  - A template can hold an external-component tnode. `dom-applier/spec.md:71-73` says only that the static structure is built once and cloned. A factory's output cannot be cloned in general.
  - Mounting is defined for "the root" (`dom-applier/spec.md:18`). A root that is a list, a string or `empty` is not covered.
- **Recommendation:** Name the number-to-text rule, ideally the one NX's own text conversion uses, and require `BigInt` for ints outside the safe range. State that an external tnode is a placeholder in the cloned structure and that its factory runs per instance. Define mounting for a root that is not a single element.
- **Fix (round 2):** Number text is specified (BigInt toString for ints, Number toString for floats) for attributes and text nodes; root mounting covers a root list (container children), root string/number (text node) and anything else (placeholder); external-component tnodes in templates are comment placeholders replaced by factory output at instantiation.
- **Verification (round 2):** Verified. Number text is `BigInt.prototype.toString` for ints and `Number.prototype.toString` for floats, in attributes and text nodes. Mounting covers a root list, string, number and anything else. An external-component tnode is a comment placeholder that the factory's output replaces at instantiation.

## New Findings Discovered During 2026-12-02 05:59 Verification

### ✅ Verified - RF32 The proposal still says six header cells, and `absent` is allowed in `LIST_SET` with no meaning
- **Severity:** Low
- **Confidence:** High
- **Evidence:**
  - `proposal.md:18` says "a six-cell header with a reset flag and a direction". The spec and design §1 now have seven cells, with the epoch.
  - The Values requirement says `absent` "SHALL appear only as the value of `SET`, `SET_NAMED`, `LIST_SET` or a value hole". The tag table says `absent` is "only as a field's value, where it removes the field". A list item cannot be absent, and removing an item is a `LIST_SPLICE`, so `LIST_SET` with `absent` has no defined effect and the two mirrors could treat it differently.
- **Recommendation:** Change the proposal to seven cells and mention the epoch. Remove `LIST_SET` from the places `absent` may appear, and have a host refuse it there.
- **Fix (round 3):** Proposal now says a seven-cell header with an epoch. `absent` removed from `LIST_SET`; it appears only in `SET`, `SET_NAMED` and value holes. Also from the notes: a union's case list holds every case in declaration order (other kinds empty), and the reference producer writes `ROOT` (when the root changed) after creates and before field/list changes.
- **Verification (round 3):** Verified. `proposal.md:18` says a seven-cell header with an epoch, and `absent` may appear only in `SET`, `SET_NAMED` and a value hole. The two notes from round 2 were also taken up: a union's case list holds every case in declaration order, and the reference producer writes `ROOT` after the creates and before field and list changes.

## Questions

Answers (author): handlers can't reach intrinsic elements, so external components own DOM events; phase 4 byte parity covers batch grouping and op order, which phase 3 will specify for the runtime (the reference producer's order is fixed here); lifecycle goldens arrive with the phase 3 producer; hosts never need a string id after the batch that frees it.

- Can a handler value reach a lowercase element's property today, for example forwarded through a prop? If not, which components does the DOM host treat as the emitters of DOM events?
- Is phase 4's byte parity between the Rust and TS runtimes meant to cover the grouping of changes into batches and the order of ops inside a batch? If so, both need a normative order in this spec.
- Should the phase 2 goldens be produced from rendered component output (lifecycle corpus cases such as `handlers`) as well as from function results? Only the lifecycle cases exercise handlers and transparency.
- Is a string id ever held by a host across batches, as a lazy mirror would? RF12's free ordering depends on the answer.

## Summary
- 23 findings: 12 High, 9 Medium, 2 Low.
- The direction fits the spike and phase 1: value-shaped ops, interned and batched strings, and schema-indexed fields. The spec is not yet a wire format. The section, type and template encodings, `none`, the value kinds, the dispatch batch and the id rules are too loose for a Rust and a JS implementation to agree on bytes.
- The value-model issues decide whether the goldens can be deterministic and can round-trip the corpus: the one-item content rule and absent fields, node versus inline, untyped, function and handler values, and transparent components against function results.
- Three items could block phase 3 and should be settled here: deriving stream templates from IR templates that hold authored components and spreads (RF3), handler token lifetime (RF10), and ownership and id reuse (RF11, RF12).
- For server components, the format needs a reset or session marker, type extension and an id-space story now (RF15). The handler side bit alone does not make the stream routable.

## Verification Summary (2026-12-02 05:54)
- **Verified:** 22 of 23: RF1–RF20, RF22 and RF23.
- **Reopened:** 1: RF21. The addressable rule gives 7 ids per `RowView` row and its scenario says 3.
- **New:** 8: RF24–RF31. 1 High, 6 Medium, 1 Low.
- `openspec validate add-change-stream --strict` passes.
- The rewrite settles the structure of the format. What remains is narrower. RF24 and RF25 are the places where a Rust and a JS encoder could still produce different bytes. RF26 and RF27 are the mismatches with the revised `add-template-ir`. The scenarios' NX is valid.
- On the author's answers: all four are accepted. The answer on string ids holds because ids are now append-only. The answer on phase 4 byte parity means phase 3 must specify batch grouping and op order for the runtime, and RF29 covers the reference producer's order here.

## Verification Summary, Round 2 (2026-12-02 05:59)
- **Verified this round:** 6 of 9: RF21, RF24, RF25, RF26, RF29 and RF31.
- **Reopened:** 3: RF27, RF28 and RF30. Each is down to one narrow point.
  - RF27 (Medium): an inline-record tnode with a hole inside an element template has no rule.
  - RF28 (Medium): `$env` is a sequence of records, but its field is specified as one optional record, so a one-entry `$env` does not round-trip.
  - RF30 (Medium): the first id of an empty dispatch string section is `0` by one sentence and `none` by another.
- **New:** 1: RF32 (Low).
- **Totals:** 32 findings. 28 verified, 4 open (3 Medium, 1 Low). No High finding is open.
- `openspec validate add-change-stream --strict` passes.

## Verification Summary, Round 3 (2026-12-02 06:00)
- **Verified this round:** 4 of 4: RF27, RF28, RF30 and RF32.
- **Reopened:** none.
- **New:** none.
- **Totals:** 32 findings, all verified. Nothing is open.
- `openspec validate add-change-stream --strict` passes.

## Implementation review (2026-12-02)

**Reviewed artifacts:** proposal.md, design.md (decision 13 included), tasks.md,
`specs/change-stream/spec.md`, `specs/dom-applier/spec.md`, and the `ir-templates` delta of
`add-template-ir` (#90) for the element-shape rule.  
**Reviewed code:** `git diff eacd9212..HEAD`: `crates/nx-change-stream` (`wire.rs`, `mirror.rs`,
`producer.rs`, `schema.rs`, `templates.rs`, `dispatch.rs`, tests), `packages/change-stream`
(`wire.ts`, `mirror.ts`, `dom.ts`, `dispatch.ts`, `encode.ts`, tests), `specs/change-stream/`,
`docs/nx-change-stream.md` and both READMEs.  
**Checks run:** `cargo test -p nx-change-stream` (43 tests pass) and `pnpm test` in
`packages/change-stream` (20 tests pass). The findings marked "reproduced" were confirmed with
throwaway probes outside the repo, against the crate and the built package.

Each finding gives a severity and a confidence that the finding is real.

### ✅ Verified - RF33 The Rust decoder panics on a string end offset past the blob
- **Severity:** High
- **Confidence:** High (reproduced)
- **Evidence:** `crates/nx-change-stream/src/wire.rs:865-873`. `read_strings` checks only that the
  last end offset equals the blob's UTF-16 length and that offsets do not decrease. An earlier
  offset larger than the blob, such as the ends `[100, 2]` for the blob `ab`, reaches
  `&units[start..end]` and panics with a slice index out of range. `decode_batch` and
  `HostMirror::apply` take untrusted bytes and must refuse, not abort. The JavaScript decoder
  refuses the same batch ("string end offsets decrease", `wire.ts:369`), so the two also disagree.
- **Recommendation:** Refuse an end offset greater than `units.len()` before slicing. Add the case
  to `structural_errors_are_refused` and to the JavaScript decoder tests.
- **Fix:** `read_strings` (`wire.rs`) refuses an end offset past the blob's UTF-16 length before it slices, and `readStrings` (`wire.ts`) gives the same refusal. `structural_errors_are_refused` covers `[100, 2]` for both `decode_batch` and `HostMirror::apply`, and the refused golden `string-end-past-blob` runs it through both mirrors.
- **Verification:** Confirmed. My probe (ends `[100, 2]` for the blob `ab`) now gets `a string end offset is 100, past the blob's 2 UTF-16 units` from `decode_batch` instead of a panic (`wire.rs:870-875`), and `wire.ts` gives the same refusal. The refused golden `string-end-past-blob` runs through both mirrors.

### ✅ Verified - RF34 The JavaScript mirror and applier throw `RangeError` on large batches the Rust mirror accepts
- **Severity:** Medium
- **Confidence:** High (reproduced)
- **Evidence:** Spreading an array into call arguments overflows the stack at roughly 125,000
  elements. `packages/change-stream/src/mirror.ts:135` (`strings.push(...)`) fails on a batch with
  200,000 new strings, and `mirror.ts:517` (`items.splice(..., ...inserted)`) fails on a
  `LIST_SPLICE` of 150,000 items. Both pass at 100,000, and the Rust mirror has no such limit. The
  same pattern is in `dom.ts:273`, `521`, `525`, `560`, `598`, `645` and `794`. The error is a
  `RangeError`, not a `StreamError`, and in `DomApplier` it marks the session broken. A valid
  stream is therefore refused by one mirror and accepted by the other.
- **Recommendation:** Replace the argument spreads with loops (or chunked calls) for strings,
  splices and children. Add a test with a batch above the limit.
- **Fix:** Every argument spread on an unbounded array is gone. `mirror.ts` pushes new strings in a loop and splices by `slice`/`concat`; `dom.ts` does the same for strings, template plans and `LIST_SPLICE`, and appends content, roots and template statics as one `DocumentFragment` (`replaceItems`, `fragmentOf`) instead of spreading into `replaceChildren` or `append`. Tests: `mirror.test.ts` applies 210,000 new strings in one `LIST_SPLICE` and then removes 209,998 items; `dom.test.ts` applies 210,000 strings and a 210,000-item splice to `DomApplier`. The DOM test puts the items in a field that is not content, because jsdom inserts children in quadratic time (20,000 children take 11 s), so a 200,000-child DOM test cannot run under jsdom. The content and root paths have no spread left to overflow.
- **Verification:** Confirmed. The probes that failed now pass: 200,000 new strings and a 150,000-item `LIST_SPLICE` apply to the JavaScript mirror. No argument spread on an unbounded array is left in `mirror.ts` or `dom.ts`. The DOM test uses a field that is not content because of jsdom's insertion cost, which I accept: the content path has no spread left.

### ✅ Verified - RF35 A factory context from before a reset still dispatches, with the new epoch
- **Severity:** Medium
- **Confidence:** High (reproduced)
- **Evidence:** `packages/change-stream/src/dom.ts:252-265`. `clear()` calls `dispose` on each view
  but does not mark the nodes freed. `dispatchFrom` (`dom.ts:954-955`) guards only on
  `node.freed` and `broken`, so a `context.dispatch` kept by a disposed view (a queued click, a
  timer) reads the old node's type id against the new session's types and sends a dispatch with
  the old token and the current epoch. The probe got `true` and a batch `epoch 1, sequence 0,
  token 0` from a context created in epoch 0. The producer cannot see it as stale by epoch, and
  tokens restart at `0` after a reset, so it can run the wrong handler. The call also consumes a
  dispatch sequence number.
- **Recommendation:** Set `freed = true` on every node in `clear()` (or stamp each node with its
  epoch and compare in `dispatchFrom`). Also clear `pendingSelects` in `clear()` and when a batch
  fails, since `dom.ts:294` is skipped on an error. Add a DOM test for a dispatch after reset.
- **Fix:** `clear()` marks every node of the old session freed, including factory-rendered nodes without an id, which `DomApplier` now tracks in a `views` set so it can dispose them too. A kept `context.dispatch` therefore returns `false` and uses no sequence number. `clear()` and a failed batch also drop `pendingSelects` and `dirty`. New DOM test: a context from epoch 0 sends nothing after a reset, and the new view's context dispatches in epoch 1 with sequence 0. The `dom-applier` delta and the README say so.
- **Verification:** Confirmed. My probe's context from epoch 0 now returns `false` after the reset and sends nothing. `clear()` marks every node and every factory view freed and drops `pendingSelects` and `dirty`; a failed batch drops them too (`dom.ts:227-231`, `254-270`).

### ✅ Verified - RF36 The reference producer gives a returning handler its old token
- **Severity:** Medium
- **Confidence:** Medium (reproduced; the spec reading is mine)
- **Evidence:** `crates/nx-change-stream/src/producer.rs:1039-1046`. `tokens` maps a handler source
  to its token for the whole session and is never pruned. A value sequence `h1`, `h2`, `h1` holds
  tokens `{0}`, `{1}`, then `{0}` again. The spec says a token "SHALL be unique within a session
  and SHALL NOT be reused", and that a dispatch naming a token "the producer no longer holds" is
  stale. A host that dispatches token `0` late, after it was dropped and came back, runs the
  handler instead of being reported stale.
- **Recommendation:** In `finish`, remove from `tokens` every source that is no longer held, so a
  source that returns gets a fresh token. A handler that stays in the value keeps its token, as
  the spec requires. Add a scenario test.
- **Fix:** As decided: tokens are never reused, and "an equal handler keeps its token" holds only while the handler stays in the value. `finish` (`producer.rs`) now prunes `tokens` to the handlers still held, so a handler that leaves and returns gets a new token and a late dispatch for the old one stays stale. The spec's id requirement says this, with the scenario "A handler that returns gets a new token", and design decision 2 and 13.16 give the reason. Test: `a_handler_that_returns_gets_a_new_token` (`h1`, `h2`, `h1` gives token `2`; token `0` is stale).
- **Verification:** Confirmed, with the coordinator's decision that a returning handler gets a new token. My probe (`h1`, `h2`, `h1`) now holds tokens `{0}`, `{1}`, `{2}`. `finish` prunes `tokens` to the held handlers, and the spec has the rule and the scenario.

### ✅ Verified - RF37 Clarifications that change bytes or acceptance are only in design.md
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `design.md` decision 13 settles points the normative spec still leaves open, and
  `spec.md` was not changed after `eacd9212`. A second implementer working from the spec would
  write different bytes or accept different batches for: 1 (`$type` as an open-record string
  entry), 2 (list ops on `empty` and absent fields, and an emptied list becoming `empty`), 3 (the
  link-order walk), 6 (extended types re-sent first, in id order, which also fixes the string ids
  of their new field names), 8 (an inline-record tnode at a list position as an items hole), 9 and
  10 (which first batches and node ids a mirror refuses), 11 (handler fields have occurrence `?`),
  12 (a union's value kind) and 13 (a constant case in an untyped field stays a string). The 15
  decisions themselves are sound, and I found the Rust and JavaScript code consistent with each,
  apart from the findings here.
- **Recommendation:** Fold these ten into the `change-stream` delta as requirement text, each with
  a scenario where it changes bytes (2, 6, 11, 12). Keep 4, 5, 7, 14 and 15 in the design.
- **Fix:** Every byte- or acceptance-changing point of decision 13 is now requirement text in the deltas: 1 (`$type` open records), 2 (list ops on `empty` and absent fields, emptied lists, absent content diffed as `empty`), 3 (link order), 6 (extended types first, in id order, before new types), 8 (an inline record at a list position is an items hole), 9 (which first batches a host accepts), 10 (the extra semantic refusals), 11 (handler fields are `?`), 12 (a union field's value kind) and 13 (an untyped field keeps a case-spelled string). Scenarios cover 2, 6, 9, 11, 12 and 1. The new rules from RF36, RF39, RF41, RF43 and RF44 are in the deltas too. Decision 13 keeps the rationale and says which items are normative.
- **Verification:** Confirmed. The ten points are requirement text in the `change-stream` delta, with scenarios for the ones that change bytes or acceptance (first batch, extended types first, handler occurrence, union value kinds, `$type`, clearing a list). I checked each against both mirrors and the producer and found no disagreement.

### ✅ Verified - RF38 The element-shape rule differs from the `add-template-ir` implementation
- **Severity:** Medium
- **Confidence:** Medium
- **Evidence:** `crates/nx-change-stream/src/schema.rs:658-720` and
  `/home/user/wt-template-ir/crates/nx-codegen/src/ir_templates.rs:511-547`. Both follow the
  spec's order of node properties, then bags, then `content`. They differ inside a bag: #90 lists
  a bag's own property names first and then its nested spreads, while `bag_names` here recurses
  into a nested spread at its place in the property list. A bag `{ ...inner a="1" }` gives
  `inner`'s names before `a` here and after it in #90. `bag_names` here also walks `ARRAY` nodes
  (`schema.rs:707`), which #90 does not. Field indices of the affected elements, and so the
  bytes, will change when the `TODO(add-template-ir)` switch happens. The `ir-templates` spec text
  does not decide between the two.
- **Recommendation:** Match #90 now: own names first, nested spreads after, and no `ARRAY` walk.
  Add a test with a nested spread ahead of a plain property. Ask #90 to state the bag order in its
  spec.
- **Fix:** `bag_names` (`schema.rs`) now lists a bag's own property names first and its nested spreads after, and no longer walks `ARRAY` nodes, matching `ir_templates.rs` in #90. New test `a_bags_own_names_come_before_its_nested_spreads` (`<td if c { if c { b="x" } a="x" } />` gives `a`, then `b`). The producer goldens did not change: no corpus program spreads a nested bag. #90 matches its `ir-templates` spec as I read it: the rule's "then the property lists of the binding bags spread into it" read recursively gives a bag's own names before its nested bags'. The spec does not say whether a spread can hold a list of bags. #90 does not walk one, and neither do we now. If the language allows it, #90's spec and code should both cover it.
- **Verification:** Confirmed. `bag_names` (`schema.rs:681-697`) now lists a bag's own names before its nested spreads' and no longer walks `ARRAY` nodes, the same as `ir_templates.rs:511-547` in #90. I accept the fixer's note that #90 is not wrong against its spec; the open point there, whether a spread can hold a list of bags, belongs to #90.

### ✅ Verified - RF39 A batch that removes a non-addressable template node can never be valid
- **Severity:** Medium
- **Confidence:** Medium (reproduced; whether it is a spec gap or intended is a question)
- **Evidence:** `crates/nx-change-stream/src/mirror.rs:1115-1128` and
  `packages/change-stream/src/mirror.ts:672`. A template's root is addressable without holes, so a
  producer can `SET` or `LIST_SPLICE` a root field that holds a child tnode with no id. The
  removed node is detached, has no id to `FREE` or place again, and both mirrors refuse the batch:
  "the batch ends with node 4294967296 live but not placed". `DomApplier` accepts the same batch
  and keeps the node in its map for the rest of the session (`dom.ts` `tnodeRef`). Neither spec
  nor design says what happens to such a node.
- **Recommendation:** Decide and write it in the spec. The simplest rule is that a detached node
  without an id is released when its batch ends, with everything it holds. Implement it in both
  mirrors and in `DomApplier`, and add a hand-built golden.
- **Fix:** As decided: a template node without an id is never detached. `detach` in both mirrors refuses an op that would detach a node whose key is above `2^32`, and `DomApplier` refuses the same ops (`SET`, `LIST_SPLICE`, `LIST_SET`) before it changes anything, marking the session broken. The rule, the producer's duty to change only hole-produced items, and the scenario "A template node without an id cannot be detached" are in the `change-stream` delta, with a line in the `dom-applier` delta. Golden: `refused/detach-template-node` (a `RowView` row, then a `LIST_SPLICE` removing the `tr`'s second `td`), which both mirrors refuse. A JavaScript test also runs it through `DomApplier`.
- **Verification:** Confirmed, with the coordinator's decision that such ops are refused. `detach` in both mirrors refuses a node key at or above `2^32`, and `DomApplier` checks `SET`, `LIST_SPLICE` and `LIST_SET` before changing anything. My probe is now refused by the mirror and by the applier with the same message, and the applier's DOM is unchanged. `LIST_MOVE` and a `FREE` of the instance are still allowed, which is right.

### ✅ Verified - RF40 Shared goldens cover no refused batch, and the JavaScript mirror has few refusal tests
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `specs/change-stream/` holds only streams that apply. The Rust scenarios cover
  refusals (`tests/scenarios.rs:486-895`), but `packages/change-stream/test/mirror.test.ts` has
  five tests, of which three refuse anything. Nothing checks that both mirrors refuse the same
  batches, which is how RF33, RF34 and the missing id-space check in RF44 went unseen. The spec's
  "atomic refusal" and "out-of-order batch" scenarios are tested in Rust only in part on the
  JavaScript side.
- **Recommendation:** Add a `refused/` golden kind: batches with the applied prefix and the reason
  class, which both mirrors must refuse while staying unchanged. Seed it with one case per
  refusal the mirrors implement.
- **Fix:** New golden kind `specs/change-stream/refused/`: 40 cases, each a prefix of applied batches, the refused batch from byte `refusedAt`, and its `kind`: 22 structural (string section errors, including RF33's offset and RF44's id-space check, header, op code, value tag, `absent`, empty lists, `empty` or list items, NaN, handler side, record field order, and static errors) and 18 semantic (sequence, first batch, epoch, reset epoch, the atomic-refusal scenario, a leaked node, a node placed twice, freeing a placed node, an id reused in its freeing batch, a node in an inline record, field range, a changed type, an undefined type or string, a string used after its free, strings that skip ahead, RF39's detach, and an `INSTANCE` hole count). `refused_goldens` (Rust) and "both mirrors refuse every refused golden" (JavaScript) check that the decoder refuses the structural ones, the semantic ones decode, the mirror refuses each, and it stays unchanged (value, epoch, next sequence). The spec lists the kind and a scenario, and the goldens README documents the form.
- **Verification:** Confirmed. `specs/change-stream/refused/` holds 40 cases (22 structural, 18 semantic). `refused_goldens` in Rust and "both mirrors refuse every refused golden and stay unchanged" in JavaScript check the kind and that value, epoch and next sequence do not change.

### ✅ Verified - RF41 Lists inside lists and `null` items are refused by the producer, and the rule is not in the spec
- **Severity:** Low
- **Confidence:** High (reproduced)
- **Evidence:** `crates/nx-change-stream/src/producer.rs:351-360` fails `diff_values` with "a list
  holds an empty value or a list" for `[[1], 2]` and `[null, 2]`, which a host-supplied `object`
  value can hold. The decoders refuse such items too (`wire.rs:1002`, `wire.ts` `Place.Item`), but
  not inside a template static or a dispatch value (`wire.rs:938-941`), and `encode_dispatch` can
  write them. The spec only says a list holds at least one item, and decision 13 does not list
  this.
- **Recommendation:** State in the spec that a list item is never `empty` or a list, apply it in
  statics and dispatch values as well, and say what a producer does with such a host value.
- **Fix:** The `change-stream` delta now says a list item is never `empty` or a list anywhere: ops, statics and dispatch values. A producer given such a host value fails without writing a batch, as `diff_values` already did, and that is now specified. Both decoders refuse such an item inside any list, statics and dispatch values included. `encode_dispatch` now returns `Result` and, like `encodeDispatch`, refuses such a value. Tests: `a_list_item_is_never_empty_or_a_list` (producer and Rust encoder), a JavaScript encoder test, and the refused goldens `list-item-empty`, `list-item-list` and `static-list-item-list`.
- **Verification:** Confirmed. Both decoders refuse an `empty` or list item in any list, statics and dispatch values included, both dispatch encoders refuse to write one, and the spec states the rule and the producer's failure. The JavaScript encoder's new throw has a side effect in `DomApplier`, recorded as RF46.

### ✅ Verified - RF42 The JavaScript tagged read-back drops a field named `__proto__`
- **Severity:** Low
- **Confidence:** High (reproduced)
- **Evidence:** `packages/change-stream/src/mirror.ts:867-886` assigns into a plain object, so a
  record with a field `__proto__` reads back as `{"record":"R","fields":{}}`, where the Rust
  mirror keeps the field. `dom.ts:906` and `943` build factory fields the same way.
- **Recommendation:** Build these objects with `Object.create(null)` or `Object.defineProperty`,
  and add an open-record golden with the name.
- **Fix:** `mirror.ts` builds tagged records and open records with `setOwn` (`Object.defineProperty`, as `JSON.parse` does), and `dom.ts` builds factory fields the same way, so a `__proto__` field stays a field. New hand golden `open-record-proto-name` (an open-record node and an inline open record with the name), which both mirrors read back alike.
- **Verification:** Confirmed. My probe now reads `{"record":"R","fields":{"__proto__":{"string":"x"}}}`. `setOwn` is used for tagged records, open records and factory fields, and the hand golden `open-record-proto-name` covers both mirrors.

### ✅ Verified - RF43 `receive_dispatch` does not check the action value and is not atomic
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** `crates/nx-change-stream/src/producer.rs:1163-1180`. The sequence number is taken
  before the values are converted, so a batch whose second dispatch fails in `dispatch_value`
  returns an error after consuming the number and dropping the first event. The value's type is
  never compared with the handler's action type, although the spec calls it "an action value of
  the field's action type". An open record's `$type` entry is not read back as a type name, unlike
  `HostMirror::read_open`.
- **Recommendation:** Convert every dispatch first, check each record's type against the held
  handler's action, and only then advance the sequence and return the events.
- **Fix:** `receive_dispatch` checks the epoch and sequence, then converts each held dispatch and checks that its value is a record of the held handler's action type (`held_actions`). Only then does it advance the dispatch sequence, so an error consumes no number and drops no event. `dispatch_value` reads an open record's `$type` string entry back as the type name, as `HostMirror::read_open` does. The spec states the rule with a scenario. Test: `a_dispatch_batch_is_taken_whole_or_not_at_all`.
- **Verification:** Confirmed. `receive_dispatch` (`producer.rs:1188-1222`) converts and checks every held dispatch against `held_actions` before it advances the sequence, and `dispatch_value` reads `$type` back as the type name. The spec has the rule and a scenario.

### ✅ Verified - RF44 Small parity and robustness gaps in the encoders and decoders
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:**
  - `wire.rs:833` refuses string ids that run past the id space; `wire.ts` `readStrings` has no
    such check.
  - `producer.rs:935-952`: when a type is reached again through its own action types, `meet_type`
    assigns an id and never pushes the entry. Today's schema cannot form that cycle, so the branch
    is dead, but it would write a stream the mirror refuses. `producer.rs:975` indexes
    `type_ids` and would panic for an extended type with an unsent action type.
  - `templates.rs` `inline_value` indexes `ty.fields[...]` without a range check.
  - `dom.ts:395`: a field set to a value the setter table ignores (a list, a record) keeps the
    attribute of its previous value.
- **Recommendation:** Add the id-space check in JavaScript. Replace the cycle branch with an
  explicit error, and return errors where the code indexes. Decide whether an ignored value should
  remove the attribute, and say so in the `dom-applier` spec.
- **Fix:** All four points are fixed. `readStrings` refuses string ids past the id space, and the golden `string-ids-past-id-space` checks it. `meet_type`'s cycle branch is now an explicit error, and `type_entry` returns an error instead of indexing `type_ids` for an unsent union or action type; the encoding path (`finish`, `wire_op`, `wire_value`) returns `Result`. `inline_value` (`templates.rs`) range-checks field indices. Decided: a value the setter table does not map (a list, record, node, handler or function) removes the attribute; `dom.ts` does so, the `dom-applier` delta has the rule and a scenario, and a DOM test covers it.
- **Verification:** Confirmed, all four points: the id-space check in `wire.ts`, an explicit error for a type cycle and for an unsent union or action type, range checks in `inline_value`, and an unmapped value now removes the attribute (`dom.ts:408-413`), with the rule and a scenario in the `dom-applier` delta.

### ✅ Verified - RF45 Docs and API: the first batch, and the link order of unreached modules
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `packages/change-stream/README.md:31` says "The first batch of a session is a
  reset batch", but the reference producer's first batch has no reset flag (every golden starts
  with flags `0`, epoch `0`, sequence `0`), and both mirrors and the applier accept it. Decision
  13.3 says images the entry does not reach are appended in the order given, but `link_order`
  (`schema.rs:178`) returns only reached modules and the append is done by the test harness
  (`tests/goldens.rs:136-141`). The rest of `docs/nx-change-stream.md` checks out: I decoded
  `diffs/rows-select.nxcs` and the worked example's cells, string ids, node ids and type list
  match.
- **Recommendation:** Correct the README sentence. Move the append into `link_order` or a
  `Schema::from_program` helper so every caller gets the same order.
- **Fix:** The README sentence now says a session starts with a plain batch in epoch `0` at sequence `0`, or with a reset batch in any epoch. The spec header requirement says the same, with scenarios, and the docs page has the rule. `link_order` itself appends the images the entry does not reach, in the order given, and `tests/goldens.rs` no longer does. Design 13.3 and the crate README say so.
- **Verification:** Confirmed. The README (`README.md:31-33`) and the spec now describe both ways a session starts, and `link_order` appends the unreached images itself (`schema.rs:199-203`).

### Questions (implementation review)
- RF36: is a handler that leaves the value and returns "the same handler" for token purposes? If
  yes, the spec's "SHALL NOT be reused" needs that exception written down.
- RF39: should ops on a field that holds id-less template nodes be illegal instead?
- **Answers (2026-12-02):** RF36: no. A handler that leaves and returns gets a new token, and an
  equal handler keeps its token only while it stays in the value. RF39: yes. An op that would detach
  a template node without an id is illegal, and every host refuses it.

### Summary (implementation review)
- 13 new findings, RF33 to RF45: 1 high, 7 medium, 5 low. All are open.
- **Fix pass (2026-12-02):** all 13 are 🟡 Fixed and none is left open. See each finding's Fix
  note.
- The core is in good shape. Id assignment, first-use order, value encodings and op order follow
  the spec, the builds are deterministic, both mirrors read every golden back to the same values,
  and the docs' worked example matches the committed bytes. `diff_values` held up under reading:
  ids are kept across same-type nodes, detached subtrees are freed once, and frees are ascending.
- The weak side is refusal and scale: one decoder panic (RF33), a JavaScript size limit (RF34),
  and no shared goldens for refused batches (RF40). RF35 and RF36 are dispatch and epoch defects.
  RF37 and RF38 are about keeping the normative spec and #90 in step with the code.
- Not reviewed in depth: the rows benchmark scripts and their numbers, and browser behaviour
  beyond jsdom.

## New Findings Discovered During 2026-12-02 Implementation Verification

### ✅ Verified - RF46 A dispatch that fails to encode uses up a dispatch sequence number
- **Severity:** Medium
- **Confidence:** High (reproduced)
- **Evidence:** `packages/change-stream/src/dom.ts:1036`. `dispatchFrom` evaluates
  `sequence: this.dispatchSequence++` before `encodeDispatch` runs. Since the RF41 fix,
  `encodeDispatch` throws for a list item that is empty or a list, so a factory call such as
  `context.dispatch("onChanged", { value: [[]] })` throws and still consumes the number. The next
  valid dispatch goes out with sequence `1` where the producer expects `0`, and `receive_dispatch`
  refuses it and every later dispatch until a reset. An unknown field name does not have the
  problem, because that check throws before the increment.
- **Recommendation:** Encode first with the current number and increment only after
  `encodeDispatch` returns (or after `send`). Add a DOM test: a dispatch that throws, then a valid
  one, which must carry the sequence the failed one would have had.
- **Fix:** `dispatchFrom` (`dom.ts`) now encodes the batch first and increments `dispatchSequence` only after `encodeDispatch` returns. New DOM test "a dispatch that fails to encode uses no sequence number": a failed `[[]]` dispatch sends nothing, and the next valid dispatch goes out with sequence 0.
- **Verification:** Confirmed. `dispatchFrom` (`dom.ts:1033-1040`) encodes first and increments `dispatchSequence` only after `encodeDispatch` returns. My probe (a `[[]]` dispatch that throws, an unknown field that throws, then a valid dispatch) now sends the valid one with sequence `0`. The new DOM test covers the same case.

## Verification Summary, Implementation Review (2026-12-02)

- **Verified this round:** 13 of 13: RF33 to RF45.
- **Reopened:** none.
- **New:** 1, RF46 (medium, high confidence), a side effect of the RF41 fix.
- **Totals:** 46 findings, 45 verified and 1 open.
- `cargo test -p nx-change-stream` passes (48 tests) and `pnpm test` in `packages/change-stream`
  passes (27 tests), both at `124a2e8b`.

## Verification Summary, Implementation Review Round 2 (2026-12-02)

- **Verified this round:** 1 of 1: RF46.
- **Reopened:** none.
- **New:** none.
- **Totals:** 46 findings, all verified. Nothing is open.
- `pnpm test` in `packages/change-stream` passes (28 tests) at `0feb0efb`. The fix touches only
  `dom.ts` and its test, so the Rust tests were not re-run this round.


## New Findings Discovered During 2026-12-03 00:58 Review

**Scope of this round:** the three commits after RF46: `a074c4a5` (packed op words and tag cells),
`a49d254f` (merge of `origin/feature/template-runtime` with #90) and `25398477` (element shapes and
templates from the `nx-ir` templates section). Reviewed: the `change-stream` delta's packed-cell
requirement and derivation rules, design.md decisions 14 and 21, `openspec/specs/ir-templates/spec.md`,
`crates/nx-change-stream/src/{wire,templates,schema}.rs` and its tests, `packages/change-stream/src/
{wire,encode,dispatch}.ts` and its tests, `docs/nx-change-stream.md` and `specs/change-stream/`.

**What was checked and held:**
- `cargo test -p nx-change-stream` passes (53 tests) and
  `pnpm --filter @nx-lang/change-stream test` passes (32 tests), goldens included, at `25398477`.
- A differential run of both decoders over 300,000 mutated golden batches (packed cells with every
  code, the escape, reserved bits, `none`, the ±2^27 edges, inserted and deleted cells): the Rust
  and JavaScript decoders accepted and refused exactly the same batches, neither threw anything but
  its stream error, and every accepted batch encoded back to the same bytes in both, so no second
  encoding of any op or value was found.
- 94 batches written by `encodeBatch` and `encodeDispatch` with every operand kind at `0x0FFFFFFE`,
  `0x0FFFFFFF`, `0x10000000`, `0x7FFFFFFF`, `0x80000000` and `0xFFFFFFFE` (handler token, case
  index, function module, string id, `INSTANCE` template, `SET_NAMED` name, list-op fields, `FREE`,
  `DISPATCH` token) and ints at ±2^27, ±2^31, ±2^32 and the i64 edges decode in Rust and encode
  back byte for byte. The small int's sign extension is right in both (`(cell as i32) >> 4`,
  `(cell | 0) >> 4`).
- `none` cannot be read as a packed cell: code 15 is refused as an op code and as a tag, and every
  cell that may be `none` (`CREATE`'s type, tnode and hole positions, the string section's first
  id) sits at a fixed place that is never a packed cell.
- The docs' worked example is the bytes of `diffs/rows-select.nxcs`' third batch, the spec's
  scenario cells are asserted by both test suites, and design.md's cell counts match the committed
  goldens at `a074c4a5` and its parent (the hand-built total is 1,308 only because of the new
  golden and the four new ints).
- Derivation on compiled sources: `float32` statics through a constraint, an alias, `?`, a `+`
  content field and a literal default; an int default at a `float64` field; a spread with a handler
  field (bit 30) and a static default beside it; SVG, `foreignObject` and an authored component's
  content under SVG; one item on a many-valued content field; a prelude `Range` as one hole. All
  matched `ir-templates` and the delta's rules.

### ✅ Verified - RF47 `TemplateIds` names an IR template by its index in one module, so two modules' templates share an id
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `crates/nx-change-stream/src/templates.rs:836-855`. The key is
  `(ir_template: usize, ns)`, and since `25398477` the doc comment says the `usize` is the
  template's "index in its module's templates section". Every module's section starts at index
  `0`, so in a program of two modules (`two-module`, `ranges`, `parameter-defaults` and
  `with-expressions` in the corpus) the first template of each module gets the same stream template
  id and the second one is reported as already sent (`(id, false)`). A producer built on this API
  would send one template and instantiate the other module's rows with it. Before the commit the
  `usize` was an opaque id the caller chose, so the collision is new with the per-module meaning.
  The unit test only uses one index space.
- **Recommendation:** Key by the module as well, `(module identity or link-order index, template
  index, ns)`, take the module in `id()`, and add a test with template `0` of two modules.
- **Fix:** `TemplateIds` keys a template by `(module identity, template index, ns)`, and `id()` takes the module. `template_ids_are_per_module` gives template `0` of both `two-module` modules their own ids.
- **Verification:** Confirmed. `TemplateIds` keys by `(module identity, template index, ns)` and `id()` takes the module (`templates.rs`); design.md decision 21 records it. `template_ids_are_per_module` gives template `0` of `app/main.nx` and `shared/model.nx` ids `0` and `1`, and passes.

### ✅ Verified - RF48 A union case the schema does not hold is assumed to be a constant case
- **Severity:** Low
- **Confidence:** Medium (read from the code; no program in the corpus reaches it)
- **Evidence:** `templates.rs:155-161`. For a `unionCase` tnode, `by_module_name(identity,
  "Union.case")` returning `None` yields `Construct::ConstantCase(case)` without checking that the
  union is in the schema and that the case is constant there. A case with fields of a union the
  schema does not hold (the prelude's generated `Range.Property`, or any name the lookup misses)
  then derives as the string of its case name: `inline_value` (`templates.rs:455-459`) returns
  `NxValue::String` and drops the tnode's statics and children, with no error. A `record` in the
  same position is handled (`Construct::Foreign`, one hole), and a component is refused.
- **Recommendation:** Look the union up first. If it is in the schema and the case is constant,
  `ConstantCase`; if it is in the schema and the case is not, an error; if the union is not in the
  schema, `Foreign`.
- **Fix:** `resolve` looks the union up first. A union the schema does not hold is `Construct::Foreign` (one hole carrying the whole value); a constant case of a held union is `ConstantCase`; a case with fields is its case type; a case the union lacks is an error. The delta's foreign-record bullet now covers a union case with fields of a union the schema does not hold. `a_union_case_the_schema_does_not_hold_is_one_hole` tests it on a hand-built artifact (the `two-module` `card` template with its case held as a tnode and the union renamed), since no corpus program constructs one.
- **Verification:** Confirmed. `resolve` looks the union up first: not held is `Construct::Foreign`, a constant case of a held union is `ConstantCase`, a case with fields is its case type, and a case the union lacks is a `TemplateError`. The delta's foreign bullet covers the case. `a_union_case_the_schema_does_not_hold_is_one_hole` asserts one `InlineRecord` value hole and passes.

### ✅ Verified - RF49 The linked-union constant case has no rule in the spec delta, and it, the foreign record and linked modules have no asserting test
- **Severity:** Low
- **Confidence:** High
- **Evidence:** design.md decision 21 says "a constant case of a linked union held as a tnode is a
  static value", but "Stream templates are derived from IR templates by a fixed rule"
  (`specs/change-stream/spec.md:351-378`) has no bullet for it, although it has one for the foreign
  record added in the same commit. In `tests/templates.rs` nothing asserts the result of either
  path, or of any template of a linked module (a default hole whose node is `none`, a linked
  record's field references): `every_corpus_template_derives` (line 390) only checks that `derive`
  returns `Ok`, so a wrong derivation of `ranges` or `two-module` passes.
- **Recommendation:** Add the bullet (a `unionCase` tnode of a constant case of a linked union
  SHALL be a static value, as a static entry of the same case is). Add tests that compile two
  modules and assert the derived template for a linked constant case, a linked record with a
  default left out, and a `Range` (`HoleSource::InlineRecord`, value hole or items hole).
- **Fix:** The derivation rules gain a bullet for a `unionCase` tnode of a constant case of a held union (a static value). New tests assert derived templates: `a_linked_modules_template_reads_its_declarations_and_defaults` (`two-module`'s `root`: the linked `Card`, a value hole and the default hole whose node is `none`; and `card`: the linked constant case as a static), `a_linked_constant_case_held_as_a_tnode_is_a_static_value`, `a_record_the_schema_does_not_hold_is_one_hole` and `a_prelude_range_is_one_hole` (a compiled `1..n`, an `InlineRecord` value hole).
- **Verification:** Confirmed. The delta has the bullet for a `unionCase` tnode of a constant case of a held union. The five new tests assert derived templates (linked `Card` with its `none` default hole, the linked constant case as a static entry and as a tnode, a foreign record, a compiled `1..n`), and all pass.

### ✅ Verified - RF50 The packed-cell requirement does not say that a bool operand above 1 is refused, or that a bool has no escape
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `specs/change-stream/spec.md:165-177`. The requirement refuses a needless escape, a
  nonzero operand where there is none, and an unknown code. A bool's operand is neither "a u32 (a
  field index, an id or a count)" nor absent, so the text does not say what `0x00000022` or
  `0xFFFFFFF2` is; only the table's "`0` or `1`" hints at it. Both decoders refuse (`wire.rs`
  `tag::BOOL`, `wire.ts` `Tag.bool`) and `refused/bool-operand.nxcs` pins it, so the golden is ahead
  of the spec. `docs/nx-change-stream.md:59-74` has the same gap.
- **Recommendation:** Add one sentence to the requirement and the doc: a bool's operand SHALL be
  `0` or `1` and a decoder SHALL refuse any other, and a small int's operand is never an escape.
  A scenario for `0x00000022` would match the golden.
- **Fix:** The packed-cell requirement now says a bool's operand is `0` or `1` and any other is refused, and that bool and small-int operands never escape, with a scenario for `0x00000022`. `docs/nx-change-stream.md` says the same.
- **Verification:** Confirmed. The requirement and the doc say a bool's operand is `0` or `1`, any other is refused, and bool and small-int operands never escape; the `0x00000022` scenario matches `refused/bool-operand.nxcs`.

### ✅ Verified - RF51 No golden holds an escaped handler or dispatch token, a needless escape in a tag cell, or a refused dispatch batch
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `hand/escaped-ids.nxcs` escapes a node value and `FREE` only. String, type and
  template ids are dense, so the other operands that can really reach `0x0FFFFFFF` are a handler's
  token and `DISPATCH`'s token, and no file under `hand/` or `dispatch/` has either. In `refused/`,
  `bad-escape` is an op word and `escape-none` a string tag cell; nothing covers a needless escape
  in a tag cell, an escaped count, or tag `3` holding `-2^27` or `2^27 - 1`. None of the 46 refused
  goldens is a dispatch batch, so `decodeDispatch`/`decode_dispatch` refusals (an op code other
  than `10`, a needless token escape, a node in a dispatch value) are pinned only by each
  language's own unit tests. The differential run above found no disagreement, so this is missing
  coverage, not a defect.
- **Recommendation:** Add a handler with token `0x10000000` to a hand-built golden and a dispatch
  golden with that token; add refused goldens for a needless escape in a string tag cell and for
  tag `3` at each small-int edge; and add a refused dispatch golden or two, with a `kind` the
  harnesses route to the dispatch decoder.
- **Fix:** `hand/escaped-ids` now holds a handler with token `0x10000000`, and `dispatch/escaped-token` a `DISPATCH` for that token. New refused goldens: `string-needless-escape`, `int-not-small-min` and `int-not-small-max` (tag 3 at the edges; the accepted ints just outside are in `hand/numbers`), and three of a new kind `dispatch`, which both harnesses run through the dispatch decoder: `dispatch-op-code`, `dispatch-needless-escape` and `dispatch-node`. The spec delta and the goldens README describe the kind.
- **Verification:** Confirmed by reading the bytes. `hand/escaped-ids` holds a handler `fffffffb 10000000`, `dispatch/escaped-token` holds `fffffffa 10000000`, and the six new refused goldens hold what they say (`fffffff5 3`; tag 3 with `-2^27` and `2^27 - 1`; a dispatch op word `4`, `fffffffa 5`, and a node `37` in a dispatch value). Both harnesses run kind `dispatch` through the dispatch decoder. The differential run was repeated over the goldens as they now are, with a new seed: 300,000 mutated batches, the same accept and refuse in Rust and JavaScript, and every accepted batch encodes back to its bytes. The 94 escaped-operand batches still round-trip.

### ✅ Verified - RF52 `resolve` adds two u32 cells of the template without a check, which panics in a debug build
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** `templates.rs:183`: `(tnode.static_start + tnode.static_count) as usize`. Both are
  `u32` (`nx-ir/src/model.rs:579-580`). `derive` is public and takes an `NxIrArtifact`, which a
  caller can build without the reader's validation; a start and count that sum past `u32::MAX`
  panic in a debug build and wrap in release. The hole range two lines below adds as `usize` and
  is fine, and every other bad index in `resolve` is a `TemplateError`.
- **Recommendation:** Add as `usize`, as the hole range does, so the bad range falls to the
  existing "its statics are out of range" error.
- **Fix:** The statics range adds as `usize`, like the holes range, so a bad range is the existing "its statics are out of range" error.
- **Verification:** Confirmed. The statics range adds as `usize` (`templates.rs`), so an out-of-range run is the "its statics are out of range" error.

### ✅ Verified - RF53 The format document has two "Packed cells" headings and still calls ids plain u32 cells
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `docs/nx-change-stream.md:59` and `:206` are both `### Packed cells`, so the two
  sections get the same anchor and a link to it reaches only the first. Line 218 says "Ids are
  plain u32 cells", which is no longer true of an id in an op word or tag cell.
- **Recommendation:** Rename the second heading (for example "Why cells are packed"), and say that
  ids are plain u32 numbers, in a cell of their own or in a packed cell's operand.
- **Fix:** The second heading is "Why cells are packed", and the Ids section says ids are plain u32 numbers, in a cell of their own or in a packed cell's operand.
- **Verification:** Confirmed. The headings are `### Packed cells` (line 59) and `### Why cells are packed` (line 208), and the Ids section says ids are plain u32 numbers, in a cell of their own or in a packed cell's operand.

### Questions (2026-12-03 review)
- RF47: will the phase-3 producer key templates by module identity or by link-order index? Either
  works; the spec's "template ids SHALL be assigned in order of first instantiation" does not
  depend on it.
- RF48: can a program construct a prelude `Range.Property` case today? If not, an error for any
  union the schema does not hold is the simpler fix.

### Summary (2026-12-03 review)
- 7 new findings, RF47 to RF53: 1 medium and 6 low. All are open.
- The packed-cell change is sound. The spec, the Rust crate, the JavaScript package, the docs and
  the goldens agree; every value and op has one encoding in both encoders; and both decoders
  refuse the same malformed cells. What is left there is a sentence missing from the spec (RF50),
  golden coverage (RF51) and two doc nits (RF53).
- The switch to the `nx-ir` templates section matches the merged `ir-templates` spec in everything
  probed. The one real defect is `TemplateIds` (RF47), which will give wrong templates in any
  multi-module program once a producer uses it. RF48, RF49 and RF52 are about paths no test asserts.
- Not reviewed: the rows benchmark's timings (only the cell counts were recomputed), browser
  behaviour, and the content of #90 itself beyond what the derivation reads.

## Verification Summary, Packed Cells and Templates Section (2026-12-03)

- **Verified this round:** 7 of 7: RF47 to RF53, at `8daca710`.
- **Reopened:** none.
- **New:** none.
- **Totals:** 53 findings, all verified. Nothing is open.
- `cargo test -p nx-change-stream` passes (59 tests) and
  `pnpm --filter @nx-lang/change-stream test` passes (32 tests). The Rust and JavaScript decoders
  agree on 300,000 mutated batches drawn from the current goldens.

## New Findings Discovered During 2026-12-03 05:07 Review

**Scope of this round:** commit `91c65a03`, which moves `DomApplier` from `@nx-lang/change-stream`
into the new package `@nx-lang/web` (`packages/web`). Reviewed: both packages' `package.json`,
`tsconfig.json`, `src/index.ts`, tests, READMEs and the moved benchmark scripts; `pnpm-lock.yaml`;
the `dom-applier` delta, design.md decision 12, proposal.md, tasks.md 5.7,
`docs/nx-change-stream.md` and `docs/deployment-setup.md`; and the pack, verify and publish
scripts the new package goes through.

**What was checked and held:**
- **The core has no DOM.** From a clean `dist`, `pnpm --filter @nx-lang/change-stream test` builds
  with `"lib": ["ES2022"]` and passes. Its sources and tests name no DOM global or type, its
  `devDependencies` are `@types/node` and `typescript` only, and it has no dependencies, so
  nothing brings DOM types in transitively. `TextDecoder` comes from `@types/node` and does not
  appear in the emitted `.d.ts` files.
- **No test was lost.** The core had 32 tests at `7a0cf58e`. It now has 15 and `@nx-lang/web` has
  17, and the 32 test names are the same set. The moved golden DOM test now also asserts that it
  ran more than 300 goldens.
- **Wiring matches the other packages.** `exports`, `types`, `files`, `sideEffects`,
  `publishConfig`, `prepack`, `verify:package` and the `workspace:*` dependency have the shape of
  `language-client` and `monaco`. `pnpm install --frozen-lockfile` accepts the lockfile,
  `verify:package` passes for both packages, and `scripts/pack-packages.mjs 0.1.0` packs both; the
  web tarball's dependency is rewritten to `@nx-lang/change-stream@0.1.0` and holds only `dist/src`,
  the README and the licence. The publish script orders tarballs by dependency, and
  `docs/deployment-setup.md` lists both names.
- **The benchmark runs.** `pnpm --filter @nx-lang/web bench` completes in headless Chrome through
  the new import map: the stream's table equals vanilla's, the mirror accepts every batch, and the
  byte counts are the ones design.md records (46,780 to create 1,000 rows, 8,072 to clear 2,000).
- **The split is as documented.** `dom.ts` imports only from the core's public entry point. The
  core's one new export, `setOwn`, is in its README and in decision 12. The delta, design.md,
  proposal.md, tasks.md and the docs name the two packages consistently, and no file outside
  `packages/web` still says the core holds `DomApplier`.

### ✅ Verified - RF54 `@nx-lang/web` hands its users `StreamError` and `DispatchValue` but does not export them or say where they come from
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `packages/web/src/index.ts` exports `DomApplier` and its own types only.
  `DomApplier.apply` throws the core's `StreamError` (`packages/web/src/dom.ts:241-254`, `:302`),
  and the exported `DispatchArg` type includes the core's `DispatchValue`, which
  `packages/web/README.md:89` names as a thing a factory may pass to `dispatch`. A host that
  installs only `@nx-lang/web` cannot write `error instanceof StreamError` or type a
  `DispatchValue` without importing `@nx-lang/change-stream`, which a strict installer such as
  pnpm does not let it resolve unless it declares the package itself. The README's usage section
  does not say to install or import the core. Before the split one package gave both.
- **Recommendation:** Either re-export from `packages/web/src/index.ts` what the applier's own
  surface exposes (`StreamError` and `type DispatchValue`), or say in the web README that these
  come from `@nx-lang/change-stream` and that a host that uses them adds it as a dependency. Keep
  the delta's export sentence in step with the choice.
- **Fix:** `packages/web/src/index.ts` re-exports `StreamError` and `type DispatchValue` from the core, so a browser host depends on `@nx-lang/web` alone. The web README lists them in its exports table and says so in its intro, and the delta says `@nx-lang/web` re-exports what the applier's API exposes.
- **Verification:** Confirmed. `packages/web/src/index.ts` re-exports `StreamError` and `type DispatchValue`, and the built `index.d.ts` carries both. My probe imports only `@nx-lang/web`, applies a malformed batch and gets `error instanceof StreamError === true` with the re-exported class, so it is the class `apply` throws. The README lists the re-exports and says a browser host depends on this package alone, and the dom-applier delta requires them. `verify:package` still passes.

### ✅ Verified - RF55 The web package's test helpers are a copy of the core's
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `packages/web/test/support.ts` (114 lines) is `packages/change-stream/test/support.ts`
  with its header comment and two import lines changed. Both hold the batch builders and the golden
  readers (`goldensDir`, `goldenFile`, `streamGoldens`, `readJson`), so a change to the goldens'
  layout or file naming now has to be made twice, and nothing fails if only one copy is changed
  until a golden goes missing.
- **Recommendation:** Keep one copy. The smallest change is to trim the web copy to what the DOM
  tests use and leave a comment in both files naming the other; sharing one file through a relative
  import needs `rootDir` and `include` changes in `packages/web/tsconfig.json`, which may not be
  worth it for test code.
- **Fix:** Each support file's header now names the other and says to change the goldens' layout or file naming in both. There was nothing to trim: the DOM tests use every helper in the web copy (`Session` with all its methods and its epoch argument, `node`, `list`, `bool`, `int`, `float`, `FieldSpec`), and the web goldens test uses `goldensDir`, `goldenFile` and `readJson`. `streamGoldens` was never in support.ts; it is a local helper in each goldens test.
- **Verification:** Confirmed, and "nothing to trim" holds. The web copy has 10 exports: nine are used by `dom.test.ts` or `goldens.test.ts` (`goldensDir`, `readJson`, `goldenFile`, `Session`, `node`, `list`, `bool`, `int`, `float`), and the tenth, the `FieldSpec` type, is the parameter type of `Session`'s methods. Both files now name the other and say that a change to the goldens' layout or file naming goes in both, which is the recommendation's smaller option. The duplication stays, as accepted test code.

### Questions (2026-12-03 05:07 review)
- RF54: is the intent that a browser host depends on both packages, or on `@nx-lang/web` alone?
  The re-export fits the second, the README sentence the first.

### Summary (2026-12-03 05:07 review)
- 2 new findings, RF54 and RF55, both low. Both are open.
- The move itself is clean: the core builds and tests without the DOM library or any DOM
  dependency, all 32 tests survive under the same names, the new package packs, verifies and would
  publish like its siblings, the benchmark runs, and the spec and docs agree.
- Not reviewed: the benchmark's timings, and behaviour in a real browser beyond the benchmark run.

## Verification Summary, `@nx-lang/web` Split (2026-12-03)

- **Verified this round:** 2 of 2: RF54 and RF55, at `d55ed8a2`.
- **Reopened:** none.
- **New:** none.
- **Totals:** 55 findings, all verified. Nothing is open.
- `pnpm --filter @nx-lang/change-stream test` passes (15 tests) and
  `pnpm --filter @nx-lang/web test` passes (17 tests). The commit touches no Rust, so the Rust
  tests were not re-run this round.
