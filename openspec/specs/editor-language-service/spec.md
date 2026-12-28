# editor-language-service Specification

## Purpose
Define the Rust editor language-service API for NX documents, including workspace snapshots,
diagnostics, document symbols, hover, completions, and stale-result rejection independent of LSP
protocol types.
## Requirements
### Requirement: Language service owns logical editor workspace snapshots
The system SHALL expose a Rust editor language-service API that accepts NX documents as logical
workspace modules independent of LSP protocol types and independent of filesystem-only paths. Each
document in a snapshot SHALL preserve a client URI, a normalized NX module identity, source text,
and a monotonically increasing document version when supplied by the editor client.

#### Scenario: Filesystem document maps to a workspace identity
- **WHEN** a client submits a `file://` NX document from a workspace folder
- **THEN** the language service SHALL preserve the source text under a normalized NX module identity
  derived from the workspace-relative path
- **AND** diagnostics and editor query results for that module SHALL retain enough information to
  map back to the original client URI

#### Scenario: Virtual document does not require filesystem access
- **WHEN** a client submits a virtual NX document with a logical URI such as `nx://tenant/form.nx`
- **THEN** the language service SHALL analyze the submitted source text without requiring a file
  with that identity to exist on disk
- **AND** diagnostics and editor query results SHALL use the submitted logical identity and URI

### Requirement: Language service returns editor diagnostics from static analysis
The language service SHALL expose diagnostics for a workspace snapshot by reusing NX static
analysis, including syntax validation, lowering, scope resolution, type checking, and workspace
import diagnostics. Returned diagnostics SHALL include severity, message, code when available,
primary range, and any secondary labels that can be represented as related locations.

#### Scenario: Static analysis diagnostics are projected for editors
- **WHEN** a workspace snapshot contains an NX type error
- **THEN** the language service SHALL return an editor diagnostic for the affected document
- **AND** the diagnostic SHALL preserve the NX diagnostic severity, code, message, and source range

#### Scenario: Diagnostics are cleared when a document becomes valid
- **WHEN** a document version previously produced diagnostics
- **AND** a later version of the same document analyzes with no diagnostics
- **THEN** the language service SHALL report an empty diagnostics list for that document version

### Requirement: Language service exposes document symbols
The language service SHALL expose document symbols for top-level NX declarations that can be
identified from the parsed and lowered module, including functions, values, records, unions,
actions, components, and top-level root elements where applicable.

#### Scenario: Top-level declarations become document symbols
- **WHEN** a document declares a component, a record type, and a root function
- **THEN** the language service SHALL return document symbols for each top-level declaration
- **AND** each symbol SHALL include the declaration name, kind, selection range, and enclosing range

### Requirement: Language service resolves editor queries against the analyzed document
The language service SHALL determine the context of a position query from the analyzed document —
its parsed syntax tree and lowered module — rather than from the text preceding the position on its
own line. Resolution SHALL identify the innermost NX construct enclosing the position, including a
declaration, a reference to one, a component tag, a property name, a property value, a type
annotation, and an expression.

Because context comes from analysis rather than from line text, results SHALL NOT depend on how a
construct is distributed across lines: a construct written across several lines SHALL resolve to the
same context as the same construct written on one line. Where a position encloses no construct the
language service can identify, it SHALL report no result for that query rather than fall back to a
context-free answer.

#### Scenario: Multi-line opening tag offers the same property completions as a single-line one
- **WHEN** a client requests completions at a property-name position inside an element opening tag
  for a known component
- **AND** the opening tag is written across several lines, so the tag's `<` is not on the line the
  position is on
- **THEN** the language service SHALL offer that component's undeclared properties
- **AND** the completions SHALL match those offered for the same tag written on a single line

#### Scenario: Multi-line opening tag offers contextual member completions
- **WHEN** a client requests completions immediately after `=` in a property value position whose
  declared type is a discriminated union
- **AND** the opening tag is written across several lines
- **THEN** the language service SHALL offer the constant cases of that union, as bare names

#### Scenario: Supplied properties are recognized anywhere in the opening tag
- **WHEN** a client requests completions at a property-name position in an opening tag written
  across several lines
- **AND** a property has already been supplied on a different line of that same opening tag
- **THEN** the language service SHALL NOT offer that already-supplied property

#### Scenario: Type completions are offered in a multi-line signature
- **WHEN** a client requests completions at a type annotation position in a component or function
  signature whose property list spans several lines
- **THEN** the language service SHALL offer primitive NX type names and visible type names
- **AND** it SHALL NOT offer the declaration keyword completions used outside a type position

