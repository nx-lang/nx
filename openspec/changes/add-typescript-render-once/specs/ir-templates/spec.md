## MODIFIED Requirements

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
and whether that field admits many items, which fields have a default, and its emits.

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

### Requirement: Templates change no runtime behavior or operation count for a well-formed image
Emitting the templates section SHALL NOT change the value, diagnostics, origins or operation counts
of any evaluation of a well-formed image in either IR runtime. The corpus SHALL record the same
values and operation counts with the section as without it. A malformed templates section SHALL be
refused by both IR runtimes.

#### Scenario: Corpus counts are unchanged
- **WHEN** the corpus images are regenerated with the templates section
- **THEN** every recorded value and operation count SHALL be unchanged
