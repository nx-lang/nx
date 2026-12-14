## ADDED Requirements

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

## MODIFIED Requirements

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
