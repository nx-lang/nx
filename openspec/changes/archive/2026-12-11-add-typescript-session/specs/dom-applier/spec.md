## MODIFIED Requirements

### Requirement: JavaScript packages decode, mirror, apply and encode dispatches
The `@nx-lang/value-stream` package SHALL export `decodeBatch`, `HostMirror` and `encodeDispatch`,
SHALL have no runtime dependencies, and SHALL build and test without the DOM library. The
`@nx-lang/web` package SHALL export `DomApplier`, SHALL re-export the core's `StreamError` and
`DispatchValue` that the applier's API exposes, and its root entry SHALL depend only on
`@nx-lang/value-stream`. Its `session` entry SHALL export `DomSink` and `mountSession`, and SHALL be
the only part of the package that imports `@nx-lang/ir-runtime`, which SHALL be a peer dependency
that entry requires, marked optional for the package. `decodeBatch` SHALL validate a batch
structurally. `HostMirror` SHALL validate semantics and read values back in the same tagged form as
the Rust mirror. `encodeDispatch` SHALL write dispatch batches byte-identical to the Rust encoder's.

#### Scenario: The package reads the golden streams
- **WHEN** the package's tests apply every golden stream in `specs/value-stream/` to a `HostMirror`
- **THEN** every read-back value SHALL equal the recorded value

#### Scenario: Dispatch batches match the goldens
- **WHEN** the package encodes each dispatch in the goldens
- **THEN** its bytes SHALL equal the golden's

#### Scenario: A page that applies batches loads no runtime
- **WHEN** a page imports `DomApplier` from `@nx-lang/web` and bundles it
- **THEN** the bundle SHALL hold no module of `@nx-lang/ir-runtime`

### Requirement: External components render through host factories and own their events
NX intrinsic elements have no action handlers. A node of an external-component type SHALL render
through a factory the host registers for that type, which receives the node's fields, a dispatch
function and a `listen(element, type, field, args?)` function. The factory's DOM events reach NX
only through those two functions, as a dispatch with the token of the handler field and an action
value of the field's action type. `listen` SHALL record, without adding a listener to the element,
that an event of `type` on the element dispatches the handler in `field` with the action built from
what `args(event)` gives by the action type's field names, and dispatches nothing for an event for
which `args(event)` gives `null`; the applier SHALL add at most one
listener per event type, at its container, in the capture phase. On an event that bubbles
(`event.bubbles`) it SHALL dispatch for the nearest listening element from the target up to the
container; on one that does not, it SHALL dispatch only when the target itself listens for it. A
type with no factory SHALL render as a comment placeholder naming the type. Setting a handler field
again SHALL give the factory the new token, and `absent` SHALL remove it. Once its node is freed, or
the session resets, a factory's dispatch function and its listened elements SHALL send nothing, the
dispatch function SHALL report that it did not, and its `listen` SHALL add no listener, so an event
from an old view never reaches the new session with a token or type id that now means something
else. A view freed while the views' `update`s run SHALL get no `update` after its `dispose`.

#### Scenario: An external button dispatches its handler
- **WHEN** `action Tapped = { }`, `external component <Button label:string emits { Tapped } />`, a
  page renders `<Button label="Add" onTapped=<State.Update count={count + 1} /> />`, and the host's
  `Button` factory reports a click
- **THEN** the applier SHALL send a dispatch with the `onTapped` field's token and a `Tapped` value

#### Scenario: A listened element dispatches through the container
- **WHEN** the `Button` factory calls `listen(button, "click", "onTapped")` and the button is clicked
- **THEN** the applier SHALL send one dispatch with the `onTapped` field's token, and the button
  SHALL have no listener of its own

#### Scenario: An event that does not bubble is delegated
- **WHEN** a factory calls `listen(input, "focus", "onFocused")` and the input gains focus
- **THEN** the applier SHALL send one dispatch with the `onFocused` field's token

#### Scenario: A non-bubbling event on a descendant is not delegated to an ancestor
- **WHEN** a factory calls `listen(wrapper, "focus", "onFocused")` and an input inside the wrapper,
  which listens for nothing, gains focus
