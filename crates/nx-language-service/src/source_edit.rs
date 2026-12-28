//! Source edits: what a reader meant, by node, turned into text edits.
//!
//! <para>A viewer that edits a document says which node it means and what it wants there: a
//! string, a number, a boolean or a union case for a value, a line of text for a run of content, or
//! the removal of a property. This module turns that into the smallest text edit that says the same
//! thing, so the rules of NX syntax (quoting, escapes, entities, braces, a property's own line) live
//! beside the parser and not in every viewer.</para>
//!
//! <para>The shape is unstable: it is published for the viewer to build on, and a later change
//! commits to it.</para>

use crate::source_tree::{
    SourceDeclarationKind, SourceFlag, SourceNode, SourceProperty, SourceRole, SourceTree,
};
use crate::{DocumentUri, EditorRange, LineIndex, SnapshotError, WorkspaceSnapshot};
use nx_syntax::{is_unit_name, parse_str, split_suffixed_literal, SyntaxKind, SyntaxNode};
use serde::{Deserialize, Serialize};
use text_size::{TextRange as ByteTextRange, TextSize};

/// One edit a reader asks for, aimed at one node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SourceEdit {
    /// Set a literal or a bare union case that is a whole value.
    SetValue {
        /// The new value.
        value: SourceEditValue,
    },
    /// Set a run of text content written on one line.
    SetText {
        /// The new text, one line, as it should read once parsed.
        text: String,
    },
    /// Remove an attribute, or an element that is an item of a list with the comments above it.
    Remove,
    /// Add a property an element does not write, as an attribute in the element's layout.
    AddProperty {
        /// The property's name.
        name: String,
        /// Its value.
        value: SourceEditValue,
    },
    /// Move an element that is an item of a list to another position in that list.
    Move {
        /// The position the item takes once moved, counted as the list's keys count its items.
        to: usize,
    },
}

/// A value to write, by kind; the service decides its spelling.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SourceEditValue {
    /// A string, written as a quoted string literal.
    String {
        /// The string's content, unescaped.
        value: String,
    },
    /// A typed hexadecimal color literal.
    Color {
        /// Hexadecimal source spelling, including the hash.
        text: String,
    },
    /// A number, written as given when it is an NX numeric literal.
    Number {
        /// The number as the reader typed it, such as `12.5` or `-3`.
        text: String,
    },
    /// A boolean.
    Boolean {
        /// The value.
        value: bool,
    },
    /// A union case, written as its bare name.
    Case {
        /// The case's name.
        name: String,
    },
    /// A name: a reference or a member access on one, such as `env.space.md`, written in braces
    /// where a bare name would read as a case.
    Name {
        /// The name, its parts joined by `.`.
        name: String,
    },
}

/// One replacement in a document's text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextEdit {
    /// The range replaced, in the document as the request carried it.
    pub range: EditorRange,
    /// What replaces it.
    pub new_text: String,
}

/// Why an edit was not made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceEditRefusal {
    /// The document's source tree holds no node with the key.
    UnknownNode,
    /// The node is not a target the edit takes.
    NotEditable,
    /// The value cannot be spelled.
    InvalidValue,
}

/// The answer to a source edit: the text edits, or why there are none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceEditAnswer {
    /// The edits that make the change. Each range is in the document as sent, and no two
    /// overlap, so a host applies them together, as an editor applies a batch of edits.
    pub edits: Vec<TextEdit>,
    /// Why the edit was not made, when it was not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<SourceEditRefusal>,
}

impl SourceEditAnswer {
    fn refused(reason: SourceEditRefusal) -> Self {
        Self {
            edits: Vec::new(),
            refused: Some(reason),
        }
    }
}

impl WorkspaceSnapshot {
    /// Answers the text edits that make `edit` at the node `key` of the document at `uri`.
    ///
    /// <para>The key is resolved against the source tree of the document as the snapshot holds it,
    /// so a key from an older tree still finds its node when nothing around it moved. What cannot
    /// be done is refused in the answer rather than failed.</para>
    pub fn source_edit(
        &self,
        uri: &DocumentUri,
        key: &str,
        edit: &SourceEdit,
    ) -> Result<SourceEditAnswer, SnapshotError> {
        let document = self
            .document(uri)
            .ok_or_else(|| SnapshotError::UnknownDocument(uri.to_string()))?;
        let tree = self.source_tree(uri)?;
        let case_in_braces = |place: CasePlace, case: &str| match place {
            CasePlace::InPlaceOf(span) => self.case_in_braces(uri, span, case),
            CasePlace::Added(at, before) => self.case_added_in_braces(uri, at, before, case),
        };
        Ok(edit_tree(
            document.source(),
            &tree,
            key,
            edit,
            &case_in_braces,
        ))
    }
}

