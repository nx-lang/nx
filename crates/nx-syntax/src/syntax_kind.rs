//! Syntax node and token kinds for the NX language.

use std::fmt;
use std::sync::OnceLock;

/// Represents the kind of a syntax node or token in the NX CST.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(non_camel_case_types)]
pub enum SyntaxKind {
    // === Structural ===
    MODULE_DEFINITION,
    ERROR,

    // === Imports ===
    IMPORT_STATEMENT,
    WILDCARD_IMPORT,
    SELECTIVE_IMPORT_LIST,
    SELECTIVE_IMPORT,
    LIBRARY_PATH,
    VISIBILITY_MODIFIER,

    // === Type Definitions ===
    TYPE_DEFINITION,
    RECORD_DEFINITION,
    ACTION_DEFINITION,
    UNION_DEFINITION,
    UNION_CASE_LIST,
    UNION_CASE,
    IMPLICIT_MODIFIER,
    OPTIONAL_MODIFIER,
    UNITS_CLAUSE,
    UNIT_DEFINITION,
    VALUE_DEFINITION,
    TYPE,
    PRIMITIVE_TYPE,
    USER_DEFINED_TYPE,
    FUNCTION_TYPE,
    APPLIED_TYPE,
    TYPE_ARGUMENT,
    PARENTHESIZED_TYPE,

    // === Functions ===
    FUNCTION_DEFINITION,
    FUNCTION_SIGNATURE,
    MARKUP_SIGNATURE,
    PARAM,
    PARAM_LIST,

    // === Components ===
    COMPONENT_DEFINITION,
    COMPONENT_SIGNATURE,
    COMPONENT_BODY,
    EMITS_GROUP,
    EMIT_DEFINITION,
    EMIT_REFERENCE,
    STATE_GROUP,

    // === Visualizers ===
    VISUALIZER_DEFINITION,
    ENVIRONMENT_DEFINITION,
    PROVIDE_DEFINITION,
    PROVIDE_EXPRESSION,
    PROVIDE_BUNDLE,
    WITH_EXPRESSION,
    WITH_FIELD_LIST,

    // === Elements ===
    ELEMENT,
    SELF_CLOSING_ELEMENT,
    OPEN_TAG,
    CLOSE_TAG,
    TEXT_CONTENT,
    TEXT_CHILD_ELEMENT,
    EMBED_TEXT_CONTENT,
    MIXED_CONTENT,
    TEXT_RUN,
    EMBED_TEXT_RUN,
    RAW_TEXT_RUN,
    TEXT_CHUNK,
    EMBED_TEXT_CHUNK,
    RAW_TEXT_CHUNK,
    TEXT_PART,
    ENTITY,
    CONTENT,
    EMBED_CONTENT,

    // === Properties ===
    PROPERTY,
    PROPERTY_LIST,
    PROPERTY_DEFINITION,
    PROPERTY_VALUE,
    /// `...operand` in a property list.
    PROPERTY_SPREAD,

    // === Expressions ===
    VALUE_EXPRESSION,
    VALUE_EXPR,
    RHS_EXPRESSION,
    VALUES_BRACED_EXPRESSION,
    VALUE_LIST_ITEM_EXPRESSION,
    ELEMENTS_BRACED_EXPRESSION,
    ELEMENTS_EXPRESSION,
    EMBED_BRACED_EXPRESSION,
    IDENTIFIER_EXPRESSION,
    NUMBER_EXPRESSION,
    STRING_EXPRESSION,
    BOOLEAN_EXPRESSION,
    MEMBER_EXPRESSION,
    MEMBER_ACCESS_EXPRESSION,
    OPTIONAL_MEMBER_EXPRESSION,
    EXISTS_EXPRESSION,
    CALL_EXPRESSION,
    UNARY_EXPRESSION,
    PREFIX_UNARY_EXPRESSION,
    BINARY_EXPRESSION,
    SEQUENCE_EXPRESSION,
    PARENTHESIZED_EXPRESSION,
    CONSTRUCTION_EXPRESSION,

