//! Editor support for spreads: what `...look` sets on hover, and what can follow the dots.
//!
//! <para>What a spread sets comes from the analysis, which records it for each spread. What can
//! follow the dots is asked while the operand is still missing, so the names in scope and their
//! declared types are read from the declaration and the loops the cursor is in.</para>

use crate::environment::qualified_name;
use crate::{
    base_type_name, hover, is_unresolved_type, positions, type_ref_display, CompletionItem,
    CompletionItemKind, Declaration, DeclarationOrigin, DocumentScope, ModuleAnalysis,
    ResolvedPosition, WorkspaceSnapshot,
};
use nx_hir::{
    ast::{Expr, TypeRef},
    local_references, FunctionForm, Item, LoweredModule, Name, PRELUDE_MODULE_IDENTITY,
    PRELUDE_RANGE_NAME, PROPS_VALUE_NAME,
};
use nx_syntax::parse_str;
use nx_types::{FieldPresence, SpreadSite, Type};
use rustc_hash::{FxHashMap, FxHashSet};
use text_size::{TextRange as ByteTextRange, TextSize};

/// A name that a spread can be of, with the type it is declared with.
struct Candidate {
    name: String,
    /// The module the type is written in, and the type's name there without `?`.
    module: String,
    base_type: String,
    display_type: String,
    /// The value it is, unless it is a parameter, a loop's name or a prop.
    value: Option<DeclarationOrigin>,
}

impl WorkspaceSnapshot {
    /// The hover on a spread and its range: the properties it sets. Inside an operand in braces the
    /// expression there answers for itself.
    pub(crate) fn spread_hover(
        &self,
        resolved: &ResolvedPosition<'_>,
    ) -> Option<(String, ByteTextRange)> {
        let analysis = self.module_analysis(&resolved.document.uri)?;
        let offset = TextSize::from(resolved.offset as u32);
        let (operand, site) = analysis
            .artifact()
            .spreads
            .iter()
            .filter(|(_, site)| site.span.contains_inclusive(offset))
            .min_by_key(|(_, site)| site.span.len())
            .filter(|(_, site)| !is_unresolved_type(&site.ty))?;
        let written = &resolved.document.source()[site.span];
        if written
            .trim_start_matches("...")
            .trim_start()
            .starts_with('{')
        {
            let inside = analysis.lowered_module().expr_span(*operand);
            if inside.contains_inclusive(offset) {
                return None;
            }
        }
        let doc = match analysis.lowered_module().expr(*operand) {
            Expr::Ident(name) if !analysis.is_local_reference(*operand) && !site.is_props => {
                (resolved.scope.visible.get(name.as_str()))
                    .and_then(|declaration| declaration.doc.clone())
            }
            _ => None,
        };
        let content = spread_content(written, site);
        Some((hover::with_doc(content, doc.as_deref()), site.span))
    }

    /// The completions for the operand after `...`: `props` and the names in scope whose records
    /// the element can take. `None` where the cursor does not follow the dots of a spread.
    pub(crate) fn spread_completions(
        &self,
        resolved: &ResolvedPosition<'_>,
    ) -> Option<Vec<CompletionItem>> {
        let source = resolved.document.source();
        let before = &source[..resolved.offset];
        let written = before
            .rfind(|c: char| !(c.is_alphanumeric() || c == '_'))
            .map_or(0, |index| index + 1);
        let head = before[..written].strip_suffix("...")?;
        // The dots of `<function ... />` stand for its parameters.
        if head.trim_end().ends_with("<function") {
            return None;
        }
        let tree = parse_str(source, resolved.document.identity.as_str()).tree?;
        if positions::in_prose(&tree, head.len() + 1) {
            return None;
        }
        let tag = positions::ancestor_chain(tree.root(), head.len())
            .iter()
            .rev()
            .find(|node| positions::is_element(node.kind()))
            .and_then(|element| positions::element_name_node(*element))
            .map(|name| name.text().trim().to_string())
            .or_else(|| written_tag(head))?;

        let scope = &resolved.scope;
        let identity = resolved.document.identity.as_str();
        let analysis = self.module_analysis(&resolved.document.uri)?;
        let module = analysis.lowered_module();
        let taken = element_properties(scope, &tag);
        let fits = |fields: &[String]| {
            taken
                .as_ref()
                .is_none_or(|taken| fields.iter().all(|field| taken.contains(field)))
        };

        let mut items = Vec::new();
        if let Some((owner, props)) = enclosing_props(module, scope, source, resolved.offset) {
            let passed = taken
                .as_ref()
                .is_none_or(|taken| props.iter().any(|prop| taken.contains(prop)));
            if passed && !props.is_empty() {
                items.push(CompletionItem {
                    label: PROPS_VALUE_NAME.to_string(),
                    kind: CompletionItemKind::Declaration,
                    detail: Some(format!("{owner}.Props")),
                    documentation: None,
                });
            }
        }
        let candidates = candidates(&analysis, scope, identity, source, resolved.offset);
        let values = candidates.iter().filter_map(|it| it.value.clone());
        // A value that reads the one being written, or the function, can't be spread in it.
        let unfit = readers(
            scope,
            identity,
            edited_name(module, source, resolved.offset),
            values.collect(),
        );
        let mut seen = FxHashSet::default();
        for candidate in candidates {
            // A name hides the outer ones of that name whether or not it can be spread, and a
            // spread takes one record or none, not a list.
            if !seen.insert(candidate.name.clone()) || candidate.display_type.ends_with(['+', '*'])
            {
                continue;
            }
            let fields = record_fields(scope, &candidate.module, &candidate.base_type);
            if fields.is_some_and(|fields| !fields.is_empty() && fits(&fields))
                && !candidate.value.is_some_and(|value| unfit.contains(&value))
            {
                items.push(CompletionItem {
                    label: candidate.name,
                    kind: CompletionItemKind::Declaration,
                    detail: Some(candidate.display_type),
                    documentation: None,
                });
            }
        }
        Some(items)
    }

