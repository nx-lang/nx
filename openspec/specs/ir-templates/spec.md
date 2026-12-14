# ir-templates Specification

## Purpose
Describes the NX IR templates section: the compiler's split of every construction into templates of static
entries and holes, the section's layout, its validation when an image opens, and the test-only expander that
proves templates rebuild every value.
## Requirements
### Requirement: The compiler emits a templates section that covers every construction
The compiler SHALL write a `templates` section, section kind `7`, in every NX IR image it emits,
from the CLI and the SDKs alike. A construction node SHALL be a `record`, `component` or `element`
node, or a `unionCase` node of a case that is not constant. An `element` node tagged `$bindings` is
a binding bag and SHALL NOT be a construction node. Every construction node in the node table SHALL
be the node of exactly one template node. The section SHALL describe the node table and SHALL NOT
change any other section, except that a string only the templates section names SHALL be appended
after every string the other sections name. The section SHALL be deterministic: the same program
SHALL produce the same bytes.

#### Scenario: Every construction belongs to one template node
- **WHEN** a module's node table holds twelve construction nodes and two binding bags
- **THEN** its templates section SHALL hold twelve template nodes, one per construction node

#### Scenario: Other sections keep their indices
- **WHEN** a program is compiled before and after this change
- **THEN** the type, constant, node, declaration, module and debug sections SHALL be byte-identical
- **AND** the string table SHALL differ only by strings appended at its end

### Requirement: A template is a tree of constructions that splits where structure becomes dynamic
A template SHALL be a tree of construction nodes in which each child is a property value or content
item of its parent. Its root SHALL be a construction node that is not a property value or content
item of another construction node. Each property entry and content item of a template node SHALL be
exactly one of these:

- a child template node, when it is a construction node;
- a static entry, when it is a literal whose value at the field's type is the literal itself, or
  a number at a `float32` field, whose value there is the literal rounded to the nearest `float32`;
- a value hole, when it is any other node in a single-valued field, or the whole body of a
  single-valued content field;
- an items hole, when it is any other node in the content list of an element or of a content field
  that admits many items, or `{}` there, which yields no item. The hole yields zero or more items;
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

#### Scenario: Text bound to a string content field is one value hole
- **WHEN** `type Card = { title:string content body:string }` is written
  `<Card title="t">Hello {name} and {n}</Card>`
- **THEN** `body` SHALL be one value hole whose node is the `concat` chain

### Requirement: A static entry is the field's value
A literal SHALL be a static entry only when its value at the field's declared type is the literal
itself, or a number at a `float32` field, so a consumer can use it without normalizing. A
constrained field SHALL count as its base type: a literal bound to it is checked when the program
compiles and has no `check` node. A consumer SHALL read a `number` static entry at a field whose
type or item type is `float32`, constrained or not, as the literal rounded to the nearest
`float32`, ties to even, and any other static entry as the literal. The compiler writes a literal
at a `float32` site already rounded, so the rounding leaves its output unchanged, and a consumer
SHALL still apply it. A literal property value at a `+` or `*` field, `{}` at an optional field, any
value on an update record, a float at an integer field, a literal whose value at the field's type
differs from it (an integral value that is not exactly a `float32` at a `float32` field, which
normalization refuses rather than rounds, an integer outside an `int32` field's range, a wide
integer), and a literal with a `check` node SHALL be value holes. A literal content item at a content position (on an element, a
content field that admits many items, or a body of more than one item) is exactly one item, so it
SHALL be a static entry, except `{}`, which yields no item, since placing an item splices an empty
sequence away: `{}` at a content position SHALL be an items hole. An integer at a float field SHALL
be static, and a consumer SHALL compare it with evaluation's value by number, since a runtime may
carry it as a float. A static entry's node SHALL be a `bool`, `string` or `number` literal, an
empty `array` at position `none`, or a `unionCase` node of a constant case.

#### Scenario: A decimal at a float32 field is static and read rounded
- **WHEN** `type Swatch = { l:float32 where in 0.0..=1.0 c:float32 }` is written
  `<Swatch l=0.623 c=0.1 />`
- **THEN** `l` and `c` SHALL be static entries
- **AND** a consumer SHALL read `l` as `0.6230000257492065` and `c` as `0.10000000149011612`, the
  literals rounded to the nearest `float32`, which is what evaluation gives

