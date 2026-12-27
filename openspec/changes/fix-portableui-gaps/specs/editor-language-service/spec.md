## ADDED Requirements

### Requirement: Language service completes and explains bare cases in braces
Inside braces, where the expected type is a union, the language service SHALL offer its payloadless cases
as bare names beside the visible values. A case with the name of a visible value SHALL be offered in its
qualified form instead, where the file can name the union, and otherwise not at all. Hover, definition and
references SHALL answer for a name that was read as a case as they do for the unbraced form.

#### Scenario: Completion in a branch and in a list
- **WHEN** a client asks for completions in `align={if on { | }}` and in `columns={auto | }`, at the `|`
- **THEN** the items SHALL include the cases of `Align` and `Track` and the visible values

#### Scenario: A value has the name
- **WHEN** a prop `end` is visible at the first of these places
- **THEN** the items SHALL include `end`, the prop, and `Align.end`, the case

#### Scenario: Hover and definition
- **WHEN** a client asks for hover or the definition of `end` in `align={if on { end } else { start }}`, with no value of that name
- **THEN** the result SHALL be the one for `end` in `align=end`
- **AND** references of the case `end`, asked at its declaration, SHALL include this place

### Requirement: Language service explains a tag that is a value
Hover on a tag that calls a function-typed value SHALL report that value: on the last name of
`<theme.button … />` the field and its type, and on an earlier name what that name is in an expression.
Property completion in such a tag SHALL offer the parameters of the function type.

#### Scenario: A template in a field
- **WHEN** `theme.button` has type `<function label: string />: Element`, and a client asks for hover on `button` in `<theme.button />` and for completions after it
- **THEN** hover SHALL show the field with that type, and the completions SHALL include `label`
