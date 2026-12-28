//! Names inside braces: completion of the values visible there and of the cases of the union that
//! the place expects, and how a case is written there.
//!
//! <para>What a place expects is the checker's answer, and the checker gives it for a name that is
//! neither a value nor a case. So a completion asks about the name being typed where that is one,
//! and otherwise about a name that no program has, put in its place in a copy of the
//! document.</para>

use crate::{
    positional, positions, CompletionItem, CompletionItemKind, Declaration, DeclarationOrigin,
    DocumentScope, DocumentUri, ModuleAnalysis, ResolvedPosition, WorkspaceSnapshot,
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
        let word = name_place(resolved)?;
        let tree = parse_str(source, resolved.document.identity.as_str()).tree?;
        if !positions::in_braces(&tree, word.start().into()) {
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
                let asked = self.with_source(uri, with_asked_name(source, word));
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
        items.extend(self.record_constructor_completions(resolved, &locals));
        items.extend(locals.into_iter().map(|local| CompletionItem {
            label: local.as_str().to_string(),
            kind: CompletionItemKind::Declaration,
            detail: None,
            documentation: None,
        }));
        Some(items)
    }

    /// The completions for the place of a value in a construction by position without braces: what
    /// an attribute of the field that the value fills has. `None` anywhere else.
    pub(crate) fn positional_value_completions(
        &self,
        resolved: &ResolvedPosition<'_>,
    ) -> Option<Vec<CompletionItem>> {
        let word = name_place(resolved)?;
        let mut source = with_asked_name(resolved.document.source(), word);
        let tree = parse_str(&source, resolved.document.identity.as_str()).tree?;
        let start = usize::from(word.start());
        if !positions::in_unbraced_construction(&tree, start + 1) {
            return None;
        }
        // The first of values that are still to be written.
        for end in positions::only_unnamed_values(&tree, start + 1)
            .into_iter()
            .rev()
        {
            source.insert_str(end, ", 0");
        }
        let asked = self.with_source(&resolved.document.uri, source);
        let union = asked
            .module_analysis(&resolved.document.uri)
            .and_then(|analysis| {
                let name = asked_name(&analysis)?;
                let union = analysis.artifact().names_that_are_no_case.get(&name)?;
                let origin = union.origin()?;
                Some((origin.module_identity().to_string(), origin.definition_id()))
            });
        Some(match union {
            Some(origin) => unbraced_case_items(&resolved.scope, &origin),
            None => crate::general_completion_items(&resolved.scope),
        })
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

    /// The text that writes `case` at the byte `at` in braces, after `separator`, where nothing is
    /// written yet. `None` where no such case is expected or the document can't name it.
    pub(crate) fn case_added_in_braces(
        &self,
        uri: &DocumentUri,
        at: usize,
        separator: &str,
        case: &str,
    ) -> Option<String> {
        let document = self.document(uri)?;
        let (before, after) = document.source().split_at(at);
        let asked = self.with_source(uri, format!("{before}{separator}{ASKED}{after}"));
        let analysis = asked.module_analysis(uri)?;
        let name = asked_name(&analysis)?;
        let artifact = analysis.artifact();
        let origin = artifact.names_that_are_no_case.get(&name)?.origin()?;
        let origin = (origin.module_identity().to_string(), origin.definition_id());
        let locals = nx_hir::locals_visible_at(artifact.prepared_module.as_deref()?, name);
        let scope = self.document_scope(document.identity.as_str());
        CaseNames::new(&scope, &origin, &locals).spell(case)
    }

    /// This snapshot with `source` as the text of the document at `uri`.
    fn with_source(&self, uri: &DocumentUri, source: String) -> Self {
        let mut documents = self.documents.clone();
        for document in &mut documents {
            if document.uri == *uri {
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
        .filter(|(_, expr)| match expr {
            Expr::Ident(name) | Expr::ContextualName { name, .. } => name.as_str() == ASKED,
            _ => false,
        })
        .map(|(id, _)| id)
        .max_by_key(|id| is_no_case.contains_key(id))
}

/// How the cases of one union are written in braces at one place.
#[derive(Default)]
struct CaseNames<'a> {
    /// The names of the values visible there, which a bare name is before it is a case.
    values: FxHashSet<&'a str>,
    /// Those that can be called, which a name before parentheses is before it is a case.
    functions: FxHashSet<&'a str>,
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
        let functions = (scope.visible.keys())
            .map(String::as_str)
            .chain(locals.iter().map(Name::as_str))
            .filter(|name| is_callable(scope, locals, name))
            .collect();
        let union = (scope.visible.iter())
            .filter(|(_, declaration)| declaration.origin == *union)
            .map(|(name, _)| name.as_str())
            .min_by_key(|name| (name.len(), *name));
        Self {
            values,
            functions,
            union,
        }
    }

    /// `case` as its bare name, or qualified where that is a value's. `None` where it would have to
    /// be qualified and the document has no name for the union.
    fn spell(&self, case: &str) -> Option<String> {
        self.spell_unless(self.values.contains(case), case)
    }

    /// `case` as it is written before parentheses.
    fn spell_constructor(&self, case: &str) -> Option<String> {
        self.spell_unless(self.functions.contains(case), case)
    }

    fn spell_unless(&self, hidden: bool, case: &str) -> Option<String> {
        if hidden {
            return Some(format!("{}.{case}", self.union?));
        }
        Some(case.to_string())
    }
}

/// Whether `name` is a visible function's, or a local's, which may be one.
pub(crate) fn is_callable(scope: &DocumentScope, locals: &[Name], name: &str) -> bool {
    let declared = (scope.visible.get(name)).and_then(|declaration| scope.item(declaration));
    matches!(declared, Some(Item::Function(_))) || locals.iter().any(|local| local.as_str() == name)
}

/// The place in the document for a name at the position, with what is written of it, unless a name
/// can't go there.
fn name_place(resolved: &ResolvedPosition<'_>) -> Option<ByteTextRange> {
    let source = resolved.document.source();
    let word = word_at(source, resolved.offset);
    let before = &source[..usize::from(word.start())];
    if before.ends_with('.') || source[word].starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let tree = parse_str(source, resolved.document.identity.as_str()).tree?;
    (!positions::in_prose(&tree, resolved.offset)).then_some(word)
}

/// `source` with the asked name at `word`.
fn with_asked_name(source: &str, word: ByteTextRange) -> String {
    let (start, end) = (usize::from(word.start()), usize::from(word.end()));
    format!("{}{ASKED}{}", &source[..start], &source[end..])
}

/// The cases of the union declared at `origin` that are written without braces.
pub(crate) fn unbraced_case_items(
    scope: &DocumentScope,
    origin: &DeclarationOrigin,
) -> Vec<CompletionItem> {
    case_items(&CaseNames::default(), scope, origin)
}

/// The cases of the union declared at `origin` that a name alone writes, and those that a name and
/// values in parentheses write, spelled by `names`.
fn case_items(
    names: &CaseNames<'_>,
    scope: &DocumentScope,
    origin: &DeclarationOrigin,
) -> Vec<CompletionItem> {
    let Some(union) = scope.workspace.by_origin.get(origin) else {
        return Vec::new();
    };
    let bare = (union.members.iter()).filter_map(|case| {
        Some(CompletionItem {
            label: names.spell(case)?,
            kind: CompletionItemKind::Member,
            detail: None,
            documentation: union.member_docs.get(case).cloned(),
        })
    });
    let cases = match scope.item(union) {
        Some(Item::Union(declared)) => declared.cases.as_slice(),
        _ => &[],
    };
    let constructed = (cases.iter())
        .filter(|case| case.positional)
        .filter_map(|case| {
            let written = names.spell_constructor(case.name.as_str())?;
            Some(positional::case_constructor_item(union, case, &written))
        });
    bare.chain(constructed).collect()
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