#### Scenario: A literal that normalization wraps is a hole
- **WHEN** `type Tags = { many:int+ }` is written `<Tags many=3 />`
- **THEN** `many` SHALL be a value hole

#### Scenario: Update record fields are holes
- **WHEN** a handler writes `<State.Update open={false} note={} />`
- **THEN** `open` and `note` SHALL both be value holes

#### Scenario: A `{}` content item is an items hole
- **WHEN** an element is written `<i>{true}{}{3}</i>`
- **THEN** `content[0]` and `content[2]` SHALL be static entries and `content[1]` an items hole
- **AND** evaluation, which binds `content` to `[true, 3]`, SHALL be what a consumer gets by placing
  each static entry as one item and the hole's value as the items it yields

### Requirement: Template fields are addressed by index
A field reference SHALL be one cell. For a `record` or `unionCase` node, it SHALL be the index into
the referenced declaration's flattened field list, or into the case's fields. For a `component`
node, it SHALL be the index into the declaration's prop list. A property named `on<Emit>` for an
emit the component declares SHALL be a handler property, set bit 30 and index the declaration's emit
list, as the runtime decides. For an `element` node, it SHALL be the index into the module's element
shape for its tag. The module SHALL have one element shape per tag, listing the tag and then the
property names used on that tag. Shapes SHALL be in the order their tags are first used, and names
in the order they are first used. First use SHALL mean the lowest node index, scanning each node's
property list in order, then the property lists of the binding bags spread into it, then `content`
when the node has content items. Bit 31 SHALL NOT be set in a field reference.

#### Scenario: A record field is addressed by its flattened position
- **WHEN** `abstract type Base = { id:int }` and `type Item extends Base = { label:string }`, and a
  body writes `<Item id={1} label={name} />`
- **THEN** `id` SHALL be field `0` and `label` field `1`

#### Scenario: Element properties share one shape per tag
- **WHEN** a module writes `<td class="a" />` and later `<td class="b" colspan={2} />`
- **THEN** the module SHALL have one `td` element shape listing `class`, then `colspan`
- **AND** both template nodes SHALL address `class` as field `0`

#### Scenario: A property set only through a bag is in the shape
- **WHEN** a module's only `td` is written `<td if selected { class="danger" } />`
- **THEN** the `td` element shape SHALL list `class`

#### Scenario: A handler property addresses the emit list
- **WHEN** `action Saved = { }`, `action Cancelled = { }`,
  `external component <Editor emits { Saved Cancelled } />`, and a component with state
  `open:boolean = true` renders `<Editor onCancelled=<State.Update open={false} /> />`
- **THEN** the handler property SHALL be a value hole whose field reference is `0x40000001`

### Requirement: A spread hole names the fields its bags can set
A spread hole SHALL hold the list of the target's field references that any of its binding bags can
set, resolved against the target, and its position SHALL be the index of its entry in the node's
property list. Binding bags SHALL NOT be template nodes. A field that a spread hole can set and no
plain property sets SHALL be conditional: when the node's spread sets it, that value SHALL win, and
otherwise its default SHALL apply. A conditional field's default SHALL be a default hole with the
conditional flag, never a static entry. A field that only a spread can set and that has no default
SHALL have no entry beyond the spread hole's field list.

#### Scenario: A spread wins over a default
- **WHEN** `type Item = { label:string size:int = 2 }` is written `<Item label="a" if more { size=5 } />`
- **THEN** the template node SHALL hold a spread hole whose fields list `size`
- **AND** `size` SHALL be a conditional default hole, not a static entry

#### Scenario: Two spreads keep written order
- **WHEN** an element is written `<td if a { class="x" } colspan=2 if b { title="y" } />`
- **THEN** the two spread holes SHALL have positions `0` and `2`

### Requirement: A template describes the complete record
A template node SHALL hold an entry for every field its construction sets, and for every field it
leaves out that has a default. A left-out field of a local declaration whose default is a literal at
its own type SHALL be a static entry holding the default's node. Any other default of a local
declaration SHALL be a default hole naming the default's node, which runs in the declaration's frame
after the fields before it are bound. A default of a declaration in a linked module SHALL be a
default hole whose node is `none`, which a runtime resolves in the declaring module when it links.
A field left out with no default SHALL be absent from the template, and so SHALL a field an update
record leaves out, since normalization of an update record applies no default.