#### Scenario: A position inside no identifiable construct yields no contextual result
- **WHEN** a client requests a position query at a position the language service cannot resolve to
  an NX construct
- **THEN** the language service SHALL report no result for that query

### Requirement: Language service exposes hover information
The language service SHALL expose hover information at positions where NX can identify a declaration,
reference, type annotation, component tag, property, or expression with known metadata. Hover
results SHALL be conservative: if the language service cannot determine useful information, it
SHALL return no hover rather than fabricate incomplete semantic data.

Where the resolved position has a type known to NX static analysis, the hover result SHALL report
that type. Where the resolved position is a declaration, the hover result SHALL report the
declaration's signature in addition to its symbol kind. Hover SHALL be available at a reference to a
declaration, not only at the declaration itself.

Where the resolved position names a property of a component visible to the document, the hover
result SHALL report the type that component declares for that property. Where the resolved position
names a type, the hover result SHALL report the declaration that name resolves to, or identify the
type where NX defines it rather than the workspace. Where the position is a place a name may go but
none has been written — an empty property slot, an annotation with no type — the language service
SHALL report no result, because a position that names nothing has nothing to report.

Hover SHALL answer at every position a name is *written*, not only where a name is used. A parameter
of a function or of an element-style function, a field of a record type, a case of a union, and a
field of a union case's payload are each declarations written by the author, and the hover result at
one SHALL report what kind of thing it is and the type it declares.

Where the resolved position is the member of a member-access expression, the hover result SHALL
report that member and the type the access has. The member SHALL be answered on the same terms as
the expression it belongs to; the position SHALL NOT report the type of the receiver.

Where the resolved position is a property value in which a name has been written, the hover result
SHALL report what that name resolves to against the property's declared type, on the same terms as
the same name written at any other position of that type. Only a value slot with nothing written in
it reports no result. A declared default is such a position: a bare name written as the default of
a record field or a component property SHALL report what the same name reports in a value slot.

Where a declaration carries no written type annotation but NX static analysis inferred one for it,
the hover result SHALL report the inferred type. Where the resolved position names a union, the
hover result SHALL report the union's cases; where it names a record type, the hover result SHALL
report the record's fields and their declared types. This is the same obligation already met for a
component's properties.

#### Scenario: Hover over declaration shows declaration information
- **WHEN** a client requests hover on the name of a function declaration
- **THEN** the language service SHALL return hover content identifying the symbol kind and available
  signature or type information

#### Scenario: Hover over a component declaration reports its signature
- **WHEN** a client requests hover on the name of a component declaration that accepts properties
- **THEN** the language service SHALL return hover content identifying it as a component
- **AND** the content SHALL include the component's properties and their declared types

#### Scenario: Hover over a reference reports the referenced declaration
- **WHEN** a client requests hover on a component tag naming a component declared elsewhere in the
  workspace snapshot and visible to the document
- **THEN** the language service SHALL return hover content for the declaration that tag resolves to

#### Scenario: Hover over an expression reports its inferred type
- **WHEN** a client requests hover on an expression whose type NX static analysis inferred, such as
  a parameter referenced in a function body
- **THEN** the language service SHALL return hover content reporting that inferred type

#### Scenario: Hover over a literal reports its type
- **WHEN** a client requests hover on a literal value written in a position NX static analysis typed
- **THEN** the language service SHALL return hover content reporting that literal's type
- **AND** the result SHALL be the same wherever in the literal the position falls

#### Scenario: Hover over a property name reports its declared type
- **WHEN** a client requests hover on a property name written in the opening tag of an element whose
  tag names a component visible to the document
- **THEN** the language service SHALL return hover content identifying the position as a property
- **AND** the content SHALL report the type that component declares for that property

#### Scenario: Hover over a type annotation reports the type it names
- **WHEN** a client requests hover on a type name written in a type annotation
- **THEN** the language service SHALL return hover content for the declaration that name resolves
  to, or identify it as a primitive or built-in type where it names one

#### Scenario: Hover at a slot with no name written returns no result
- **WHEN** a client requests hover at an empty property slot in an opening tag, or at a type
  annotation with no type written in it yet
- **THEN** the language service SHALL return no hover result

#### Scenario: Hover on unknown syntax returns no result
- **WHEN** a client requests hover on a position where no useful NX metadata is available
- **THEN** the language service SHALL return no hover result

#### Scenario: Hover on an expression with no inferred type returns no result
- **WHEN** a client requests hover on an expression in a document whose analysis did not produce a
  type for it, such as an expression inside a declaration with a syntax error
- **THEN** the language service SHALL return no hover result rather than an incomplete one