- **THEN** the applier SHALL send no dispatch

#### Scenario: A bubbling event reaches the nearest listening ancestor
- **WHEN** a factory calls `listen(tbody, "click", "onRowClicked")` and a link inside a row of the
  `tbody`, which listens for nothing, is clicked
- **THEN** the applier SHALL send one dispatch with the `onRowClicked` field's token

#### Scenario: A context from before a reset sends nothing
- **WHEN** a factory keeps its dispatch function, the session resets, and the old view's button is
  clicked
- **THEN** the dispatch function SHALL return `false` and the applier SHALL send no dispatch batch

#### Scenario: An external component without a factory is a placeholder
- **WHEN** a batch creates a node of an external component type with no registered factory
- **THEN** the applier SHALL insert a comment naming the type in its place

## ADDED Requirements

### Requirement: The DOM sink renders a TypeScript session in place
`DomSink` SHALL be a sink of the TypeScript session (`typescript-ir-runtime`) that takes no realized
item. It SHALL mount the root into a container element the host gives it and apply each call's ops
to the DOM directly, with no encoding, no string table and no decoding. It SHALL render what
`DomApplier` renders, with the same setter table, namespaces, content children, external-component
factories and placeholders, so that after every start, flush and reset the container's DOM SHALL
equal, node by node, what `DomApplier` builds from the byte path's batches for the same session, with the
same factories: the same elements in the same namespaces with the same attributes and form
properties (`value`, `checked`, `selected`), and the same text nodes and comments, each on its own.
It SHALL build each stream template's static structure once and clone it for each
instance, reaching its holes by paths computed once. A string that replaces a string in a text
position SHALL update the text node's data in place. A reset SHALL dispose every factory view and
build the container's content again; a `dispose` that throws SHALL NOT stop it, the first such
error SHALL go to `onError` once the new content is built, and an `onError` that throws there SHALL
NOT fail the reset. When the sink throws while applying a call, the session SHALL
be broken as `typescript-ir-runtime` says, and the reset that mends it SHALL build the container
again from nothing.

`mountSession(program, start, container, options?)` SHALL start a session on a `DomSink` in the
container, with the guarded `startSession` of `@nx-lang/ir-runtime/session` unless the options give
another, and SHALL return the session with an `unmount` that disposes the session and every factory
view, empties the container and removes its delegated listeners, after which a dispatch SHALL send
and report nothing; a second `unmount` SHALL do nothing. A start that throws SHALL dispose the
views it made before the error reaches the caller. A dispatch made while the session writes to the
sink, in a flush or reset that the mount or the host runs, SHALL be flushed after that call returns,
never inside it. By default the first dispatch after a flush SHALL queue one microtask
that flushes once, so the dispatches made before it runs share one flush; with `flush: "sync"` each
dispatch SHALL be followed by its flush. What each dispatch returns, its effects and stale tokens,
SHALL go to the options' `onDispatched`, and a dispatch or flush that throws SHALL go to `onError`,
or, when none is given, to `globalThis.reportError` where the platform defines it and to
`console.error` where it does not (Node 22), and SHALL NOT throw into the event listener. The
record of factories SHALL be the options' `components`, as `DomApplierOptions` names it.

#### Scenario: The two DOM paths agree
- **WHEN** a corpus script with no realized item, undo or reload step runs on a `DomSink`, and the
  same script's batches are applied by a `DomApplier` to a second container, with the same factories
- **THEN** the two containers SHALL hold the same DOM, node by node, after every flush and reset

#### Scenario: A thousand rows clone one template
- **WHEN** a start instantiates the `RowView` template 1,000 times on a `DomSink`
- **THEN** the sink SHALL build the template's static structure once and clone it 1,000 times

#### Scenario: A label edit changes one text node
- **WHEN** a flush replaces a row's label string with another string
- **THEN** the sink SHALL set that text node's data and SHALL create and remove no DOM node

#### Scenario: Two dispatches in one event share a flush
- **WHEN** a listener's handler leads to two `dispatchActions` calls before it returns, under the
  default flushing
- **THEN** the session SHALL flush once, after the listener returns

