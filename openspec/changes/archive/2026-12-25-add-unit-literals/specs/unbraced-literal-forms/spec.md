## MODIFIED Requirements

### Requirement: A signed numeric literal is a literal where a literal is required
A numeric literal prefixed by `-` SHALL be accepted in every position that grammatically requires a
literal: unbraced property values, property defaults, record field defaults, and match patterns. The
`-` SHALL apply only to integer, real, hexadecimal and suffixed literals; it SHALL NOT apply to string or
boolean literals, and no other prefix operator SHALL be accepted in those positions.

Tokenization SHALL be unchanged: `-` SHALL NOT be absorbed into a numeric literal by the lexer.
Expression positions SHALL be unchanged as well: `-` SHALL remain a prefix operator there, so that
binary subtraction keeps its current meaning and `a-1` continues to parse as subtraction.

#### Scenario: Negative default on a component property
- **WHEN** a file contains `external component <C x: float64 = -1.0 />`
- **THEN** parsing and type checking SHALL accept the declaration
- **AND** the default SHALL be the value `-1.0`

#### Scenario: Negative match pattern
- **WHEN** a file contains `let classify(n: int) = {if n is { -1 => "neg one" 0 => "zero" else => "other" }}`
- **THEN** parsing and type checking SHALL accept the negative pattern
- **AND** `classify(-1)` SHALL evaluate to `"neg one"`

#### Scenario: Negative suffixed literal
- **WHEN** a property's type is a union with the case `deg { value: float64 } units { deg }` and a file writes `angle=-90deg`
- **THEN** the value SHALL be that case with -90