/// Where a case is to be written in braces.
#[derive(Debug, Clone, Copy)]
enum CasePlace {
    /// In place of the bare case at the range.
    InPlaceOf(ByteTextRange),
    /// At the offset, where nothing is written yet, after the text that separates it.
    Added(usize, &'static str),
}

/// Writes a case at a place in braces, or `None` where it has no name.
type CaseInBraces<'a> = &'a dyn Fn(CasePlace, &str) -> Option<String>;

/// Answers `edit` at `key` over a document's text and its source tree.
fn edit_tree(
    source: &str,
    tree: &SourceTree,
    key: &str,
    edit: &SourceEdit,
    case_in_braces: CaseInBraces<'_>,
) -> SourceEditAnswer {
    let Some(at) = tree.nodes.iter().position(|node| node.key == key) else {
        return SourceEditAnswer::refused(SourceEditRefusal::UnknownNode);
    };
    let result = match edit {
        // A color on a color written as a constructor call or a color element edits its channels.
        SourceEdit::SetValue {
            value: SourceEditValue::Color { text },
        } if tree.nodes[at].role == SourceRole::Call
            || (tree.nodes[at].role == SourceRole::Element
                && (tree.nodes[at].color.is_some() || is_color_element(tree, at))) =>
        {
            set_constructor_color(source, tree, at, text)
        }
        SourceEdit::SetValue { value } => {
            set_value(source, tree, at, value, case_in_braces).map(Vec::from_iter)
        }
        SourceEdit::SetText { text } => set_text(source, tree, at, text).map(Vec::from_iter),
        SourceEdit::Remove => remove(source, tree, at),
        SourceEdit::AddProperty { name, value } => {
            let node = &tree.nodes[at];
            if node.role == SourceRole::Element && node.flags.contains(&SourceFlag::Positional) {
                add_positional(source, tree, at, name, value, case_in_braces)
            } else {
                add_property(source, tree, at, name, value)
            }
            .map(Vec::from_iter)
        }
        SourceEdit::Move { to } => move_item(source, tree, at, *to),
    };
    match result {
        Ok(mut replacements) => {
            // A replacement that writes what is there already changes nothing.
            replacements.retain(|(start, end, new_text)| {
                source.get(*start..*end) != Some(new_text.as_str())
            });
            replacements.sort_by_key(|(start, end, _)| (*start, *end));
            // Edits that, made together, leave the text as it is (as when an item moves past one
            // just like it) change nothing either.
            if !replacements.is_empty() && applied(source, &replacements) == source {
                replacements.clear();
            }
            let index = LineIndex::new(source);
            let edits = replacements
                .into_iter()
                .map(|(start, end, new_text)| TextEdit {
                    range: index.range_from_bytes(ByteTextRange::new(
                        TextSize::from(start as u32),
                        TextSize::from(end as u32),
                    )),
                    new_text,
                })
                .collect();
            SourceEditAnswer {
                edits,
                refused: None,
            }
        }
        Err(reason) => SourceEditAnswer::refused(reason),
    }
}

/// The text once the replacements, sorted and not overlapping, are made.
fn applied(source: &str, replacements: &[(usize, usize, String)]) -> String {
    let mut text = String::with_capacity(source.len());
    let mut from = 0;
    for (start, end, new_text) in replacements {
        text.push_str(&source[from..*start]);
        text.push_str(new_text);
        from = *end;
    }
    text.push_str(&source[from..]);
    text
}

/// A replacement of the bytes `start..end`, or nothing to do.
type Replacement = Result<Option<(usize, usize, String)>, SourceEditRefusal>;

/// Replacements of bytes in the document as sent, none overlapping, in any order.
type Replacements = Result<Vec<(usize, usize, String)>, SourceEditRefusal>;

fn byte_span(node: &SourceNode) -> (usize, usize) {
    (node.range.start_byte as usize, node.range.end_byte as usize)
}

fn parent<'t>(tree: &'t SourceTree, node: &SourceNode) -> Option<&'t SourceNode> {
    node.parent
        .and_then(|parent| tree.nodes.get(parent as usize))
}

/// Whether the node at `at` is a whole value: an attribute's value, the value of a `let` without
/// parameters, or an item of a braced sequence that is itself a whole value.
pub(crate) fn is_whole_value(tree: &SourceTree, at: usize) -> bool {
    let node = &tree.nodes[at];
    let Some(owner) = parent(tree, node) else {
        return false;
    };
    match owner.role {
        SourceRole::Attribute => node.key == format!("{}.value", owner.key),
        SourceRole::Declaration => {
            let owner_index = node.parent.expect("a node with a parent") as usize;
            node.key == format!("{}.value", owner.key)
                && !tree.nodes.iter().any(|sibling| {
                    sibling.parent == Some(owner_index as u32)
                        && sibling.role == SourceRole::Parameter
                })
        }
        SourceRole::Sequence => {
            let owner_index = node.parent.expect("a node with a parent") as usize;
            node.key.starts_with(&format!("{}[", owner.key)) && is_whole_value(tree, owner_index)
        }
        _ => false,
    }
}

/// Whether the node at `at` is a name: a reference, or a member access whose innermost object is a
/// reference, with nothing else in it.
fn is_name(tree: &SourceTree, at: usize) -> bool {
    let node = &tree.nodes[at];
    match node.role {
        SourceRole::Reference => true,
        SourceRole::Member => {
            let children = tree
                .nodes
                .iter()
                .enumerate()
                .filter(|(_, child)| child.parent == Some(at as u32))
                .map(|(index, _)| index)
                .collect::<Vec<_>>();
            matches!(children.as_slice(), [object] if tree.nodes[*object].key == format!("{}.object", node.key) && is_name(tree, *object))
        }
        _ => false,
    }
}

/// Whether the value at `at` stands where an unbraced one does: after a property's or a `let`'s `=`,
/// or in a construction by position that stands there. An item of a sequence does not.
fn is_unbraced_place(tree: &SourceTree, at: usize) -> bool {
    let Some(owner) = tree.nodes[at].parent.map(|owner| owner as usize) else {
        return false;
    };
    match tree.nodes[owner].role {
        SourceRole::Declaration => true,
        SourceRole::Attribute if tree.nodes[owner].flags.contains(&SourceFlag::Positional) => {
            let construction = tree.nodes[owner].parent.expect("a value's construction") as usize;
            !tree.nodes[construction].flags.contains(&SourceFlag::Braced)
                && is_unbraced_place(tree, construction)
        }
        SourceRole::Attribute => true,
        _ => false,
    }
}

/// The braces written around the single value at `start..end`, as the bytes of the `{` and the
/// byte after the `}`, when only blank space is between them and it.
fn enclosing_braces(source: &str, start: usize, end: usize) -> Option<(usize, usize)> {
    let before = source[..start].trim_end();
    let after = source[end..].trim_start();
    if !before.ends_with('{') || !after.starts_with('}') {
        return None;
    }
    let open = before.len() - 1;
    let close = source.len() - after.len() + 1;
    Some((open, close))
}