#### Scenario: A literal default becomes a static entry
- **WHEN** `type Button = { label:string size:int = 2 }` is constructed as `<Button label={text} />`
- **THEN** the template node SHALL hold `size` as a static entry holding the literal `2`

#### Scenario: A literal default at a float32 field is static
- **WHEN** `type Swatch = { l:float32 alpha:float32 where in 0.0..=1.0 = 0.7 }` is constructed as
  `<Swatch l={x} />`
- **THEN** the template node SHALL hold `alpha` as a static entry, which a consumer reads as
  `0.699999988079071`

#### Scenario: A default that reads the environment is a default hole
- **WHEN** a component prop is declared `gap:float32 = {env.space * 2}` and a construction of the
  component leaves `gap` out
- **THEN** the template node SHALL hold `gap` as a default hole naming the default's node

#### Scenario: A linked declaration's default is resolved at link time
- **WHEN** module `app` constructs record `Button` with only `label` set, where `Button` is declared
  in an imported module as `type Button = { label:string size:int = 2 }`
- **THEN** `size` SHALL be a default hole whose node is `none`

### Requirement: Content follows the node's content list and today's binding rules
Content SHALL be the field the declaration marks as content, of any occurrence, or `content` on an
element. On an element, a content field that admits many items, or a body of more than one item, the
content SHALL be entries at source positions dense from `0` in the node's content list, with items
holes for its other nodes. A single-valued content field's one-item body
SHALL be one entry at position `none`: a static entry, a child template node or a value hole. A consumer SHALL bind content as evaluation does: with no content items the
field is left to its default; on an element one item binds as itself, several as a list and none
leaves the field absent; on a record, union case or component, a field that admits many items binds
a list even for one item, a field of exactly one or `?` binds one item as itself, and a written body
that produced nothing binds the empty value. Content supplied as a property SHALL be an ordinary
property entry.

#### Scenario: Content mixes static items, child nodes and holes in order
- **WHEN** an element's content is `{"Total: "}`, then `<b>{count}</b>`, then
  `if more { <i>more</i> }`
- **THEN** the content field SHALL hold a static entry at position `0`, a child template node at
  position `1` and an items hole at position `2`

#### Scenario: One item on a many-valued content field is a list
- **WHEN** `type Panel = { content kids?:object+ }` is written `<Panel>{n}</Panel>`
- **THEN** the expander SHALL bind `kids` as a one-item list

