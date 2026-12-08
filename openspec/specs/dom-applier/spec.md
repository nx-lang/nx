# dom-applier Specification

## Purpose
Defines the JavaScript packages that read the value stream: the DOM-free core (`@nx-lang/value-stream`:
decoder, mirror and encoders) and the browser host (`@nx-lang/web`: `DomApplier`, external components and
dispatch).
## Requirements
### Requirement: JavaScript packages decode, mirror, apply and encode dispatches
The `@nx-lang/value-stream` package SHALL export `decodeBatch`, `HostMirror` and `encodeDispatch`,
SHALL have no runtime dependencies, and SHALL build and test without the DOM library. The
`@nx-lang/web` package SHALL export `DomApplier`, SHALL re-export the core's `StreamError` and
`DispatchValue` that the applier's API exposes, and SHALL depend only on `@nx-lang/value-stream`.
`decodeBatch` SHALL validate a batch structurally. `HostMirror` SHALL validate semantics and read values back in the same tagged form as
the Rust mirror. `encodeDispatch` SHALL write dispatch batches byte-identical to the Rust encoder's.

#### Scenario: The package reads the golden streams
- **WHEN** the package's tests apply every golden stream in `specs/value-stream/` to a `HostMirror`
- **THEN** every read-back value SHALL equal the recorded value

#### Scenario: Dispatch batches match the goldens
- **WHEN** the package encodes each dispatch in the goldens
- **THEN** its bytes SHALL equal the golden's

### Requirement: The DOM applier maps types and fields through precomputed setters
`DomApplier` SHALL mount the root into a container element the host gives it. A root list SHALL
become the container's children, one DOM node per item. A root string or number SHALL become a text
node, and any other root that is not a node SHALL become a comment placeholder. For each element type
it SHALL compute, once when the type arrives, the element's namespace and tag and one setter per
field:

- a bool sets the attribute when `true` and removes it when `false`;
- an int sets the attribute to its decimal text, as `BigInt.prototype.toString` writes it, and a
  float to the text `Number.prototype.toString` writes;
- a case sets the attribute to the case name;
- a string sets the attribute, the empty string included;
- `absent` or `empty` removes the attribute;
- any other value (a list, a record, a node, a handler or a function) removes the attribute, so the
  attribute never shows a value the field no longer holds;
- `value`, `checked` and `selected` are properties on `input`, `select`, `textarea` and `option`,
  and attributes elsewhere. A `select`'s `value` SHALL be set after its children in the same batch;
- a field of any other value kind is ignored.

Field names SHALL be used as attribute names verbatim. Applying an op SHALL NOT compare field names.

The applier SHALL refuse an op that would detach a template node without an id, as every host does
(`value-stream`). Like any semantic error it finds while applying, the refusal SHALL mark the
session broken until a reset, and SHALL drop the batch's pending `select` values and factory
updates. The applier SHALL take batches of any size: no string, item or child count SHALL be limited
by how many arguments a JavaScript call takes.

#### Scenario: A row selection sets one attribute
- **WHEN** a batch holds `SET n 0 "danger"`, where field `0` of `tr` is `class`
- **THEN** the applier SHALL set the `class` attribute of node `n`'s element to `danger`
- **AND** SHALL touch no other element

#### Scenario: A list value removes an attribute
- **WHEN** a `span`'s `title` field, set to `"old"`, is set to a list of two ints
- **THEN** the applier SHALL remove the `title` attribute

#### Scenario: A large batch applies
- **WHEN** a batch holds 210,000 new strings and a `LIST_SPLICE` of 210,000 items
- **THEN** the applier SHALL apply it without error

#### Scenario: False removes a boolean attribute
- **WHEN** a batch sets a `button`'s `disabled` field to `false`
- **THEN** the applier SHALL remove the `disabled` attribute

### Requirement: Each content item is one DOM node
The content field's items SHALL become children, one DOM node per item, so a list position is a
child index. An element node SHALL be its element, a string, int or float a text node with the
number text of the setter table, and any other item a comment placeholder.

#### Scenario: A label update replaces one text node
- **WHEN** a batch holds `LIST_SET a content 0 "new label"` for an `a` element whose one child is a
  text node
- **THEN** the applier SHALL replace that text node and touch no other

### Requirement: External components render through host factories and own their events
NX intrinsic elements have no action handlers. A node of an external-component type SHALL render
through a factory the host registers for that type, which receives the node's fields and a dispatch
function. The factory's DOM events reach NX only through that function, as `DISPATCH` with the
token of the handler field and an action value of the field's action type. A type with no factory
SHALL render as a comment placeholder naming the type. Setting a handler field again SHALL give the
factory the new token, and `absent` SHALL remove it. Once its node is freed, or the session resets,
a factory's dispatch function SHALL send nothing and report that it did not, so an event from an old
view never reaches the new session with a token or type id that now means something else.

#### Scenario: An external button dispatches its handler
- **WHEN** `action Tapped = { }`, `external component <Button label:string emits { Tapped } />`, a
  page renders `<Button label="Add" onTapped=<State.Update count={count + 1} /> />`, and the host's
  `Button` factory reports a click
- **THEN** the applier SHALL send a dispatch with the `onTapped` field's token and a `Tapped` value

#### Scenario: A context from before a reset sends nothing
- **WHEN** a factory keeps its dispatch function, the session resets, and the old view's button is
  clicked
- **THEN** the dispatch function SHALL return `false` and the applier SHALL send no dispatch batch

#### Scenario: An external component without a factory is a placeholder
- **WHEN** a batch creates a node of an external component type with no registered factory
- **THEN** the applier SHALL insert a comment naming the type in its place

### Requirement: The DOM applier clones templates
When a template arrives, `DomApplier` SHALL build its static structure once in the template's
namespace. An external-component tnode SHALL be a comment placeholder in that structure, replaced
by the factory's output (or kept, when no factory is registered) when the template is instantiated.
On `INSTANCE` it SHALL clone it, fill the holes and record the elements of the addressable tnodes.

#### Scenario: A thousand rows clone one template
- **WHEN** a batch instantiates the `RowView` template 1,000 times
- **THEN** the applier SHALL build the template's static structure once and clone it 1,000 times

### Requirement: The DOM applier refuses realized items
`DomApplier` SHALL refuse a batch that holds an `ITEM_REALIZE`, `ITEM_INDEX` or `ITEM_RELEASE` op,
before it applies any op of the batch, with an error naming the op, since a DOM element has no
realized items. A page that wants realized items SHALL apply batches with `HostMirror` of
`@nx-lang/value-stream`.

#### Scenario: A page refuses realized items
- **WHEN** `DomApplier` applies a batch with an `ITEM_REALIZE` op
- **THEN** it SHALL refuse the batch with an error naming `ITEM_REALIZE`, and the page SHALL be
  unchanged

