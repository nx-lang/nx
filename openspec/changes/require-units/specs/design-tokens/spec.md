## MODIFIED Requirements

### Requirement: `@nx/design` is an unstable standard library of token types and tokens
The system SHALL provide a standard library `@nx/design`, imported as `import "@nx/design"`, that depends only
on `@nx/color` and the prelude, is free of diagnostics, and states in its source header and reference page
that it is `unstable`. It SHALL export the value types `Color` (the `@nx/color` type), `Spacing`, `Radius`,
`BorderWidth`, `FontSize`, `LineHeight`, `FontWeight`, `FontFamily`, `Opacity` and `Duration` as constrained
aliases, and the records `Easing`, `Shadow` and `TextStyle`. `Easing` SHALL be positional, as
`positional-records` defines, in the order of CSS's `cubic-bezier`: `x1`, `y1`, `x2`, `y2`. `Shadow` and
`TextStyle` SHALL NOT be. Each alias SHALL stay transparent to type checking, so a value of its base type is
accepted where it is expected; a number written there follows "Token types declare their units".

#### Scenario: A spacing value accepts a number by name
- **WHEN** a module imports `@nx/design` and declares `let size: float64 = 12` and `let gap: Spacing = {size}`
- **THEN** analysis SHALL accept both

#### Scenario: A constraint is enforced
- **WHEN** a module declares `let weight: FontWeight = 0`
- **THEN** analysis SHALL report the value as outside the type's constraint

#### Scenario: A curve
- **WHEN** a module declares `let snappy: Easing = (0.2, 0, 0, 1)`
- **THEN** it SHALL equal `<Easing x1=0.2 y1=0 x2=0 y2=1 />`

### Requirement: The semantic tokens are environment values with a usable default theme
`@nx/design` SHALL export these environment values:
- `colorMode: ColorMode`, where `ColorMode` is `light | dark` and the default is `light`.
- `color: SemanticColors` with the roles `background`, `surface`, `surfaceMuted`, `text` (a
  `TextColors` with `normal`, `muted` and `disabled`), `border`, `focus`, `accent`, `onAccent`,
  `danger`, `onDanger`, `warning`, `onWarning`, `success` and `onSuccess`.
- `space: SpaceScale` with the steps `none`, `xxs`, `xs`, `sm`, `md`, `lg`, `xl`, `xxl` and `xxxl`.
- `radius: RadiusScale` with the steps `none`, `sm`, `md`, `lg`, `xl` and `full`.
- `borderWidth: BorderWidthScale` with the steps `thin` and `thick`.
- `font: Fonts` with `family` (`sans`, `mono`), `size` (`xs` to `xxxl`) and `weight` (`regular`,
  `medium`, `semibold`, `bold`).
- `text: TextStyles` with the roles `caption`, `body`, `label`, `title`, `heading`, `display` and
  `code`.
- `shadow: ShadowScale` with the steps `sm`, `md` and `lg`.
- `motion: Motion` with `duration` (`fast`, `normal`, `slow`) and `easing` (`standard`, `enter`,
  `exit`).

Every scale SHALL be nondecreasing from its smallest step to its largest. The defaults of `color`
and `shadow` SHALL depend on `env.colorMode` and give a light and a dark theme. The defaults of `text` SHALL be built from
`env.font`, so an override of a font scale reaches every text role that uses it.

#### Scenario: The color roles follow the color mode
- **WHEN** a module evaluates `env.color.background`, and `provide env.colorMode=dark { env.color.background }`
- **THEN** the first SHALL be a light color and the second a dark one

#### Scenario: A text role follows the font scale
- **WHEN** a module evaluates `provide env.font.size.md=20px { env.text.body.size }`
- **THEN** the result SHALL be `20`

### Requirement: Token types declare their units
`Duration` SHALL declare `units { ms s=1000 }`, and `Spacing`, `Radius`, `BorderWidth` and
`FontSize` SHALL declare `units { px }`, where a `px` is one layout unit. A number written at these
needs its unit. `Opacity` and `LineHeight` SHALL declare `optional units { %=0.01 }`.

#### Scenario: Written with units
- **WHEN** a file writes `<Durations fast=100ms normal=0.2s slow=0 />`
- **THEN** the values SHALL be 100, 200 and 0

#### Scenario: Written without units
- **WHEN** a file writes `let gap: Spacing = 12` and `let slow: Duration = 300`
- **THEN** each SHALL be a `missing-unit` error, the first offering `12px` and the second `300ms` and `300s`

#### Scenario: Fractions
- **WHEN** a file writes `50%` at an `Opacity` site and `150%` at a `LineHeight` site
- **THEN** the values SHALL be 0.5 and 1.5, as they are for `0.5` and `1.5`

#### Scenario: A percentage of nothing
- **WHEN** a file writes `50%` at a `Spacing` site
- **THEN** it SHALL be an error that lists `px`

### Requirement: Libraries extend the core with environment values of their own
The library's reference page and the style guide SHALL define these extension rules for a UI
library:
- **Component tokens:** the library declares them as its own environment values, whose defaults
  read the core tokens.
- **Missing roles:** a role the core lacks goes in an environment value of the library's own, with a
  default derived from a core role.
- **No subtyping:** a library does not extend the core's record types to add roles.

A conformance program SHALL show a library's component token following an override of the core
token its default reads.

#### Scenario: A component token follows the core
- **WHEN** a library declares `environment button: ButtonTokens = <ButtonTokens fill={env.color.accent} />`
- **AND** a body reads `env.button.fill` inside `provide env.color.accent=#15803d { … }`
- **THEN** the read SHALL give `#15803d`

#### Scenario: A theme tunes one library
- **WHEN** the main module applies a bundle that sets `button=<ButtonTokens.Update radius=9999px />`
- **THEN** `env.button.radius` SHALL be `9999`, and a core radius the bundle does not set, such as
  `env.radius.sm`, SHALL keep its default
