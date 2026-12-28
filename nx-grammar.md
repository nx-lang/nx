# NX Grammar (EBNF)

This document defines the grammar for the NX markup language using Extended Backus-Naur Form (EBNF).
It's intended to be readable, human friendly. For a machine readable version used for AI code
generation, see [nx-grammar-spec.md](nx-grammar-spec.md).

Note: The postfix "+" meta-operator denotes one-or-more repetitions.
Notation: "{…}" means zero-or-more, "[…]" means optional, and "(…)" denotes grouping.

Implementation note: The NX language specification itself does not place a maximum size limit on
source files. The current implementation requires NX source files to remain under roughly 2 GB
(currently enforced as less than 2 GiB) so source offsets fit within signed 32-bit values across
language bindings. That is also a reasonable limit for other implementations.

<a id="module-definition"></a>
## Module Definition

```ebnf
ModuleDefinition ::=
    {ImportStatement}
    { ActionDefinition | TypeDefinition | ValueDefinition | FunctionDefinition | ComponentDefinition
      | VisualizerDefinition }
    [Element]

ImportStatement ::=
    WildcardImportStatement
    | SelectiveImportStatement

WildcardImportStatement ::=
    "import" LibraryPath ["as" Identifier]

SelectiveImportStatement ::=
    "import" SelectiveImportList "from" LibraryPath

SelectiveImportList ::=
    "{" [SelectiveImport {"," SelectiveImport} [","]] "}"

SelectiveImport ::=
    Identifier ["as" QualifiedImportAlias]

QualifiedImportAlias ::=
    Identifier "." Identifier

LibraryPath ::=
    StringLiteral
```

A module can include any number of imports, followed by top-level declarations and visualizer
declarations, and an optional trailing root `Element` for rendered markup. Imports target libraries
rather than individual source files. A local library is a directory containing `.nx` files, and every `.nx` file under that
directory contributes declarations to the imported library recursively.

A library path whose first segment is `@nx` names a standard library, NX source the compiler
carries: `import "@nx/agent"`. Such a path is never resolved relative to the importing module, so it
is written the same way from a module at any depth, and only the two-segment form `@nx/<name>` names
a library. The whole `@nx/` root is reserved for the prelude and the standard libraries.

Imports introduce unqualified names by default. `import "<library>" as Prefix` keeps imported names
under `Prefix.Name`, while `import { Name as Prefix.Name } from "<library>"` adds a qualified
prefix for just that imported declaration. The qualified selective alias must contain exactly one
dot, and its final identifier must match the imported declaration name.

Declarations are internal by default. `private` restricts a declaration to its defining file, and
`export` makes it visible to external consumers as well as to other files in the same library. In
non-library program builds, default visibility remains visible throughout the same program, while
`export` has no additional external effect until the code is consumed as a library.

<a id="types"></a>
## Types

