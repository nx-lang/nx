# NX Grammar Spec (Token-Oriented, AI-Friendly)

This is the machine-oriented grammar for NX. It is:
- Non-left-recursive and left-factored (single-token lookahead chooses branches).
- Operator-free for conventional expressions; a separate precedence table drives a Pratt parser.
- Token-oriented: productions expand to token kinds (UPPER_SNAKE) or other nonterminals (CamelCase).
- AST-oriented: each rule includes its node type and fields.
- Naming follows Roslyn conventions: AST node types use the `Syntax` suffix (e.g., `FunctionDefinitionSyntax`, `ValueIfExpressionSyntax`).

Source of truth for language shape: nx-grammar.md. This spec re-expresses it in a parser-ready form.

## Token Vocabulary

Terminals are UPPER_SNAKE token kinds produced by the lexer. Lexeme hints are illustrative; actual lexing rules are defined by the lexer.

Keywords
- PRIVATE ("private")
- EXPORT ("export")
- IMPORT ("import")
- FROM ("from")
- AS ("as")
- ACTION ("action")
- COMPONENT ("component")
- EMITS ("emits")
- STATE ("state")
- TYPE ("type")
- ABSTRACT ("abstract")
- EXTERNAL ("external")
- EXTENDS ("extends")
- LET ("let")
- IF ("if"), ELSE ("else"), IS ("is")
- FOR ("for"), IN ("in")
- RAW ("raw")
- VISUALIZER ("visualizer"; a keyword only as the first token of a module member, an IDENTIFIER elsewhere)
- WHERE ("where"; a keyword only directly after a type, an IDENTIFIER elsewhere)
- KEY ("key"; a keyword only as the first token of a record body entry or directly after a loop's
  iterable, a MARKUP_IDENTIFIER or IDENTIFIER elsewhere)

Primitive types (keywords)
- STRING ("string")
- INT ("int")
- INT32 ("int32"), INT64 ("int64")
- FLOAT32 ("float32"), FLOAT64 ("float64")
- BOOLEAN ("boolean")
- OBJECT ("object")

Identifiers and names
- IDENTIFIER (letters, digits, underscore; starts with letter/underscore)
- MARKUP_IDENTIFIER (letters, digits, underscore, hyphen)

Literals
- STRING_LITERAL
- INT_LITERAL
- REAL_LITERAL
- HEX_LITERAL
- SUFFIXED_LITERAL (a decimal INT_LITERAL or REAL_LITERAL with `%` or a name right after it: `50%`, `12px`)
- BOOL_LITERAL (true|false)

 Punctuation and operators
- LT (<), GT (>)
- LPAREN (() , RPAREN ())
- LBRACE ({), RBRACE (})
- LBRACK ([), RBRACK (])
- SLASH (/), COLON (:), COMMA (,), DOT (.)
- FAT_ARROW (=>)
- EQ (=)
- QMARK (?)
- QMARK_DOT (?.), QMARK_QMARK (??)
- PIPE (|)
 - PLUS (+), MINUS (-), STAR (*), SLASH (/), PERCENT (%)
 - BANG (!)
 - DOT_DOT (..), DOT_DOT_EQ (..=)
 - LT_EQ (<=), GT_EQ (>=), EQ_EQ (==), BANG_EQ (!=)
 - AMP_AMP (&&), PIPE_PIPE (||)

