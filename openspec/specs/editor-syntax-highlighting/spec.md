# editor-syntax-highlighting Specification

## Purpose

Defines the TextMate scopes the NX grammar assigns to NX source, and to the hover annotation lines
editors render in NX-tagged code blocks, so that editors and themes that consume the published
grammar colorize NX declarations consistently. This capability covers element-shaped declarations —
components and `let` functions — their modifiers, property lists, `emits` and `state` groups, the
requirement that a declaration's scopes never leak past the declaration's terminator, and the
parenthesized-kind lines hover writes for positions NX source has no spelling for.
## Requirements
### Requirement: Element-shaped declarations are scoped as declarations

The grammar SHALL recognize a component or `let` function declaration whose signature is written in
element form, and SHALL scope the declared name as a type declaration rather than as an element
reference. The grammar SHALL accept every combination of the `private`/`export` visibility
modifiers with the `abstract` and `external` modifiers, in the order the language permits, and SHALL
assign each modifier its own keyword scope. The `extends` base name SHALL be scoped as a type
reference.

Recognition SHALL NOT depend on the signature fitting on one line, on the signature having no
default values, or on the signature having no `emits` or `state` group.

#### Scenario: External component declaration is scoped as a declaration
- **WHEN** a file contains `export external component <Text extends UiCommon` followed by a property
  list and a closing `/>`
- **THEN** `export` SHALL be scoped `storage.modifier.visibility.nx`
- **AND** `external` SHALL be scoped `storage.modifier.external.nx`
- **AND** `component` SHALL be scoped `keyword.declaration.component.nx`
- **AND** `Text` SHALL be scoped `entity.name.type.nx` and SHALL NOT be scoped `entity.name.tag.nx`
- **AND** `extends` SHALL be scoped `keyword.declaration.extends.nx`
- **AND** `UiCommon` SHALL be scoped `entity.name.type.nx`

#### Scenario: Abstract external component declaration is scoped as a declaration
- **WHEN** a file contains `export abstract external component <UiCommon` followed by a property list
  and a closing `/>`
- **THEN** `abstract` SHALL be scoped `storage.modifier.abstract.nx`
- **AND** `external` SHALL be scoped `storage.modifier.external.nx`
- **AND** `UiCommon` SHALL be scoped `entity.name.type.nx`

#### Scenario: Element-shaped function declaration is scoped as a declaration
- **WHEN** a file contains `export let <Row gap: float64 = 0.0 content child: Element /> : Element = <HStack />`
- **THEN** `let` SHALL be scoped `keyword.declaration.let.nx`
- **AND** `Row` SHALL be scoped as a declared name and SHALL NOT be scoped `entity.name.tag.nx`
- **AND** the declaration's return type `Element` SHALL be scoped `entity.name.type.nx`

An attribute name SHALL be scoped `entity.other.attribute-name.nx` even when it is spelled the same
as a keyword, and its `=` and value SHALL be scoped as for any other attribute. The same keyword in
a position where it is not an attribute name SHALL keep its keyword scope.

#### Scenario: Element references keep their element scope
- **WHEN** a file contains the element reference `<Button x=1 y=2/>` in a value position
- **THEN** `Button` SHALL be scoped `entity.name.tag.nx`
- **AND** `x` SHALL be scoped `entity.other.attribute-name.nx`

#### Scenario: Attribute named after a keyword
- **WHEN** a file contains `<Question type = "multiple" />`, or the same attribute inside a
  property-list `if`
- **THEN** `type` SHALL be scoped `entity.other.attribute-name.nx` and SHALL NOT be scoped
  `keyword.declaration.type.nx`
- **AND** the `=` SHALL be scoped `keyword.operator.assignment.nx`
- **AND** `"multiple"` SHALL be scoped `string.quoted.double.nx` rather than left unscoped
- **AND** `type` in `export type Mode = light | dark` SHALL still be scoped
  `keyword.declaration.type.nx`

### Requirement: Declaration property lists are scoped independent of layout

Within an element-shaped declaration signature, the grammar SHALL scope each property's name, its
optional mark, its annotation colon, its type, its type suffix, and its default value, whether the
property list is written on one line or spread across many. A property name SHALL be scoped
`variable.other.property.nx`. The `?` that marks a property optional (`subtitle?:string`) SHALL be
scoped `keyword.operator.optional.nx` as a token of its own adjacent to the name: it SHALL NOT be
folded into the name's scope and SHALL NOT be folded into the colon's. The annotation colon SHALL be
scoped `punctuation.separator.type.annotation.nx` and SHALL NOT be folded into the type's scope. A
primitive type SHALL be scoped `support.type.primitive.nx` and a user-defined type
`entity.name.type.nx`, in each case covering the complete type name. The `?`, `+` and `*` occurrence
suffixes SHALL be scoped `keyword.operator.type-modifier.nx`; `[]` is not a type suffix and SHALL NOT
receive that scope.

A type in any annotation position — a signature property, a record property, or a value definition —
SHALL be scoped by the same rule, so that the same type text receives the same scopes in all three.
In particular `?` SHALL be a type modifier after a type, the optional mark after a property name and
before its colon, and the presence operator after a value expression, as "The presence operators are
scoped as operators" requires; position alone SHALL decide which.