```ebnf
TypeDefinition ::=
    RecordDefinition
    | UnionDefinition
    | TypeAliasDefinition

UnionDefinition ::=
    [VisibilityModifier] "type" Identifier ["extends" QualifiedName] "=" UnionCaseList

(* The leading "|" is optional for a list of two or more cases and required for a single case: one
   bare name would be ambiguous with TypeAliasDefinition. *)
UnionCaseList ::=
    UnionCase+
    | BareUnionCase UnionCase+

(* "implicit" marks the case that a plain value written at the union becomes, `width=120` for
   `| implicit px { value: float64 }`. It is a keyword only before a case's name, so a case may be
   called `implicit`. Analysis accepts it on one case of a union, with exactly one required field,
   whose type no value of the union has (`invalid-implicit-case`). *)
BareUnionCase ::=
    ["implicit"] Identifier ["{" {PropertyDefinition} "}" | PositionalFields] [UnitsClause]

UnionCase ::=
    "|" ["implicit"] Identifier ["{" {PropertyDefinition} "}" | PositionalFields] [UnitsClause]

RecordDefinition ::=
    [VisibilityModifier] ["abstract"] "type" Identifier ["extends" QualifiedName] "="
        ( "{" [KeyClause] {PropertyDefinition} "}" | PositionalFields )

(* Fields in parentheses declare a record or case that is also constructed by position,
   `type Point = (x: float64, y: float64)` and `| rotate(degrees: float64)`. The first name's ":" or
   "?:" tells it from a parenthesized type, so `type A = (B)` is an alias. The rules are those of a
   ParenFunctionDefinition's parameters: each name once, and each field that may be left out after
   those that may not. The parser also reads an empty list, a KeyClause as an entry, `abstract`
   before the type, a positional case alone without its "|", and parentheses on an action, all of
   which validation reports. *)
PositionalFields ::=
    "(" PropertyDefinition {"," PropertyDefinition} ")"

(* A record's key: the fields that identify an item, `key email` or `key { workspace email }`.
   "key" is a keyword only as the first token of a record body entry; `key: string` is still a
   field. The parser accepts a clause as any entry of a record, action or union case body, and
   lowering accepts it only as the first entry of a `type` record (`misplaced-key-clause`). *)
KeyClause ::=
    "key" MarkupIdentifier
    | "key" "{" MarkupIdentifier {MarkupIdentifier} "}"

TypeAliasDefinition ::=
    [VisibilityModifier] "type" Identifier "=" TypeDeclaration [UnitsClause]

(* The suffixes a numeric alias or a union case takes, `units { ms  s=1000 }`: each unit is ASCII
   letters or "%", and its factor turns one of it into the stored number. The factor is 1 when left
   out, which "%" on an alias may not do. "units" is a keyword only here. The parser reads an empty
   clause, any name and any number, and validation reports those that are not at least one unit, a
   unit's name and a positive factor, or that repeat a unit, as `invalid-units`. Analysis accepts a
   clause only on an alias of a numeric type with no occurrence, or on a case whose one field is a
   number. *)
UnitsClause ::=
    "units" "{" {UnitDefinition} "}"

UnitDefinition ::=
    ( Identifier | "%" ) ["=" ( IntegerLiteral | RealLiteral | HexLiteral | SuffixedLiteral | SignedNumericLiteral )]

ActionDefinition ::=
    [VisibilityModifier] ["abstract"] "action" Identifier ["extends" QualifiedName] "=" "{"
        {PropertyDefinition}
    "}"

VisibilityModifier ::=
    "private"
    | "export"

TypeDeclaration ::=
    ( PrimitiveType [OccurrenceSuffix]
    | UserDefinedType [OccurrenceSuffix]
    | FunctionType [OccurrenceSuffix]
    | AppliedType [OccurrenceSuffix]
    | ParenthesizedType [OccurrenceSuffix] ) [WhereClause]

(* A value constraint, `float32 where in 0.0..=1.0`. "where" is a keyword only here, after a type;
   a field or parameter named `where` that follows a type is told apart by the ":" or "?:" after it.
   The clause ends at the first token that cannot continue the pattern. Analysis accepts it only on
   a numeric type with no occurrence suffix and reports anything else the parser reads here, such
   as a leading operand or "||", as `invalid-constraint`. *)
WhereClause ::=
    "where" NumericPattern

(* Terms intersect: the pattern is one interval whose ends are each inclusive, exclusive or open. *)
NumericPattern ::=
    NumericPatternTerm {"&&" NumericPatternTerm}

NumericPatternTerm ::=
    "in" NumericBound (".." | "..=") NumericBound
    | ("<" | "<=" | ">" | ">=") NumericBound

NumericBound ::=
    IntegerLiteral | RealLiteral | HexLiteral | SignedNumericLiteral

OccurrenceSuffix ::=
    "?"             (* zero or one *)
    | "+"           (* one or more *)
    | "*"           (* zero or more *)

(* An element function's signature with "function" in the name slot. "function" is a keyword only
   here; elsewhere it is an identifier. The token "..." in place of the parameters leaves them
   unspecified: it stands for the whole parameter list and is accepted nowhere else. *)
FunctionType ::=
    "<" "function" FunctionTypeParameters "/>" ":" TypeDeclaration

FunctionTypeParameters ::=
    {PropertyDefinition}
    | "..."

(* One instantiation of a generic record, spelled as the element that constructs it with only its
   type arguments. A missing argument parses and is reported by name, so "{" not "+". *)
AppliedType ::=
    "<" QualifiedName {TypeArgument} "/>"

TypeArgument ::=
    Identifier "=" TypeDeclaration

ParenthesizedType ::=
    "(" TypeDeclaration ")"

PrimitiveType ::=
    "string"
    | "int" | "int32" | "int64" | "float32" | "float64"
    | "boolean"
    | "object"

UserDefinedType ::=
    QualifiedName
```