### Requirement: The templates section has a fixed layout
The section SHALL hold two tables, each `count`, then `count + 1` cell offsets, then a pool. The
template table SHALL start at the cell after the shape table's pool. A shape SHALL be
`[str tag, [str...]]`. A template SHALL be
`[decl, case?, handler?, root, [tnode...], [static...], [hole...], [[field...]...]]`. `decl`,
`case` and `handler` SHALL name the frame the template's holes run in: the declaration, the union
case when the frame is a case's, and the `actionHandler` node when the template is in a handler
body. `root` SHALL be tnode `0`'s node. A tnode SHALL be the 9 cells `node, shape?, parent?, field?,
position?, staticStart, staticCount, holeStart, holeCount`, in pre-order, with `shape` present only
for an element, `parent` and `field` `none` only for the root, and `position` present only for a
child in an element's content or a many-valued content field. A static entry SHALL
be the 3 cells `field, position?, node`, sorted by field then position within its tnode. A hole SHALL
be the 6 cells `kind, tnode, field?, position?, node?, extra`, where kind `0` is a value hole, `1`
an items hole, `2` a default hole and `3` a spread hole. Within a tnode, value, items and spread
holes SHALL follow the order of their entries in the node's property and content lists, and default
holes SHALL follow in field order. `extra` SHALL be the conditional flag of a default hole; for
a spread hole, the index of its field list in the template's last list; and for a value or items
hole, its marks: bit 0 *scalar* and bit 1 *alias*, as "The compiler marks scalar holes and alias
props" defines, with every other bit `0`. Templates SHALL be sorted
by root node index.

#### Scenario: A runtime indexes a template in place
- **WHEN** a runtime needs tnode `k` of a template, and its static entries and holes
- **THEN** it SHALL read them at fixed offsets without decoding tnodes `0` to `k − 1`

#### Scenario: A runtime finds a construction's template by binary search
- **WHEN** a runtime evaluating a hole reaches construction node `n`, a template root
- **THEN** it SHALL be able to find the template whose root is `n` by binary search

### Requirement: A reader validates the templates section
When an image has a templates section, the Rust IR reader and the TypeScript runtime's reader SHALL
each validate it before answering any question about the image, and SHALL refuse a section that
fails with the diagnostic `nx-ir-templates`. It SHALL check:

- layouts and fixed widths, every index inside its table, templates strictly increasing by root,
  and `root` equal to tnode `0`'s node;
- that each parent precedes its child, and a child's `(field, position)` matches the parent node's
  entry that holds it;
- that every construction node is the node of exactly one tnode, and each tnode accounts for each
  property entry, matched by its index in the property list, and each content item exactly once. A
  `unionCase` node of a linked union SHALL be accepted either as a tnode or as a static entry;
- that a field is never both static and a hole, value and default holes are unique per field, items
  holes appear only on a many-valued content field, an element's content or a body of more than one
  item, a static or child position appears only there, a spread hole's position is a property-list
  index, and bit 30 appears only on component nodes;
- that static nodes are of the kinds a static entry allows, an empty `array` only at position
  `none`, and a `unionCase` node of a local union names a constant case;
- that a `number` static entry at a local declaration's field whose type or item type is `float32`,
  constrained or not, holds a value normalization takes there: an `int` or `float` constant that is
  not an integral value inexact as a `float32`;
- that a tnode's static entries are sorted by field, then position; that its value, items and
  spread holes follow the order of the entries they hold in the node's property and content lists,
  and its default holes follow them in field order; and that no node is held by two of its entries;
- that template nodes are in pre-order, a template's root is not a property value or content item
  of another construction node, and a value or items hole's node is not a local construction node;
- that a spread hole's field list, when the target is an element or a local declaration, is the
  fields its bags set, each once, in the order the bags first set them;
- that each tnode's static and hole runs lie inside the template's lists, do not overlap and leave
  no gaps, and each hole's `tnode` cell names the tnode whose run holds it;
- that `shape` is present exactly on element tnodes and names the shape of the node's tag, `case`
  names a case of `decl` when present, and `handler` names an `actionHandler` node when present;
- that a spread hole's field-list index is in range, a conditional default hole's field is in the
  field list of a spread hole on the same tnode, and a default entry for a field in such a list is a
  conditional default hole;
- that a default hole's node is `none` only for a linked declaration;
- that a value or items hole's `extra` sets no bit but the two marks; that the scalar mark appears
  only on a hole of an element tnode whose field no spread hole's field list names, on a value hole
  only when its field is single-valued and no other hole on the tnode sets it, and on an
  items hole only when its node is not an `if`, `ifIs`, `for`, `forRange`, `array` or `envProvide`;
  that the alias mark appears only on a value hole of an authored component tnode whose node reads
  a parameter, loop item, loop index, prop or state field and nothing else, and whose field no
  spread hole's field list and no other hole on the tnode sets; and that the module lists
  `template-marks-v1` exactly when some hole carries a mark;
- that for a local declaration every defaulted field the node leaves out has exactly one default
  entry, and its node is that field's declared default;
- that element references are inside their shape and local declaration references are inside the
  declaration's lists.

The reader SHALL read the section and the tables it checks in place, decoding no table into a model
and no string, and SHALL take time linear in the cells it reads, or `n log n` where it matches a
tnode's entries to the node's, so that an image a stranger supplies cannot make opening it
quadratic.

What a template assumes about a declaration in a linked module SHALL be checked when either IR runtime
links a program, and a template that fails SHALL make linking fail with `nx-ir-templates-link`,
naming the module, the template and the declaration: the field references into it, the constness of its union
cases, whether a literal is the field's value at the field's type, which field is its content field
and whether that field admits many items, which fields have a default, and its emits, and for
each alias mark, that the declared type of the read's source is the prop's declared type, as "The
compiler marks scalar holes and alias props" defines, and that the read's slot has one binder in the
declaration: a leading slot no node binds, or the slot of one `for`, `forRange` or handler node.

The malformed sections the Rust tests refuse SHALL be kept as image files under
`specs/ir-templates/refused/`, with a `refused.json` naming each file's expected diagnostic, written
by a Rust test under `NX_UPDATE_CORPUS=1` and checked unchanged otherwise, and both readers SHALL
refuse every one with that diagnostic. Link refusals SHALL be kept as pairs under
`specs/ir-templates/refused/link/`, a module and the revision of a library it is linked against
with the version check off, and both runtimes SHALL fail linking each pair with
`nx-ir-templates-link`.

#### Scenario: A construction left out of the section is refused
- **WHEN** an image's templates section omits one construction node of the node table
- **THEN** both readers SHALL refuse the image with `nx-ir-templates`, naming the node

#### Scenario: A `{}` static at a content position is refused
- **WHEN** an image's template holds a static entry whose node is an empty `array` at a content
  position
- **THEN** both readers SHALL refuse the image with `nx-ir-templates`

#### Scenario: A static number a float32 field refuses is refused
- **WHEN** an image's static entry at a local `float32` field holds the constant `16777217.0`
- **THEN** both readers SHALL refuse the image with `nx-ir-templates`
- **AND** SHALL accept the same entry holding `0.623`, which a consumer rounds

#### Scenario: Entries out of order are refused
- **WHEN** two static entries of a tnode are swapped, or a default hole is moved before a value hole
- **THEN** both readers SHALL refuse the image with `nx-ir-templates`

#### Scenario: A damaged section is refused, never misread
- **WHEN** the corpus damage sweep overwrites any cell of a swept image's templates section
- **THEN** the reader SHALL refuse the image or read it as valid
- **AND** SHALL NOT fail in any other way

#### Scenario: A template compiled against another revision of a linked module is refused
- **WHEN** module `app` was compiled against a `lib` whose `Button` has `size:int = 2`, and is linked
  with `allow_version_mismatch` against a `lib` whose `Button` has no default for `size`
- **THEN** linking SHALL fail with `nx-ir-templates-link`, naming `app`, the template and `Button`

#### Scenario: The TypeScript runtime refuses a section the Rust reader refuses
- **WHEN** the TypeScript runtime prepares any image under `specs/ir-templates/refused/` outside
  `link/`
- **THEN** `prepareNxIrModule` SHALL throw `NxIrRuntimeError` with the diagnostic `refused.json` names
- **AND** `tryPrepareNxIrModule` SHALL return the same diagnostic as a result

#### Scenario: Both runtimes refuse each link pair
- **WHEN** either runtime links a pair under `specs/ir-templates/refused/link/` with the version
  check off
- **THEN** linking SHALL fail with `nx-ir-templates-link`, naming the module, the template and the
  declaration

### Requirement: Explain prints the templates and their statistics
`nxlang ir explain` SHALL print a templates block after the declarations, each template as a tree
with static entries as `name=value`, holes as `name={hole k: kind @node}` with `scalar` or `alias` after the kind when the hole
carries that mark, and conditional defaults marked. `nxlang ir explain --stats` SHALL print, for each module, the number of templates and
template nodes, the mean and maximum number of nodes per template, the number of static entries,
the number of holes of each kind, and the number of binding bags under spread holes. Binding bags
SHALL NOT be counted as templates.

#### Scenario: A template prints as a tree
- **WHEN** a user runs `nxlang ir explain` on the image of `RowView`
- **THEN** the output SHALL print the `tr` template with `class={hole 0: value scalar @n}` on the
  `tr` and `class="col-md-1"` on the first `td`

#### Scenario: Statistics reproduce the static census
- **WHEN** a user runs `nxlang ir explain --stats` on the large-catalog image
- **THEN** the output SHALL report its templates, template nodes, static entries and holes by kind

### Requirement: Templates rebuild the values ordinary evaluation produces
The Rust IR runtime's test suite SHALL include a template expander under `#[cfg(test)]`, which is
not part of any API. It SHALL build each construction from its template: child template nodes,
value, items and spread holes evaluated by the existing evaluator in the template's frame, content
bound by the content rules, and defaults through the existing default path, with a conditional
default only when no spread set the field. It SHALL use each static entry exactly as stored, as the
field's final value: the literal's value, not normalized, except that a number at a `float32` field
is rounded to the nearest `float32` as every consumer reads it, and at a content position exactly
one item of the list at the item's place, an integer standing for a float of the same value. It SHALL
also check what a template assumes about a linked declaration, and each template's frame: its
declaration against the running one, and its union case and handler against the ones the runtime's
own walk of the module finds. For every conformance corpus entrypoint and component lifecycle, the
expander's value SHALL equal ordinary evaluation's, including `$type`, field order as the node's
property list gives it, the content rules and `$env` on component descriptors. The corpus test
SHALL report how many of the corpus's templates its runs reach, by module, since a template no run
reaches is compared by none. The test suite SHALL show that the expander fails: a section the
reader accepts with a static entry that normalization would change, a `float32` static the expander
does not round, or a wrong hole, SHALL make the expander report a disagreement.

