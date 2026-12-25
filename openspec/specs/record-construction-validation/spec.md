# record-construction-validation Specification

## Purpose
Define strict field-name validation behavior for record-compatible construction during type checking
and runtime evaluation.
## Requirements
### Requirement: Record-compatible construction rejects unknown fields
The system SHALL treat NX record-compatible construction as closed by default. Type checking SHALL
reject any supplied field name that is not part of the target's effective declared field set.
Runtime evaluation SHALL perform the same validation before applying defaults, content fields, or
type coercions so direct evaluation paths cannot silently drop stale fields. This requirement
applies to plain records, action records, inherited record shapes, and element-style construction of
record-compatible targets.

#### Scenario: Record literal unknown field is rejected
- **WHEN** source contains `type ChatLinkConfig = { standaloneAppearance:string } let config = ChatLinkConfig { accentColor: "#3b82f6" standaloneAppearance: "split" }`
- **THEN** type checking SHALL reject `accentColor` because it is not a field of `ChatLinkConfig`
- **AND** the diagnostic code SHALL identify the problem as an unknown record field

#### Scenario: Element-style record unknown field is rejected
- **WHEN** source contains `type ChatLinkConfig = { standaloneAppearance:string } let config = <ChatLinkConfig accentColor={"#3b82f6"} standaloneAppearance={"split"} />`
- **THEN** type checking SHALL reject `accentColor` because it is not a field of `ChatLinkConfig`
- **AND** evaluation SHALL NOT produce a `ChatLinkConfig` value with `accentColor` discarded

#### Scenario: Action record unknown field is rejected
- **WHEN** source contains `action SearchSubmitted = { query:string } let action = <SearchSubmitted query={"docs"} source={"toolbar"} />`
- **THEN** type checking SHALL reject `source` because it is not a field of `SearchSubmitted`

#### Scenario: Inherited record construction accepts inherited fields and rejects unrelated fields
- **WHEN** source contains `abstract type AppearanceBase = { variant:string } type SplitAppearance extends AppearanceBase = { links?:string+ } let appearance = <SplitAppearance variant={"split"} links={ "docs" } accentColor={"#3b82f6"} />`
- **THEN** type checking SHALL accept inherited field `variant`
- **AND** type checking SHALL reject `accentColor` because it is not in the effective field set of
  `SplitAppearance`

#### Scenario: Runtime record construction rejects unknown fields when static analysis is bypassed
- **WHEN** runtime evaluation is asked to construct `ChatLinkConfig` from supplied fields
  `standaloneAppearance` and `accentColor`
- **AND** `ChatLinkConfig` declares only `standaloneAppearance`
- **THEN** evaluation SHALL fail with an unknown-record-field runtime error
- **AND** evaluation SHALL NOT return a value that silently omits `accentColor`

### Requirement: Strict record construction preserves defaults and required-field checks
Strict unknown-field validation SHALL NOT remove existing record construction behavior for known
fields. The system SHALL continue to apply defaults, require non-defaulted, non-optional fields, bind
the empty value to an optional field that is not written as `optional-properties` defines, and
coerce compatible values for declared fields after all supplied field names have been validated.

#### Scenario: Defaulted known field still applies
- **WHEN** source contains `type User = { name:string role:string = "member" } let user = <User name={"Ava"} />`
- **THEN** type checking SHALL accept the construction
- **AND** interpretation SHALL include `role = "member"` on the resulting record value

#### Scenario: Missing required known field remains rejected
- **WHEN** source contains `type User = { name:string role:string } let user = <User name={"Ava"} />`
- **THEN** type checking SHALL reject the construction because required field `role` is missing

#### Scenario: Omitted optional known field is empty
- **WHEN** source contains `type User = { name:string nickname?:string } let user = <User name={"Ava"} />`
- **THEN** type checking SHALL accept the construction
- **AND** `user.nickname` SHALL evaluate to the empty value

#### Scenario: Known field type checking still runs after field-name validation
- **WHEN** source contains `type User = { name:string age:int } let user = <User name={"Ava"} age={"old"} />`
- **THEN** type checking SHALL reject `age` because the supplied value is not compatible with `int`

### Requirement: A field's default reads the fields before it
Within the default of a record or union-case field, a name SHALL mean the field of that name declared
before it, if there is one, and otherwise what it means in the module. The inherited fields SHALL come
before the declaration's own. The default's own field and the fields after it SHALL NOT be in scope, and
neither SHALL the fields of another case. A name that means nothing SHALL be reported as an undefined
identifier where it is written. A field SHALL have its declared type in the default, and the default SHALL
be checked against the type of the field it is for. These are the rules for the defaults of component
props, state fields and function parameters.

#### Scenario: A default that reads an earlier field
- **WHEN** a file contains `type Box = { a: int = 3  half: float64 = {a / 2} }` and `<Box />` runs
- **THEN** `half` SHALL be `1.0`, since both operands are integers

#### Scenario: A top-level value that shares a later field's name
- **WHEN** a file contains `let size: string = "top"` and `type O = { label: string = {size}  size: int = 3 }`
- **THEN** it SHALL be accepted, and `<O />` SHALL have the label `top`
- **AND** `type O = { size: int = {size} }` SHALL be an error that names `int` and `string`

#### Scenario: An optional field
- **WHEN** a file contains `type O = { a?: int  b: int = {a} }`
- **THEN** the default SHALL be an error that names `int` and `int?`
- **AND** `{a ?? 0}` SHALL be accepted

#### Scenario: A field declared after the default
- **WHEN** a file contains `type R = { b: int = { a + 1 }  a: int }` and no top-level `a`
- **THEN** `a` SHALL be reported as an undefined identifier
- **AND** so SHALL it be in a case of a union whose other case has a field `a`

