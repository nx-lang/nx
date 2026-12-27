//! Editor support for tags that are values: `<theme.button … />`, `<template … />`.
//!
//! <para>Such a tag calls the function that the value is. Hover answers for the value as it does in
//! an expression, and the properties are the function type's parameters.</para>

use crate::{
    hover, positions, CompletionItem, CompletionItemKind, ModuleAnalysis, ResolvedPosition,
    WorkspaceSnapshot,
};
use nx_hir::{ast::Expr, Element, ElementId, Item};
use nx_types::{FunctionParam, Type};
use rustc_hash::FxHashSet;
use text_size::{TextRange as ByteTextRange, TextSize};

impl WorkspaceSnapshot {
    /// The hover on a tag that is a value, or on a property of one, and its range.
    pub(crate) fn value_tag_hover(
        &self,
        resolved: &ResolvedPosition<'_>,
    ) -> Option<(String, ByteTextRange)> {
        let uri = &resolved.document.uri;
        match &resolved.context {
            positions::PositionContext::ComponentTag { tag, span } => {
                let analysis = self.module_analysis(uri)?;
                let (id, element) = value_element(&analysis, tag, *span)?;
                let Some(value) = element.tag_value else {
                    let declared = resolved.scope.visible.get(tag);
                    let is_declared_value = declared.is_some_and(|declaration| {
                        matches!(resolved.scope.item(declaration), Some(Item::Value(_)))
                    });
                    if is_declared_value {
                        return None;
                    }
                    let ty = &analysis.artifact().function_value_calls.get(&id)?.ty;
                    return Some((hover::fenced(ty.to_string()), *span));
                };
                let offset = TextSize::from(resolved.offset as u32);
                let lowered = analysis.lowered_module();
                let start = lowered.expr_span(value).start();
                let mut part = value;
                while let Expr::Member { base, .. } = lowered.expr(part) {
                    if !lowered.expr_span(*base).contains_inclusive(offset) {
                        break;
                    }
                    part = *base;
                }
                let span = ByteTextRange::new(start, lowered.expr_span(part).end());
                let scope = &resolved.scope;
                let contents = match lowered.expr(part) {
                    Expr::Member { member, .. } => {
                        self.member_access_hover(uri, resolved.offset, span, member.as_str(), scope)
                    }
                    Expr::Ident(name) => {
                        let content =
                            self.inferred_type_hover(uri, resolved.offset, span, scope)?;
                        let doc = self.value_reference_doc(
                            uri,
                            resolved.offset,
                            span,
                            scope,
                            name.as_str(),
                        );
                        Some(hover::with_doc(content, doc.as_deref()))
                    }
                    _ => None,
                };
                Some((contents?, span))
            }
            positions::PositionContext::PropertyName {
                tag,
                property: Some(property),
                span,
                ..
            } => {
                let params = self.value_tag_params(resolved, tag)?;
                let param = params
                    .iter()
                    .find(|param| param.name.as_str() == property)?;
                let text =
                    hover::property(Some(tag), property, param.optional, &param.ty.to_string());
                Some((hover::fenced(text), *span))
            }
            _ => None,
        }
    }

    /// The completions for a property of a tag that is a value: the parameters of its function type
    /// that aren't written yet. `None` for any other tag.
    pub(crate) fn value_tag_property_completions(
        &self,
        resolved: &ResolvedPosition<'_>,
        tag: &str,
        supplied: &FxHashSet<String>,
    ) -> Option<Vec<CompletionItem>> {
        let params = self.value_tag_params(resolved, tag)?;
        let items = params
            .iter()
            .filter(|param| !supplied.contains(param.name.as_str()))
            .map(|param| CompletionItem {
                label: param.name.as_str().to_string(),
                kind: CompletionItemKind::Property,
                detail: Some(hover::signature(
                    param.name.as_str(),
                    param.optional,
                    &param.ty.to_string(),
                )),
                documentation: None,
            })
            .collect();
        Some(items)
    }

    /// The parameters of the function that the element at the position calls.
    fn value_tag_params(
        &self,
        resolved: &ResolvedPosition<'_>,
        tag: &str,
    ) -> Option<Vec<FunctionParam>> {
        let analysis = self.module_analysis(&resolved.document.uri)?;
        let at = ByteTextRange::empty(TextSize::from(resolved.offset as u32));
        let (id, _) = value_element(&analysis, tag, at)?;
        let call = analysis.artifact().function_value_calls.get(&id)?;
        match call.ty.item() {
            Type::Function { params, .. } => Some(params.clone()),
            _ => None,
        }
    }
}

/// The innermost element around `at` whose tag is `tag`, when that tag is a value.
fn value_element<'a>(
    analysis: &'a ModuleAnalysis,
    tag: &str,
    at: ByteTextRange,
) -> Option<(ElementId, &'a Element)> {
    let calls = &analysis.artifact().function_value_calls;
    analysis
        .lowered_module()
        .elements()
        .filter(|(_, element)| element.tag.as_str() == tag && element.span.contains_range(at))
        .min_by_key(|(_, element)| element.span.len())
        .filter(|(id, element)| element.tag_value.is_some() || calls.contains_key(id))
}