fn set_value(
    source: &str,
    tree: &SourceTree,
    at: usize,
    value: &SourceEditValue,
    case_in_braces: CaseInBraces<'_>,
) -> Replacement {
    let node = &tree.nodes[at];
    if !is_whole_value(tree, at) {
        return Err(SourceEditRefusal::NotEditable);
    }
    let (start, end) = byte_span(node);
    // A literal's range is its own token; braces written around it stay where they are. A string
    // literal's span is checked so that nothing but the token is replaced.
    let Some(written) = source.get(start..end) else {
        return Err(SourceEditRefusal::NotEditable);
    };
    let braced = node.flags.contains(&SourceFlag::Braced);
    let place_unbraced = is_unbraced_place(tree, at);
    let unbraced = place_unbraced && !braced;
    // A minus sign reads as an operator in braces and in a sequence, except where a comma or a
    // parenthesis comes before it.
    let positional =
        parent(tree, node).is_some_and(|owner| owner.flags.contains(&SourceFlag::Positional));
    let takes_sign = unbraced || (positional && !braced);
    let is_name_value = matches!(value, SourceEditValue::Name { .. });
    // A name is written in braces where a bare name would read as a case.
    let spelled = |text: String| {
        if is_name_value && unbraced {
            format!("{{{text}}}")
        } else {
            text
        }
    };

    match node.role {
        SourceRole::Literal | SourceRole::Case => {}
        // A name, an element, or a color constructor call is replaced whole.
        SourceRole::Reference | SourceRole::Member | SourceRole::Element | SourceRole::Call => {
            let replaceable = match node.role {
                SourceRole::Call => node.color.is_some() || node.color_error.is_some(),
                SourceRole::Element => true,
                _ => is_name(tree, at),
            };
            if !replaceable {
                return Err(SourceEditRefusal::NotEditable);
            }
            if node.role == SourceRole::Call && !is_name_value {
                return Err(SourceEditRefusal::InvalidValue);
            }
            let text = spell_value(value)?;
            if is_name_value {
                return Ok(Some((start, end, spelled(text))));
            }
            // Any other value is written as at the place: braces around a name or an element at
            // an attribute or a `let` go, so `padding={env.space.md}` set to 12 reads `padding=12`.
            if place_unbraced {
                if braced {
                    let Some((open, close)) = enclosing_braces(source, start, end) else {
                        return Err(SourceEditRefusal::NotEditable);
                    };
                    return Ok(Some((open, close, text)));
                }
                return Ok(Some((start, end, text)));
            }
            // In a sequence, a minus reads as an operator and a bare name as a reference.
            let signed = matches!(value, SourceEditValue::Number { text } if text.starts_with('-'));
            if (signed && !takes_sign) || matches!(value, SourceEditValue::Case { .. }) {
                return Err(SourceEditRefusal::InvalidValue);
            }
            return Ok(Some((start, end, text)));
        }
        _ => return Err(SourceEditRefusal::NotEditable),
    }

    if !is_name_value && written.starts_with('#') != matches!(value, SourceEditValue::Color { .. })
    {
        return Err(SourceEditRefusal::InvalidValue);
    }
    let text = spell_value(value)?;
    if is_name_value {
        return Ok(Some((start, end, spelled(text))));
    }
    // A case written qualified, `{ Status.open }`, keeps its qualifier.
    if node.role == SourceRole::Case {
        if let Some(dot) = written.rfind('.') {
            if !matches!(value, SourceEditValue::Case { .. }) {
                return Err(SourceEditRefusal::InvalidValue);
            }
            return Ok(Some((start + dot + 1, end, text)));
        }
    }
    // In braces a bare name is a value's before it is a case.
    if let (SourceRole::Case, false, SourceEditValue::Case { name }) = (node.role, unbraced, value)
    {
        let span = ByteTextRange::new(TextSize::from(start as u32), TextSize::from(end as u32));
        let text = case_in_braces(CasePlace::InPlaceOf(span), name)
            .ok_or(SourceEditRefusal::InvalidValue)?;
        return Ok(Some((start, end, text)));
    }
    // Only a value written unbraced takes a bare case name: in braces or in a list, `large` is a
    // reference to a name.
    let signed = matches!(value, SourceEditValue::Number { text } if text.starts_with('-'));
    if (signed && !takes_sign) || (!unbraced && matches!(value, SourceEditValue::Case { .. })) {
        return Err(SourceEditRefusal::InvalidValue);
    }
    Ok(Some((start, end, text)))
}

/// The words NX reserves, which no part of a name may be.
const KEYWORDS: &[&str] = &[
    "abstract",
    "action",
    "as",
    "component",
    "else",
    "emits",
    "environment",
    "export",
    "extends",
    "external",
    "false",
    "for",
    "from",
    "if",
    "import",
    "in",
    "is",
    "let",
    "match",
    "null",
    "private",
    "provide",
    "raw",
    "state",
    "true",
    "type",
    "visualizer",
    "where",
    "with",
];

/// Whether `name` is a name a value may be written as: dot-separated identifiers, none of them a
/// keyword, and more than `env` alone.
fn is_writable_name(name: &str) -> bool {
    let parts = name.split('.').collect::<Vec<_>>();
    parts
        .iter()
        .all(|part| is_identifier(part) && !KEYWORDS.contains(part))
        && !(parts[0] == "env" && parts.len() < 2)
}

/// A value spelled for an attribute's or a `let`'s unbraced place: a name in braces.
pub(crate) fn spell_unbraced(value: &SourceEditValue) -> Result<String, SourceEditRefusal> {
    let text = spell_value(value)?;
    Ok(match value {
        SourceEditValue::Name { .. } => format!("{{{text}}}"),
        _ => text,
    })
}

/// Spells a value as NX source, or refuses one that cannot be spelled.
pub(crate) fn spell_value(value: &SourceEditValue) -> Result<String, SourceEditRefusal> {
    match value {
        SourceEditValue::String { value } => Ok(quote_string(value)),
        SourceEditValue::Color { text } => {
            let Some(digits) = text.strip_prefix('#') else {
                return Err(SourceEditRefusal::InvalidValue);
            };
            if !matches!(digits.len(), 3 | 4 | 6 | 8)
                || !digits.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err(SourceEditRefusal::InvalidValue);
            }
            let expanded = if digits.len() <= 4 {
                digits.chars().flat_map(|ch| [ch, ch]).collect::<String>()
            } else {
                digits.to_string()
            };
            Ok(format!("#{}", expanded.to_ascii_lowercase()))
        }
        SourceEditValue::Number { text } => {
            if is_numeric_literal(text) {
                Ok(text.clone())
            } else {
                Err(SourceEditRefusal::InvalidValue)
            }
        }
        SourceEditValue::Boolean { value } => Ok(if *value { "true" } else { "false" }.to_string()),
        SourceEditValue::Case { name } => {
            if is_identifier(name) && name != "true" && name != "false" {
                Ok(name.clone())
            } else {
                Err(SourceEditRefusal::InvalidValue)
            }
        }
        SourceEditValue::Name { name } => {
            if is_writable_name(name) {
                Ok(name.clone())
            } else {
                Err(SourceEditRefusal::InvalidValue)
            }
        }
    }
}

/// A double-quoted string literal holding `value`, its quotes and backslashes escaped. Every other
/// character, a line break included, is written as it is, as a string literal may hold it.
fn quote_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