#### Scenario: Hover answers inside an element whose tag resolves to nothing
- **WHEN** a document contains `let <Row count:int /> = <div>{count + 1}</div>` and `div` names no
  declaration visible to the document
- **AND** a client requests hover on `count` inside that interpolation
- **THEN** the language service SHALL return hover content reporting `int`
- **AND** the result SHALL be the same one reported for `count` written outside the element

#### Scenario: Hover over a member of a member access reports the member
- **WHEN** a document declares a record type with a `name` field of type `string`
- **AND** a client requests hover on `name` in an expression `user.name`
- **THEN** the language service SHALL return hover content identifying `name` as a property of that
  record and reporting `string`

#### Scenario: Hover over a function parameter declaration reports the parameter
- **WHEN** a client requests hover on the name of a parameter in a function declaration, or on the
  name of a parameter in an element-style function declaration
- **THEN** the language service SHALL return hover content identifying the position as a parameter
  and reporting its declared type

#### Scenario: Hover over a record field declaration reports the field
- **WHEN** a client requests hover on the name of a field written in a record type declaration
- **THEN** the language service SHALL return hover content identifying the position as a field of
  that record and reporting its declared type

#### Scenario: Hover over a union case declaration reports the case
- **WHEN** a client requests hover on the name of a case written in a union declaration
- **THEN** the language service SHALL return hover content identifying the position as a case of
  that union
- **AND** where the case declares a payload, hover on a payload field name SHALL report that field
  and its declared type

#### Scenario: Hover over a qualified union case reports the case
- **WHEN** a document declares a union `Role` with a case `admin`
- **AND** a client requests hover on `admin` in the qualified form `{Role.admin}`
- **THEN** the language service SHALL return hover content reporting that union case
- **AND** the result SHALL be the one reported at the case's own declaration, at a bare name
  written where `Role` is expected, and at a bare name written in a property's value slot — one
  concept reported one way at every position that names it
- **AND** an expression that merely has a union case as its type, such as a read of a value
  declared with one, SHALL NOT be reported as a case

#### Scenario: Hover over a bare property value reports what the name resolves to
- **WHEN** a document declares a union `Role` with a case `admin` and a component with a property
  of type `Role`
- **AND** a client requests hover on `admin` in `<Card role=admin />`
- **THEN** the language service SHALL return hover content reporting the union case that name
  resolves to
- **AND** the result SHALL be the one reported for the same bare name written at a declaration of
  type `Role`

#### Scenario: Hover over an unannotated value declaration reports its inferred type
- **WHEN** a client requests hover on the name of a value declaration written without a type
  annotation, whose type NX static analysis inferred
- **THEN** the language service SHALL return hover content reporting that inferred type

#### Scenario: Hover over a union declaration reports its cases
- **WHEN** a client requests hover on the name of a union declaration
- **THEN** the language service SHALL return hover content identifying it as a union
- **AND** the content SHALL list the union's cases

#### Scenario: Hover over a record type declaration reports its fields
- **WHEN** a client requests hover on the name of a record type declaration
- **THEN** the language service SHALL return hover content identifying it as a record
- **AND** the content SHALL list the record's fields and their declared types

### Requirement: Hover content is markdown written in NX
Hover content SHALL be markdown. Where the content includes a signature, a type, or any other
fragment of NX, that fragment SHALL be emitted in a fenced code block tagged `nx`, so that a client
which highlights NX renders it as code rather than as prose.

Every such fragment SHALL be spelled the way NX spells it. A hover SHALL NOT introduce a keyword,
punctuation, or ordering that does not appear in the language — the fragment shown for a declaration
is the declaration as an author would write it. A function type SHALL be spelled as source spells
it, `<function Name:Type ... />: Result`, parenthesized under a suffix, and never in an arrow form.

A hover SHALL state what kind of thing the position is exactly once. Where the kind is not evident
from the NX fragment itself, it SHALL be written as a parenthesized prefix on the fragment's own
line rather than as a separate sentence repeating the fragment.

#### Scenario: A function declaration's hover shows an NX signature
- **WHEN** a client requests hover on the name of a function declared
  `let add(count:int): int = ...`
- **THEN** the hover content SHALL contain a fenced code block tagged `nx`
- **AND** the fenced content SHALL spell the declaration as `let add(count:int): int`
- **AND** the hover content SHALL NOT describe the declaration with the word `function`, which is
  a keyword only inside a function type

#### Scenario: A type alias declaration's hover shows an NX signature
- **WHEN** a client requests hover on the name of a declaration `type Size = int`
- **THEN** the fenced content SHALL spell it as `type Size = int`