#### Scenario: Unmounting disposes the views
- **WHEN** a host calls `unmount` on a mounted session whose page has factory views
- **THEN** every view's `dispose` SHALL run once, the container SHALL be empty, and a later click on
  a listened element SHALL dispatch nothing and report nothing

#### Scenario: A dispatch from update does not recurse
- **WHEN** a factory's `update` dispatches under `flush: "sync"` after one field change
- **THEN** `update` SHALL run once, and the dispatch SHALL be flushed after the running flush returns

#### Scenario: A dispatch during the host's flush is not flushed inside it
- **WHEN** under `flush: "sync"` the host calls `flush` on the mount's session, and a factory's
  `update` dispatches during it
- **THEN** no session call SHALL run inside that flush, and the dispatch SHALL be flushed after it
  returns

#### Scenario: A failed flush reaches the host
- **WHEN** a click's flush fails for the fuel under `mountSession`
- **THEN** `onError` SHALL receive the error, the container SHALL be as the last flush left it, and
  the next click SHALL dispatch and flush

### Requirement: The DOM sink delegates factory events and dispatches in process
`DomSink` SHALL give each external-component factory the `dispatch` and `listen` of `dom-applier`'s
external components, delegated the same way. Every dispatch from a factory or a listened element
SHALL reach the session through `dispatchActions`, with the action built from the factory's values
by the action type's field names, encoding no dispatch batch. A token the session no longer holds
SHALL run nothing and SHALL be reported in the dispatch's stale tokens to `onDispatched`, and a
factory's dispatch after its node is freed or the session reset SHALL send nothing and report that
it did not, as `DomApplier`'s does.

#### Scenario: A thousand rows add one listener
- **WHEN** a start renders 1,000 rows whose remove link's factory calls `listen` for `click`
- **THEN** the container SHALL have one `click` listener and no row element SHALL have one

#### Scenario: A click selects a row without bytes
- **WHEN** the row's link is clicked
- **THEN** the session SHALL receive one `dispatchActions` call with the link's handler token, and
  no `encodeDispatch` call SHALL be made

#### Scenario: A listened input passes its value
- **WHEN** a factory calls `listen(input, "input", "onChanged", (event) => ({ text:
  event.target.value }))` and the user types `a`
- **THEN** the session SHALL receive an action whose `text` is `"a"`

### Requirement: The repository benchmarks the DOM paths against React 19 and Solid
The repository SHALL carry a harness that runs the keyed js-framework-benchmark rows (create 1,000
rows, replace all 1,000, update every 10th of 1,000, select a row, swap two rows, remove a row,
create 10,000 rows, append 1,000 to 1,000, clear 1,000) in headless Chromium for React 19, Solid,
and an NX app on `sdk-wasm` with `DomApplier`, on the TypeScript session's byte path with
`DomApplier`, and on `DomSink`. It SHALL time each interaction from its event to the end of the
following paint with the CPU slowdowns js-framework-benchmark uses, SHALL check every app with
js-framework-benchmark's keyed checks before timing it, and SHALL report each row's median for each
app, the ratios, memory after creating 1,000 rows, the bundle sizes, which DOM the NX app's
factories built, and the machine, browser and commit of the run. The React 19 and Solid apps SHALL
be js-framework-benchmark's keyed implementations at a pinned commit, with pinned versions. The NX
app SHALL render every row, key and update through NX, SHALL use no virtual DOM and no proxies, and
MAY take row data from the host as the other apps build theirs. A CI job SHALL run the harness and
report it without failing the workflow.

#### Scenario: The harness reports every row
- **WHEN** the harness runs
- **THEN** its report SHALL hold a median for each of the nine rows for every app, and the ratios
  of each NX column to React 19 and to Solid

#### Scenario: An app that is not keyed is not reported
- **WHEN** an app's swap replaces every row's DOM node
- **THEN** the harness SHALL fail the keyed check for that app and report no time for it

#### Scenario: CI reports without failing
- **WHEN** the CI job's run is slower than React 19 on some row
- **THEN** the job summary SHALL show the table, and the workflow SHALL NOT fail
