## ADDED Requirements

### Requirement: `else if` is reported with the form to write
An `else` followed by an `if` without braces SHALL be a syntax error whose message says that NX has no
`else if` and shows the condition list, `if { a => … b => … else => … }`. Where the second `if` is a
match, `else if x is { … }`, it SHALL show `else { if x is { … } }` instead. There SHALL be one error for
a chain, at its first `else if`. The rest of the file SHALL be read as if the second `if` were in braces,
so that the chain causes no other error. This SHALL hold wherever an `if` can be written: in a value, in
an element's content, among an element's properties and in a handler.

#### Scenario: In a value
- **WHEN** a file contains `let f(n: int): int = { if n == 1 { 1 } else if n == 2 { 2 } else { 3 } }`
- **THEN** the only error SHALL be at `else if`, showing the condition list

#### Scenario: Among properties and in content
- **WHEN** an element is written `<Box if a { width=1 } else if b { width=2 } />`, and another has the content `if a { <X/> } else if b { <Y/> }`
- **THEN** each SHALL give that error and no other

#### Scenario: Before a match
- **WHEN** a file contains `if done { 0 } else if state is { idle => 1 busy => 2 }`
- **THEN** the message SHALL show `else { if state is { … } }`

#### Scenario: In text
- **WHEN** an element's text is `<p>or else if you like</p>`
- **THEN** it SHALL stay text
