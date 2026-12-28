## MODIFIED Requirements

### Requirement: A resolved visualizer carries its editor hints
Each property in a declaration's `visualizer` `properties` list SHALL carry, when a `sourceTree`
request asks for `visualizers`, besides its name and format, an `editor` value holding its resolved
editor hints that fit its type, as the visualizer-declarations capability resolves them: `kind`
(`field` or `dropdown`), `min`, `max`, `step`, `multiline`, `placeholder` and `choices`, each only when set. `choices` SHALL list the choices that fit, in order, each with its
`value` typed as a `setValue` value is (`{ kind: "number", text }` or `{ kind: "string", value }`)
and its `label` when it has one. A hint or choice reported as `editor-hint-mismatch` SHALL be left
out, and a mismatched hint SHALL NOT hide the hint of the same name it would have replaced: its
base visualizer's, an earlier visualizer's or its type's. A resolved `min` above the resolved `max`,
reported as `editor-hint-range`, SHALL leave out both.
An alias's `visualizer` value SHALL carry its own hints the same way. A property with no hints SHALL
carry no `editor` value, and an entry whose only resolved values are hints SHALL carry a `visualizer`
value as one with a format does. The values SHALL round-trip through JSON without loss.

#### Scenario: A number's hints and choices
- **WHEN** a client asks with `visualizers` for the source tree of a document that constructs
  `<Card padding=8px />`, where `Card.padding` is typed `Spacing`, hinted `min=0 max=64`
  with the choices `<ValueChoice value=4 label="sm" />` and `<ValueChoice value=8 label="md" />`
- **THEN** the `properties` entry for `padding` in `Card`'s `visualizer` value SHALL carry an `editor`
  value with the minimum `0`, the maximum `64`, and the choices `4` labeled `sm` and
  `8` labeled `md`

#### Scenario: A mismatched hint is left out
- **WHEN** `Card.title` is a `string` hinted `editor=field placeholder="Title"`, with the choices
  `<ValueChoice value="Hi" />` and `<ValueChoice value=3 />`
- **THEN** the entry for `title` SHALL carry an `editor` value with the placeholder `Title`, the one
  choice `Hi`, and no kind

#### Scenario: An empty range is left out
- **WHEN** `Card.padding` is typed `Spacing`, hinted `min=10 max=0`
- **THEN** the entry for `padding` SHALL carry neither a minimum nor a maximum

### Requirement: The source tree answers value suggestions when asked
A `sourceTree` request SHALL accept an optional `suggestions` boolean, defaulting to false. When it is
false the answer SHALL carry no suggestions and no suggestion keys, and SHALL be unchanged from an
answer without this feature. When it is true, the answer SHALL carry a `suggestions` list, computed
from the same analysis as the rest of the answer, as the value-suggestions capability defines it.
These SHALL carry a `suggestionKey` when their type has a suggestion key: each entry of a
declaration entry's `properties` and `state` lists and of each of its cases' `properties`, and each
value declaration entry for a parameterless top-level `let` that this document declares. A
declaration listed only because a suggestion starts from it SHALL NOT bring keys of its own, nor
the types of its properties. A suggestion key SHALL be an opaque string, and two keys SHALL be equal
exactly when they identify the same declaration. A named value that matches several keys SHALL have an
entry for each. The list SHALL hold only entries whose key some
`suggestionKey` of the answer carries. Each entry SHALL carry:

- `name`: the value as the document would write it, such as `env.space.md`, `brandRed` or
  `d.standardPalette.blue600`;
- `key`: its suggestion key;
- `implicit`: `true` when the key is a union's that reads the value as its implicit case; absent
  otherwise;
- `group`: which group it belongs to and the group's label, as the value-suggestions capability
  says;
- `scope`: for a parameter or state field, the declaration-table index of the top-level component or
  function whose body may use it; absent for every other entry;
- `type`: its type spelled in NX;
- `declaration`: the index in the declaration table of the declaration it starts from, which the
  table SHALL then list;
- `doc`: the doc comment of the field or declaration it names, when it has one;
- `preview`: its value at the defaults, when the value-suggestions capability finds one;
- `self`: the declaration-table indices of the top-level declarations inside which it SHALL NOT be
  offered, as the value-suggestions capability says; absent when there are none.

The entries SHALL be listed in the order the value-suggestions capability gives. The answer SHALL round-trip through JSON without loss, and the wasm snapshot and
`@nx-lang/language-core`'s `sourceTree` SHALL give the same answer the Rust language service gives.

#### Scenario: Asking for suggestions
- **WHEN** a client asks with `suggestions` for the source tree of a document that imports
  `@nx/design` and constructs `<Card padding=8px />`, where `Card.padding` is typed `Spacing`
- **THEN** `Card`'s `padding` property SHALL carry a suggestion key
- **AND** the suggestions with that key SHALL include `env.space.md` with the type `Spacing`

#### Scenario: Without the option nothing changes
- **WHEN** a client asks for the source tree of the same document without `suggestions`
- **THEN** the answer SHALL carry no `suggestions` and no `suggestionKey`

#### Scenario: Parity between Rust and TypeScript
- **WHEN** the wasm SDK's language-service tests compute the source tree of each document in their
  corpus with `suggestions` through the TypeScript service and through the Rust service
- **THEN** the two answers SHALL be equal after JSON round-trip

### Requirement: Suffixed literals and units are described
A suffixed literal's node SHALL carry its text as written, with its suffix and the factor or
fraction it scales by where its site is numeric. A union site's suffixed literal SHALL remain one
literal node and SHALL carry the case it selects. An alias, a union case or a property whose type has units SHALL list
them in the declaration table, and SHALL say where they are optional. An attribute's value that is expected to have such a
type SHALL carry the type, its bounds and its units itself where no declaration that the tree refers to lists the property:
one that overrides an environment value, or in the braces of a `with`.

#### Scenario: A duration
- **WHEN** a document writes `duration=1.5s` at a `Duration` site
- **THEN** its node SHALL carry the value `1.5s`, the suffix `s` and the factor 1000

#### Scenario: Optional or not
- **WHEN** a document constructs an element whose `delay` is typed `Duration` and whose `opacity` is typed `Opacity`, with `optional units`
- **THEN** both properties SHALL list their units, and only `opacity` SHALL say that they are optional

#### Scenario: An override
- **WHEN** a document writes `<Card env.radius.md=8px />`, where `radius.md` is typed `Radius`
- **THEN** the literal's node SHALL carry the type's unit `px`, and so SHALL `9px` in `{base with { pad=9px }}`
- **AND** the literal of `<Card pad=8px />` SHALL NOT, since the entry of `Card` lists `pad`