/// Whether `text` is an NX numeric literal: an integer, a real or a hex literal, with an optional
/// leading minus, or a decimal number with a unit.
pub(crate) fn is_numeric_literal(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    if let Some(hex) = digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"))
    {
        // `0xpt` has the unit `xpt`; with a digit after the `x`, it is a hex literal or nothing.
        return if hex.starts_with(|ch: char| ch.is_ascii_hexdigit()) {
            hex.chars().all(|ch| ch.is_ascii_hexdigit())
        } else {
            split_suffixed_literal(digits).is_some_and(|(_, suffix)| is_unit_name(suffix))
        };
    }
    if split_suffixed_literal(digits).is_some_and(|(_, suffix)| is_unit_name(suffix)) {
        return true;
    }
    let (mantissa, exponent) = match digits.find(['e', 'E']) {
        Some(at) => (&digits[..at], Some(&digits[at + 1..])),
        None => (digits, None),
    };
    let all_digits = |part: &str| !part.is_empty() && part.chars().all(|ch| ch.is_ascii_digit());
    let mantissa_ok = match mantissa.split_once('.') {
        Some((whole, fraction)) => all_digits(whole) && all_digits(fraction),
        None => all_digits(mantissa),
    };
    match exponent {
        None => mantissa_ok,
        // An exponent belongs to a real literal only.
        Some(exponent) => {
            let exponent = exponent
                .strip_prefix('+')
                .or_else(|| exponent.strip_prefix('-'))
                .unwrap_or(exponent);
            mantissa_ok && mantissa.contains('.') && all_digits(exponent)
        }
    }
}

/// Whether `name` is an NX identifier.
fn is_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(first) if first.is_ascii_alphabetic() || first == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn set_text(source: &str, tree: &SourceTree, at: usize, text: &str) -> Replacement {
    let node = &tree.nodes[at];
    if node.role != SourceRole::Text
        || node.text_type.is_some()
        || node.flags.contains(&SourceFlag::Raw)
        || node.range.start.line != node.range.end.line
    {
        return Err(SourceEditRefusal::NotEditable);
    }
    if text.trim().is_empty() || text.contains(['\n', '\r']) {
        return Err(SourceEditRefusal::InvalidValue);
    }
    let (start, end) = byte_span(node);
    // The space a run ends with, as before a braced value or a tag, separates it from what follows
    // and stays: the new text takes the place of the words.
    let written = &source[start..end];
    let words = written.trim_end();
    let trail = &written[words.len()..];
    // Element content has no escapes: a run is the text as written, and what would start a tag,
    // a braced value or an `if`, `for` or `else` block cannot be in one. So the text is written as
    // it is, and kept only when the document then reads it back as one run of exactly that text.
    let run = format!("{text}{trail}");
    if !reads_as_one_run(source, start, end, &run) {
        return Err(SourceEditRefusal::InvalidValue);
    }
    Ok(Some((start, start + words.len(), text.to_string())))
}

/// Whether replacing `start..end` of `source` with `text` leaves a run of text that is exactly
/// `text`, with no new parse error.
fn reads_as_one_run(source: &str, start: usize, end: usize, text: &str) -> bool {
    let mut after = String::with_capacity(source.len() + text.len());
    after.push_str(&source[..start]);
    after.push_str(text);
    after.push_str(&source[end..]);
    let before = parse_str(source, "edit.nx");
    let parsed = parse_str(&after, "edit.nx");
    if parsed.errors.len() > before.errors.len() {
        return false;
    }
    let Some(syntax) = parsed.tree else {
        return false;
    };
    let wanted = ByteTextRange::new(
        TextSize::from(start as u32),
        TextSize::from((start + text.len()) as u32),
    );
    fn find(node: SyntaxNode<'_>, wanted: ByteTextRange) -> bool {
        if matches!(node.kind(), SyntaxKind::TEXT_RUN) && node.span() == wanted {
            return true;
        }
        node.children()
            .filter(|child| child.span().contains_range(wanted))
            .any(|child| find(child, wanted))
    }
    find(syntax.root(), wanted)
}

/// Removes an item of a list, as [`remove_item`] does, or an attribute, as [`remove_attribute`]
/// does.
fn remove(source: &str, tree: &SourceTree, at: usize) -> Replacements {
    if tree.nodes[at].role == SourceRole::Element {
        return remove_item(source, tree, at);
    }
    remove_attribute(source, tree, at).map(Vec::from_iter)
}

/// Removes the last value of a construction by position, with the comma before it. A construction
/// without a name keeps two values, since one in parentheses is only grouped.
fn remove_positional(source: &str, tree: &SourceTree, at: usize) -> Replacement {
    let construction = tree.nodes[at]
        .parent
        .ok_or(SourceEditRefusal::NotEditable)? as usize;
    let values = positional_values(tree, construction);
    let is_named = tree.nodes[construction].name.is_some();
    if values.last() != Some(&at) || (!is_named && values.len() <= 2) {
        return Err(SourceEditRefusal::NotEditable);
    }
    let (start, end) = byte_span(&tree.nodes[at]);
    let Some(&previous) = values.iter().rev().nth(1) else {
        let open = opening_parenthesis(source, tree, construction)
            .ok_or(SourceEditRefusal::NotEditable)?;
        return Ok(Some((open + 1, end, String::new())));
    };
    // A comment that stands before the comma is about the value that stays, and so is one after the
    // comma on a line that the removed value isn't on.
    let (_, previous_end) = byte_span(&tree.nodes[previous]);
    let comma = outside_comments(tree, previous_end, start)
        .find(|&index| source.as_bytes()[index] == b',')
        .ok_or(SourceEditRefusal::NotEditable)?;
    let line_end = outside_comments(tree, comma, start).find(|&at| source.as_bytes()[at] == b'\n');
    let kept = line_end.map_or("", |line_end| source[comma + 1..line_end].trim_end());
    // What follows the removed value on its line can't join a line comment.
    let kept = match source[end..]
        .trim_start_matches([' ', '\t'])
        .starts_with(['\r', '\n'])
    {
        _ if kept.is_empty() => String::new(),
        true => kept.to_string(),
        false => source[comma + 1..start].to_string(),
    };
    Ok(Some((comma, end, kept)))
}

/// The attributes of the construction by position at `construction`, in order.
fn positional_values(tree: &SourceTree, construction: usize) -> Vec<usize> {
    (0..tree.nodes.len())
        .filter(|&index| {
            tree.nodes[index].parent == Some(construction as u32)
                && tree.nodes[index].role == SourceRole::Attribute
        })
        .collect()
}

/// The offset of the parenthesis that opens the construction by position at `construction`.
fn opening_parenthesis(source: &str, tree: &SourceTree, construction: usize) -> Option<usize> {
    let (start, end) = byte_span(&tree.nodes[construction]);
    outside_comments(tree, start, end).find(|&index| source.as_bytes()[index] == b'(')
}