A property's type SHALL receive the same scope whether or not a default value follows it, and a
default value SHALL receive the same scope whether the property's type is primitive or
user-defined.

A parenthesized function parameter is the same `PropertyDefinition` production as a signature
property, and SHALL be scoped by the same rules — its name `variable.other.property.nx`, its optional
mark, its type by the shared annotation rule, and its default by the `RhsExpression` rule.

#### Scenario: Property with a user-defined type and a contextual default
- **WHEN** a declaration signature contains the property line `format: TextFormat = plain`
- **THEN** `format` SHALL be scoped `variable.other.property.nx`
- **AND** the `:` SHALL be scoped `punctuation.separator.type.annotation.nx`
- **AND** the complete identifier `TextFormat` SHALL be scoped `entity.name.type.nx`
- **AND** no part of `TextFormat` SHALL be scoped `entity.other.attribute-name.nx`
- **AND** `plain` SHALL be scoped `variable.other.enummember.nx`

#### Scenario: Property with a primitive type and a numeric default
- **WHEN** a declaration signature contains the property line `letterSpacing: float64 = 0.0`
- **THEN** the complete identifier `float64` SHALL be scoped `support.type.primitive.nx`
- **AND** `=` SHALL be scoped `keyword.operator.assignment.nx`
- **AND** `0.0` SHALL be scoped `constant.numeric.float.nx`

#### Scenario: Property with type suffixes
- **WHEN** a declaration signature contains the property lines `colors: Color+` and `tags: string*`
- **THEN** `Color` SHALL be scoped `entity.name.type.nx` and `string` `support.type.primitive.nx`
- **AND** the `+` and the `*` SHALL each be scoped `keyword.operator.type-modifier.nx`

#### Scenario: Optional property mark
- **WHEN** a declaration signature contains the property lines `color?: Color` and `items?: string+`
- **THEN** `color` and `items` SHALL be scoped `variable.other.property.nx` and neither token SHALL
  include the `?`
- **AND** each `?` SHALL be scoped `keyword.operator.optional.nx` and SHALL NOT be scoped
  `keyword.operator.type-modifier.nx`
- **AND** each `:` SHALL be scoped `punctuation.separator.type.annotation.nx` and SHALL NOT include
  the `?`
- **AND** the `+` SHALL be scoped `keyword.operator.type-modifier.nx`

#### Scenario: Type suffixes on a record property
- **WHEN** a record body contains `catalogs: CatalogUse+` and `metadata?: DocumentMetadata`
- **THEN** `+` SHALL be scoped `keyword.operator.type-modifier.nx`
- **AND** the `?` SHALL be scoped `keyword.operator.optional.nx`
- **AND** in `let maybe: string? = {}` the `?` SHALL be scoped `keyword.operator.type-modifier.nx`

#### Scenario: Parenthesized function parameter
- **WHEN** a file contains `let f(alpha: int, beta: Color = red, gamma?: int) = alpha`
- **THEN** `alpha`, `beta` and `gamma` SHALL be scoped `variable.other.property.nx` and SHALL NOT be
  scoped `entity.name.qualifier.nx`
- **AND** `int` SHALL be scoped `support.type.primitive.nx` and `Color` `entity.name.type.nx`
- **AND** the `?` after `gamma` SHALL be scoped `keyword.operator.optional.nx`
- **AND** the default `red` SHALL be scoped `variable.other.enummember.nx`

#### Scenario: Content-marked property
- **WHEN** a declaration signature contains the property line `content text: string`
- **THEN** `content` SHALL be scoped `storage.modifier.content.nx`
- **AND** `text` SHALL be scoped `variable.other.property.nx`
- **AND** `string` SHALL be scoped `support.type.primitive.nx`

### Requirement: Comments inside a declaration are scoped as comments

The grammar SHALL scope a `//` line comment appearing anywhere code may appear — including trailing
a property in a declaration signature, a record body, a union case, or a value definition — as
`comment.line.double-slash.nx`, for the whole remainder of the line as a single token. No character
of a comment SHALL be scoped as punctuation, an operator, a literal, or a keyword, and a comment
SHALL NOT terminate the enclosing declaration regardless of the characters it contains.

A comment SHALL NOT be recognized inside text content, where `//` is literal text.

#### Scenario: Trailing comment on a property line
- **WHEN** a declaration signature contains the property line `fontWeight?: float64   // 1..1000`
- **THEN** `// 1..1000` SHALL be scoped `comment.line.double-slash.nx`

#### Scenario: Trailing comment on a record property
- **WHEN** a record body contains `hidden: boolean = false   // true means decorative / ignored`
- **THEN** the whole `// true means decorative / ignored` SHALL be one token scoped
  `comment.line.double-slash.nx`
- **AND** `true` SHALL NOT be scoped `constant.language.boolean.nx`
- **AND** neither `/` SHALL be scoped `keyword.operator.arithmetic.nx`

#### Scenario: Trailing comment on a value definition
- **WHEN** a file contains `let total: int   // true if unset`
- **THEN** `// true if unset` SHALL be scoped `comment.line.double-slash.nx`

#### Scenario: Two slashes in text content are not a comment
- **WHEN** text content contains `not a // comment`
- **THEN** `//` SHALL NOT be scoped `comment.line.double-slash.nx`

