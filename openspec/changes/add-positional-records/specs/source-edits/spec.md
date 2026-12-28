## MODIFIED Requirements

### Requirement: A property is added in its element's layout
For `addProperty`, the target SHALL be an element, and the service SHALL write the attribute `name=value`, the
value spelled as `setValue` spells it at an attribute, after the element's last attribute, or after its last
property-list entry when it has a spread, so that the value wins, and in the element's layout: on the tag's
line, after a space, when the element writes its attributes on that line or has none; on a line of its own at
the indentation of the element's other attributes when it writes them a line each. An element of a union's
case SHALL take the union's shared properties and its case's. The service SHALL refuse as `invalidValue` a
property the element already writes, directly or in any branch of a property-list condition or match, one its
declaration does not have, and a content property. An element written by position SHALL be extended as "A
construction by position is edited in place" says, where a content property is a value like any other. A
property that only a spread sets is not one the element writes. It SHALL NOT check the value against the
property's type.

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

### Requirement: A value is set in the spelling its place takes
For `setValue`, the target SHALL be a whole value written as a literal, a bare or qualified union
case, a name, an element, or a color constructor call the color-tooling capability recognizes, such
as `{c.oklch(0.6, 0.2, 250)}`: the value of an attribute, an item of a braced sequence, or the value of
a `let` without parameters. A name is a reference, or a member access whose innermost object is a
reference or `env`, such as `blue`, `standardPalette.blue600` or `env.color.text.muted`, with no
call, index or operator in it; a qualified case such as `Size.small` is a case, not a name. The
service SHALL replace only the target's text, keeping braces written around it except as this
requirement says below, and SHALL spell the value by its kind:

- a string as a double-quoted string literal, its quotes and backslashes escaped and every other
  character, a line break included, written as it is;
- a number as the text the request gives, when that text is an NX numeric literal, signed or not, with or without a
  suffix;
- a boolean as `true` or `false`;
- a case as its bare name, when the name is an identifier other than `true` and `false`; a case
  written qualified, as `{ Size.small }`, SHALL keep its qualifier.
- a name, `{ kind: "name", name }`, as written: one or more dot-separated identifiers, none of them
  `true`, `false` or a keyword, with at least two parts when the first is `env`. It SHALL be written
  in braces at an unbraced place, an attribute value or a `let` value, as `padding={env.space.md}`
  and `let accent: Color = {blue}`, since a bare name there reads as a case, and bare inside braces
  or as a sequence item.

A signed number SHALL be written only where the grammar takes one, an unbraced attribute value or `let` value,
or a value of a construction by position, braced or not, and a case only at an unbraced place, as a qualified
case, or in place of a bare case. Whether a name is a case or a reference SHALL be what the source tree says.
In place of a bare case in a sequence item or inside braces, the case SHALL be written as its bare name when
no visible value has that name, qualified when one has and the file can name the union, and otherwise refused
as `invalidValue`. Everywhere else in a sequence item or inside braces, where `-` reads as an operator and a
bare name may be a reference, the service SHALL refuse the value as `invalidValue`.

When the target is a name or an element that is the whole value of an attribute or a `let` and the
new value is not a name, the service SHALL write the value as at an unbraced place, dropping braces
written around a name: `padding={env.space.md}` set to the number `12` SHALL read `padding=12`. A
literal or case target SHALL keep its braces, as before. A name that breaks the rule above SHALL be
refused as `invalidValue`.

A `name` value SHALL replace any target this requirement admits, a hex color literal, a color
constructor call and an element included, as its whole text, its content included, braced as an
unbraced place needs. A `color` value SHALL keep its current meaning on a hex literal, a color
constructor call or a color element: the color-tooling capability's edit of the written channels,
which keeps the written form and its braces, and which takes precedence over the brace-dropping rule
above. On a name target a `color` value SHALL be written as the color literal it carries, as at an
unbraced place. A `color` value on any other literal or on a case, or any value other than `color`
or `name` on a hex literal or a constructor call, SHALL be refused as `invalidValue`, as today. A
`color` value on a constructor call or a color element the color tooling cannot edit, as one whose
channels are computed or out of range or one in a wider space, SHALL be refused as `notEditable`,
as today, and SHALL NOT be written over it.

The service SHALL NOT check the value against the place's type, nor that a name resolves; a value of
the wrong type, or a name the module cannot see, SHALL be written and then reported by the type
checker as a hand edit would be.

#### Scenario: A string with a quote
- **WHEN** a client sets the string value of `title="Hi"` to `Say "hi"`
- **THEN** the attribute SHALL read `title="Say \"hi\""`

#### Scenario: A braced boolean keeps its braces
- **WHEN** a client sets the boolean value of `iced={true}` to `false`
- **THEN** the attribute SHALL read `iced={false}`

#### Scenario: A case
- **WHEN** a client sets the case value of `size=medium` to `large`
- **THEN** the attribute SHALL read `size=large`

#### Scenario: A number kept as typed
- **WHEN** a client sets the number value of `padding=8` to the text `12.5`
- **THEN** the attribute SHALL read `padding=12.5`

#### Scenario: An item of a sequence
- **WHEN** a client sets the number value of the second item of `let primes:int+ = { 2 3 5 7 }` to
  `4`
- **THEN** the declaration SHALL read `let primes:int+ = { 2 4 5 7 }`

#### Scenario: A negative item of a sequence
- **WHEN** a client sets the number value of the second item of `let primes:int+ = { 2 3 5 7 }` to
  `-4`
- **THEN** the answer SHALL hold no edits and the refusal `invalidValue`

#### Scenario: A name at an attribute
- **WHEN** a client sets the value of `padding=8` to the name `env.space.md`
- **THEN** the attribute SHALL read `padding={env.space.md}`