/// The byte offsets from `start` to `end` that no comment holds.
fn outside_comments(
    tree: &SourceTree,
    start: usize,
    end: usize,
) -> impl Iterator<Item = usize> + '_ {
    (start..end).filter(|&at| {
        !tree.nodes.iter().any(|node| {
            let (comment_start, comment_end) = byte_span(node);
            matches!(node.role, SourceRole::Comment | SourceRole::DocComment)
                && (comment_start..comment_end).contains(&at)
        })
    })
}

/// Removes an attribute or a spread with the space before it and a line comment after it, or its whole line when
/// it stands alone there. A comment on the line above stays: it may be about more than the attribute.
fn remove_attribute(source: &str, tree: &SourceTree, at: usize) -> Replacement {
    let node = &tree.nodes[at];
    if !matches!(node.role, SourceRole::Attribute | SourceRole::Spread)
        || node.flags.contains(&SourceFlag::Content)
    {
        return Err(SourceEditRefusal::NotEditable);
    }
    if node.flags.contains(&SourceFlag::Positional) {
        return remove_positional(source, tree, at);
    }
    let (start, end) = byte_span(node);
    let bytes = source.as_bytes();
    let is_blank = |byte: u8| byte == b' ' || byte == b'\t';

    // The space before the attribute, back to the previous token or the start of its line.
    let mut before = start;
    while before > 0 && is_blank(bytes[before - 1]) {
        before -= 1;
    }
    // The space after it, up to the next token or the end of its line. A line comment after it is
    // about it, and goes with it.
    let mut after = end;
    while after < bytes.len() && is_blank(bytes[after]) {
        after += 1;
    }
    let commented = source[after..].starts_with("//");
    if commented {
        after = source[after..]
            .find(['\r', '\n'])
            .map_or(source.len(), |offset| after + offset);
    }
    let starts_line = before == 0 || bytes[before - 1] == b'\n';
    let ends_line = after == bytes.len() || bytes[after] == b'\n' || bytes[after] == b'\r';
    if starts_line && ends_line {
        // Alone on its line: the whole line goes, its line break with it.
        let mut line_end = after;
        if source[line_end..].starts_with("\r\n") {
            line_end += 2;
        } else if line_end < bytes.len() {
            line_end += 1;
        }
        return Ok(Some((before, line_end, String::new())));
    }
    if starts_line {
        // First on its line, with more after it: the space after it goes instead.
        return Ok(Some((start, after, String::new())));
    }
    Ok(Some((
        before,
        if commented { after } else { end },
        String::new(),
    )))
}

/// How a list writes its items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListLayout {
    /// Every item stands on lines of its own: an item is its whole lines, with the comments
    /// directly above it.
    Lines,
    /// Every item is on one line, apart from the others by blank space only.
    OneLine,
}

/// The list an item belongs to, read from the document.
struct ItemList {
    /// Each item's span, in order: its whole lines, line breaks included, with the comments
    /// directly above it, in a list written an item to a line; the item alone on one line.
    spans: Vec<(usize, usize)>,
    /// The item's position in the list.
    position: usize,
    layout: ListLayout,
}

/// The list the element at `at` is an item of: a sequence or element content, not a condition's
/// branch or a loop's body, that holds no text and is written an item to a line or on one line.
fn item_list(source: &str, tree: &SourceTree, at: usize) -> Result<ItemList, SourceEditRefusal> {
    let node = &tree.nodes[at];
    let owner_index = node
        .parent
        .filter(|_| node.role == SourceRole::Element)
        .ok_or(SourceEditRefusal::NotEditable)?;
    let owner = &tree.nodes[owner_index as usize];
    let is_list = match owner.role {
        SourceRole::Sequence | SourceRole::Element => true,
        SourceRole::Attribute => owner.flags.contains(&SourceFlag::Content),
        _ => false,
    };
    if !is_list || item_position(&owner.key, &node.key).is_none() {
        return Err(SourceEditRefusal::NotEditable);
    }
    let mut items = Vec::new();
    for (index, child) in tree.nodes.iter().enumerate() {
        if child.parent != Some(owner_index) {
            continue;
        }
        // Text between items is part of what the list reads as; an item does not move past it.
        if child.role == SourceRole::Text {
            return Err(SourceEditRefusal::NotEditable);
        }
        if let Some(position) = item_position(&owner.key, &child.key) {
            items.push((position, index));
        }
    }
    items.sort_unstable();
    let position = items
        .iter()
        .position(|&(_, index)| index == at)
        .ok_or(SourceEditRefusal::NotEditable)?;
    let spans = items
        .iter()
        .map(|&(_, index)| byte_span(&tree.nodes[index]))
        .collect::<Vec<_>>();
    if let Some(lines) = spans
        .iter()
        .map(|&(start, end)| item_lines(source, tree, start, end))
        .collect::<Option<Vec<_>>>()
    {
        return Ok(ItemList {
            spans: lines,
            position,
            layout: ListLayout::Lines,
        });
    }
    let one_line = !source[spans[0].0..spans[spans.len() - 1].1].contains('\n')
        && spans
            .windows(2)
            .all(|pair| is_blank(&source[pair[0].1..pair[1].0]));
    if one_line {
        return Ok(ItemList {
            spans,
            position,
            layout: ListLayout::OneLine,
        });
    }
    Err(SourceEditRefusal::NotEditable)
}

/// The position an item's key gives it in the list keyed `list`, as `steps[2]` gives `2`.
fn item_position(list: &str, key: &str) -> Option<usize> {
    key.strip_prefix(list)?
        .strip_prefix('[')?
        .strip_suffix(']')?
        .parse()
        .ok()
}

fn is_blank(text: &str) -> bool {
    text.trim().is_empty()
}

fn line_start(source: &str, at: usize) -> usize {
    source[..at].rfind('\n').map_or(0, |line| line + 1)
}

/// The whole lines of an item that stands on lines of its own, with the comments directly above
/// it, from the start of its first line to past the line break of its last; none when something
/// else shares a line with it, other than a line comment after it.
fn item_lines(source: &str, tree: &SourceTree, start: usize, end: usize) -> Option<(usize, usize)> {
    let first = line_start(source, start);
    if !is_blank(&source[first..start]) {
        return None;
    }
    let rest = &source[end..];
    let mut after = end + (rest.len() - rest.trim_start_matches([' ', '\t']).len());
    if source[after..].starts_with("//") {
        after = source[after..]
            .find(['\r', '\n'])
            .map_or(source.len(), |offset| after + offset);
    }
    if source[after..].starts_with("\r\n") {
        after += 2;
    } else if source[after..].starts_with('\n') {
        after += 1;
    } else {
        return None;
    }
    Some((comments_above(source, tree, first), after))
}