    // === Control Flow ===
    VALUE_IF_EXPRESSION,
    ELEMENTS_IF_EXPRESSION,
    PROPERTY_LIST_IF_EXPRESSION,
    VALUE_FOR_EXPRESSION,
    ELEMENTS_FOR_EXPRESSION,
    VALUE_MATCH_EXPRESSION,
    ELEMENTS_MATCH_EXPRESSION,
    PATTERN,
    NUMERIC_PATTERN,
    FINITE_PATTERN,
    RANGE_PATTERN,
    COMPARISON_PATTERN,
    WHERE_CLAUSE,
    KEY_CLAUSE,
    UNNAMED_FIELD_LIST,

    // === If Expression Parts ===
    VALUE_IF_SIMPLE_EXPRESSION,
    VALUE_IF_CONDITION_LIST_EXPRESSION,
    VALUE_IF_MATCH_EXPRESSION,
    VALUE_IF_CONDITION_ARM,
    VALUE_IF_MATCH_ARM,

    ELEMENTS_IF_SIMPLE_EXPRESSION,
    ELEMENTS_IF_CONDITION_LIST_EXPRESSION,
    ELEMENTS_IF_MATCH_EXPRESSION,
    ELEMENTS_IF_CONDITION_ARM,
    ELEMENTS_IF_MATCH_ARM,

    PROPERTY_LIST_IF_SIMPLE_EXPRESSION,
    PROPERTY_LIST_IF_CONDITION_LIST_EXPRESSION,
    PROPERTY_LIST_IF_MATCH_EXPRESSION,
    PROPERTY_LIST_IF_CONDITION_ARM,
    PROPERTY_LIST_IF_MATCH_ARM,

    // === Literals ===
    LITERAL,
    STRING_LITERAL,
    NUMBER_LITERAL,
    INT_LITERAL,
    REAL_LITERAL,
    COLOR_LITERAL,
    HEX_LITERAL,
    SUFFIXED_LITERAL,
    UNIT_LITERAL,
    BOOLEAN_LITERAL,
    BOOL_LITERAL,
    SIGNED_NUMERIC_LITERAL,

    // === Unbraced value forms ===
    CONTEXTUAL_NAME,
    CONTEXTUAL_CONSTRUCTION,

    // === Names and Identifiers ===
    IDENTIFIER,
    QUALIFIED_NAME,
    QUALIFIED_MARKUP_NAME,
    ELEMENT_NAME,
    MARKUP_IDENTIFIER,

    // === Comments ===
    DOC_COMMENT,
    LINE_COMMENT,
    BLOCK_COMMENT,
    HTML_BLOCK_COMMENT,

    // === Keywords ===
    LET,
    ACTION,
    COMPONENT,
    VISUALIZER,
    ENVIRONMENT_KW,
    PROVIDE_KW,
    WITH_KW,
    EMITS,
    STATE,
    KEY_KW,
    TYPE_KW,
    FUNCTION_KW,
    IMPORT,
    FROM,
    AS,
    PRIVATE,
    EXPORT,
    ABSTRACT,
    EXTENDS,
    IF,
    ELSE,
    FOR,
    IN,
    MATCH,
    TRUE,
    FALSE,

    // === Operators ===
    PLUS,
    MINUS,
    STAR,
    SLASH,
    PERCENT,
    EQ_EQ,
    BANG_EQ,
    LT,
    GT,
    LT_EQ,
    GT_EQ,
    DOT_DOT,
    DOT_DOT_EQ,
    DOT_DOT_DOT,
    AMP_AMP,
    PIPE_PIPE,
    PIPE,
    BANG,
    QUESTION,
    QUESTION_DOT,
    QUESTION_QUESTION,
    FAT_ARROW,
    COLON,

    // === Punctuation ===
    LPAREN,
    RPAREN,
    LBRACE,
    RBRACE,
    LBRACKET,
    RBRACKET,
    LT_TAG,
    GT_TAG,
    SLASH_GT,
    LT_SLASH,
    COMMA,
    DOT,
    EQ,
    ESCAPED_LBRACE,
    ESCAPED_RBRACE,
    ESCAPED_AT,