#### Scenario: Comment containing signature-terminating characters
- **WHEN** a declaration signature contains the property line `maxLines?: int   // >= 1; null`
- **THEN** the entire `// >= 1; null` SHALL be scoped `comment.line.double-slash.nx`
- **AND** the `/` SHALL NOT be scoped `punctuation.definition.tag.self-closing.nx`
- **AND** the `>` SHALL NOT be scoped `punctuation.definition.tag.end.nx`
- **AND** `null` SHALL be part of the comment token and SHALL carry no constant scope
- **AND** a property line following the comment SHALL still be scoped as a declaration property

### Requirement: An RhsExpression is scoped alike at every site that admits one

The grammar SHALL scope what follows `=` by the `RhsExpression` production — an element, a literal, a
signed numeric literal, a contextual name, or a braced expression — identically at every site the
language admits one: a value definition, a function definition, a record property default, a
signature property default, a parenthesized parameter default, and an attribute value.

A bare name in that position is a `ContextualName` and SHALL be scoped
`variable.other.enummember.nx`; it SHALL NOT be scoped `entity.name.qualifier.nx` and SHALL NOT be
left unscoped. Because a `ContextualName` is a single identifier and never a qualified name, a
dotted name in a value position SHALL NOT be scoped as a qualified union case.

#### Scenario: The same right-hand side at every site
- **WHEN** the right-hand side `miter` appears in `let lineJoin: LineJoin = miter`, in
  `let <Row gap: float64 /> : LineJoin = miter`, as a record property default, as a signature
  property default, as a parenthesized parameter default, and as an attribute value
- **THEN** `miter` SHALL be scoped `variable.other.enummember.nx` in all six
- **AND** the literals `42`, `1.5`, `true`, `"hi"`, and `-7` SHALL each receive their own literal
  scope in all six
- **AND** an element right-hand side `<Foo />` SHALL scope `Foo` as `entity.name.tag.nx` in all six
- **AND** a braced right-hand side SHALL carry `meta.values-braced-expression.nx` in all six

#### Scenario: A dotted name is not a qualified union case
- **WHEN** a record property default or an attribute value is written `LineCap.butt`
- **THEN** `LineCap` SHALL NOT be scoped `entity.name.type.union.nx`

#### Scenario: A module-qualified name is not a union case
- **WHEN** a record body contains `profile: models.Profile`
- **THEN** `models.Profile` SHALL be scoped `entity.name.type.nx`
- **AND** SHALL NOT be scoped `variable.other.enummember.nx`

### Requirement: A control form's own names are scoped

The grammar SHALL scope a `for` loop's binding variables and its iterable, and SHALL scope a
reserved value literal appearing as a condition. A name that merely shares a keyword's spelling —
`state` as a parameter, `type` as an attribute — SHALL keep the scope its position gives it, because
only `true` and `false` are reserved. The language has no `null`, so the grammar SHALL NOT define a
`constant.language.null.nx` scope: `null` written as a bare word is an ordinary identifier and SHALL
be scoped as one.

#### Scenario: For loop header
- **WHEN** a value or elements expression contains `for item, index in items { … }`
- **THEN** `item` and `index` SHALL be scoped `variable.other.readwrite.nx`
- **AND** the `,` SHALL be scoped `punctuation.separator.comma.nx`
- **AND** `items` SHALL be scoped `variable.other.readwrite.nx`
- **AND** in `for filter in {"all" "active"}` the braced sequence SHALL keep its string scopes

#### Scenario: A loop header spanning trivia
- **WHEN** a loop header is broken across lines, as `for item,` then `index in items {`
- **THEN** `item`, the `,`, `index`, `in`, and `items` SHALL keep the scopes they have on one line
- **AND** the same SHALL hold when a comment separates the binder from `in`

#### Scenario: A compound iterable
- **WHEN** the iterable is not a lone name — `for item in (items)` or `for item in left + right`
- **THEN** each name in it SHALL be scoped `variable.other.readwrite.nx`
- **AND** an operator between them SHALL keep its operator scope

#### Scenario: A control form as the iterable
- **WHEN** the iterable is itself a control form — `for item in if ready { items } else { fallback } { … }`
- **THEN** `if` and `else` SHALL be scoped `keyword.control.conditional.nx`, not as names
- **AND** the names inside the branches SHALL be scoped by the conditional's own patterns
- **AND** the loop body SHALL still be recognized, so the element in it keeps the loop's meta scope

#### Scenario: A sole binder split from its `in`
- **WHEN** a header puts its only binder on one line and `in items {` on the next
- **THEN** the binder, the `in`, and the iterable SHALL be scoped as they are on one line
- **AND** blank lines and comments between the binder and `in` SHALL NOT change that

#### Scenario: A false loop header in wrapped prose ends at its own line
- **WHEN** prose wraps after `for <word>` and the next line neither begins with `in` nor is trivia
- **THEN** only that one word SHALL be scoped `variable.other.readwrite.nx`
- **AND** WHEN the next line does begin with `in`, which is indistinguishable from a header, the
  scoping SHALL still stop at the end of that line rather than continue to the next brace