#### Scenario: An element-style function's hover shows an NX signature
- **WHEN** a client requests hover on the name of a declaration
  `let <Panel title:string /> = <div />`
- **THEN** the fenced content SHALL spell it as `let <Panel title:string />`

#### Scenario: A position whose kind is not evident states it once
- **WHEN** a client requests hover on a function parameter `count` of declared type `int`
- **THEN** the fenced content SHALL read `(parameter) count: int`
- **AND** the hover content SHALL state the word `parameter` exactly once

#### Scenario: A function-typed property's hover shows the function type
- **WHEN** a client requests hover on the property `Row` of a declaration
  `component <Section Row:(<function Item:Contact Index:int />: DrawnNode)? /> = { ... }`
- **THEN** the fenced content SHALL read `(property) Section.Row: (<function Item:Contact Index:int />: DrawnNode)?`, qualified by the
  declaring component as every property hover is
- **AND** the hover content SHALL NOT contain `=>`

#### Scenario: A function name used as a value hovers as its declaration
- **WHEN** a client requests hover on `ContactRow` in `ItemTemplate={ContactRow}` where
  `let <ContactRow Item:Contact Index:int />: DrawnNode = ...` is declared
- **THEN** the fenced content SHALL spell the declaration as `let <ContactRow Item:Contact Index:int />: DrawnNode`

### Requirement: Language service exposes conservative completions
The language service SHALL expose completion items based on the current document context. MVP
completion sources SHALL include NX keywords, primitive type names, visible top-level declarations,
component or tag names, component property names, and the members or payloadless cases of a
property's declared type, when the current syntax context and available metadata make those
completions valid.

Element and property lookup SHALL follow the import graph of the document being edited, preserving
import aliases and the identity of the declaring module. Completions SHALL NOT be drawn from
declarations that are not visible to that document, and SHALL NOT be selected by matching a
declaration name against an authored tag as plain text.

#### Scenario: Type position includes primitive and visible type completions
- **WHEN** a client requests completions in an NX type annotation position
- **THEN** the language service SHALL include primitive NX type names
- **AND** it SHALL include visible record, union, component, or action type names that are
  available in the current workspace snapshot

#### Scenario: Component property position includes property completions
- **WHEN** a client requests completions inside an element opening tag for a known component
- **THEN** the language service SHALL include undeclared properties accepted by that component
- **AND** it SHALL NOT include properties already supplied in that opening tag

#### Scenario: A property completion's detail shows the property as hover does
- **WHEN** a client requests completions inside an opening tag for `<Card title:string subtitle?:string tags?:string+ />`
- **THEN** the detail of `title` SHALL be `title: string`
- **AND** the detail of `subtitle` SHALL be `subtitle?: string`, keeping the mark on the name
- **AND** the detail of `tags` SHALL be `tags?: string+`

#### Scenario: Property value position includes contextual member completions
- **WHEN** a client requests completions immediately after `=` in a property value position whose
  declared type is a discriminated union
- **THEN** the language service SHALL include the constant cases of that union, as bare names
- **AND** it SHALL NOT include lexically visible variables or unrelated declarations, which cannot
  appear unbraced in that position

#### Scenario: Property value position without a nominal type offers no member completions
- **WHEN** a client requests completions after `=` in a property value position whose declared type
  is not a discriminated union, or whose element or property is unknown
- **THEN** the language service SHALL offer no contextual member completions for that position

#### Scenario: Member completions are offered for an element reached through an import alias
- **WHEN** a client requests completions after `=` on a property of an element written under an
  import alias, such as `<ui.Img fit=`
- **THEN** the language service SHALL resolve the element through that alias
- **AND** it SHALL offer the members of the property's declared type

#### Scenario: Declaration completions do not offer the removed enum keyword
- **WHEN** a client requests completions in declaration position
- **THEN** the language service SHALL NOT offer `enum` as a declaration keyword

#### Scenario: Completions are not drawn from declarations the document cannot see
- **WHEN** another document in the workspace declares a type sharing a name with one used by the
  document being edited, and is not imported by it
- **THEN** the language service SHALL NOT offer members of that other declaration

### Requirement: Language service rejects stale editor results
The language service SHALL associate diagnostics and query results with the snapshot or document
version used to compute them. Editor integrations SHALL be able to determine whether a result is
stale relative to a newer submitted document version.

#### Scenario: Older diagnostic result is superseded by a newer edit
- **WHEN** document version 3 is submitted while analysis for version 2 is still running
- **THEN** the language service SHALL preserve enough version metadata for the integration layer to
  avoid publishing version 2 diagnostics over version 3 state