#### Scenario: The corpus expands to the same values
- **WHEN** the Rust runtime's tests run the expander over every corpus program
- **THEN** every entrypoint result and every lifecycle render SHALL equal ordinary evaluation's

#### Scenario: One element content item is bound as itself
- **WHEN** the expander builds `<h1>{"NX rows"}</h1>`
- **THEN** the `h1`'s `content` field SHALL be the string itself, not a one-item list

#### Scenario: A static entry normalization would change is found
- **WHEN** the value hole of `<Tags many=3 />`, at an `int+` field, is made a static entry in an
  image the reader accepts
- **THEN** the expander SHALL report that the template expands to `3` where evaluation gives `[3]`

#### Scenario: A float32 static is read rounded, and found when it is not
- **WHEN** the static entries of the `templates` corpus program's `swatch` and `ramp` are made to hold
  the decimals the source wrote, `0.623` among them, in place of their `float32` values, in an image
  the reader accepts
- **THEN** the expander SHALL give the recorded values with no disagreement
- **AND** an expander that does not round them SHALL report a disagreement

#### Scenario: A wrong hole is found
- **WHEN** a value hole of a construction of a linked declaration names another field, in an image
  the reader accepts
- **THEN** the expander SHALL report a disagreement naming the field

#### Scenario: A two-module default comes from the declaring module
- **WHEN** the expander builds the `two-module` corpus program's constructions of the linked module's
  records
