## MODIFIED Requirements

### Requirement: Named and body content sources are mutually exclusive
The system SHALL reject an invocation that supplies a declaration's content property both as
explicit named property input and as element body content. A spread is not explicit input: when an element
has body content, the body SHALL win over a content property that a spread sets.

#### Scenario: Content property passed twice is rejected
- **WHEN** a file contains `type Foo = { prop1:int content label:string }`
- **AND** a call site contains `<Foo prop1=32 label="named">body text</Foo>`
- **THEN** analysis SHALL reject the invocation because `label` is supplied both by named property
  and by body content

#### Scenario: Body content over a spread
- **WHEN** a file contains `<Card ...saved>New</Card>` and `saved: Card.Props` has the content property's field
- **THEN** analysis SHALL accept the invocation, and the card's content SHALL be `New`

### Requirement: Property-list fragments participate in content-property binding rules
Conditional property-list fragments SHALL participate in the same content-property validation rules
as direct explicit properties. A content property supplied by a property-list fragment MUST be
treated as an explicit named property on every reachable path where that fragment is active, unless a
spread in the fragment supplies it.

#### Scenario: Content property supplied by every branch satisfies required content
- **WHEN** a component declares `content body:Element`
- **AND** a call site contains `<Panel if compact { body=<span /> } else { body=<section /> } />`
- **THEN** type checking SHALL accept the invocation because every reachable branch supplies
  `body`

#### Scenario: Conditional content property conflicts with body content
- **WHEN** a component declares `content body:Element`
- **AND** a call site contains `<Panel if compact { body=<span /> }><Badge /></Panel>`
- **THEN** type checking SHALL reject the invocation because `body` can be supplied by both a named
  property fragment and element body content on the `compact` path

#### Scenario: Mutually exclusive content property branches are accepted
- **WHEN** a component declares `content body:Element`
- **AND** a call site contains `<Panel if compact { body=<span /> } else { body=<section /> } />`
- **THEN** type checking SHALL NOT report a duplicate content-property diagnostic for the mutually
  exclusive `body` branches