#### Scenario: A prose `for` does not open a loop header
- **WHEN** `for` appears in running text, as in `An easier way for neighbors to share tools`
- **THEN** the words after it SHALL NOT be scoped `variable.other.readwrite.nx`

#### Scenario: Reserved literal as a condition
- **WHEN** a property list contains `if true { type = "x" }`
- **THEN** `true` SHALL be scoped `constant.language.boolean.nx`
- **AND** `type` SHALL still be scoped `entity.other.attribute-name.nx`
- **AND** `state` in `if state is { … }` SHALL NOT be scoped `keyword.declaration.state.nx`

#### Scenario: The word null is an ordinary name
- **WHEN** a file contains `let null = 1` or `for null in items { … }`
- **THEN** `null` SHALL be scoped as the name its position gives it — `variable.other.readwrite.nx`
  in the loop header
- **AND** SHALL NOT be scoped `constant.language.null.nx`

#### Scenario: A keyword-spelled name in a condition-list arm
- **WHEN** a property list contains `if { state => tone="danger" }`
- **THEN** `state` SHALL NOT be scoped `keyword.declaration.state.nx`
- **AND** `tone` SHALL still be scoped `entity.other.attribute-name.nx`
- **AND** in `if { true => type="x" }` `true` SHALL still be scoped `constant.language.boolean.nx`

#### Scenario: An arm's attribute ends at the arm
- **WHEN** a property list contains `if compact { density="tight" } else { density="normal" }`
- **THEN** both occurrences of `density` SHALL be scoped `entity.other.attribute-name.nx`
- **AND** the element's following `/>` SHALL be scoped as tag punctuation, not as operators

### Requirement: Emits and state groups are scoped

The grammar SHALL scope the `emits` and `state` keywords as declaration keywords, SHALL scope each
emitted action name declared in an `emits` group as a type declaration, and SHALL scope the
properties inside an `emits` or `state` group by the same rules as a signature property list.

#### Scenario: Emits group inside a component signature
- **WHEN** a component signature contains `emits { ValueChanged extends InputAction { value: string } }`
- **THEN** `emits` SHALL be scoped `keyword.declaration.emits.nx`
- **AND** `ValueChanged` SHALL be scoped `entity.name.type.nx`
- **AND** `extends` SHALL be scoped `keyword.declaration.extends.nx`
- **AND** `InputAction` SHALL be scoped `entity.name.type.nx`
- **AND** `value` SHALL be scoped `variable.other.property.nx`

#### Scenario: State group inside a component body
- **WHEN** a component body contains `state { query: string = "" }`
- **THEN** `state` SHALL be scoped `keyword.declaration.state.nx`
- **AND** `query` SHALL be scoped `variable.other.property.nx`
- **AND** `""` SHALL be scoped `string.quoted.double.nx`

### Requirement: Declaration scopes end at the declaration's terminator

The grammar SHALL end an element-shaped declaration's scope at the signature's closing `/>`, and
SHALL scope that `/>` as tag punctuation rather than as arithmetic or comparison operators. A
declaration's scopes SHALL NOT extend into the following declaration.

Every construct that introduces a top-level declaration — including one preceded by the `abstract`
and `external` modifiers — SHALL terminate an open union case, record body, or signature from an
earlier declaration. Consequently, the scopes assigned to a declaration SHALL NOT depend on which
declarations precede it in the file.

#### Scenario: Signature terminator is tag punctuation
- **WHEN** a file contains a component declaration whose signature ends with `/>` on its own line
- **THEN** the `/` SHALL be scoped `punctuation.definition.tag.self-closing.nx`
- **AND** the `>` SHALL be scoped `punctuation.definition.tag.end.nx`
- **AND** neither SHALL be scoped `keyword.operator.arithmetic.nx` or
  `keyword.operator.comparison.nx`

#### Scenario: External declaration terminates a preceding multi-line union
- **WHEN** a file contains a multi-line union declaration such as `type TrackSize =` with
  leading-pipe cases, followed by `export external component <Icon extends UiCommon`
- **THEN** the component declaration's tokens SHALL NOT carry
  `meta.definition.type.union.case.nx`
- **AND** `Icon` SHALL be scoped `entity.name.type.nx`

#### Scenario: Declaration scoping is independent of file position
- **WHEN** a component declaration is tokenized on its own and again as the last declaration of a
  file containing many preceding unions, records, and component declarations
- **THEN** every token of that declaration SHALL receive the same scopes in both cases

### Requirement: Hover annotation lines are scoped as declarations

The grammar SHALL scope a line of editor hover content that names a position having no NX spelling
of its own — written as a parenthesized kind followed by the position, as
`(property) User.name: string` — assigning the owner, the name, its optional mark, the annotation
colon, the type, and the type's suffix the scopes they carry in a declaration.

This is the one construct the grammar scopes that NX source cannot contain. The language has no
standalone form for a parameter, a field, or a union case, so hover writes them with a parenthesized
kind; without a rule for that shape such a line falls outside every declaration context the grammar
scopes inside, leaving its names unscoped and its annotation colon and its `?` without their
declaration scopes. Hover content reaches the grammar as a fenced `nx` block, so the scopes SHALL be
the same there as on a bare line.

The parenthesized kind SHALL carry a scope of its own, and that scope SHALL NOT be one a theme
styles by default: the kind is an editor convention rather than NX, and reads as the surrounding
prose does. The kinds recognized SHALL be exactly those hover writes.

