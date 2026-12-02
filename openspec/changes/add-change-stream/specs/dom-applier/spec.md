## ADDED Requirements

### Requirement: A JavaScript package decodes change streams and applies them to the DOM
The `@nx-lang/change-stream` package SHALL export `decodeBatch`, `HostMirror` and `DomApplier`, and
SHALL have no runtime dependencies. `decodeBatch` SHALL validate a batch completely before returning
it. `HostMirror` SHALL apply batches and read back NX values exactly as the Rust mirror does.

#### Scenario: The package reads the golden streams
- **WHEN** the package's tests apply every golden stream in `specs/change-stream/` to a `HostMirror`
- **THEN** every read-back value SHALL equal the recorded value

### Requirement: The DOM applier maps types and fields through precomputed setters
For each element type, `DomApplier` SHALL compute the tag and one setter per field once, when the
type arrives. A handler-kind field named `on<Event>` SHALL become an event listener that calls the
host's dispatch with the token. `value`, `checked` and `selected` SHALL be set as properties, and
every other field as an attribute, removed when its value is empty. The content field's items SHALL
become children, with strings and numbers as text nodes. Applying an op SHALL NOT compare field
names.

#### Scenario: A row selection sets one attribute
- **WHEN** a batch holds `SET n 0 "danger"`, where field `0` of `tr` is `class`
- **THEN** the applier SHALL set the `class` attribute of node `n`'s element to `danger`
- **AND** SHALL touch no other element

#### Scenario: A handler field becomes a listener
- **WHEN** a `button` node's `onClick` field holds `handler 12 0` and the user clicks the button
- **THEN** the applier SHALL call the host's dispatch with token `12`

### Requirement: The DOM applier clones templates
When a template arrives, `DomApplier` SHALL build its static structure once as a `template` element.
On `INSTANCE` it SHALL clone that element and fill the holes. A node type that is not an element
SHALL be rendered by a factory the host registers for it, or as a comment placeholder when there is
none.

#### Scenario: A thousand rows clone one template
- **WHEN** a batch instantiates the `RowView` template 1,000 times
- **THEN** the applier SHALL build the template's static structure once and clone it 1,000 times

#### Scenario: An external component without a factory is a placeholder
- **WHEN** a batch creates a node of an external component type with no registered factory
- **THEN** the applier SHALL insert a comment naming the type in its place
