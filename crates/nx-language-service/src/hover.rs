//! Renders hover content as markdown written in NX.
//!
//! <para>A hover is read, not parsed, but what it shows is code: a signature, a type, a field
//! list. Showing that as prose asks the reader to translate it back into the language they are
//! writing. Everything here emits a fenced `nx` block instead, spelled the way an author would
//! write the declaration, so a client that highlights NX highlights the hover too.</para>
//!
//! <para>Not every position has an NX spelling. A parameter, a record field, and a union case are
//! written inside a declaration and have no standalone form, so those carry a parenthesized kind
//! prefix — TypeScript's convention, and visibly not NX, so it cannot be mistaken for one. See
//! design D7.</para>

use nx_hir::{
    ast::{Expr, TypeRef},
    Component, Doc, Function, Item, Name, RecordDef, RecordField, TypeAlias, UnionDef, UnitsClause,
};
use nx_types::{ImplicitCase, ResolvedDocLink, Type, UnitLiteral, UnitMeaning};

use crate::{type_ref_display, DocumentSymbolKind};

/// The fragment reported for an expression: the union case it *is*, or else the type it has.
///
/// <para>An expression whose type is a union case is not always a union case. `admin` written at a
/// site expecting `Role` is one; a value declared `let chosen: Role = admin` and then read is not,
/// and reporting `(case) Role.admin` for a read of it would name the wrong thing. What tells them
/// apart is the expression node, not the type: a bare name resolved against its site and a
/// qualified `Role.admin` are cases, and an identifier bound to one is a use of it.</para>
pub(crate) fn expression_fragment(expr: &Expr, ty: &Type) -> String {
    union_case_expression(expr, ty).unwrap_or_else(|| ty.to_string())
}

/// What a number written with a unit means at its site: `(number) 1500: float64 where …` for
/// `1.5s`, or `<Length.px value=12 />` for `12px`.
pub(crate) fn unit_literal(literal: &UnitLiteral) -> String {
    match &literal.meaning {
        UnitMeaning::Number(_) => prefixed("number", format!("{}: {}", literal.value, literal.ty)),
        UnitMeaning::Case { case, field, .. } => format!(
            "<{}.{} {field}={} />",
            case.type_name, case.member, literal.value
        ),
    }
}

/// The case a plain value is read as, in a sentence that follows what the value is on its own.
pub(crate) fn implicit_case_note(read: &ImplicitCase) -> String {
    let union = read.case.type_name.as_str();
    format!(
        "{} as `{union}.{}`, the implicit case of `{union}`.",
        if read.each {
            "Each item is read"
        } else {
            "Read"
        },
        read.case.member
    )
}

/// A `units` clause with the space before it, or nothing.
fn units_suffix(units: Option<&UnitsClause>, on_alias: bool) -> String {
    units.map_or_else(String::new, |units| {
        format!(" {}", units.spelling(on_alias))
    })
}

/// An alias's target as the alias writes it, with its units: `float64 units { ms  s=1000 }`.
pub(crate) fn alias_target(alias: &TypeAlias) -> String {
    format!(
        "{}{}",
        type_ref_display(&alias.ty),
        units_suffix(alias.units.as_ref(), true)
    )
}

/// `(case) Role.admin` where the expression is a union case written as one.
pub(crate) fn union_case_expression(expr: &Expr, ty: &Type) -> Option<String> {
    let Type::UnionCase(case_ty) = ty else {
        return None;
    };
    matches!(
        expr,
        Expr::ContextualName { .. } | Expr::ResolvedUnionCase { .. } | Expr::Member { .. }
    )
    .then(|| union_case(case_ty.union.as_str(), case_ty.case.as_str()))
}

/// Documentation as hover shows it: each doc link that resolved, in `resolved`, as its path in a
/// code span; every other link as written.
pub(crate) fn render_doc(doc: &Doc, resolved: &[ResolvedDocLink]) -> String {
    doc.replace_links(|link| {
        resolved
            .iter()
            .any(|resolved| resolved.span == link.span)
            .then(|| link.code_span())
    })
}

