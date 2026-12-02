## Context

How a UI value is built on `main` today:

- **The node table** holds every expression of a module, children first. A construction is one of
  four node kinds: `record` (15), `unionCase` (16), `element` (17) and `component` (18). A
  `unionCase` node of a constant case evaluates to its bare name, so this change treats it as a
  literal rather than a construction. Each has a
  property list of `(name, node)` pairs and a content list of nodes. A `$spread` property entry
  applies an intrinsic binding bag (`conditional-properties-v1`).
- **Evaluation** walks a construction node every time. It evaluates each property and content
  node, gathers content into the content field (an element binds one child as itself and several as
  a list), then normalizes against the declaration: defaults, required fields and types. A
  literal property such as `class="col-md-1"` is evaluated and normalized again on every render.
- **Field names are strings everywhere.** Values are `BTreeMap<String, NxValue>` at the host
  boundary. Field order exists only in the declaration list, where record and component fields
  arrive flattened, inherited fields first.
- **The binary-runtime spike** (branch `claude/project-thread-zpy43m`, `spikes/binary-runtime`)
  measured three things. A hand-written template core that re-runs only changed holes is within
  about 10% of plain JS on the DOM. Today's runtime takes 8 ms to select a row at 1,000 rows and
  103 ms at 10,000. And 60–90% of output values in the example programs are static, in templates
  of 2–8 nodes.

`nxlang ir explain` on the spike's `RowView` shows the shape this change gives a name to. The
`tr`, its four `td`s, two `a`s and a `span` are one tree of constructions. Every `class` but the
`tr`'s is a literal, and the only expressions are the `tr`'s `class` (an `if`), `row.id` and
`row.label`. In `page`, the `for` and the `RowView(...)` call split the structure: the `div`s down
to `tbody` are one template, and the `for` is an items hole in `tbody`'s content.

## Goals / Non-Goals

**Goals:**

- The compiler records, for every construction, which fields are fixed and which are expressions,
  in a form a runtime reads in place without decoding the node table again.
- Fields are addressed by small integers, so a later change stream and host schema can be built
  directly from the template section.
- A template describes the complete record. Literal defaults are filled in at compile time, and the
  others are marked.
- Nothing changes for a well-formed image in any runtime, host or operation count. A test proves
  that templates plus holes rebuild exactly the values ordinary evaluation produces.

**Non-Goals:**

- Evaluating through templates, reactivity, the live tree and the change stream (phases 2–3).
- Type-level keys and keyed `for` (a separate language change before phase 3).
- A cost model in template terms. It arrives with the metered build in phase 3.
- The TypeScript runtime reading the section (phase 4).
- Recording which slots or environment values a hole reads. Phase 3 derives that at prepare time
  from the hole's node, as tracked reads already do.
- Removing any node kind. Construction nodes stay, because the value-evaluation API and both
  current runtimes use them.

## Decisions

### 1. Templates describe the node table; they don't replace it

A template node points at a construction node by index. Its holes are existing node indices, and
its static values are existing literal nodes. Nothing is copied out of the node table, and every
runtime that ignores the section keeps working.

Alternatives considered:

- **Replace construction nodes with a template node kind.** That makes a single representation, but
  it is a schema change that both runtimes must adopt at once, and it would hold up phase 1 until
  the reactive runtime exists.
- **Derive templates at prepare time** from the node table. That needs no format change, but it
  puts the extraction in both runtimes, which is a parity risk. It also gives up what only the
  compiler knows: field types, which literals need no normalization, and the declaration a default
  comes from.

### 2. A new section, kind `7`, with no schema bump

The image directory already lets a reader skip a section kind it doesn't know ("NX IR modules are
encoded as flat tables"). The section is therefore additive and keeps schema `6`. It lists no
required feature, because a runtime that doesn't use templates loses nothing by skipping it. The
compiler always writes it, from the CLI and the SDKs alike. Phase 3's runtime will refuse to run UI
from an image without it, with a diagnostic naming the section.

