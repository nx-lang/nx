## MODIFIED Requirements

### Requirement: A property is added in its element's layout
For `addProperty`, the target SHALL be an element, and the service SHALL write the attribute
`name=value`, the value spelled as `setValue` spells it at an attribute, after the element's last
attribute, or after its last property-list entry when it has a spread, so that the value wins, and in the
element's layout: on the tag's line, after a space, when the element writes its
attributes on that line or has none; on a line of its own at the indentation of the element's other
attributes when it writes them a line each. An element of a union's case SHALL take the union's
shared properties and its case's. The service SHALL refuse as `invalidValue` a property the element
already writes, directly or in any branch of a property-list condition or match, one its declaration
does not have, and a content property. A property that only a spread sets is not one the element writes. It SHALL NOT check the value against the property's type.

#### Scenario: On one line
- **WHEN** a client adds `iced` with the boolean `true` to `<Drink code="LAT" name="Latte" />`
- **THEN** the document SHALL read `<Drink code="LAT" name="Latte" iced=true />`

#### Scenario: A property per line
- **WHEN** a client adds `price` with the number `5.25` to an element written with `code="CBR"` and
  `name="Cold brew"` each on its own line, indented four spaces
- **THEN** the document SHALL hold `price=5.25` on a new line after `name="Cold brew"`, indented four
  spaces, and nothing else SHALL change

#### Scenario: A property already written
- **WHEN** a client adds `name` to `<Drink code="LAT" name="Latte" />`
- **THEN** the answer SHALL hold no edits and the refusal `invalidValue`

#### Scenario: A property written under a condition
- **WHEN** a client adds `iced` to `<Drink code="A" if flag { iced=true } />`
- **THEN** the answer SHALL hold no edits and the refusal `invalidValue`

#### Scenario: A union case's element
- **WHEN** a client adds `pumps` with the number `2` to `<Extra.syrup flavor="mocha" />`, where the
  case `syrup` declares `flavor` and `pumps`
- **THEN** the document SHALL read `<Extra.syrup flavor="mocha" pumps=2 />`

#### Scenario: Overriding a spread
- **WHEN** a client adds `padding` with the number `24` to `<Box ...cardLook />`
- **THEN** the document SHALL read `<Box ...cardLook padding=24 />`

#### Scenario: A spread in a fragment
- **WHEN** a client adds `padding` with the number `24` to `<Box gap=4 if raised { ...cardLook } />`
- **THEN** the document SHALL read `<Box gap=4 if raised { ...cardLook } padding=24 />`

### Requirement: A property is removed with its separating space
For `remove`, the target SHALL be an attribute, a spread, or an item as "An item is removed with its lines"
says. The service SHALL remove the attribute or spread and the whitespace that separates it from the attribute
or tag before it, and a `//` comment that follows it on its line; when it stands alone on
its line, the service SHALL remove that whole line. A comment on the line above SHALL stay. The
service SHALL NOT check that the property, or the ones that a spread sets, may be left out.

#### Scenario: On one line
- **WHEN** a client removes `size=large` from `<Drink code="CBR" size=large iced={true} />`
- **THEN** the element SHALL read `<Drink code="CBR" iced={true} />`

#### Scenario: On its own line
- **WHEN** a client removes an attribute that stands alone on its line in an element written one
  attribute per line
- **THEN** that line SHALL be gone and every other line SHALL be unchanged

#### Scenario: With a comment after it
- **WHEN** a client removes `a=1` from a line that reads `  a=1 // note`
- **THEN** the whole line, comment included, SHALL be gone

#### Scenario: A spread
- **WHEN** a client removes the spread in `<Box ...cardLook padding=24 />`
- **THEN** the document SHALL read `<Box padding=24 />`