### Requirement: Language service analyzes a snapshot against a program build context
A workspace snapshot SHALL be constructible with a program build context, and every query over that
snapshot — diagnostics, document symbols, hover, and completions — SHALL see the library modules
that context makes visible under the same visibility rules the compiler applies when building a
program with that context. A snapshot constructed without a context SHALL behave as one built with an
empty context.

#### Scenario: Hover resolves a library component
- **WHEN** a snapshot is built with a build context whose registry loaded a library declaring a
  component
- **AND** a client requests hover on a tag naming that component in a snapshot document
- **THEN** the language service SHALL return that component's signature

#### Scenario: Completions offer library declarations
- **WHEN** a client requests completions at a tag-name position in a document of such a snapshot
- **THEN** the language service SHALL offer the library's visible components
- **AND** WHEN a client requests completions at a property-name position inside a tag naming a
  library component, it SHALL offer that component's undeclared properties

#### Scenario: Diagnostics honor library types
- **WHEN** a snapshot document uses a library component correctly
- **THEN** the language service SHALL NOT report the component or its properties as unresolved
- **AND** WHEN the document supplies a property value of the wrong type, the language service SHALL
  report the same type diagnostic the compiler reports

#### Scenario: Snapshot without a context sees no libraries
- **WHEN** a snapshot is built without a build context
- **THEN** names declared only in a library SHALL be treated as unresolved

### Requirement: Editor positions are UTF-16 code unit offsets
The language service SHALL interpret the character component of an incoming text position as a
zero-based offset within its line counted in UTF-16 code units, and SHALL express the character
component of every outgoing position the same way. Byte offsets carried alongside a range SHALL
remain UTF-8 byte offsets into the document text.

#### Scenario: Query after a non-BMP character resolves correctly
- **WHEN** a line reads `let s = "😀" + name` and a client requests hover with the character offset
  that an editor counting UTF-16 units reports for `name`
- **THEN** the language service SHALL resolve the position to `name`

#### Scenario: Returned range counts UTF-16 units
- **WHEN** the language service returns a range for a construct that follows a non-BMP character on
  its line
- **THEN** the range's character offsets SHALL count that character as two units
- **AND** the range's byte offsets SHALL count it as four bytes

#### Scenario: Offsets past the end of a line clamp
- **WHEN** a client requests a position whose character offset exceeds the line's length in UTF-16
  units
- **THEN** the language service SHALL treat it as the end of that line

#### Scenario: ASCII behavior is unchanged
- **WHEN** a document contains only ASCII text
- **THEN** every position and range SHALL be identical to the values reported before this
  requirement

### Requirement: Language service offers and describes handler properties
The language service SHALL treat a handler property as a declared property.
This requirement refines "Language service exposes conservative completions" and "Language service
exposes hover information" for one kind of property rather than stating a second rule for them: a
component accepts an `on<Emit>` property for each action it emits, its own and those it inherits,
and the compiler checks a handler bound there like any other property. The language service SHALL
treat it as one, so completions and hover SHALL answer at an `on<Emit>` name on the terms those two
requirements already set for a declared property — offered where the opening tag has not supplied
it, looked up through the same import graph and inheritance chain, so an emit declared on a base in
another module is offered on a component that extends it. Hover on a written `on<Emit>` name SHALL
name the action the handler handles, which is what a declared property's type would say.

#### Scenario: Property completions include a handler for each emit
- **WHEN** a component `Toggle` declares `emits { Toggled { value:boolean } }` and extends an abstract
  component that declares `emits { Tapped { } }`
- **AND** a client requests completions at a property-name position inside `<Toggle />`
- **THEN** the completions SHALL include `onToggled` and `onTapped` alongside `Toggle`'s declared
  properties

#### Scenario: A bound handler is not offered again
- **WHEN** the opening tag already binds `onTapped`
- **THEN** property-name completions in that tag SHALL NOT offer `onTapped`
- **AND** they SHALL still offer `onToggled`

#### Scenario: Hover over a handler property names its action
- **WHEN** a client requests hover on `onToggled` written in the opening tag of a `Toggle` element
- **THEN** the hover content SHALL identify `Toggle.onToggled` as a property
- **AND** it SHALL name `Toggle.Toggled` as the action the handler handles

### Requirement: Hover shows a declaration's documentation
A hover SHALL show a documented declaration's documentation.
Where a hover reports a documented declaration or member — at the place it is declared or at any
position that refers to it, including a reference into another module, an imported library, or the
prelude — the hover content SHALL include the documentation after the fenced NX fragment. The
fragment SHALL remain first and unchanged. A declaration or member with no documentation SHALL hover
exactly as it did before documentation existed.

