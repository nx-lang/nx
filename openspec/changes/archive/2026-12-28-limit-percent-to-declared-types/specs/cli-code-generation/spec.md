## MODIFIED Requirements

### Requirement: Generated contracts refer to prelude types without redeclaring them per module
The C# `typegen` emitter SHALL render a prelude record that an exported contract references
— or one of its derived companions — as the hand-written SDK type for that
declaration, named by the `Nx` prefix over the name typegen gives it: `global::NxLang.Nx.NxRange<…>`
for `Range`, `global::NxLang.Nx.NxRange_update<…>` for `Range.Update`, and
`global::NxLang.Nx.NxRange_property` for `Range.Property`. It SHALL render a prelude alias as the type
it stands for: `double` for `Percentage`. What a name in a dependency's alias means SHALL be decided where
that alias was written. Their type arguments SHALL be mapped as
`typegen` maps them anywhere else, and no declaration of a prelude type SHALL be emitted into the
generated namespace. The TypeScript emitter SHALL emit each prelude declaration the output
references, generated from the prelude's own declaration through the ordinary emitters, exactly once
per generation: into the shared helper module beside `NxRecord` for library output, and inline for
single-file output, and SHALL emit none when the output references none. A module that declares its
own type under a prelude name, exported or not, SHALL have that name, and its companions' names, rendered as its own
generated types rather than the prelude's. Resolution SHALL be per module: a declaration of the
generating library hides a prelude name in every one of its modules, because a same-library peer is
visible without an import, while an `import` hides it only in the module that wrote it. A prelude name in
a field that an update companion inherits from another module SHALL be the prelude's without a warning. Where
the generating module hides the name, an alias SHALL be rendered as the type it stands for, and a record or
one of its companions SHALL be a warning that says so.

#### Scenario: C# maps a range to the SDK type
- **WHEN** NX source declares `export type Slider = { range:<Range T=float64/> marks?:<Range T=int/>+ }`
- **AND** a caller requests C# output
- **THEN** the generated `Slider` SHALL declare `Range` as `global::NxLang.Nx.NxRange<double>` and `Marks` as a nullable list of `global::NxLang.Nx.NxRange<long>`
- **AND** the output SHALL NOT declare a type named `Range` or `NxRange`

#### Scenario: TypeScript library output declares `Range` once in the helper module
- **WHEN** a library has two modules that each export a record with a field typed `<Range T=int/>`
- **AND** a caller requests TypeScript output
- **THEN** the helper module SHALL export `Range<T>` with `start` and `end` typed `T` and `endInclusive` typed `boolean`
- **AND** each generated module SHALL import `Range` from the helper module and type its field `Range<number>`

#### Scenario: TypeScript single-file output inlines `Range`
- **WHEN** a single NX file exports a record with a field typed `<Range T=float64/>` and a caller requests TypeScript output
- **THEN** the one generated file SHALL declare `Range<T>` and type the field `Range<number>`

#### Scenario: Output that uses no prelude type is unchanged
- **WHEN** NX source references no prelude type
- **THEN** the generated C# and TypeScript SHALL be what they were before the prelude existed

#### Scenario: A module's own `Range` is generated as its own
- **WHEN** NX source declares `export type Range = { low:int high:int }` and `export type Chart = { bounds:Range }`
- **THEN** both languages SHALL generate that `Range` record and type `bounds` with it

#### Scenario: A contract field typed by a prelude companion
- **WHEN** NX source declares `export type Patch = { change:<Range.Update T=int/> which:Range.Property }`
- **THEN** the generated TypeScript SHALL type `change` as `Range_update<number>` and `which` as `Range_property`, and SHALL declare both beside `Range`
- **AND** the generated C# SHALL type `Change` as `global::NxLang.Nx.NxRange_update<long>` and `Which` as `global::NxLang.Nx.NxRange_property`
- **AND** neither output SHALL warn that a companion has nowhere to resolve to

#### Scenario: A module that imports a foreign `Range` leaves its sibling the prelude's
- **WHEN** a library has one module that imports a dependency's `Range` and a sibling module that declares a field typed `<Range T=int/>` with no import
- **THEN** the importing module's field SHALL be the dependency's generated type
- **AND** the sibling's field SHALL be the prelude's: `global::NxLang.Nx.NxRange<long>` in C#, and the helper module's `Range<number>` in TypeScript

#### Scenario: A contract field typed by `Percentage`
- **WHEN** NX source declares `export type Bill = { tax:Percentage discount?:Percentage }`
- **THEN** the generated C# SHALL type `Tax` as `double` and `Discount` as `double?`
- **AND** the generated TypeScript SHALL declare `export type Percentage = number` once and type both fields with it

#### Scenario: A dependency's alias, with a `Percentage` on either side
- **WHEN** a dependency declares `export type TaxRate = Percentage`, and a library types a field with the imported `TaxRate`
- **THEN** the generated C# SHALL type the field as `double`, also where the library has a `Percentage` of its own
- **AND** where the dependency has a `Percentage` of its own, the field SHALL have that generated type

#### Scenario: A `Percentage` inherited from another module
- **WHEN** a record's base is in another module and has a field typed `Percentage`
- **THEN** the field of the generated update companion SHALL be a `double` in C# and a `Percentage` in TypeScript, with no warning
- **AND** where the record's own module has another `Percentage`, the TypeScript field SHALL be a `number`