The Rust reader validates the section when it opens an image and refuses a malformed one with
`nx-ir-templates`. The TypeScript runtime skips the section, so it would still evaluate an image
whose templates section is damaged. That gap is accepted until phase 4: the compiler never writes
such a section, so it only affects hand-built or corrupted images. Checks that need a linked module
run only in the test suite in phase 1, so linking behaves exactly as it does today. Phase 3 moves
them into linking, with the diagnostic `nx-ir-templates-link`. They cover everything a template of
a linked declaration bakes in from the declaration the compiler checked against:

- the field references into it;
- whether its union case is constant;
- whether each static literal is the field's value at the field's type;
- which field is its content field, and whether that field admits many items (this decides
  positions and hole kinds);
- which fields left out have a default, so which default holes exist;
- its emits.

`LinkOptions::allow_version_mismatch` lets a program link a module other than the one it was
compiled against, so phase 3 must make each of these checks, or trust a template of a linked
declaration only when the linked module's fingerprint is the recorded one.

The other sections stay byte-identical except the string table. A string that only the templates
section names, such as `content` or a shape's tag, is appended after every string the other
sections name, including the module section's, so no existing index moves.

### 3. Template trees and where they split

A **construction node** is a `record`, `component` or `element` node, or a `unionCase` node of a
case that is not constant. An `element` node tagged `$bindings` is a binding bag, not a
construction (Decision 6). A **template** is a tree of construction nodes in which each child is a
property value or content item of its parent. Its **root** is a construction node that is not a
property value or content item of another construction node. Typical places are a declaration body,
a `for` body, an `if` branch, a call argument, a default, an `envProvide` body or override value, or
a handler body. Every construction node is in exactly one template.

Each property entry and content item of a template node is exactly one of the following:

| What the source has | In the template |
| --- | --- |
| A construction node | A child template node at `(field, position)` |
| A literal whose value at the field's type is itself (Decision 5) | A static entry |
| Any other node in a single-valued field, or the whole body of a single-valued content field | A **value hole** |
| Any other node in a content list whose field admits many items, or on an element | An **items hole**, yielding zero or more items |
| A `$spread` entry | A **spread hole** (Decision 6) |
| A field left out whose default is a local literal at its own type | A static entry, from the default |
| Any other field left out that has a default | A **default hole** |

So `if`, `ifIs`, `for`, `forRange`, `call`, `namedCall`, `slot`, `envProvide`, `member` and `concat`
nodes all become holes. `RowView(...)` is an items hole, and `RowView`'s body is its own template.
An element written with `env.` attributes is wrapped in an `envProvide`, so it always starts a new
template under an items hole.

A text body bound to a `string` content field is one `concat` chain. It is one value hole, and its
static text runs are not visible to the template. Phase 1 accepts that, and the stats count it as a
hole. Splitting text into runs is a later refinement for phase 3's text updates.

### 4. Field addressing

A **field reference** is one cell:

- For a `record` or `unionCase`: the index into the referenced declaration's flattened field list,
  or the case's fields.
- For a `component`: the index into the declaration's prop list. A handler property sets bit 30 and
  indexes the emit list. The compiler applies the runtime's rule exactly: a property named
  `on<Emit>` for an emit the component declares is a handler, even when it could also name a prop.
- For an `element`: the index into the module's element shape for that tag.

An element shape is a tag followed by property names. The module has one shape per tag. The shapes
are in the order their tags are first used, and each shape's names are in the order they are first
used. "First" means the lowest node index, scanning each node's property list in order, then the
property lists of the binding bags spread into it, then `content` when the node has content items.
An element template node names its shape by index, so no lookup by tag string is needed. Bit 31 is
never set in a field reference, and `0xFFFFFFFF` stays `none`.

### 5. Static entries mean the field's value

A literal is a static entry only when its value at the field's declared type is the literal itself,
or a number at a `float32` field, so a consumer can use it without normalizing. Otherwise it is a
value hole. That covers:

- a literal at a `+` or `*` field, which normalization wraps in a list;
- `{}` at an optional field, which normalization omits;
- `{}` at a content position, which yields no item (Decision 7);
- any value on an update record, where `{}` means cleared;
- a float at an integer field;
- a literal under a constrained field that has a `check` node.

