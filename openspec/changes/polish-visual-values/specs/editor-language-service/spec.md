## ADDED Requirements

### Requirement: Language service completes a union's cases after its name
Where the position is the member of a member access in an expression, after a `.` with or without
part of a member written, and the qualifier names a union the document can see, spelled bare or
under an import alias, the completions SHALL be that union's payloadless cases alone, each a `Member`
item named by the case and carrying its doc, in declaration order, unfiltered by what is written.

#### Scenario: Cases after a union's name in braces
- **WHEN** a document declares `type ChatIdentityKind = person | business | team` with a doc on
  `business`, and a client requests completions at `<ChatIdentity kind={ChatIdentityKind.⟨cursor⟩} />`
- **THEN** the items SHALL be `person`, `business` and `team`, in that order, each of kind `Member`
- **AND** `business` SHALL carry its documentation
- **AND** no keyword or other declaration SHALL be offered

#### Scenario: Part of a case written
- **WHEN** a client requests completions at `kind={ChatIdentityKind.bu⟨cursor⟩}`
- **THEN** the items SHALL be the same three cases, for the client to filter

#### Scenario: Cases outside an attribute
- **WHEN** a client requests completions at `let k = { ChatIdentityKind.⟨cursor⟩ }`, or at
  `if mode == Mode.⟨cursor⟩ { … }` inside a component's body
- **THEN** the items SHALL be the cases of that union

#### Scenario: A union reached through an import alias
- **WHEN** a document imports a library as `cl` and requests completions at
  `kind={cl.ChatIdentityKind.⟨cursor⟩}`
- **THEN** the items SHALL be the cases of the library's `ChatIdentityKind`

#### Scenario: Only payloadless cases
- **WHEN** a union declares `open` and a case `closed { reason:string }`, and a client requests
  completions after its name and a `.` inside braces
- **THEN** the items SHALL be `open` alone

#### Scenario: A multi-line expression
- **WHEN** the braces that hold `ChatIdentityKind.` open on the line before it
- **THEN** the items SHALL be those offered when the whole expression is on one line

### Requirement: Language service completes a module's declarations after its import alias
Where the position is the member of a member access in an expression and the qualifier is an import
alias, the completions SHALL be the declarations visible through that alias, each named without the
alias and carrying its kind and doc, and nothing else.

#### Scenario: A module's declarations through its alias
- **WHEN** a document imports `@nx/graphics` as `g` and requests completions at `fill={g.⟨cursor⟩}`
- **THEN** the items SHALL include `Paint` and `Color`, without the `g.`, and no keyword

### Requirement: A dot that qualifies nothing completes nothing
Where the position follows a `.` and the qualifier names no union, import alias or environment path
the document can see, or the `.` is in text, a string or a number rather than a member access, the
language service SHALL offer no completions rather than the general list. Completions after `env.`
SHALL be unchanged.

#### Scenario: An unknown qualifier
- **WHEN** a client requests completions at `{nothingHere.⟨cursor⟩}`, where no declaration or alias
  is named `nothingHere`
- **THEN** the language service SHALL offer no completions

#### Scenario: A dot in text
- **WHEN** a client requests completions right after the `.` of `<Text>Done.⟨cursor⟩</Text>`
- **THEN** the language service SHALL offer no completions

#### Scenario: The environment keeps its completions
- **WHEN** a client requests completions at `{ env.⟨cursor⟩ }` in a document that sees environment
  values
- **THEN** the items SHALL be those environment values, as before

### Requirement: Hover on a qualified case is unchanged by member completion
Hover on the member of a complete qualified case SHALL still report the case and its doc, and a
qualifier followed by a `.` and no member SHALL report no hover.

#### Scenario: Hover on a complete qualified case
- **WHEN** a client requests hover on `business` in `{ChatIdentityKind.business}`
- **THEN** the hover SHALL report the case and its documentation, as before

#### Scenario: No hover on a missing member
- **WHEN** a client requests hover right after the `.` of `{ChatIdentityKind.}`
- **THEN** the language service SHALL report no hover
