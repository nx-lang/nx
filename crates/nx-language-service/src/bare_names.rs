//! Names inside braces: completion of the values visible there and of the cases of the union that
//! the place expects, and how a case is written there.
//!
//! <para>What a place expects is the checker's answer, and the checker gives it for a name that is
//! neither a value nor a case. So a completion asks about the name being typed where that is one,
//! and otherwise about a name that no program has, put in its place in a copy of the
//! document.</para>

use crate::{
    positions, CompletionItem, CompletionItemKind, Declaration, DeclarationOrigin, DocumentScope,
    DocumentUri, ModuleAnalysis, ResolvedPosition, WorkspaceSnapshot,
};
use nx_hir::{ast::Expr, ExprId, Item, Name};
use nx_syntax::parse_str;
use rustc_hash::FxHashSet;
use std::sync::{Arc, OnceLock};
use text_size::{TextRange as ByteTextRange, TextSize};

/// The name put where a completion is asked for.
const ASKED: &str = "nx__completion";

impl WorkspaceSnapshot {
    /// The completions for a name in braces that a place has beyond the general ones: the cases of
    /// the union expected there, and the local values. `None` where no such name can be written.
    pub(crate) fn bare_name_completions(
        &self,
        resolved: &ResolvedPosition<'_>,
    ) -> Option<Vec<CompletionItem>> {
        if !matches!(
            resolved.context,
            positions::PositionContext::Reference { .. }
                | positions::PositionContext::Expression { .. }
                | positions::PositionContext::Unresolved
        ) {
            return None;
        }
        let source = resolved.document.source();
        let word = word_at(source, resolved.offset);
        let before = &source[..usize::from(word.start())];
        let written = &source[word];
        if before.ends_with('.')
            || written.starts_with(|c: char| c.is_ascii_digit())
            || before.matches('{').count() <= before.matches('}').count()
        {
            return None;
        }
        let tree = parse_str(source, resolved.document.identity.as_str()).tree?;
        if positions::in_prose(&tree, resolved.offset) {
            return None;
        }

        let uri = &resolved.document.uri;
        let is_asked = |analysis: &ModuleAnalysis, id: ExprId| {
            let is_no_case = &analysis.artifact().names_that_are_no_case;
            is_no_case.contains_key(&id) && analysis.lowered_module().expr_span(id) == word
        };
        let typed = self.module_analysis(uri).and_then(|analysis| {
            let lowered = analysis.lowered_module();
            let found = lowered
                .exprs()
                .map(|(id, _)| id)
                .find(|id| is_asked(&analysis, *id));
            let found = found?;
            Some((analysis, found))
        });
        let (analysis, name) = match typed {
            Some(typed) => typed,
            None => {
                let after = &source[usize::from(word.end())..];
                let asked = self.with_source(resolved, format!("{before}{ASKED}{after}"));
                let analysis = asked.module_analysis(uri)?;
                let name = asked_name(&analysis)?;
                (analysis, name)
            }
        };

        let artifact = analysis.artifact();
        let locals = nx_hir::locals_visible_at(artifact.prepared_module.as_deref()?, name);
        let mut items = match artifact.names_that_are_no_case.get(&name) {
            Some(union) => {
                let origin = union.origin()?;
                let origin = (origin.module_identity().to_string(), origin.definition_id());
                let scope = &resolved.scope;
                case_items(&CaseNames::new(scope, &origin, &locals), scope, &origin)
            }
            None => Vec::new(),
        };
        items.extend(locals.into_iter().map(|local| CompletionItem {
            label: local.as_str().to_string(),
            kind: CompletionItemKind::Declaration,
            detail: None,
            documentation: None,
        }));
        Some(items)
    }

