## MODIFIED Requirements

### Requirement: A reload keeps a component's state when its state declaration is unchanged
A reload SHALL match each component instance of the new build to at most one instance of the old
tree by its *reload path*: from the root, one step for each component instance that encloses it and
one for itself, each step holding the component's module identity and declared name, the keys of
every keyed `for` row between the enclosing instance and this one, outermost first, and the number
of instances of the same component with the same keys that come before it under the same enclosing
instance, in tree order. Elements, blocks and unkeyed rows between two instances SHALL NOT be part
of the path. Instances under a realized item SHALL take no part: they have no reload path, carry no
state and count in no ordinal. A matched instance SHALL keep its whole state when its component's
state declaration is unchanged and every kept value passes the value check; otherwise the instance
SHALL start from its initial state, and so SHALL every component instance below it, whatever their
own declarations. A state declaration is unchanged when it has the same field names, each with a
type that is the same by structure across the two programs: primitives, sequences, function types
and constraints alike, and each record or union a type names, or that extends an abstract record a
type names in any linked module, with the same qualified name and the same fields, bases, cases and
key fields, in turn. The order of the fields SHALL NOT matter: kept values SHALL be placed by name.
The value check SHALL normalize each kept value against the new field's declared type as a prop is
normalized at a component's boundary, SHALL compare across the two programs the declaration of
every record the value holds, and SHALL fail for a value holding a function, handler or component
descriptor. A constant union case SHALL be checked as a string is: where a declared type names its
union, the state declaration's comparison covers that union, and where none does (an `object` field,
an open record), the case is data. An instance with no match SHALL start from its initial state. Every other
instance SHALL keep its state. With the reset-all option, every instance SHALL start from its
initial state.

#### Scenario: An unchanged component keeps its state beside a changed one
- **WHEN** a page holds a `Counter` at `3` and a `Form` with typed text, and the program is reloaded
  with a `Form` that adds a `touched` state field
- **THEN** the `Counter` SHALL hold `3`, the `Form` SHALL hold its initial state, and the report
  SHALL name the `Form` in `changed`

#### Scenario: A reset parent resets its children
- **WHEN** a `Wizard` with a state field `step` places a `Question` component holding an answer, and
  the program is reloaded with a `Wizard` that adds a state field and an unchanged `Question`
- **THEN** both SHALL hold their initial state, and the report SHALL name the `Wizard` in `changed`
  and the `Question` in `below`

#### Scenario: A state field retyped
- **WHEN** a `Counter` holding `count` equal to `3` is reloaded with a program whose `count` field is
  a `string` initialized to `""`
- **THEN** the instance SHALL hold `count` equal to `""`

#### Scenario: An alias that changes its target
- **WHEN** a `Counter`'s `count` field is typed `Count`, with `type Count = int`, and the program is
  reloaded with `type Count = string`
- **THEN** the instance SHALL hold its initial state, and the report SHALL name it in `changed`

#### Scenario: A derived record gains a field
- **WHEN** a component's state field `current: Entity`, an abstract record, holds a `User` that
  extends it, and the program is reloaded with a `User` that adds a field
- **THEN** the instance SHALL hold its initial state

#### Scenario: An object field whose value's record changed
- **WHEN** a component's state field typed `object` holds a `Point`, and the program is reloaded with
  a `Point` that renames a field
- **THEN** the instance SHALL hold its initial state, and the report SHALL name it in `changed`

#### Scenario: A union case held in an object field
- **WHEN** a component's state field typed `object` holds a case of a union `Tone`, and the program
  is reloaded with a `Tone` that adds a case
- **THEN** the instance SHALL keep the case, and the report SHALL name no instance

#### Scenario: Reordered fields keep their values
- **WHEN** a component with state fields `a` and `b` is reloaded with a program that declares them as
  `b` and `a`, with the same types
- **THEN** the instance SHALL keep both values, each under its name

#### Scenario: A component renamed
- **WHEN** a `Counter` holding `count` equal to `3` is reloaded with a program that renames the
  component to `Tally`
- **THEN** the `Tally` instance SHALL hold its initial state, and the report SHALL name the old
  `Counter` instance in `unmatched`

#### Scenario: A wrapped component keeps its state
- **WHEN** a `Counter` holding `count` equal to `3` is reloaded with a program that wraps it in a new
  element inside the same parent component
- **THEN** the instance SHALL hold `count` equal to `3`

#### Scenario: Keyed rows keep their state after a move
- **WHEN** a list of `Row` components keyed by id holds state in each row, the rows are reordered,
  and the program is reloaded with a label change
- **THEN** each row SHALL hold the state of the row with its key

#### Scenario: Nested keyed rows keep their state after the outer rows move
- **WHEN** an outer loop keyed `a1`, `a2` holds an inner loop keyed `b1`, `b2` of stateful `Cell`
  components in one component, the outer rows are reordered, and the program is reloaded with a
  label change
- **THEN** each `Cell` SHALL hold the state of the `Cell` with its outer and inner keys

#### Scenario: Stateful realized rows are not reported
- **WHEN** a templated list has realized rows whose components hold state, and the program is
  reloaded with a label change
- **THEN** the realized items SHALL be released, and the report's lists SHALL be empty

#### Scenario: Reset all
- **WHEN** a `Counter` holding `count` equal to `3` is reloaded with the same program and the reset-all
  option
- **THEN** the instance SHALL hold its initial state, and the report's `all` SHALL be `true`

### Requirement: A reload reports every instance that started over
A reload's report SHALL hold `all`, a boolean that is `true` only when the reset-all option was
given, and three lists, empty when `all` is `true`: `changed`, the matched instances that held state
whose state declaration changed or whose kept value failed the value check; `below`, the matched
instances that held state and started over only because an instance above them is in `changed` or
`below`; and `unmatched`, the old instances whose component declares at least one state field in the
old program and that no new instance took. A matched instance holds state when its component
declares at least one state field in the old program or in the new one, so the root of every reset
is in `changed`. Instances with no state, instances new in
the new program and instances under a realized item SHALL NOT be listed. `changed` and `below` SHALL
be in the new build's tree order and `unmatched` in the old tree's. Each entry SHALL be an object `{
"component", "module", "path" }`: the declared name, the identity of the declaring module, and the
reload path written out, each step as the component's name (written `module::Name` only when two
linked modules declare that name), then its keys, if any, in brackets, comma-separated and outermost
first, each written as `identity::signature` writes a key, then `#` and the ordinal, steps joined by
`/` from the root's component down, as in `Page#0/TodoList["a"]#0`. The report SHALL be kept with
the session: it answers for the last successful reload, and an undone reload SHALL restore the
report the session held before it, or none.

#### Scenario: A note from the report
- **WHEN** a page's `TodoList` keyed `"a"` under `Page` adds a state field in a reload
- **THEN** `changed` SHALL hold `{ "component": "TodoList", "module": <its module>, "path":
  "Page#0/TodoList[\"a\"]#0" }`

#### Scenario: A stateless component that gains state
- **WHEN** a stateless `Panel` places a `Counter` at `3`, and the program is reloaded with a `Panel`
  that declares a state field
- **THEN** the report SHALL name the `Panel` in `changed` and the `Counter` in `below`, and the
  `Counter` SHALL hold its initial state

#### Scenario: The report after an undone reload
- **WHEN** a session that was never reloaded is reloaded, and the reload is undone
- **THEN** the session SHALL report no reload
