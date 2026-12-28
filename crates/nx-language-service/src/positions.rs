//! Resolves an editor position to the NX construct it sits in.
//!
//! <para>Hover and completions both need to know what the cursor is on. Deciding that from the
//! text preceding the cursor on its own line makes the answer a function of layout: a tag written
//! across lines stops being a tag. Deciding it from the analyzed document makes the answer a
//! function of the construct, which is what the editor was asking about.</para>
//!
//! <para>The syntax tree names the context and the lowered module fills it in — a property name, a
//! type annotation, and a tag name are not expressions and have no `ExprId`, while a type and the
//! declaration a tag resolves to exist only in the analysis. See design D1.</para>

use nx_syntax::{property_definition_is_type_parameter, SyntaxKind, SyntaxNode, SyntaxTree};
use rustc_hash::FxHashSet;
use text_size::TextRange;

/// Which kind of nested declaration a [`PositionContext::LocalDeclaration`] names.
///
/// <para>One variant per part of an owning declaration that hover has to index into. They are one
/// context rather than four because the arms would otherwise differ only in which list they
/// read — see design D3.</para>
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LocalDeclarationKind {
    /// A parameter of a function or of an element-style function, or a component's property.
    Parameter,
    /// A field of a record type.
    RecordField,
    /// A type parameter of a record or a component signature, declared `Name:type`.
    ///
    /// <para>Kept apart from a field and a property because it is neither: it never appears in the
    /// owning declaration's value-level lists, so reading it as one finds nothing.</para>
    TypeParameter,
    /// A case of a discriminated union.
    UnionCase,
    /// A field of one union case's payload.
    UnionPayloadField { case: String },
}

/// What the cursor is on, as the syntax tree describes it.
///
/// <para>This is a syntactic answer. Which declaration a tag names, and what type an expression
/// has, are attached by the caller from the module analysis.</para>
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PositionContext {
    /// The name of a declaration, at the declaration itself.
    Declaration { name: String, span: TextRange },
    /// A name written where it refers to something declared elsewhere.
    Reference { name: String, span: TextRange },
    /// The name of an element's opening tag.
    ComponentTag { tag: String, span: TextRange },
    /// A property-name slot inside an opening tag, with what the tag already supplies.
    ///
    /// <para>`property` is the name already written there, and is absent at an empty slot, where
    /// the position is a place a name may go rather than a name.</para>
    PropertyName {
        tag: String,
        property: Option<String>,
        supplied: FxHashSet<String>,
        /// The spreads after the position that stand under no condition.
        later_spreads: Vec<TextRange>,
        span: TextRange,
    },
    /// The value slot of `name=` inside an opening tag, where a bare name is accepted.
    ///
    /// <para>`name` is the bare name written in the slot, and is absent at an empty one, where the
    /// position is a place a name may go rather than a name. Where a name is written, `span` is
    /// the name's own range; at an empty slot it is the cursor.</para>
    PropertyValue {
        tag: String,
        property: String,
        name: Option<String>,
        span: TextRange,
    },
    /// The member of a member-access expression, as in the `name` of `user.name`.
    ///
    /// <para>`span` is the range of the *whole* access, not of the member identifier. A type
    /// lookup searches for the innermost expression a range contains, and the member's own range
    /// cannot contain the access it is part of — see design D3.</para>
    MemberAccess { member: String, span: TextRange },
    /// The name of a declaration written inside another declaration.
    ///
    /// <para>A parameter, a record field, a union case, and a union case's payload field are each
    /// written by the author but named by no top-level scope. `owner` is the declaration they are
    /// written in, which is what hover reads the declared type out of.</para>
    LocalDeclaration {
        kind: LocalDeclarationKind,
        name: String,
        owner: String,
        span: TextRange,
    },
    /// Inside a record's key clause, on a field name or at a place one may go.
    ///
    /// <para>`name` is the field name at the position, and is absent where none is written there.
    /// `named` is every field the clause already names, the one at the position included. Where a
    /// name is written, `span` is its range; elsewhere it is the cursor.</para>
    KeyField {
        record: String,
        name: Option<String>,
        named: FxHashSet<String>,
        /// Names the parser read into an unbraced clause from after the cursor: a bare `key `
        /// being typed takes the next field's name, so that field is in no property list.
        displaced: Vec<String>,
        span: TextRange,
    },
    /// A type annotation, whether or not a type has been written yet.
    ///
    /// <para>`name` is the type named at the position, and is absent where the annotation is still
    /// empty or the position is not on a name.</para>
    TypeAnnotation {
        name: Option<String>,
        span: TextRange,
    },
    /// Inside an expression, but not on a name.
    Expression { span: TextRange },
    /// Inside a comment, where nothing is code.
    ///
    /// <para>`doc_link` is the doc link being written at the cursor, when the comment is a `///`
    /// doc comment and the cursor follows an open `[` outside a code span.</para>
    Comment { doc_link: Option<DocLinkPrefix> },
    /// No construct the language service can identify.
    Unresolved,
}

impl PositionContext {
    /// The source range the context covers, for a hover result.
    pub(crate) fn span(&self) -> Option<TextRange> {
        match self {
            Self::Declaration { span, .. }
            | Self::Reference { span, .. }
            | Self::ComponentTag { span, .. }
            | Self::PropertyName { span, .. }
            | Self::PropertyValue { span, .. }
            | Self::TypeAnnotation { span, .. }
            | Self::MemberAccess { span, .. }
            | Self::LocalDeclaration { span, .. }
            | Self::KeyField { span, .. }
            | Self::Expression { span } => Some(*span),
            Self::Comment { .. } | Self::Unresolved => None,
        }
    }
}

/// A doc link written up to the cursor: `[LoadState.fa` is the qualifier `LoadState` and the
/// partial name `fa`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DocLinkPrefix {
    /// The identifiers before the last `.`, each complete.
    pub qualifier: Vec<String>,
    /// What has been written of the identifier at the cursor, possibly nothing.
    pub partial: String,
}

