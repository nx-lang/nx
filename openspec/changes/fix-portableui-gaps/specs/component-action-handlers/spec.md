## RENAMED Requirements

- FROM: `### Requirement: Handler invocation returns a non-empty action list`
- TO: `### Requirement: Handler invocation returns a list of actions and updates`

## MODIFIED Requirements

### Requirement: Handler invocation returns a list of actions and updates
The Rust and TypeScript IR runtimes SHALL normalize the result of invoking a component action handler into
an ordered sequence of values — a `*` sequence as `occurrence-types` defines it — each of which SHALL be
either an action record or an update record. A single record result SHALL be normalized to a one-item
sequence by the one-level lift; a braced result SHALL preserve source order and MAY mix action records and
update records. An empty result SHALL have no effect: no state changes and nothing is emitted. A result
with any other value in it SHALL be rejected.

#### Scenario: Single returned action is normalized to a one-item list
- **WHEN** a handler body evaluates to `<DoSearch search={action.searchString} />`
- **THEN** invocation SHALL return a sequence containing exactly one `DoSearch` action

#### Scenario: Multiple returned actions preserve order
- **WHEN** a handler body evaluates to `{ <LogSearch search={action.searchString} /> <DoSearch search={action.searchString} /> }`
- **THEN** invocation SHALL return both actions in source order

#### Scenario: Update records are accepted as handler results
- **WHEN** a handler bound inside `component <Counter /> = { state { count:int = 0 } ... }` evaluates to `{ <State.Update count={count + 1} /> <Saved /> }`
- **THEN** invocation SHALL return a two-item sequence whose first item is a `Counter.State.Update` value and whose second item is a `Saved` action

#### Scenario: Non-action results are rejected
- **WHEN** a handler body evaluates to `"docs"`, or a plain record such as `<User name="Ada" />`
- **THEN** invocation SHALL fail with a runtime error because action handlers must return actions or update records

#### Scenario: An empty result does nothing
- **WHEN** `component <Counter /> = { state { count:int = 0 } <Button onTapped={ if count < 1 { <State.Update count={count + 1} /> } } /> }` gets two taps in one batch
- **THEN** both runtimes, bare and in a session, SHALL leave `count` at 1, with no error and no effects

### Requirement: Handler bodies are type checked in the scope of their binding site
The type checker SHALL infer and check every `on<ActionName>` handler body. The body SHALL be checked with
the same names in scope as the element it is bound on — the enclosing component's effective props and
state fields, enclosing `let` bindings and loop variables — plus the implicit `action` identifier bound to
the emitted action's record type. A handler body whose result is neither an action record, nor an update
record, nor a sequence of those SHALL be rejected. A result that may be empty — an `if` with no `else`, an
optional value, a `for`, a branch that is `{}` — SHALL be accepted. Each value that the body can give SHALL be judged on its own: list items, the branches of `if` and match, both sides of `??`, a block's result, and the bodies of `for`, `let … in` and `provide`. A body whose type is `{}`, so that it
is always empty, SHALL be rejected with a message that says the handler does nothing, with the code `handler-result-empty`.

#### Scenario: Action payload fields are typed inside the body
- **WHEN** a file contains `external component <Slider emits { EndChanged { value:float64 } } />` and `component <Volume /> = { state { level:float64 = 0.5 } <Slider onEndChanged=<State.Update level={action.value} /> /> }`
- **THEN** type checking SHALL accept the handler because `action.value` is `float64` and `level` is `float64`

#### Scenario: A mistyped update field in a handler is rejected
- **WHEN** a file contains `external component <Slider emits { EndChanged { value:float64 } } />` and `component <Volume /> = { state { level:int = 0 } <Slider onEndChanged=<State.Update level={action.value} /> /> }`
- **THEN** type checking SHALL reject the handler because `action.value` is `float64` and `level` is `int`

#### Scenario: A misspelled state field in a handler is rejected
- **WHEN** a file contains `component <Counter /> = { state { count:int = 0 } <Button onTapped=<State.Update cont={count + 1} /> /> }`
- **THEN** type checking SHALL reject `cont` as an unknown field of `Counter.State.Update`

#### Scenario: A handler whose result is not an action or update is rejected statically
- **WHEN** a file contains `component <Counter /> = { state { count:int = 0 } <Button onTapped={count + 1} /> }`
- **THEN** type checking SHALL reject the handler because its result type `int` is neither an action nor an update record

#### Scenario: A handler whose result may be empty is accepted
- **WHEN** a file contains `component <Counter /> = { state { count:int = 0 } <Button onTapped={ if count < 10 { <State.Update count={count + 1} /> } } /> }`
- **THEN** type checking SHALL accept the handler
- **AND** it SHALL accept `{ <State.Update count=0 /> if count > 9 { <Saved /> } }` where `Counter` emits `Saved`
- **AND** it SHALL accept `{ for n in marks { if n > 9 { <Saved /> } else { <State.Update count={n} /> } } }`

#### Scenario: A handler that is always empty is rejected
- **WHEN** a handler is written `onTapped={}` or `onTapped={ if c { {} } else { {} } }`
- **THEN** type checking SHALL reject it, saying that it does nothing

#### Scenario: A branch that is not an action
- **WHEN** a handler is written `onTapped={ if c { count + 1 } }`
- **THEN** type checking SHALL reject it at `count + 1`, whose type `int` is neither an action nor an update record

#### Scenario: Enclosing let bindings and loop variables are visible
- **WHEN** a file contains `component <List /> = { state { items?:string+ } for item in items { <Row onTapped=<State.Update items={remove(items, item)} /> /> } }` with a suitable `remove` function
- **THEN** type checking SHALL accept the reference to the loop variable `item` inside the handler