    // === Special ===
    WHITESPACE,
    NEWLINE,
    EOF,
}

impl SyntaxKind {
    /// Returns true if this kind represents a token (leaf node).
    pub fn is_token(self) -> bool {
        matches!(
            self,
            SyntaxKind::IDENTIFIER
                | SyntaxKind::STRING_LITERAL
                | SyntaxKind::NUMBER_LITERAL
                | SyntaxKind::BOOLEAN_LITERAL
                | SyntaxKind::LET
                | SyntaxKind::ACTION
                | SyntaxKind::COMPONENT
                | SyntaxKind::VISUALIZER
                | SyntaxKind::ENVIRONMENT_KW
                | SyntaxKind::PROVIDE_KW
                | SyntaxKind::WITH_KW
                | SyntaxKind::EMITS
                | SyntaxKind::STATE
                | SyntaxKind::KEY_KW
                | SyntaxKind::TYPE_KW
                | SyntaxKind::FUNCTION_KW
                | SyntaxKind::IMPORT
                | SyntaxKind::FROM
                | SyntaxKind::AS
                | SyntaxKind::PRIVATE
                | SyntaxKind::EXPORT
                | SyntaxKind::ABSTRACT
                | SyntaxKind::EXTENDS
                | SyntaxKind::IF
                | SyntaxKind::ELSE
                | SyntaxKind::FOR
                | SyntaxKind::IN
                | SyntaxKind::MATCH
                | SyntaxKind::TRUE
                | SyntaxKind::FALSE
                | SyntaxKind::PLUS
                | SyntaxKind::MINUS
                | SyntaxKind::STAR
                | SyntaxKind::SLASH
                | SyntaxKind::PERCENT
                | SyntaxKind::EQ_EQ
                | SyntaxKind::BANG_EQ
                | SyntaxKind::LT
                | SyntaxKind::GT
                | SyntaxKind::LT_EQ
                | SyntaxKind::GT_EQ
                | SyntaxKind::DOT_DOT
                | SyntaxKind::DOT_DOT_EQ
                | SyntaxKind::DOT_DOT_DOT
                | SyntaxKind::AMP_AMP
                | SyntaxKind::PIPE_PIPE
                | SyntaxKind::PIPE
                | SyntaxKind::BANG
                | SyntaxKind::QUESTION
                | SyntaxKind::QUESTION_DOT
                | SyntaxKind::QUESTION_QUESTION
                | SyntaxKind::FAT_ARROW
                | SyntaxKind::COLON
                | SyntaxKind::LPAREN
                | SyntaxKind::RPAREN
                | SyntaxKind::LBRACE
                | SyntaxKind::RBRACE
                | SyntaxKind::LBRACKET
                | SyntaxKind::RBRACKET
                | SyntaxKind::LT_TAG
                | SyntaxKind::GT_TAG
                | SyntaxKind::SLASH_GT
                | SyntaxKind::LT_SLASH
                | SyntaxKind::COMMA
                | SyntaxKind::DOT
                | SyntaxKind::EQ
                | SyntaxKind::WHITESPACE
                | SyntaxKind::NEWLINE
                | SyntaxKind::TEXT_CHUNK
                | SyntaxKind::EMBED_TEXT_CHUNK
                | SyntaxKind::RAW_TEXT_CHUNK
                | SyntaxKind::ENTITY
                | SyntaxKind::ESCAPED_LBRACE
                | SyntaxKind::ESCAPED_RBRACE
                | SyntaxKind::ESCAPED_AT
                | SyntaxKind::DOC_COMMENT
                | SyntaxKind::LINE_COMMENT
                | SyntaxKind::BLOCK_COMMENT
                | SyntaxKind::HTML_BLOCK_COMMENT
        )
    }