#### Scenario: A name replaces a name
- **WHEN** a client sets the value of `fill={env.color.accent}` to the name `standardPalette.red600`
- **THEN** the attribute SHALL read `fill={standardPalette.red600}`

#### Scenario: A literal replaces a name
- **WHEN** a client sets the value of `padding={env.space.md}` to the number `12`
- **THEN** the attribute SHALL read `padding=12`

#### Scenario: A name replaces an element
- **WHEN** a client sets the value of `fill=<Paint.color color=#2563eb />` to the name `blue`
- **THEN** the attribute SHALL read `fill={blue}`

#### Scenario: A name in a sequence and a `let`
- **WHEN** a client sets the second item of `let gaps: Spacing+ = { 4 8 }` to the name `env.space.md`,
  the value of `let gap: Spacing = 4` to the name `env.space.sm`, and the value of
  `let accent: Color = #2563eb` to the name `blue`
- **THEN** they SHALL read `let gaps: Spacing+ = { 4 env.space.md }`,
  `let gap: Spacing = {env.space.sm}` and `let accent: Color = {blue}`

#### Scenario: A literal replaces a name at a `let`
- **WHEN** a client sets the value of `let gap: Spacing = {env.space.sm}` to the number `4`
- **THEN** it SHALL read `let gap: Spacing = 4`

#### Scenario: A hex color bound to a token
- **WHEN** a client sets the value of `background=#ffffff` to the name `env.color.surface`
- **THEN** the attribute SHALL read `background={env.color.surface}`

#### Scenario: A color over a token
- **WHEN** a client sets the value of `background={env.color.surface}` to the color `#fafafa`
- **THEN** the attribute SHALL read `background=#fafafa`

#### Scenario: A color constructor bound to a token
- **WHEN** a client sets the value of `fill={c.oklch(0.6, 0.2, 250)}` to the name `env.color.accent`
- **THEN** the attribute SHALL read `fill={env.color.accent}`

#### Scenario: A color on a color element keeps the element
- **WHEN** a client sets the value of `tint=<Color.srgb r=0.2 g=0.4 b=0.8 />` to the color `#336699`
- **THEN** the attribute SHALL stay a `<Color.srgb … />` element, with only its channel fields
  changed as the color-tooling capability edits them

#### Scenario: A color on a computed color element is refused
- **WHEN** a client sets the value of `tint=<Color.srgb r={x} g=0 b=0 />` to the color `#ff0000`
- **THEN** the answer SHALL hold no edits and the refusal `notEditable`, and the element SHALL stay

#### Scenario: A color on a number is refused
- **WHEN** a client sets the value of `padding=8` to the color `#ffffff`
- **THEN** the answer SHALL hold no edits and the refusal `invalidValue`

#### Scenario: Names that cannot be written
- **WHEN** a client sets a value to the name `env.space.2xl`, to `env`, or to `if.x`
- **THEN** each answer SHALL hold no edits and the refusal `invalidValue`

#### Scenario: An expression is still refused
- **WHEN** a client sets the value of `count={total + 1}` to the name `limit`
- **THEN** the answer SHALL hold no edits and the refusal `notEditable`

#### Scenario: A number with a suffix
- **WHEN** a client sets the number value of `opacity=50%` to the text `60%`, and that of `width=12px` to `20`
- **THEN** they SHALL read `opacity=60%` and `width=20`, and the type checker SHALL report the second if `width` takes no plain number

#### Scenario: A negative suffixed item
- **WHEN** a client sets an item of `{ 0deg 90deg }` to `-90deg`
- **THEN** the answer SHALL hold no edits and the refusal `invalidValue`

#### Scenario: A bare case in a list
- **WHEN** a client asks to set the item `auto` of `columns={auto 1fr}` to the case `min`
- **THEN** the source SHALL read `columns={min 1fr}`
- **AND** where a value named `min` is visible and the file can name `Track`, it SHALL read `columns={Track.min 1fr}`

## ADDED Requirements

### Requirement: A construction by position is edited in place
In a construction by position, the value of an attribute SHALL be a whole value for `setValue`. It SHALL be
spelled as an attribute's value is where the construction is unbraced, and as a value inside braces is
otherwise. There, a case that `addProperty` writes SHALL be spelled as one that takes the place of a bare
case: as its bare name, or qualified when a visible value has that name, and refused as `invalidValue` when
the file can't name the union.

`addProperty` SHALL write a value at the end of the parentheses, after a comma where there is a value before
it, when the property has the next position, a content property included. It SHALL otherwise refuse as
`invalidValue`, a base's property included. `remove` of an attribute SHALL remove the last value with the
comma before it, and SHALL refuse any other value as `notEditable`; it SHALL also refuse where the
construction has no name and one value would be left. `move`, and `remove` of an item, SHALL take a
construction by position as they take an element.

#### Scenario: A value
- **WHEN** a client sets `x` to `-5` in `at=(10, 20)` and in `at={(10, 20)}`
- **THEN** the document SHALL read `at=(-5, 20)` and `at={(-5, 20)}`

#### Scenario: The next field
- **WHEN** a client adds `enabled` with `false` to `("s", "Small")` at an `Option` whose fields are `value`, `label`, `enabled` and `hint`
- **THEN** the document SHALL read `("s", "Small", false)`
- **AND** adding `hint` instead SHALL be refused as `invalidValue`

#### Scenario: The last field
- **WHEN** a client removes `enabled` from `("s", "Small", false)`
- **THEN** the document SHALL read `("s", "Small")`
- **AND** removing `label` from it SHALL be refused as `notEditable`

#### Scenario: An item moves
- **WHEN** a client moves the first item of `stops={(0, #f00) (1, #00f)}` to `1`
- **THEN** the document SHALL read `stops={(1, #00f) (0, #f00)}`