A constrained field counts as its base type: a literal bound to one is checked when the program
compiles (`check_constant_constraint`) and never gets a `check` node, so it is the field's value
once it has the base type. That includes each item of a many-valued content list: the
`value-constraints` spec already requires the check for sequence items, and the type checker now
makes it there too, where it used to leave `<M>{3}{9}</M>` at `(int where in 1..=8)+` to fail at
run time (review RF32). Only a value that is not a constant gets a `check` node, and that is
not a literal.

A number at a `float32` field is static, and a consumer reads it rounded to the nearest `float32`,
ties to even. The rounding is fixed and cheap, and it is what normalization does with a `float`
there. The compiler already writes a literal at a `float32` site at that width (`0.623` becomes
`0.6230000257492065`), so the rounding leaves compiled images unchanged; a consumer still applies
it, so the section does not rest on that. The one exception is an integral value that is not
exactly a `float32`, such as `16777217.0`, which normalization refuses rather than rounds: it stays
a hole, and the reader refuses it as a static at a local field.

An integer at a float field is static, because widening is unobservable. At a `float32` field that
already required it to be exactly a `float32`, and still does: an integer that is not is an
integral value normalization refuses, so rounding has nothing to add for integers. A constant union
case is a literal, written as its `unionCase` node. For a union in a linked module, the compiler decides
constness from the declaration it checked against, and the test suite confirms the decision against
the linked module.

### 6. Binding bags and spread holes

A `$spread` entry's bags are `element` nodes tagged `$bindings` under `if` and `ifIs` branches. They
are not construction nodes and belong to no template. The spread hole runs the existing bag
evaluation. A spread hole carries the list of the target's field references that any of its bags
can set, resolved against the target. The compiler knows the target when it builds the bag. An
element's shape includes the names its bags set. A handler property inside a bag sets bit 30 like
any other.

A field that a spread hole can set and that no plain property sets is **conditional**: the spread
wins when it sets the field, and the default applies otherwise. Such a field's default is always a
default hole with the conditional flag, never a static entry, so a consumer evaluates it only when
no bag set the field. A required field that only a spread sets is listed in the spread hole's
fields and has no entry of its own.

A spread hole's position is the index of its entry in the node's property list. That orders two
spreads on one node against each other and against plain properties, in written order.

### 7. Content

Content is the field the declaration marks as content, of any occurrence, or `content` on an
element. On an element or a many-valued content field, positions are source positions in the
node's content list, dense from `0`. They are not
value indices, because an items hole yields any number of items, `{}` included. How the items
become the field's value is today's rule (`bind_content`), which a consumer applies in this order:

1. No body (an empty content list) leaves the field to its default.
2. On an element, one item is bound as itself, several as a list, and none leaves the field absent.
3. On a record, union case or component, a field that admits many items binds a list, even for one
   item. A field of exactly one or `?` binds a single item as itself. A written body that produced
   nothing binds the empty value.

A single-valued content field's body is one entry at position `none`: a value hole, a static entry
or a child tnode (`<One><i /></One>`). A literal content item at a content position is one item, so
it is static, unlike a literal property value at a `+` field, which normalization wraps. The
exception is `{}`: placing an item splices an empty sequence away, so `<i>{true}{}{3}</i>` binds
`[true, 3]`. A `{}` content item is therefore an items hole that yields no item, and an empty
`array` static is allowed only at position `none`. Content supplied as an ordinary property is a
value hole or static entry like any other property.

### 8. Defaults

A defaulted field the construction leaves out is in the template, so the template describes the
complete record:

- **A local declaration's literal default** at its own type is a static entry holding the default's
  node. It is frozen at compile time, which is safe because the declaration and the construction
  are compiled together.
- **Any other default of a local declaration** is a default hole naming the default's node. It runs
  in the declaration's frame after the fields before it are bound, as normalization runs it.
- **A default of a declaration in a linked module** is always a default hole whose node is `none`.
  The runtime finds the default in the declaring module at link time, so the default a program gets
  is the one that module declares when linked, as today.

