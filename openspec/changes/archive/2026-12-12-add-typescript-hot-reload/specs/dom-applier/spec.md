## MODIFIED Requirements

### Requirement: The DOM sink renders a TypeScript session in place
`DomSink` SHALL be a sink of the TypeScript session (`typescript-ir-runtime`) that takes no realized
item. It SHALL mount the root into a container element the host gives it and apply each call's ops
to the DOM directly, with no encoding, no string table and no decoding. It SHALL render what
`DomApplier` renders, with the same setter table, namespaces, content children, external-component
factories and placeholders, so that after every start, flush, reset and reload the container's DOM SHALL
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
again from nothing. A reload's frame SHALL be applied as a reset's: every factory view disposed and
the container's content built again from the new program's output.

`mountSession(program, start, container, options?)` SHALL start a session on a `DomSink` in the
container, with the guarded `startSession` of `@nx-lang/ir-runtime/session` unless the options give
another, and SHALL return the session with an `unmount` that disposes the session and every factory
view, empties the container and removes its delegated listeners, after which a dispatch SHALL send
and report nothing; a second `unmount` SHALL do nothing. A start that throws SHALL dispose the
views it made before the error reaches the caller. A dispatch made while the session writes to the
sink, in a flush, reset or reload that the mount or the host runs, SHALL be flushed after that call returns,
never inside it. By default the first dispatch after a flush SHALL queue one microtask
that flushes once, so the dispatches made before it runs share one flush; with `flush: "sync"` each
dispatch SHALL be followed by its flush. What each dispatch returns, its effects and stale tokens,
SHALL go to the options' `onDispatched`, and a dispatch or flush that throws SHALL go to `onError`,
or, when none is given, to `globalThis.reportError` where the platform defines it and to
`console.error` where it does not (Node 22), and SHALL NOT throw into the event listener. The
record of factories SHALL be the options' `components`, as `DomApplierOptions` names it.

#### Scenario: The two DOM paths agree
- **WHEN** a corpus script with no realized item or undo step runs on a `DomSink`, and the same
  script's batches are applied by a `DomApplier` to a second container, with the same factories
- **THEN** the two containers SHALL hold the same DOM, node by node, after every flush, reset and
  reload

#### Scenario: A reload on a mounted session
- **WHEN** a host reloads the session of a `mountSession` whose page has a factory view, with a
  program that changes a label
- **THEN** the view's `dispose` SHALL run once, the container SHALL show the new label with the
  state the reload kept, and the next click SHALL run the new build's handler and its flush SHALL
  succeed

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
