## MODIFIED Requirements

### Requirement: A record declares type parameters as leading `type`-typed properties
A plain `type` record declared with braces SHALL accept a property definition whose declared type is the
keyword `type`, and SHALL treat each such definition as a type parameter of the record. The rules
of a component type parameter apply unchanged: type parameter definitions MUST precede every other
property definition, MUST NOT carry a default value, MUST NOT carry a modifier such as `content`,
MUST NOT carry an occurrence suffix on `type` or the `?` mark on the name, MUST NOT take the name of
a primitive type or of the built-in `Element` type, and MUST have a name distinct from every other
type parameter and field of the record. The system SHALL reject a violation of any of these rules
with a diagnostic that names the offending definition. A type parameter SHALL be a type in the
record's own field types, SHALL be rigid there — satisfied only by itself — and SHALL NOT be a field
of the record, a value, or a case of the record's derived property union.

#### Scenario: Record declares a type parameter and uses it in its fields
- **WHEN** a file contains `type Range = { T:type start:T end:T endInclusive:boolean }`
- **THEN** analysis SHALL accept the declaration
- **AND** SHALL treat `T` as a type parameter of `Range` and `start`, `end` and `endInclusive` as its only fields

#### Scenario: Record declares several type parameters
- **WHEN** a file contains `type Pair = { TKey:type TValue:type key:TKey value:TValue }`
- **THEN** analysis SHALL accept the declaration with type parameters `TKey` and `TValue` in that order

#### Scenario: A type parameter composes with suffixes and function types
- **WHEN** a file contains `type Page = { T:type items:T+ next?:T render?:<function item:T />: string }`
- **THEN** analysis SHALL accept the declaration
- **AND** `next` SHALL read as `T?` and `render` as `(<function item:T />: string)?`

#### Scenario: A type parameter after a field is rejected
- **WHEN** a file contains `type Bad = { start:int T:type }`
- **THEN** analysis SHALL reject `T` with a diagnostic saying a type parameter must be declared before every field

#### Scenario: A type parameter with a default, a modifier, or a reserved name is rejected
- **WHEN** a file contains `type A = { T:type = int }` and `type B = { content T:type }` and `type C = { string:type }` and `type D = { Element:type }` and `type E = { T?:type }` and `type F = { T:type+ }`
- **THEN** analysis SHALL reject each declaration with a diagnostic that names the offending definition

#### Scenario: Duplicate names are rejected
- **WHEN** a file contains `type A = { T:type T:type }` and `type B = { T:type T:string }`
- **THEN** analysis SHALL reject the second `T` in each declaration

#### Scenario: A parameter-typed field rejects a concrete default
- **WHEN** a file contains `type Bad = { T:type value:T = "text" }`
- **THEN** analysis SHALL reject the default because `string` does not satisfy the rigid parameter `T`

#### Scenario: A type parameter is not a value or a field
- **WHEN** a file contains `type Box = { T:type value:T }` and `let b = <Box T=int value={1} />` and `let x = b.T`
- **THEN** analysis SHALL reject `b.T` as an unknown field of `Box`
