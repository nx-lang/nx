## ADDED Requirements

### Requirement: Key clauses and loop keys are scoped
The TextMate grammar and the tree-sitter highlight queries SHALL scope `key` as a declaration
keyword where it begins a record's key clause, and as a control keyword where it follows a `for`
loop's iterable. In a loop header, *the keyword `key`* SHALL be a `key` that follows the end of a
complete operand (a name, a literal, `)` or `}`) and whitespace, and that does not directly follow
`in`, `.` or an operator; any other `key` in a header is a name. The field names in a key clause SHALL be scoped as properties, and the names in a
loop's key expression as the names they are anywhere else in an expression. `key` as a field name,
a parameter, an attribute name, after `.` in a member access, as a loop binding, and in markup text
SHALL keep the scope that position gives any other name or text. In a loop header, a `{` directly
after the keyword `key` SHALL open the key, not the body, and the body SHALL be the next brace; a
`{` after a `key` that is a name SHALL be the body. A loop key is
guaranteed to be scoped when it is on the same line as the loop's `in`; a key that starts a
continuation line SHALL NOT be required to be scoped as a key, and SHALL NOT break the scoping of the
loop body that follows.

#### Scenario: A key clause
- **WHEN** a file contains `type Member = { key { workspace email } email: string workspace: string }`
- **THEN** `key` SHALL be scoped `keyword.declaration.key.nx`
- **AND** `workspace` and `email` inside the clause SHALL be scoped `variable.other.property.nx`

#### Scenario: A single-field key clause on its own line
- **WHEN** a record body's first line is `key email`
- **THEN** `key` SHALL be scoped `keyword.declaration.key.nx` and `email` `variable.other.property.nx`

#### Scenario: A loop key
- **WHEN** an expression contains `for m in members key m.email { … }`
- **THEN** `key` SHALL be scoped `keyword.control.key.nx`
- **AND** `m` and `members` SHALL be scoped `variable.other.readwrite.nx`, and the loop body SHALL
  still be recognized

#### Scenario: A braced loop key
- **WHEN** an expression contains `for m in ms key { m.workspace m.email } { <li /> }`
- **THEN** `key` SHALL be scoped `keyword.control.key.nx`, and `m`, `workspace` and `email` inside the
  key braces as they are in any expression
- **AND** `<li />` SHALL be inside the loop's `meta.control.loop.*` scope, as the body

#### Scenario: `key` as a name
- **WHEN** a file contains `type Pair = { key: string value: int }`, `let k = { pair.key }`,
  `<Row key={item.id} />`, `<p>The key is under the mat</p>`, `for k in key { k }`,
  `for key in keys { key }`, `for m in pair.key { m }` and `for m in xs ?? key { m }`
- **THEN** none of those `key` tokens SHALL be scoped as a keyword
- **AND** in each of the loops, the `{` after the iterable SHALL open the body