Recognition is bounded by those literal kind words at the start of a line, which is the only
boundary a line-based grammar can draw. A line of element text that opens with one of them in the
same shape SHALL be scoped as hover content; that cost is accepted in exchange for scoping every
fragment hover emits.

#### Scenario: A property annotation is scoped as a declaration's property
- **WHEN** a line reads `(property) ShapeCommon.shadows?: Shadow+`
- **THEN** `ShapeCommon.` SHALL be scoped `entity.name.type.nx`
- **AND** `shadows` SHALL be scoped `variable.other.property.nx`
- **AND** the `?` SHALL be scoped `keyword.operator.optional.nx`
- **AND** `Shadow` SHALL be scoped `entity.name.type.nx`
- **AND** `+` SHALL be scoped `keyword.operator.type-modifier.nx`

#### Scenario: An annotation colon and a nullable suffix are not a ternary's
- **WHEN** a line reads `(parameter) p: Person?`
- **THEN** the `:` SHALL be scoped `punctuation.separator.type.annotation.nx`
- **AND** the `?` SHALL be scoped `keyword.operator.type-modifier.nx` and SHALL NOT be scoped
  `keyword.operator.presence.nx`

#### Scenario: A union case is scoped the way source spells one
- **WHEN** a line reads `(case) Role.admin`
- **THEN** `Role` SHALL be scoped `entity.name.type.union.nx`
- **AND** `admin` SHALL be scoped `entity.name.type.union.case.nx`

#### Scenario: The kind carries its own scope and no keyword scope
- **WHEN** a line reads `(primitive type) int`
- **THEN** `primitive type` SHALL be scoped `meta.annotation.hover.kind.nx`
- **AND** it SHALL NOT be scoped `keyword.declaration.type.nx`, because the word `type` inside a
  kind does not open a declaration
- **AND** `int` SHALL be scoped `support.type.primitive.nx`

#### Scenario: Every shape marks the line as hover content
- **WHEN** a line reads any of `(property) ShapeCommon.shadows?: Shadow+`, `(case) Role.admin`, or
  `(built-in type) Element`
- **THEN** the line's tokens SHALL carry `meta.annotation.hover.nx`

#### Scenario: A line whose first word is not a kind is left alone
- **WHEN** a line reads `(counted) items: many`
- **THEN** `items` SHALL NOT be scoped `variable.other.property.nx`
- **AND** `counted` SHALL NOT be scoped `meta.annotation.hover.kind.nx`

#### Scenario: The scopes survive the markdown fence hover content travels in
- **WHEN** `(property) ShapeCommon.shadows?: Shadow+` is written inside a fenced code block tagged
  `nx` in a markdown document
- **THEN** its tokens SHALL carry the same scopes they carry on a bare line

### Requirement: A function type is scoped in every type position
The grammar SHALL scope a function type the same way in every type position.
In any type position — a signature property, a record property, a function parameter, a return
annotation, a value definition, or a type alias — the grammar SHALL recognize a function type and
SHALL scope the `function` keyword `keyword.other.function.nx`, its `<` and `/>` as the same
punctuation as an element-shaped declaration signature, each parameter by the same rules as a
signature property (`variable.other.property.nx`, its optional mark, the annotation colon, the
type), the `:` before the result `punctuation.separator.type.annotation.nx`, and the result type by
the shared type rule, including a `?`, `+` or `*` suffix on the result. Parentheses around a type
SHALL be scoped `punctuation.definition.type.group.nx`, and a `?`, `+` or `*` after the closing
parenthesis SHALL be scoped `keyword.operator.type-modifier.nx`. Recognition SHALL NOT depend on the
function type fitting on one line. The word `function` outside a type position SHALL NOT be scoped
as a keyword.

#### Scenario: A function-typed property is scoped
- **WHEN** a signature contains `ItemTemplate?: <function Item:TItem Index?:int />: DrawnNode`
- **THEN** `function` SHALL be scoped `keyword.other.function.nx`
- **AND** `Item` and `Index` SHALL be scoped `variable.other.property.nx`
- **AND** the `?` after `ItemTemplate` and the `?` after `Index` SHALL each be scoped
  `keyword.operator.optional.nx`
- **AND** `TItem`, `int` and `DrawnNode` SHALL be scoped as types by the shared rule

#### Scenario: A suffix on a parenthesized function type
- **WHEN** a file contains `type Loaders = (<function />: string?)+`
- **THEN** the parentheses SHALL be scoped `punctuation.definition.type.group.nx`
- **AND** the `?` after `string` and the `+` after the closing parenthesis SHALL each be scoped
  `keyword.operator.type-modifier.nx`

#### Scenario: A function type alias is scoped
- **WHEN** a file contains `type RowTemplate = <function Item:Contact Index:int />: DrawnNode`
- **THEN** `RowTemplate` SHALL be scoped `entity.name.type.nx`
- **AND** the right-hand side SHALL be scoped as a function type

#### Scenario: function as an identifier is not a keyword
- **WHEN** a file contains `let function = 1`
- **THEN** `function` SHALL NOT be scoped `keyword.other.function.nx`