    /// Returns true if this kind represents a keyword.
    pub fn is_keyword(self) -> bool {
        matches!(
            self,
            SyntaxKind::LET
                | SyntaxKind::ACTION
                | SyntaxKind::COMPONENT
                | SyntaxKind::VISUALIZER
                | SyntaxKind::ENVIRONMENT_KW
                | SyntaxKind::PROVIDE_KW
                | SyntaxKind::WITH_KW
                | SyntaxKind::EMITS
                | SyntaxKind::STATE
                | SyntaxKind::KEY_KW
                | SyntaxKind::TYPE_KW
                | SyntaxKind::FUNCTION_KW
                | SyntaxKind::IMPORT
                | SyntaxKind::FROM
                | SyntaxKind::AS
                | SyntaxKind::PRIVATE
                | SyntaxKind::EXPORT
                | SyntaxKind::ABSTRACT
                | SyntaxKind::EXTENDS
                | SyntaxKind::IF
                | SyntaxKind::ELSE
                | SyntaxKind::FOR
                | SyntaxKind::IN
                | SyntaxKind::MATCH
                | SyntaxKind::TRUE
                | SyntaxKind::FALSE
        )
    }

    /// Returns true if this kind represents a comment.
    pub fn is_comment(self) -> bool {
        matches!(
            self,
            SyntaxKind::DOC_COMMENT
                | SyntaxKind::LINE_COMMENT
                | SyntaxKind::BLOCK_COMMENT
                | SyntaxKind::HTML_BLOCK_COMMENT
        )
    }

    /// Returns true if this kind represents trivia (whitespace, comments, etc.).
    pub fn is_trivia(self) -> bool {
        matches!(self, SyntaxKind::WHITESPACE | SyntaxKind::NEWLINE) || self.is_comment()
    }
}

impl fmt::Display for SyntaxKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self)
    }
}