/// The start of the first of the comment lines directly above the line starting at `line`, with no
/// blank line between: each a comment that starts its line and ends the next one up.
fn comments_above(source: &str, tree: &SourceTree, line: usize) -> usize {
    let mut start = line;
    while start > 0 {
        let above_end = source[..start - 1]
            .strip_suffix('\r')
            .map_or(start - 1, str::len);
        let above_start = line_start(source, above_end);
        let above = &source[above_start..above_end];
        if is_blank(above) {
            break;
        }
        let text_end = above_start + above.trim_end().len();
        let comment = tree.nodes.iter().find(|node| {
            let (comment_start, comment_end) = byte_span(node);
            matches!(node.role, SourceRole::Comment | SourceRole::DocComment)
                && comment_start + source[comment_start..comment_end].trim_end().len() == text_end
                && is_blank(&source[line_start(source, comment_start)..comment_start])
        });
        match comment {
            Some(comment) => start = line_start(source, byte_span(comment).0),
            None => break,
        }
    }
    start
}

/// What taking the item at `position` out of its list removes: its span and the blank space that
/// separates it from a neighbour, and that space, which goes with the item where it is put back.
/// Written an item to a line, the space is the one after the item, or before it when it is the
/// last; on one line, the one before it, or after it when it is the first.
fn cut(source: &str, list: &ItemList, position: usize) -> (usize, usize, String) {
    let (start, end) = list.spans[position];
    let after = || {
        let &(next, _) = list.spans.get(position + 1)?;
        is_blank(&source[end..next]).then(|| (start, next, source[end..next].to_string()))
    };
    let before = || {
        let &(_, previous) = list.spans.get(position.checked_sub(1)?)?;
        is_blank(&source[previous..start])
            .then(|| (previous, end, source[previous..start].to_string()))
    };
    let found = match list.layout {
        ListLayout::Lines => after().or_else(before),
        ListLayout::OneLine => before().or_else(after),
    };
    if let Some(found) = found {
        return found;
    }
    // Lines apart from their neighbours by more than blank lines: the item's lines go, and of two
    // blank lines that would then stand together, one.
    let mut end = end;
    if list.layout == ListLayout::Lines && start > 0 {
        let above = line_start(source, start - 1);
        let below_end = source[end..].find('\n').map(|offset| end + offset + 1);
        if let Some(below_end) = below_end {
            if is_blank(&source[above..start]) && is_blank(&source[end..below_end]) {
                end = below_end;
            }
        }
    }
    (start, end, String::new())
}

/// Removes an element that is an item of a list: its lines, the comments directly above it and the
/// blank lines after it (before it, when it is the last), or on one line, the item and the space
/// before it, or after it when it is the first.
fn remove_item(source: &str, tree: &SourceTree, at: usize) -> Replacements {
    let list = item_list(source, tree, at)?;
    let (start, end, _) = cut(source, &list, list.position);
    Ok(vec![(start, end, String::new())])
}

/// Moves an element that is an item of a list to the position `to` in that list: its lines, with
/// the comments directly above it, before the item that will follow it or after the last; on one
/// line, the item and the space that separated it.
fn move_item(source: &str, tree: &SourceTree, at: usize, to: usize) -> Replacements {
    let list = item_list(source, tree, at)?;
    let from = list.position;
    if to >= list.spans.len() {
        return Err(SourceEditRefusal::InvalidValue);
    }
    if to == from {
        return Ok(Vec::new());
    }
    let (start, end, space) = cut(source, &list, from);
    let (item_start, item_end) = list.spans[from];
    let item = &source[item_start..item_end];
    let insert = if to < from {
        (list.spans[to].0, format!("{item}{space}"))
    } else {
        (list.spans[to].1, format!("{space}{item}"))
    };
    Ok(vec![
        (start, end, String::new()),
        (insert.0, insert.0, insert.1),
    ])
}

/// Adds the attribute `name=value` to an element, after its last attribute and in its layout: on
/// the tag's line when it writes its attributes there or has none, and on a line of its own at
/// their indentation when it writes them a line each.
fn add_property(
    source: &str,
    tree: &SourceTree,
    at: usize,
    name: &str,
    value: &SourceEditValue,
) -> Replacement {
    let node = &tree.nodes[at];
    if node.role != SourceRole::Element {
        return Err(SourceEditRefusal::NotEditable);
    }
    // The property must be one the element's declaration has, or its union case's, other than its
    // content, and one it does not write yet, even under a condition.
    let declared = element_properties(tree, node).and_then(|properties| {
        properties
            .into_iter()
            .find(|property| property.name == name)
    });
    let Some(declared) = declared else {
        return Err(SourceEditRefusal::InvalidValue);
    };
    if declared.flags.contains(&SourceFlag::Content) {
        return Err(SourceEditRefusal::InvalidValue);
    }
    if tree.nodes.iter().any(|candidate| {
        candidate.role == SourceRole::Attribute
            && candidate.name.as_deref() == Some(name)
            && attribute_element(tree, candidate) == Some(at)
    }) {
        return Err(SourceEditRefusal::InvalidValue);
    }
    // The new attribute goes after the element's last own attribute, not one under a condition. A
    // spread, even under one, may set the property too, so then it goes after the last entry.
    let attributes = tree
        .nodes
        .iter()
        .filter(|candidate| {
            candidate.parent == Some(at as u32)
                && candidate.role == SourceRole::Attribute
                && !candidate.flags.contains(&SourceFlag::Content)
        })
        .collect::<Vec<_>>();
    // An attribute's value is spelled as `setValue` spells it there.
    let attribute = format!("{name}={}", spell_unbraced(value)?);
    let (element_start, _) = byte_span(node);
    let bytes = source.as_bytes();
    let line_start = |at: usize| source[..at].rfind('\n').map_or(0, |line| line + 1);

    let has_spread = tree.nodes.iter().any(|candidate| {
        candidate.role == SourceRole::Spread && attribute_element(tree, candidate) == Some(at)
    });
    let last = if has_spread {
        last_property_entry(source, element_start)
    } else {
        attributes
            .iter()
            .max_by_key(|attribute| attribute.range.end_byte)
            .map(|attribute| byte_span(attribute))
    };
    let Some((last_start, last_end)) = last else {
        // No attributes: after the tag's name.
        let after_name =
            tag_name_end(source, element_start).ok_or(SourceEditRefusal::NotEditable)?;
        return Ok(Some((after_name, after_name, format!(" {attribute}"))));
    };
    let own_line = source[line_start(last_start)..last_start].trim().is_empty();
    if !own_line {
        return Ok(Some((last_end, last_end, format!(" {attribute}"))));
    }
    // A line each: a new line at the last attribute's indentation, after that line's comment when
    // nothing else follows it there, and otherwise right after the attribute.
    let indent = &source[line_start(last_start)..last_start];
    let line_end = source[last_end..]
        .find(['\r', '\n'])
        .map_or(source.len(), |offset| last_end + offset);
    let rest = source[last_end..line_end].trim();
    let insert_at = if rest.is_empty() || rest.starts_with("//") {
        line_end
    } else {
        last_end
    };
    let newline = if source[..line_end].ends_with('\r') || bytes.get(line_end) == Some(&b'\r') {
        "\r\n"
    } else {
        "\n"
    };
    Ok(Some((
        insert_at,
        insert_at,
        format!("{newline}{indent}{attribute}"),
    )))
}