    /// The names that a spread after an entry position always sets, so that a property written
    /// there would never count.
    pub(crate) fn names_set_later(
        &self,
        resolved: &ResolvedPosition<'_>,
        later_spreads: &[ByteTextRange],
    ) -> Vec<String> {
        let Some(analysis) = self.module_analysis(&resolved.document.uri) else {
            return Vec::new();
        };
        let sites = &analysis.artifact().spreads;
        later_spreads
            .iter()
            .flat_map(|span| sites.values().filter(move |site| site.span == *span))
            .filter(|site| !site.optional)
            .flat_map(|site| &site.fields)
            .filter(|field| field.presence == FieldPresence::Always)
            .map(|field| field.name.to_string())
            .collect()
    }

    /// `...props` as an entry of `tag`, while the component around it has inherited props that go
    /// nowhere and the element takes a prop.
    pub(crate) fn props_spread_completion(
        &self,
        resolved: &ResolvedPosition<'_>,
        tag: &str,
    ) -> Option<CompletionItem> {
        let analysis = self.module_analysis(&resolved.document.uri)?;
        let source = resolved.document.source();
        let offset = TextSize::from(resolved.offset as u32);
        let component = analysis
            .lowered_module()
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Component(component) if component.span.contains(offset) => Some(component),
                _ => None,
            })?;
        let base = component.base_span?;
        let goes_nowhere = analysis.artifact().diagnostics.iter().any(|diagnostic| {
            diagnostic.code() == Some("unused-inherited-prop")
                && (diagnostic.labels().iter()).any(|label| label.range == base)
        });
        let (owner, props) = enclosing_props(
            analysis.lowered_module(),
            &resolved.scope,
            source,
            resolved.offset,
        )?;
        let taken = element_properties(&resolved.scope, tag);
        let passes = taken.is_none_or(|taken| props.iter().any(|prop| taken.contains(prop)));
        (goes_nowhere && passes).then(|| CompletionItem {
            label: format!("...{PROPS_VALUE_NAME}"),
            kind: CompletionItemKind::Property,
            detail: Some(format!("{owner}.Props")),
            documentation: Some("Passes on the props that the element has.".to_string()),
        })
    }
}

/// A spread, the properties it sets and a sentence for each thing the list does not say.
fn spread_content(written: &str, site: &SpreadSite) -> String {
    let mut lines = vec![format!("(spread) {written}: {}", type_as_written(&site.ty))];
    lines.extend(
        site.fields
            .iter()
            .filter(|field| !is_unresolved_type(&field.ty))
            .map(|field| format!("  {}: {}", field.name, type_as_written(&field.ty))),
    );
    let mut content = hover::fenced(lines.join("\n"));
    let mut say = |sentence: String| content.push_str(&format!("\n\n{sentence}"));
    let names = |names: Vec<String>| {
        (names.iter().map(|name| format!("`{name}`")))
            .collect::<Vec<_>>()
            .join(", ")
    };
    if site.optional {
        say("Sets nothing when the value is empty.".to_string());
    }
    if (site.fields.iter()).any(|field| field.presence != FieldPresence::Always) {
        say("Sets only the ones that the update record holds.".to_string());
    }
    if !site.replaced.is_empty() {
        let replaced = (site.replaced.iter())
            .map(|field| field.name.to_string())
            .collect();
        say(format!("Overridden later: {}.", names(replaced)));
    }
    if !site.not_set.is_empty() {
        let not_set = site.not_set.iter().map(|name| name.to_string()).collect();
        say(format!(
            "Not passed, since the element has no such property: {}.",
            names(not_set)
        ));
    }
    content
}