/// Converts a tree-sitter node kind string to a SyntaxKind.
pub fn syntax_kind_from_str(kind: &str) -> SyntaxKind {
    match kind {
        "module_definition" => SyntaxKind::MODULE_DEFINITION,
        "ERROR" => SyntaxKind::ERROR,
        "import_statement" => SyntaxKind::IMPORT_STATEMENT,
        "wildcard_import" => SyntaxKind::WILDCARD_IMPORT,
        "selective_import_list" => SyntaxKind::SELECTIVE_IMPORT_LIST,
        "selective_import" => SyntaxKind::SELECTIVE_IMPORT,
        "library_path" => SyntaxKind::LIBRARY_PATH,
        "visibility_modifier" => SyntaxKind::VISIBILITY_MODIFIER,
        "type_definition" => SyntaxKind::TYPE_DEFINITION,
        "record_definition" => SyntaxKind::RECORD_DEFINITION,
        "action_definition" => SyntaxKind::ACTION_DEFINITION,
        "union_definition" => SyntaxKind::UNION_DEFINITION,
        "union_case_list" => SyntaxKind::UNION_CASE_LIST,
        "union_case" => SyntaxKind::UNION_CASE,
        "implicit_modifier" => SyntaxKind::IMPLICIT_MODIFIER,
        "optional_modifier" => SyntaxKind::OPTIONAL_MODIFIER,
        "units_clause" => SyntaxKind::UNITS_CLAUSE,
        "unit_definition" => SyntaxKind::UNIT_DEFINITION,
        "value_definition" => SyntaxKind::VALUE_DEFINITION,
        "type" => SyntaxKind::TYPE,
        "primitive_type" => SyntaxKind::PRIMITIVE_TYPE,
        "user_defined_type" => SyntaxKind::USER_DEFINED_TYPE,
        "function_type" => SyntaxKind::FUNCTION_TYPE,
        "applied_type" => SyntaxKind::APPLIED_TYPE,
        "type_argument" => SyntaxKind::TYPE_ARGUMENT,
        "parenthesized_type" => SyntaxKind::PARENTHESIZED_TYPE,
        "function_definition" => SyntaxKind::FUNCTION_DEFINITION,
        "component_definition" => SyntaxKind::COMPONENT_DEFINITION,
        "component_signature" => SyntaxKind::COMPONENT_SIGNATURE,
        "component_body" => SyntaxKind::COMPONENT_BODY,
        "emits_group" => SyntaxKind::EMITS_GROUP,
        "emit_definition" => SyntaxKind::EMIT_DEFINITION,
        "emit_reference" => SyntaxKind::EMIT_REFERENCE,
        "state_group" => SyntaxKind::STATE_GROUP,
        "visualizer_definition" => SyntaxKind::VISUALIZER_DEFINITION,
        "environment_definition" => SyntaxKind::ENVIRONMENT_DEFINITION,
        "provide_definition" => SyntaxKind::PROVIDE_DEFINITION,
        "provide_expression" => SyntaxKind::PROVIDE_EXPRESSION,
        "provide_bundle" => SyntaxKind::PROVIDE_BUNDLE,
        "with_expression" => SyntaxKind::WITH_EXPRESSION,
        "with_field_list" => SyntaxKind::WITH_FIELD_LIST,
        "function_signature" => SyntaxKind::FUNCTION_SIGNATURE,
        "markup_signature" => SyntaxKind::MARKUP_SIGNATURE,
        "param" => SyntaxKind::PARAM,
        "param_list" => SyntaxKind::PARAM_LIST,
        "element" => SyntaxKind::ELEMENT,
        "self_closing_element" => SyntaxKind::SELF_CLOSING_ELEMENT,
        "open_tag" => SyntaxKind::OPEN_TAG,
        "close_tag" => SyntaxKind::CLOSE_TAG,
        "text_content" => SyntaxKind::TEXT_CONTENT,
        "text_child_element" => SyntaxKind::TEXT_CHILD_ELEMENT,
        "embed_text_content" => SyntaxKind::EMBED_TEXT_CONTENT,
        "mixed_content" => SyntaxKind::MIXED_CONTENT,
        "text_run" => SyntaxKind::TEXT_RUN,
        "embed_text_run" => SyntaxKind::EMBED_TEXT_RUN,
        "raw_text_run" => SyntaxKind::RAW_TEXT_RUN,
        "text_chunk" => SyntaxKind::TEXT_CHUNK,
        "embed_text_chunk" => SyntaxKind::EMBED_TEXT_CHUNK,
        "raw_text_chunk" => SyntaxKind::RAW_TEXT_CHUNK,
        "text_part" => SyntaxKind::TEXT_PART,
        "entity" => SyntaxKind::ENTITY,
        "content" => SyntaxKind::CONTENT,
        "embed_content" => SyntaxKind::EMBED_CONTENT,
        "property" => SyntaxKind::PROPERTY,
        "property_list" => SyntaxKind::PROPERTY_LIST,
        "property_definition" => SyntaxKind::PROPERTY_DEFINITION,
        "property_value" => SyntaxKind::PROPERTY_VALUE,
        "property_spread" => SyntaxKind::PROPERTY_SPREAD,
        "value_expression" => SyntaxKind::VALUE_EXPRESSION,
        "value_expr" => SyntaxKind::VALUE_EXPR,
        "rhs_expression" => SyntaxKind::RHS_EXPRESSION,
        "values_braced_expression" => SyntaxKind::VALUES_BRACED_EXPRESSION,
        "value_list_item_expression" => SyntaxKind::VALUE_LIST_ITEM_EXPRESSION,
        "elements_braced_expression" => SyntaxKind::ELEMENTS_BRACED_EXPRESSION,
        "elements_expression" => SyntaxKind::ELEMENTS_EXPRESSION,
        "embed_braced_expression" => SyntaxKind::EMBED_BRACED_EXPRESSION,
        "identifier_expression" => SyntaxKind::IDENTIFIER_EXPRESSION,
        "number_expression" => SyntaxKind::NUMBER_EXPRESSION,
        "string_expression" => SyntaxKind::STRING_EXPRESSION,
        "boolean_expression" => SyntaxKind::BOOLEAN_EXPRESSION,
        "member_expression" => SyntaxKind::MEMBER_EXPRESSION,
        "member_access_expression" => SyntaxKind::MEMBER_ACCESS_EXPRESSION,
        "optional_member_expression" => SyntaxKind::OPTIONAL_MEMBER_EXPRESSION,
        "exists_expression" => SyntaxKind::EXISTS_EXPRESSION,
        "call_expression" => SyntaxKind::CALL_EXPRESSION,
        "unary_expression" => SyntaxKind::UNARY_EXPRESSION,
        "prefix_unary_expression" => SyntaxKind::PREFIX_UNARY_EXPRESSION,
        "binary_expression" => SyntaxKind::BINARY_EXPRESSION,
        "sequence_expression" => SyntaxKind::SEQUENCE_EXPRESSION,
        "parenthesized_expression" => SyntaxKind::PARENTHESIZED_EXPRESSION,
        "construction_expression" => SyntaxKind::CONSTRUCTION_EXPRESSION,
        "value_if_expression" => SyntaxKind::VALUE_IF_EXPRESSION,
        "value_if_simple_expression" => SyntaxKind::VALUE_IF_SIMPLE_EXPRESSION,
        "value_if_condition_list_expression" => SyntaxKind::VALUE_IF_CONDITION_LIST_EXPRESSION,
        "value_if_match_expression" => SyntaxKind::VALUE_IF_MATCH_EXPRESSION,
        "value_if_condition_arm" => SyntaxKind::VALUE_IF_CONDITION_ARM,
        "value_if_match_arm" => SyntaxKind::VALUE_IF_MATCH_ARM,
        "elements_if_expression" => SyntaxKind::ELEMENTS_IF_EXPRESSION,
        "elements_if_simple_expression" => SyntaxKind::ELEMENTS_IF_SIMPLE_EXPRESSION,
        "elements_if_condition_list_expression" => {
            SyntaxKind::ELEMENTS_IF_CONDITION_LIST_EXPRESSION
        }
        "elements_if_match_expression" => SyntaxKind::ELEMENTS_IF_MATCH_EXPRESSION,
        "elements_if_condition_arm" => SyntaxKind::ELEMENTS_IF_CONDITION_ARM,
        "elements_if_match_arm" => SyntaxKind::ELEMENTS_IF_MATCH_ARM,
        "property_list_if_expression" => SyntaxKind::PROPERTY_LIST_IF_EXPRESSION,
        "property_list_if_simple_expression" => SyntaxKind::PROPERTY_LIST_IF_SIMPLE_EXPRESSION,
        "property_list_if_condition_list_expression" => {
            SyntaxKind::PROPERTY_LIST_IF_CONDITION_LIST_EXPRESSION
        }
        "property_list_if_match_expression" => SyntaxKind::PROPERTY_LIST_IF_MATCH_EXPRESSION,
        "property_list_if_condition_arm" => SyntaxKind::PROPERTY_LIST_IF_CONDITION_ARM,
        "property_list_if_match_arm" => SyntaxKind::PROPERTY_LIST_IF_MATCH_ARM,
        "value_for_expression" => SyntaxKind::VALUE_FOR_EXPRESSION,
        "elements_for_expression" => SyntaxKind::ELEMENTS_FOR_EXPRESSION,
        "value_match_expression" => SyntaxKind::VALUE_MATCH_EXPRESSION,
        "elements_match_expression" => SyntaxKind::ELEMENTS_MATCH_EXPRESSION,
        "pattern" => SyntaxKind::PATTERN,
        "numeric_pattern" => SyntaxKind::NUMERIC_PATTERN,
        "finite_pattern" => SyntaxKind::FINITE_PATTERN,
        "range_pattern" => SyntaxKind::RANGE_PATTERN,
        "comparison_pattern" => SyntaxKind::COMPARISON_PATTERN,
        "where_clause" => SyntaxKind::WHERE_CLAUSE,
        "key_clause" => SyntaxKind::KEY_CLAUSE,
        "unnamed_field_list" => SyntaxKind::UNNAMED_FIELD_LIST,
        "literal" => SyntaxKind::LITERAL,
        "string_literal" => SyntaxKind::STRING_LITERAL,
        "number_literal" => SyntaxKind::NUMBER_LITERAL,
        "int_literal" => SyntaxKind::INT_LITERAL,
        "real_literal" => SyntaxKind::REAL_LITERAL,
        "color_literal" => SyntaxKind::COLOR_LITERAL,
        "hex_literal" => SyntaxKind::HEX_LITERAL,
        "suffixed_literal" => SyntaxKind::SUFFIXED_LITERAL,
        "unit_literal" => SyntaxKind::UNIT_LITERAL,
        "boolean_literal" => SyntaxKind::BOOLEAN_LITERAL,
        "bool_literal" => SyntaxKind::BOOL_LITERAL,
        "signed_numeric_literal" => SyntaxKind::SIGNED_NUMERIC_LITERAL,
        "contextual_name" => SyntaxKind::CONTEXTUAL_NAME,
        "contextual_construction" => SyntaxKind::CONTEXTUAL_CONSTRUCTION,
        "identifier" => SyntaxKind::IDENTIFIER,
        "qualified_name" => SyntaxKind::QUALIFIED_NAME,
        "qualified_markup_name" => SyntaxKind::QUALIFIED_MARKUP_NAME,
        "element_name" => SyntaxKind::ELEMENT_NAME,
        "markup_identifier" => SyntaxKind::MARKUP_IDENTIFIER,
        "escaped_lbrace" => SyntaxKind::ESCAPED_LBRACE,
        "escaped_rbrace" => SyntaxKind::ESCAPED_RBRACE,
        "escaped_at" => SyntaxKind::ESCAPED_AT,
        "doc_comment" => SyntaxKind::DOC_COMMENT,
        "line_comment" => SyntaxKind::LINE_COMMENT,
        "block_comment" => SyntaxKind::BLOCK_COMMENT,
        "html_block_comment" => SyntaxKind::HTML_BLOCK_COMMENT,
        "let" => SyntaxKind::LET,
        "action" => SyntaxKind::ACTION,
        "component" => SyntaxKind::COMPONENT,
        "visualizer" => SyntaxKind::VISUALIZER,
        "environment" => SyntaxKind::ENVIRONMENT_KW,
        "provide" => SyntaxKind::PROVIDE_KW,
        "with" => SyntaxKind::WITH_KW,
        "emits" => SyntaxKind::EMITS,
        "state" => SyntaxKind::STATE,
        "key" => SyntaxKind::KEY_KW,
        // Note: "type" already matched earlier as TYPE
        "function" => SyntaxKind::FUNCTION_KW,
        "import" => SyntaxKind::IMPORT,
        "from" => SyntaxKind::FROM,
        "as" => SyntaxKind::AS,
        "private" => SyntaxKind::PRIVATE,
        "export" => SyntaxKind::EXPORT,
        "abstract" => SyntaxKind::ABSTRACT,
        "extends" => SyntaxKind::EXTENDS,
        "if" => SyntaxKind::IF,
        "else" => SyntaxKind::ELSE,
        "for" => SyntaxKind::FOR,
        "in" => SyntaxKind::IN,
        "match" => SyntaxKind::MATCH,
        "true" => SyntaxKind::TRUE,
        "false" => SyntaxKind::FALSE,
        "+" => SyntaxKind::PLUS,
        "-" => SyntaxKind::MINUS,
        "*" => SyntaxKind::STAR,
        "/" => SyntaxKind::SLASH,
        "%" => SyntaxKind::PERCENT,
        "==" => SyntaxKind::EQ_EQ,
        "!=" => SyntaxKind::BANG_EQ,
        "<" => SyntaxKind::LT,
        ">" => SyntaxKind::GT,
        "<=" => SyntaxKind::LT_EQ,
        ">=" => SyntaxKind::GT_EQ,
        ".." => SyntaxKind::DOT_DOT,
        "..=" => SyntaxKind::DOT_DOT_EQ,
        "..." => SyntaxKind::DOT_DOT_DOT,
        "&&" => SyntaxKind::AMP_AMP,
        "||" => SyntaxKind::PIPE_PIPE,
        "|" => SyntaxKind::PIPE,
        "!" => SyntaxKind::BANG,
        "?" => SyntaxKind::QUESTION,
        "?." => SyntaxKind::QUESTION_DOT,
        "??" => SyntaxKind::QUESTION_QUESTION,
        "=>" => SyntaxKind::FAT_ARROW,
        ":" => SyntaxKind::COLON,
        "(" => SyntaxKind::LPAREN,
        ")" => SyntaxKind::RPAREN,
        "{" => SyntaxKind::LBRACE,
        "}" => SyntaxKind::RBRACE,
        "[" => SyntaxKind::LBRACKET,
        "]" => SyntaxKind::RBRACKET,
        "," => SyntaxKind::COMMA,
        "." => SyntaxKind::DOT,
        "=" => SyntaxKind::EQ,
        _ => SyntaxKind::ERROR,
    }
}