A field left out with no default is absent from the template, and so is any field an update record
leaves out, since an update record's normalization applies no default.

### 9. Layout

The section is two tables, each `count`, then `count + 1` cell offsets, then a pool. The template
table starts at the cell after the shape table's pool.

```
shape:     [str tag, [str...]]
template:  [decl, case?, handler?, root, [tnode...], [static...], [hole...], [[field...]...]]
tnode:     node, shape?, parent?, field?, position?, staticStart, staticCount, holeStart, holeCount
static:    field, position?, node
hole:      kind, tnode, field?, position?, node?, extra     kind 0 value · 1 items · 2 default · 3 spread
```

- `decl`, `case` and `handler` name the frame the template's holes run in: the declaration, the
  union case when the frame is a case's, and the `actionHandler` node when the template is in a
  handler body. `root` is tnode `0`'s node.
- Template nodes are fixed-width, 9 cells, in pre-order. Each one's static entries and holes are
  contiguous runs of the template's static and hole lists, so a runtime indexes tnode `k`, its
  statics and its holes in place.
- Statics are 3 cells, sorted by `(field, position)` within a tnode.
- Holes are 6 cells. Within a tnode, value, items and spread holes come in the order of their entries
  in the node's property and content lists, and default holes follow in field order.
- `extra` is a hole's flags for a default hole (bit 0: conditional). For a spread hole, it is the
  index into the template's last list, which holds each spread hole's field references.
- A default hole's `node` is `none` for a linked declaration's default. A spread hole's `field` is
  `none`, and its `position` is its property-list index.
- Templates are sorted by root node index, so a runtime finds a construction's template by binary
  search and its tnode by a per-template scan, or by an index it builds once.

### 10. What templates do not describe

`$type`, origins and the `$env` stamp an `envProvide` puts on component descriptors inside it are
not fields. They come from the node and from the hole around it, as today.

### 11. Validation

The Rust reader checks, when it opens an image:

- **Layout:** layouts and fixed widths, every index inside its table, templates strictly increasing
  by root, and `root` equal to tnode `0`'s node.
- **Tree:** each parent precedes its child, and a child's `(field, position)` matches the parent
  node's property or content entry that holds it.
- **Coverage:** every construction node is the node of exactly one tnode, and each tnode accounts for
  each property entry (matched by its index in the property list) and content item exactly once. A
  `unionCase` of a linked union is accepted as a tnode or a static entry, since constness is known
  only from the linked declaration.
- **Entries:** a field is never both static and a hole. Value and default holes are unique per
  field. Items holes appear only on many-valued content and element content, and static and child
  positions only there. A spread hole's position is a property-list index. Bit 30 appears only on
  component nodes.
- **Statics:** static nodes are `bool`, `string`, `number`, an empty `array` (at position `none`
  only), or a `unionCase`; for a local union it must be a constant case.
- **Order:** a tnode's statics are sorted by `(field, position)`; its value, items and spread holes
  follow the order of the entries they hold in the node's lists, and its default holes follow them
  in field order. No node is held by two entries of one tnode.
- **Shape of the tree:** tnodes are in pre-order; a root is not a property value or content item of
  another construction node; a value or items hole's node is not a local construction node, so a
  construction is never cut out of its parent's template.
- **Spread lists:** when the target is an element or a local declaration, a spread hole's field
  list is exactly the fields its bags set, each once, in the order the bags first set them.
- **Runs and frame:** static and hole runs lie inside the lists, without overlaps or gaps, and a
  hole's `tnode` matches its run. `shape` is present exactly on element tnodes and matches the tag.
  `case` and `handler` name a case of `decl` and an `actionHandler` node. A spread's field-list index
  is in range, a conditional default's field is in a spread's list on the same tnode (and a default
  for a field in that list is always conditional), and a `none`
  default node appears only for a linked declaration.
- **Defaults:** for a local declaration, every defaulted field the node leaves out has exactly one
  default entry, and its node is that field's declared default.
- **Field references:** element references are inside their shape, and local declaration
  references are inside the declaration's lists.

