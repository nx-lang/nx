//! Types declared with parentheses, `type Point = (x: float64, y: float64)`, and values written
//! with them, `at=(10, 20)` and `transform=rotate(45)`.
//!
//! The grammar takes more than the language does wherever the tree is enough to say what is wrong.
//! An unbraced value that holds an expression, `at=(x + 1, 20)`, is one that it can't take, so
//! those are found by reading the source of a file that has a parse error.

use crate::validation::{code_text, is_within, prose_spans, string_literal_end};
use crate::{SyntaxKind, SyntaxNode, SyntaxTree};
use nx_diagnostics::{Diagnostic, Label};
use std::borrow::Cow;
use text_size::{TextRange, TextSize};

/// The code of a declaration with parentheses that has to be written differently.
const INVALID_DECLARATION: &str = "invalid-positional-declaration";

/// The code of an unbraced value in parentheses that isn't one.
pub(crate) const INVALID_CONSTRUCTION: &str = "invalid-construction";

/// How many values that need braces are reported in one file, at one more parse each.
const MOST_REPAIRS: usize = 20;

/// Reports what a declaration with parentheses can't hold, and parentheses where no type or value
/// has them.
pub(crate) fn validate_positional_declarations(
    node: &SyntaxNode,
    file_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut report = |code: &str, span: TextRange, message: String, label: &str| {
        diagnostics.push(
            Diagnostic::error(code)
                .with_message(message)
                .with_label(Label::primary(file_name, span).with_message(label))
                .build(),
        );
    };
    let positional = node.child_by_field("positional");
    let name = node
        .child_by_field("name")
        .map(|name| name.text().to_string())
        .unwrap_or_else(|| "_".to_string());

    match node.kind() {
        SyntaxKind::ACTION_DEFINITION | SyntaxKind::EMIT_DEFINITION => {
            if let Some(open) = positional {
                let equals = if node.kind() == SyntaxKind::ACTION_DEFINITION {
                    "= "
                } else {
                    ""
                };
                report(
                    INVALID_DECLARATION,
                    TextRange::new(open.span().start(), node.span().end()),
                    format!(
                        "An action is declared with braces: `{name} {equals}{{ field: Type }}`"
                    ),
                    "only a `type` can be declared with `( )`",
                );
            }
        }
        SyntaxKind::RECORD_DEFINITION if positional.is_some() => {
            if let Some(modifier) = node.child_by_field("abstract") {
                report(
                    INVALID_DECLARATION,
                    modifier.span(),
                    format!(
                        "'{name}' can't be abstract, because it is declared with `( )`; declare \
                         it with `{{ }}`"
                    ),
                    "an abstract type is declared with `{ }`",
                );
            }
            for key in children(node, SyntaxKind::KEY_CLAUSE) {
                report(
                    INVALID_DECLARATION,
                    key.span(),
                    format!(
                        "'{name}' can't have a key clause, because it is declared with `( )`; \
                         declare it with `{{ }}`"
                    ),
                    "a type with a key is declared with `{ }`",
                );
            }
            report_no_fields(node, &name, &mut report);
        }
        SyntaxKind::UNION_CASE if positional.is_some() => {
            report_no_fields(node, &name, &mut report);
        }
        SyntaxKind::UNION_DEFINITION => {
            if let Some((case, form)) = single_case_without_bar(node) {
                report(
                    INVALID_DECLARATION,
                    case.span(),
                    format!("A union of one case starts with `|`: write `{form}`"),
                    "add a `|` before this case",
                );
            }
        }
        SyntaxKind::UNNAMED_FIELD_LIST => {
            let types: Vec<String> = children(node, SyntaxKind::TYPE)
                .enumerate()
                .map(|(at, ty)| {
                    let field = ["a", "b", "c", "d"].get(at).copied().unwrap_or("e");
                    format!("{field}: {}", code_text(ty.text()))
                })
                .collect();
            let form = if types.len() > 4 {
                "(a: ..., b: ...)".to_string()
            } else {
                format!("({})", types.join(", "))
            };
            report(
                INVALID_DECLARATION,
                node.span(),
                format!("Each field needs a name, as in `{form}`"),
                "types without names",
            );
        }
        SyntaxKind::PATTERN => {
            if let Some(construction) = children(node, SyntaxKind::CONTEXTUAL_CONSTRUCTION).next() {
                report(
                    INVALID_CONSTRUCTION,
                    construction.span(),
                    "A pattern can't be a construction".to_string(),
                    "compare the value with `==` in a condition instead",
                );
                return;
            }
        }
        SyntaxKind::CONTEXTUAL_CONSTRUCTION if node.child_by_field("name").is_none() => {
            // Where the parser skipped or made up a part, the author may have meant more values.
            let is_whole = !node.parent().unwrap_or(*node).has_error();
            let mut values = children(node, SyntaxKind::RHS_EXPRESSION);
            if let (true, Some(value), None) = (is_whole, values.next(), values.next()) {
                let property = node
                    .parent()
                    .and_then(|rhs| rhs.parent())
                    .filter(|parent| parent.kind() == SyntaxKind::PROPERTY_VALUE)
                    .and_then(|value| value.child_by_field("name"))
                    .map(|name| format!("{}=", name.text()))
                    .unwrap_or_default();
                // `(f(1))` may be a function's call, which takes braces, as a union's case can.
                let is_named = children(&value, SyntaxKind::CONTEXTUAL_CONSTRUCTION)
                    .next()
                    .is_some();
                let value = match is_named {
                    true => format!("{{{}}}", code_text(value.text())),
                    false => code_text(value.text()).to_string(),
                };
                report(
                    INVALID_CONSTRUCTION,
                    node.span(),
                    format!("One value takes no parentheses here; write `{property}{value}`"),
                    "parentheses around one value",
                );
            }
        }
        _ => {}
    }

    for child in node.children() {
        validate_positional_declarations(&child, file_name, diagnostics);
    }
}

