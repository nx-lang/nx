//! Spreads, `...look`, whose operand the grammar has no place for: one that needs braces, and none.
//!
//! The parser gives up at such an operand and says only that something is unexpected there, so this
//! reads the source around each `...` of a file that has a parse error.

use crate::validation::is_within;
use crate::SyntaxTree;
use nx_diagnostics::{Diagnostic, Label, TextSpan};
use text_size::{TextRange, TextSize};

/// The code of a spread whose operand is missing or needs braces.
pub(crate) const INVALID_SPREAD: &str = "invalid-spread";

/// Reports each `...` in a property list that no operand, or one that needs braces, follows.
pub(crate) fn validate_spreads(
    tree: &SyntaxTree,
    file_name: &str,
    prose: &[TextRange],
    diagnostics: &mut Vec<Diagnostic>,
) {
    if !tree.root().has_error() {
        return;
    }
    let source = tree.source();
    let mut from = 0;
    while let Some(found) = source[from..].find("...") {
        let start = from + found;
        let after = start + 3;
        from = after;
        if is_within(prose, start) || is_function_type(source, start) {
            continue;
        }
        let gap = source[after..].len() - source[after..].trim_start().len();
        let rest = &source[after + gap..];
        let (message, end) = match operand(rest) {
            Operand::Fits => continue,
            Operand::Missing { taken } => (
                "A spread needs a value: write `...look`, or `...{look}` around a longer expression"
                    .to_string(),
                if taken == 0 { after } else { after + gap + taken },
            ),
            Operand::NeedsBraces(text) => (
                format!(
                    "A spread takes a name or a dotted path; put anything else in braces: \
                     `...{{{text}}}`"
                ),
                after + gap + text.len(),
            ),
        };
        diagnostics.push(
            Diagnostic::error(INVALID_SPREAD)
                .with_message(message)
                .with_label(Label::primary(file_name, span(start, end)))
                .build(),
        );
        from = end;
    }
}

/// `<function ... />` is a function type whose parameters are not stated.
fn is_function_type(source: &str, start: usize) -> bool {
    source[..start].trim_end().ends_with("<function")
}

enum Operand<'s> {
    /// What the grammar takes.
    Fits,
    /// None. The parser took the first `taken` bytes that follow, the next entry's name, for it.
    Missing {
        taken: usize,
    },
    NeedsBraces(&'s str),
}

fn operand(rest: &str) -> Operand<'_> {
    if rest.starts_with('{') {
        return Operand::Fits;
    }
    if rest.is_empty()
        || ["/>", ">", "}", "=", ".", ",", "</"]
            .iter()
            .any(|end| rest.starts_with(end))
    {
        return Operand::Missing { taken: 0 };
    }
    let path = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '.')))
        .unwrap_or(rest.len());
    let starts_path = rest.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_');
    if starts_path {
        let next = &rest[path..];
        let operator = next.trim_start();
        // `... padding=1` reads `padding` as the operand.
        if operator.starts_with('=') && !operator.starts_with("==") && !operator.starts_with("=>") {
            return Operand::Missing {
                taken: rest.len() - operator.len() + 1,
            };
        }
        // A name is followed by the next entry or the end of the tag. A call's parenthesis touches
        // the name; one that doesn't can start the next arm of a condition list.
        let continues = next.starts_with(['(', '[', '?'])
            || (!operator.starts_with("/>")
                && !operator.starts_with("//")
                && !operator.starts_with("/*")
                && operator.starts_with(['+', '-', '*', '/', '%', '?', '&', '|', '!']))
            || operator.starts_with("==")
            || operator.starts_with("with ");
        if !continues {
            return Operand::Fits;
        }
    }
    let text = rest[..operand_end(rest)].trim_end();
    if text.is_empty() {
        Operand::Missing { taken: 0 }
    } else {
        Operand::NeedsBraces(text)
    }
}

/// Where the expression at the start of `rest` ends: before the next entry, or the end of the tag
/// or the line.
fn operand_end(rest: &str) -> usize {
    if rest.starts_with('<') {
        return rest.find("/>").map_or(rest.len(), |end| end + 2);
    }
    let mut depth = 0usize;
    let mut quoted = false;
    for (at, c) in rest.char_indices() {
        match c {
            '"' => quoted = !quoted,
            _ if quoted => {}
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' if depth > 0 => depth -= 1,
            ')' | ']' | '}' | '>' if depth == 0 => return at,
            '/' if depth == 0 && rest[at..].starts_with("/>") => return at,
            '\n' if depth == 0 => return at,
            c if depth == 0 && c.is_whitespace() && starts_entry(rest[at..].trim_start()) => {
                return at;
            }
            _ => {}
        }
    }
    rest.len()
}

/// Whether `text` starts with `name=`, `...` or `if`, as an entry of a property list does.
fn starts_entry(text: &str) -> bool {
    let name = text
        .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-')))
        .unwrap_or(text.len());
    let next = &text[name..];
    text.starts_with("...")
        || (name == 2 && text.starts_with("if"))
        || (name > 0 && next.starts_with('=') && !next.starts_with("=="))
}

fn span(start: usize, end: usize) -> TextSpan {
    TextSpan::new(
        TextSize::try_from(start).unwrap_or_default(),
        TextSize::try_from(end).unwrap_or_default(),
    )
}
