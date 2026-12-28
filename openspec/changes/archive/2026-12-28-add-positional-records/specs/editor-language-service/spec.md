## ADDED Requirements

### Requirement: Language service explains and completes constructions by position
Hover on a value in a construction by position SHALL name its field, with the field's type and documentation,
beside what the value's own hover says. Hover on the opening parenthesis of values without a name, and on the
name of a record or case that is constructed so, SHALL show its declaration. Hover on a positional declaration
SHALL show it with parentheses.

Completion in a value's place SHALL offer what it offers at an attribute of that field, unbraced or in braces
as the construction is. Where a union is expected, completion SHALL offer its positional cases by name with
parentheses. Inside braces, a case whose name a visible function has SHALL be offered by its qualified name,
where the file can name the union, and otherwise not at all. Where an expression can start, it SHALL offer
visible positional records in the same way.

#### Scenario: Hover on a value
- **WHEN** a client asks for hover on `45` in `points={(25, 45)}`
- **THEN** the result SHALL name `y` and its type

#### Scenario: Completion of a value
- **WHEN** the cursor is after the comma in `step=(idle, )`, and the second field is an `Align`
- **THEN** completion SHALL offer the cases of `Align`

#### Scenario: Completion of a case
- **WHEN** the cursor is in `transform=` at a `Transform` site
- **THEN** completion SHALL offer `translate(…)` and `rotate(…)`