In the documentation a hover shows, a doc link that resolves SHALL be shown as its label in a code
span, without its brackets. A doc link that does not resolve SHALL be shown as written.

#### Scenario: Hover on a documented declaration shows its documentation
- **WHEN** a client requests hover on the name of `let add(count:int): int = ...` whose documentation
  is `Adds one.`
- **THEN** the hover content SHALL contain the fenced block spelling `let add(count:int): int`
- **AND** the hover content SHALL contain `Adds one.` after that block

#### Scenario: Hover on a reference shows the declaration's documentation
- **WHEN** a client requests hover on a call of `add` in another module that imports it
- **THEN** the hover content SHALL contain the documentation of `add`

#### Scenario: Hover on a property in an element tag shows the property's documentation
- **WHEN** a component declares the property `placeholder:string   /// Hint text.` and a client
  requests hover on `placeholder` in `<SearchBox placeholder="Find" />`
- **THEN** the hover content SHALL contain `Hint text.`

#### Scenario: Hover on a union case shows the case's documentation
- **WHEN** a union case `idle` has the documentation `No search has run yet.` and a client requests
  hover on `LoadState.idle` in an expression
- **THEN** the hover content SHALL contain `No search has run yet.`

#### Scenario: Hover on a library declaration shows its documentation
- **WHEN** a library declaration has documentation and a client requests hover on a reference to it
  from a document that imports the library
- **THEN** the hover content SHALL contain that documentation

#### Scenario: A resolved doc link is shown as code
- **WHEN** a hover shows documentation containing `See [renderNotice].` and the link resolves
- **THEN** the hover content SHALL contain ``See `renderNotice`.``

### Requirement: Hover on a doc link reports its target
A hover at a doc link inside a doc comment SHALL report what a hover at a reference to the link's
target reports. A hover at a doc link that does not resolve SHALL report no result.

#### Scenario: Hover on a doc link reports the linked declaration
- **WHEN** a doc comment contains `[renderNotice]` and a client requests hover on `renderNotice`
  inside it
- **THEN** the hover content SHALL be the hover content for a reference to `renderNotice`

#### Scenario: Hover on an unresolved doc link reports nothing
- **WHEN** a client requests hover inside `[Missing]` in a doc comment and no visible name `Missing`
  exists
- **THEN** the language service SHALL report no result

### Requirement: Completion items carry documentation
A completion item for a documented declaration, component property, or union case SHALL carry that
declaration's documentation as markdown, rendered as hover renders it. An item for something with no
documentation SHALL carry none.

#### Scenario: A property completion carries the property's documentation
- **WHEN** a client requests completions inside the opening tag of a component that declares
  `placeholder:string   /// Hint text.`
- **THEN** the `placeholder` item SHALL carry the documentation `Hint text.`
- **AND** its detail SHALL be unchanged

#### Scenario: A declaration completion carries its documentation
- **WHEN** a client requests completions where a documented top-level declaration is visible
- **THEN** that declaration's item SHALL carry its documentation

#### Scenario: A case completion carries the case's documentation
- **WHEN** a client requests completions after `=` for a property whose type is a union with a
  documented constant case
- **THEN** that case's item SHALL carry its documentation

### Requirement: Doc link names are completed
Inside a `///` doc comment, after an open `[` outside a code span, the language service SHALL
complete the name of a doc link the way the link is resolved. With no `.` written yet, it SHALL
offer the members of the declarations the documentation belongs to or belongs within, innermost
first, and then every visible declaration. After `Type.` or `Type.case.`, it SHALL offer the members
of what that names: a record's fields and a component's properties, `state` fields, and `emits`
entries, inherited ones included, a union's cases, and a case's payload fields. Each item SHALL
carry the documentation of what it names. Anywhere else in a comment, ordinary or doc, the service
SHALL offer no completions.

#### Scenario: A doc link completes the owner's members, then visible declarations
- **WHEN** a client requests completions after `[` in a trailing doc comment on a component's
  property `start`, in a component with a `state` field `count`, in a document that also declares
  `helper`
- **THEN** the items SHALL begin with `start` and `count`, and SHALL include `helper`
- **AND** they SHALL NOT include keywords

#### Scenario: A qualified doc link completes the members of what it names
- **WHEN** a client requests completions after `[LoadState.i` in a doc comment, where `LoadState`
  is a union of `idle`, documented `Nothing has run.`, and `failed { message:string }`