A type reference is a base type followed by at most one occurrence suffix, which says how many
values the type admits: `T` exactly one, `T?` zero or one, `T+` one or more, `T*` zero or more. A
second suffix is rejected wherever it is written along the chain: `string??`, `string?+` and
`(string+)*` are rejected during post-parse validation, and an alias whose target already carries
a suffix is rejected as the base of a further one during type resolution: given
`type Names = string+`, `Names*` is not a type. Parentheses add no layer, so `(string)+` is
`string+`. A function type's result is a chain of its own, so `(<function />: string+)+` is a
sequence of functions and is accepted, while `<function />: string+*` is not. There is no optional
sequence and no sequence of optionals; where data has to nest, a record is what nests it. The
former `[]` suffix still parses and is rejected with a diagnostic naming `*` and `+`.

`{}` is the one absent value — the empty sequence — and there is no `null`. A type that admits
zero is spelled with `?` or `*`; in a property definition the mark moves to the name
(`subtitle?:string`, see PropertyDefinition), so a `?` or `*` in a property's type slot is a type
checker diagnostic offering that form.

A function type is spelled as an element function is defined, with `let`, the name and the body
removed and `function` where the name was: `<function Item:Contact Index:int />: DrawnNode` is the
type of `let <ContactRow Item:Contact Index:int />: DrawnNode = ...`. Its parameters are property
definitions — named, `Name:Type`, at most one marked `content` — and may not carry a default or be
a `type` parameter; the result type is required. A suffix written after the result binds to the
result (`<function Count:int />: string?` returns zero or one string), so an optional or
sequence-of function type is written with parentheses: `(<function Item:Contact />: DrawnNode)+`.
A function
satisfies a function type by parameter name, and may declare fewer parameters than the type
supplies; see the language reference on functions.

The token `...` in place of the parameters leaves them unspecified: `<function ... />: R` is the
*function reference type*, satisfied by a function of any parameters whose result satisfies `R`.
Here `...` is a token of the language, not an elision. It stands for the whole parameter list, so
a function type that writes it beside a parameter definition is rejected during post-parse
validation, and it is accepted nowhere else: not in a function or component signature, not in an
element, and not as a type on its own. The result type is required as in every function type, and
a suffix after it binds to it, so a sequence of such functions is `(<function ... />: R)+`.

A type parameter is a property definition whose declared type is the keyword `type`:
`type Range = { T:type start:T end:T }`, `external component <List TItem:type items?:TItem+ />`.
Every such definition must precede every other property definition of the declaration, carry no
default and no modifier, and take a name that is neither a primitive nor the built-in `Element`;
post-parse validation reports each violation, and rejects the form outright anywhere but a
component signature and a plain `type` record.

An applied type names one instantiation of a generic record: `<Range T=int/>`, or
`<Range.Update T=int/>` for its derived update companion. The tag is a qualified name and each
argument binds a parameter by name to an exactly-one type, in any order. `/>` closes it, so a
suffix written after it needs no parentheses: `<Range T=int/>+` is one or more `<Range T=int/>`. In a
type position `function` after `<` is the keyword, so a function type and an applied type split on
the first token after `<` and never collide.

A closed set of scalar choices is a union whose cases all carry no payload — a *constant union*.
Discriminated unions use `type Name =` followed by the case list. A union may contain fieldless
cases and payload cases with the same `PropertyDefinition` shape used by records. The leading `|` is
optional for a list of two or more cases and required for a single case, so
`type Result = Success | Failure` declares a union while `type Result = Success` stays a type alias:
one bare name would otherwise be ambiguous between the two. A derived `<Name>.Property` union is a
constant union whose cases are the effective field names of `<Name>`.

Record and action declarations reserve the `abstract` and `extends` keywords. `abstract type Name = { ... }`
declares a non-instantiable record root, `abstract type Name extends Base = { ... }` declares an
abstract derived record, and `type Name extends Base = { ... }` declares a concrete derived record.
Only abstract records and actions may appear in the `extends` clause. A discriminated union may
extend an abstract record to inherit fields shared by every case, but unions cannot extend other
unions or concrete records.

Action inheritance example:

```nx
abstract action InputAction = {
  source: string
}

action ValueChanged extends InputAction = {
  value: string
}
```

<a id="values"></a>
## Values

```ebnf
ValueDefinition ::=
    [VisibilityModifier] "let" Identifier [":" TypeDeclaration] "=" RhsExpression
```

<a id="functions"></a>
## Functions