/// A type without the module that a derived record of an imported declaration is named with.
fn type_as_written(ty: &Type) -> String {
    let written = ty.to_string();
    let Type::Named(named) = ty.item() else {
        return written;
    };
    let qualified = named.name.as_str();
    (qualified.rsplit_once(':')).map_or(written.clone(), |(_, name)| {
        written.replacen(qualified, name, 1)
    })
}

/// The tag of the element whose opening tag `head` ends in, read from the text.
fn written_tag(head: &str) -> Option<String> {
    let tag = &head[head.rfind('<')? + 1..];
    let end = tag
        .find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '.')))
        .unwrap_or(tag.len());
    (end > 0).then(|| tag[..end].to_string())
}

/// The properties a spread can set on the element `tag`; `None` for an element with no
/// declaration, which takes any.
fn element_properties(scope: &DocumentScope, tag: &str) -> Option<FxHashSet<String>> {
    let target = tag
        .strip_suffix(".Update")
        .unwrap_or(tag)
        .trim_end_matches(".Props");
    let declaration = scope.visible.get(target)?;
    Some(property_names(declaration).into_iter().collect())
}

/// The names of a declaration's properties, less its handlers, which a spread can't set.
fn property_names(declaration: &Declaration) -> Vec<String> {
    declaration
        .properties
        .iter()
        .filter(|property| !property.display_type.starts_with("handler of "))
        .map(|property| property.name.clone())
        .collect()
}

/// The component or function around `offset`.
///
/// <para>While a body is being written and does not parse, its declaration ends at the signature,
/// so one with only `=` and that body between it and `offset` counts.</para>
fn enclosing_item<'m>(module: &'m LoweredModule, source: &str, offset: usize) -> Option<&'m Item> {
    let spanned = module.items().iter().filter_map(|item| {
        let span = match item {
            Item::Component(component) => component.span,
            Item::Function(function) => function.span,
            Item::Value(value) => value.span,
            _ => return None,
        };
        (usize::from(span.start()) <= offset).then(|| (item, usize::from(span.end())))
    });
    let (item, end) = spanned.max_by_key(|(_, end)| *end)?;
    let body = end < offset && source[end..].trim_start().starts_with('=');
    (offset <= end || body).then_some(item)
}

/// The component or element function around `offset`, and the names of its props.
fn enclosing_props(
    module: &LoweredModule,
    scope: &DocumentScope,
    source: &str,
    offset: usize,
) -> Option<(String, Vec<String>)> {
    let name = match enclosing_item(module, source, offset)? {
        Item::Component(component) => &component.name,
        Item::Function(function) if function.form == FunctionForm::Element => &function.name,
        _ => return None,
    };
    let declaration = scope.visible.get(name.as_str())?;
    Some((name.to_string(), property_names(declaration)))
}

