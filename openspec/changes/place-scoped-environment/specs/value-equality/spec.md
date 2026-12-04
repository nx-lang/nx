## ADDED Requirements

### Requirement: Equality compares deferred markup by what placing it gives
The equality operators SHALL run every markup formula that placing an operand would run (the operand
itself, the items of a sequence, and the fields and content of plain elements and external
components, at any depth), in the environment where the operator is evaluated with the overrides that
reached each formula nearer, and SHALL compare the results. A markup formula held in the props of an
authored component descriptor SHALL be compared by computation, as that descriptor's `$env` formulas
and handlers are: equal when one node captured both and their captured locals, stamps and `around` are
equal.

#### Scenario: Markup compares by what it gives
- **WHEN** `component <Same content body: Element /> = { <i>{body == <b>x</b>}</i> }` and a body
  renders `<Same><b>{env.mode}</b></Same>` with `mode` equal to `"x"` at the place
- **THEN** the `i` SHALL hold `true`

#### Scenario: Descriptors compare their markup by computation
- **WHEN** a module declares `let one(m: string) = <Box><b>{m + env.mode}</b></Box>` and evaluates
  `one("a") == one("a")` and `one("a") == one("b")`
- **THEN** the first SHALL be `true` and the second `false`, and neither SHALL run the `b`
