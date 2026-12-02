## ADDED Requirements

### Requirement: The compiler emits a templates section that covers every construction
The compiler SHALL write a `templates` section, section kind `7`, in every NX IR image it emits,
from the CLI and the SDKs alike. A construction node SHALL be a `record`, `element` or `component`
node, or a `unionCase` node of a case that is not constant. Every construction node in the node
table SHALL be the node of exactly one template node in that section. The section SHALL
describe the node table and SHALL NOT replace or change any other section. It SHALL be
deterministic: the same program SHALL produce the same section bytes.

#### Scenario: Every construction belongs to one template node
- **WHEN** a module's node table holds twelve construction nodes
- **THEN** its templates section SHALL hold twelve template nodes, one per construction node

#### Scenario: Other sections are unchanged
- **WHEN** a program is compiled before and after this change
- **THEN** the string, type, constant, node, declaration, module and debug sections SHALL be
  byte-identical, except for strings that only the templates section names

### Requirement: A template is a tree of constructions that splits where structure becomes dynamic
A template SHALL be a maximal tree of construction nodes in one frame, joined by property values
and content items that are themselves construction nodes. Its root SHALL be a construction node
whose parent is not a construction node: a declaration body, a `for` or `forRange` body, an `if` or
`ifIs` branch, a call argument, an `envProvide` body, a list literal, a `let` value or a handler
body. Each property and content item of a template node SHALL be exactly one of these:

- a child template node, when it is a construction node;
- a static entry, when it is a `bool`, `string` or `number` literal, the empty value, or a constant
  union case;
- a value hole, when it is any other node in a single-valued property;
- an items hole, when it is any other node in a content list. The hole yields zero or more items;
- a spread hole, when it is a `$spread` entry.

#### Scenario: Literal properties are static
- **WHEN** `RowView` renders `<td class="col-md-1">{row.id}</td>`
- **THEN** the `td` template node SHALL hold `class` as a static entry
- **AND** its content SHALL hold one items hole whose node is the `row.id` member read

#### Scenario: A for splits the template
- **WHEN** `page` renders `<tbody> for row in rows { <RowView row={row} selected={row.id == selected} /> } </tbody>`
  inside a tree of `div`s
- **THEN** the `div`s, the `table` and the `tbody` SHALL be one template
- **AND** the `for` SHALL be an items hole in the `tbody`'s content

#### Scenario: An element-function call is a hole, and its body is its own template
- **WHEN** a `for` body calls `RowView(row, selected)`
- **THEN** the call SHALL be part of an items hole's expression, not a template node
- **AND** the `tr` at the top of `RowView`'s body SHALL be the root of its own template

#### Scenario: A conditional branch holds its own template
- **WHEN** a property is written `header={if wide { <Wide /> } else { <Narrow /> }}`
- **THEN** the property SHALL be a value hole whose node is the `if`
- **AND** `<Wide />` and `<Narrow />` SHALL each be the root of a template

#### Scenario: A constant union case is static and a case with fields is a construction
- **WHEN** one property is written `mode={ThemeMode.light}`, where `light` is a constant case, and
  another `state=<LoadState.loaded count={n} />`, a union case with a field
- **THEN** `mode` SHALL be a static entry
- **AND** `state` SHALL be a child template node with a value hole for `count`

### Requirement: Template fields are addressed by index
A field reference SHALL be one cell. For a `record` or `unionCase` node, it SHALL be the index into
the referenced declaration's flattened field list, or into the case's fields. For a `component`
node, it SHALL be the index into the declaration's prop list. A handler property, `on<Emit>`, SHALL
set bit 30 and index the declaration's emit list. For an `element` node, it SHALL be the index into
the module's element shape for the tag. An element shape SHALL list the tag, then the property
names the module uses on that tag in first-use order, with `content` among them when an element of
that tag has content. Bit 31 SHALL NOT be set in a field reference.

#### Scenario: A record field is addressed by its flattened position
- **WHEN** `abstract type Base = { id:int }` and `type Item extends Base = { label:string }`, and a
  body writes `<Item id={1} label={name} />`
- **THEN** `id` SHALL be field `0` and `label` field `1`

#### Scenario: Element properties share one shape per tag
- **WHEN** a module writes `<td class="a" />` and later `<td class="b" colspan={2} />`
- **THEN** the module SHALL have one `td` element shape listing `class`, then `colspan`
- **AND** both template nodes SHALL address `class` as field `0`

#### Scenario: A handler property addresses the emit list
- **WHEN** `component <Editor emits { Saved Cancelled } />` is declared and a parent writes
  `<Editor onCancelled=<State.Update open={false} /> />`
- **THEN** the handler property SHALL be a value hole whose field reference is `0x40000001`

#### Scenario: A field of a record in a linked module is checked at link time
- **WHEN** a template node constructs a record declared in another module
- **THEN** its field references SHALL index that declaration's flattened field list
- **AND** a runtime SHALL refuse the module at link time when an index is outside it

### Requirement: A template describes the complete record
A template node SHALL hold a static entry or a hole for every field its construction sets, and for
every field it leaves out that has a default. A field left out whose default is a literal SHALL be
a static entry holding the default's node. A field left out whose default is any other node SHALL
be a default hole, which runs in the declaration's frame after the fields before it are bound, as
normalization runs it. A field left out with no default SHALL be absent from the template. Content
SHALL be the list-valued field the declaration marks as content, or `content` for an element. Its
items SHALL be static entries, child template nodes and items holes at positions dense from `0` in
source order.