- **THEN** each default hole whose node is `none` SHALL evaluate the declaring module's default

### Requirement: Templates change no runtime behavior or operation count for a well-formed image
Emitting the templates section SHALL NOT change the value, diagnostics, origins or operation counts
of any evaluation of a well-formed image in either IR runtime. The corpus SHALL record the same
values and operation counts with the section as without it. A malformed templates section SHALL be
refused by both IR runtimes.

#### Scenario: Corpus counts are unchanged
- **WHEN** the corpus images are regenerated with the templates section
- **THEN** every recorded value and operation count SHALL be unchanged

### Requirement: An `envContent` node is a hole
An `envContent` node SHALL never be a construction node. In a template it SHALL be an items hole when
it is a content item of a field that admits many items, and a value hole when it is the whole body of
a single-valued content field or the value of a property. Its body, which is a construction node,
SHALL be the root of a template of its own. A consumer that rebuilds a value from templates SHALL
yield, for such a hole, the markup formula that evaluating the node gives, and SHALL NOT instantiate
the template beneath it until the formula is run.

#### Scenario: Deferred markup splits the template
- **WHEN** a component's body renders `<main><Box><b>{env.mode}</b></Box></main>`, where `Box` is an
  authored component
- **THEN** the `main` and `Box` template nodes SHALL be one template, and `Box`'s content SHALL hold
  one items hole whose node is the `envContent` node
- **AND** the `b` SHALL be the root of a template of its own

### Requirement: One helper says what a node constructs
The format crate SHALL provide one resolver that says, for a construction node of a module, what it
constructs and how its fields are addressed: the declaration or the element tag and shape, the union
case and whether it is constant, the flattened field list or prop list, the emit a handler property
names, the content field and whether it admits many items, which fields have a default, and whether a
literal is a field's value at its type. The compiler's template extractor, the reader's validation,
`ir explain`, the stream-template derivation of `value-stream`, the test expander and the Rust
runtime's engine SHALL all use it, and none SHALL keep a copy of its rules. The resolver SHALL be
written once over a small interface that answers what it asks of a module (a node's operands, a
declaration's fields, props, emits and defaults, a union's cases), which the image's cells implement
for every consumer that reads an image and the compiler's model implements for the extractor, whose
module is not yet an image and whose linked declarations come from the checked program.
The link-time checks SHALL be the resolver's answers for the linked module compared with the
template's.

An `envContent` node (kind `33`, behind `environment-v4`) constructs nothing. The resolver SHALL
answer for it as for any node that is no construction, and every consumer SHALL take it as the
format defines it: a hole's node whose body is the root of a template of its own ("An `envContent`
node is a hole"). The reader's validation and the link-time checks SHALL accept it under that rule,
the stream-template derivation SHALL derive its body's template like any other, and the engine SHALL
yield the fragment of that template where the node is evaluated, with no computation for the node
itself.

