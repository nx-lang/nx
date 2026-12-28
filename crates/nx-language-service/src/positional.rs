//! Records and cases written by position: what hover says about one and about each of its values,
//! and the completions that write one.

use crate::{
    bare_names::is_callable, hover, positions, CompletionItem, CompletionItemKind, Declaration,
    DeclarationOrigin, ModuleAnalysis, ResolvedPosition, WorkspaceSnapshot,
};
use nx_hir::{Doc, Item, Name, RecordDef, UnionCaseDef};
use nx_syntax::{parse_str, SyntaxKind, SyntaxNode, SyntaxTree};
use nx_types::{Construction, ConstructionTarget};
use text_size::TextRange as ByteTextRange;

/// The construction that a position is in, and where in it.
struct Place<'t> {
    construction: Construction,
    part: Part<'t>,
}

enum Part<'t> {
    /// The name of the record or the case, or the opening parenthesis where it has none.
    Head(ByteTextRange),
    /// The value at an index, itself and not something nested in it.
    Value(usize, SyntaxNode<'t>),
}

impl WorkspaceSnapshot {
    /// The declaration of what is constructed, on its name, or on the parenthesis that opens
    /// values without one.
    pub(crate) fn construction_hover(
        &self,
        resolved: &ResolvedPosition<'_>,
    ) -> Option<(String, ByteTextRange)> {
        let analysis = self.module_analysis(&resolved.document.uri)?;
        let tree = syntax(resolved)?;
        let place = place_at(&analysis, &tree, resolved.offset)?;
        let Part::Head(span) = place.part else {
            return None;
        };
        let scope = &resolved.scope;
        let (origin, case) = target(&place.construction)?;
        let declaration = scope.workspace.by_origin.get(&origin)?;
        let contents = match case {
            None => self.declaration_hover(scope, declaration)?,
            Some(case) => {
                let Item::Union(union) = scope.item(declaration)? else {
                    return None;
                };
                let case = union.cases.iter().find(|declared| declared.name == *case)?;
                let signature = hover::union_case(union.name.as_str(), &constructor(case));
                hover::with_doc(
                    hover::fenced(hover::with_origin_label(&origin.0, signature)),
                    declaration
                        .member_docs
                        .get(case.name.as_str())
                        .map(String::as_str),
                )
            }
        };
        Some((contents, span))
    }

    /// The field that the value at the position fills, and the value's range.
    pub(crate) fn positional_field_hover(
        &self,
        resolved: &ResolvedPosition<'_>,
    ) -> Option<(String, ByteTextRange)> {
        let analysis = self.module_analysis(&resolved.document.uri)?;
        let tree = syntax(resolved)?;
        let place = place_at(&analysis, &tree, resolved.offset)?;
        let Part::Value(index, value) = place.part else {
            return None;
        };
        let scope = &resolved.scope;
        let name = place.construction.fields.get(index)?;
        let (origin, case) = target(&place.construction)?;
        let declaration = scope.workspace.by_origin.get(&origin)?;
        let (owner, optional, ty, doc) = match (scope.item(declaration)?, case) {
            (Item::Record(record), _) => {
                let field = record.properties.iter().find(|field| field.name == *name)?;
                let owner = record.name.to_string();
                (owner, field.optional, &field.ty, field.doc.as_ref())
            }
            (Item::Union(union), Some(case)) => {
                let case = union.cases.iter().find(|declared| declared.name == *case)?;
                let field = case.fields.iter().find(|field| field.name == *name)?;
                let owner = format!("{}.{}", union.name, case.name);
                (owner, field.optional, &field.ty, field.doc.as_ref())
            }
            _ => return None,
        };
        let property = hover::property(
            Some(&owner),
            name.as_str(),
            optional,
            &crate::type_ref_display(ty),
        );
        let doc = scope.render_doc(&origin.0, doc as Option<&Doc>);
        let contents = hover::fenced(hover::with_origin_label(&origin.0, property));
        Some((hover::with_doc(contents, doc.as_deref()), value.span()))
    }

    /// The positional records that a name written at the position, in braces, can construct.
    pub(crate) fn record_constructor_completions(
        &self,
        resolved: &ResolvedPosition<'_>,
        locals: &[Name],
    ) -> Vec<CompletionItem> {
        let scope = &resolved.scope;
        let mut items: Vec<_> = (scope.visible.iter())
            .filter(|(name, _)| !is_callable(scope, locals, name))
            .filter_map(|(name, declaration)| {
                let Some(Item::Record(record)) = scope.item(declaration) else {
                    return None;
                };
                record.positional.then(|| CompletionItem {
                    label: format!("{name}()"),
                    kind: CompletionItemKind::Declaration,
                    detail: Some(record_constructor(name, record)),
                    documentation: declaration.doc.clone(),
                })
            })
            .collect();
        items.sort_by(|left, right| left.label.cmp(&right.label));
        items
    }
}

