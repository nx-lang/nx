//! Numbers with a suffix, `50%` or `1.5s`, and the `units` clauses that list the suffixes a type
//! takes: how a literal's text splits, and what is wrong with one that parses.

use crate::{SyntaxKind, SyntaxNode, SyntaxTree};
use nx_diagnostics::{Diagnostic, Label};
use text_size::{TextRange, TextSize};

/// The code of every diagnostic about a suffix that no type could accept where it is written.
pub(crate) const INVALID_NUMBER_SUFFIX: &str = "invalid-number-suffix";

const INVALID_UNITS: &str = "invalid-units";

/// Splits a suffixed literal's text into its number and its suffix: `1.5s` into `1.5` and `s`.
///
/// <para>The text may start with `-`, which stays with the number. `None` when it holds no suffix,
/// or no number before one.</para>
///
/// ```
/// use nx_syntax::split_suffixed_literal;
///
/// assert_eq!(split_suffixed_literal("1.5e3ms"), Some(("1.5e3", "ms")));
/// assert_eq!(split_suffixed_literal("-90deg"), Some(("-90", "deg")));
/// assert_eq!(split_suffixed_literal("50%"), Some(("50", "%")));
/// assert_eq!(split_suffixed_literal("1.5e3"), None);
/// ```
pub fn split_suffixed_literal(text: &str) -> Option<(&str, &str)> {
    let bytes = text.as_bytes();
    let digits = |mut at: usize| {
        while bytes.get(at).is_some_and(u8::is_ascii_digit) {
            at += 1;
        }
        at
    };
    let start = usize::from(text.starts_with('-'));
    let mut end = digits(start);
    if end == start {
        return None;
    }
    if bytes.get(end) == Some(&b'.') && digits(end + 1) > end + 1 {
        end = digits(end + 1);
        if matches!(bytes.get(end), Some(b'e' | b'E')) {
            let exponent = end + 1 + usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
            if digits(exponent) > exponent {
                end = digits(exponent);
            }
        }
    }
    (end < text.len()).then(|| text.split_at(end))
}

/// Whether `name` can name a unit: `%`, or ASCII letters alone.
pub fn is_unit_name(name: &str) -> bool {
    name == "%" || (!name.is_empty() && name.bytes().all(|b| b.is_ascii_alphabetic()))
}

/// Reports each suffixed literal that is wrong wherever its type comes from, and each malformed
/// `units` clause.
pub(crate) fn validate_unit_literals(
    tree: &SyntaxTree,
    file_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut pending = vec![tree.root()];
    while let Some(node) = pending.pop() {
        match node.kind() {
            SyntaxKind::SUFFIXED_LITERAL => {
                validate_suffix(&node, tree.source(), file_name, diagnostics)
            }
            SyntaxKind::UNITS_CLAUSE => validate_units_clause(&node, file_name, diagnostics),
            _ => {}
        }
        pending.extend(node.children());
    }
}