A section that fails is refused with `nx-ir-templates`. The checks that need a linked module
(Decision 2) run only in the test suite in phase 1. `decl`, `case` and `handler` ownership is not
checked, because nodes carry no owner: the expander compares each template's frame with the one the
runtime's own walk of the module finds. The corpus damage sweep is extended to the templates
section of the swept images.

The reader checks the section in place, over the image's cell tables: it decodes no table into a
model and no string, compares names as bytes, and is linear in the cells it reads, apart from
sorting each tnode's entries to match them with the node's (Implementation Note 9).

### 12. The expander: proof that nothing is lost

`nx-ir-runtime` gets a template expander under `#[cfg(test)]`, which is not part of any API. It
builds each construction from its template:

- static entries, used exactly as stored, as the field's final value: not normalized, and at a
  content position pushed as exactly one item;
- child tnodes;
- value, items and spread holes, evaluated by the existing evaluator in the template's frame;
- content bound by the rules of Decision 7;
- defaults through the existing default path, conditional ones only when no spread set the field.

It also runs the linked-module checks, and checks each template's `decl`, `case` and `handler`
against the frame it runs in. For every corpus entrypoint and component lifecycle, the expander's
value must equal ordinary evaluation's, including `$type`, the content rules and `$env` on
descriptors. Field order follows the node's property list, as ordinary evaluation does. Operation
counts are not compared.

Since statics are not normalized, a static entry that is not the field's final value makes the
expansion differ from evaluation. Seeded-fault tests prove the expander fails: each takes a corpus
or test image, changes one thing the reader accepts (a static normalization would wrap, a `{}`
static at an optional field, swapped linked field references, a hole naming another field, a
missing linked default hole, a wrong handler), and requires a disagreement. The corpus test prints
how many of the corpus's templates its runs reach, by module, since a template no run reaches is
compared by none.

### 13. Explain and stats

`nxlang ir explain` prints a *templates* block after the declarations. Each template is printed as a
tree, with static entries as `name=value`, holes as `name={hole k: kind @node}`, and conditional
defaults marked. `--stats` prints per-module totals: templates, template nodes, nodes per template
(mean and maximum), static entries, holes by kind, and spread holes' bags. Bags are not counted as
templates.

## Risks / Trade-offs

- **Image size.** A template costs a header, 9 cells per tnode, 3 per static and 6 per hole, plus
  offsets. As a rough estimate, the corpus images grow by about a third. The task list measures it
  on large-catalog and settings-screen. If that is too much for SDK users who never run UI, a later
  change can add an option to drop the section. This change always writes it.
- **Two descriptions of one construction.** The node table and the template can disagree if the
  extractor has a bug. Validation catches structural disagreement, and the expander catches semantic
  disagreement on the corpus.
- **Opaque text holes.** Text bound to a `string` content field is one hole, so the census and the
  stats undercount static text there.
- **Small templates.** Templates are 2–8 nodes in the examples, so per-template overhead matters in
  phase 3. The stats make this visible early.
- **Rust-only refusal of a malformed section** until phase 4 (Decision 2).

## Migration Plan

Nothing to migrate. The compiler starts writing the section, the corpus images are regenerated, and
existing readers skip it. Rolling back means not writing the section.

## Open Questions

None blocking.

## Implementation Notes

Where the implementation departs from the decisions above, and why:

1. **Update records get no default entries.** Normalizing an update record applies no default
   (`{}` means cleared, and a field left out stays left out), so a template of an update record has
   no default holes or default statics, and validation expects none. Decision 8 and the
   *complete record* requirement say so.
2. **A single-valued content field with several content items** (`<One>{a}{b}</One>`, which
   evaluation rejects at run time as too many items) uses positioned entries and items holes, like a
   many-valued field, because no single `none`-position entry can describe it. A one-item body
   keeps the single entry at position `none`. The type checker rejects every source form of it tried
   so far, so the branch is a defence for hand-built images; a test on a hand-built node exercises
   it.
