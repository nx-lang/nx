## ADDED Requirements

### Requirement: Equality compares placed content by the value it gives
When an operand of `==` or `!=` is, or holds, a content formula, the operator SHALL compare the value
the formula's run gives in the environment where the operator is evaluated, with the overrides that
reached the formula nearer, as `environment-values` defines for every operation that needs placed
content. Two content formulas SHALL be equal when their runs give equal values, whatever nodes built
them.

#### Scenario: Content compares by what it gives
- **WHEN** `component <Same content body: Element /> = { <i>{body == <b>"x"</b>}</i> }` and a body
  renders `<Same><b>{env.mode}</b></Same>` with `mode` equal to `"x"` at the place
- **THEN** the `i` SHALL hold `true`