/// The doc link being written at `offset` in the comment `token`, if there is one.
///
/// <para>The link starts at the last `[` before the cursor on the comment's line, and everything
/// from there to the cursor must be a dotted identifier path in the making, optionally opened by
/// a backtick. A `[` in code is not a link: inside a code span or code block of the documentation
/// the comment belongs to, found by CommonMark's rules, or after a code span opened on the line
/// and not closed yet, which is code being typed.</para>
fn doc_link_prefix(
    root: SyntaxNode<'_>,
    token: SyntaxNode<'_>,
    offset: usize,
) -> Option<DocLinkPrefix> {
    if token.kind() != SyntaxKind::DOC_COMMENT {
        return None;
    }
    let text = token.text();
    let before = text.get(3..offset.checked_sub(token.start_byte())?)?;
    let open = before.rfind('[')?;
    let bracket = token.start_byte() + 3 + open;
    if opens_code_span(&before[..open]) || in_documented_code(root, bracket) {
        return None;
    }
    let written = &before[open + 1..];
    let path = written.strip_prefix('`').unwrap_or(written);
    let is_identifier_char = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    if !path.chars().all(|c| is_identifier_char(c) || c == '.') {
        return None;
    }
    let mut parts = path.split('.').map(str::to_string).collect::<Vec<_>>();
    let partial = parts.pop().unwrap_or_default();
    let starts_well = |part: &String| {
        part.chars()
            .next()
            .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
    };
    if !parts.iter().all(starts_well) || partial.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    Some(DocLinkPrefix {
        qualifier: parts,
        partial,
    })
}

/// Whether `line` ends inside a code span it opened: a backtick run that no later run of the same
/// length closes.
fn opens_code_span(line: &str) -> bool {
    let mut open: Option<usize> = None;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '`' {
            continue;
        }
        let mut run = 1;
        while chars.next_if_eq(&'`').is_some() {
            run += 1;
        }
        open = match open {
            None => Some(run),
            Some(length) if length == run => None,
            still_open => still_open,
        };
    }
    open.is_some()
}

/// Whether the source offset `offset` is in a code span or code block of the documentation an
/// attached doc comment there spells.
fn in_documented_code(root: SyntaxNode<'_>, offset: usize) -> bool {
    nx_syntax::doc_comments(&root).iter().any(|doc| {
        if !(usize::from(doc.span.start()) <= offset && offset < usize::from(doc.span.end())) {
            return false;
        }
        let mut text_offset = 0;
        for (line, start) in doc.text.split('\n').zip(&doc.line_starts) {
            let start = usize::from(*start);
            if start <= offset && offset <= start + line.len() {
                return nx_hir::doc::in_code(&doc.text, text_offset + (offset - start) + 1);
            }
            text_offset += line.len() + 1;
        }
        false
    })
}

/// Resolves the context of a byte offset in one parsed document.
pub(crate) fn resolve(tree: &SyntaxTree, offset: usize) -> PositionContext {
    let chain = ancestor_chain(tree.root(), offset);
    let Some(innermost) = chain.last().copied() else {
        return PositionContext::Unresolved;
    };

    // A comment can sit inside any construct, an opening tag included, and nothing in it is code.
    if innermost.kind().is_comment() {
        return PositionContext::Comment {
            doc_link: doc_link_prefix(tree.root(), innermost, offset),
        };
    }

    if let Some(context) = element_context(&chain, offset) {
        return context;
    }
    if let Some(context) = key_clause_context(&chain, offset) {
        return context;
    }
    if let Some(context) = type_annotation_context(&chain, offset) {
        return context;
    }
    if let Some(context) = declaration_context(&chain) {
        return context;
    }
    if let Some(context) = member_access_context(&chain) {
        return context;
    }
    if let Some(context) = local_declaration_context(&chain) {
        return context;
    }
    if let Some(context) = name_context(&chain) {
        return context;
    }
    if chain
        .iter()
        .any(|node| is_expression_container(node.kind()))
    {
        let span = literal_span(&chain)
            .or_else(|| empty_value_span(&chain))
            .unwrap_or_else(|| innermost.span());
        return PositionContext::Expression { span };
    }

    PositionContext::Unresolved
}

/// Whether a `{` before `offset` is still open there. The braces are counted, since what is being
/// typed may not parse yet, and those of comments, strings and text aren't tokens.
pub(crate) fn in_braces(tree: &SyntaxTree, offset: usize) -> bool {
    fn open(node: SyntaxNode<'_>, offset: usize) -> isize {
        // A token that the parser made up for a missing one has no text.
        if node.start_byte() >= offset || node.start_byte() == node.end_byte() {
            return 0;
        }
        match node.kind() {
            SyntaxKind::LBRACE => 1,
            SyntaxKind::RBRACE => -1,
            _ => node
                .children_with_tokens()
                .map(|child| open(child, offset))
                .sum(),
        }
    }
    open(tree.root(), offset) > 0
}

/// Whether the value at `offset` is one of a construction by position that is written without
/// braces.
pub(crate) fn in_unbraced_construction(tree: &SyntaxTree, offset: usize) -> bool {
    let chain = ancestor_chain(tree.root(), offset);
    let mut below = None;
    for node in chain.iter().rev() {
        match node.kind() {
            SyntaxKind::CONTEXTUAL_CONSTRUCTION => {
                let name = node.child_by_field("name").map(|name| name.span());
                return below != name;
            }
            SyntaxKind::VALUES_BRACED_EXPRESSION | SyntaxKind::ELEMENTS_BRACED_EXPRESSION => {
                return false;
            }
            kind if is_element(kind) => return false,
            _ => below = Some(node.span()),
        }
    }
    false
}

/// The end of each value around `offset` that is the only one in unbraced parentheses without a
/// name, innermost first. Such parentheses are a record's only from two values on.
pub(crate) fn only_unnamed_values(tree: &SyntaxTree, offset: usize) -> Vec<usize> {
    let is_boundary = |kind| is_element(kind) || kind == SyntaxKind::VALUES_BRACED_EXPRESSION;
    let chain = ancestor_chain(tree.root(), offset);
    (chain.iter().rev())
        .take_while(|node| !is_boundary(node.kind()))
        .filter(|node| node.kind() == SyntaxKind::CONTEXTUAL_CONSTRUCTION)
        .filter(|node| node.child_by_field("name").is_none())
        .filter_map(|node| {
            let mut values = node.children().filter(|child| !child.kind().is_comment());
            match (values.next(), values.next()) {
                (Some(only), None) => Some(only.end_byte()),
                _ => None,
            }
        })
        .collect()
}

/// Whether `offset` is in a comment, a string or markup text, rather than in an element or an
/// expression inside one.
pub(crate) fn in_prose(tree: &SyntaxTree, offset: usize) -> bool {
    ancestor_chain(tree.root(), offset)
        .iter()
        .rev()
        .find_map(|node| match node.kind() {
            SyntaxKind::DOC_COMMENT
            | SyntaxKind::LINE_COMMENT
            | SyntaxKind::BLOCK_COMMENT
            | SyntaxKind::HTML_BLOCK_COMMENT
            | SyntaxKind::STRING_LITERAL
            | SyntaxKind::TEXT_RUN
            | SyntaxKind::EMBED_TEXT_RUN
            | SyntaxKind::RAW_TEXT_RUN => Some(true),
            SyntaxKind::PROPERTY_LIST => Some(false),
            kind => is_element(kind).then_some(false),
        })
        .unwrap_or(false)
}