```ebnf
FunctionDefinition ::=
    ElementFunctionDefinition
    | ParenFunctionDefinition
    | ExternalFunctionDefinition

ExternalFunctionDefinition ::=
    [VisibilityModifier] "external" FunctionSignature ":" TypeDeclaration

FunctionSignature ::=
    Identifier "(" [PropertyDefinition {"," PropertyDefinition}] ")"
    | "<" ElementName {PropertyDefinition} "/>"

ElementFunctionDefinition ::=
    [VisibilityModifier] "let" "<" ElementName {PropertyDefinition} "/>" [":" TypeDeclaration] "=" RhsExpression

ParenFunctionDefinition ::=
    [VisibilityModifier] "let" Identifier "(" [PropertyDefinition {"," PropertyDefinition}] ")" [":" TypeDeclaration] "=" RhsExpression

PropertyDefinition ::=
    ["content"] MarkupIdentifier ["?"] ":" PropertyType ["=" RhsExpression]

(* The "type" keyword declares a type parameter rather than a value. The grammar admits it in
   every property list; post-parse validation restricts it to the leading definitions of a
   component signature or a plain record declaration, and refuses the "?" mark on one. *)
PropertyType ::=
    TypeDeclaration
    | "type"
```

External functions require a result type and have no authored body. Their implementation must be
registered for that compiler-owned module; an application or host-library declaration without a
binding is diagnosed. `///` comments document external functions and parameters as ordinary declarations.

A property, field, state field, emitted-action field or parameter is `name:T`, `name?:T`,
`name:T+` or `name?:T+`. The `?` on the name makes the property optional: it may be omitted at
construction, in which case it is the empty value, and reading it yields `T?` (or `T*` for a
`T+` property). An optional property takes no default — `name?:T = x` is rejected, because the
default already makes the property omissible — and the type slot takes an exactly-one or `+`
type, so `name:T?` and `name:T*` are rejected with the `name?:` form as the fix.

## Components

```ebnf
ComponentDefinition ::=
    [VisibilityModifier] ["abstract"] ["external"] "component" ComponentSignature ["=" ComponentBody]

ComponentSignature ::=
    "<" ElementName {PropertyDefinition} [EmitsGroup] "/>"

EmitsGroup ::=
    "emits" "{"
        EmitDefinition+
    "}"

EmitDefinition ::=
    Identifier ["extends" QualifiedName] "{"
        {PropertyDefinition}
    "}"

ComponentBody ::=
    "{"
        [StateGroup]
        ValueExpression
    "}"

StateGroup ::=
    "state" "{"
        {PropertyDefinition}
    "}"
```

Components are distinct from `let` functions. They keep the element-shaped signature syntax, but
they can also declare emitted action payloads in `emits` and persistent local state fields in
`state`. The `emits` block must contain at least one `EmitDefinition`, each emit name is a plain
identifier, and each emit/state field uses the same `PropertyDefinition` shape as other record-like
members. Inline emitted actions may optionally include an `extends` clause but remain concrete.

`State`, `<Name>.Update`, `<Name>.Property`, `<Name>.State`, and `<Name>.Props` are derived names,
not grammar productions. Every record, action, and inline emitted action has an update record
`<Name>.Update` and a property union `<Name>.Property`. A component is not a record and has neither.
Every component has a props record `<Name>.Props`, with its own `<Name>.Props.Update` and
`<Name>.Props.Property`, and a component with `state` has a state record `<Name>.State`, with its
own `<Name>.State.Update` and `<Name>.State.Property`. Inside a component body a bare `State` type
reference, element tag, or member-access base names that component's state record; there is no bare
`Props`. All are ordinary names to the parser; analysis gives them their meaning. Because
`<Component>.State` and `<Component>.Props` are taken, and `<Component>.Update` and
`<Component>.Property` read as derived names, an `EmitDefinition` or emit reference may not use the
name `Update`, `Property`, `State`, or `Props`, and a prop or state field may not be named `State`.
The intrinsic
function names `apply`, `merge`, `diff`, and `changed` are likewise ordinary identifiers to the
parser that analysis reserves.

Inline emitted action inheritance example:

```nx
abstract action InputAction = {
  source: string
}

component <SearchBox emits { ValueChanged extends InputAction { value: string } } /> = {
  <TextInput />
}
```

Within a single record, function signature, component signature, emitted action payload, or state
block, at most one `PropertyDefinition` may be prefixed by `content`. That content-marked property
receives element body content during markup-style invocation.

<a id="visualizer-declarations"></a>
## Visualizer Declarations

```ebnf
(* "visualizer" is a keyword only as the first token of a module member; elsewhere it is an
   identifier. A VisibilityModifier parses before it so that lowering can report that a visualizer
   declaration takes none. *)
VisualizerDefinition ::=
    [VisibilityModifier] "visualizer" QualifiedName "=" RhsExpression
```