/// Converts a tree-sitter node kind id to a SyntaxKind.
///
/// Every validation pass reads the kind of every node it visits, so the name match above is made
/// once per kind the grammar declares rather than once per visit. An id outside the grammar's
/// table is the one tree-sitter gives an ERROR node, so it reads as ERROR.
pub(crate) fn syntax_kind_from_id(id: u16) -> SyntaxKind {
    static KINDS: OnceLock<Vec<SyntaxKind>> = OnceLock::new();
    let kinds = KINDS.get_or_init(|| {
        let language = crate::language();
        (0..language.node_kind_count())
            .map(|id| {
                language
                    .node_kind_for_id(id as u16)
                    .map_or(SyntaxKind::ERROR, syntax_kind_from_str)
            })
            .collect()
    });
    kinds
        .get(usize::from(id))
        .copied()
        .unwrap_or(SyntaxKind::ERROR)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_token() {
        assert!(SyntaxKind::IDENTIFIER.is_token());
        assert!(SyntaxKind::STRING_LITERAL.is_token());
        assert!(!SyntaxKind::FUNCTION_DEFINITION.is_token());
    }

    #[test]
    fn test_is_keyword() {
        assert!(SyntaxKind::LET.is_keyword());
        assert!(SyntaxKind::COMPONENT.is_keyword());
        assert!(SyntaxKind::IF.is_keyword());
        assert!(!SyntaxKind::IDENTIFIER.is_keyword());
    }

    #[test]
    fn test_is_comment() {
        assert!(SyntaxKind::DOC_COMMENT.is_comment());
        assert!(SyntaxKind::LINE_COMMENT.is_comment());
        assert!(SyntaxKind::BLOCK_COMMENT.is_comment());
        assert!(!SyntaxKind::IDENTIFIER.is_comment());
    }

    #[test]
    fn test_syntax_kind_from_str() {
        assert_eq!(
            syntax_kind_from_str("module_definition"),
            SyntaxKind::MODULE_DEFINITION
        );
        assert_eq!(
            syntax_kind_from_str("component_definition"),
            SyntaxKind::COMPONENT_DEFINITION
        );
        assert_eq!(
            syntax_kind_from_str("action_definition"),
            SyntaxKind::ACTION_DEFINITION
        );
        assert_eq!(syntax_kind_from_str("action"), SyntaxKind::ACTION);
        assert_eq!(syntax_kind_from_str("component"), SyntaxKind::COMPONENT);
        assert_eq!(syntax_kind_from_str("visualizer"), SyntaxKind::VISUALIZER);
        assert_eq!(
            syntax_kind_from_str("visualizer_definition"),
            SyntaxKind::VISUALIZER_DEFINITION
        );
        assert_eq!(syntax_kind_from_str("export"), SyntaxKind::EXPORT);
        assert_eq!(syntax_kind_from_str("identifier"), SyntaxKind::IDENTIFIER);
        assert_eq!(syntax_kind_from_str("unknown"), SyntaxKind::ERROR);
    }
}