### Requirement: The range operators are scoped as operators
The TextMate grammar and the tree-sitter highlight queries SHALL scope `..` and `..=` as operators
wherever a value expression admits them, including a `for` header. Neither SHALL be scoped as two
member-access dots or as a dot followed by an assignment, and a number directly before or after the
operator SHALL keep its numeric scope: `1..5` is two integer literals around an operator, not a
real literal.

#### Scenario: A range in a `for` header
- **WHEN** the grammar tokenizes `for i in 0..count { i }`
- **THEN** `..` SHALL be scoped as an operator, `0` as a numeric literal and `count` as a variable

#### Scenario: The inclusive operator is one token
- **WHEN** the grammar tokenizes `let r = 1..=5`
- **THEN** `..=` SHALL be scoped as a single operator and `1` and `5` as numeric literals

#### Scenario: Member access beside a range
- **WHEN** the grammar tokenizes `page.first..page.last`
- **THEN** the dots in `page.first` and `page.last` SHALL keep their member-access scope and `..` SHALL be scoped as an operator

### Requirement: The presence operators are scoped as operators
The TextMate grammar and the tree-sitter highlight queries SHALL scope the three operators of
`presence-operators` wherever a value expression admits them: the postfix presence test `x?` as
`keyword.operator.presence.nx`, the step `?.` as one token `keyword.operator.optional-access.nx`,
and the fallback `??` as one token `keyword.operator.coalesce.nx`. A `?` SHALL be the presence
operator only when it follows a value expression and is not followed by `:` or `.`; a `?` between
a property name and its colon is the optional mark and a `?` after a type is a type modifier, as
"Declaration property lists are scoped independent of layout" requires. Neither `?.` nor `??` SHALL
be scoped as a presence test followed by a member-access dot or by a second `?`. The grammar SHALL
NOT define `keyword.operator.conditional.nx` or `punctuation.separator.conditional.nx`: the
language has no conditional operator, so a `:` after an expression is not a separator of one.

#### Scenario: A presence test is an operator
- **WHEN** a file contains `if book.author? { … }`
- **THEN** the `?` SHALL be scoped `keyword.operator.presence.nx`
- **AND** `author` SHALL keep its member scope and SHALL NOT include the `?`

#### Scenario: A step is one token
- **WHEN** a file contains `let name = book.author?.name`
- **THEN** `?.` SHALL be one token scoped `keyword.operator.optional-access.nx`
- **AND** neither character SHALL be scoped `keyword.operator.presence.nx` or as a plain
  member-access dot

#### Scenario: A fallback is one token and binds inside concatenation
- **WHEN** a file contains `let byline = "Author: " + book.author?.name ?? "Anonymous"`
- **THEN** `??` SHALL be one token scoped `keyword.operator.coalesce.nx`
- **AND** `+` SHALL keep `keyword.operator.arithmetic.nx` and both string literals SHALL keep
  `string.quoted.double.nx`

#### Scenario: The three spellings of a question mark are told apart by position
- **WHEN** a file contains `let f(p?: Person, q: Person?) = { p?.name ?? q? }`
- **THEN** the `?` after `p` SHALL be scoped `keyword.operator.optional.nx`
- **AND** the `?` after `Person` SHALL be scoped `keyword.operator.type-modifier.nx`
- **AND** `?.` SHALL be scoped `keyword.operator.optional-access.nx`, `??`
  `keyword.operator.coalesce.nx`, and the final `?` `keyword.operator.presence.nx`

#### Scenario: A former ternary carries no conditional scopes
- **WHEN** a file contains `let ratio = ready ? 1 : 2`
- **THEN** no token SHALL be scoped `keyword.operator.conditional.nx` or
  `punctuation.separator.conditional.nx`

### Requirement: Doc comments are scoped as documentation comments
The grammar SHALL scope a `///` doc comment, whether it stands on its own line or trails code, as
`comment.line.documentation.nx`, from `///` to the end of the line, with the `///` itself also
scoped `punctuation.definition.comment.nx`. A line
comment beginning with four or more slashes SHALL remain scoped `comment.line.double-slash.nx`. A
doc comment SHALL be recognized everywhere an ordinary line comment is, and nowhere else, and it
SHALL NOT terminate the enclosing declaration regardless of the characters it contains.

#### Scenario: A leading doc comment is a documentation comment
- **WHEN** a file contains the line `/// A text box.`
- **THEN** all of `/// A text box.` SHALL be scoped `comment.line.documentation.nx`

#### Scenario: A trailing doc comment on a property is a documentation comment
- **WHEN** a declaration signature contains `placeholder:string   /// Hint text; shown when empty.`
- **THEN** `/// Hint text; shown when empty.` SHALL be scoped `comment.line.documentation.nx`
- **AND** a property line following it SHALL still be scoped as a declaration property

#### Scenario: Four slashes stay an ordinary comment
- **WHEN** a file contains the line `//// Section`
- **THEN** it SHALL be scoped `comment.line.double-slash.nx`

#### Scenario: Three slashes in text content are not a comment
- **WHEN** text content contains `a /// b`
- **THEN** `///` SHALL NOT be scoped as a comment

### Requirement: Doc comment Markdown is scoped
Within a doc comment, and only there, the grammar SHALL scope inline Markdown one line at a time,
leaving every marker character in the text:

- a doc link, `[Name]`, `[Type.member]`, or either in backticks, not followed by `(` or `[`, with
  its label scoped `markup.underline.link.reference.nx`
- a link with a destination, `[text](url)`, with its text scoped `markup.underline.link.text.nx` and
  its destination `markup.underline.link.nx`
- a code span as `markup.inline.raw.nx`, with nothing inside it scoped as a link or emphasis
- strong emphasis, `**text**` or `__text__`, as `markup.bold.nx`, and emphasis, `*text*` or
  `_text_`, as `markup.italic.nx`

A bracketed phrase that is not an identifier path, an asterisk between spaces, and an underscore
inside a word SHALL NOT be scoped as a link or emphasis. None of these scopes SHALL be a `string` scope: editors class text by
its scope, and the text of a doc link must stay comment text, where an editor suggests doc link
names as they are typed, rather than string text, where it suggests nothing.

#### Scenario: A doc link is scoped as a link
- **WHEN** a file contains the line `/// See [renderNotice] and [LoadState.idle].`
- **THEN** `renderNotice` and `LoadState.idle` SHALL be scoped `markup.underline.link.reference.nx`

#### Scenario: Brackets in a code span are not a link
- **WHEN** a file contains the line ``/// Read `items[index]` first.``
- **THEN** `` `items[index]` `` SHALL be scoped `markup.inline.raw.nx`
- **AND** `index` SHALL NOT be scoped `markup.underline.link.reference.nx`

#### Scenario: Emphasis keeps its markers
- **WHEN** a file contains the line `/// Use **only** once.`
- **THEN** `**only**`, asterisks included, SHALL be scoped `markup.bold.nx`

#### Scenario: Markdown in an ordinary comment is not scoped
- **WHEN** a file contains the line `// Use **only** [Grid].`
- **THEN** neither `only` nor `Grid` SHALL be scoped as emphasis or a link

### Requirement: Visualizer declarations are scoped as declarations
The grammar SHALL scope `visualizer` as a declaration keyword when it is the first token of a module
member followed by a type name and `=`, SHALL scope the target name as a type reference, and SHALL
scope the value as any other right-hand side. `visualizer` in any other position SHALL keep the scope
the same position gives any other name.

#### Scenario: A visualizer declaration
- **WHEN** a file contains `visualizer SingleChoice = <ElementVisualizer icon="circle-dot" />`
- **THEN** `visualizer` SHALL be scoped `keyword.declaration.visualizer.nx`
- **AND** `SingleChoice` SHALL be scoped `entity.name.type.nx`
- **AND** `ElementVisualizer` SHALL be scoped as an element tag, as in any other value

#### Scenario: `visualizer` as a property name
- **WHEN** a file contains `type Settings = { visualizer:string }`
- **THEN** `visualizer` SHALL be scoped as a property name and not as a keyword

### Requirement: Environment declarations, reads and provides are scoped
The grammar SHALL scope `environment` as a declaration keyword when it is the first token of a
module member after an optional visibility modifier, followed by a name and `:`, and SHALL scope the
name as a variable declaration. It SHALL scope `provide` as a keyword at the start of a module
member and at the start of an expression or content item followed by `env`. It SHALL scope `env` as
a built-in namespace where it is followed by `.`, in expressions and in attribute names.
`environment` and `provide` in any other position SHALL keep the scope the same position gives any
other name.

#### Scenario: A declaration and a read
- **WHEN** a file contains `export environment space: int = 4` and `let gap() = { env.space * 2 }`
- **THEN** `environment` SHALL be scoped `keyword.declaration.environment.nx`
- **AND** both `env` tokens SHALL be scoped `support.variable.env.nx`

#### Scenario: A provide block and an attribute
- **WHEN** a file contains `{ provide env.colorMode=dark { <Header /> } }` and
  `<Section env.colorMode=dark />`
- **THEN** `provide` SHALL be scoped `keyword.control.provide.nx`
- **AND** `env` in the attribute SHALL be scoped `support.variable.env.nx`

#### Scenario: `provide` as a field name
- **WHEN** a file contains `type Plan = { provide:string }`
- **THEN** `provide` SHALL be scoped as a property name and not as a keyword

### Requirement: `with` is scoped as a keyword after an operand
The grammar SHALL scope `with` as an operator keyword where it follows an operand in an expression,
including after `provide env`. `with` as a property name, a field-list entry name, an attribute name,
after `.` in a member access, and in markup text SHALL keep the scope that position gives any other
name or text.

#### Scenario: `with` in an expression and in a provide
- **WHEN** a file contains `let v = { saved with { name="Bo" } }` and
  `{ provide env with brand { <Header /> } }`
- **THEN** both `with` tokens SHALL be scoped `keyword.operator.with.nx`

#### Scenario: `with` as a name and as text
- **WHEN** a file contains `type Opts = { with: int }`, `let n = { opts.with }` and
  `<p>Pay with card</p>`
- **THEN** none of those `with` tokens SHALL be scoped as a keyword