/// Hover content with documentation after it: the fragment first and unchanged, then a blank line
/// and the documentation. No documentation leaves the content as it was.
pub(crate) fn with_doc(content: String, doc: Option<&str>) -> String {
    match doc {
        Some(doc) if !doc.trim().is_empty() => format!("{content}\n\n{}", doc.trim_end()),
        _ => content,
    }
}

/// Wraps one NX fragment in the fenced block hover content is made of.
pub(crate) fn fenced(nx: impl AsRef<str>) -> String {
    format!("```nx\n{}\n```", nx.as_ref().trim_end())
}

/// A parenthesized kind prefix on a fragment that has no NX spelling of its own — design D7.
fn prefixed(kind: &str, rest: impl AsRef<str>) -> String {
    format!("({}) {}", kind, rest.as_ref())
}

/// The `?` between an optional property's name and its colon, or nothing.
///
/// <para>The mark is the property's, not its type's: `subtitle?:string` declares a property that
/// may be omitted, and reads as `string?`. Hover spells the declaration, so the mark goes where the
/// author wrote it.</para>
pub(crate) fn optional_mark(optional: bool) -> &'static str {
    if optional {
        "?"
    } else {
        ""
    }
}

/// `subtitle?: string`: one property or parameter as hover and completion show it, with the mark on
/// the name. Both call this, so the two cannot drift apart.
pub(crate) fn signature(name: &str, optional: bool, ty: &str) -> String {
    format!("{}{}: {}", name, optional_mark(optional), ty)
}

/// A declaration spelled the way its author wrote it, read from HIR.
///
/// <para>The item is the declaration itself, so this is the one place that knows an element-style
/// function from a plain one without guessing from source text.</para>
pub(crate) fn item_signature(
    item: &Item,
    kind: DocumentSymbolKind,
    inferred: Option<&str>,
) -> String {
    match item {
        Item::Function(function) => function_signature(function, kind),
        Item::Component(component) => component_signature(component),
        Item::Record(record) => record_signature(record),
        Item::Union(union_def) => union_signature(union_def),
        Item::TypeAlias(alias) => {
            format!("type {} = {}", alias.name.as_str(), alias_target(alias))
        }
        // A value's written annotation is what the author chose; only an unannotated one falls
        // back to what analysis inferred — design D5.
        Item::Value(value) => match value.ty.as_ref().map(type_ref_display).as_deref() {
            Some(ty) => format!("let {}: {}", value.name.as_str(), ty),
            None => match inferred {
                Some(ty) => format!("let {}: {}", value.name.as_str(), ty),
                None => format!("let {}", value.name.as_str()),
            },
        },
    }
}