fn validate_suffix(
    literal: &SyntaxNode,
    source: &str,
    file_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let text = literal.text();
    let Some((number, suffix)) = split_suffixed_literal(text) else {
        return;
    };
    let mut report = |end: usize, message: String, label: &str| {
        let range = TextRange::new(literal.span().start(), byte_offset(end));
        diagnostics.push(
            Diagnostic::error(INVALID_NUMBER_SUFFIX)
                .with_message(message)
                .with_label(Label::primary(file_name, range).with_message(label))
                .build(),
        );
    };
    let end = literal.end_byte();
    let rest = &source[end..];

    if suffix == "%" {
        if let Some(operand) = negated_operand(rest) {
            report(
                end + "-".len() + operand.len(),
                format!(
                    "`{text}-{operand}` can be read two ways; write `{number} % -{operand}` for a \
                     remainder, or `{text} - {operand}` to subtract from a percentage"
                ),
                "needs spaces to say which",
            );
            return;
        }
        if let Some(operand) = glued_operand(rest) {
            report(
                end + operand.len(),
                format!(
                    "`{text}` is a percentage, so nothing may follow it directly; write `{number} % {operand}` for a remainder"
                ),
                "a remainder needs spaces around `%`",
            );
            return;
        }
    } else if let Some(length) = exponent_length(suffix, rest) {
        let exponent = &source[end - suffix.len()..end - suffix.len() + length];
        // `1e3`, not `1.0e`, whose number already has the fraction an exponent needs.
        if !number.contains('.') {
            report(
                end - suffix.len() + length,
                format!("A number with an exponent needs a fraction; write `{number}.0{exponent}`"),
                "no fraction before the exponent",
            );
            return;
        }
    } else if number == "0"
        && suffix.starts_with(['x', 'X'])
        && suffix[1..].starts_with(|c: char| c.is_ascii_hexdigit())
    {
        report(
            end,
            format!("A hexadecimal number takes no suffix, so `{text}` is not a number"),
            "not a hexadecimal digit or a unit",
        );
        return;
    }

    if !is_unit_name(suffix) {
        report(
            end,
            format!("`{suffix}` is not a unit; a unit is `%` or letters"),
            "digits and `_` cannot be part of a unit",
        );
        return;
    }

    let mut ancestor = literal.parent();
    while let Some(node) = ancestor {
        let place = match node.kind() {
            SyntaxKind::WHERE_CLAUSE => "A `where` clause",
            SyntaxKind::PATTERN => "A match pattern",
            SyntaxKind::UNIT_DEFINITION => "A unit's factor",
            // A pattern's terms belong to a `where` clause or to a match pattern above them.
            SyntaxKind::NUMERIC_PATTERN
            | SyntaxKind::RANGE_PATTERN
            | SyntaxKind::COMPARISON_PATTERN
            | SyntaxKind::SIGNED_NUMERIC_LITERAL
            | SyntaxKind::LITERAL => {
                ancestor = node.parent();
                continue;
            }
            _ => break,
        };
        report(
            end,
            format!("{place} takes a plain number, not one with a unit like `{text}`"),
            "write the number it stands for",
        );
        return;
    }
}

/// The operand of a minus sign written straight after `%`, as the `n` of `10%-n`, or `None` when it
/// can only be subtracted, as `10%` in `50%-10%`.
fn negated_operand(rest: &str) -> Option<&str> {
    let after = rest.strip_prefix('-')?;
    if !after.starts_with(|c: char| c.is_ascii_digit()) {
        return glued_operand(after);
    }
    let length = number_length(after);
    let has_unit =
        after[length..].starts_with(|c: char| c == '%' || c == '_' || c.is_ascii_alphanumeric());
    (!has_unit).then_some(&after[..length])
}

/// The length of the number that `text`, which starts with a digit, spells before any unit.
fn number_length(text: &str) -> usize {
    let digits = |from: usize, digit: fn(&u8) -> bool| {
        text.as_bytes()[from..]
            .iter()
            .take_while(|b| digit(b))
            .count()
    };
    if text.starts_with("0x") || text.starts_with("0X") {
        let hex = digits(2, u8::is_ascii_hexdigit);
        return if hex > 0 { 2 + hex } else { 1 };
    }
    let whole = digits(0, u8::is_ascii_digit);
    if !text[whole..].starts_with('.') {
        return whole;
    }
    let fraction = digits(whole + 1, u8::is_ascii_digit);
    if fraction == 0 {
        return whole;
    }
    let end = whole + 1 + fraction;
    if !text[end..].starts_with(['e', 'E']) {
        return end;
    }
    let sign = usize::from(text[end + 1..].starts_with(['+', '-']));
    match digits(end + 1 + sign, u8::is_ascii_digit) {
        0 => end,
        exponent => end + 1 + sign + exponent,
    }
}

/// The operand written straight after `%`, as `3`, `n` or `(n)`, or `None` when nothing that could
/// be one follows.
fn glued_operand(rest: &str) -> Option<&str> {
    let first = rest.bytes().next()?;
    if first == b'(' {
        let mut depth = 0usize;
        for (at, byte) in rest.bytes().enumerate() {
            match byte {
                b'(' => depth += 1,
                b')' => depth -= 1,
                b'\n' => break,
                _ => {}
            }
            if depth == 0 {
                return Some(&rest[..=at]);
            }
        }
        return Some("(");
    }
    let length = rest
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.'))
        .count();
    // `50%..100%` is a range of two percentages.
    let operand = rest[..length].split("..").next().unwrap_or_default();
    let operand = operand.trim_end_matches('.');
    (first.is_ascii_alphanumeric() || first == b'_').then_some(operand)
}

