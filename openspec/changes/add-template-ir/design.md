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
- Nothing changes for any runtime, host or operation count. A test proves that templates plus holes
  rebuild exactly the values ordinary evaluation produces.

**Non-Goals:**

- Evaluating through templates, reactivity, the live tree and the change stream (phases 2–3).
- Type-level keys and keyed `for` (a separate language change before phase 3).
- A cost model in template terms. It arrives with the metered build in phase 3.
- The TypeScript runtime reading the section (phase 4).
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

### 3. Template trees and where they split

A **template** is a maximal tree of construction nodes in one frame, joined by property values and
content items that are themselves construction nodes. Its **root** is a construction node whose
parent is anything else: a declaration body, a `for` body, an `if` branch, a call argument, an
`envProvide` body, a list literal, a `let` value or a handler body.

Within the tree, each property and content item is exactly one of the following:

| What the source has | In the template |
| --- | --- |
| A construction node | A child template node, at `(field, position)` in its parent |
| A literal: `bool`, `string`, `number`, the empty value `{}`, or a constant union case | A static entry |
| Any other node in a single-valued property | A **value hole** |
| Any other node in a content list | An **items hole**, which yields zero or more items |
| A `$spread` entry | A **spread hole** |
| A field left out whose default is a literal | A static entry, taken from the default |
| A field left out whose default is anything else | A **default hole** |

So `if`, `ifIs`, `for`, `forRange`, `call`, `namedCall`, `slot`, `envProvide`, `member` and
`concat` chains all become holes. Splitting at calls matters: `RowView(...)` is an items hole, and
`RowView`'s body is its own template, instantiated by the call.

A constant union case is static because its value is its bare name. A union case with fields is a
construction. A literal under a constrained field is static only when the checker has proved it
(the emitter writes no `check` node for it). Otherwise the `check` node is a value hole.

### 4. Field addressing

A **field reference** is one cell:

- For a `record` or `unionCase`, the index into the referenced declaration's flattened field list
  (the case's fields for a union case). The declaration may be in a linked module, and the
  reference is checked when the module is linked.
- For a `component`, the index into the declaration's prop list. A handler property, `on<Emit>`,
  sets bit 30 and indexes the declaration's emit list.
- For an `element`, the index into the module's **element shape** for the tag: the tag, then the
  property names the module uses on that tag, in first-use order, with `content` among them when an
  element of that tag has content.

Bit 31 is never set, and `0xFFFFFFFF` stays `none`. The flattened declaration order is the order
the host schema in `add-change-stream` uses, so phase 2 needs no new numbering. Element shapes are
per module. Merging shapes across modules is a host-schema concern, left to phase 2.

### 5. The complete record

A template node lists a static entry or a hole for every field the construction sets, plus every
field it leaves out that has a default. A field with no default that the construction leaves out
is absent from the template, which is the same as today's value. Static entries are sorted by
`(field, position)`.

Content is not special. It is the list-valued field the declaration marks as content, or `content`
for an element. Its items are static entries, child template nodes and items holes at increasing
positions. A static item has a position. A single-valued field's entry has position `none`. When
the content field is built, the existing rule still applies: one item is bound as itself and
several as a list. The template keeps the item list, and the value keeps today's shape.

A default hole names the default node, and it runs in the declaration's frame after the fields
before it are bound, exactly as normalization runs it today. A default that reads the environment
is a default hole too, which is what lets phase 3 make it reactive.

### 6. Layout

The section is two tables in the shape every other table has: `count`, `count + 1` cell offsets,
then a pool.

```
element shapes:  [str tag, [str...]]
templates:       [decl, root, [tnode...], [hole...]]
  tnode:         [node, parent?, field?, position?, [[field, position?, node]...]]
  hole:          [kind, tnode, field, position?, node]
                 kind 0 value · 1 items · 2 default · 3 spread
```

`decl` is the declaration whose frame owns the template, so a runtime knows the slots a hole may
read. `root` is the root's node index. A template's tnodes are in pre-order, root first, so
`parent` is always an earlier tnode and is `none` only for the root. A hole's `field` is `none` for
a spread hole. Templates are sorted by root node index, so a runtime that reaches a construction
node while evaluating a hole finds its template by binary search.

### 7. Validation

The Rust reader (`NxIrImage::open`) checks:

- the layouts, with every index inside its table;
- that `parent` precedes its child;
- that every construction node in the node table is the `node` of exactly one tnode;
- that each tnode accounts for each property entry and content item of its construction exactly
  once;
- that positions within a list field are dense from `0`;
- that static entries are sorted and unique and their nodes are literal kinds;
- that element field references are inside their shape and declared ones are inside the
  declaration's lists when the declaration is local.

Field references into linked declarations are checked when the runtime links the module. A section
that fails is refused like any malformed table, with a diagnostic. The corpus damage tests already
sweep every cell of the small images, so they cover the new section.

### 8. The expander: proof that nothing is lost

`nx-ir-runtime` gets a test-only expander behind `#[cfg(test)]` (or a `template-check` feature for
the corpus harness). It builds each construction from its template: static entries, child tnodes,
then holes evaluated by the existing evaluator in the template's frame, and default holes through
the existing default path. For every corpus entrypoint and component lifecycle, the expander's value
must equal ordinary evaluation's, including `$type`, field order, the one-child content rule and
`$env` on descriptors. Operation counts are not compared, because the expander isn't a cost path.
The check guards the extraction for as long as the reactive runtime is being built.

### 9. Explain and stats

`nxlang ir explain` prints a *templates* block after the declarations. Each template is printed as
its tree, with static fields as `name=value` and holes as `name={hole k: <kind> @node}`.
`--stats` prints per-module totals: templates, template nodes, nodes per template (mean and
maximum), static entries, and holes by kind. The census numbers from the spike can then be
reproduced from any image without a special build.

## Risks / Trade-offs

- **Image size.** The section repeats structure the node table has. Static entries are three cells
  and holes five, so the corpus images should grow by roughly a quarter. The task list measures it
  on large-catalog and settings-screen. If it is too much for SDK users who never run UI, an SDK
  option can drop the section the way the debug section is dropped. That stays out of scope unless
  the numbers call for it.
- **Two descriptions of one construction.** The node table and the template can disagree if the
  extractor has a bug. Validation catches structural disagreement, and the expander catches
  semantic disagreement on the corpus.
- **Small templates.** Templates are 2–8 nodes in the examples, so per-template overhead matters in
  phase 3. The stats make this visible early.
- **Element shapes are per module.** A tag used in two modules has two shapes. Phase 2 has to merge
  them into one host schema, which is cheap, but it is a step.

## Migration Plan

Nothing to migrate. The compiler starts writing the section, the corpus images are regenerated, and
existing readers skip it. Rolling back means not writing the section.

## Open Questions

None blocking. Whether the SDKs drop the section by default is decided once its size is measured.