/// Adds the value of the property `name` at the end of a construction by position, where it has the
/// next position.
fn add_positional(
    source: &str,
    tree: &SourceTree,
    at: usize,
    name: &str,
    value: &SourceEditValue,
    case_in_braces: CaseInBraces<'_>,
) -> Replacement {
    let node = &tree.nodes[at];
    let values = positional_values(tree, at);
    let declared = element_properties(tree, node).and_then(|properties| {
        properties
            .into_iter()
            .find(|property| property.name == name)
    });
    let position = declared.and_then(|property| property.position);
    if position != Some(values.len() as u32) {
        return Err(SourceEditRefusal::InvalidValue);
    }
    let (insert_at, separator) = match values.last() {
        Some(&last) => (byte_span(&tree.nodes[last]).1, ", "),
        None => {
            let open =
                opening_parenthesis(source, tree, at).ok_or(SourceEditRefusal::NotEditable)?;
            (open + 1, "")
        }
    };
    let unbraced = !node.flags.contains(&SourceFlag::Braced) && is_unbraced_place(tree, at);
    let text = match value {
        _ if unbraced => spell_unbraced(value)?,
        SourceEditValue::Case { name } => {
            spell_value(value)?;
            case_in_braces(CasePlace::Added(insert_at, separator), name)
                .ok_or(SourceEditRefusal::InvalidValue)?
        }
        _ => spell_value(value)?,
    };
    Ok(Some((insert_at, insert_at, format!("{separator}{text}"))))
}

/// The properties an element's declaration has: a record's, an action's or a component's, or for an
/// element of a union's case, the union's shared ones and then the case's.
pub(crate) fn element_properties<'t>(
    tree: &'t SourceTree,
    element: &SourceNode,
) -> Option<Vec<&'t SourceProperty>> {
    let declaration = tree.declarations.get(element.declaration? as usize)?;
    let mut properties = declaration.properties.iter().collect::<Vec<_>>();
    if declaration.kind == SourceDeclarationKind::Union {
        let written = element.name.as_deref()?;
        let case = written.rsplit('.').next()?;
        let case = declaration
            .cases
            .iter()
            .find(|candidate| candidate.name == case)?;
        properties.extend(case.properties.iter());
    }
    Some(properties)
}

/// The element an attribute sets a property of: its parent, or the element whose property-list
/// condition or match it is written under.
pub(crate) fn attribute_element(tree: &SourceTree, attribute: &SourceNode) -> Option<usize> {
    let mut current = attribute.parent?;
    loop {
        let node = tree.nodes.get(current as usize)?;
        match node.role {
            SourceRole::Element => return Some(current as usize),
            SourceRole::Attribute | SourceRole::Declaration => return None,
            _ => current = node.parent?,
        }
    }
}

/// The byte just past an element's tag name, read from the syntax tree.
fn tag_name_end(source: &str, element_start: usize) -> Option<usize> {
    let tree = parse_str(source, "edit.nx").tree?;
    let element = element_node(tree.root(), element_start)?;
    let name = element
        .children()
        .find(|child| child.kind() == SyntaxKind::ELEMENT_NAME)?;
    Some(name.span().end().into())
}

/// The span of the last entry of an element's property list, a fragment included.
fn last_property_entry(source: &str, element_start: usize) -> Option<(usize, usize)> {
    let tree = parse_str(source, "edit.nx").tree?;
    let element = element_node(tree.root(), element_start)?;
    let list = element
        .children()
        .find(|child| child.kind() == SyntaxKind::PROPERTY_LIST)?;
    let entry = list
        .children()
        .filter(|child| {
            matches!(
                child.kind(),
                SyntaxKind::PROPERTY_VALUE
                    | SyntaxKind::PROPERTY_SPREAD
                    | SyntaxKind::PROPERTY_LIST_IF_EXPRESSION
            )
        })
        .last()?;
    Some((entry.span().start().into(), entry.span().end().into()))
}