/// The names in scope at `offset` with the types they are declared with, the innermost first.
fn candidates(
    analysis: &ModuleAnalysis,
    scope: &DocumentScope,
    identity: &str,
    source: &str,
    offset: usize,
) -> Vec<Candidate> {
    let module = analysis.lowered_module();
    let at = TextSize::from(offset as u32);
    let mut found = Vec::new();
    let declared = |name: &str, ty: &TypeRef| Candidate {
        name: name.to_string(),
        module: identity.to_string(),
        base_type: base_type_name(ty),
        display_type: type_ref_display(ty),
        value: None,
    };

    let mut loops = module
        .exprs()
        .filter_map(|(id, expr)| match expr {
            Expr::For {
                item,
                index,
                iterable,
                ..
            } if !module.is_implied(id) => {
                let span = module.expr_span(id);
                let iterable_ends = module.expr_span(*iterable).end();
                (span.contains_inclusive(at) && iterable_ends < at).then_some((
                    span.len(),
                    item,
                    index,
                    iterable,
                ))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    loops.sort_by_key(|(len, ..)| *len);
    for (_, item, index, iterable) in loops {
        let ty = analysis.type_env().get_expr_type(*iterable);
        // A loop over a range is over its numbers.
        let candidate = ty
            .and_then(|ty| typed(item.as_str(), ty.item()))
            .filter(|candidate| {
                candidate.module != PRELUDE_MODULE_IDENTITY
                    || candidate.base_type != PRELUDE_RANGE_NAME
            });
        let plain = |name: &Name| Candidate {
            name: name.to_string(),
            module: identity.to_string(),
            base_type: String::new(),
            display_type: String::new(),
            value: None,
        };
        found.extend(index.as_ref().map(plain));
        found.push(candidate.unwrap_or_else(|| plain(item)));
    }

    match enclosing_item(module, source, offset) {
        Some(Item::Function(function)) => {
            let params = function.params.iter();
            found.extend(params.map(|param| declared(param.name.as_str(), &param.ty)));
        }
        Some(Item::Component(component)) => {
            let state = component.state.iter();
            found.extend(state.map(|field| declared(field.name.as_str(), &field.ty)));
            let props = scope.visible.get(component.name.as_str());
            found.extend(props.into_iter().flat_map(|declaration| {
                declaration.properties.iter().map(|property| Candidate {
                    name: property.name.clone(),
                    module: property.declaring_module.clone(),
                    base_type: property.base_type.clone(),
                    display_type: property.display_type.clone(),
                    value: None,
                })
            }));
        }
        _ => {}
    }

    for declaration in scope.visible_declarations() {
        let Some(Item::Value(value)) = scope.item(declaration) else {
            continue;
        };
        if nx_hir::environment_binding_name(&declaration.name).is_some() {
            continue;
        }
        let candidate = match &value.ty {
            Some(ty) => Some(Candidate {
                module: declaration.origin.0.clone(),
                ..declared(&declaration.name, ty)
            }),
            None => (scope.artifact(declaration))
                .and_then(|artifact| artifact.type_env.get_expr_type(value.value))
                .and_then(|ty| typed(&declaration.name, ty)),
        };
        found.extend(candidate.map(|candidate| Candidate {
            value: Some(declaration.origin.clone()),
            ..candidate
        }));
    }
    found
}

/// The name of the top-level value or function around `offset`. One that does not parse yet has no
/// declaration, so its name is read from the text.
fn edited_name(module: &LoweredModule, source: &str, offset: usize) -> Option<String> {
    match enclosing_item(module, source, offset) {
        Some(Item::Value(value)) => Some(value.name.to_string()),
        Some(Item::Function(function)) => Some(function.name.to_string()),
        Some(_) => None,
        None => written_name(&source[..offset]),
    }
}

/// The name of the `let` that `before` ends in, or `None` when it ends in another declaration.
fn written_name(before: &str) -> Option<String> {
    // A declaration starts its line with a word, as nothing inside one does, and the root element
    // with its tag, unless the line is the value of the declaration above.
    let mut lines = (before.lines().rev())
        .filter(|line| !line.trim().is_empty())
        .peekable();
    let declaration = std::iter::from_fn(|| {
        let line = lines.next()?;
        Some((
            line,
            lines
                .peek()
                .is_some_and(|above| above.trim_end().ends_with('=')),
        ))
    })
    .find_map(|(line, is_value)| {
        if line.starts_with('<') && !is_value {
            return Some(("", line));
        }
        let line = (line
            .strip_prefix("export ")
            .or(line.strip_prefix("private ")))
        .unwrap_or(line);
        let (word, rest) = line.split_once(' ')?;
        let is_word = !word.is_empty() && word.chars().all(|c| c.is_ascii_lowercase());
        is_word.then_some((word, rest))
    });
    let (_, rest) = declaration.filter(|(word, _)| *word == "let")?;
    let written = rest.trim_start().trim_start_matches('<');
    let end = written.find(|c: char| !(c.is_alphanumeric() || c == '_'));
    Some(written[..end.unwrap_or(written.len())].to_string())
}

/// The declarations among `values`, and among those they read, that are or read the declaration
/// `edited` of the module `identity`, directly or through other functions and values.
///
/// <para>The names come from the lowered source, not from the analysis, which does not list them
/// for a file that does not parse, as a file with an unfinished element is.</para>
fn readers(
    scope: &DocumentScope,
    identity: &str,
    edited: Option<String>,
    values: Vec<DeclarationOrigin>,
) -> FxHashSet<DeclarationOrigin> {
    let mut found = FxHashSet::default();
    let Some(edited) = edited else {
        return found;
    };
    let mut modules: FxHashMap<String, ModuleNames<'_>> = FxHashMap::default();
    let mut read_by: FxHashMap<DeclarationOrigin, Vec<DeclarationOrigin>> = FxHashMap::default();
    let mut seen = FxHashSet::default();
    let mut pending = values;
    let mut reaching = Vec::new();
    while let Some(current) = pending.pop() {
        if !seen.insert(current.clone()) {
            continue;
        }
        let Some(item) = scope.item_at_origin(&current) else {
            continue;
        };
        if current.0 == identity && item.name().as_str() == edited {
            reaching.push(current);
            continue;
        }
        let names = modules
            .entry(current.0.clone())
            .or_insert_with(|| ModuleNames::new(scope, &current.0));
        for name in names.within(item.span()) {
            if let Some(target) = names.bindings.get(name) {
                read_by
                    .entry((*target).clone())
                    .or_default()
                    .push(current.clone());
                pending.push((*target).clone());
            } else if name == edited {
                // What does not parse yet is not bound, in the files that import it either.
                reaching.push(current.clone());
            }
        }
    }
    while let Some(current) = reaching.pop() {
        if found.insert(current.clone()) {
            reaching.extend(read_by.remove(&current).unwrap_or_default());
        }
    }
    found
}

/// The names that a module's expressions use, and the functions and values that names are there.
struct ModuleNames<'s> {
    /// Sorted by where they are written.
    uses: Vec<(ByteTextRange, String)>,
    bindings: FxHashMap<&'s str, &'s DeclarationOrigin>,
}

impl<'s> ModuleNames<'s> {
    fn new(scope: &'s DocumentScope, identity: &str) -> Self {
        let mut uses = Vec::new();
        if let Some((artifact, module)) = (scope.workspace.artifact(identity))
            .and_then(|artifact| Some((artifact, artifact.lowered_module.as_deref()?)))
        {
            let prepared = artifact.prepared_module.as_deref();
            let locals = prepared.map(local_references).unwrap_or_default();
            uses.extend(module.exprs().filter_map(|(id, expr)| {
                let name = match expr {
                    Expr::Ident(_) if locals.contains(&id) => return None,
                    Expr::Ident(_) | Expr::Member { .. } => qualified_name(module, expr)?,
                    Expr::Element { element, .. } => module.element(*element).tag.to_string(),
                    _ => return None,
                };
                Some((module.expr_span(id), name))
            }));
        }
        uses.sort_by_key(|(span, _)| span.start());
        let mut bindings = FxHashMap::default();
        for (name, origin) in (scope.workspace.visible_bindings.get(identity))
            .into_iter()
            .flatten()
        {
            if let Some(Item::Function(_) | Item::Value(_)) = scope.item_at_origin(origin) {
                bindings.entry(name.as_str()).or_insert(origin);
            }
        }
        Self { uses, bindings }
    }

    /// The names used in `span`.
    fn within(&self, span: ByteTextRange) -> impl Iterator<Item = &str> {
        let first = (self.uses).partition_point(|(used, _)| used.start() < span.start());
        (self.uses[first..].iter())
            .take_while(move |(used, _)| used.start() < span.end())
            .map(|(_, name)| name.as_str())
    }
}

/// A name with an inferred type, when that type has a declaration.
fn typed(name: &str, ty: &Type) -> Option<Candidate> {
    let Type::Named(named) = ty.item() else {
        return None;
    };
    let written = named.name.as_str();
    Some(Candidate {
        name: name.to_string(),
        module: named.origin()?.module_identity().to_string(),
        base_type: (written.rsplit_once(':').map_or(written, |(_, name)| name)).to_string(),
        display_type: type_as_written(ty),
        value: None,
    })
}

/// The fields of the record that `name` means in `module`: a record, the props of a declaration,
/// or an update record of either.
fn record_fields(scope: &DocumentScope, module: &str, name: &str) -> Option<Vec<String>> {
    let target = name.strip_suffix(".Update").unwrap_or(name);
    if let Some(owner) = target.strip_suffix(".Props") {
        let workspace = &scope.workspace;
        let bindings = workspace.visible_bindings.get(module)?;
        let (_, origin) = bindings.iter().find(|(name, _)| name == owner)?;
        return Some(property_names(workspace.by_origin.get(origin)?));
    }
    let declaration = scope.type_declared_in(module, target)?;
    match scope.item(declaration)? {
        Item::Record(_) => Some(property_names(declaration)),
        Item::TypeAlias(alias) => {
            let origin = declaration.origin.0.clone();
            record_fields(scope, &origin, &base_type_name(&alias.ty))
        }
        _ => None,
    }
}