fn children<'tree>(
    node: &SyntaxNode<'tree>,
    kind: SyntaxKind,
) -> impl Iterator<Item = SyntaxNode<'tree>> {
    node.children()
        .filter(move |child| child.kind() == kind)
        .collect::<Vec<_>>()
        .into_iter()
}

fn report_no_fields(
    node: &SyntaxNode,
    name: &str,
    report: &mut impl FnMut(&str, TextRange, String, &str),
) {
    let is_case = node.kind() == SyntaxKind::UNION_CASE;
    let empty = !node.children().any(|child| {
        matches!(
            child.kind(),
            SyntaxKind::PROPERTY_DEFINITION | SyntaxKind::KEY_CLAUSE
        )
    });
    if !empty || node.has_error() {
        return;
    }
    let form = if is_case {
        format!("write `{name}` for a case without fields")
    } else {
        format!("write `type {name} = {{ }}` for a record without fields")
    };
    report(
        INVALID_DECLARATION,
        node.span(),
        format!("'{name}' has no fields; {form}"),
        "`( )` needs at least one field",
    );
}

/// The case of a union of one case that lacks its leading `|`, with the declaration to write.
fn single_case_without_bar<'tree>(
    union: &SyntaxNode<'tree>,
) -> Option<(SyntaxNode<'tree>, String)> {
    let cases = union.child_by_field("cases")?;
    let mut listed = children(&cases, SyntaxKind::UNION_CASE);
    let (Some(case), None) = (listed.next(), listed.next()) else {
        return None;
    };
    if cases.text().trim_start().starts_with('|') {
        return None;
    }
    let head = &union.text()[..usize::from(case.span().start() - union.span().start())];
    Some((
        case,
        format!("{} | {}", code_text(head), code_text(case.text())),
    ))
}