### Requirement: Key clauses and loop keys are scoped
The TextMate grammar and the tree-sitter highlight queries SHALL scope `key` as a declaration
keyword where it begins a record's key clause, and as a control keyword where it follows a `for`
loop's iterable. In a loop header, *the keyword `key`* SHALL be a `key` that follows the end of a
complete operand (a name, a literal, `)` or `}`) and whitespace, and that does not directly follow
`in`, `.` or an operator; any other `key` in a header is a name. The field names in a key clause SHALL be scoped as properties, and the names in a
loop's key expression as the names they are anywhere else in an expression. `key` as a field name,
a parameter, an attribute name, after `.` in a member access, as a loop binding, and in markup text
SHALL keep the scope that position gives any other name or text. In a loop header, a `{` directly
after the keyword `key` SHALL open the key, not the body, and the body SHALL be the next brace; a
`{` after a `key` that is a name SHALL be the body. A loop key is
guaranteed to be scoped when it is on the same line as the loop's `in`; a key that starts a
continuation line SHALL NOT be required to be scoped as a key, and SHALL NOT break the scoping of the
loop body that follows.

#### Scenario: A key clause
- **WHEN** a file contains `type Member = { key { workspace email } email: string workspace: string }`
- **THEN** `key` SHALL be scoped `keyword.declaration.key.nx`
- **AND** `workspace` and `email` inside the clause SHALL be scoped `variable.other.property.nx`

#### Scenario: A single-field key clause on its own line
- **WHEN** a record body's first line is `key email`
- **THEN** `key` SHALL be scoped `keyword.declaration.key.nx` and `email` `variable.other.property.nx`

#### Scenario: A loop key
- **WHEN** an expression contains `for m in members key m.email { … }`
- **THEN** `key` SHALL be scoped `keyword.control.key.nx`
- **AND** `m` and `members` SHALL be scoped `variable.other.readwrite.nx`, and the loop body SHALL
  still be recognized

#### Scenario: A braced loop key
- **WHEN** an expression contains `for m in ms key { m.workspace m.email } { <li /> }`
- **THEN** `key` SHALL be scoped `keyword.control.key.nx`, and `m`, `workspace` and `email` inside the
  key braces as they are in any expression
- **AND** `<li />` SHALL be inside the loop's `meta.control.loop.*` scope, as the body

#### Scenario: `key` as a name
- **WHEN** a file contains `type Pair = { key: string value: int }`, `let k = { pair.key }`,
  `<Row key={item.id} />`, `<p>The key is under the mat</p>`, `for k in key { k }`,
  `for key in keys { key }`, `for m in pair.key { m }` and `for m in xs ?? key { m }`
- **THEN** none of those `key` tokens SHALL be scoped as a keyword
- **AND** in each of the loops, the `{` after the iterable SHALL open the body

### Requirement: Suffixed literals and units are scoped
A suffixed literal's number SHALL be scoped `constant.numeric` and its suffix `keyword.other.unit`,
and a `%` that is a remainder SHALL stay an operator. `units` SHALL be scoped as a keyword only where
it begins a clause, and `optional` only where it precedes one.

#### Scenario: Percentage and remainder
- **WHEN** a line contains `{50%}` and another contains `{n % 2}`
- **THEN** the first `%` SHALL be scoped as a unit and the second as an operator

#### Scenario: Optional units
- **WHEN** a file contains `type Opacity = float64 optional units { %=0.01 }` and `type Field = { optional: boolean }`
- **THEN** the first `optional` SHALL be scoped as a keyword and the second as a name

### Requirement: The `implicit` modifier is highlighted
`implicit` SHALL be scoped as a modifier keyword where it precedes a union case's name, and as a name
everywhere else.

#### Scenario: Modifier and name
- **WHEN** a file contains `type Length = | implicit px { value: float64 }` and `type Kind = implicit | explicit`
- **THEN** the first `implicit` SHALL be scoped as a keyword and the second as a case name

### Requirement: Spreads are highlighted
In a property list, on one line or several and inside a fragment, `...` SHALL be scoped as a spread
operator. A bare operand SHALL be scoped as the same name is in a braced expression, and a braced one as an
expression. The `...` of a function type SHALL keep its scope.

#### Scenario: A spread and a function type
- **WHEN** a file contains `<Box ...theme.card padding=24 />` and `type View = <function ... />: object`
- **THEN** the first `...` SHALL be scoped as a spread operator, `theme.card` as a member access and `padding` as a property name
- **AND** the second `...` SHALL be scoped as it is today

### Requirement: Positional declarations and constructions are scoped
In a declaration with parentheses, each field SHALL be scoped as a parenthesized function parameter is, and
the names of the record and of its cases as they are with braces. The values of an unbraced construction SHALL
be scoped as `RhsExpression`s are, and those of a braced one as expressions. The name before an unbraced
construction SHALL be scoped as a case name, and inside braces as a call's name is. The parentheses and commas
SHALL be scoped as those of a call.

#### Scenario: A declaration
- **WHEN** a file contains `export type Step = (seconds: float64, state: State = idle)`
- **THEN** `state` and `seconds` SHALL be scoped as property names, `State` and `float64` as types, and `idle` as a case

#### Scenario: Values over several lines
- **WHEN** a file contains an attribute `points={` followed by a line `(0, #f00)` and a line `(1, idle)`
- **THEN** the numbers and the color SHALL have the scopes that they have as attribute values, and what follows the closing brace SHALL be scoped as it is today