A visualizer declaration tells a viewer, such as a reading view of the source, how to present one
declaration: `visualizer Choice = <ElementVisualizer title=label />`. The `QualifiedName` is its target, a
record, action, inline emitted action (`Form.Submitted`), component, or alias of a
primitive type that the module can see. The value is built from the records of the `@nx/visualizer`
standard library, which the module imports.

A visualizer declaration declares no name, takes no visibility modifier, and cannot be referred to. Its
value is checked like any other, but only written-out values are accepted: visualizer records, string
and boolean literals, and bare property or case names. Nothing in it is evaluated, and it does not
reach NX IR, generated code, or a declaration schema. Because `visualizer` is a keyword only in this
position, a prop, field, parameter, binding, or function named `visualizer` keeps working:

```nx
import "@nx/visualizer"

type Choice = { value:string label:string }
type Settings = { visualizer:string }

visualizer Choice = <ElementVisualizer title=label id=value />
```

See [Visualizer Declarations](https://nxlang.org/reference/concepts/visualizer-declarations/) for how the
target is bound and how visualizer declarations from several modules combine.

<a id="expressions"></a>
## Expressions

```ebnf
(* Right-hand side of a property/let definition, after "=" *)
RhsExpression ::=
    Element
    | Literal
    | SignedNumericLiteral
    | ContextualName
    | ContextualConstruction
    | ValuesBracedExpression

(* An unbraced value is always a literal, never an expression. A ContextualName is a single
   Identifier and deliberately never a QualifiedName: admitting `fit=Fit.cover` would also admit
   `fit=obj.field`, and that invariant would be gone. It resolves against the declared type of the
   binding site — a case of the union that types it — rather than against lexical scope. *)
ContextualName ::=
    Identifier

(* A record or union case by position, `from=(0, -5)` and `transform=rotate(45)`. Each value is an
   unbraced value too. The name has no space before its "(", and is a case of the union that the
   binding site expects, never a function in scope. The parser also reads one value without a name,
   `width=(5)`, which validation reports. *)
ContextualConstruction ::=
    "(" RhsExpression "," RhsExpression {"," RhsExpression} ")"
    | Identifier "(" [RhsExpression {"," RhsExpression}] ")"

(* A `-` directly before a numeric literal, accepted only where a literal is required. Tokenization
   is unchanged and `-` remains a prefix operator in expressions, so `a-1` is still subtraction. *)
SignedNumericLiteral ::=
    "-" ( IntegerLiteral | RealLiteral | HexLiteral | SuffixedLiteral )

(* A braced expression can be empty, a single value, or multiple, space delimited. `{}` is the
   empty value; ElementsBracedExpression and EmbedBracedExpression still require at least one
   item. *)
ValuesBracedExpression ::=
    "{" [ValueExpressions] "}"

ValuesExpression ::=
    ( ValueExpression | (ValueListItemExpression)+ )

(* Expressions that can appear in a space delimited list; other expressions need to have parens *)
ValueListItemExpression ::=
    Element
    | Literal
    | Identifier
    | ValueIfExpression
    | ValueForExpression
    | MemberAccess
    | OptionalMemberAccess
    | ExistsExpression
    | ParenFunctionCall
    | Unit
    | ParenthesizedExpression
    | PositionalValues
    | "{" "}"   (* the empty value is an item and an operand: `{ "a" {} }`, `{ x == {} }` *)

ValueExpression ::=
    ValueListItemExpression
    | PrefixUnaryExpression
    | BinaryExpression

ValueOrValuesBracedExpression ::=
    ( ValueExpression | ValuesBracedExpression )

(* There is no conditional operator: `c ? a : b` is `if c { a } else { b }`. A `?` after an
   expression is the presence test, and a `:` after that is a syntax error naming the `if` form. *)

ParenthesizedExpression ::=
    "(" ValueExpression ")"

(* Two or more values in parentheses construct the positional record that the place expects,
   `points={(0, 80) (25, 45)}`. It is a primary, so it can also be an operand, `p == (0, 0)`. *)
PositionalValues ::=
    "(" ValueOrValuesBracedExpression "," ValueOrValuesBracedExpression {"," ValueOrValuesBracedExpression} ")"

ValueIfExpression ::=
    ValueIfSimpleExpression
    | ValueIfMatchExpression
    | ValueIfConditionListExpression

ValueIfSimpleExpression ::=
    "if" ValueExpression ValuesBracedExpression ["else" ValuesBracedExpression]

ValueIfMatchExpression ::=
    "if" ValueExpression "is" "{"
    ( Pattern {"," Pattern} "=>" ValueOrValuesBracedExpression )+
    ["else" "=>" ValueOrValuesBracedExpression]
    "}"

ValueIfConditionListExpression ::=
    "if" "{"
    ( ValueExpression "=>" ValueOrValuesBracedExpression )+
    ["else" "=>" ValueOrValuesBracedExpression]
    "}"

ValueForExpression ::=
    "for" Identifier "in" ValueExpression [LoopKey] ValuesBracedExpression
    | "for" Identifier "," Identifier "in" ValueExpression [LoopKey] ValuesBracedExpression  (* With index *)

(* A loop's written key. "key" is a keyword only here, directly after the iterable. The first brace
   after it is the key, a composite one, and the next is the body. *)
LoopKey ::=
    "key" ( ValueExpression | ValuesBracedExpression )

PrefixUnaryExpression ::=
    ( "-" | "!" ) ValueExpression
BinaryExpression ::=
    ValueExpression ( "??" | "+" | "-" | "*" | "/" | "%" | ".." | "..=" | ">" | "<" | ">=" | "<=" | "==" | "!=" | "&&" | "||" ) ValueExpression
    (* ".." and "..=" build the built-in Range record; they bind looser than "+"/"-" and tighter
       than the comparisons, so `0..n + 1` is `0..(n + 1)`.
       "??" supplies a fallback for an empty value: `x ?? y` is `x` when `x` holds an item and `y`
       otherwise. It is right-associative and binds tighter than every binary arithmetic,
       comparison and logical operator, so `"a" + x ?? "b"` is `"a" + (x ?? "b")`. The prefix
       operators bind tighter still: `-x ?? 1` is `(-x) ?? 1` and `!x ?? y` is `(!x) ?? y`. *)
MemberAccess ::=
    ValueExpression "." Identifier  (* includes property/field access and union case shorthand; semantic analysis distinguishes *)
OptionalMemberAccess ::=
    ValueExpression "?." Identifier  (* `{}` when the receiver is empty, `x.m` otherwise; "?." is one token *)
ExistsExpression ::=
    ValueExpression "?"             (* `true` when the operand holds an item; binds as tightly as member access *)
(* An argument may be a braced value, so a function takes a list the same way a property is bound
   one. A non-empty ValuesBracedExpression is still not a ValueListItemExpression, so `f({{a} b})`
   does not parse: a list is not an item of a list. Only the empty brace `{}` is an item.
   A call of a positional record or union case constructs it, `Point(10, 20)`; semantic analysis
   tells it from a function's call. *)
ParenFunctionCall ::=
    ValueExpression "(" [ ValueOrValuesBracedExpression { "," ValueOrValuesBracedExpression } ] ")"

Pattern ::=
    Literal | SignedNumericLiteral | NumericPattern | QualifiedName | "{" "}"
    (* A single-segment name in pattern position is a ContextualName resolved against the
       scrutinee's type, in preference to any lexically visible binding of that name. The `{}`
       pattern matches the empty value; the arms after it, and an `else` arm, read a path
       scrutinee as present. *)

Unit ::=
    "()"

Literal ::=
    ColorLiteral
    | StringLiteral
    | IntegerLiteral
    | RealLiteral
    | HexLiteral
    | SuffixedLiteral
    | BooleanLiteral

```

Element-style construction can target regular markup elements and scoped payload union cases. A
payload union case is constructed with its qualified case name, for example
`<LoadState.failed message={"Offline"} />`. A fieldless union case can be written as member access,
for example `LoadState.idle`, and may also use an empty scoped constructor. A case declared with
PositionalFields may also be written as a call, `Transform.rotate(45)`, or `rotate(45)` where its union is
expected.

Match-style `if value is { ... }` arms accept qualified union case patterns such as
`LoadState.failed`. When the scrutinee is a local identifier, a matching arm narrows that identifier
to the selected case inside the arm body. A match over a union-typed scrutinee must cover all cases
unless it has an `else` arm.

A numeric scrutinee may be matched against a `NumericPattern`, `in 0.0..1.0` or `> 0 && <= 10`, the
patterns a `WhereClause` takes; a comma still separates alternatives. Within an arm whose only
pattern is numeric, a local identifier scrutinee is narrowed to the pattern's interval. An unbraced
arm body ends where the next arm's pattern begins, decided by the "=>" after it, so `1 => 5 -1 => 6`
is two arms, not `5 - 1`.

<a id="elements"></a>
## Elements

```ebnf
(* list of elements, with if/for and interpolations allowed *)
ElementsExpression ::=
    ( Element | ElementsIfExpression | ElementsForExpression | ValuesBracedExpression )+

ElementsBracedExpression ::=
    "{" ElementsExpression "}"

ElementOrElementsBracedExpression ::=
    Element | ElementBracedExpression

ElementsIfExpression ::=
    ElementsIfSimpleExpression
    | ElementsIfMatchExpression
    | ElementsIfConditionListExpression

ElementsIfSimpleExpression ::=
    "if" ValueExpression ElementsBracedExpression ["else" ElementsBracedExpression]

ElementsIfMatchExpression ::=
    "if" ValueExpression "is" "{"
    ( Pattern {"," Pattern} "=>" ElementOrElementsBracedExpression )+
    ["else" "=>" ElementOrElementsBracedExpression]
    "}"

ElementsIfConditionListExpression ::=
    "if" "{"
    ( ValueExpression "=>" ElementOrElementsBracedExpression )+
    ["else" "=>" ElementOrElementsBracedExpression]
    "}"

ElementsForExpression ::=
    "for" Identifier "in" ValueExpression [LoopKey] ElementsBracedExpression
    | "for" Identifier "," Identifier "in" ValueExpression [LoopKey] ElementsBracedExpression  (* With index *)

Element ::=
    "<" ElementName PropertyList "/>"
    | "<" ElementName PropertyList ">" ElementsExpression "</" ElementName ">"
    | TextElement

TextElement ::=
    "<" ElementName ":" PropertyList ">" TextContent "</" ElementName ">"
    | "<" ElementName ":" "raw" PropertyList ">" RawTextRun "</" ElementName ">"
    | "<" ElementName ":" TextType PropertyList ">" EmbedTextContent "</" ElementName ">"
    | "<" ElementName ":" TextType "raw" PropertyList ">" RawTextRun "</" ElementName ">"

(* list of properties, with if allowed *)
PropertyList ::=
    {PropertyValue | PropertyListIf | PropertySpread}

(* Sets a property for each field of a record; an operand longer than a path takes braces *)
PropertySpread ::=
    "..." (Identifier {"." Identifier} | ValuesBracedExpression)

PropertyListIf ::=
    PropertyListIfSimple
    | PropertyListIfMatch
    | PropertyListIfConditionList

PropertyListIfSimple ::=
    "if" ValueExpression "{" PropertyList "}" ["else" "{" PropertyList "}"]

PropertyListIfMatch ::=
    "if" ValueExpression "is" "{"
    ( Pattern {"," Pattern} "=>" PropertyList )+
    ["else" "=>" PropertyList]
    "}"

PropertyListIfConditionList ::=
    "if" "{"
    ( ValueExpression "=>" PropertyList )+
    ["else" "=>" PropertyList]
    "}"

TextContent ::=
    ( TextRun | TextChildElement | ValuesBracedExpression )+

(* Text allows other text elements as children, without needing the ":" *)
TextChildElement ::=
    "<" ElementName PropertyList "/>"
    | "<" ElementName PropertyList ">" TextContent "</" ElementName ">"

EmbedTextContent ::=
    ( EmbedTextRun | EmbedBracedExpression )+

EmbedBracedExpression ::=
    "@{" (ValueExpression)+ "}"

TextType ::=
    Identifier

ElementName ::=
    QualifiedMarkupName

PropertyValue ::=
    QualifiedMarkupName "=" RhsExpression

```

<a id="lexical-structure"></a>
## Lexical Structure

```ebnf
Letter      ::=
    "A" ... "Z" | "a" ... "z"
Digit       ::=
    "0" ... "9"
HexDigit    ::=
    Digit | "A" ... "F" | "a" ... "f"
Whitespace  ::=
    " " | "\t" | "\r" | "\n"

(* Comments are treated as whitespace/trivia and ignored by the parser. *)
Comment              ::= DocComment | LineComment | BlockComment
LineComment          ::= "//" { ? any character except "\r" and "\n" ? } [ "\r" | "\n" ]

(* A doc comment is a line comment with exactly three slashes; four or more is a LineComment. It is
   trivia to the parser, and a post-parse pass attaches it to the declaration or member it
   documents: a leading block of `///` lines documents the item on the next line, and a trailing
   `///` documents the one item that starts and ends on its line, continuing onto the `///` lines
   directly below it that start at its column. Its text is CommonMark. See the
   language reference's Comments page for the attachment rules and their errors. *)
DocComment           ::= "///" [ ? any character except "/", "\r" and "\n" ?
                                 { ? any character except "\r" and "\n" ? } ] [ "\r" | "\n" ]

(* Block comments support nesting of the same kind. *)
BlockComment         ::= CBlockComment | HtmlBlockComment
CBlockComment        ::= "/*" CBlockContent "*/"
HtmlBlockComment     ::= "<!--" HtmlBlockContent "-->"
CBlockContent        ::= { CBlockChar | CBlockComment }        (* allows nested /* */ *)
HtmlBlockContent     ::= { HtmlBlockChar | HtmlBlockComment }  (* allows nested <!-- --> *)
CBlockChar           ::= ? any character including newline, except "/*" and "*/" ?
HtmlBlockChar        ::= ? any character including newline, except "<!--" and "-->" ?

(* Notes: Comments may appear anywhere whitespace is allowed, but are not recognized inside
   string literals or textual content (e.g., TextRun/Text elements). *)

Identifier  ::=
    ( Letter | "_" ) { Letter | Digit | "_" }
MarkupIdentifier  ::=
    ( Letter | "_" ) { Letter | Digit | "_" | "-" }

QualifiedName  ::=
    Identifier { "." Identifier }
QualifiedMarkupName  ::=
    Identifier { "." MarkupIdentifier }

Entity      ::=
    NamedEntity | NumericEntity

NamedEntity      ::=
    "&" EntityName ";"
EntityName       ::=
    "lt" | "gt" | "amp" | "quot" | "apos" | "lbrace" | "rbrace" | "nbsp"

NumericEntity    ::=
    "&#" Digits ";" | "&#x" HexDigits ";"
Digits           ::=
    Digit { Digit }
DigitsUnderscore ::=
    Digit { ["_"] Digit }
HexDigits        ::=
    HexDigit { HexDigit }

StringLiteral ::=
    '"' { StringCharDoubleQuoted | Entity } '"'
    | "'" { StringCharSingleQuoted | Entity } "'"
StringCharDoubleQuoted ::=
    ? any character except '"' and "&" ?
StringCharSingleQuoted ::=
    ? any character except "'" and "&" ?

IntegerLiteral   ::=
    DigitsUnderscore
RealLiteral      ::=
    DigitsUnderscore "." DigitsUnderscore [ExponentPart]
    | DigitsUnderscore ExponentPart
ExponentPart     ::=
    ( "e" | "E" ) [ "+" | "-" ] DigitsUnderscore

(* A number with a unit, `50%`, `12px`, `1.5s`, is one token with no space inside, so `10 % 3` is a
   remainder and `10%` a percentage. The expected type gives the suffix its meaning. Validation
   reports a suffix that is not "%" or ASCII letters, and one in a Pattern or a WhereClause. *)
SuffixedLiteral  ::=
    ( IntegerLiteral | RealLiteral ) ( "%" | Identifier )

HexLiteral       ::=
    ( "0x" | "0X" ) HexDigitsUnderscore
HexDigitsUnderscore  ::=
    HexDigit { ["_"] HexDigit }

BooleanLiteral  ::=
    "true" | "false"

TextRun          ::= ( TextChar | Entity | EscapedBrace )+
EmbedTextRun     ::= ( TextChar | Entity | EscapedBrace | EscapedAtSign )+

TextChar         ::=
    ? any character except "<", "&", and "{" ?

RawTextRun          ::= ( RawTextChar )+
RawTextChar         ::=
     ? any character other than '<'; the sequence '</' terminates the run ?

EscapedBrace     ::=
    "\{" | "\}"
    ? "\{" and "\}" sequences are treated as escapes; other backslashes remain literal. ?

EscapedAtSign    ::=
    "\@"
    ? "\@" is treated as an escape; other backslashes remain literal. ?
```

### Color literals

`#RGB`, `#RGBA`, `#RRGGBB`, and `#RRGGBBAA` are sRGB color expressions, with alpha last. Hex digits are case-insensitive; shorthand repeats each nibble. Channels decode to float32 byte/255 values and omitted alpha is 1. Literals infer the canonical `@nx/color` Color record without explicit imports. Quoted colors remain strings.

```nx
let accent = #5b6ef5
let translucent = #00000080
```

```ebnf
ColorLiteral ::= "#" ( HexDigit{3} | HexDigit{4} | HexDigit{6} | HexDigit{8} )
```

Literals can appear in defaults, sequences, ordinary expressions and bare element properties. An adjacent identifier character makes the entire hash-prefixed token invalid. Formatting preserves source spelling.