- **THEN** the items SHALL be `idle` and `failed`, and `idle` SHALL carry `Nothing has run.`
- **AND** after ``[`LoadState.failed.`` the only item SHALL be `message`

#### Scenario: A comment offers no completions outside a doc link
- **WHEN** a client requests completions in a `//` comment, in a doc comment outside a `[`, inside a
  code span, in a link's destination, or in a block comment
- **THEN** the service SHALL offer no completions

### Requirement: Language service resolves standard library declarations
Every query over a workspace snapshot SHALL see a standard library that a snapshot document imports,
by a written import or through the snapshot's implicit imports, whether or not the snapshot was
constructed with a build context. Diagnostics SHALL match those the compiler reports for the same
documents, besides the editor-only warnings the language service adds: `editor-hint-range` for a
range that only merging visualizer hints empties. Completions SHALL offer a standard library's
declarations only in a document that has the library in scope, under the names its import form gives
them, and each completion item SHALL carry the declaration's documentation. Hover on a standard library declaration, or on a field of one,
SHALL show its signature and documentation under a label that identifies it as a standard library
declaration and names the library. Completion of an import path SHALL NOT be required.

#### Scenario: Hover on an imported standard library type
- **WHEN** a snapshot with no build context holds one document containing `import "@nx/agent"` and `let a = <Agent name="support">Be brief.</Agent>`
- **AND** a client requests hover on the tag name `Agent`
- **THEN** the answer SHALL show the `Agent` record's declaration and documentation
- **AND** SHALL label it as a declaration of the standard library `@nx/agent`

#### Scenario: Completions inside a standard library element
- **WHEN** a client requests completions at a property-name position inside `<Agent name="support" ` in such a document
- **THEN** the answer SHALL offer `description`, `model`, `documents`, `tools`, `limits` and `instructions`, each with its documentation

#### Scenario: A subtype's inherited properties are offered
- **WHEN** a client requests completions at a property-name position inside `<FunctionTool ` in such a document
- **THEN** the answer SHALL offer `function`, `name` and `description`

#### Scenario: Nothing is offered without an import
- **WHEN** a snapshot holds one document with no import and no implicit imports, and a client requests completions at a tag-name position
- **THEN** the answer SHALL NOT offer `Agent`, `Tool` or any other declaration of `@nx/agent`

#### Scenario: An implicit import puts the library in scope
- **WHEN** a snapshot is constructed with implicit imports `["@nx/agent"]` and a document with no import line uses `<Agent name="support">Be brief.</Agent>`
- **THEN** diagnostics SHALL be empty
- **AND** hover on `Agent` SHALL answer as in the first scenario

#### Scenario: An unknown standard library is reported in the editor
- **WHEN** a snapshot document contains `import "@nx/automation"`
- **THEN** diagnostics SHALL carry the unknown-standard-library diagnostic at the import

### Requirement: Language service completes and describes environment values
The language service SHALL offer, after `env.` in an expression and in an element's attribute
position, the environment values the module can see, each with its type and its documentation, and
after `env.name.` the fields of the value's record type. Hover on an `env.` read or override SHALL
show the declaration with its type and default, and its documentation. Hover on a function, value or
component SHALL list the environment values its body reads directly or through the functions and
values it calls. Hover on a top-level `provide` or on a `provide` block's `env with` SHALL list the
environment values and field paths it sets, and for a bundle SHALL list what the bundle sets,
following `with` steps, so the line can be read without opening the bundle. Go to definition is not
part of this requirement: the language service has no definition query yet, and environment values
get one when it does.

#### Scenario: Completion after `env.`
- **WHEN** a module that imports `design.nx`, which exports `environment space: int = 4`, has the
  cursor after `env.` inside an element's attributes
- **THEN** the completions SHALL include `space` with the type `int`

#### Scenario: Hover lists what a component reads
- **WHEN** `component <Badge /> = { <Text value={label()} /> }`, `let label() = { env.locale }`,
  and the cursor is on `Badge`
- **THEN** the hover SHALL say that `Badge` reads `env.locale`

#### Scenario: Hover on a bundle provide lists what it sets
- **WHEN** `brand.nx` exports `let theme: env.Update = <env.Update radius=12
  color=<SemanticColors.Update accent=#e11d48 /> />`, the main module contains `provide env with
  brand.theme`, and the cursor is on that line
- **THEN** the hover SHALL say that it sets `env.radius` and `env.color.accent`

### Requirement: Language service completes and explains `with`
The language service SHALL offer, after `with {` and between entries of a field list, the fields of
the left side's type with their types and documentation, and after `name.` in an entry the fields of
that field's record type; for an `env.Update` left side, and after `provide env with … with {`, it
SHALL offer the environment values the module can see. Hover on `with` SHALL show the type being
patched.

#### Scenario: Field completion in a field list
- **WHEN** the cursor is after `{ <User name="Ada" /> with { ` in a module declaring
  `type User = { name: string email?: string }`
- **THEN** completion SHALL offer `name` and `email` with their types

#### Scenario: Hover on `with`
- **WHEN** the cursor is on `with` in `{ <User name="Ada" /> with { name="Bo" } }`
- **THEN** the hover SHALL show `User`

### Requirement: Language service describes and completes keys
Hover on a record SHALL show its key clause as the first line of the record's body, written as the
author would write it: `key email`, or `key { workspace email }`. Hover on a field name inside a key
clause SHALL report that field as hover on the field's declaration does, including a field the record
inherits. Inside a key clause, completion SHALL offer the record's effective fields that the clause
does not already name, inherited fields included, and nothing else. After a `for` loop's iterable, completion SHALL
offer `key` among its keywords.

#### Scenario: Hover shows the key clause
- **WHEN** a client hovers `Member` in `type Member = { key { workspace email } email: string workspace: string }`
- **THEN** the hover SHALL show `type Member = {` followed by the lines `key { workspace email }`,
  `email: string` and `workspace: string`

#### Scenario: Hover on a key field
- **WHEN** a client hovers `id` in the key clause of `type Member extends Entity = { key id name: string }`,
  where `Entity` declares `id: string`
- **THEN** the hover SHALL report the field `id: string` of `Entity`

#### Scenario: Completion inside a key clause
- **WHEN** a client requests completions with the cursor after `workspace` inside the clause of
  `type Member extends Entity = { key { workspace } email: string workspace: string }`, where
  `Entity` declares `id: string`
- **THEN** the language service SHALL offer `id` and `email`
- **AND** SHALL NOT offer `workspace`, keywords or other declarations

### Requirement: Language service completes and explains spreads
After `...` in a property list, completion SHALL offer `props` where it is defined and the element has a
property for one of the props, and the values in scope whose type is a record or update record with no field
that the element lacks. Where an entry can start, completion SHALL offer `...props` while the component has
inherited props that it does not use. Hover on a spread SHALL show the properties that it sets, with their
types, and which of them later entries override; for `...props` it SHALL also name the props that the element
has no property for. Completion of property names SHALL still offer a property that only an earlier spread
sets, and SHALL NOT offer one that a later spread always sets.

#### Scenario: Completion after the dots
- **WHEN** the cursor is after `<Pressable ...` in a component that extends `UIElement`, in a module that declares `let pressLook = <Pressable.Props.Update enabled=false />` and `let title = "Hi"`
- **THEN** completion SHALL offer `props` and `pressLook`, and not `title`

#### Scenario: Hover
- **WHEN** the cursor is on `...props` in `<Pressable ...props opacity=0.5 />`, in a component with a prop `label` that `Pressable` lacks
- **THEN** the hover SHALL list the props it passes, say that `opacity` is overridden, and say that `label` is not passed

### Requirement: Language service completes and explains bare cases in braces
Inside braces, where the expected type is a union, the language service SHALL offer its payloadless cases
as bare names beside the visible values. A case with the name of a visible value SHALL be offered in its
qualified form instead, where the file can name the union, and otherwise not at all. Hover SHALL answer for
a name that was read as a case as it does for the unbraced form.

#### Scenario: Completion in a branch and in a list
- **WHEN** a client asks for completions in `align={if on { | }}` and in `columns={auto | }`, at the `|`
- **THEN** the items SHALL include the cases of `Align` and `Track` and the visible values

#### Scenario: A value has the name
- **WHEN** a prop `end` is visible at the first of these places
- **THEN** the items SHALL include `end`, the prop, and `Align.end`, the case

#### Scenario: Hover
- **WHEN** a client asks for hover on `end` in `align={if on { end } else { start }}`, with no value of that name
- **THEN** the result SHALL be the one for `end` in `align=end`

### Requirement: Language service explains a tag that is a value
Hover on a tag that calls a function-typed value SHALL report that value: on the last name of
`<theme.button … />` the field and its type, and on an earlier name what that name is in an expression.
Property completion in such a tag SHALL offer the parameters of the function type.

#### Scenario: A template in a field
- **WHEN** `theme.button` has type `<function label: string />: Element`, and a client asks for hover on `button` in `<theme.button />` and for completions after it
- **THEN** hover SHALL show the field with that type, and the completions SHALL include `label`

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

