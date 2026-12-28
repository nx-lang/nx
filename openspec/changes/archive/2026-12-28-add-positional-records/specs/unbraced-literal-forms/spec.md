## MODIFIED Requirements

### Requirement: An unresolvable bare name is a diagnostic that names the candidates
When a bare name does not resolve, the system SHALL report an error rather than silently accepting
the name as a string or as an unresolved identifier. The diagnostic SHALL name the expected type,
and SHALL list or suggest the constant cases of that type when it has any. At a type-parameter
site the diagnostic SHALL say that a type name is expected and SHALL suggest a near-matching
visible type when there is one. When the expected type is neither a discriminated union nor a type
parameter, the diagnostic SHALL say so and SHALL indicate the form the site does accept: where a
value of that name is lexically visible **whose own type satisfies the site**, it SHALL direct the
author to the braced form `{name}`, which references the binding; the quoted form SHALL be offered
only where a string satisfies the site; and where neither fits, it SHALL still name the accepted
shape — a literal, or a braced expression. The diagnostic SHALL NOT propose a form the site would
reject.

#### Scenario: Unknown member suggests a near match
- **WHEN** a file contains `type Fit = fill | contain | cover component <Img fit:Fit /> = { <img /> } let v = <Img fit=containt />`
- **THEN** type checking SHALL reject `containt`
- **AND** the diagnostic SHALL report that `containt` is not a case of `Fit` and SHALL suggest
  `contain`

#### Scenario: Payload union case cannot be used as a bare name
- **WHEN** a file contains `type LoadState = idle | failed { message:string } component <View state:LoadState /> = { <div /> } let v = <View state=failed />`
- **THEN** type checking SHALL reject `failed` because that case requires payload construction
- **AND** the diagnostic SHALL direct the author to the element-style form `<LoadState.failed ... />`
- **AND** with `failed(message:string)` in the declaration it SHALL direct the author to `failed(...)`

#### Scenario: Unknown type name at a type-parameter site suggests a near match
- **WHEN** a file contains `type Contact = { name:string } external component <List TItem:type /> let v = <List TItem=Contatc />`
- **THEN** type checking SHALL reject `Contatc`
- **AND** the diagnostic SHALL report that `TItem` expects a type name and SHALL suggest `Contact`

#### Scenario: A visible binding is offered in its braced form
- **WHEN** a file contains `let r = 5` and `let x:int = r`
- **THEN** type checking SHALL reject the bare `r`
- **AND** the diagnostic SHALL direct the author to `{r}`
- **AND** it SHALL NOT propose writing `"r"`, which an `int` site does not accept

#### Scenario: A visible binding whose type does not fit is not offered
- **WHEN** a file contains `let r = 5` and `let x:string = r`
- **THEN** the diagnostic SHALL offer the quoted form `"r"`
- **AND** it SHALL NOT propose `{r}`, which binds an `int` at a `string` site

#### Scenario: A site with nothing to point at still names the accepted form
- **WHEN** a bare name at a non-string site resolves to nothing and no binding of that name is
  visible, as in `let x:int = nosuch`
- **THEN** the diagnostic SHALL name the form the site accepts — a literal, or a braced expression
- **AND** it SHALL NOT propose the braced or the quoted form of that name

#### Scenario: The quoted form is offered only where a string fits
- **WHEN** a bare name that resolves to nothing is written at a site whose expected type is
  `string`
- **THEN** the diagnostic SHALL offer the quoted form
- **AND** where the expected type is a record, a range or another non-string type, it SHALL NOT

### Requirement: An unbraced value is a literal and never an expression
An unbraced value SHALL be a literal, a signed numeric literal, a contextual literal, or a contextual
construction, and SHALL NOT be any other expression form. A contextual construction SHALL be two or more
values in parentheses, `(10, 20)`, or a name directly followed by parentheses with any number of values,
`rotate(45)`, each value written as an unbraced value may be, an element or a braced value included. The first
SHALL construct the record that the site expects, as `positional-records` defines, and the second a case of
the union that it expects, whatever is visible under that name. A contextual literal SHALL be exactly one
identifier: the system SHALL NOT accept a dotted or otherwise qualified name in unbraced value position.
Inside braces a name SHALL be an expression: a visible value of that name first, and a case only where there
is none, as `discriminated-unions` defines. Any future extension of the unbraced value forms SHALL preserve
this invariant, so that an unbraced value can be recognized without consulting lexical scope.

#### Scenario: Qualified name in unbraced position is rejected
- **WHEN** a file contains `type Fit = fill | contain | cover component <Img fit:Fit /> = { <img /> } let v = <Img fit=Fit.cover />`
- **THEN** parsing or validation SHALL reject the property value
- **AND** the diagnostic SHALL direct the author to `fit=cover` or `fit={Fit.cover}`

#### Scenario: Field access in unbraced position is rejected
- **WHEN** a file contains `type Opts = { fit:string } component <Img fit:string /> = { <img /> } let o:Opts = <Opts fit="cover" /> let v = <Img fit=o.fit />`
- **THEN** parsing or validation SHALL reject the property value

#### Scenario: Qualified member access inside braces remains accepted
- **WHEN** a file contains `type Fit = fill | contain | cover component <Img fit:Fit /> = { <img /> } let wide = true let v = <Img fit={if wide { Fit.cover } else { Fit.contain }} />`
- **THEN** type checking SHALL accept the braced conditional
- **AND** `fit={if wide { cover } else { contain }}` SHALL have the same value where no visible value is named `cover` or `contain`

#### Scenario: Values in parentheses
- **WHEN** a `Point` types `at` and a file writes `at=(0, -20)` and `at=({x + 1}, 20)`
- **THEN** both SHALL be a `Point`
- **AND** `at=(x + 1, 20)` SHALL be a syntax error that directs the author to braces
- **AND** `width=(5)` SHALL be a syntax error that directs the author to `width=5`

#### Scenario: A case in parentheses
- **WHEN** `type Step = (state: State, seconds: float64)` types `step`, `State` has the case `idle`, a value `idle` is visible, and a file writes `step=(idle, 20)`
- **THEN** `state` SHALL be the case `State.idle`

#### Scenario: A function call without braces
- **WHEN** a file writes `at=origin(1)`, where `origin` is a visible function that returns a `Point`
- **THEN** the error SHALL direct the author to `at={origin(1)}`

#### Scenario: A record's name without braces
- **WHEN** a file writes `at=Point(1, 2)` at a `Point` site
- **THEN** the error SHALL direct the author to `at=(1, 2)`
- **AND** at any other site where a `Point` fits, such as one typed `object`, it SHALL direct the author to `at={Point(1, 2)}`

#### Scenario: A qualified case without braces
- **WHEN** a file writes `transform=Transform.rotate(45)`
- **THEN** the error SHALL direct the author to `transform=rotate(45)`

## ADDED Requirements

### Requirement: Contextual constructions are accepted where unbraced values are
The system SHALL accept a contextual construction in every place that takes an unbraced value: a property
value, the value of a `let`, a function's result, and the default of a property, a field, a parameter, a state
field or an environment value. A match pattern SHALL NOT take one.

#### Scenario: Defaults, results and values
- **WHEN** a file contains `let start: Point = (10, 20)`, `let origin(): Point = (0, 0)`, `type Box = { at: Point = (0, 0)  turn: Transform = rotate(0) }` and `environment center: Point = (0.5, 0.5)`
- **THEN** each SHALL be accepted

#### Scenario: A pattern
- **WHEN** a file writes `if p is { (0, 0) => "start" else => "" }`
- **THEN** it SHALL be an error that says a pattern can't be a construction
