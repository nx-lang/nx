## MODIFIED Requirements

### Requirement: An unbraced value is a literal and never an expression
An unbraced value SHALL be a literal, a signed numeric literal, or a contextual literal, and SHALL NOT be
any other expression form. A contextual literal SHALL be exactly one identifier: the system SHALL NOT
accept a dotted or otherwise qualified name in unbraced value position. Inside braces a name SHALL be an
expression: a visible value of that name first, and a case only where there is none, as
`discriminated-unions` defines. Any future extension of the unbraced value forms SHALL preserve this
invariant, so that an unbraced value can be recognized without consulting lexical scope.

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
