## ADDED Requirements

### Requirement: Language service completes a union's cases after its name
Where the position is the member of a member access in an expression, after a `.` with or without
part of a member written, and the qualifier names a union the document can see, spelled bare or
under an import alias, the completions SHALL be that union's payloadless cases alone, each a `Member`
item named by the case and carrying its doc, in declaration order, unfiltered by what is written.

#### Scenario: Cases after a union's name in braces
- **WHEN** a document declares `type ContactKind = person | business | team` with a doc on
  `business`, and a client requests completions at `<Contact kind={ContactKind.⟨cursor⟩} />`
- **THEN** the items SHALL be `person`, `business` and `team`, in that order, each of kind `Member`
- **AND** `business` SHALL carry its documentation
- **AND** no keyword or other declaration SHALL be offered

#### Scenario: Part of a case written
- **WHEN** a client requests completions at `kind={ContactKind.bu⟨cursor⟩}`
- **THEN** the items SHALL be the same three cases, for the client to filter

#### Scenario: A union reached through an import alias
- **WHEN** a document imports a library as `cl` and requests completions at
  `kind={cl.ContactKind.⟨cursor⟩}`
- **THEN** the items SHALL be the cases of the library's `ContactKind`

#### Scenario: Only payloadless cases
- **WHEN** a union declares `open` and a case `closed { reason:string }`, and a client requests
  completions after its name and a `.` inside braces
- **THEN** the items SHALL be `open` alone

### Requirement: Language service finds a member access from the tree
A member access SHALL be recognised inside closed braces, in the right operand of a binary
expression such as a condition, and in a call argument, on one line or several, from the analyzed
tree rather than from the text before the position. An unclosed brace and a bracket list SHALL NOT
be member accesses for these requirements.

#### Scenario: Cases in a condition
- **WHEN** a component's body holds `{ if mode == Mode.⟨cursor⟩ { <A/> } else { <B/> } }`, where
  `Mode` is a union of payloadless cases
- **THEN** the items SHALL be the cases of `Mode`

#### Scenario: Cases in a call argument
- **WHEN** a client requests completions at `k={ g(ContactKind.⟨cursor⟩) }`
- **THEN** the items SHALL be the cases of `ContactKind`

#### Scenario: A multi-line expression
- **WHEN** the braces that hold `ContactKind.` open on the line before it
- **THEN** the items SHALL be those offered when the whole expression is on one line

#### Scenario: An unclosed brace
- **WHEN** a client requests completions at `<Contact kind={ContactKind.⟨cursor⟩ />`, the brace not
  closed, with no trigger character
- **THEN** the items SHALL be those the position offered before this change

### Requirement: Language service completes a module's declarations after its import alias
Where the position is the member of a member access in an expression and the qualifier is an import
alias, the completions SHALL be the values, functions and unions visible through that alias, each
named without the alias and carrying its kind and doc, and nothing else: no keyword, and no record,
component or action, which cannot continue an expression after the alias.

#### Scenario: A module's declarations through its alias
- **WHEN** a document imports a library as `lib`, which declares `let accent`, a function `darken`,
  a union `Mode` and a record `Card`, and requests completions at `fill={lib.⟨cursor⟩}`
- **THEN** the items SHALL be `accent`, `darken` and `Mode`, without the `lib.`, and not `Card` or
  any keyword

### Requirement: A member access that qualifies nothing completes nothing
Where the position is the member of a member access and its qualifier names no union, import alias
or environment path the document can see, such as a value or a literal, the language service SHALL
offer no completions rather than the general list. Completions after `env.` SHALL be unchanged.

#### Scenario: An unknown qualifier
- **WHEN** a client requests completions at `{nothingHere.⟨cursor⟩}`, where no declaration or alias
  is named `nothingHere`
- **THEN** the language service SHALL offer no completions

#### Scenario: A number before the dot
- **WHEN** a client requests completions at `w={1.⟨cursor⟩}`
- **THEN** the language service SHALL offer no completions

#### Scenario: The environment keeps its completions
- **WHEN** a client requests completions at `{ env.⟨cursor⟩ }` in a document that sees environment
  values
- **THEN** the items SHALL be those environment values, as before

### Requirement: A typed dot completes only where it qualifies something
A completions request SHALL take the trigger character the client reports. When it is `.`, the
language service SHALL answer a member access as the requirements above say, an `env.` path, and a
doc link in a comment, and SHALL offer no completions anywhere else, such as in a number, a range,
text, a string, a tag name or a type annotation. Without a trigger character, or with `<` or `:`,
every other position SHALL be answered as before this change.

#### Scenario: A decimal in a bare attribute
- **WHEN** a client requests completions at `<Box w=1.⟨cursor⟩ />` with the trigger character `.`
- **THEN** the language service SHALL offer no completions

#### Scenario: A range
- **WHEN** a client requests completions at `{ for i in 0..⟨cursor⟩ }` with the trigger character `.`
- **THEN** the language service SHALL offer no completions

#### Scenario: A dot in text or a string
- **WHEN** a client requests completions right after the `.` of `<Text>Done.⟨cursor⟩</Text>`, or of
  `title="a.⟨cursor⟩"`, with the trigger character `.`
- **THEN** the language service SHALL offer no completions

#### Scenario: A dot in a tag name or a type annotation
- **WHEN** a document imports a library as `cl` and a client requests completions at `<cl.⟨cursor⟩`
  or at `let x: cl.⟨cursor⟩` with the trigger character `.`
- **THEN** the language service SHALL offer no completions

#### Scenario: Asking without a trigger
- **WHEN** a client requests completions at `<Text>Done.⟨cursor⟩</Text>` with no trigger character
- **THEN** the items SHALL be those the position offered before this change

#### Scenario: A doc link still completes on a dot
- **WHEN** a client requests completions at `/// See [ContactKind.⟨cursor⟩` with the trigger
  character `.`
- **THEN** the items SHALL be the doc-link candidates offered before this change

### Requirement: Hover on a qualified case is unchanged by member completion
Hover on the member of a complete qualified case SHALL still report the case and its doc, and a
qualifier followed by a `.` and no member SHALL report no hover.

#### Scenario: Hover on a complete qualified case
- **WHEN** a client requests hover on `business` in `{ContactKind.business}`
- **THEN** the hover SHALL report the case and its documentation, as before

#### Scenario: No hover on a missing member
- **WHEN** a client requests hover right after the `.` of `{ContactKind.}`
- **THEN** the language service SHALL report no hover