3. **Statics that normalization would change are holes.** Besides the cases in Decision 5, an
   integral value that is not exactly a `float32` at a `float32` field, an integer outside an
   `int32` field's range, and a wide integer are value holes, since normalization refuses them.
   Every literal on an element stays static, because element properties are not normalized. Before
   the `float32` rule of Decision 5, a constrained field's literal was a hole too, since its type
   was not a primitive. That made 2,120 of the corpus's 2,986 holes `number` literals, nearly all
   at the constrained `float32` channels of `@nx/color`'s `color.nx` (596 holes in each of three
   copies) and `@nx/design`'s `tokens.nx` (110 holes in each of two). With the rule, the corpus's
   holes fall from 2,986 to 917 (value holes from 2,734 to 665) and its static entries rise from
   644 to 2,718, five of them in the `templates` program's new `swatch` and `ramp`; `color.nx` has
   596 static entries and no hole, and `tokens.nx` 112 static entries and 56 holes.
4. **The size budget excludes the section.** The corpus size budget (an image without debug section
   at most six times its source) is measured without the templates section; with it, two
   library programs (color-library 7.5x, math-library 6.0x) would exceed it. The `nx-ir-format`
   delta modifies the corpus requirement to say so and records the growth, which has no bound in
   phase 1: the stripped corpus, whose images without the section now total 455,368 bytes with the
   named-color and `float32` programs added, grows to 583,384 bytes (+28.1%), and
   `@nx/color/color.nx` from 26,740 to 44,648 (+67.0%). Before the `float32` rule of Decision 5,
   whose statics take 3 cells where a hole takes 6, the corpus grew from 446,908 to 599,548 (+34.2%)
   and `color.nx` to 51,800 (+93.7%); the 75 images those additions leave alone now grow from 442,944
   to 569,120 (+28.5%), where they grew to 593,660 (+34.0%). Most of the section is
   one-node templates (802 of the corpus's 862), which restate the node table. They are
   still written, because phase 3 needs every construction in exactly one template; phase 6
   (`fold-constructions-into-templates`) removes the duplication.
5. **Code placement.** Extraction lives in `crates/nx-codegen/src/ir_templates.rs`, called from
   `ir.rs` after the artifact is built, and the section's reader and validation in
   `crates/nx-ir/src/templates.rs`, called from `image.rs`, rather than inline in `ir.rs` and
   `image.rs`.
6. **The expander places only items holes' values** (`place`, which splices `{}` away); a static
   entry or child at a content position is exactly one item. It compares each expanded root with
   ordinary evaluation of the same node, as well as the final values, so a disagreement names the
   template that produced it.
7. **Explain** prints the *templates* block only when the module has templates, so the explanation
   of a module without constructions (the prelude) is unchanged. `--stats` prints the statistics in
   place of the explanation, for the image's own module, and also counts conditional defaults.
8. **The damage sweep's size limit** rises from 16 KiB to 20 KiB so that the same programs stay
   swept now that their images carry the section; the sweep asserts that each swept image has one
   and that some damaged templates cells are refused and some read as valid.
9. **The reader validates in place.** Decoding every table into `IrItem` lists made opening an
   image 7 to 14 times slower in these runs, even with no templates. The reader now reads the
   section and the tables it checks as cells, matches a tnode's entries to the node's through one
   sorted vector, reuses its buffers across templates and compares names as bytes. In release, 2,000 opens each, an image
   without the section against the same image with it:

   | Image | Without | Before | After |
   | --- | ---: | ---: | ---: |
   | question-flow `main.nx` (105 templates) | 22.4 µs | 248.0 µs (11.1x) | 60.2 µs (2.5x) |
   | large-catalog `input.nx` (13 templates) | 9.8 µs | 136.6 µs (14.0x) | 28.4 µs (3.0x) |
   | color-library `color.nx` (149 templates) | 19.3 µs | 238.3 µs (12.3x) | 78.5 µs (4.0x) |
   | large-catalog `catalog.nx` (0 templates) | 43.1 µs | 320.8 µs (7.4x) | 46.5 µs (1.1x) |

   What remains is proportional to the section, which is as large as the node table it describes.