/// Reports a value in an unbraced construction that is an expression, `at=(x + 1, 20)`, and a
/// qualified name before one, `transform=Transform.rotate(45)`.
///
/// <para>After such a value the parser may read the rest of the file as something else. So each one that is
/// found is taken out of a copy of the source, which says where the text of the next ones is.</para>
pub(crate) fn validate_unbraced_constructions(
    tree: &SyntaxTree,
    file_name: &str,
    prose: &[TextRange],
    diagnostics: &mut Vec<Diagnostic>,
) {
    if !tree.root().has_error() {
        return;
    }
    let source = tree.source();
    let bytes = source.as_bytes();
    let mut prose = Cow::Borrowed(prose);
    let mut repaired = source.to_string();
    let mut repairs = 0;
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'"' && !is_within(&prose, at) {
            at = string_literal_end(bytes, at);
            continue;
        }
        let is_assignment = bytes[at] == b'='
            && !matches!(bytes.get(at + 1), Some(b'=' | b'>'))
            && !(at > 0 && matches!(bytes[at - 1], b'=' | b'!' | b'<' | b'>'));
        at += 1;
        if !is_assignment || is_within(&prose, at - 1) || declares_type(source, at - 1) {
            continue;
        }
        let start = at + leading_space(&source[at..]);
        let head = &source[property_start(source, at - 1)..start];
        if let Some((span, whole, message)) = unbraced_construction_error(source, start, head) {
            let mut diagnostic = Diagnostic::error(INVALID_CONSTRUCTION)
                .with_message(message)
                .with_label(Label::primary(file_name, span));
            if whole != span {
                diagnostic = diagnostic.with_label(Label::secondary(file_name, whole));
            }
            diagnostics.push(diagnostic.build());
            at = usize::from(whole.end());

            if repairs == MOST_REPAIRS {
                return;
            }
            repairs += 1;
            // `{}` of the same length, which any value's place takes.
            let whole = std::ops::Range::<usize>::from(whole);
            let empty = format!("{{{}}}", " ".repeat(whole.len() - 2));
            repaired.replace_range(whole, &empty);
            let Some(tree_of_repaired) = crate::parser().parse(&repaired, None) else {
                return;
            };
            let repaired_tree =
                SyntaxTree::new(tree_of_repaired, repaired.clone(), tree.source_id());
            if !repaired_tree.root().has_error() {
                return;
            }
            prose = Cow::Owned(prose_spans(&repaired_tree.root()));
        }
    }
}

/// Whether the `=` at `equals` is the one of `type P = (…)` or `action A = (…)`.
fn declares_type(source: &str, equals: usize) -> bool {
    let line = source[..equals].rsplit('\n').next().unwrap_or("");
    let mut words = line.split_whitespace();
    !line.contains(['=', '<', '('])
        && words
            .find(|word| !matches!(*word, "export" | "private" | "abstract"))
            .is_some_and(|word| matches!(word, "type" | "action"))
}

/// Where the property whose `=` is at `equals` starts, or `equals + 1` where its value isn't
/// attached to a name, as in `let p: Point = (…)`.
fn property_start(source: &str, equals: usize) -> usize {
    let name = source[..equals]
        .rfind(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')))
        .map_or(0, |before| before + 1);
    if name == equals || source[equals + 1..].starts_with(char::is_whitespace) {
        equals + 1 + leading_space(&source[equals + 1..])
    } else {
        name
    }
}

fn leading_space(text: &str) -> usize {
    text.len() - text.trim_start().len()
}

fn name_length(text: &str) -> usize {
    if !text.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
        return 0;
    }
    text.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(text.len())
}

