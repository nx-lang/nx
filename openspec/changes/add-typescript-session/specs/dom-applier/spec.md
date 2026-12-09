## MODIFIED Requirements

### Requirement: JavaScript packages decode, mirror, apply and encode dispatches
The `@nx-lang/value-stream` package SHALL export `decodeBatch`, `HostMirror` and `encodeDispatch`,
SHALL have no runtime dependencies, and SHALL build and test without the DOM library. The
`@nx-lang/web` package SHALL export `DomApplier`, SHALL re-export the core's `StreamError` and
`DispatchValue` that the applier's API exposes, and its root entry SHALL depend only on
`@nx-lang/value-stream`. Its `session` entry SHALL export `DomSink` and `mountSession`, and SHALL be
the only part of the package that imports `@nx-lang/ir-runtime`, which SHALL be an optional peer
dependency. `decodeBatch` SHALL validate a batch structurally. `HostMirror` SHALL validate semantics
and read values back in the same tagged form as the Rust mirror. `encodeDispatch` SHALL write
dispatch batches byte-identical to the Rust encoder's.

#### Scenario: The package reads the golden streams
- **WHEN** the package's tests apply every golden stream in `specs/value-stream/` to a `HostMirror`
- **THEN** every read-back value SHALL equal the recorded value

#### Scenario: Dispatch batches match the goldens
- **WHEN** the package encodes each dispatch in the goldens
- **THEN** its bytes SHALL equal the golden's

#### Scenario: A page that applies batches loads no runtime
- **WHEN** a page imports `DomApplier` from `@nx-lang/web` and bundles it
- **THEN** the bundle SHALL hold no module of `@nx-lang/ir-runtime`

## ADDED Requirements

### Requirement: The DOM sink renders a TypeScript session in place
`DomSink` SHALL be a sink of the TypeScript session (`typescript-ir-runtime`) that writes no batch
and takes no realized item. It SHALL mount the root into a container element the host gives it and
apply each call's ops to the DOM directly, with no encoding, no string table and no decoding. It
SHALL render what `DomApplier` renders, with the same setter table, namespaces, content children,
external-component factories and placeholders, so that after every start, flush and reset the
container's serialized DOM SHALL equal what `DomApplier` builds from the byte sink's batches for
the same session. It SHALL build each stream template's static structure once and clone it for
each instance, reaching its holes by paths computed once. A string that replaces a string in a text
position SHALL update the text node's data in place. A reset SHALL dispose every factory view and
build the container's content again. `mountSession(program, start, container, options?)` SHALL
start a session on a `DomSink` in the container, SHALL return it, and SHALL flush after the
dispatches of one task, or after each dispatch when the host asks for synchronous flushing.

#### Scenario: The two DOM paths agree
- **WHEN** a corpus script with no realized item, undo or reload step runs on a `DomSink`, and the
  same script's batches are applied by a `DomApplier` to a second container
- **THEN** the two containers SHALL serialize identically after every flush and reset

#### Scenario: A thousand rows clone one template
- **WHEN** a start instantiates the `RowView` template 1,000 times on a `DomSink`
- **THEN** the sink SHALL build the template's static structure once and clone it 1,000 times

#### Scenario: A label edit changes one text node
- **WHEN** a flush replaces a row's label string with another string
- **THEN** the sink SHALL set that text node's data and SHALL create and remove no DOM node

### Requirement: The DOM sink delegates factory events and dispatches in process
`DomSink` SHALL give each external-component factory, beside `dispatch`, a `listen(element, type,
field)` that records the element's handler field for the event type without adding a listener to
the element. The sink SHALL add at most one listener per event type, at the container, and on an
event SHALL find the nearest listening element from the target up to the container and dispatch its
handler field's token with the action the factory gives. Every dispatch from a factory SHALL reach
the session through `dispatchActions`, encoding no dispatch batch. A token the session no longer
holds SHALL dispatch nothing, and a factory's dispatch after its node is freed or the session reset
SHALL send nothing and report that it did not, as `DomApplier`'s does.

#### Scenario: A thousand rows add one listener
- **WHEN** a start renders 1,000 rows whose remove link's factory calls `listen` for `click`
- **THEN** the container SHALL have one `click` listener and no row element SHALL have one

#### Scenario: A click selects a row without bytes
- **WHEN** the row's link is clicked
- **THEN** the session SHALL receive one `dispatchActions` call with the link's handler token, and
  no `encodeDispatch` call SHALL be made

### Requirement: The DOM sink is gated against React 19 and Solid
The repository SHALL carry a harness that runs the keyed js-framework-benchmark rows (create 1,000
rows, replace all 1,000, update every 10th of 1,000, select a row, swap two rows, remove a row,
create 10,000 rows, append 1,000 to 1,000, clear 1,000) for an NX app on `DomSink`, React 19 and
Solid, in headless Chromium, timing each interaction from its event to the end of the following
paint with the CPU slowdowns js-framework-benchmark uses, and SHALL report each row's median for
each framework, the ratios, memory after creating 1,000 rows and the bundle sizes. The React 19 and
Solid apps SHALL be js-framework-benchmark's keyed implementations at a pinned commit, with pinned
versions. A CI job SHALL run the harness and report it without failing the workflow. The change
that adds `DomSink` SHALL be archived only when a run on a machine the owner names meets: NX's
geometric mean of per-row median ratios at most 1.35 against Solid and at most 1.0 against
React 19, no row's NX median above 1.10 times React 19's, and NX's memory after 1,000 rows at most
React 19's. The NX app SHALL use no virtual DOM and no proxies.

#### Scenario: The harness reports every row
- **WHEN** the harness runs
- **THEN** its report SHALL hold a median for each of the nine rows for NX, React 19 and Solid, and
  the gate's four results

#### Scenario: CI reports without failing
- **WHEN** the CI job's run misses the gate
- **THEN** the job summary SHALL show the table and the misses, and the workflow SHALL NOT fail
