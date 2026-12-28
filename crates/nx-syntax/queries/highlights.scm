;; NX Syntax Highlighting Queries
;; For use with tree-sitter

;; Keywords
[
  "private"
  "export"
  "let"
  "action"
  "component"
  "emits"
  "state"
  "type"
  "abstract"
  "external"
  "extends"
  "import"
  "from"
  "as"
  "if"
  "else"
  "for"
  "in"
  "is"
  "where"
  "raw"
] @keyword

;; Types
(primitive_type) @type.builtin

(user_defined_type
  (qualified_name
    (identifier) @type))

(union_definition
  name: (identifier) @type)

(union_definition
  base: (qualified_name
    (identifier) @type))

(union_case
  name: (identifier) @constant)

;; A union case by its bare name: `idle`, or the name before the values of a construction.
(contextual_name
  (identifier) @constant)

(contextual_construction
  name: (identifier) @constant)

(record_definition
  name: (identifier) @type)

(record_definition
  base: (qualified_name
    (identifier) @type))

(action_definition
  name: (identifier) @type)

(action_definition
  base: (qualified_name
    (identifier) @type))

;; Function types: `<function Item:Contact Index:int />: DrawnNode`. The keyword is contextual —
;; `function` is an identifier everywhere else — so it is captured from the node, not by name.
(function_type
  "function" @keyword)

(function_type
  (property_definition
    name: (markup_identifier) @variable.parameter))

;; `...` in place of the parameters: `<function ... />: R`, a function of any parameters.
(function_type
  "..." @punctuation.special)

;; Applied types: `<Range T=int/>` names one instantiation of a generic record. The tag is the
;; record, the argument names are its type parameters.
(applied_type
  name: (qualified_name
    (identifier) @type))

(type_argument
  name: (identifier) @type.parameter)

(parenthesized_type
  [
    "("
    ")"
  ] @punctuation.bracket)

;; Variables
(value_definition
  name: (identifier) @variable)

;; Functions
(function_definition
  name: (element_name) @function)

(function_definition
  name: (identifier) @function)

(component_signature
  name: (element_name) @function)

(emit_definition
  name: (identifier) @type)

(emit_definition
  base: (qualified_name
    (identifier) @type))

(emit_reference
  (qualified_name
    (identifier) @type))

;; Parameters
(property_definition
  modifier: (markup_identifier) @keyword
  (#eq? @keyword "content"))

(function_definition
  (property_definition
    name: (markup_identifier) @variable.parameter))

(component_signature
  (property_definition
    name: (markup_identifier) @variable.parameter))

(emit_definition
  (property_definition
    name: (markup_identifier) @property))

(state_group
  (property_definition
    name: (markup_identifier) @property))

;; Operators
[
  "+"
  "-"
  "*"
  "/"
  "=="
  "!="
  "<"
  ">"
  "<="
  ">="
  ".."
  "..="
  "&&"
  "||"
  "!"
  "?"
  "?."
  "??"
  "=>"
  ":"
] @operator
;; A `%` in a `units` clause is a name.
(binary_expression "%" @operator)

;; Punctuation
[
  "("
  ")"
  "["
  "]"
  "{"
  "}"
  "<"
  ">"
  "/"
] @punctuation.bracket

[
  ","
  "."
  ":"
  "="
] @punctuation.delimiter

;; Literals
(string_literal) @string
(int_literal) @number
(real_literal) @number
(hex_literal) @number
;; `50%` is one token, so its number and its unit take one scope.
(suffixed_literal) @number
(color_literal) @constant
(bool_literal) @constant.builtin

;; Identifiers
(identifier_expression
  (identifier) @variable)

;; Property names
(property_value
  name: (qualified_markup_name) @property)

(record_definition
  (property_definition
    name: (markup_identifier) @property))

(action_definition
  (property_definition
    name: (markup_identifier) @property))

(union_case
  (property_definition
    name: (markup_identifier) @property))

;; Spreads: `...look`. The operand is an expression, so a bare one reads as it does in braces.
(property_spread "..." @operator)

;; Keys: `key` is a keyword only where it starts a record's key clause and after a loop's
;; iterable; a field, member or binding named `key` is a name.
(key_clause "key" @keyword)
(key_clause
  fields: (markup_identifier) @property)
(value_for_expression "key" @keyword)
(elements_for_expression "key" @keyword)

;; `implicit` is a keyword only before a union case's name.
(implicit_modifier) @keyword

;; Units: `units`, and `optional` before it, are keywords only where they start an alias's or a union
;; case's clause.
(units_clause "units" @keyword)
(optional_modifier) @keyword
(unit_definition
  name: [(identifier) "%"] @attribute)

;; Element tags
(element
  name: (element_name) @tag)

(element
  close_name: (element_name) @tag)

(text_child_element
  name: (element_name) @tag)

(text_child_element
  close_name: (element_name) @tag)

;; Comments
(doc_comment) @comment.documentation
(line_comment) @comment
(block_comment) @comment
(html_block_comment) @comment

;; Qualified names
(qualified_name
  (identifier) @namespace
  "."
  (identifier) @variable)

;; Error nodes
(ERROR) @error

;; Environment values: `environment` and `provide` are keywords only where they start these forms.
(environment_definition "environment" @keyword)
(environment_definition
  name: (identifier) @variable)
(provide_definition "provide" @keyword)
(provide_expression "provide" @keyword)

;; `with` is a keyword only after an operand, and after `provide env`.
(with_expression "with" @keyword.operator)
(provide_bundle "with" @keyword.operator)
(provide_bundle
  env: (identifier) @variable.builtin)