Text content tokens (inside text elements)
- TEXT_CHUNK (sequence of text chars excluding '<', '&', '{'; backslashes are literal unless part of an escaped brace)
- ENTITY (named or numeric entity; e.g., &amp; &#10;)
- ESCAPED_LBRACE (`"\{"`)
- ESCAPED_RBRACE (`"\}"`)
- ESCAPED_AT (`"\@"`; only appears in typed text content)
- Only the listed escape sequences are treated as escapes; any other backslash-prefixed sequences remain literal text.

Embed text tokens
- EMBED_TEXT_CHUNK — produced only inside typed text content; scanners split runs at the `@{` interpolation delimiter and at `\@` escapes.

Special
- EOF (end of file)

Trivia (whitespace/comments; skipped by lexer)
- WHITESPACE (spaces, tabs, newlines)
- DOC_COMMENT ("///" not followed by a fourth "/", to end of line)
- LINE_COMMENT ("//" to end of line, including "////" and longer)
- BLOCK_COMMENT ("/*" … "*/"; nests with same-kind openers)
- HTML_BLOCK_COMMENT ("<!--" … "-->"; nests with same-kind openers)

Notes
- The lexer does not produce tokens for trivia; they are attached as trivia or discarded.
- Comments and whitespace may appear between any tokens.
- Block comments are nestable with same-kind openers only. The lexer maintains a depth counter: increment on opener, decrement on closer, emit one token at depth 0. Unterminated blocks are lexing errors.
- Comments are not recognized inside string literals or text content tokens (TEXT_CHUNK/ENTITY/ESCAPED_*, EMBED_TEXT_CHUNK, RAW_TEXT_CHUNK).
- A DOC_COMMENT is trivia to the parser like any comment. A post-parse pass attaches it by line
  position: consecutive leading `///` lines document the outermost declaration or member whose
  first token starts the next line, and a trailing `///` documents the one outermost item that
  starts and ends on its line. A trailing `///` continues onto the `///` lines directly below it
  that start at its column. A doc comment that documents nothing, a trailing one whose line has
  more than one such item, a `///` line directly below a trailing one but not aligned with it, and
  an item documented both ways are each a syntax error (`dangling-doc-comment`,
  `ambiguous-trailing-doc-comment`, `misaligned-doc-comment-continuation`,
  `duplicate-doc-comment`).

Raw text tokens
- RAW_TEXT_CHUNK — produced only inside raw text content; scanners treat '{', '}', '&' as ordinary characters.

## Operator Precedence (Pratt)

Conventional expressions (non-markup) use a Pratt parser with the following precedence and associativity. Higher number binds tighter.

 140: Paren function call, member access
- Paren function call: led token: LPAREN … RPAREN, left-associative
  - form: callee LPAREN [Expr (COMMA Expr)*] RPAREN → ParenFunctionCall(callee, args)
- Member access: led token: DOT IDENTIFIER, left-associative
  - form: left DOT IDENTIFIER → MemberAccess(left, name)
  - Note: Handles both property/field access on values and union case access; semantic analysis distinguishes based on whether left resolves to a type or value
- Optional member access: led token: QMARK_DOT IDENTIFIER, left-associative
  - form: left QMARK_DOT IDENTIFIER → OptionalMemberAccess(left, name)
  - `{}` when `left` is empty, `left.name` otherwise; `left` is evaluated once
- Presence test: led token: QMARK (postfix)
  - form: operand QMARK → ExistsExpression(operand)
  - `true` when the operand holds at least one item; `QMARK_DOT` and `QMARK_QMARK` are single
    tokens, so `x?.m` and `x ?? y` never lex as a presence test followed by `.` or `?`

 130: Prefix unary, right-associative
 - Prefix minus: nud token: MINUS
   - form: MINUS Expr → PrefixUnaryExpression(op: MINUS, expr)
 - Prefix not: nud token: BANG
   - form: token Expr → PrefixUnaryExpression(op: token, expr)

125: Fallback, right-associative
- QMARK_QMARK (??)
  - form: left QMARK_QMARK Expr → BinaryExpression, lowered to a coalesce expression
  - `x ?? y` is `x` when `x` holds an item and `y` otherwise; `y` is evaluated only then.
  - Above arithmetic, unlike C# and Swift, so `"Author: " + name ?? "Anonymous"` is
    `"Author: " + (name ?? "Anonymous")`; the low-binding parse would be a type error in NX every
    time, since `+` takes exactly-one operands.

 120: Multiplicative, left-associative
- STAR (*), SLASH (/), PERCENT (%)

110: Additive, left-associative
- PLUS (+), MINUS (-)

100: Range, left-associative
- DOT_DOT (..), DOT_DOT_EQ (..=)
  - form: left (DOT_DOT | DOT_DOT_EQ) Expr → BinaryExpression, lowered to a range expression
  - Between additive and relational, so an arithmetic bound needs no parentheses (`0..n + 1` is
    `0..(n + 1)`) and a comparison of two ranges reads left to right (`1..5 == 1..=4`).
  - Left-associative, so `1..5..9` parses and is rejected by the checker — a Range is not a numeric
    bound — which reads better than a parse error.

90: Relational, left-associative
- LT (<), GT (>), LT_EQ (<=), GT_EQ (>=)

80: Equality, left-associative
- EQ_EQ (==), BANG_EQ (!=)

40: Logical AND, left-associative
- AMP_AMP (&&)

30: Logical OR, left-associative
- PIPE_PIPE (||)

There is no conditional operator. `c ? a : b` is written `if c { a } else { b }`; the shape is
recognised after the parse fails at its `:` and reported with that `if` form.

Grouping
- LPAREN Expr RPAREN binds as a primary (handled in nud for LPAREN).

 Notes
 - Unit literal is distinct: LPAREN RPAREN → Unit.

## Grammar (Left-Factored, Token-Oriented)

Nonterminals are CamelCase. Terminals are UPPER_SNAKE tokens.

ModuleDefinition (AST: ModuleDefinitionSyntax)
- ModuleDefinition → ImportStatement* ModuleMember* Element? EOF
  - fields: imports: ImportStatementSyntax[], members: ModuleMemberSyntax[], moduleElement?: MarkupElementSyntax

ModuleMember (AST: ModuleMemberSyntax is a sum type)
- ModuleMember → ActionDefinition
- ModuleMember → TypeDefinition
- ModuleMember → ValueDefinition
- ModuleMember → FunctionDefinition
- ModuleMember → ComponentDefinition
- ModuleMember → VisualizerDefinition

ImportStatement (AST: ImportStatementSyntax)
- ImportStatement → IMPORT WildcardImport
- ImportStatement → IMPORT SelectiveImportList FROM LibraryPath
  - fields: kind: WildcardImportSyntax | SelectiveImportListSyntax, path?: LibraryPathSyntax

ImportClause (AST: ImportClauseSyntax is a sum type)
- ImportClause → WildcardImport
- ImportClause → SelectiveImportList

WildcardImport (AST: WildcardImportSyntax)
- WildcardImport → LibraryPath (AS IDENTIFIER)?
  - fields: path: LibraryPathSyntax, alias?: string

SelectiveImportList (AST: SelectiveImportListSyntax)
- SelectiveImportList → LBRACE SelectiveImportListEntriesOpt RBRACE
  - fields: entries: SelectiveImportSyntax[]

SelectiveImportListEntriesOpt
- SelectiveImportListEntriesOpt → SelectiveImport (COMMA SelectiveImport)* COMMA?
- SelectiveImportListEntriesOpt → ε

SelectiveImport (AST: SelectiveImportSyntax)
- SelectiveImport → IDENTIFIER (AS QualifiedName)?
  - fields: name: string, alias?: QualifiedNameSyntax

LibraryPath (AST: LibraryPathSyntax)
- LibraryPath → STRING_LITERAL
  - fields: value: string
  - A value whose first segment is `@nx` names a standard library, NX source the compiler carries
    (`"@nx/agent"`). It is not resolved relative to the importing module, and only the two-segment
    form `@nx/<name>` names a library. The whole `@nx/` root is reserved for the prelude and the
    standard libraries.

VisibilityModifier
- VisibilityModifier → PRIVATE
- VisibilityModifier → EXPORT

TypeDefinition (AST: TypeDefinitionSyntax is a sum type)
- TypeDefinition → RecordDefinition (RecordDefinitionSyntax)
- TypeDefinition → UnionDefinition (UnionDefinitionSyntax)
- TypeDefinition → TypeAliasDefinition (TypeAliasDefinitionSyntax)

RecordDefinition (AST: RecordDefinitionSyntax)
- RecordDefinition → VisibilityModifier? ABSTRACT? TYPE IDENTIFIER RecordExtendsClauseOpt EQ LBRACE KeyClause? RecordPropertyDefinition* RBRACE
- RecordDefinition → VisibilityModifier? ABSTRACT? TYPE IDENTIFIER RecordExtendsClauseOpt EQ PositionalFields
  - fields: visibility?: "private"|"export", isAbstract: boolean, name: string, base?: QualifiedNameSyntax, key?: KeyClauseSyntax, isPositional: boolean, properties: RecordPropertyDefinitionSyntax[]

PositionalFields
- PositionalFields → LPAREN RecordPropertyDefinition (COMMA RecordPropertyDefinition)* RPAREN
  - note: a COLON or QMARK COLON after the first name tells the list from a parenthesized type, so
    `type A = (B)` is a TypeAliasDefinition.
  - note: the parser also accepts an empty list, a KeyClause as an entry, ABSTRACT before the type,
    one positional case without its PIPE, and the list on an action or an emitted action. Validation
    reports each of them.

KeyClause (AST: KeyClauseSyntax)
- KeyClause → KEY MARKUP_IDENTIFIER
- KeyClause → KEY LBRACE MARKUP_IDENTIFIER+ RBRACE
  - fields: fields: string[]
  - note: the parser accepts a clause as any entry of a record, action or union case body; lowering
    accepts only one, as the first entry of a TYPE record, and reports `misplaced-key-clause` for any
    other.

ActionDefinition (AST: ActionDefinitionSyntax)
- ActionDefinition → VisibilityModifier? ABSTRACT? ACTION IDENTIFIER RecordExtendsClauseOpt EQ LBRACE RecordPropertyDefinition* RBRACE
  - fields: visibility?: "private"|"export", isAbstract: boolean, name: string, base?: QualifiedNameSyntax, properties: RecordPropertyDefinitionSyntax[]

RecordExtendsClauseOpt
- RecordExtendsClauseOpt → EXTENDS QualifiedName
- RecordExtendsClauseOpt → ε

UnionDefinition (AST: UnionDefinitionSyntax)
- UnionDefinition → VisibilityModifier? TYPE IDENTIFIER UnionExtendsClauseOpt EQ UnionCaseList
  - fields: visibility?: "private"|"export", name: string, base?: QualifiedNameSyntax, cases: UnionCaseSyntax[]

UnionExtendsClauseOpt
- UnionExtendsClauseOpt → EXTENDS QualifiedName
- UnionExtendsClauseOpt → ε
  - note: semantic validation accepts only abstract record bases here; unions remain closed and cannot extend unions.

UnionCaseList
- UnionCaseList → UnionCase+
  - note: the leading PIPE on the first case is required. `type Result = Success | Failure` is not a union declaration.

UnionCase (AST: UnionCaseSyntax)
- UnionCase → PIPE "implicit"? IDENTIFIER UnionCasePayloadOpt UnitsClauseOpt
  - note: `implicit` is a keyword only before a case's name. Analysis accepts it on one case of a union, with exactly one required field.
  - fields: isImplicit: boolean, name: string, properties: PropertyDefinitionSyntax[], units?: UnitsClauseSyntax

UnionCasePayloadOpt
- UnionCasePayloadOpt → LBRACE PropertyDefinition* RBRACE
- UnionCasePayloadOpt → PositionalFields
- UnionCasePayloadOpt → ε

RecordPropertyDefinition (AST: RecordPropertyDefinitionSyntax)
- RecordPropertyDefinition → CONTENT? MARKUP_IDENTIFIER QMARK? COLON PropertyType RecordPropertyDefaultOpt
  - fields: modifier?: "content", name: string, optional: boolean, type: TypeSyntax | "type", default?: ExpressionSyntax

RecordPropertyDefaultOpt
- RecordPropertyDefaultOpt → EQ RhsExpression
- RecordPropertyDefaultOpt → ε

TypeAliasDefinition (AST: TypeAliasDefinitionSyntax)
- TypeAliasDefinition → VisibilityModifier? TYPE IDENTIFIER EQ Type UnitsClauseOpt
  - fields: visibility?: "private"|"export", name: string, type: TypeSyntax, units?: UnitsClauseSyntax

UnitsClause (AST: UnitsClauseSyntax)
- UnitsClause → "units" LBRACE UnitDefinition* RBRACE
  - note: `units` is a keyword only after an alias's type or a union case. Validation requires at least one unit, each named once.
- UnitDefinition → ( IDENTIFIER | PERCENT ) ( EQ ( INT_LITERAL | REAL_LITERAL | HEX_LITERAL | SUFFIXED_LITERAL | SignedNumericLiteral ) )?
  - fields: name: string, factor?: LiteralExpressionSyntax
  - note: validation requires a name of ASCII letters or `%`, and a positive factor.
- UnitsClauseOpt → UnitsClause | ε

ValueDefinition (AST: ValueDefinitionSyntax)
- ValueDefinition → VisibilityModifier? LET IDENTIFIER ValueDefinitionTypeOpt EQ RhsExpression
  - fields: visibility?: "private"|"export", name: string, type?: TypeSyntax, value: ExpressionSyntax

ValueDefinitionTypeOpt
- ValueDefinitionTypeOpt → COLON Type
- ValueDefinitionTypeOpt → ε

VisualizerDefinition (AST: VisualizerDefSyntax)
- VisualizerDefinition → VisibilityModifier? VISUALIZER QualifiedName EQ RhsExpression
  - fields: visibility?: "private"|"export" (parsed so lowering can reject it), target: QualifiedNameSyntax, value: ExpressionSyntax

Type (AST: TypeSyntax)
- Type → PrimitiveType OccurrenceSuffix?
- Type → UserDefinedType OccurrenceSuffix?
- Type → FunctionType OccurrenceSuffix?
- Type → AppliedType OccurrenceSuffix?
- Type → ParenthesizedType OccurrenceSuffix?
- Type → Type WhereClause
  - fields: kind: "primitive"|"user"|"function"|"applied", name?: string (qualified), params?: FunctionTypeParamSyntax[], result?: TypeSyntax, args?: TypeArgumentSyntax[], occurrence: "one"|"optional"|"oneOrMore"|"zeroOrMore", constraint?: NumericPatternSyntax

WhereClause
- WhereClause → WHERE NumericPattern
  - The clause ends at the first token that cannot continue the pattern, so a whitespace-separated
    field list needs no separator after it. A field or parameter named `where` right after a type is
    an IDENTIFIER when COLON or QMARK COLON follows it.
  - Analysis accepts it only on a numeric type with no occurrence suffix; a leading operand,
    PIPE_PIPE, COMMA or any other expression parses here and is reported as `invalid-constraint`.

NumericPattern (AST: NumericPatternSyntax)
- NumericPattern → NumericPatternTerm (AMP_AMP NumericPatternTerm)*
- NumericPatternTerm → IN NumericBound (DOT_DOT | DOT_DOT_EQ) NumericBound
- NumericPatternTerm → (LT | LT_EQ | GT | GT_EQ) NumericBound
- NumericBound → INT_LITERAL | REAL_LITERAL | HEX_LITERAL | SignedNumericLiteral
  - fields: terms: { kind: "range"|"rangeInclusive"|"lt"|"le"|"gt"|"ge", low?: literal, high?: literal }[]
  - The terms intersect into one interval whose ends are each inclusive, exclusive or open.

OccurrenceSuffix
- OccurrenceSuffix → QMARK        (zero or one)
- OccurrenceSuffix → PLUS         (one or more)
- OccurrenceSuffix → STAR         (zero or more)
  - The parser admits a run of suffixes and the former `LBRACK RBRACK` so that post-parse
    validation can name the fault: a second suffix is "already carries an occurrence", and `[]`
    is rejected naming `*` and `+`.

FunctionType (AST: FunctionTypeSyntax)
- FunctionType → LT FUNCTION PropertyDefinition* SLASH GT COLON Type
- FunctionType → LT FUNCTION ELLIPSIS SLASH GT COLON Type
  - fields: params: FunctionTypeParamSyntax[] (name, type, isContent), anyParams: boolean,
    result: TypeSyntax
  - `ELLIPSIS` is the token `...`. It leaves the parameters unspecified (`anyParams` is true and
    `params` is empty): `<function ... />: R` is the type of a function of any parameters whose
    result satisfies `R`. It stands for the whole parameter list and is accepted nowhere else in
    the grammar. The parser admits it beside `PropertyDefinition`s so that post-parse validation
    can reject the mix by name ("`...` stands for the whole parameter list") rather than as a
    parse error.
  - `FUNCTION` is the contextual keyword `function`, a keyword only after `LT` in type position; the
    identifier `function` keeps its meaning everywhere else.
  - The trailing `Type` takes suffixes greedily: a suffix after the result binds to the result.

AppliedType (AST: AppliedTypeSyntax)
- AppliedType → LT QualifiedName TypeArgument* SLASH GT
  - fields: name: QualifiedNameSyntax, args: TypeArgumentSyntax[]
  - Names one instantiation of a generic record, spelled as the element that constructs it with
    only its type arguments: `<Range T=int/>`, `<Range.Update T=int/>`.
  - `FUNCTION` is a keyword only in the name slot, so an applied type and a `FunctionType` split on
    the first token after `LT` and never collide; a record named `function` cannot be applied.
  - `TypeArgument*`, not `+`: `<Range/>` parses, so a missing argument is reported by parameter
    name rather than as a parse error.
  - `SLASH GT` closes it, so an `OccurrenceSuffix` after it needs no parentheses.
  - A type argument is an exactly-one type: `<Box T=int?/>` is a type-checker diagnostic.

TypeArgument (AST: TypeArgumentSyntax)
- TypeArgument → IDENTIFIER EQ Type
  - fields: name: string, type: TypeSyntax
  - Arguments bind parameters by name and may be written in any order; semantic analysis reorders
    them into the record's declaration order and reports an unknown, duplicate or missing one.

ParenthesizedType
- ParenthesizedType → LPAREN Type RPAREN
  - No AST node of its own: it denotes the enclosed type, and exists so a suffix can apply to a
    function type as a whole, `(<function />: DrawnNode)?`.

Semantic note: a type reference carries at most one occurrence suffix, so post-parse validation
rejects a second one along a chain, looking through parentheses: `string?`, `string+`, `string*`
and `(string)+` are valid; `string??`, `string?+`, `(string+)*` and `<function />: int*?` are
invalid. A function type's result is a chain of its own, so `(<function />: string+)+` is valid.
There is no optional sequence and no sequence of optionals. The rule is completed at type
resolution, which rejects a suffix whose base resolves through an alias to a suffixed type.

PrimitiveType (AST: PrimitiveTypeSyntax)
- PrimitiveType → STRING | INT32 | INT64 | FLOAT32 | FLOAT64 | BOOLEAN | OBJECT
  - fields: name: "string"|"int"|"int32"|"int64"|"float32"|"float64"|"boolean"|"object"

Semantic note: `void` is not among them, and there is no unit type in inference either. An `if`
with no `else` is read as having an `else { }`, so its type is a sequence of what its branches
produce rather than a unit type, and no diagnostic renders a type as `void`. `void` in type position
is an ordinary named type reference like any other undeclared name.

UserDefinedType (AST: UserTypeSyntax)
- UserDefinedType → QualifiedName
  - fields: name: QualifiedNameSyntax

FunctionDefinition (AST: FunctionDefinitionSyntax is a sum type)
- FunctionDefinition → ElementFunctionDefinition        (ElementFunctionDefinitionSyntax)
- FunctionDefinition → ParenFunctionDefinition          (ParenFunctionDefinitionSyntax)
- FunctionDefinition → ExternalFunctionDefinition       (ElementFunctionDefinitionSyntax | ParenFunctionDefinitionSyntax with isExternal)

ComponentDefinition (AST: ComponentDefinitionSyntax)
- ComponentDefinition → VisibilityModifier? ABSTRACT? EXTERNAL? COMPONENT ComponentSignature (EQ ComponentBody)?
  - fields: visibility?: "private"|"export", isAbstract: boolean, isExternal: boolean, signature: ComponentSignatureSyntax, body?: ComponentBodySyntax

ComponentSignature (AST: ComponentSignatureSyntax)
- ComponentSignature → LT ElementName PropertyDefinition* EmitsGroupOpt SLASH GT
  - fields: name: QualifiedMarkupNameSyntax, parameters: PropertyDefinitionSyntax[], emits?: EmitsGroupSyntax

EmitsGroupOpt
- EmitsGroupOpt → EmitsGroup
- EmitsGroupOpt → ε

EmitsGroup (AST: EmitsGroupSyntax)
- EmitsGroup → EMITS LBRACE EmitDefinition+ RBRACE
  - fields: definitions: EmitDefinitionSyntax[]

EmitDefinition (AST: EmitDefinitionSyntax)
- EmitDefinition → IDENTIFIER EmitExtendsClauseOpt LBRACE PropertyDefinition* RBRACE
  - fields: name: string, base?: QualifiedNameSyntax, properties: PropertyDefinitionSyntax[]
  - note: emit names are plain identifiers, so dotted or hyphenated names are not valid here

EmitExtendsClauseOpt
- EmitExtendsClauseOpt → EXTENDS QualifiedName
- EmitExtendsClauseOpt → ε

ComponentBody (AST: ComponentBodySyntax)
- ComponentBody → LBRACE StateGroupOpt ValueExpression RBRACE
  - fields: state?: StateGroupSyntax, body: ExpressionSyntax

StateGroupOpt
- StateGroupOpt → StateGroup
- StateGroupOpt → ε

StateGroup (AST: StateGroupSyntax)
- StateGroup → STATE LBRACE PropertyDefinition* RBRACE
  - fields: properties: PropertyDefinitionSyntax[]

ElementFunctionDefinition (AST: ElementFunctionDefinitionSyntax)
- ElementFunctionDefinition → VisibilityModifier? LET LT ElementName PropertyDefinition* SLASH GT FunctionReturnTypeOpt EQ RhsExpression
  - fields: visibility?: "private"|"export", elementName: QualifiedMarkupNameSyntax, parameters: PropertyDefinitionSyntax[], returnType?: TypeSyntax, isExternal: boolean, body?: ExpressionSyntax

ParenFunctionDefinition (AST: ParenFunctionDefinitionSyntax)
- ParenFunctionDefinition → VisibilityModifier? LET IDENTIFIER LPAREN ParenParameterListOpt RPAREN FunctionReturnTypeOpt EQ RhsExpression
  - fields: visibility?: "private"|"export", name: string, parameters: PropertyDefinitionSyntax[], returnType?: TypeSyntax, isExternal: boolean, body?: ExpressionSyntax

ExternalFunctionDefinition (AST: ElementFunctionDefinitionSyntax | ParenFunctionDefinitionSyntax)
- ExternalFunctionDefinition → VisibilityModifier? EXTERNAL FunctionSignature COLON Type
  - fields: visibility?: "private"|"export", isExternal: true, name/elementName, parameters: PropertyDefinitionSyntax[], returnType: TypeSyntax, body: absent
- FunctionSignature → IDENTIFIER LPAREN ParenParameterListOpt RPAREN
- FunctionSignature → LT ElementName PropertyDefinition* SLASH GT
  - A runtime binding is required. Return types are mandatory and authored bodies are invalid.
  - For recovery the parser accepts missing return annotations and authored bodies, then syntax
    validation diagnoses the external declaration without consuming subsequent declarations.
  - An external value-shaped declaration is also retained for recovery, but validation rejects it:
    external declarations must have an explicit function parameter list.

ParenParameterListOpt
- ParenParameterListOpt → ParenParameterList
- ParenParameterListOpt → ε

ParenParameterList
- ParenParameterList → PropertyDefinition (COMMA PropertyDefinition)*
  - Note: we intentionally reuse `PropertyDefinition` here so paren-style and element-style
    declarations share the same syntax tree representation for parameters (name, type, default).

FunctionReturnTypeOpt
- FunctionReturnTypeOpt → COLON Type
- FunctionReturnTypeOpt → ε

PropertyDefinition (AST: PropertyDefinitionSyntax)
- PropertyDefinition → CONTENT? MARKUP_IDENTIFIER QMARK? COLON PropertyType [EQ RhsExpression]
  - fields: modifier?: "content", name: string, optional: boolean, type: TypeSyntax | "type", default?: ExpressionSyntax
  - `QMARK` on the name marks the property optional: omitted at construction it is the empty
    value, and it reads as `T?` (or `T*` when its type is `T+`). Type checking rejects a default
    on an optional property and a `?` or `*` occurrence in the type slot, offering the `name?:`
    form; the mark is the one way a property admits zero.

PropertyType
- PropertyType → Type
- PropertyType → TYPE
  - The `type` keyword declares a **type parameter** rather than a value. The grammar admits it in
    every property list; post-parse validation restricts it to the leading definitions of a
    ComponentSignature or a plain RecordDefinition, and rejects a default, a modifier, a suffix on
    `type`, the optional mark, a primitive or built-in name, and a duplicate.



RhsExpression (AST: ExpressionSyntax; see mappings below)
- RhsExpression → Element
- RhsExpression → Literal
- RhsExpression → SignedNumericLiteral
- RhsExpression → ContextualName
- RhsExpression → ContextualConstruction
- RhsExpression → ValuesBracedExpression
  - Note: an unbraced value is always a literal, never an expression. Every form admitted here must
    preserve that, so it can be recognized without consulting lexical scope.

ContextualName (AST: ContextualNameSyntax)
- ContextualName → IDENTIFIER
  - fields: name: string
  - A single identifier only, never a QualifiedName: admitting `fit=Fit.cover` would also admit
    `fit=obj.field`, and the unbraced-is-a-literal invariant would be gone.

ContextualConstruction (AST: ContextualConstructionSyntax)
- ContextualConstruction → LPAREN RhsExpression (COMMA RhsExpression)+ RPAREN
- ContextualConstruction → IDENTIFIER LPAREN (RhsExpression (COMMA RhsExpression)*)? RPAREN
  - fields: name?: string, values: ExpressionSyntax[]
  - The LPAREN after a name follows it with no whitespace.
  - Without a name it is the positional record that the binding site expects. A name is a case of the
    union that the site expects, never a function in scope, so the unbraced-is-a-literal invariant
    holds, for each value too.
  - The parser also accepts one value without a name, `width=(5)`, which validation reports.

SignedNumericLiteral (AST: LiteralExpressionSyntax)
- SignedNumericLiteral → MINUS ( INT_LITERAL | REAL_LITERAL | HEX_LITERAL | SUFFIXED_LITERAL )
  - Accepted only where a literal is grammatically required: unbraced values and patterns.
    Tokenization is unchanged and MINUS remains a prefix operator in expressions, so `a-1` is still
    subtraction. Lowering folds `-` applied directly to a numeric literal into a negative literal in
    every position, so the braced and unbraced forms share one lowered representation.

ValuesBracedExpression (AST: ValuesBracedExpressionSyntax)
- ValuesBracedExpression → LBRACE [ValueExpressions] RBRACE
  - fields: items: ExpressionSyntax[]

Semantic note: the item list is optional, so `{}` parses with zero items. That is the spelling of
the empty value. `ElementsBracedExpression` and `EmbedBracedExpression` both require at least one
item, so an element-position `if`/`for` body and `@{}` remain parse errors. The zero-item brace is
also a `ValueListItemExpression` (below), so it can be an item or an operand: `{ "a" {} }`,
`{ x == {} }`, `if c { {} } else { 1 }`.

ValueExpressions
- ValueExpressions → ValueExpression
- ValueExpressions → ValueListExpression

ValueListExpression
- ValueListExpression → ValueListItemExpression ValueListItemExpression+
  - fields (on ValuesBracedExpressionSyntax): items: ExpressionSyntax[]

ValueListItemExpression (AST: ExpressionSyntax)
- ValueListItemExpression → Element
- ValueListItemExpression → ValueIfExpression
- ValueListItemExpression → ValueForExpression
- ValueListItemExpression → ParenFunctionCall
- ValueListItemExpression → MemberAccess
- ValueListItemExpression → Literal
- ValueListItemExpression → IDENTIFIER
- ValueListItemExpression → Unit
- ValueListItemExpression → ParenthesizedExpression
- ValueListItemExpression → PositionalValues
- ValueListItemExpression → LBRACE RBRACE   (* the empty value; a ValuesBracedExpressionSyntax with no items *)

ValueExpression (AST: ExpressionSyntax; Pratt-parsed for operators)
- ValueExpression → ValueListItemExpression
- ValueExpression → PrefixUnaryExpression
- ValueExpression → BinaryExpression

ValueExpr (parsed by Pratt; not a standalone AST node)
- Primaries (nud): Literal | IDENTIFIER | Unit | ParenthesizedExpression | PositionalValues
- Postfix/infix handled via the operator table (member access, `?.` and postfix `?` at 140, `??` at 125)

ValueOrValuesBracedExpression
- ValueOrValuesBracedExpression → ValueExpression
- ValueOrValuesBracedExpression → ValuesBracedExpression

ParenFunctionCall (AST: ParenFunctionCallExpressionSyntax)
- ParenFunctionCall → ValueExpression LPAREN ParenFunctionCallArgumentListOpt RPAREN   (* parsed via Pratt entry at precedence 140; left-recursive form shown for clarity *)
  - fields: callee: ExpressionSyntax, args: ExpressionSyntax[]

ParenFunctionCallArgumentListOpt
- ParenFunctionCallArgumentListOpt → ParenFunctionCallArgumentList
- ParenFunctionCallArgumentListOpt → ε

ParenFunctionCallArgumentList
- ParenFunctionCallArgumentList → ValueOrValuesBracedExpression (COMMA ValueOrValuesBracedExpression)*

Semantic note: an argument may be a braced value, so a function is passed a list the same way a
property is bound one — `f({})`, `f({a})`, `f({a b})`. The arity rule is the ordinary one, so a
one-item brace is a scalar that the parameter's list type coerces. This does not make a
non-empty `ValuesBracedExpression` a `ValueListItemExpression`: `f({{a} b})` is still a parse error,
because a list is not an item of a list. Only the empty brace `{}` is an item.

Semantic note: a call whose callee names a record or union case declared with PositionalFields constructs it,
`Point(10, 20)` and `Transform.rotate(45)`. A case's bare name does so where its union is expected and no
visible function has the name.

Unit (AST: UnitLiteralSyntax)
- Unit → LPAREN RPAREN
  - fields: (none)

ParenthesizedExpression (AST: ParenthesizedExpressionSyntax)
- ParenthesizedExpression → LPAREN ValueExpression RPAREN
  - fields: expr: ExpressionSyntax

PositionalValues (AST: PositionalValuesSyntax)
- PositionalValues → LPAREN ValueOrValuesBracedExpression (COMMA ValueOrValuesBracedExpression)+ RPAREN
  - fields: values: ExpressionSyntax[]
  - Constructs the positional record that the place expects; an error where nothing says which.

OptionalMemberAccess (AST: OptionalMemberAccessExpressionSyntax)
- OptionalMemberAccess → ValueExpression QMARK_DOT IDENTIFIER  (parsed via Pratt entry at precedence 140; left-associative)
  - fields: target: ExpressionSyntax, name: string

ExistsExpression (AST: ExistsExpressionSyntax)
- ExistsExpression → ValueExpression QMARK  (parsed via Pratt entry at precedence 140)
  - fields: operand: ExpressionSyntax

Literal (AST: LiteralExpressionSyntax)
- Literal → STRING_LITERAL | INT_LITERAL | REAL_LITERAL | HEX_LITERAL | SUFFIXED_LITERAL | BOOL_LITERAL
  - fields: kind: "string"|"int"|"real"|"hex"|"bool", value: token payload
  - There is no null literal. `{}` — an empty ValuesBracedExpression — is the absent value.

ValueIfExpression (AST: ExpressionSyntax is a sum type)
- ValueIfExpression → ValueIfSimpleExpression        (ValueIfSimpleExpressionSyntax)
- ValueIfExpression → ValueIfMatchExpression         (ValueIfMatchExpressionSyntax)
- ValueIfExpression → ValueIfConditionListExpression (ValueIfConditionListExpressionSyntax)

ValueIfSimpleExpression (AST: ValueIfSimpleExpressionSyntax)
- ValueIfSimpleExpression → IF ValueExpression ValuesBracedExpression ValueIfElseClauseOpt
  - fields: condition: ExpressionSyntax, thenExpr: ValuesBracedExpressionSyntax, elseExpr?: ValuesBracedExpressionSyntax

ValueIfElseClauseOpt
- ValueIfElseClauseOpt → ELSE ValuesBracedExpression
- ValueIfElseClauseOpt → ε
  - fields (on ValueIfSimpleExpressionSyntax): elseExpr?: ValuesBracedExpressionSyntax

ValueIfMatchExpression (AST: ValueIfMatchExpressionSyntax)
- ValueIfMatchExpression → IF ValueExpression IS LBRACE ValueIfMatchArm+ ValueIfMatchElseOpt RBRACE
  - fields: scrutinee: ExpressionSyntax, arms: ValueIfMatchArmSyntax[], elseExpr?: ExpressionSyntax

ValueIfMatchArm (AST: ValueIfMatchArmSyntax)
- ValueIfMatchArm → Pattern (COMMA Pattern)* FAT_ARROW ValueOrValuesBracedExpression
  - fields: patterns: PatternSyntax[], expr: ExpressionSyntax | ValuesBracedExpressionSyntax

ValueIfMatchElseOpt
- ValueIfMatchElseOpt → ELSE FAT_ARROW ValueOrValuesBracedExpression
- ValueIfMatchElseOpt → ε
  - fields (on ValueIfMatchExpressionSyntax): elseExpr?: ExpressionSyntax | ValuesBracedExpressionSyntax

ValueIfConditionListExpression (AST: ValueIfConditionListExpressionSyntax)
- ValueIfConditionListExpression → IF LBRACE ValueIfConditionArm+ ValueIfConditionElseOpt RBRACE
  - fields: arms: ValueIfConditionArmSyntax[], elseExpr?: ExpressionSyntax

ValueIfConditionArm (AST: ValueIfConditionArmSyntax)
- ValueIfConditionArm → ValueExpression FAT_ARROW ValueOrValuesBracedExpression
  - fields: condition: ExpressionSyntax, expr: ExpressionSyntax | ValuesBracedExpressionSyntax

ValueIfConditionElseOpt
- ValueIfConditionElseOpt → ELSE FAT_ARROW ValueOrValuesBracedExpression
- ValueIfConditionElseOpt → ε
  - fields (on ValueIfConditionListExpressionSyntax): elseExpr?: ExpressionSyntax | ValuesBracedExpressionSyntax

ValueForExpression (AST: ValueForExpressionSyntax)
- ValueForExpression → FOR IDENTIFIER ForIndexOpt IN ValueExpression ForKeyOpt ValuesBracedExpression
  - fields: itemVar: string, indexVar?: string, iterable: ExpressionSyntax, key?: ExpressionSyntax, body: ValuesBracedExpressionSyntax

ForIndexOpt
- ForIndexOpt → COMMA IDENTIFIER | ε

ForKeyOpt
- ForKeyOpt → KEY ValueExpression | KEY ValuesBracedExpression | ε
  - note: the first LBRACE after KEY opens the key, a composite one, and the next opens the body.
  - fields (on ValueForExpressionSyntax/MarkupForExpressionSyntax): itemVar: string, indexVar?: string

ElementsExpression (AST: MarkupListSyntax)
- ElementsExpression → ElementsExpressionItem+
  - fields: items: MarkupItemSyntax[]

- ElementsExpressionItem → Element                     (MarkupElementSyntax)
- ElementsExpressionItem → ElementsIfExpression        (MarkupIfSimpleExpressionSyntax | MarkupIfMatchExpressionSyntax | MarkupIfConditionListExpressionSyntax)
- ElementsExpressionItem → ElementsForExpression       (MarkupForExpressionSyntax)
- ElementsExpressionItem → ValuesBracedExpression      (ValuesBracedExpressionSyntax)

ElementsBracedExpression (AST: ElementsBracedExpressionSyntax)
- ElementsBracedExpression → LBRACE ElementsExpression RBRACE
  - fields: items: MarkupItemSyntax[]

ElementOrElementsBracedExpression
- ElementOrElementsBracedExpression → Element
- ElementOrElementsBracedExpression → ElementsBracedExpression

ElementsIfExpression (AST: MarkupItemSyntax is a sum type)
- ElementsIfExpression → ElementsIfSimpleExpression        (MarkupIfSimpleExpressionSyntax)
- ElementsIfExpression → ElementsIfMatchExpression         (MarkupIfMatchExpressionSyntax)
- ElementsIfExpression → ElementsIfConditionListExpression (MarkupIfConditionListExpressionSyntax)

ElementsIfSimpleExpression (AST: MarkupIfSimpleExpressionSyntax)
- ElementsIfSimpleExpression → IF ValueExpression ElementsBracedExpression ElementsIfElseClauseOpt
  - fields: condition: ExpressionSyntax, thenElements: ElementsBracedExpressionSyntax, elseElements?: ElementsBracedExpressionSyntax

ElementsIfElseClauseOpt
- ElementsIfElseClauseOpt → ELSE ElementsBracedExpression
- ElementsIfElseClauseOpt → ε
  - fields (on MarkupIfSimpleExpressionSyntax): elseElements?: ElementsBracedExpressionSyntax

ElementsIfMatchExpression (AST: MarkupIfMatchExpressionSyntax)
- ElementsIfMatchExpression → IF ValueExpression IS LBRACE ElementsIfMatchArm+ ElementsIfMatchElseOpt RBRACE
  - fields: scrutinee: ExpressionSyntax, arms: MarkupIfMatchArmSyntax[], elseElements?: MarkupListSyntax

ElementsIfMatchArm (AST: MarkupIfMatchArmSyntax)
- ElementsIfMatchArm → Pattern (COMMA Pattern)* FAT_ARROW ElementOrElementsBracedExpression
  - fields: patterns: PatternSyntax[], elements: MarkupElementSyntax | ElementsBracedExpressionSyntax

ElementsIfMatchElseOpt
- ElementsIfMatchElseOpt → ELSE FAT_ARROW ElementOrElementsBracedExpression
- ElementsIfMatchElseOpt → ε
  - fields (on MarkupIfMatchExpressionSyntax): elseElements?: MarkupElementSyntax | ElementsBracedExpressionSyntax

ElementsIfConditionListExpression (AST: MarkupIfConditionListExpressionSyntax)
- ElementsIfConditionListExpression → IF LBRACE ElementsIfConditionArm+ ElementsIfConditionElseOpt RBRACE
  - fields: arms: MarkupIfConditionArmSyntax[], elseElements?: MarkupListSyntax

ElementsIfConditionArm (AST: MarkupIfConditionArmSyntax)
- ElementsIfConditionArm → ValueExpression FAT_ARROW ElementOrElementsBracedExpression
  - fields: condition: ExpressionSyntax, elements: MarkupElementSyntax | ElementsBracedExpressionSyntax

ElementsIfConditionElseOpt
- ElementsIfConditionElseOpt → ELSE FAT_ARROW ElementOrElementsBracedExpression
- ElementsIfConditionElseOpt → ε
  - fields (on MarkupIfConditionListExpressionSyntax): elseElements?: MarkupElementSyntax | ElementsBracedExpressionSyntax

ElementsForExpression (AST: MarkupForExpressionSyntax)
- ElementsForExpression → FOR IDENTIFIER ForIndexOpt IN ValueExpression ForKeyOpt ElementsBracedExpression
  - fields: itemVar: string, indexVar?: string, iterable: ExpressionSyntax, key?: ExpressionSyntax, body: ElementsBracedExpressionSyntax

Element (AST: MarkupElementSyntax is a sum type)
- Element → LT ElementName ElementSuffix

ElementSuffix (builds either Element or TextElement AST)
- ElementSuffix → PropertyList RegularElementTail
- ElementSuffix → COLON TextElementTail

RegularElementTail (AST: ElementSyntax)
- RegularElementTail → SLASH GT
  - fields: name (from ElementName), props: PropertyListSyntax, children: []
- RegularElementTail → GT ElementsExpression LT SLASH ElementName GT
  - fields: name (from ElementName), props: PropertyListSyntax, children: MarkupListSyntax

TextElementTail (AST: TextElementSyntax)
- TextElementTail → PropertyList GT TextContent LT SLASH ElementName GT
  - fields: name (from ElementName), textType?: string, mode: "text", props: PropertyListSyntax, content: TextContentSyntax.items
- TextElementTail → RAW PropertyList GT RawTextRun LT SLASH ElementName GT
  - fields: name (from ElementName), textType?: string, mode: "text-raw", props: PropertyListSyntax, content: RawTextRunSyntax.text
- TextElementTail → TextType PropertyList GT EmbedTextContent LT SLASH ElementName GT
  - fields: name (from ElementName), textType: string, mode: "embed", props: PropertyListSyntax, content: EmbedTextContentSyntax.items
- TextElementTail → TextType RAW PropertyList GT RawTextRun LT SLASH ElementName GT
  - fields: name (from ElementName), textType: string, mode: "embed-raw", props: PropertyListSyntax, content: RawTextRunSyntax.text

ElementName
- ElementName → QualifiedMarkupName

TextType
- TextType → IDENTIFIER
  - fields (on TextElementSyntax): textType: string

PropertyList (AST: PropertyListSyntax)
- PropertyList → PropertyListItem*
  - fields: items: PropertyListItemSyntax[]

PropertyListItem (AST: PropertyListItemSyntax is a sum type)
- PropertyListItem → PropertyValue                (PropertyValueSyntax)
- PropertyListItem → PropertyListIfExpression     (PropertyIfSimpleSyntax | PropertyIfMatchSyntax | PropertyIfConditionListSyntax)
- PropertyListItem → PropertySpread               (PropertySpreadSyntax)

PropertySpread (AST: PropertySpreadSyntax)
- PropertySpread → ELLIPSIS SpreadPath
- PropertySpread → ELLIPSIS ValuesBracedExpression
  - fields: operand: ExpressionSyntax
  - Any other operand is an error that shows it in braces.

SpreadPath
- SpreadPath → IDENTIFIER (DOT IDENTIFIER)*

PropertyValue (AST: PropertyValueSyntax)
- PropertyValue → QualifiedMarkupName EQ RhsExpression
  - fields: name: QualifiedMarkupNameSyntax, value: ExpressionSyntax

PropertyListIfExpression (AST: PropertyListItemSyntax is a sum type)
- PropertyListIfExpression → PropertyListIfSimpleExpression        (PropertyIfSimpleSyntax)
- PropertyListIfExpression → PropertyListIfMatchExpression         (PropertyIfMatchSyntax)
- PropertyListIfExpression → PropertyListIfConditionListExpression (PropertyIfConditionListSyntax)

PropertyListIfSimpleExpression (AST: PropertyIfSimpleSyntax)
- PropertyListIfSimpleExpression → IF ValueExpression LBRACE PropertyList RBRACE PropertyListIfElseClauseOpt
  - fields: condition: ExpressionSyntax, thenProps: PropertyListSyntax, elseProps?: PropertyListSyntax

PropertyListIfElseClauseOpt
- PropertyListIfElseClauseOpt → ELSE LBRACE PropertyList RBRACE
- PropertyListIfElseClauseOpt → ε

PropertyListIfMatchExpression (AST: PropertyIfMatchSyntax)
- PropertyListIfMatchExpression → IF ValueExpression IS LBRACE PropertyListIfMatchArm+ PropertyListIfMatchElseOpt RBRACE
  - fields: scrutinee: ExpressionSyntax, arms: PropertyIfMatchArmSyntax[], elseProps?: PropertyListSyntax

PropertyListIfMatchArm (AST: PropertyIfMatchArmSyntax)
- PropertyListIfMatchArm → Pattern (COMMA Pattern)* FAT_ARROW PropertyList
  - fields: patterns: PatternSyntax[], props: PropertyListSyntax

PropertyListIfMatchElseOpt
- PropertyListIfMatchElseOpt → ELSE FAT_ARROW PropertyList
- PropertyListIfMatchElseOpt → ε

PropertyListIfConditionListExpression (AST: PropertyIfConditionListSyntax)
- PropertyListIfConditionListExpression → IF LBRACE PropertyListIfConditionArm+ PropertyListIfConditionElseOpt RBRACE
  - fields: arms: PropertyIfConditionArmSyntax[], elseProps?: PropertyListSyntax

PropertyListIfConditionArm (AST: PropertyIfConditionArmSyntax)
- PropertyListIfConditionArm → ValueExpression FAT_ARROW PropertyList
  - fields: condition: ExpressionSyntax, props: PropertyListSyntax

PropertyListIfConditionElseOpt
- PropertyListIfConditionElseOpt → ELSE FAT_ARROW PropertyList
- PropertyListIfConditionElseOpt → ε

TextContent (AST: TextContentSyntax)
- TextContent → TextItem+
  - fields: items: TextItemSyntax[]

TextItem (AST: TextItemSyntax is a sum type)
- TextItem → TextRun                       (TextRunSyntax)
- TextItem → TextChildElement              (TextChildElementSyntax)
- TextItem → ValuesBracedExpression        (ValuesBracedExpressionSyntax)

TextChildElement (AST: TextChildElementSyntax)
- TextChildElement → LT ElementName PropertyList SLASH GT
  - fields: name: QualifiedMarkupNameSyntax, props: PropertyListSyntax, children: []
- TextChildElement → LT ElementName PropertyList GT TextContent LT SLASH ElementName GT
  - fields: name: QualifiedMarkupNameSyntax, props: PropertyListSyntax, children: TextContentSyntax

EmbedTextContent (AST: EmbedTextContentSyntax)
- EmbedTextContent → EmbedTextItem+
  - fields: items: EmbedTextItemSyntax[]

EmbedTextItem (AST: EmbedTextItemSyntax is a sum type)
- EmbedTextItem → EmbedTextRun                     (EmbedTextRunSyntax)
- EmbedTextItem → EmbedBracedExpression            (EmbedBracedExpressionSyntax)

EmbedBracedExpression (AST: EmbedBracedExpressionSyntax)
- EmbedBracedExpression → "@{" ValueExpressions RBRACE
  - fields: items: ExpressionSyntax[]

RawTextRun (AST: RawTextRunSyntax)
- RawTextRun → RAW_TEXT_CHUNK+
  - fields: text: string (concatenated as-is)

EmbedTextRun (AST: EmbedTextRunSyntax)
- EmbedTextRun → (EMBED_TEXT_CHUNK | ENTITY | ESCAPED_LBRACE | ESCAPED_RBRACE | ESCAPED_AT)+
  - fields: text: string

TextRun (AST: TextRunSyntax)
- TextRun → (TEXT_CHUNK | ENTITY | ESCAPED_LBRACE | ESCAPED_RBRACE)+
  - fields: text: string  (concatenated, entities preserved or decoded by later phase)

QualifiedName (AST: QualifiedNameSyntax)
- QualifiedName → IDENTIFIER (DOT IDENTIFIER)*
  - fields: parts: string[]

QualifiedMarkupName (AST: QualifiedMarkupNameSyntax)
- QualifiedMarkupName → IDENTIFIER (DOT MARKUP_IDENTIFIER)*
  - fields: parts: string[]

Pattern (AST: PatternSyntax)
- Pattern → Literal
- Pattern → QualifiedName
- Pattern → NumericPattern
- Pattern → LBRACE RBRACE
  - fields: kind: "literal"|"name"|"numeric"|"empty", value?: LiteralExpressionSyntax|QualifiedNameSyntax|NumericPatternSyntax
  - A numeric pattern needs a numeric scrutinee. Within an arm whose only pattern is numeric, a
    local identifier scrutinee is narrowed to the pattern's interval.
  - An unbraced arm body ends where the next arm's pattern begins, decided by the ARROW after it,
    so a body followed by an arm starting with LT, GT, LT_EQ, GT_EQ or MINUS is not continued by it.
  - `{}` matches the empty value. It is permitted only where the scrutinee admits zero; the arms
    after it, and an `else` arm, read a path scrutinee as present.

## AST Mapping Summary

This section lists the AST node types with fields for implementers.

- ModuleDefinitionSyntax: imports: ImportStatementSyntax[], members: ModuleMemberSyntax[], moduleElement?: MarkupElementSyntax (members and moduleElement can both be present)
- ModuleMemberSyntax: ActionDefinitionSyntax | TypeDefinitionSyntax | ValueDefinitionSyntax | FunctionDefinitionSyntax | ComponentDefinitionSyntax
- ImportStatementSyntax: kind: WildcardImportSyntax | SelectiveImportListSyntax, path?: LibraryPathSyntax
- WildcardImportSyntax: path: LibraryPathSyntax, alias?: string
- SelectiveImportListSyntax: entries: SelectiveImportSyntax[]
- SelectiveImportSyntax: name: string, alias?: QualifiedNameSyntax
- LibraryPathSyntax: value: string
- TypeDefinitionSyntax: TypeAliasDefinitionSyntax | RecordDefinitionSyntax | UnionDefinitionSyntax
- TypeAliasDefinitionSyntax: visibility?: "private"|"export", name: string, type: TypeSyntax, units?: UnitsClauseSyntax
- UnitsClauseSyntax: units: { name: string, factor?: LiteralExpressionSyntax }[]
- RecordDefinitionSyntax: visibility?: "private"|"export", isAbstract: boolean, name: string, base?: QualifiedNameSyntax, key?: KeyClauseSyntax, properties: RecordPropertyDefinitionSyntax[]
- KeyClauseSyntax: fields: string[]
- UnionDefinitionSyntax: visibility?: "private"|"export", name: string, base?: QualifiedNameSyntax, cases: UnionCaseSyntax[]
- UnionCaseSyntax: isImplicit: boolean, name: string, properties: PropertyDefinitionSyntax[], units?: UnitsClauseSyntax
- ActionDefinitionSyntax: visibility?: "private"|"export", isAbstract: boolean, name: string, base?: QualifiedNameSyntax, properties: RecordPropertyDefinitionSyntax[]
- RecordPropertyDefinitionSyntax: modifier?: "content", name: string, type: TypeSyntax, default?: ExpressionSyntax
- ValueDefinitionSyntax: visibility?: "private"|"export", name: string, type?: TypeSyntax, value: ExpressionSyntax
- TypeSyntax: kind: "primitive"|"user"|"function"|"applied", name?: string (qualified), params?: FunctionTypeParamSyntax[], result?: TypeSyntax, args?: TypeArgumentSyntax[], occurrence: "one"|"optional"|"oneOrMore"|"zeroOrMore"
- PrimitiveTypeSyntax: name: string
- UserTypeSyntax: name: QualifiedNameSyntax
- FunctionTypeSyntax: params: FunctionTypeParamSyntax[], anyParams: boolean, result: TypeSyntax
- FunctionTypeParamSyntax: name: string, type: TypeSyntax, isContent: boolean
- FunctionDefinitionSyntax: ElementFunctionDefinitionSyntax | ParenFunctionDefinitionSyntax
- ElementFunctionDefinitionSyntax: visibility?: "private"|"export", elementName: QualifiedMarkupNameSyntax, parameters: PropertyDefinitionSyntax[], returnType?: TypeSyntax, isExternal: boolean, body?: ExpressionSyntax
- ParenFunctionDefinitionSyntax: visibility?: "private"|"export", name: string, parameters: PropertyDefinitionSyntax[], returnType?: TypeSyntax, isExternal: boolean, body?: ExpressionSyntax
- ComponentDefinitionSyntax: visibility?: "private"|"export", isAbstract: boolean, isExternal: boolean, signature: ComponentSignatureSyntax, body?: ComponentBodySyntax
- PropertyDefinitionSyntax: modifier?: "content", name: string, type: TypeSyntax | "type", default?: ExpressionSyntax
- AppliedTypeSyntax: name: QualifiedNameSyntax, args: TypeArgumentSyntax[]
- TypeArgumentSyntax: name: string, type: TypeSyntax
- ExpressionSyntax: union of MarkupElementSyntax | ValuesBracedExpressionSyntax | LiteralExpressionSyntax | IdentifierNameSyntax | ValueIfSimpleExpressionSyntax | ValueIfMatchExpressionSyntax | ValueIfConditionListExpressionSyntax | ValueForExpressionSyntax | ParenFunctionCallExpressionSyntax | MemberAccessExpressionSyntax | OptionalMemberAccessExpressionSyntax | ExistsExpressionSyntax | BinaryExpressionSyntax | PrefixUnaryExpressionSyntax | ParenthesizedExpressionSyntax | UnitLiteralSyntax
 - ParenFunctionCallExpressionSyntax: callee: ExpressionSyntax, args: ExpressionSyntax[]
 - MemberAccessExpressionSyntax: target: ExpressionSyntax, name: string (includes both property access and union case access; distinguished during semantic analysis)
 - OptionalMemberAccessExpressionSyntax: target: ExpressionSyntax, name: string
 - ExistsExpressionSyntax: operand: ExpressionSyntax
 - BinaryExpressionSyntax: op: token, left: ExpressionSyntax, right: ExpressionSyntax
 - PrefixUnaryExpressionSyntax: op: token, expr: ExpressionSyntax
 - ParenthesizedExpressionSyntax: expr: ExpressionSyntax (may be elided)
 - UnitLiteralSyntax
 - LiteralExpressionSyntax: kind, value
 - IdentifierNameSyntax: name: string
- ValueIfSimpleExpressionSyntax: condition: ExpressionSyntax, thenExpr: ExpressionSyntax, elseExpr?: ExpressionSyntax
- ValueIfMatchExpressionSyntax: scrutinee: ExpressionSyntax, arms: ValueIfMatchArmSyntax[], elseExpr?: ExpressionSyntax
- ValueIfMatchArmSyntax: patterns: PatternSyntax[], expr: ExpressionSyntax
- ValueIfConditionListExpressionSyntax: arms: ValueIfConditionArmSyntax[], elseExpr?: ExpressionSyntax
- ValueIfConditionArmSyntax: condition: ExpressionSyntax, expr: ExpressionSyntax
- ValueForExpressionSyntax: itemVar: string, indexVar?: string, iterable: ExpressionSyntax, key?: ExpressionSyntax, body: ExpressionSyntax
- MarkupListSyntax: items: MarkupItemSyntax[]
- MarkupItemSyntax: MarkupElementSyntax | MarkupIfSimpleExpressionSyntax | MarkupIfMatchExpressionSyntax | MarkupIfConditionListExpressionSyntax | MarkupForExpressionSyntax | ValuesBracedExpressionSyntax
- ElementsBracedExpressionSyntax: items: MarkupItemSyntax[]
- MarkupIfSimpleExpressionSyntax: condition: ExpressionSyntax, thenElements: MarkupListSyntax, elseElements?: MarkupListSyntax
- MarkupIfMatchExpressionSyntax: scrutinee: ExpressionSyntax, arms: MarkupIfMatchArmSyntax[], elseElements?: MarkupListSyntax
- MarkupIfMatchArmSyntax: patterns: PatternSyntax[], elements: MarkupListSyntax
- MarkupIfConditionListExpressionSyntax: arms: MarkupIfConditionArmSyntax[], elseElements?: MarkupListSyntax
- MarkupIfConditionArmSyntax: condition: ExpressionSyntax, elements: MarkupListSyntax
- MarkupForExpressionSyntax: itemVar: string, indexVar?: string, iterable: ExpressionSyntax, key?: ExpressionSyntax, body: MarkupListSyntax
- MarkupElementSyntax: name: QualifiedMarkupNameSyntax, props: PropertyListSyntax, children: MarkupListSyntax
- TextElementSyntax: name: QualifiedMarkupNameSyntax, textType?: string, mode: "text"|"text-raw"|"embed"|"embed-raw", props: PropertyListSyntax, content: TextContentSyntax|EmbedTextContentSyntax|RawTextRunSyntax
- PropertyListSyntax: items: PropertyListItemSyntax[]
- PropertyListItemSyntax: PropertyValueSyntax | PropertySpreadSyntax | PropertyIfSimpleSyntax | PropertyIfMatchSyntax | PropertyIfConditionListSyntax
- PropertyValueSyntax: name: QualifiedMarkupNameSyntax, value: ExpressionSyntax
- PropertySpreadSyntax: operand: ExpressionSyntax
- PropertyIfSimpleSyntax: condition: ExpressionSyntax, thenProps: PropertyListSyntax, elseProps?: PropertyListSyntax
- PropertyIfMatchSyntax: scrutinee: ExpressionSyntax, arms: PropertyIfMatchArmSyntax[], elseProps?: PropertyListSyntax
- PropertyIfMatchArmSyntax: patterns: PatternSyntax[], props: PropertyListSyntax
- PropertyIfConditionListSyntax: arms: PropertyIfConditionArmSyntax[], elseProps?: PropertyListSyntax
- PropertyIfConditionArmSyntax: condition: ExpressionSyntax, props: PropertyListSyntax
- TextContentSyntax: items: TextItemSyntax[]
- TextItemSyntax: kind: "text"|"element"|"values-braced", value: TextRunSyntax|TextChildElementSyntax|ValuesBracedExpressionSyntax
- TextChildElementSyntax: name: QualifiedMarkupNameSyntax, props: PropertyListSyntax, children: TextContentSyntax
- EmbedTextContentSyntax: items: EmbedTextItemSyntax[]
- EmbedTextItemSyntax: kind: "text"|"values-braced", value: EmbedTextRunSyntax|EmbedBracedExpressionSyntax
- EmbedBracedExpressionSyntax: items: ExpressionSyntax[]
- EmbedTextRunSyntax: text: string
- RawTextRunSyntax: text: string
- TextRunSyntax: text: string
- ValuesBracedExpressionSyntax: items: ExpressionSyntax[]
- ValueListItemExpressionSyntax: expr: ExpressionSyntax
- QualifiedNameSyntax: parts: string[]
- QualifiedMarkupNameSyntax: parts: string[]
- PatternSyntax: kind: "literal"|"name"|"empty", value?: LiteralExpressionSyntax|QualifiedNameSyntax

## Disambiguation and Lookahead Notes

- ValueExpression branch selection:
  - If next token is LT → Element
  - If next token is IF → ValueIfExpression
  - If next token is FOR → ValueForExpression
  - Otherwise → ValueExpr (Pratt)
- ValuesBracedExpression branch selection:
  - If the braced content parses as a single `ValueExpression` before RBRACE → singleton value form
  - Otherwise parse a space-delimited list of `ValueListItemExpression` entries
  - Non-list-safe expressions such as binary or prefix-unary forms must be parenthesized when they
    appear as list items
- ElementsExpression item selection:
  - If next token is LT → Element
  - If next token is LBRACE → ValuesBracedExpression
  - If next token ∈ {IF, FOR} → the corresponding Elements* form
- IfMatch scrutinee (value/elements/property variants):
  - After IF, parse a required ValueExpression before IS as the scrutinee
  - Condition-list form begins directly with LBRACE and never has a scrutinee
- Element is left-factored: after LT ElementName, COLON selects the text branch; otherwise parse PropertyList and choose SLASH GT (self-closing) or GT … LT SLASH ElementName GT using lookahead at SLASH vs GT.
- The range operators need no lexer lookahead:
  - REAL_LITERAL requires a digit after the dot, so `1..5` lexes as INT_LITERAL DOT_DOT INT_LITERAL
    rather than REAL_LITERAL followed by `.5`. `1.5..2.5` lexes as two REAL_LITERALs around DOT_DOT.
  - DOT_DOT_EQ and DOT_DOT win over DOT and over EQ by longest match, so `..=` is one token and
    `page.first..page.last` is a member access, DOT_DOT, a member access.
- MemberAccess handles property/field access and fieldless union case shorthand:
  - All `target.name` expressions parse uniformly as MemberAccessExpressionSyntax
  - Semantic analysis resolves the target expression to determine interpretation:
    - If target resolves to a union type and name is a fieldless case → union case value shorthand
    - If target resolves to a value → property/field access (verify name is valid property/field on target's type)
  - Examples: `Status.pending_review` (if Status is a union), `LoadState.idle` (if LoadState is a union), `obj.field` (if obj is value), `foo.bar` (ambiguous at parse time, resolved during type checking)
- An identifier inside braces resolves against lexical scope first. Where no value of that name is visible and
  the expected type is a union, it is the union's payloadless case of that name, as a ContextualName is. This
  reaches the places where a unit suffix finds its type: sequence items, branches, loop bodies, `??`, blocks,
  arguments, results, and the other operand of `==` and `!=`. A name that no place takes is an undefined
  identifier. Types, components and actions are not values, so they do not hide a case.
- ContextualName resolves against the declared type of its binding site, never against lexical scope:
  - Legal at element and component property values, property and field defaults, annotated value
    definitions, and match patterns — every unbraced position where the expected type is declared
  - Resolution normalizes the expected type by stripping its occurrence, then
    resolves only against a closed nominal set: the cases of the union that types the binding site
  - A bare name resolves only nominally and a quoted string only as string data; there is no
    fallback between the two in NX source, so `fill=none` is a case and `fill="none"` is string data
  - In pattern position a bare name takes precedence over a lexically visible binding of the same
    name, and displacing a visible binding is reported so the change in meaning is never silent.
    Patterns match on the discriminator, so a payload case name is a valid pattern even though it is
    not a valid way to construct one
  - Unresolved names are diagnostics naming the expected type and its members, never silently
    treated as strings
  - After type checking the node is rewritten to the qualified member access it resolved to, so no
    consumer downstream can observe the bare spelling
  - Examples: `<Img fit=cover />`, `a: Alignment = start`, `if f is { cover => ... }`
- A dotted ElementName is first read as the expression of the same words:
  - If that is a function-typed value, the element calls it, and it is an error if the function may be empty
  - Otherwise, if the name is that of a declaration, the element is that declaration
  - Otherwise, if a leading part names a value, it is an error that says what the path leads to
  - Otherwise it is an element with no declaration
  - Example: `<theme.button label="Save" />`, `<env.buttonTemplate label="Save" />`
- Element names may also resolve to payload union case constructors during semantic analysis:
  - Example: `<LoadState.failed message={"Offline"} />`
- Match-style `if value is { ... }` patterns may name union cases with QualifiedName. When the scrutinee is a local identifier, semantic analysis narrows that identifier to the matched case for the arm body and requires union matches without `else` to cover all cases.

## Validation Rules (post-parse)

- Element closing tag name must match opening ElementName.
- TextElement closing tag name must match opening ElementName.
- PropertyDefinition names within a single FunctionDefinition should be unique.
- SelectiveImport aliases must contain exactly one DOT and the final identifier must match the imported name.
- Omitted visibility on top-level declarations defaults to internal; `private` is file-scoped,
  omitted visibility is library-scoped or program-scoped, and `export` is visible to consumers.
- Type suffixes: at most one of QMARK, PLUS or STAR per type reference chain; a second one is
  rejected, across a parenthesis included, and LBRACK RBRACK is rejected naming `*` and `+`.
- The shape `c ? a : b` is rejected with the `if c { a } else { b }` form.
- A function type's parameters carry no default value, at most one is marked `content`, and none
  is a `type` parameter.
- Union declarations require at least one leading-pipe case, case names must be unique within the union, and a union `extends` target must resolve to an abstract record.
- `type Result = Success | Failure` is intentionally not accepted as a discriminated union declaration.
- Switch expressions (property variants): at least one case; patterns per case must be non-empty.
- ValueIfMatchExpression / ElementsIfMatchExpression / PropertyListIfMatchExpression: at least one pattern arm; each arm requires ≥1 pattern.
- ValueIfConditionListExpression / ElementsIfConditionListExpression / PropertyListIfConditionListExpression: at least one condition arm.

## Notes and Gaps

- Pattern is limited to constant-like forms (Literal, QualifiedName, or the empty value `{}`). Extend
  as needed.
- Entities in TextRun are preserved as ENTITY tokens; decoding can be a later phase.
- ParenthesizedExpression may be elided in AST after parsing.