#### Scenario: A literal default becomes a static entry
- **WHEN** `type Button = { label:string size:int = 2 }` is constructed as `<Button label={text} />`
- **THEN** the template node SHALL hold `size` as a static entry holding the literal `2`

#### Scenario: A default that reads the environment is a default hole
- **WHEN** a component prop is declared `gap:float32 = env.space * 2` and an element leaves `gap` out
- **THEN** the template node SHALL hold `gap` as a default hole naming the default's node

#### Scenario: Content mixes static items, child nodes and holes in order
- **WHEN** an element's content is `"Total: "`, then `<b>{count}</b>`, then `if more { "…" }`
- **THEN** the content field SHALL hold a static entry at position `0`, a child template node at
  position `1` and an items hole at position `2`

### Requirement: The templates section has a fixed layout
The section SHALL hold two tables, each `count`, then `count + 1` cell offsets, then a pool of
cells, as the other tables are stored. The element shape table's entries SHALL be
`[str tag, [str...]]`. The template table's entries SHALL be `[decl, root, [tnode...], [hole...]]`:
the declaration whose frame owns the template, the root's node index, the template nodes in
pre-order with the root first, and the holes. A template node SHALL be
`[node, parent?, field?, position?, [[field, position?, node]...]]`. `parent`, `field` and
`position` SHALL be `none` for the root. The static entries SHALL be sorted by field, then
position, with `none` positions for single-valued fields. A hole SHALL be
`[kind, tnode, field?, position?, node]`, where kind `0` is a value hole, `1` an items hole, `2` a
default hole and `3` a spread hole. `field` SHALL be `none` only for a spread hole, and `position`
SHALL be present only for an items hole. Templates SHALL be sorted by root node index.

#### Scenario: A runtime finds a construction's template by binary search
- **WHEN** a runtime evaluating a hole reaches construction node `n`
- **THEN** it SHALL be able to find the template whose root is `n` by binary search over the
  template table

#### Scenario: A parent precedes its children
- **WHEN** a template node's parent is template node `p`
- **THEN** `p` SHALL be an earlier template node of the same template

### Requirement: A reader validates the templates section
When an image has a templates section, the Rust IR reader SHALL validate it before it answers any
question about the image:

- every index SHALL be inside the table it names;
- every parent SHALL precede its child;
- every construction node SHALL be the node of exactly one template node;
- each template node SHALL account for each property entry and content item of its construction
  exactly once;
- positions within a list field SHALL be dense from `0`;
- static entries SHALL be sorted and unique, and their nodes SHALL be literal kinds;
- element field references SHALL be inside their shape, and references to a local declaration
  SHALL be inside its lists.

A section that fails any check SHALL be refused with a diagnostic, as a malformed table is. A
runtime SHALL check field references into linked declarations when it links the module. A reader
that does not use templates SHALL keep skipping the section.

#### Scenario: A construction left out of the section is refused
- **WHEN** an image's templates section omits one construction node of the node table
- **THEN** the reader SHALL refuse the image with a diagnostic naming the node

#### Scenario: A damaged section is refused, never misread
- **WHEN** the corpus damage tests overwrite any cell of the templates section
- **THEN** the reader SHALL refuse the image or read it as valid
- **AND** SHALL NOT fail in any other way

#### Scenario: The TypeScript runtime skips the section
- **WHEN** the TypeScript runtime prepares an image with a templates section
- **THEN** it SHALL prepare and evaluate the module as it does without the section

### Requirement: Explain prints the templates and their statistics
`nxlang ir explain` SHALL print a templates block after the declarations. It SHALL print each
template as its tree, with static entries as `name=value` and holes as `name={hole k: kind @node}`.
`nxlang ir explain --stats` SHALL print, for each module, the number of templates and template
nodes, the mean and maximum number of nodes per template, the number of static entries, and the
number of holes of each kind.

#### Scenario: A template prints as a tree
- **WHEN** a user runs `nxlang ir explain` on the image of `RowView`
- **THEN** the output SHALL print the `tr` template with `class={hole 0: value @n}` on the `tr`
  and `class="col-md-1"` on the first `td`

#### Scenario: Statistics reproduce the static census
- **WHEN** a user runs `nxlang ir explain --stats` on the large-catalog image
- **THEN** the output SHALL report its templates, template nodes, static entries and holes by kind

### Requirement: Templates rebuild the values ordinary evaluation produces
The Rust IR runtime's test suite SHALL include a template expander, which is not part of any
evaluation API. It SHALL build each construction from its template: static entries, child template
nodes, and holes evaluated by the existing evaluator in the template's frame, with default holes
through the existing default path. For every conformance corpus entrypoint and component lifecycle,
the expander's value SHALL equal ordinary evaluation's value, including `$type`, field order, the
one-item content rule and `$env` on component descriptors.

#### Scenario: The corpus expands to the same values
- **WHEN** the Rust runtime's tests run the expander over every corpus program
- **THEN** every entrypoint result and every lifecycle render SHALL equal ordinary evaluation's

#### Scenario: One content item is bound as itself
- **WHEN** the expander builds `<h1>"NX rows"</h1>`
- **THEN** the `h1`'s `content` field SHALL be the string itself, not a one-item list

### Requirement: Templates change no runtime behavior or operation count
Emitting the templates section SHALL NOT change the value, diagnostics, origins or operation counts
of any evaluation in either IR runtime. The corpus SHALL record the same values and operation
counts with the section as without it.

#### Scenario: Corpus counts are unchanged
- **WHEN** the corpus images are regenerated with the templates section
- **THEN** every recorded value and operation count SHALL be unchanged