/// The completion that writes `case` with parentheses, under the name `written`.
pub(crate) fn case_constructor_item(
    union: &Declaration,
    case: &UnionCaseDef,
    written: &str,
) -> CompletionItem {
    CompletionItem {
        label: format!("{written}()"),
        kind: CompletionItemKind::Member,
        detail: Some(constructor(case)),
        documentation: union.member_docs.get(case.name.as_str()).cloned(),
    }
}

/// `rotate(degrees: float64, about?: Point)`.
fn constructor(case: &UnionCaseDef) -> String {
    let fields = (case.fields.iter()).map(|field| (&field.name, field.optional, &field.ty));
    format!("{}({})", case.name, hover::field_list(fields))
}

fn record_constructor(name: &str, record: &RecordDef) -> String {
    let fields = (record.properties.iter()).map(|field| (&field.name, field.optional, &field.ty));
    format!("{name}({})", hover::field_list(fields))
}

/// Where the declaration of what is constructed is, and the case for a union's.
fn target(construction: &Construction) -> Option<(DeclarationOrigin, Option<&Name>)> {
    let (origin, case) = match &construction.target {
        ConstructionTarget::Record(record) => (record.origin()?, None),
        ConstructionTarget::Case(case) => (case.origin.as_ref()?, Some(&case.member)),
    };
    let origin = (origin.module_identity().to_string(), origin.definition_id());
    Some((origin, case))
}

fn syntax(resolved: &ResolvedPosition<'_>) -> Option<SyntaxTree> {
    parse_str(
        resolved.document.source(),
        resolved.document.identity.as_str(),
    )
    .tree
}

/// The innermost construction by position at `offset`, unless an element or a call that isn't one
/// is between them.
fn place_at<'t>(
    analysis: &ModuleAnalysis,
    tree: &'t SyntaxTree,
    offset: usize,
) -> Option<Place<'t>> {
    let module = analysis.lowered_module();
    let construction = |node: &SyntaxNode<'_>| {
        (analysis.artifact().constructions.iter())
            .find(|(id, _)| module.expr_span(**id) == node.span())
            .map(|(_, construction)| construction.clone())
    };
    // Before a parenthesis that opens values, the position is on it, and not on the `=` or the
    // value that ends there.
    let opened = positions::ancestor_chain(tree.root(), offset + 1)
        .into_iter()
        .find(|node| node.start_byte() == offset && is_unnamed(node))
        .and_then(|node| {
            Some((
                node.children_with_tokens().next()?.span(),
                construction(&node)?,
            ))
        });
    if let Some((span, construction)) = opened {
        let part = Part::Head(span);
        return Some(Place { construction, part });
    }

    let chain = positions::ancestor_chain(tree.root(), offset);
    let (node, construction) = chain.iter().rev().find_map(|node| match node.kind() {
        SyntaxKind::CONTEXTUAL_CONSTRUCTION
        | SyntaxKind::CONSTRUCTION_EXPRESSION
        | SyntaxKind::CALL_EXPRESSION => Some(construction(node).map(|found| (*node, found))),
        kind if positions::is_element(kind) => Some(None),
        _ => None,
    })??;

    let is_at = |child: &SyntaxNode<'_>| child.start_byte() <= offset && offset <= child.end_byte();
    let name = (node.child_by_field("callee")).or_else(|| node.child_by_field("name"));
    if let Some(name) = name.filter(is_at) {
        // The qualifier of a name is not the record or the case.
        let part = Part::Head(name.span());
        let last = name.children().last().unwrap_or(name);
        return is_at(&last).then_some(Place { construction, part });
    }
    let values = (node.children())
        .filter(|child| !child.kind().is_comment() && Some(child.span()) != name.map(|n| n.span()));
    let (index, value) = (values.enumerate()).find(|(_, child)| is_at(child))?;
    let part = Part::Value(index, value);
    Some(Place { construction, part })
}

/// Whether `node` is values in parentheses without a name.
fn is_unnamed(node: &SyntaxNode<'_>) -> bool {
    match node.kind() {
        SyntaxKind::CONSTRUCTION_EXPRESSION => true,
        SyntaxKind::CONTEXTUAL_CONSTRUCTION => node.child_by_field("name").is_none(),
        _ => false,
    }
}