/// The first thing wrong with the unbraced construction at `start`, if one is there: where, the
/// construction around it, and what to write. `head` is `at=` for a property's value and otherwise empty.
fn unbraced_construction_error(
    source: &str,
    start: usize,
    head: &str,
) -> Option<(TextRange, TextRange, String)> {
    let text = &source[start..];
    let path = text
        .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '.')))
        .unwrap_or(text.len());
    let name = &text[..path];
    if !text[path..].starts_with('(') || (path > 0 && name_length(text) == 0) {
        return None;
    }
    let values = values_in(source, start + path)?;
    let end = values.end;
    let whole = code_text(&source[start..end]);
    if let Some((_, own)) = name.rsplit_once('.') {
        return Some((
            range(start, end),
            range(start, end),
            format!(
                "A value without braces takes no qualified name; write `{head}{own}{}` for a \
                 union's case, or `{head}{{{whole}}}`",
                code_text(&source[start + path..end])
            ),
        ));
    }
    let first = values.expressions.first()?.clone();
    let braced = if path == 0 && values.count == 1 {
        format!("`{head}{{{}}}`", code_text(&source[first.clone()]))
    } else {
        let mut each = source[start..end].to_string();
        for expression in values.expressions.iter().rev() {
            let within = expression.start - start..expression.end - start;
            let value = format!("{{{}}}", &each[within.clone()]);
            each.replace_range(within, &value);
        }
        format!("`{head}{}` or `{head}{{{whole}}}`", code_text(&each))
    };
    Some((
        range(first.start, first.end),
        range(start, end),
        format!("A value without braces can't hold an expression; write {braced}"),
    ))
}

/// The values of an unbraced construction, as the source spells them.
struct Values {
    count: usize,
    /// The ranges of those that need braces, in written order, nested ones included.
    expressions: Vec<std::ops::Range<usize>>,
    /// The end of the closing parenthesis.
    end: usize,
}

/// Reads the values of the construction whose `(` is at `open`, or `None` where they don't end.
fn values_in(source: &str, open: usize) -> Option<Values> {
    let mut values = Values {
        count: 0,
        expressions: Vec::new(),
        end: open,
    };
    let mut at = open + 1;
    loop {
        at += leading_space(&source[at..]);
        if values.count == 0 && source[at..].starts_with(')') {
            values.end = at + 1;
            return Some(values);
        }
        let end = value_end(source, at)?;
        let written = at..at + source[at..end].trim_end().len();
        if written.is_empty() {
            return None;
        }
        values.count += 1;
        // A field with its type is a declaration's, and another construction has values of its own.
        let nested = at + name_length(&source[at..]);
        if source[nested..].starts_with('(') {
            let inner = values_in(source, nested)?;
            if source[inner.end..end].trim().is_empty() {
                values.expressions.extend(inner.expressions);
            } else {
                values.expressions.push(written);
            }
        } else if !is_literal(&source[written.clone()]) {
            values.expressions.push(written);
        }
        at = end + 1;
        if source[end..].starts_with(')') {
            values.end = end + 1;
            return Some(values);
        }
    }
}

/// Where the value at `start` ends: at the `,` after it or the `)` that closes its list.
fn value_end(source: &str, start: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut depth = 0usize;
    let mut at = start;
    while at < bytes.len() {
        match bytes[at] {
            b'"' => {
                at = string_literal_end(bytes, at);
                continue;
            }
            b'(' | b'[' | b'{' => depth += 1,
            b',' | b')' if depth == 0 => return Some(at),
            b')' | b']' | b'}' => depth = depth.checked_sub(1)?,
            _ => {}
        }
        at += 1;
    }
    None
}

/// Whether `text` is something other than an expression: a literal, a name, an element or a value
/// in braces. A field with its type, `x: int`, is left to the parser too.
fn is_literal(text: &str) -> bool {
    if text.starts_with(['"', '{', '<', '#']) {
        return true;
    }
    let name = name_length(text);
    if name > 0 {
        let rest = text[name..].trim_start();
        return rest.is_empty() || rest.starts_with([':', '?']);
    }
    let number = text.strip_prefix('-').unwrap_or(text);
    number.starts_with(|c: char| c.is_ascii_digit())
        && number
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'%'))
}

fn range(start: usize, end: usize) -> TextRange {
    TextRange::new(
        TextSize::try_from(start).unwrap_or_default(),
        TextSize::try_from(end).unwrap_or_default(),
    )
}