#### Scenario: A rule changed in one place changes every consumer
- **WHEN** one table-driven test runs a set of fixture modules through the resolver over the
  compiler's model and over the same modules' images
- **THEN** both SHALL give the same answer for every construction node and field
- **AND** a search of the six consumers SHALL find no other code that reads a construction's
  declaration, content field or defaults

#### Scenario: Deferred markup resolves alike in every consumer
- **WHEN** the table-driven test runs a fixture module, and the `environment-placed-content` corpus
  program, whose markup is wrapped in `envContent` nodes
- **THEN** the resolver SHALL give the same answers over the compiler's model, the images and their
  decoded models, and a session over the images SHALL start

#### Scenario: The image is unchanged
- **WHEN** the corpus images are regenerated after the consumers move to the resolver
- **THEN** every image SHALL be byte-identical

### Requirement: The compiler marks scalar holes and alias props
The compiler SHALL set two marks in a value or items hole's `extra` cell, and SHALL set none where it
has no static type for what a mark claims:

- bit 0, *scalar*, on a hole of an element tnode (one with a `shape`) whose field no spread sets, and
  for a value hole that no other hole on the tnode sets: on a value hole of a single-valued field, when the
  static type of the hole's node is one primitive or one constant union case, optional or not; on an
  items hole, when the node is not an `if`, `ifIs`, `for`, `forRange`, `array` or `envProvide` and
  its static type is exactly one primitive or constant union case, never optional and never a
  sequence. Such a value is never placed content, and a change of it is one `SET` or one `LIST_SET`;
- bit 1, *alias*, on a value hole of an authored component tnode whose field no spread and no other
  hole on the tnode sets: when the node is a bare read of a parameter, prop or state field, or of
  the item or index of a `for` whose iterable is such a read or a member path from one, and the
  declared type of that source (the parameter's, prop's or state field's; for a loop item, the item
  type of that read's declared type or of the declared field the member path ends at; `int` for an
  index) is the prop's declared type.

A scalar mark SHALL have no effect, and its check SHALL NOT run, where no template instance is built
for its tnode (a forced fragment, or an element under a record evaluated whole). A mark is the
compiler's claim, and an image may come from a stranger. The alias claim SHALL be
checked when either runtime links a program, from the declared types the image holds, and a mark the
check does not confirm SHALL fail linking with `nx-ir-templates-link`; an alias SHALL be normalized
nowhere at run time. The scalar claim SHALL be checked at run time by the value entry
(`reactive-runtime`), with `nx-ir-templates-scalar`.

#### Scenario: Attributes and text of a row are scalar
- **WHEN** a template holds `class={if row.id == selected { "danger" } else { "" }}` and
  `<td>{row.id}</td>` with `row` a `RowData` whose `id` is `int`
- **THEN** both holes SHALL carry the scalar mark

#### Scenario: A content `if` is not scalar in an items hole
- **WHEN** a template holds `<td>{if done { "yes" } else { "no" }}</td>`
- **THEN** the hole SHALL carry no scalar mark, since today's if block writes a `LIST_SPLICE` when it
  changes branch

#### Scenario: A prop passed straight through is an alias
- **WHEN** a loop body is `<RowView row={row} selected={row.id == selected} />`, the loop iterates
  `table.rows` with `table` a state field of type `Table` whose `rows` is `RowData+`, and `RowView`
  declares `row:RowData`
- **THEN** the `row` hole SHALL carry the alias mark, the `selected` hole SHALL carry none, and
  linking SHALL confirm the mark

#### Scenario: A widened prop is not an alias
- **WHEN** a prop `size:float64` is given `size={count}` with `count` an `int` parameter
- **THEN** the hole SHALL carry no alias mark

#### Scenario: A false alias mark fails linking
- **WHEN** a hand-made image marks alias a prop `size:float64` given an `int` parameter
- **THEN** both runtimes SHALL fail linking with `nx-ir-templates-link` naming the template and the
  prop

#### Scenario: An alias of a slot bound twice fails linking
- **WHEN** a hand-made image renumbers the item slot of a `for` to the slot of the parameter that an
  alias-marked prop in the loop's body reads
- **THEN** both runtimes SHALL fail linking with `nx-ir-templates-link` naming the template and the
  prop