/// A callable signature using its source declaration keyword and calling form.
/// The projection's kind selects element versus parenthesized rendering; the HIR marker preserves
/// `external` even for declarations with no registered runtime body.
fn function_signature(function: &Function, kind: DocumentSymbolKind) -> String {
    let keyword = if function.is_external {
        "external"
    } else {
        "let"
    };
    let return_type = function
        .return_type
        .as_ref()
        .map(|ty| format!(": {}", type_ref_display(ty)))
        .unwrap_or_default();

    if kind == DocumentSymbolKind::Component {
        return format!(
            "{keyword} {}{}",
            tag_signature(
                function.name.as_str(),
                function.params.iter().map(|param| (
                    param.name.as_str(),
                    param.optional,
                    &param.ty
                )),
            ),
            return_type
        );
    }

    let params = function
        .params
        .iter()
        .map(|param| {
            format!(
                "{}{}:{}",
                param.name.as_str(),
                optional_mark(param.optional),
                type_ref_display(&param.ty)
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "{keyword} {}({}){}",
        function.name.as_str(),
        params,
        return_type
    )
}

/// `component <Panel title:string />`, with the modifiers the declaration carries.
fn component_signature(component: &Component) -> String {
    let mut prefix = String::new();
    if component.is_abstract {
        prefix.push_str("abstract ");
    }
    if component.is_external {
        prefix.push_str("external ");
    }
    format!(
        "{}component {}",
        prefix,
        tag_signature(
            component.name.as_str(),
            component.props.iter().map(|property| (
                property.name.as_str(),
                property.optional,
                &property.ty
            )),
        )
    )
}

/// `<Panel title:string subtitle?:string />` — the tag with the properties it accepts.
fn tag_signature<'a>(
    name: &str,
    properties: impl Iterator<Item = (&'a str, bool, &'a TypeRef)>,
) -> String {
    let properties = properties
        .map(|(property, optional, ty)| {
            format!(
                "{}{}:{}",
                property,
                optional_mark(optional),
                type_ref_display(ty)
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    if properties.is_empty() {
        return format!("<{} />", name);
    }
    format!("<{} {} />", name, properties)
}

/// `type User extends UserBase = { … }`, one field per line.
fn record_signature(record: &RecordDef) -> String {
    let keyword = if record.is_action() { "action" } else { "type" };
    let mut head = String::new();
    if record.is_abstract() {
        head.push_str("abstract ");
    }
    head.push_str(keyword);
    head.push(' ');
    head.push_str(record.name.as_str());
    if let Some(base) = record.base.as_ref() {
        head.push_str(" extends ");
        head.push_str(base.as_str());
    }

    if record.positional {
        let fields =
            (record.properties.iter()).map(|field| (&field.name, field.optional, &field.ty));
        let one_line = format!("{head} = ({})", field_list(fields));
        if one_line.len() <= 72 {
            return one_line;
        }
        let lines = (record.properties.iter())
            .map(|field| format!("  {}", field_signature(field)))
            .collect::<Vec<_>>();
        return format!("{head} = (\n{}\n)", lines.join(",\n"));
    }

    // The key clause is the body's first line, as the author writes it. A generic record's
    // parameters are declared before every field, and reading the declaration without them would
    // leave an applied type's argument unexplained.
    let mut lines = record
        .key
        .as_ref()
        .map(|key| format!("  {}", key_clause_text(key)))
        .into_iter()
        .collect::<Vec<_>>();
    lines.extend(
        record
            .type_params
            .iter()
            .map(|param| format!("  {}:type", param.name.as_str())),
    );
    lines.extend(
        record
            .properties
            .iter()
            .map(|field| format!("  {}", field_signature(field))),
    );

    if lines.is_empty() {
        return format!("{} = {{ }}", head);
    }
    format!("{} = {{\n{}\n}}", head, lines.join("\n"))
}

/// A key clause as the style guide writes it: `key email`, or `key { workspace email }`.
pub(crate) fn key_clause_text(key: &nx_hir::KeyClause) -> String {
    match key.fields.as_slice() {
        [field] => format!("key {}", field.name.as_str()),
        fields => format!(
            "key {{ {} }}",
            fields
                .iter()
                .map(|field| field.name.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        ),
    }
}

/// Fields as they are declared in parentheses: `degrees: float64, about?: Point`.
pub(crate) fn field_list<'a>(
    fields: impl Iterator<Item = (&'a Name, bool, &'a TypeRef)>,
) -> String {
    fields
        .map(|(name, optional, ty)| signature(name.as_str(), optional, &type_ref_display(ty)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// One record field's name and declared type: `name: string`, or `subtitle?: string`.
///
/// <para>Not its default. `RecordField::default` is an `ExprId`, and turning one back into the NX
/// an author wrote needs an expression renderer this crate does not have — rendering only the
/// literal ones would make the hover's fidelity depend on what the default happens to be. The
/// omission is uniform instead.</para>
fn field_signature(field: &RecordField) -> String {
    signature(
        field.name.as_str(),
        field.optional,
        &type_ref_display(&field.ty),
    )
}

/// `type Role = admin | guest`, or one bar-led case per line where that does not fit.
///
/// <para>The house style is the language's: a one-line union omits the leading bar, a multi-line
/// one carries a bar on every case, and a single-case union always keeps its bar, because
/// `type Wrapper = only` is a type alias rather than a union.</para>
fn union_signature(union_def: &UnionDef) -> String {
    let mut head = format!("type {}", union_def.name.as_str());
    if let Some(base) = union_def.base.as_ref() {
        head.push_str(" extends ");
        head.push_str(base.as_str());
    }

    let cases = union_def
        .cases
        .iter()
        .map(|case| {
            let implicit = match case.implicit {
                Some(_) => "implicit ",
                None => "",
            };
            if case.fields.is_empty() {
                return format!("{implicit}{}", case.name.as_str());
            }
            if case.positional {
                let fields =
                    (case.fields.iter()).map(|field| (&field.name, field.optional, &field.ty));
                return format!(
                    "{implicit}{}({}){}",
                    case.name,
                    field_list(fields),
                    units_suffix(case.units.as_ref(), false)
                );
            }
            let fields = case
                .fields
                .iter()
                .map(|field| {
                    format!(
                        "{}{}:{}",
                        field.name.as_str(),
                        optional_mark(field.optional),
                        type_ref_display(&field.ty)
                    )
                })
                .collect::<Vec<_>>()
                .join(" ");
            format!(
                "{implicit}{} {{ {} }}{}",
                case.name.as_str(),
                fields,
                units_suffix(case.units.as_ref(), false)
            )
        })
        .collect::<Vec<_>>();

    if cases.is_empty() {
        return head;
    }

    let one_line = format!("{} = {}", head, cases.join(" | "));
    if cases.len() > 1 && one_line.len() <= 72 && !one_line.contains('{') {
        return one_line;
    }
    let listed = cases
        .iter()
        .map(|case| format!("  | {}", case))
        .collect::<Vec<_>>()
        .join("\n");
    format!("{} =\n{}", head, listed)
}

/// `(parameter) count: int`, or `(parameter) count?: int` for an optional parameter.
pub(crate) fn parameter(name: &str, optional: bool, ty: &str) -> String {
    prefixed("parameter", signature(name, optional, ty))
}

/// `(property) User.name: string`, or `(property) User.subtitle?: string` for an optional one.
pub(crate) fn property(qualifier: Option<&str>, name: &str, optional: bool, ty: &str) -> String {
    let name = match qualifier {
        Some(qualifier) => format!("{}.{}", qualifier, name),
        None => name.to_string(),
    };
    prefixed("property", signature(&name, optional, ty))
}

/// `(type parameter) Range.T`.
pub(crate) fn type_parameter(owner: &str, name: &str) -> String {
    prefixed("type parameter", format!("{}.{}", owner, name))
}

/// `(case) LoadState.failed`.
pub(crate) fn union_case(union: &str, case: &str) -> String {
    prefixed("case", format!("{}.{}", union, case))
}

/// `(primitive type) int` and `(built-in type) Element`.
pub(crate) fn builtin_type(kind: &str, name: &str) -> String {
    prefixed(kind, name)
}

/// The bare `(built-in type)` label, for a built-in that does have a declaration to show beneath it.
pub(crate) fn builtin_type_label(kind: &str) -> String {
    format!("({})", kind)
}

/// `fragment` under `(standard library @nx/agent)` when `module_identity` is a module of a
/// standard library, and `fragment` alone otherwise.
pub(crate) fn with_origin_label(module_identity: &str, fragment: String) -> String {
    match nx_program::standard_library_for_module(module_identity) {
        Some(library) => format!("(standard library {})\n{fragment}", library.root),
        None => fragment,
    }
}