/// The syntax node of the element that starts at `start`.
fn element_node(node: SyntaxNode<'_>, start: usize) -> Option<SyntaxNode<'_>> {
    if node.kind() == SyntaxKind::ELEMENT && usize::from(node.span().start()) == start {
        return Some(node);
    }
    node.children()
        .filter(|child| {
            let span = child.span();
            usize::from(span.start()) <= start && start < usize::from(span.end())
        })
        .find_map(|child| element_node(child, start))
}

/// Whether the element at `at` constructs the canonical `Color` union, whatever its channels: one
/// whose color is computed or invalid is still a color, which a `color` value must not overwrite.
fn is_color_element(tree: &SourceTree, at: usize) -> bool {
    tree.nodes[at]
        .declaration
        .and_then(|index| tree.declarations.get(index as usize))
        .is_some_and(|declaration| {
            declaration.module == "@nx/color/color.nx" && declaration.name == "Color"
        })
}

fn set_constructor_color(
    source: &str,
    tree: &SourceTree,
    at: usize,
    text: &str,
) -> Result<Vec<(usize, usize, String)>, SourceEditRefusal> {
    let node = &tree.nodes[at];
    if !is_whole_value(tree, at) || node.color.is_none() {
        return Err(SourceEditRefusal::NotEditable);
    }
    let declaration = node
        .declaration
        .and_then(|index| tree.declarations.get(index as usize))
        .ok_or(SourceEditRefusal::NotEditable)?;
    if !matches!(
        declaration.module.as_str(),
        "@nx/color/color.nx" | "@nx/color/operations.nx" | "@nx/graphics/graphics.nx"
    ) {
        return Err(SourceEditRefusal::NotEditable);
    }
    let parsed = nx_value::color::parse(text).map_err(|_| SourceEditRefusal::InvalidValue)?;
    let channels =
        nx_value::color::channels(&parsed).map_err(|_| SourceEditRefusal::InvalidValue)?;
    if node.role == SourceRole::Element && declaration.name == "Color" {
        // The picker edits sRGB channels; a color in a wider space is shown, not rewritten.
        if !node
            .name
            .as_deref()
            .is_some_and(|name| name.ends_with(".srgb"))
        {
            return Err(SourceEditRefusal::NotEditable);
        }
        let mut replacements = Vec::new();
        for (i, name) in ["r", "g", "b", "alpha"].iter().enumerate() {
            let attribute = tree.nodes.iter().position(|candidate| {
                candidate.parent == Some(at as u32)
                    && candidate.role == SourceRole::Attribute
                    && candidate.name.as_deref() == Some(*name)
            });
            if let Some(attribute) = attribute {
                let literal = tree
                    .nodes
                    .iter()
                    .find(|candidate| {
                        candidate.parent == Some(attribute as u32)
                            && candidate.role == SourceRole::Literal
                    })
                    .ok_or(SourceEditRefusal::NotEditable)?;
                let (start, end) = byte_span(literal);
                let written = &source[start..end];
                let old = written_channel(written, 1.0)?;
                if (old * 255.0).round() != (channels[i] * 255.0).round() {
                    replacements.push((start, end, channel_text(written, channels[i], 1.0)));
                }
            } else if i == 3 && channels[3] != 1.0 {
                replacements.extend(add_property(
                    source,
                    tree,
                    at,
                    "alpha",
                    &SourceEditValue::Number {
                        text: (channels[3] as f32).to_string(),
                    },
                )?);
            }
        }
        return Ok(replacements);
    }
    let args: Vec<_> = tree
        .nodes
        .iter()
        .filter(|candidate| {
            candidate.parent == Some(at as u32) && candidate.role == SourceRole::Literal
        })
        .collect();
    if declaration.name == "parse" && args.len() == 1 {
        let (start, end) = byte_span(args[0]);
        let original_text = serde_json::from_str::<String>(&source[start..end])
            .map_err(|_| SourceEditRefusal::NotEditable)?;
        let original =
            nx_value::color::parse(&original_text).map_err(|_| SourceEditRefusal::NotEditable)?;
        let mut merged =
            nx_value::color::channels(&original).map_err(|_| SourceEditRefusal::NotEditable)?;
        for i in 0..4 {
            if (merged[i] * 255.0).round() != (channels[i] * 255.0).round() {
                merged[i] = channels[i];
            }
        }
        let bytes = merged.map(|channel| (channel * 255.0).round() as u8);
        if merged
            .iter()
            .zip(bytes)
            .all(|(channel, byte)| *channel as f32 == (byte as f64 / 255.0) as f32)
        {
            let original = original_text.trim_ascii();
            let explicit_alpha = original.starts_with('#') && matches!(original.len(), 5 | 9);
            let mut hex = format!("#{:02x}{:02x}{:02x}", bytes[0], bytes[1], bytes[2]);
            if bytes[3] != 255 || explicit_alpha {
                hex.push_str(&format!("{:02x}", bytes[3]));
            }
            return Ok(vec![(start, end, quote_string(&hex))]);
        }
        let value = nx_value::color::make(merged).map_err(|_| SourceEditRefusal::InvalidValue)?;
        let op = nx_value::color::NAMES
            .iter()
            .position(|name| *name == "toCss")
            .unwrap();
        let nx_value::NxValue::String(css) = nx_value::color::evaluate(op as u32, &[value])
            .map_err(|_| SourceEditRefusal::InvalidValue)?
        else {
            return Err(SourceEditRefusal::InvalidValue);
        };
        return Ok(vec![(start, end, quote_string(&css))]);
    }
    if !matches!(declaration.name.as_str(), "rgb" | "rgba" | "srgb")
        || !(3..=4).contains(&args.len())
    {
        return Err(SourceEditRefusal::NotEditable);
    }
    let normalized = declaration.name == "srgb";
    let mut edits = Vec::new();
    for (i, arg) in args.iter().enumerate() {
        let (start, end) = byte_span(arg);
        let written = &source[start..end];
        let scale = if i == 3 || normalized { 1.0 } else { 255.0 };
        let previous = written_channel(written, scale)?;
        // A byte picker cannot express existing sub-byte precision. Leave a channel alone when
        // its displayed byte did not change, including an unchanged alpha.
        if (previous * 255.0).round() == (channels[i] * 255.0).round() {
            continue;
        }
        edits.push((start, end, channel_text(written, channels[i], scale)));
    }
    if args.len() == 3 && channels[3] != 1.0 {
        if declaration.name == "rgb" {
            return Err(SourceEditRefusal::NotEditable);
        }
        let (_, end) = byte_span(args[2]);
        edits.push((end, end, format!(", {}", channels[3] as f32)));
    }
    Ok(edits)
}

/// The fraction a channel written as `text` is, where 1 is written as `scale` or `100%`.
fn written_channel(text: &str, scale: f64) -> Result<f64, SourceEditRefusal> {
    let (number, scale) = match text.strip_suffix('%') {
        Some(number) => (number, 100.0),
        None => (text, scale),
    };
    number
        .parse::<f64>()
        .map(|number| number / scale)
        .map_err(|_| SourceEditRefusal::NotEditable)
}

/// The channel `fraction` spelled as `written` is: a percentage with the fewest decimals that keep
/// its byte, a byte where 1 is written as 255, or a fraction.
fn channel_text(written: &str, fraction: f64, scale: f64) -> String {
    let byte = (fraction * 255.0).round();
    if written.ends_with('%') {
        for decimals in 0..3 {
            let percent = format!("{:.decimals$}", fraction * 100.0);
            let read = percent.parse::<f64>().unwrap_or(f64::NAN);
            if (read / 100.0 * 255.0).round() == byte {
                return format!("{percent}%");
            }
        }
        format!("{}%", fraction * 100.0)
    } else if scale == 255.0 {
        byte.to_string()
    } else {
        (fraction as f32).to_string()
    }
}