    /// The text that writes `case` in place of the bare case at `span`, which stands in braces: its
    /// name, qualified where a visible value has it. `None` where the document can't name it.
    pub(crate) fn case_in_braces(
        &self,
        uri: &DocumentUri,
        span: ByteTextRange,
        case: &str,
    ) -> Option<String> {
        let analysis = self.module_analysis(uri)?;
        let lowered = analysis.lowered_module();
        let (at, origin) = lowered.exprs().find_map(|(id, expr)| match expr {
            Expr::ResolvedUnionCase {
                module_identity,
                definition_id,
                ..
            } if lowered.expr_span(id) == span => {
                Some((id, (module_identity.clone(), *definition_id)))
            }
            _ => None,
        })?;
        let prepared = analysis.artifact().prepared_module.as_deref()?;
        let locals = nx_hir::locals_visible_at(prepared, at);
        let scope = self.document_scope(self.document(uri)?.identity.as_str());
        CaseNames::new(&scope, &origin, &locals).spell(case)
    }

    /// This snapshot with `source` as the text of the document that `resolved` is in.
    fn with_source(&self, resolved: &ResolvedPosition<'_>, source: String) -> Self {
        let mut documents = self.documents.clone();
        for document in &mut documents {
            if document.uri == resolved.document.uri {
                document.source = Arc::from(source.as_str());
            }
        }
        Self {
            documents,
            by_uri: self.by_uri.clone(),
            by_identity: self.by_identity.clone(),
            declarations: OnceLock::new(),
            build_context: self.build_context.clone(),
        }
    }
}

/// The asked name's expression, preferring the one that was looked up in a union.
fn asked_name(analysis: &ModuleAnalysis) -> Option<ExprId> {
    let is_no_case = &analysis.artifact().names_that_are_no_case;
    analysis
        .lowered_module()
        .exprs()
        .filter(|(_, expr)| matches!(expr, Expr::Ident(name) if name.as_str() == ASKED))
        .map(|(id, _)| id)
        .max_by_key(|id| is_no_case.contains_key(id))
}

/// How the cases of one union are written in braces at one place.
struct CaseNames<'a> {
    /// The names of the values visible there, which a bare name is before it is a case.
    values: FxHashSet<&'a str>,
    /// The name that the document has for the union, if it has one.
    union: Option<&'a str>,
}

impl<'a> CaseNames<'a> {
    fn new(scope: &'a DocumentScope, union: &DeclarationOrigin, locals: &'a [Name]) -> Self {
        let is_value = |declaration: &Declaration| {
            let item = scope.item(declaration);
            matches!(item, Some(Item::Value(_) | Item::Function(_)))
        };
        let values = (scope.visible.iter())
            .filter(|(_, declaration)| is_value(declaration))
            .map(|(name, _)| name.as_str())
            .chain(locals.iter().map(Name::as_str))
            .collect();
        let union = (scope.visible.iter())
            .filter(|(_, declaration)| declaration.origin == *union)
            .map(|(name, _)| name.as_str())
            .min_by_key(|name| (name.len(), *name));
        Self { values, union }
    }

    /// `case` as its bare name, or qualified where that is a value's. `None` where it would have to
    /// be qualified and the document has no name for the union.
    fn spell(&self, case: &str) -> Option<String> {
        if self.values.contains(case) {
            return Some(format!("{}.{case}", self.union?));
        }
        Some(case.to_string())
    }
}

/// The cases of the union declared at `origin` that a name alone writes, spelled by `names`.
fn case_items(
    names: &CaseNames<'_>,
    scope: &DocumentScope,
    origin: &DeclarationOrigin,
) -> Vec<CompletionItem> {
    let Some(union) = scope.workspace.by_origin.get(origin) else {
        return Vec::new();
    };
    (union.members.iter())
        .filter_map(|case| {
            Some(CompletionItem {
                label: names.spell(case)?,
                kind: CompletionItemKind::Member,
                detail: None,
                documentation: union.member_docs.get(case).cloned(),
            })
        })
        .collect()
}

/// The range of the identifier that `offset` is in or at an end of, or the empty range there.
fn word_at(source: &str, offset: usize) -> ByteTextRange {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let start = source[..offset]
        .rfind(|c: char| !is_word(c))
        .map_or(0, |index| {
            index + source[index..].chars().next().map_or(1, char::len_utf8)
        });
    let end = source[offset..]
        .find(|c: char| !is_word(c))
        .map_or(source.len(), |index| offset + index);
    ByteTextRange::new(TextSize::from(start as u32), TextSize::from(end as u32))
}
