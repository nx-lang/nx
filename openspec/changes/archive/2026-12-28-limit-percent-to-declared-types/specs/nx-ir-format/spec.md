## MODIFIED Requirements

### Requirement: The prelude is an ordinary NX IR module
The prelude SHALL be an NX IR module like any library module: it SHALL have one image, under its
reserved identity, holding its own declarations, and a module that references a prelude declaration
— by constructing it, by a nominal type reference, or as a derived declaration's target — SHALL list
the prelude in its module table and reference the declaration through that slot. No prelude
declaration SHALL be copied into another module's image. The prelude's module-table entry SHALL
carry the compiler's prelude version, which names the prelude's contract rather than its text: it
SHALL be bumped when a declaration's shape changes and SHALL be left unchanged by an edit that
changes none, one that adds a declaration included. A runtime's prelude SHALL therefore be accepted by that version and by the
declarations it holds. An emit request SHALL produce the prelude's image when it names the
prelude's identity, and an emit request for every module SHALL include it exactly when some module
of the program references it; the file name an image is written under SHALL be derived from the
identity as for any module and SHALL be valid on every supported platform. A module that references
no prelude declaration SHALL be byte-for-byte what it was before the prelude existed.

#### Scenario: A range expression links against the prelude
- **WHEN** NX source contains `let r() = { 1..5 }`
- **AND** NX IR is emitted for the program
- **THEN** the module table SHALL list the prelude's identity with the compiler's prelude version
- **AND** the body of `r` SHALL be a record construction of `Range` through the prelude's slot with `start`, `end` and `endInclusive`
- **AND** the module's own declaration list SHALL NOT include `Range`

#### Scenario: The prelude image holds the declaration once
- **WHEN** an emit request names the prelude's identity
- **THEN** the emitted image SHALL declare the record `Range` with `start` and `end` typed `object` and `endInclusive` typed `boolean`, and its derived update record and property union

#### Scenario: Every-module emission includes the prelude only when used
- **WHEN** an emit request lists every module of a program in which one module uses a range expression
- **THEN** the emitted images SHALL include the prelude's
- **AND** the same request for a program that uses no prelude declaration SHALL NOT include it

#### Scenario: An unused prelude leaves no trace
- **WHEN** NX IR is emitted for a program that uses no prelude declaration
- **THEN** each image SHALL be identical to the image the same compiler emitted before the prelude existed

#### Scenario: A field typed by `Percentage`
- **WHEN** NX source declares `type Bill = { tax:Percentage }`
- **THEN** the image SHALL type `tax` as `float64` and SHALL NOT list the prelude for it