/// The length of the exponent a suffix spells, `e3`, or starts, `e` before `-3`.
fn exponent_length(suffix: &str, rest: &str) -> Option<usize> {
    let after = suffix.strip_prefix(['e', 'E'])?;
    if !after.is_empty() {
        return after
            .bytes()
            .all(|b| b.is_ascii_digit())
            .then_some(suffix.len());
    }
    let digits = rest.strip_prefix(['+', '-'])?;
    let count = digits.bytes().take_while(u8::is_ascii_digit).count();
    (count > 0).then_some(suffix.len() + 1 + count)
}

fn validate_units_clause(clause: &SyntaxNode, file_name: &str, diagnostics: &mut Vec<Diagnostic>) {
    let units: Vec<SyntaxNode> = clause
        .children()
        .filter(|child| child.kind() == SyntaxKind::UNIT_DEFINITION)
        .collect();
    let mut report = |range: TextRange, message: String, label: &str| {
        diagnostics.push(
            Diagnostic::error(INVALID_UNITS)
                .with_message(message)
                .with_label(Label::primary(file_name, range).with_message(label))
                .build(),
        );
    };
    let case = clause
        .parent()
        .filter(|parent| parent.kind() == SyntaxKind::UNION_CASE);
    if let (Some(optional), Some(case)) = (clause.child_by_field("optional"), case) {
        let name = case.child_by_field("name").map_or("", |name| name.text());
        let advice = if case.child_by_field("implicit").is_some() {
            format!(
                "`implicit` already lets a plain number be the case `{name}`; leave `optional` out"
            )
        } else {
            format!(
                "`optional` belongs on a numeric type's units; to let a plain number be this case, \
                 write `implicit {name}`"
            )
        };
        report(optional.span(), advice, "not on a union case");
    }
    if units.is_empty() && !clause.has_error() {
        report(
            clause.span(),
            "A `units` clause lists at least one unit, as in `units { px }`".to_string(),
            "no units",
        );
    }

    let mut seen: Vec<&str> = Vec::new();
    for unit in units {
        let Some(name) = unit.child_by_field("name") else {
            continue;
        };
        if !is_unit_name(name.text()) {
            report(
                name.span(),
                format!(
                    "`{}` cannot name a unit; a unit is `%` or letters",
                    name.text()
                ),
                "not a unit",
            );
        } else if seen.contains(&name.text()) {
            report(
                name.span(),
                format!("The unit `{}` is listed twice", name.text()),
                "already listed",
            );
        }
        seen.push(name.text());

        let Some(factor) = unit.child_by_field("factor") else {
            // Without a factor `8%` would store 8, which a type of fractions must not do silently.
            // A case such as `percent { … } units { % }` says by its name what it stores.
            let on_alias = clause
                .parent()
                .is_some_and(|parent| parent.kind() == SyntaxKind::TYPE_DEFINITION);
            if on_alias && name.text() == "%" {
                report(
                    unit.span(),
                    "Say how much 1% of this number is: `%=0.01` for a type that stores a \
                     fraction, where 50% is 0.5, or `%=1` for one that stores the percentage, \
                     where 50% is 50"
                        .to_string(),
                    "needs a factor",
                );
            }
            continue;
        };
        // A factor with a suffix is reported as the literal it is.
        let positive = match factor.kind() {
            SyntaxKind::SIGNED_NUMERIC_LITERAL => false,
            SyntaxKind::INT_LITERAL | SyntaxKind::REAL_LITERAL => {
                let mantissa = factor.text().split(['e', 'E']).next().unwrap_or_default();
                mantissa.bytes().any(|b| matches!(b, b'1'..=b'9'))
            }
            SyntaxKind::HEX_LITERAL => factor.text()[2..].bytes().any(|b| b != b'0'),
            _ => true,
        };
        if !positive {
            report(
                factor.span(),
                format!(
                    "A unit's factor is a positive number, so `{}` cannot be `{}`",
                    name.text(),
                    factor.text()
                ),
                "not positive",
            );
        }
    }
}

fn byte_offset(offset: usize) -> TextSize {
    TextSize::try_from(offset).expect("NX source size is limited before validation")
}