/// Whether `offset` is in markup text or a string, where nothing is code, rather than in an
/// expression embedded in one.
pub(crate) fn in_text(tree: &SyntaxTree, offset: usize) -> bool {
    let chain = ancestor_chain(tree.root(), offset);
    let text = chain.iter().rposition(|node| {
        matches!(
            node.kind(),
            SyntaxKind::TEXT_CONTENT
                | SyntaxKind::EMBED_TEXT_CONTENT
                | SyntaxKind::TEXT_RUN
                | SyntaxKind::EMBED_TEXT_RUN
                | SyntaxKind::RAW_TEXT_RUN
                | SyntaxKind::TEXT_CHUNK
                | SyntaxKind::EMBED_TEXT_CHUNK
                | SyntaxKind::RAW_TEXT_CHUNK
                | SyntaxKind::STRING_LITERAL
                | SyntaxKind::STRING_EXPRESSION
        )
    });
    let embedded = chain
        .iter()
        .rposition(|node| node.kind() == SyntaxKind::EMBED_BRACED_EXPRESSION);
    match (text, embedded) {
        (Some(text), Some(embedded)) => text > embedded,
        (Some(_), None) => true,
        (None, _) => false,
    }
}

/// The path from the root to the innermost node covering `offset`, tokens included.
///
/// <para>`SyntaxTree::node_at` cannot be used for this. It asks tree-sitter for the smallest
/// descendant spanning the empty range at the offset, which declines to enter a node the offset
/// merely touches and declines to enter a zero-width node at all. Both are exactly where an editor
/// asks: `&lt;Panel\n  mode=|\n/&gt;` puts the cursor at the end of `property_list` and inside a
/// zero-width `rhs_expression`, and `node_at` answers `element` for it. Reaching the cursor's own
/// node means descending with the boundaries included.</para>
pub(crate) fn ancestor_chain(root: SyntaxNode<'_>, offset: usize) -> Vec<SyntaxNode<'_>> {
    let mut chain = vec![root];
    let mut node = root;

    while let Some(child) = child_at(node, offset) {
        chain.push(child);
        node = child;
    }

    chain
}

/// The child of `node` the cursor is in, preferring the one that most nearly owns the offset.
///
/// <para>Several children can cover one offset once boundaries count: the node the cursor is
/// inside, the node that ends there, the node that starts there, and a zero-width node standing in
/// for text not typed yet. A cursor belongs to what it is inside, then to what was just typed
/// before it, then to what comes after — which is the order an editor's own selection follows.</para>
///
/// <para>One exception: punctuation that ends at the offset yields to a name that starts there.
/// In `<Button`, the position before `B` is where an editor asks for hover on the name, and `<`
/// has nothing to say; without a space between them there is no other position for the name's
/// first character.</para>
fn child_at(node: SyntaxNode<'_>, offset: usize) -> Option<SyntaxNode<'_>> {
    let mut interior = None;
    let mut empty = None;
    let mut ends_here = None;
    let mut starts_here = None;

    for child in node.children_with_tokens() {
        let start = child.start_byte();
        let end = child.end_byte();
        if start > offset || end < offset {
            continue;
        }

        if start < offset && offset < end {
            interior = Some(child);
        } else if start == end {
            empty = Some(child);
        } else if end == offset {
            ends_here = Some(child);
        } else {
            starts_here.get_or_insert(child);
        }
    }

    if let (Some(before), Some(after)) = (ends_here, starts_here) {
        if !ends_in_word(before) && starts_with_word(after) {
            return interior.or(empty).or(starts_here);
        }
    }
    interior.or(empty).or(ends_here).or(starts_here)
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn ends_in_word(node: SyntaxNode<'_>) -> bool {
    node.text().chars().next_back().is_some_and(is_word_char)
}

fn starts_with_word(node: SyntaxNode<'_>) -> bool {
    node.text().chars().next().is_some_and(is_word_char)
}

/// Property-name, property-value, and tag-name positions inside an element's opening tag.
fn element_context(chain: &[SyntaxNode<'_>], offset: usize) -> Option<PositionContext> {
    let (element_index, element) = chain
        .iter()
        .enumerate()
        .rev()
        .find(|(_, node)| is_element(node.kind()))?;
    let tag = element_tag_name(*element)?;
    let name_node = element_name_node(*element)?;

    // The cursor is on the tag name itself.
    if name_node.start_byte() <= offset && offset <= name_node.end_byte() {
        return Some(PositionContext::ComponentTag {
            tag,
            span: name_node.span(),
        });
    }
    if offset < name_node.end_byte() {
        return None;
    }

    let below = &chain[element_index + 1..];

    // Inside `name=`: the value slot, but only where a bare name would be accepted. A quoted or
    // braced value is not a contextual-name position, so it is left to the expression rules.
    if let Some(property) = below
        .iter()
        .position(|node| node.kind() == SyntaxKind::PROPERTY_VALUE)
    {
        let property_value = below[property];
        let inside = &below[property + 1..];
        let in_value = inside
            .iter()
            .any(|node| node.kind() == SyntaxKind::RHS_EXPRESSION);

        if !in_value {
            // The cursor is on the property's own name. The name being edited is not a name
            // already supplied: counting it would offer every property except the one being
            // typed.
            let mut supplied = supplied_properties(*element);
            let property = property_value
                .child(0)
                .map(|name| name.text().trim().to_string())
                .filter(|name| !name.is_empty());
            if let Some(name) = property.as_deref() {
                supplied.remove(name);
            }
            return Some(PositionContext::PropertyName {
                tag,
                property,
                supplied,
                later_spreads: spreads_after(*element, offset),
                span: property_value.span(),
            });
        }

        let is_bare = !inside.iter().any(|node| {
            matches!(
                node.kind(),
                SyntaxKind::LITERAL
                    | SyntaxKind::SIGNED_NUMERIC_LITERAL
                    | SyntaxKind::STRING_LITERAL
                    | SyntaxKind::VALUES_BRACED_EXPRESSION
                    | SyntaxKind::ELEMENTS_BRACED_EXPRESSION
            )
        });
        let property_name = property_value
            .child(0)
            .map(|child| child.text().to_string());

        match (is_bare, property_name) {
            (true, Some(property)) => {
                // A name written in the slot is a name like any other, so it is reported with its
                // own range rather than with the cursor — design D4. An empty slot has no name
                // node under it and keeps the cursor.
                let written = inside.iter().rev().find(|node| {
                    matches!(
                        node.kind(),
                        SyntaxKind::IDENTIFIER
                            | SyntaxKind::CONTEXTUAL_NAME
                            | SyntaxKind::QUALIFIED_NAME
                    ) && !node.text().trim().is_empty()
                });
                Some(PositionContext::PropertyValue {
                    tag,
                    property,
                    name: written.map(|node| node.text().trim().to_string()),
                    span: written.map(|node| node.span()).unwrap_or_else(|| {
                        TextRange::new((offset as u32).into(), (offset as u32).into())
                    }),
                })
            }
            // A quoted or braced value is not a contextual-name position, so it is left to the
            // expression rules.
            _ => None,
        }
    } else {
        // An empty slot in the opening tag is covered by no child at all — design D4. Anything
        // else below the element is a child expression, not a property-name position.
        if below
            .iter()
            .any(|node| is_element(node.kind()) || is_expression_container(node.kind()))
        {
            return None;
        }
        if offset > element_terminator_offset(*element) {
            return None;
        }

        Some(PositionContext::PropertyName {
            tag,
            property: None,
            supplied: supplied_properties(*element),
            later_spreads: spreads_after(*element, offset),
            span: TextRange::new((offset as u32).into(), (offset as u32).into()),
        })
    }
}

/// A type annotation, written or still empty.
fn type_annotation_context(chain: &[SyntaxNode<'_>], offset: usize) -> Option<PositionContext> {
    if let Some(node) = chain
        .iter()
        .rev()
        .find(|node| node.kind() == SyntaxKind::TYPE)
    {
        // `type` is also the keyword that opens a type declaration; only the annotation node has a
        // property definition or a value definition over it.
        if chain.iter().any(|ancestor| {
            matches!(
                ancestor.kind(),
                SyntaxKind::PROPERTY_DEFINITION
                    | SyntaxKind::PARAM
                    | SyntaxKind::VALUE_DEFINITION
                    | SyntaxKind::TYPE_DEFINITION
                    | SyntaxKind::RECORD_DEFINITION
            )
        }) {
            return Some(PositionContext::TypeAnnotation {
                name: name_at(chain),
                span: node.span(),
            });
        }
    }

    // Where error recovery produced no annotation node at all — `let value:| = 1` recovers with
    // an error node in place of the annotation — the colon that introduces the annotation is
    // still a token in the tree. Reading it there rather than from the line keeps the answer
    // layout-independent: the colon counts wherever it was written. This applies only inside a
    // recovered region, whether the cursor sits in the error node or beside it in the definition
    // that holds it; a well-formed document is classified by its shape.
    let in_recovered_region = chain.iter().any(|node| node.kind() == SyntaxKind::ERROR)
        || chain.last().is_some_and(|node| node.has_error());
    if !in_recovered_region {
        return None;
    }
    let (kind, _) = last_significant_token(*chain.first()?, offset)?;
    (kind == SyntaxKind::COLON).then(|| PositionContext::TypeAnnotation {
        // Nothing has been written after the colon yet, so there is no name to be on.
        name: None,
        span: TextRange::new((offset as u32).into(), (offset as u32).into()),
    })
}

/// The plain name the innermost node spells, where it spells one.
///
/// <para>Taking the annotation node's whole text would answer `Mode+` for a cursor on `Mode`, and
/// would answer with the punctuation of a still-empty annotation. The innermost node is the name
/// the cursor is actually on, when it is on one at all.</para>
fn name_at(chain: &[SyntaxNode<'_>]) -> Option<String> {
    let text = chain.last()?.text().trim().to_string();
    let mut characters = text.chars();
    let leads = characters
        .next()
        .is_some_and(|first| first.is_alphabetic() || first == '_');
    let follows = characters.all(|next| next.is_alphanumeric() || next == '_' || next == '.');
    (leads && follows).then_some(text)
}

/// The last token of `node`'s subtree that ends at or before `offset`.
fn last_significant_token(node: SyntaxNode<'_>, offset: usize) -> Option<(SyntaxKind, TextRange)> {
    let mut best: Option<(SyntaxKind, TextRange)> = None;

    fn walk(node: SyntaxNode<'_>, offset: usize, best: &mut Option<(SyntaxKind, TextRange)>) {
        let mut children = node.children_with_tokens().peekable();
        if children.peek().is_none() {
            if node.end_byte() <= offset && node.start_byte() < node.end_byte() {
                match best {
                    Some((_, span)) if usize::from(span.end()) >= node.end_byte() => {}
                    _ => *best = Some((node.kind(), node.span())),
                }
            }
            return;
        }
        for child in children {
            if child.start_byte() > offset {
                break;
            }
            walk(child, offset, best);
        }
    }

    walk(node, offset, &mut best);
    best
}

/// The cursor on the name of a top-level declaration.
fn declaration_context(chain: &[SyntaxNode<'_>]) -> Option<PositionContext> {
    let innermost = chain.last()?;
    if !matches!(
        innermost.kind(),
        SyntaxKind::IDENTIFIER | SyntaxKind::MARKUP_IDENTIFIER
    ) {
        return None;
    }

    let (index, definition) = chain
        .iter()
        .enumerate()
        .rev()
        .find(|(_, node)| is_definition(node.kind()))?;
    // Only the name, not everything under the declaration.
    let name = definition_name_node(*definition)?;
    if !name.span().contains_range(innermost.span()) {
        return None;
    }
    // A name nested under an element inside the declaration body is not the declaration's own.
    if chain[index + 1..]
        .iter()
        .any(|node| is_expression_container(node.kind()))
    {
        return None;
    }

    Some(PositionContext::Declaration {
        name: innermost.text().to_string(),
        span: innermost.span(),
    })
}

/// The cursor on the member of a member-access expression, `x.m` or `x?.m`.
///
/// <para>The member is the identifier written directly under the access. A cursor on the receiver
/// descends through the wrapper nodes the grammar puts around an operand instead, so it is not the
/// access's own child and is left to the reference rule.</para>
fn member_access_context(chain: &[SyntaxNode<'_>]) -> Option<PositionContext> {
    let innermost = *chain.last()?;
    if innermost.kind() != SyntaxKind::IDENTIFIER {
        return None;
    }
    let parent = *chain.get(chain.len().checked_sub(2)?)?;
    if !matches!(
        parent.kind(),
        SyntaxKind::MEMBER_ACCESS_EXPRESSION | SyntaxKind::OPTIONAL_MEMBER_EXPRESSION
    ) {
        return None;
    }

    Some(PositionContext::MemberAccess {
        member: innermost.text().trim().to_string(),
        // The whole access, so that a type lookup bounded by this range can reach it — design D3.
        span: parent.span(),
    })
}

/// The cursor inside a record's key clause, past its `key` keyword.
///
/// <para>Every name a clause writes is a field of the record, so the clause is answered as a whole
/// rather than name by name: hover reads the field at the position, and completion the fields the
/// clause has not named yet.</para>
fn key_clause_context(chain: &[SyntaxNode<'_>], offset: usize) -> Option<PositionContext> {
    let Some(clause_index) = chain
        .iter()
        .rposition(|node| node.kind() == SyntaxKind::KEY_CLAUSE)
    else {
        return recovered_key_clause_context(chain, offset);
    };
    let clause = chain[clause_index];
    let definition = chain[..clause_index].last()?;
    if definition.kind() != SyntaxKind::RECORD_DEFINITION {
        return None;
    }
    let record = record_name(*definition)?;
    // The keyword is not a field, and the cursor before it is not in the clause.
    let keyword = clause
        .children_with_tokens()
        .find(|child| child.kind() == SyntaxKind::KEY_KW)?;
    if offset <= keyword.end_byte() {
        return None;
    }
    let braced = clause
        .children_with_tokens()
        .any(|child| child.text() == "{");
    // A bare `key ` being typed takes the next field's name, even on a later line, as its own, so
    // in an unbraced clause only a name the cursor is in or after is the clause's.
    let (fields, displaced): (Vec<_>, Vec<_>) = clause
        .children_with_tokens()
        .filter(|child| child.kind() == SyntaxKind::MARKUP_IDENTIFIER)
        .filter(|child| !child.text().trim().is_empty())
        .partition(|child| braced || child.start_byte() <= offset);
    let named = fields
        .iter()
        .map(|field| field.text().trim().to_string())
        .collect::<FxHashSet<_>>();
    let at = fields
        .iter()
        .find(|field| field.start_byte() <= offset && offset <= field.end_byte());
    let offset = text_size::TextSize::from(offset as u32);
    Some(PositionContext::KeyField {
        record,
        name: at.map(|field| field.text().trim().to_string()),
        named,
        displaced: displaced
            .iter()
            .map(|field| field.text().trim().to_string())
            .collect(),
        span: at.map_or(TextRange::empty(offset), |field| field.span()),
    })
}

/// The cursor in a braced key clause the parser could not read, as `key {` with no `}` yet: the
/// record body's text up to the cursor is `key {` and names, and nothing else.
fn recovered_key_clause_context(
    chain: &[SyntaxNode<'_>],
    offset: usize,
) -> Option<PositionContext> {
    let definition = chain
        .iter()
        .rev()
        .find(|node| node.kind() == SyntaxKind::RECORD_DEFINITION)?;
    let record = record_name(*definition)?;
    let open = definition
        .children_with_tokens()
        .find(|child| child.text() == "{")?;
    if offset < open.end_byte() {
        return None;
    }
    let written = definition
        .text()
        .get(open.end_byte() - definition.start_byte()..offset - definition.start_byte())?;
    let names = written
        .trim_start()
        .strip_prefix("key")?
        .trim_start()
        .strip_prefix('{')?;
    let is_name = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
    if !names.chars().all(|c| is_name(c) || c.is_whitespace()) {
        return None;
    }
    let mut named = names
        .split_whitespace()
        .map(str::to_string)
        .collect::<FxHashSet<_>>();
    // Recovery reads the keyword as a field named `key` and may swallow the field after the
    // cursor, so the fields after it are read from the text: each name followed by `:` or `?:`.
    let rest = definition.text().get(offset - definition.start_byte()..)?;
    let displaced = written_field_names(rest);
    if !displaced.iter().any(|field| field == "key") {
        named.insert("key".to_string());
    }
    let typed = names.len() - names.trim_end_matches(is_name).len();
    let name = (typed > 0).then(|| names[names.len() - typed..].to_string());
    Some(PositionContext::KeyField {
        record,
        name,
        named,
        displaced,
        span: TextRange::new(
            text_size::TextSize::from((offset - typed) as u32),
            text_size::TextSize::from(offset as u32),
        ),
    })
}

/// The names `text` declares as fields: each name followed by `:` or `?:`.
fn written_field_names(text: &str) -> Vec<String> {
    let is_name = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
    let mut names = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(is_name) {
        let after = &rest[start..];
        let end = after.find(|c: char| !is_name(c)).unwrap_or(after.len());
        let next = after[end..].trim_start();
        if next.starts_with(':') || next.starts_with("?:") {
            names.push(after[..end].to_string());
        }
        rest = &after[end..];
    }
    names
}

/// The name a record declares, where it has one.
fn record_name(definition: SyntaxNode<'_>) -> Option<String> {
    let record = definition_name_node(definition)?.text().trim().to_string();
    (!record.is_empty()).then_some(record)
}

/// The cursor on the name of a declaration written inside another declaration.
fn local_declaration_context(chain: &[SyntaxNode<'_>]) -> Option<PositionContext> {
    let innermost = *chain.last()?;
    if !matches!(
        innermost.kind(),
        SyntaxKind::IDENTIFIER | SyntaxKind::MARKUP_IDENTIFIER
    ) {
        return None;
    }

    let (definition_index, definition) = chain
        .iter()
        .enumerate()
        .rev()
        .find(|(_, node)| is_definition(node.kind()))?;
    let owner = definition_name_node(*definition)?.text().trim().to_string();
    if owner.is_empty() {
        return None;
    }
    let below = &chain[definition_index + 1..];

    // A name inside the declaration's body is a use, not a declaration site.
    if below
        .iter()
        .any(|node| is_element(node.kind()) || is_expression_container(node.kind()))
    {
        return None;
    }

    let case = below
        .iter()
        .find(|node| node.kind() == SyntaxKind::UNION_CASE)
        .and_then(union_case_name);

    // A property definition names one thing wherever it is written; which thing depends on what it
    // is written in. Only its own name node is that thing: a bare name written as its default
    // value is a value, and belongs to the rules that answer for one.
    if let Some(property) = below
        .iter()
        .find(|node| node.kind() == SyntaxKind::PROPERTY_DEFINITION)
    {
        if !property
            .child(0)
            .is_some_and(|name| name.span() == innermost.span())
        {
            return None;
        }
        // `Name:type` declares a type parameter wherever it is accepted, so it is that rather
        // than whatever the enclosing declaration's value-level list is called.
        let kind = if property_definition_is_type_parameter(property) {
            LocalDeclarationKind::TypeParameter
        } else {
            match (definition.kind(), case) {
                (SyntaxKind::RECORD_DEFINITION, _) => LocalDeclarationKind::RecordField,
                (SyntaxKind::UNION_DEFINITION, Some(case)) => {
                    LocalDeclarationKind::UnionPayloadField { case }
                }
                (SyntaxKind::UNION_DEFINITION, None) => return None,
                _ => LocalDeclarationKind::Parameter,
            }
        };
        return Some(PositionContext::LocalDeclaration {
            kind,
            name: innermost.text().trim().to_string(),
            owner,
            span: innermost.span(),
        });
    }

    // The case's own name, which is the identifier the case node spells directly.
    if definition.kind() == SyntaxKind::UNION_DEFINITION && case.is_some() {
        return Some(PositionContext::LocalDeclaration {
            kind: LocalDeclarationKind::UnionCase,
            name: innermost.text().trim().to_string(),
            owner,
            span: innermost.span(),
        });
    }

    None
}

/// The name one union case declares, which is the first identifier written under it.
fn union_case_name(case: &SyntaxNode<'_>) -> Option<String> {
    case.children_with_tokens()
        .find(|child| {
            matches!(
                child.kind(),
                SyntaxKind::IDENTIFIER | SyntaxKind::MARKUP_IDENTIFIER
            )
        })
        .map(|child| child.text().trim().to_string())
        .filter(|name| !name.is_empty())
}

/// The cursor on a name written in expression position.
fn name_context(chain: &[SyntaxNode<'_>]) -> Option<PositionContext> {
    let innermost = chain.last()?;
    matches!(
        innermost.kind(),
        SyntaxKind::IDENTIFIER
            | SyntaxKind::MARKUP_IDENTIFIER
            | SyntaxKind::QUALIFIED_NAME
            | SyntaxKind::QUALIFIED_MARKUP_NAME
            | SyntaxKind::CONTEXTUAL_NAME
    )
    .then(|| PositionContext::Reference {
        name: innermost.text().to_string(),
        span: innermost.span(),
    })
}

/// Every property the opening tag already supplies, read from the whole tag rather than from one
/// line of it.
fn supplied_properties(element: SyntaxNode<'_>) -> FxHashSet<String> {
    let mut supplied = FxHashSet::default();
    for list in element
        .children()
        .filter(|child| child.kind() == SyntaxKind::PROPERTY_LIST)
    {
        collect_supplied(list, &mut supplied);
    }
    supplied
}

/// The spreads of an opening tag that start at `offset` or after it, outside its fragments.
fn spreads_after(element: SyntaxNode<'_>, offset: usize) -> Vec<TextRange> {
    element
        .children()
        .filter(|child| child.kind() == SyntaxKind::PROPERTY_LIST)
        .flat_map(|list| list.children())
        .filter(|entry| entry.kind() == SyntaxKind::PROPERTY_SPREAD && entry.start_byte() >= offset)
        .map(|entry| entry.span())
        .collect()
}

fn collect_supplied(node: SyntaxNode<'_>, supplied: &mut FxHashSet<String>) {
    for child in node.children() {
        match child.kind() {
            SyntaxKind::PROPERTY_VALUE | SyntaxKind::PROPERTY => {
                if let Some(name) = child.child(0) {
                    let text = name.text().trim();
                    if !text.is_empty() {
                        supplied.insert(text.to_string());
                    }
                }
            }
            // A property supplied inside a conditional is still supplied.
            _ => collect_supplied(child, supplied),
        }
    }
}

pub(crate) fn element_name_node(element: SyntaxNode<'_>) -> Option<SyntaxNode<'_>> {
    element
        .child_by_field("name")
        .or_else(|| {
            element
                .child_by_field("open_tag")
                .and_then(|tag| tag.child_by_field("name"))
        })
        .or_else(|| {
            element
                .children()
                .find(|child| child.kind() == SyntaxKind::ELEMENT_NAME)
        })
}

fn element_tag_name(element: SyntaxNode<'_>) -> Option<String> {
    let name = element_name_node(element)?.text().trim().to_string();
    (!name.is_empty()).then_some(name)
}

/// Where the opening tag stops accepting properties.
///
/// <para>An unterminated tag has no terminator token, and the cursor is inside the tag wherever it
/// is, so the element's own end stands in.</para>
fn element_terminator_offset(element: SyntaxNode<'_>) -> usize {
    element
        .children_with_tokens()
        .find(|child| matches!(child.kind(), SyntaxKind::SLASH | SyntaxKind::GT))
        .map(|child| child.start_byte())
        .unwrap_or_else(|| element.end_byte())
}

/// The span of the whole literal the cursor is on, `-` included, or `None` where it is on no
/// literal.
///
/// <para>A literal is one expression however many tokens spell it, so the whole literal is what the
/// cursor is on. Reporting the innermost token instead would leave `-42` unanswerable: lowering
/// folds `-` into the literal and records the span of the written form, and a bound of `42`
/// excludes `-42`.</para>
///
/// <para>The fold does not depend on how `-42` parsed, so neither can this. Unbraced it is one
/// `signed_numeric_literal`; braced or nested it is a prefix `-` over `42`, and the cursor may be
/// on the sign rather than in the digits. The chain runs root to innermost, so the first node that
/// spells the literal and nothing else is the widest spelling of it.</para>
fn literal_span(chain: &[SyntaxNode<'_>]) -> Option<TextRange> {
    chain
        .iter()
        .find(|node| spans_a_literal(**node))
        .map(|node| node.span())
}

/// The span of the empty value `{}` where the cursor is on one of its braces.
///
/// <para>The braces of `{}` are the whole expression: there is no item between them the cursor
/// could be on instead, so a cursor on either brace is on the value. A brace of a braced value
/// that holds items is punctuation around them, and a cursor on it stays on the punctuation.</para>
///
/// <para>A comment between the braces is not an item, so `{ /* none */ }` is the empty value too.
/// The `{}` pattern of a match arm is the same value, matched rather than written.</para>
fn empty_value_span(chain: &[SyntaxNode<'_>]) -> Option<TextRange> {
    let braced = chain.iter().rev().find(|node| {
        matches!(
            node.kind(),
            SyntaxKind::VALUES_BRACED_EXPRESSION
                | SyntaxKind::ELEMENTS_BRACED_EXPRESSION
                | SyntaxKind::PATTERN
        )
    })?;
    // `children` leaves comments out, so a brace holding only a comment has none.
    let is_empty =
        braced.text().trim_start().starts_with('{') && braced.children().next().is_none();
    is_empty.then(|| braced.span())
}

/// True where `node` spells one literal and nothing besides, a folded `-` included.
fn spans_a_literal(node: SyntaxNode<'_>) -> bool {
    is_literal(node.kind())
        || negates_a_literal(node)
        // The grammar wraps an operand in nodes that spell nothing of their own —
        // `value_expression`, `value_list_item_expression`, `rhs_expression`. Each spans exactly
        // what it wraps, which is what tells it from a node that adds something of its own.
        || node
            .children()
            .any(|child| child.span() == node.span() && spans_a_literal(child))
}

/// True for a prefix `-` applied to a literal, which lowering folds into the literal itself.
///
/// Recursive because the fold is: `- -42` folds twice, onto one literal spanning both signs.
fn negates_a_literal(node: SyntaxNode<'_>) -> bool {
    node.kind() == SyntaxKind::PREFIX_UNARY_EXPRESSION
        && node
            .children_with_tokens()
            .any(|child| child.kind() == SyntaxKind::MINUS)
        && node.children().any(spans_a_literal)
}

/// The kinds that spell one literal value.
///
/// <para>Only the kinds `grammar.js` actually produces. `unit_literal` is one it produces and this
/// is not: `()` lowers to no literal expression, so widening to it would bound a lookup that finds
/// nothing.</para>
fn is_literal(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::LITERAL
            | SyntaxKind::STRING_LITERAL
            | SyntaxKind::INT_LITERAL
            | SyntaxKind::REAL_LITERAL
            | SyntaxKind::HEX_LITERAL
            | SyntaxKind::BOOL_LITERAL
            | SyntaxKind::SIGNED_NUMERIC_LITERAL
            | SyntaxKind::SUFFIXED_LITERAL
    )
}

pub(crate) fn is_element(kind: SyntaxKind) -> bool {
    matches!(kind, SyntaxKind::ELEMENT | SyntaxKind::SELF_CLOSING_ELEMENT)
}

fn is_definition(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::FUNCTION_DEFINITION
            | SyntaxKind::VALUE_DEFINITION
            | SyntaxKind::TYPE_DEFINITION
            | SyntaxKind::RECORD_DEFINITION
            | SyntaxKind::ACTION_DEFINITION
            | SyntaxKind::UNION_DEFINITION
            | SyntaxKind::COMPONENT_DEFINITION
    )
}

/// The name a declaration declares, as the declaration's own signature spells it.
fn definition_name_node(definition: SyntaxNode<'_>) -> Option<SyntaxNode<'_>> {
    definition
        .child_by_field("name")
        .or_else(|| {
            definition
                .child_by_field("signature")
                .and_then(|signature| {
                    signature.child_by_field("name").or_else(|| {
                        signature
                            .children()
                            .find(|child| child.kind() == SyntaxKind::ELEMENT_NAME)
                    })
                })
        })
        .or_else(|| {
            definition.children().find(|child| {
                matches!(
                    child.kind(),
                    SyntaxKind::IDENTIFIER | SyntaxKind::ELEMENT_NAME
                )
            })
        })
}

fn is_expression_container(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::RHS_EXPRESSION
            | SyntaxKind::VALUE_EXPRESSION
            | SyntaxKind::VALUE_LIST_ITEM_EXPRESSION
            | SyntaxKind::VALUES_BRACED_EXPRESSION
            | SyntaxKind::ELEMENTS_BRACED_EXPRESSION
            | SyntaxKind::ELEMENTS_EXPRESSION
            | SyntaxKind::BINARY_EXPRESSION
            | SyntaxKind::IDENTIFIER_EXPRESSION
            | SyntaxKind::MEMBER_ACCESS_EXPRESSION
            | SyntaxKind::OPTIONAL_MEMBER_EXPRESSION
            | SyntaxKind::EXISTS_EXPRESSION
            | SyntaxKind::LITERAL
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use nx_syntax::parse_str;

    /// Resolves the context at the `⟨cursor⟩` marker in a fixture.
    fn context_at(source: &str) -> PositionContext {
        let offset = source
            .find("⟨cursor⟩")
            .expect("fixture has a cursor marker");
        let stripped = format!(
            "{}{}",
            &source[..offset],
            &source[offset + "⟨cursor⟩".len()..]
        );
        let tree = parse_str(&stripped, "t.nx").tree.expect("tree");
        resolve(&tree, offset)
    }

    /// The braces of `{}` are the value, so a cursor on either one is on the value: the span is
    /// the whole `{}`, not the one brace, which no expression spans.
    #[test]
    fn a_cursor_on_a_brace_of_the_empty_value_resolves_to_the_whole_value() {
        for fixture in [
            "let value:string? = ⟨cursor⟩{}\n",
            "let value:string? = {⟨cursor⟩}\n",
            "let value:string? = {}⟨cursor⟩\n",
        ] {
            let context = context_at(fixture);

            assert_eq!(
                context,
                PositionContext::Expression {
                    span: TextRange::new(20.into(), 22.into()),
                },
                "for: {fixture:?}"
            );
        }

        // A comment between the braces is not an item.
        let context = context_at("let value:string? = {⟨cursor⟩ /* none */ }\n");
        assert_eq!(
            context,
            PositionContext::Expression {
                span: TextRange::new(20.into(), 34.into()),
            }
        );

        // The `{}` pattern is the empty value too.
        let source = "let f(x:int?): int = { if x is { ⟨cursor⟩{} => 0 else => 1 } }\n";
        let pattern_start = source.find("⟨cursor⟩").unwrap();
        let context = context_at(source);
        assert_eq!(
            context,
            PositionContext::Expression {
                span: TextRange::new(
                    (pattern_start as u32).into(),
                    (pattern_start as u32 + 2).into()
                ),
            }
        );

        // A brace around items is punctuation, and stays the cursor's own position.
        let context = context_at("let value:string+ = {⟨cursor⟩\"a\"}\n");
        assert_eq!(
            context,
            PositionContext::Expression {
                span: TextRange::new(20.into(), 21.into()),
            }
        );
    }

    #[test]
    fn a_cursor_in_a_property_value_resolves_to_that_property() {
        let context = context_at("<Panel\n  mode=⟨cursor⟩\n/>\n");

        assert_eq!(
            context,
            PositionContext::PropertyValue {
                tag: "Panel".to_string(),
                property: "mode".to_string(),
                name: None,
                span: TextRange::new(14.into(), 14.into()),
            }
        );
    }

    #[test]
    fn a_cursor_on_a_property_name_resolves_to_a_property_name() {
        let PositionContext::PropertyName { tag, .. } =
            context_at("<Panel\n  mo⟨cursor⟩de=\"a\"\n/>\n")
        else {
            panic!("expected a property-name context");
        };

        assert_eq!(tag, "Panel");
    }

    #[test]
    fn a_cursor_in_a_type_annotation_resolves_to_a_type_annotation() {
        assert!(matches!(
            context_at("let <Panel\n  title:string\n  mode:⟨cursor⟩\n/> = <div />\n"),
            PositionContext::TypeAnnotation { .. }
        ));
    }

    #[test]
    fn a_cursor_on_a_name_in_a_body_resolves_to_a_reference() {
        let PositionContext::Reference { name, .. } =
            context_at("let add(count:int) = { co⟨cursor⟩unt + 1 }\n")
        else {
            panic!("expected a reference context");
        };

        assert_eq!(name, "count");
    }

    #[test]
    fn a_cursor_on_a_declaration_name_resolves_to_a_declaration() {
        let PositionContext::Declaration { name, .. } =
            context_at("let ad⟨cursor⟩d(count:int) = 1\n")
        else {
            panic!("expected a declaration context");
        };

        assert_eq!(name, "add");
    }

    #[test]
    fn a_cursor_on_a_tag_name_resolves_to_a_component_tag() {
        let PositionContext::ComponentTag { tag, .. } = context_at("<Pa⟨cursor⟩nel />\n")
        else {
            panic!("expected a component-tag context");
        };

        assert_eq!(tag, "Panel");
    }

    /// Design D4: the empty slot is covered by no child of the element, so a resolver that stopped
    /// at the innermost node would answer `element` and offer nothing.
    #[test]
    fn an_empty_slot_on_its_own_line_resolves_to_a_property_name() {
        let PositionContext::PropertyName { tag, supplied, .. } =
            context_at("<Panel\n  mode=\"a\"\n  ⟨cursor⟩\n/>\n")
        else {
            panic!("expected a property-name context");
        };

        assert_eq!(tag, "Panel");
        assert!(supplied.contains("mode"), "got: {supplied:?}");
    }

    /// Supplied properties come from the whole opening tag, not from the cursor's own line.
    #[test]
    fn supplied_properties_are_read_across_the_whole_opening_tag() {
        let PositionContext::PropertyName { supplied, .. } =
            context_at("<Panel\n  mode=\"a\"\n  ⟨cursor⟩\n  title=\"b\"\n/>\n")
        else {
            panic!("expected a property-name context");
        };

        assert!(supplied.contains("mode"), "got: {supplied:?}");
        assert!(supplied.contains("title"), "got: {supplied:?}");
    }

    /// Design D3: the member is the access's own child, and the receiver is not.
    #[test]
    fn a_cursor_on_a_member_resolves_to_a_member_access() {
        let PositionContext::MemberAccess { member, span } =
            context_at("type U = { name:string }\nlet f(u:U) = { u.na⟨cursor⟩me }\n")
        else {
            panic!("expected a member-access context");
        };

        assert_eq!(member, "name");
        // The whole access, not the member identifier: a lookup bounded by the identifier's own
        // range could not contain the access it belongs to.
        assert_eq!(span, TextRange::new(40.into(), 46.into()));
    }

    #[test]
    fn a_cursor_on_the_member_of_an_optional_member_access_resolves_to_a_member_access() {
        let source = "type U = { name:string }\nlet f(u:U?) = { u?.na⟨cursor⟩me }\n";
        let access_start = source.find("u?.").unwrap() as u32;
        let PositionContext::MemberAccess { member, span } = context_at(source) else {
            panic!("expected a member-access context");
        };

        assert_eq!(member, "name");
        assert_eq!(
            span,
            TextRange::new(access_start.into(), (access_start + 7).into())
        );
    }

    /// A cursor on the operand of a presence test is still an expression position.
    #[test]
    fn a_cursor_inside_a_presence_test_resolves_to_an_expression() {
        let context = context_at("let f(u:int?): boolean = { (u + 1)⟨cursor⟩? }\n");
        assert!(
            matches!(context, PositionContext::Expression { .. }),
            "got: {context:?}"
        );
    }

    #[test]
    fn a_cursor_on_the_receiver_still_resolves_to_a_reference() {
        let PositionContext::Reference { name, .. } =
            context_at("type U = { name:string }\nlet f(u:U) = { u⟨cursor⟩.name }\n")
        else {
            panic!("expected a reference context");
        };

        assert_eq!(name, "u");
    }

    #[test]
    fn a_cursor_on_a_function_parameter_resolves_to_a_local_declaration() {
        assert_eq!(
            context_at("let add(cou⟨cursor⟩nt:int): int = 1\n"),
            PositionContext::LocalDeclaration {
                kind: LocalDeclarationKind::Parameter,
                name: "count".to_string(),
                owner: "add".to_string(),
                span: TextRange::new(8.into(), 13.into()),
            }
        );
    }

    #[test]
    fn a_cursor_on_an_element_style_parameter_resolves_to_a_local_declaration() {
        let PositionContext::LocalDeclaration {
            kind, name, owner, ..
        } = context_at("let <Panel tit⟨cursor⟩le:string /> = <div />\n")
        else {
            panic!("expected a local-declaration context");
        };

        assert_eq!(kind, LocalDeclarationKind::Parameter);
        assert_eq!(name, "title");
        assert_eq!(owner, "Panel");
    }

    #[test]
    fn a_cursor_on_a_record_field_resolves_to_a_local_declaration() {
        let PositionContext::LocalDeclaration {
            kind, name, owner, ..
        } = context_at("type R = { na⟨cursor⟩me:string }\n")
        else {
            panic!("expected a local-declaration context");
        };

        assert_eq!(kind, LocalDeclarationKind::RecordField);
        assert_eq!(name, "name");
        assert_eq!(owner, "R");
    }

    #[test]
    fn a_cursor_on_a_union_case_resolves_to_a_local_declaration() {
        let PositionContext::LocalDeclaration {
            kind, name, owner, ..
        } = context_at("type Role = admin | gu⟨cursor⟩est\n")
        else {
            panic!("expected a local-declaration context");
        };

        assert_eq!(kind, LocalDeclarationKind::UnionCase);
        assert_eq!(name, "guest");
        assert_eq!(owner, "Role");
    }

    #[test]
    fn a_cursor_on_a_union_payload_field_resolves_to_a_local_declaration() {
        let PositionContext::LocalDeclaration {
            kind, name, owner, ..
        } = context_at("type S =\n  | failed { mess⟨cursor⟩age:string }\n")
        else {
            panic!("expected a local-declaration context");
        };

        assert_eq!(
            kind,
            LocalDeclarationKind::UnionPayloadField {
                case: "failed".to_string()
            }
        );
        assert_eq!(name, "message");
        assert_eq!(owner, "S");
    }

    /// Design D4: a name written in a value slot is reported with its own range, and only an empty
    /// slot reports no name.
    #[test]
    fn a_written_bare_property_value_reports_the_name_and_its_span() {
        let PositionContext::PropertyValue {
            property,
            name,
            span,
            ..
        } = context_at("<Card role=ad⟨cursor⟩min />\n")
        else {
            panic!("expected a property-value context");
        };

        assert_eq!(property, "role");
        assert_eq!(name.as_deref(), Some("admin"));
        assert_eq!(span, TextRange::new(11.into(), 16.into()));
    }

    #[test]
    fn a_position_in_open_text_resolves_to_nothing() {
        assert_eq!(context_at("⟨cursor⟩\n"), PositionContext::Unresolved);
    }
}
