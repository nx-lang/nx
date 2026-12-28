/**
 * NX Language Grammar for tree-sitter
 *
 * This grammar implements the NX language specification from nx-grammar-spec.md.
 * NX is a markup-centric language combining XML-like elements with expressions and logic.
 */

module.exports = grammar({
  name: 'nx',

  extras: $ => [
    /\s/,
    $.doc_comment,
    $.line_comment,
    $.block_comment,
    $.html_block_comment,
  ],

  externals: $ => [
    $.text_chunk,
    $.embed_text_chunk,
    $.entity,
    $.escaped_lbrace,
    $.escaped_rbrace,
    $.escaped_at,
    $._provide_text,
  ],

  conflicts: $ => [
    [$.value_if_expression, $.elements_if_expression],
    [$.property_list_if_expression],
    [$.value_expression, $.elements_expression],
    [$.value_expression, $.value_list_item_expression],
    [$.value_expression, $._value_list_expression],
    [$.elements_expression],
    [$.mixed_content],
    [$.property_list],
    [$.property_list_if_condition_arm],
    [$.property_list_if_match_arm],
    [$.property_list_if_simple_expression],
    [$.property_list_if_match_expression],
    [$.property_list_if_condition_list_expression],
    [$.value_if_condition_arm],
    [$.value_if_match_arm],
    [$.value_if_simple_expression],
    [$.value_if_match_expression],
    [$.value_if_condition_list_expression],
    [$.value_if_condition_arm, $.property_list_if_condition_arm],
    [$.value_if_match_arm, $.property_list_if_match_arm],
    [$.value_if_simple_expression, $.property_list_if_simple_expression],
    [$.elements_if_condition_arm],
    [$.elements_if_match_arm],
    [$.elements_if_simple_expression],
    [$.elements_if_match_expression],
    [$.elements_if_condition_list_expression],
    [$.text_run],
    [$.text_child_element],
    [$.text_content],
    [$.embed_text_run],
    [$.identifier_expression, $.qualified_markup_name],
    // `type A = B units { … }` is an alias unless a `|` follows, which makes `B` a union case.
    [$._case_name, $.qualified_name],
    // `| implicit units { … }` is a case named `implicit` with a clause, or one named `units`.
    [$._case_name, $.implicit_modifier],
    [$._case_name, $.implicit_modifier, $.qualified_name],
    // `type A = (B` is an alias in parentheses, or the start of a field's name or modifier.
    [$._property_name, $.qualified_name],
    [$._property_modifier, $.qualified_name],
    [$.identifier_expression, $.qualified_name],
    [$.value_definition, $.function_definition],
    [$.property_definition],
    [$._component_property_definition],
    [$.type],
    [$.binary_expression, $.value_if_match_arm],
  ],

  precedences: $ => [
    ['match_arm_body'],
  ],

  word: $ => $.identifier,

  rules: {
    // ===== Module Definition =====
    module_definition: $ => seq(
      repeat($.import_statement),
      repeat(choice(
        $.record_definition,
        $.action_definition,
        $.union_definition,
        $.type_definition,
        $.value_definition,
        $.function_definition,
        $.component_definition,
        $.visualizer_definition,
        $.environment_definition,
        $.provide_definition,
      )),
      optional($.element),
    ),

    // ===== Imports =====
    import_statement: $ => choice(
      seq(
        'import',
        field('kind', $.wildcard_import),
      ),
      seq(
        'import',
        field('kind', $.selective_import_list),
        'from',
        field('path', $.library_path),
      ),
    ),

    wildcard_import: $ => seq(
      field('path', $.library_path),
      optional(seq(
        'as',
        field('alias', $.identifier),
      )),
    ),

    selective_import_list: $ => seq(
      '{',
      optional(seq(
        $.selective_import,
        repeat(seq(',', $.selective_import)),
        optional(','),
      )),
      '}',
    ),

    selective_import: $ => seq(
      field('name', $.identifier),
      optional(seq(
        'as',
        field('alias', $.qualified_name),
      )),
    ),

    // Semantic wrapper around string_literal so import paths have
    // a stable node kind for downstream lowering and queries.
    library_path: $ => seq(
      field('value', $.string_literal),
    ),

    visibility_modifier: $ => choice(
      'private',
      'export',
    ),

    // ===== Type Definitions =====
    record_definition: $ => seq(
      optional(field('visibility', $.visibility_modifier)),
      optional(field('abstract', 'abstract')),
      'type',
      field('name', $.identifier),
      optional(seq(
        'extends',
        field('base', $.qualified_name),
      )),
      '=',
      $._fields,
    ),

    // The fields of a record or a union case: in braces, or in parentheses for a type that is
    // constructed by position, `type Point = (x: float64, y: float64)`.
    _fields: $ => choice(
      $._braced_fields,
      $._positional_fields,
    ),

    _braced_fields: $ => seq(
      '{',
      repeat($._record_body_entry),
      '}',
    ),

    // What parentheses can't hold, no field at all or a key clause, parses as well, and so do an
    // `action` and an emitted action with parentheses, so that validation can say what is wrong.
    _positional_fields: $ => seq(
      field('positional', '('),
      optional(seq(
        $._record_body_entry,
        repeat(seq(',', $._record_body_entry)),
      )),
      ')',
    ),

    action_definition: $ => seq(
      optional(field('visibility', $.visibility_modifier)),
      optional(field('abstract', 'abstract')),
      'action',
      field('name', $.identifier),
      optional(seq(
        'extends',
        field('base', $.qualified_name),
      )),
      '=',
      $._fields,
    ),

    // A record body entry. The key clause parses as any entry, so that lowering can report one
    // that is not first (or that sits in an `action` or union case body) as `misplaced-key-clause`
    // rather than leaving a bare parse error.
    _record_body_entry: $ => choice(
      field('properties', $.property_definition),
      field('key', $.key_clause),
    ),

    // `key email` or `key { workspace email }`: the fields that form the type's default key. `key`
    // is a keyword only as the first token of a record body entry and after a loop's iterable;
    // `_property_name` aliases it so a field named `key` keeps working.
    key_clause: $ => seq(
      'key',
      choice(
        field('fields', $._property_name),
        seq(
          '{',
          repeat1(field('fields', $._property_name)),
          '}',
        ),
      ),
    ),

    type_definition: $ => seq(
      optional(field('visibility', $.visibility_modifier)),
      'type',
      field('name', $.identifier),
      '=',
      choice(
        seq(
          field('type', $.type),
          optional(field('units', $.units_clause)),
        ),
        field('unnamed_fields', $.unnamed_field_list),
      ),
    ),

    // `(int, int)`: fields without names. It means nothing, and parses so that validation can say
    // that each field needs a name.
    unnamed_field_list: $ => seq(
      '(',
      $.type,
      repeat1(seq(',', $.type)),
      ')',
    ),

    // `units { ms  s=1000 }`: the suffixes a numeric alias or a union case takes, each with the
    // factor that turns one of it into the stored number. `units` is a keyword only here, so it
    // stays usable as a name. `optional` before it lets a plain number stand without a unit. An empty
    // clause, `optional` on a union case, any name, and any numeric factor parse, so that validation
    // can say what is wrong with them.
    units_clause: $ => seq(
      optional(field('optional', $.optional_modifier)),
      'units',
      '{',
      repeat($.unit_definition),
      '}',
    ),

    optional_modifier: $ => 'optional',

    unit_definition: $ => seq(
      field('name', choice($.identifier, '%')),
      optional(seq(
        '=',
        field('factor', choice(
          $.int_literal,
          $.real_literal,
          $.hex_literal,
          $.suffixed_literal,
          $.signed_numeric_literal,
        )),
      )),
    ),

    union_definition: $ => seq(
      optional(field('visibility', $.visibility_modifier)),
      'type',
      field('name', $.identifier),
      optional(seq(
        'extends',
        field('base', $.qualified_name),
      )),
      '=',
      field('cases', $.union_case_list),
    ),

    // The leading `|` is optional for a list of two or more cases, and required for a single
    // case. A single bare case would be ambiguous with `type_definition`'s alias form
    // (`type A = B`); two or more cannot be, because an alias's right-hand side is one `$.type`
    // and cannot contain `|`.
    union_case_list: $ => choice(
      repeat1($.union_case),
      seq(
        alias($._bare_union_case, $.union_case),
        repeat1($.union_case),
      ),
      // `type Id = id(value: string)` needs a `|`, and parses so that validation can show it.
      alias($._bare_positional_case, $.union_case),
    ),

    union_case: $ => seq(
      '|',
      $._union_case_name_and_body,
    ),

    _bare_union_case: $ => $._union_case_name_and_body,

    _bare_positional_case: $ => $._positional_case,

    // `| implicit px { … }`: the case a plain value written at the union becomes. `implicit` is a
    // keyword only before a case's name, so a case may still be called `implicit`.
    implicit_modifier: $ => 'implicit',

    // After `implicit`, which may be a case's whole name, a `units` clause may follow, so there the
    // words that start one are named as names too.
    _case_name: $ => choice(
      field('name', choice($.identifier, alias('implicit', $.identifier))),
      seq(
        field('implicit', $.implicit_modifier),
        field('name', choice(
          $.identifier,
          alias('implicit', $.identifier),
          alias('optional', $.identifier),
          alias('units', $.identifier),
        )),
      ),
    ),

    _union_case_name_and_body: $ => choice(
      seq(
        $._case_name,
        optional($._braced_fields),
        optional(field('units', $.units_clause)),
      ),
      $._positional_case,
    ),

    _positional_case: $ => seq(
      $._case_name,
      $._positional_fields,
      optional(field('units', $.units_clause)),
    ),

    // ===== Value Definitions =====
    value_definition: $ => seq(
      optional(field('visibility', $.visibility_modifier)),
      'let',
      field('name', $.identifier),
      optional(seq(
        ':',
        field('type', $.type),
      )),
      '=',
      field('value', $.rhs_expression),
    ),

    // `visualizer Target = <ElementVisualizer ... />`: how a viewer presents one declaration.
    // `visualizer` is a keyword only here, as the first token of a module member, so a name
    // `visualizer` anywhere else stays an identifier. A visibility modifier parses so that lowering
    // can say a visualizer declaration takes none, rather than leaving a bare parse error.
    visualizer_definition: $ => seq(
      optional(field('visibility', $.visibility_modifier)),
      'visualizer',
      field('target', $.qualified_name),
      '=',
      field('value', $.rhs_expression),
    ),

    // `environment name: Type = default`: a value every component can read as `env.name` and any
    // element or `provide` block can override for what is inside it. `environment` is a keyword
    // only as the first token of a module member. The type and the default are optional here so
    // that lowering can report a missing one by name rather than leaving a bare parse error.
    environment_definition: $ => seq(
      optional(field('visibility', $.visibility_modifier)),
      'environment',
      field('name', $.identifier),
      optional(seq(
        ':',
        field('type', $.type),
      )),
      optional(seq(
        '=',
        field('value', $.rhs_expression),
      )),
    ),

    // An app-wide provide at the top level of the main module: `provide env.radius = …` sets one
    // value or field, and `provide env with brand.theme` applies an `env.Update` bundle. Lowering
    // checks that a target starts with `env` and the type checker that a bundle is an
    // `env.Update`. The removed form `provide brand.theme` still parses, as `legacy_bundle`, so
    // that validation can report it with the new spelling.
    provide_definition: $ => seq(
      'provide',
      choice(
        seq(
          field('target', $.qualified_name),
          '=',
          field('value', $.rhs_expression),
        ),
        $.provide_bundle,
        field('legacy_bundle', choice(
          $.qualified_name,
          $.element,
          $.values_braced_expression,
        )),
        // `provide m() with { … }`: a name followed by `with` parses as `provide_bundle`, a call
        // does not, so its steps are kept here for the suggestion.
        seq(
          field('legacy_bundle', alias($.bundle_call_expression, $.call_expression)),
          repeat(seq('with', field('legacy_step', $._bundle_operand))),
        ),
      ),
    ),

    // `provide env.locale="fr-FR" env.space=8 { body }` or `provide env with brand { body }`: the
    // body evaluated with the overrides in effect. Overrides are written as an element's `env.`
    // attributes are, so lowering treats an element's `env.` attributes and a block alike. A block
    // holds attribute overrides or one bundle, never both; the grammar admits a mix so that
    // validation can report it with a rewrite that keeps the written order.
    provide_expression: $ => seq(
      'provide',
      repeat1(field('override', choice($.property_value, $.provide_bundle))),
      field('body', $.values_braced_expression),
    ),

    // `env with bundle with step …`: a bundle applied in a `provide`. `env` is an identifier here,
    // checked by lowering, so that `env.name=value` overrides keep their ordinary parse. Each
    // operand is restricted so that what follows, a body or the next top-level item, can't be read
    // as part of it.
    provide_bundle: $ => seq(
      field('env', $.identifier),
      'with',
      field('bundle', $._bundle_operand),
      repeat(seq('with', field('step', $._bundle_operand))),
    ),

    _bundle_operand: $ => choice(
      $.with_field_list,
      $.qualified_name,
      $.element,
      $.values_braced_expression,
      alias($.bundle_call_expression, $.call_expression),
    ),

    // `theme(dark)` as a bundle: a call whose callee is a name, so that the operand stays closed.
    bundle_call_expression: $ => seq(
      field('callee', alias($.qualified_name, $.identifier_expression)),
      token.immediate('('),
      optional(seq(
        $._call_argument,
        repeat(seq(',', $._call_argument)),
      )),
      ')',
    ),

    // `{ name=value path.field=value }` after `with`: plain attribute-form entries. A brace whose
    // first entry is `name=` can only be a field list, and `{}` is the empty one.
    with_field_list: $ => prec(1, seq(
      '{',
      repeat(field('entry', $.property_value)),
      '}',
    )),

    // A base type followed by at most one occurrence suffix: `?` zero or one, `+` one or more,
    // `*` zero or more. `prec.right` makes a suffix after a function type's result bind to the
    // result, so `<function />: string?` is a function returning `string?`; a suffix on the
    // function type itself is written `(<function />: string)?`. Every suffix is admitted here,
    // and `[]` still parses, so that post-parse validation can report a second suffix and a `[]`
    // by name rather than as a bare parse error.
    type: $ => seq(
      $._type_core,
      optional(field('constraint', $.where_clause)),
    ),

    _type_core: $ => prec.right(seq(
      choice(
        $.primitive_type,
        $.user_defined_type,
        $.function_type,
        $.applied_type,
        $.parenthesized_type,
      ),
      repeat(choice(
        '?',           // zero or one
        '+',           // one or more
        '*',           // zero or more
        seq('[', ']'), // removed; validation names `*` and `+`
      )),
    )),

    // `where` and a value pattern with no operand: `float32 where in 0.0..=1.0`. `where` is a
    // keyword only here, after a type; a field named `where` that directly follows another field's
    // type is told apart by the `:` or `?:` after it. A leading operand (`where value >= 1`) or any
    // other expression parses as `value_expression`, so the checker can name it rather than leave
    // a bare parse error.
    where_clause: $ => seq(
      'where',
      field('pattern', choice(
        $.numeric_pattern,
        prec.dynamic(-1, $.value_expression),
      )),
    ),

    // A function type is an element function's signature with `function` in the name slot and
    // the result type after `/>`: `<function Item:Contact Index:int />: DrawnNode`. `function` is
    // a keyword only here: tree-sitter offers it to the lexer in this state alone, so the word
    // stays an identifier everywhere else. Parameters reuse `property_definition`; validation
    // rejects a default, a `type` parameter and a second `content` parameter.
    //
    // `...` in place of the parameters leaves them unspecified: `<function ... />: R` is the type
    // of a function of any parameters whose result satisfies `R`. It stands for the whole list.
    // The grammar admits it beside parameters so that validation can say so by name.
    function_type: $ => seq(
      '<',
      'function',
      repeat(choice(
        field('parameters', $.property_definition),
        field('ellipsis', '...'),
      )),
      '/',
      '>',
      ':',
      field('result', $.type),
    ),

    parenthesized_type: $ => seq(
      '(',
      field('type', $.type),
      ')',
    ),

    // An applied type names one instantiation of a generic record, spelled as the element that
    // constructs it with only its type arguments: `<Range T=int/>`. The tag may be qualified, so
    // the update companion is named `<Range.Update T=int/>`. `repeat`, not `repeat1`, so a missing
    // argument is a type-checker diagnostic naming the parameter rather than a parse error.
    applied_type: $ => seq(
      '<',
      field('name', $.qualified_name),
      repeat(field('arguments', $.type_argument)),
      '/',
      '>',
    ),

    // A type argument binds a parameter by name to any type. A construction site writes the same
    // binding through `property_value`, where only a bare name reads unambiguously as a type.
    type_argument: $ => seq(
      field('name', $.identifier),
      '=',
      field('type', $.type),
    ),

    primitive_type: $ => choice(
      'string',
      'int',
      'int32',
      'int64',
      'float32',
      'float64',
      'boolean',
      'object',
    ),

    user_defined_type: $ => $.qualified_name,

    // ===== Function Definitions =====
    function_definition: $ => seq(
      optional(field('visibility', $.visibility_modifier)),
      choice(
        seq(
          field('external', choice('external', $.invalid_external_let)),
          choice($._function_signature, field('name', $.identifier)),
          optional(seq(':', field('return_type', $.type))),
          optional(seq('=', field('body', $.rhs_expression))),
        ),
        seq(
          'let',
          $._function_signature,
          optional(seq(':', field('return_type', $.type))),
          '=',
          field('body', $.rhs_expression),
        ),
      ),
    ),

    // Recovery only: horizontal gaps keep a following line's `let` declaration separate.
    invalid_external_let: _ => token(seq('external', /[ \t]+/, 'let', /[ \t]+/)),

    _function_signature: $ => choice(
      seq(
        '<',
        field('name', $.element_name),
        repeat($.property_definition),
        '/',
        '>',
      ),
      seq(
        field('name', $.identifier),
        '(',
        optional(seq(
          $.property_definition,
          repeat(seq(',', $.property_definition)),
        )),
        ')',
      ),
    ),

    component_definition: $ => seq(
      optional(field('visibility', $.visibility_modifier)),
      optional(field('abstract', 'abstract')),
      optional(field('external', 'external')),
      'component',
      field('signature', $.component_signature),
      optional(seq(
        '=',
        field('body', $.component_body),
      )),
    ),

    component_signature: $ => seq(
      '<',
      field('name', $.element_name),
      optional(seq(
        'extends',
        field('base', $.qualified_name),
      )),
      repeat(field('properties', alias($._component_property_definition, $.property_definition))),
      optional(field('emits', $.emits_group)),
      '/',
      '>',
    ),

    // Components require at least one emitted action when the emits block is
    // present, but each action payload may be empty.
    emits_group: $ => seq(
      'emits',
      '{',
      repeat1(field('entries', choice(
        $.emit_definition,
        $.emit_reference,
      ))),
      '}',
    ),

    emit_definition: $ => seq(
      field('name', $.identifier),
      optional(seq(
        'extends',
        field('base', $.qualified_name),
      )),
      choice(
        seq(
          '{',
          repeat(field('properties', alias($._component_property_definition, $.property_definition))),
          '}',
        ),
        $._positional_fields,
      ),
    ),

    emit_reference: $ => field('name', $.qualified_name),

    component_body: $ => seq(
      '{',
      choice(
        seq(
          field('state', $.state_group),
          optional(field('body', $.value_expression)),
        ),
        field('body', $.value_expression),
      ),
      '}',
    ),

    state_group: $ => seq(
      'state',
      '{',
      repeat(field('properties', alias($._component_property_definition, $.property_definition))),
      '}',
    ),

    // Reuse PROPERTY_DEFINITION nodes for components while accepting the token
    // stream tree-sitter produces in component signatures and nested emits/state
    // blocks. Using the shared property_definition rule directly regresses plain
    // identifier props like `text:string` under `component`.
    // The `type` keyword in type position declares a component type parameter (`TItem:type`).
    // The grammar accepts it in every property list; validation restricts it to leading
    // definitions of a component signature so the rejection can name the definition.
    _component_property_definition: $ => choice(
      seq(
        field('name', alias($._component_field_name, $.markup_identifier)),
        optional(field('optional', '?')),
        ':',
        field('type', $._property_type),
        optional(seq(
          '=',
          field('default', $.rhs_expression),
        )),
      ),
      seq(
        field('modifier', alias($._component_field_name, $.markup_identifier)),
        field('name', alias($._component_field_name, $.markup_identifier)),
        optional(field('optional', '?')),
        ':',
        field('type', $._property_type),
        optional(seq(
          '=',
          field('default', $.rhs_expression),
        )),
      ),
    ),

    _property_type: $ => choice(
      $.type,
      'type',
    ),

    _component_field_name: $ => choice(
      $.identifier,
      $.markup_identifier,
      alias('where', $.identifier),
    ),

    // `where` is a keyword after a type, so a field named `where` that directly follows another
    // field's type lexes as the keyword; the `:` or `?:` after it makes it a name.
    _property_modifier: $ => choice(
      $.markup_identifier,
      alias($.identifier, $.markup_identifier),
    ),

    _property_name: $ => choice(
      $.markup_identifier,
      alias($.identifier, $.markup_identifier),
      alias('where', $.markup_identifier),
      alias('key', $.markup_identifier),
    ),

    // `name?:type` marks a property optional: it may be omitted at construction and reads as a
    // type that admits zero. The mark sits on the name, never in the type slot, so `?` and `*`
    // there are the type checker's to reject with the `name?:` fix-it.
    property_definition: $ => choice(
      seq(
        field('name', $._property_name),
        optional(field('optional', '?')),
        ':',
        field('type', $._property_type),
        optional(seq(
          '=',
          field('default', $.rhs_expression),
        )),
      ),
      seq(
        field('modifier', $._property_modifier),
        field('name', $._property_name),
        optional(field('optional', '?')),
        ':',
        field('type', $._property_type),
        optional(seq(
          '=',
          field('default', $.rhs_expression),
        )),
      ),
    ),

    // ===== Expressions =====
    // An unbraced value is always a literal, never an expression. `literal` comes first so
    // `true` and `false` keep lexing as bool literals rather than contextual names.
    // `contextual_name` is a single identifier and deliberately never a qualified_name: admitting
    // `fit=Fit.cover` would also admit `fit=obj.field`, and the invariant would be gone.
    rhs_expression: $ => choice(
      $.element,
      $.literal,
      $.signed_numeric_literal,
      $.contextual_name,
      $.contextual_construction,
      $.values_braced_expression,
    ),

    // `(10, 20)` or `rotate(45)` without braces: the record that the site expects, or a case of the
    // union that it expects. Each value is an unbraced value too, so the whole is recognized as a
    // literal without knowing what is in scope. One value without a name, `width=(5)`, parses so
    // that validation can say to write it plainly.
    contextual_construction: $ => choice(
      seq(
        '(',
        $.rhs_expression,
        repeat(seq(',', $.rhs_expression)),
        ')',
      ),
      seq(
        field('name', $.identifier),
        token.immediate('('),
        optional(seq(
          $.rhs_expression,
          repeat(seq(',', $.rhs_expression)),
        )),
        ')',
      ),
    ),

    // A `-` directly before a numeric literal, accepted only where a literal is grammatically
    // required. Tokenization is unchanged and `prefix_unary_expression` is untouched, so binary
    // subtraction keeps its meaning in every expression context.
    signed_numeric_literal: $ => seq(
      '-',
      choice($.int_literal, $.real_literal, $.hex_literal, $.suffixed_literal),
    ),

    // An occurrence suffix may follow the name with no space, so `T=int?` at a construction site
    // parses and the checker can say that a type argument is exactly one value. Only the glued form
    // is admitted: an unbraced value is never an operator expression, and `a=n + 1` or
    // `a=c ? 1 : 2` is the author reaching for one, not writing a suffix.
    contextual_name: $ => seq(
      $.identifier,
      repeat(field('suffix', choice(
        token.immediate('?'),
        token.immediate('+'),
        token.immediate('*'),
      ))),
    ),

    // Zero items is admitted so the empty value has a spelling: `{}`. It stays off
    // `elements_braced_expression` and `embed_braced_expression`, which still require at least one
    // item; `_empty_braced_expression` admits it as an item and an operand.
    values_braced_expression: $ => seq(
      '{',
      optional(choice(
        prec.dynamic(2, $.value_expression),
        prec.dynamic(1, $._value_list_expression),
      )),
      '}',
    ),

    // Lists require at least two items so `{value}` stays on the singleton
    // `value_expression` path instead of becoming an ambiguous one-item list.
    _value_list_expression: $ => prec.dynamic(1, seq(
      $.value_list_item_expression,
      repeat1($.value_list_item_expression),
    )),

    value_list_item_expression: $ => choice(
      $.element,
      $.provide_expression,
      $.value_if_expression,
      $.value_for_expression,
      $.call_expression,
      $.member_access_expression,
      $.optional_member_expression,
      $.exists_expression,
      $.literal,
      $.identifier_expression,
      $.unit_literal,
      $.parenthesized_expression,
      $.construction_expression,
      alias($._empty_braced_expression, $.values_braced_expression),
    ),

    // The empty value `{}` is an item and an operand too: `{ "a" {} }`, `{ x == {} }`,
    // `if c { {} } else { 1 }`. Only the zero-item brace is admitted here, so a non-empty list
    // is still not an item of a list. It shares the `values_braced_expression` node, so lowering
    // reads it as the same empty value. Where a full braced value is also admitted, the lower
    // precedence lets that reading win.
    _empty_braced_expression: $ => prec(-1, seq('{', '}')),

    value_expression: $ => choice(
      $.value_list_item_expression,
      $.prefix_unary_expression,
      $.binary_expression,
      $.with_expression,
    ),

    // `value with { field=… }` or `value with update`: the value with those changes on top. It binds
    // above `??` (125) and arithmetic and below prefix unary (130), member access and calls (140),
    // and chains left to right.
    with_expression: $ => prec.left(127, seq(
      field('left', $.value_expression),
      'with',
      field('right', choice(
        $.with_field_list,
        $.value_expression,
        $.values_braced_expression,
      )),
    )),

    identifier_expression: $ => $.identifier,

    unit_literal: $ => seq('(', ')'),

    parenthesized_expression: $ => seq(
      '(',
      $.value_expression,
      ')',
    ),

    // `(x + 1, 20)` inside braces: the record that the place expects, from its fields' values. One
    // value in parentheses is only grouped.
    construction_expression: $ => seq(
      '(',
      $._call_argument,
      repeat1(seq(',', $._call_argument)),
      ')',
    ),

    // There is no conditional operator: `c ? a : b` is written `if c { a } else { b }`, and a
    // `?` after an expression is the presence test. Validation reports the ternary shape with
    // that fix-it.
    binary_expression: $ => {
      const operators = [
        // `??` supplies a fallback for an empty value. It binds above arithmetic, so
        // `"a" + x ?? "b"` is `"a" + (x ?? "b")`, and associates to the right.
        [prec.right, 125, '??'],
        [prec.left, 120, '*'],
        [prec.left, 120, '/'],
        [prec.left, 120, '%'],
        [prec.left, 110, '+'],
        [prec.left, 110, '-'],
        // The range operators sit between the additive and relational levels, so an arithmetic
        // operand needs no parentheses and a comparison of two ranges reads left to right.
        [prec.left, 100, '..='],
        [prec.left, 100, '..'],
        [prec.left, 90, '<'],
        [prec.left, 90, '>'],
        [prec.left, 90, '<='],
        [prec.left, 90, '>='],
        [prec.left, 80, '=='],
        [prec.left, 80, '!='],
        [prec.left, 40, '&&'],
        [prec.left, 30, '||'],
      ];

      return choice(...operators.map(([assoc, precedence, operator]) =>
        assoc(precedence, seq(
          field('left', $.value_expression),
          field('operator', operator),
          field('right', $.value_expression),
        ))
      ));
    },

    prefix_unary_expression: $ => prec.right(130, seq(
      field('operator', choice('-', '!')),
      field('operand', $.value_expression),
    )),

    call_expression: $ => prec.left(140, seq(
      field('callee', $.value_expression),
      token.immediate('('),
      optional(seq(
        $._call_argument,
        repeat(seq(',', $._call_argument)),
      )),
      ')',
    )),

    // An argument may be a braced value, so a function is passed a list the same way a property
    // is bound one: `f({})`, `f({a})`, `f({a b})`. `value_list_item_expression` admits only the
    // empty brace, so a non-empty list is still not an item of a list. Hidden, so the argument's
    // own node reaches lowering directly.
    _call_argument: $ => choice(
      $.value_expression,
      $.values_braced_expression,
    ),

    member_access_expression: $ => prec.left(140, seq(
      field('target', $.value_expression),
      '.',
      field('member', $.identifier),
    )),

    // `x?.m` steps through a receiver that may be empty: `{}` when `x` is empty, `x.m` otherwise.
    // `?.` is one token, so the lexer's longest match keeps it from reading as a presence test
    // followed by `.`.
    optional_member_expression: $ => prec.left(140, seq(
      field('target', $.value_expression),
      '?.',
      field('member', $.identifier),
    )),

    // Postfix `?` tests presence: `x?` is `true` when `x` holds an item and `false` when it is
    // the empty value. It binds as tightly as member access.
    exists_expression: $ => prec.left(140, seq(
      field('operand', $.value_expression),
      '?',
    )),

    // ===== Literals =====
    literal: $ => choice(
      $.color_literal,
      $.string_literal,
      $.int_literal,
      $.real_literal,
      $.hex_literal,
      $.suffixed_literal,
      $.bool_literal,
    ),

    string_literal: $ => token(seq(
      '"',
      repeat(choice(
        /[^"\\]/,
        seq('\\', /./)
      )),
      '"'
    )),

    int_literal: $ => /[0-9]+/,
    real_literal: $ => /[0-9]+\.[0-9]+([eE][+-]?[0-9]+)?/,
    color_literal: $ => token(/#[a-zA-Z0-9_]+/),
    hex_literal: $ => /0[xX][0-9a-fA-F]+/,
    // A number and its unit, `50%` or `1.5s`, as one token with no space inside. It comes after
    // the literals above, which win a match of the same length: `1.5e3` stays a real literal and
    // `0x1F` a hexadecimal one. The suffix takes digits and `_` so that validation sees all of
    // `1e3` and `0x1Fpx`; only `%` or letters are a suffix.
    suffixed_literal: $ => /[0-9]+(\.[0-9]+([eE][+-]?[0-9]+)?)?(%|[a-zA-Z_][a-zA-Z0-9_]*)/,
    bool_literal: $ => choice('true', 'false'),

    // ===== Value If Expressions =====
    // NX has no `else if`. Each simple `if` reads one as if the second `if` were in braces, so that
    // validation can report it, with the form to write, and the rest of the file is read as usual.
    value_if_expression: $ => choice(
      $.value_if_simple_expression,
      $.value_if_match_expression,
      $.value_if_condition_list_expression,
    ),

    value_if_simple_expression: $ => seq(
      'if',
      field('condition', $.value_expression),
      field('then', $.values_braced_expression),
      optional(seq(
        'else',
        field('else', choice($.values_braced_expression, $.value_if_expression)),
      )),
    ),

    value_if_match_expression: $ => seq(
      'if',
      field('scrutinee', $.value_expression),
      'is',
      '{',
      repeat1($.value_if_match_arm),
      optional(seq(
        'else',
        '=>',
        field('else', choice(
          $.value_expression,
          $.values_braced_expression,
        )),
      )),
      '}',
    ),

    value_if_match_arm: $ => prec('match_arm_body', seq(
      $.pattern,
      repeat(seq(',', $.pattern)),
      '=>',
      field('body', choice(
        $.value_expression,
        $.values_braced_expression,
      )),
    )),

    value_if_condition_list_expression: $ => seq(
      'if',
      '{',
      repeat1($.value_if_condition_arm),
      optional(seq(
        'else',
        '=>',
        field('else', choice(
          $.value_expression,
          $.values_braced_expression,
        )),
      )),
      '}',
    ),

    value_if_condition_arm: $ => seq(
      field('condition', $.value_expression),
      '=>',
      field('body', choice(
        $.value_expression,
        $.values_braced_expression,
      )),
    ),

    // ===== Value For Expressions =====
    value_for_expression: $ => seq(
      'for',
      field('item', $.identifier),
      optional(seq(',', field('index', $.identifier))),
      'in',
      field('iterable', $.value_expression),
      optional(seq(
        'key',
        field('key', choice($.value_expression, $.values_braced_expression)),
      )),
      field('body', $.values_braced_expression),
    ),

    // ===== Elements Expression =====
    // Keep bare if/for/else prefixes available for control-flow items in mixed content. Text that
    // would otherwise collide with those prefixes can still be written via braces. Text starting with
    // the word `provide` is read by the external scanner (`_provide_text`), which looks past it for
    // `env` to tell a provide block from prose such as "provide feedback"; shorter prefixes of
    // "provide" are plain text.
    _mixed_text_run: $ => alias(token(prec(-1, /(?:[^\s<{ifep][^<{]*|i[^f\s<{][^<{]*|if[^\s<{][^<{]*|f[^o\s<{][^<{]*|fo[^r\s<{][^<{]*|for[^\s<{][^<{]*|e[^l\s<{][^<{]*|el[^s\s<{][^<{]*|els[^e\s<{][^<{]*|else[^\s<{][^<{]*|p(?:[^r<{][^<{]*)?|pr(?:[^o<{][^<{]*)?|pro(?:[^v<{][^<{]*)?|prov(?:[^i<{][^<{]*)?|provi(?:[^d<{][^<{]*)?|provid(?:[^e<{][^<{]*)?)/)), $.text_run),

    mixed_content: $ => repeat1(choice(
      $._mixed_text_run,
      alias($._provide_text, $.text_run),
      $.element,
      $.provide_expression,
      $.elements_if_expression,
      $.elements_for_expression,
      $.values_braced_expression,
    )),

    elements_expression: $ => repeat1(choice(
      $.element,
      $.provide_expression,
      $.elements_if_expression,
      $.elements_for_expression,
      $.values_braced_expression,
    )),

    elements_braced_expression: $ => seq(
      '{',
      $.elements_expression,
      '}',
    ),

    elements_if_expression: $ => choice(
      $.elements_if_simple_expression,
      $.elements_if_match_expression,
      $.elements_if_condition_list_expression,
    ),

    elements_if_simple_expression: $ => seq(
      'if',
      field('condition', $.value_expression),
      field('then', $.elements_braced_expression),
      optional(seq(
        'else',
        field('else', choice($.elements_braced_expression, $.elements_if_expression)),
      )),
    ),

    elements_if_match_expression: $ => seq(
      'if',
      field('scrutinee', $.value_expression),
      'is',
      '{',
      repeat1($.elements_if_match_arm),
      optional(seq(
        'else',
        '=>',
        field('else', choice(
          $.element,
          $.elements_braced_expression,
        )),
      )),
      '}',
    ),

    elements_if_match_arm: $ => seq(
      $.pattern,
      repeat(seq(',', $.pattern)),
      '=>',
      field('body', choice(
        $.element,
        $.elements_braced_expression,
      )),
    ),

    elements_if_condition_list_expression: $ => seq(
      'if',
      '{',
      repeat1($.elements_if_condition_arm),
      optional(seq(
        'else',
        '=>',
        field('else', choice(
          $.element,
          $.elements_braced_expression,
        )),
      )),
      '}',
    ),

    elements_if_condition_arm: $ => seq(
      field('condition', $.value_expression),
      '=>',
      field('body', choice(
        $.element,
        $.elements_braced_expression,
      )),
    ),

    // ===== Elements For Expression =====
    elements_for_expression: $ => seq(
      'for',
      field('item', $.identifier),
      optional(seq(',', field('index', $.identifier))),
      'in',
      field('iterable', $.value_expression),
      optional(seq(
        'key',
        field('key', choice($.value_expression, $.values_braced_expression)),
      )),
      field('body', $.elements_braced_expression),
    ),

    // ===== Elements (Markup) =====
    element: $ => seq(
      '<',
      field('name', $.element_name),
      choice(
        seq(
          field('properties', optional($.property_list)),
          choice(
            seq('/', '>'),  // self-closing
            seq(
              '>',
              field('content', optional($.mixed_content)),
              '<',
              '/',
              field('close_name', $.element_name),
              '>',
            ),
          ),
        ),
        seq(
          ':',
          choice(
            seq(
              field('properties', optional($.property_list)),
              '>',
              field('content', $.text_content),
              '<',
              '/',
              field('close_name', $.element_name),
              '>'
            ),
            seq(
              'raw',
              field('properties', optional($.property_list)),
              '>',
              field('content', $.raw_text_run),
              '<',
              '/',
              field('close_name', $.element_name),
              '>'
            ),
            seq(
              field('text_type', $.identifier),
              choice(
                seq(
                  field('properties', optional($.property_list)),
                  '>',
                  field('content', $.embed_text_content),
                  '<',
                  '/',
                  field('close_name', $.element_name),
                  '>'
                ),
                seq(
                  'raw',
                  field('properties', optional($.property_list)),
                  '>',
                  field('content', $.raw_text_run),
                  '<',
                  '/',
                  field('close_name', $.element_name),
                  '>'
                ),
              ),
            ),
          ),
        ),
      ),
    ),

    element_name: $ => $.qualified_markup_name,

    // ===== Property Lists =====
    property_list: $ => repeat1(choice(
      $.property_value,
      $.property_list_if_expression,
      $.property_spread,
    )),

    // `...look` sets the properties `look` holds. A name or a dotted path is written bare; any other
    // operand takes braces, which show where it ends.
    property_spread: $ => seq(
      '...',
      field('operand', choice(
        $._spread_path,
        $.values_braced_expression,
      )),
    ),

    _spread_path: $ => choice(
      $.identifier_expression,
      alias($._spread_member, $.member_access_expression),
    ),

    _spread_member: $ => seq(
      field('target', $._spread_path),
      '.',
      field('member', $.identifier),
    ),

    property_value: $ => seq(
      field('name', $.qualified_markup_name),
      '=',
      field('value', $.rhs_expression),
    ),

    property_list_if_expression: $ => choice(
      $.property_list_if_simple_expression,
      $.property_list_if_match_expression,
      $.property_list_if_condition_list_expression,
    ),

    property_list_if_simple_expression: $ => seq(
      'if',
      field('condition', $.value_expression),
      '{',
      field('then', optional($.property_list)),
      '}',
      optional(seq(
        'else',
        choice(
          seq('{', field('else', optional($.property_list)), '}'),
          field('else', alias($._property_list_else_if, $.property_list)),
        ),
      )),
    ),

    _property_list_else_if: $ => $.property_list_if_expression,

    property_list_if_match_expression: $ => seq(
      'if',
      field('scrutinee', $.value_expression),
      'is',
      '{',
      repeat1($.property_list_if_match_arm),
      optional(seq(
        'else',
        '=>',
        field('else', optional($.property_list)),
      )),
      '}',
    ),

    property_list_if_match_arm: $ => seq(
      $.pattern,
      repeat(seq(',', $.pattern)),
      '=>',
      optional($.property_list),
    ),

    property_list_if_condition_list_expression: $ => seq(
      'if',
      '{',
      repeat1($.property_list_if_condition_arm),
      optional(seq(
        'else',
        '=>',
        field('else', optional($.property_list)),
      )),
      '}',
    ),

    property_list_if_condition_arm: $ => seq(
      field('condition', $.value_expression),
      '=>',
      field('body', optional($.property_list)),
    ),

    // ===== Text Content =====
    text_content: $ => repeat1(choice(
      $.text_run,
      $.text_child_element,
      $.values_braced_expression,
    )),

    // TextChildElement allows nested elements inside text content
    // e.g., <p:>Hello <b>world</b>!</p>
    text_child_element: $ => seq(
      '<',
      field('name', $.element_name),
      field('properties', optional($.property_list)),
      choice(
        seq('/', '>'),  // self-closing
        seq(
          '>',
          field('content', $.text_content),
          '<',
          '/',
          field('close_name', $.element_name),
          '>',
        ),
      ),
    ),

    embed_text_content: $ => repeat1(choice(
      $.embed_text_run,
      $.embed_braced_expression,
    )),

    embed_braced_expression: $ => seq(
      '@{',
      choice(
        prec.dynamic(2, $.value_expression),
        prec.dynamic(1, $._value_list_expression),
      ),
      '}',
    ),

    text_run: $ => repeat1(choice(
      $.text_chunk,
      $.entity,
      $.escaped_lbrace,
      $.escaped_rbrace,
    )),

    embed_text_run: $ => repeat1(choice(
      $.embed_text_chunk,
      $.entity,
      $.escaped_lbrace,
      $.escaped_rbrace,
      $.escaped_at,
    )),

    raw_text_run: $ => repeat1($.raw_text_chunk),
    raw_text_chunk: $ => token(/[^<]+/),

    // ===== Patterns =====
    // `{}` matches the empty value, so `if x is { {} => ... else => ... }` tests absence.
    pattern: $ => choice(
      $.literal,
      $.signed_numeric_literal,
      $.qualified_name,
      seq('{', '}'),
      $.numeric_pattern,
      // Never a pattern; it parses so that validation can say so.
      $.contextual_construction,
    ),

    // A numeric value pattern: range and comparison terms joined by `&&`, matched against the
    // value being constrained or the scrutinee, with no operand written. `||` and `!=` parse so
    // that the checker can name them as unsupported.
    numeric_pattern: $ => prec.left(seq(
      field('term', $._numeric_pattern_term),
      repeat(seq(
        field('operator', choice('&&', '||')),
        field('term', $._numeric_pattern_term),
      )),
    )),

    _numeric_pattern_term: $ => choice(
      $.finite_pattern,
      $.range_pattern,
      $.comparison_pattern,
    ),

    finite_pattern: $ => prec(1, seq(
      'finite',
      // Keep a mistaken predicate call intact for an invalid-constraint diagnostic.
      optional(seq(
        token.immediate('('),
        optional(seq($._call_argument, repeat(seq(',', $._call_argument)))),
        ')',
      )),
    )),

    range_pattern: $ => seq(
      'in',
      field('start', $._pattern_bound),
      field('operator', choice('..', '..=')),
      field('end', $._pattern_bound),
    ),

    comparison_pattern: $ => seq(
      field('operator', choice('<', '<=', '>', '>=', '!=')),
      field('bound', $._pattern_bound),
    ),

    _pattern_bound: $ => choice(
      $.int_literal,
      $.real_literal,
      $.hex_literal,
      $.suffixed_literal,
      $.signed_numeric_literal,
    ),

    // ===== Names =====
    qualified_name: $ => seq(
      choice($.identifier, alias('implicit', $.identifier)),
      repeat(seq('.', $.identifier)),
    ),

    qualified_markup_name: $ => seq(
      $.identifier,
      repeat(seq('.', $.markup_identifier)),
    ),

    identifier: $ => /[a-zA-Z_][a-zA-Z0-9_]*/,
    markup_identifier: $ => /[a-zA-Z_][a-zA-Z0-9_\-]*/,

    // ===== Comments =====
    // Exactly three slashes. For `/// text` both comment tokens match the same length, and the
    // tie goes to the rule declared first, this one. For `//// text` this token can only match
    // `///`, so the longer line_comment wins and four or more slashes stay an ordinary comment.
    // It must not have a precedence: lexical precedence outranks match length. `\r` may follow
    // `///` so that an empty `///` line in a CRLF file ties with line_comment rather than losing.
    doc_comment: $ => token(seq('///', optional(seq(/[^\/\n]/, /.*/)))),

    line_comment: $ => token(seq('//', /.*/)),

    block_comment: $ => token(seq(
      '/*',
      repeat(choice(
        /[^*]/,
        /\*[^/]/
      )),
      '*/'
    )),

    html_block_comment: $ => token(seq(
      '<!--',
      repeat(choice(
        /[^-]/,
        /-[^-]/,
        /--[^>]/
      )),
      '-->'
    )),
  }
});
