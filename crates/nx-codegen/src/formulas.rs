//! Formulas: overrides whose value reads the environment.
//!
//! <para>Every environment value is computed where it is read. An override whose value reads no
//! environment value gives the same value wherever it is computed, so it is evaluated once where it
//! is written and carried as a value. Any other override is a formula: it is carried as its node
//! and the locals it captured, and evaluated at each read that uses it. Whether a value reads the
//! environment is decided from its static read set: the `env.` reads it holds, and those of the
//! functions and values it names and of the defaults of the values it reads. A call whose callee is
//! known only at run time may read anything, so it makes the value a formula too.</para>

use crate::ir::{visit_declaration_expressions_mut, visit_expression, visit_expression_mut};
use crate::model::{
    CodegenDeclarationKind, CodegenExpression, CodegenExpressionKind, CodegenModule,
    CodegenReference, CodegenStatement, CodegenTypeRef,
};
use nx_program::{ResolvedItemKind, RuntimeModuleId};
use nx_types::Type;
use rustc_hash::{FxHashMap, FxHashSet};

pub(crate) type Key = (RuntimeModuleId, usize);

pub(crate) fn key(reference: &CodegenReference) -> Key {
    (reference.module_id, reference.definition_id.index())
}

/// What one expression reads directly: whether it reads the environment or calls something only
/// known at run time, and the declarations it names whose own reads count.
#[derive(Default)]
pub(crate) struct Reads {
    environment: bool,
    pub(crate) named: Vec<Key>,
}

fn direct_reads(expression: &CodegenExpression) -> Reads {
    let mut reads = Reads::default();
    visit_expression(expression, &mut |expression| match &expression.kind {
        CodegenExpressionKind::EnvRead { .. } => reads.environment = true,
        // The callee of a named call is a function-typed value whose declaration is known only
        // at run time.
        CodegenExpressionKind::NamedCall { .. } => reads.environment = true,
        CodegenExpressionKind::Call { callee, .. } => {
            if matches!(
                callee.kind,
                CodegenExpressionKind::Identifier {
                    reference: None,
                    ..
                }
            ) {
                reads.environment = true;
            }
        }
        // A name, bare or qualified through an import alias (`sh.triple`).
        CodegenExpressionKind::Identifier {
            reference: Some(reference),
            ..
        }
        | CodegenExpressionKind::Member {
            reference: Some(reference),
            ..
        } if matches!(
            reference.kind,
            ResolvedItemKind::Function | ResolvedItemKind::Value
        ) =>
        {
            reads.named.push(key(reference))
        }
        // Making a component element fills its absent props from their defaults, which may read
        // the environment.
        CodegenExpressionKind::ComponentDescriptor(descriptor) => {
            reads.named.push(key(&descriptor.component))
        }
        // These read nothing themselves, but generated code names the object of a constant union
        // and of an environment value.
        CodegenExpressionKind::UnionCase {
            union_reference, ..
        } => reads.named.push(key(union_reference)),
        CodegenExpressionKind::Provide { overrides, .. }
        | CodegenExpressionKind::EnvUpdate { overrides, .. } => reads.named.extend(
            overrides
                .iter()
                .filter_map(|provided| provided.target.as_ref())
                .map(key),
        ),
        _ => {}
    });
    reads
}

/// What evaluating each function, value and component of a program reads directly.
pub(crate) fn declaration_reads(modules: &[CodegenModule]) -> FxHashMap<Key, Reads> {
    let mut direct: FxHashMap<Key, Reads> = FxHashMap::default();
    for module in modules {
        for declaration in &module.declarations {
            let expressions: Vec<&CodegenExpression> = match &declaration.kind {
                CodegenDeclarationKind::Function { params, body, .. } => params
                    .iter()
                    .filter_map(|param| param.default.as_ref())
                    .chain(std::iter::once(body))
                    .collect(),
                CodegenDeclarationKind::Value { value, .. } => vec![value],
                CodegenDeclarationKind::Component(component) => component
                    .props
                    .iter()
                    .filter_map(|prop| prop.default.as_ref())
                    .collect(),
                // A value's default is evaluated wherever it is read, so a read of it reads the
                // environment by definition; it is named by its `env.` read, never called.
                _ => continue,
            };
            let mut reads = Reads::default();
            for expression in expressions {
                let found = direct_reads(expression);
                reads.environment |= found.environment;
                reads.named.extend(found.named);
            }
            direct.insert(key(&declaration.reference), reads);
        }
    }
    direct
}

/// The declarations whose evaluation can read the environment.
fn reading_declarations(reads: &FxHashMap<Key, Reads>) -> FxHashSet<Key> {
    let mut reading: FxHashSet<Key> = reads
        .iter()
        .filter(|(_, reads)| reads.environment)
        .map(|(key, _)| *key)
        .collect();
    add_readers(&mut reading, reads, |_, _| true);
    reading
}

/// Adds to `found` every declaration that reads one of them, directly or through others, where
/// `follow` accepts the reader and what it reads.
pub(crate) fn add_readers(
    found: &mut FxHashSet<Key>,
    reads: &FxHashMap<Key, Reads>,
    follow: impl Fn(Key, Key) -> bool,
) {
    let mut readers: FxHashMap<Key, Vec<Key>> = FxHashMap::default();
    for (reader, reads) in reads {
        for read in &reads.named {
            if follow(*reader, *read) {
                readers.entry(*read).or_default().push(*reader);
            }
        }
    }
    let mut pending: Vec<Key> = found.iter().copied().collect();
    while let Some(read) = pending.pop() {
        for reader in readers.get(&read).into_iter().flatten() {
            if found.insert(*reader) {
                pending.push(*reader);
            }
        }
    }
}

/// Whether `expression`'s static read set is not empty.
fn reads_environment(expression: &CodegenExpression, reading: &FxHashSet<Key>) -> bool {
    let reads = direct_reads(expression);
    reads.environment || reads.named.iter().any(|named| reading.contains(named))
}

/// The top-level values whose evaluation can read the environment. Generated code computes each
/// at every read, as the IR runtimes do, rather than once when its module loads.
pub(crate) fn environment_reading_values(
    modules: &[CodegenModule],
    reads: &FxHashMap<Key, Reads>,
) -> FxHashSet<Key> {
    let reading = reading_declarations(reads);
    modules
        .iter()
        .flat_map(|module| &module.declarations)
        .filter(|declaration| matches!(declaration.kind, CodegenDeclarationKind::Value { .. }))
        .map(|declaration| key(&declaration.reference))
        .filter(|key| reading.contains(key))
        .collect()
}

/// Sets the formula flag on every override, in a `provide`, an element's `env.` attributes or an
/// `env.Update`, whose value reads the environment, and the environment flag on every action
/// handler whose body reads it.
pub(crate) fn mark_formulas(modules: &mut [CodegenModule]) {
    let reading = reading_declarations(&declaration_reads(modules));
    let mut mark = |expression: &mut CodegenExpression| {
        let overrides = match &mut expression.kind {
            CodegenExpressionKind::Provide { overrides, .. }
            | CodegenExpressionKind::EnvUpdate { overrides, .. } => overrides,
            CodegenExpressionKind::ActionHandler(handler) => {
                handler.reads_environment = reads_environment(&handler.body, &reading);
                return;
            }
            _ => return,
        };
        for provided in overrides.iter_mut() {
            provided.formula =
                provided.target.is_some() && reads_environment(&provided.value, &reading);
        }
    };
    for module in modules.iter_mut() {
        for declaration in module.declarations.iter_mut() {
            visit_declaration_expressions_mut(declaration, &mut mark);
        }
        // A main-module `provide env with { … }` holds its inline bundle here, not in a declaration.
        for provide in module.provides.iter_mut() {
            visit_expression_mut(&mut provide.value, &mut mark);
        }
    }
}

/// The locals a formula's value reads from around it, by name, in name order: the names it reads
/// that it does not bind itself.
pub(crate) fn free_locals(expression: &CodegenExpression) -> Vec<String> {
    let mut read = Vec::new();
    let mut bound = FxHashSet::default();
    // `sh.triple` resolves to a declaration, so its `sh` is an import alias, not a local.
    let mut aliases: FxHashMap<String, usize> = FxHashMap::default();
    visit_expression(expression, &mut |expression| match &expression.kind {
        CodegenExpressionKind::Member {
            base,
            reference: Some(_),
            ..
        } => {
            if let CodegenExpressionKind::Identifier {
                name,
                reference: None,
            } = &base.kind
            {
                *aliases.entry(name.clone()).or_default() += 1;
            }
        }
        CodegenExpressionKind::Identifier {
            name,
            reference: None,
        } => read.push(name.clone()),
        CodegenExpressionKind::Let { name, .. } => {
            bound.insert(name.clone());
        }
        CodegenExpressionKind::For { item, index, .. } => {
            bound.insert(item.clone());
            if let Some(index) = index {
                bound.insert(index.clone());
            }
        }
        CodegenExpressionKind::Block { statements, .. } => {
            for statement in statements {
                if let CodegenStatement::Let { name, .. } = statement {
                    bound.insert(name.clone());
                }
            }
        }
        CodegenExpressionKind::ActionHandler(_) => {
            bound.insert("action".to_string());
        }
        _ => {}
    });
    read.retain(|name| match aliases.get_mut(name) {
        Some(count) if *count > 0 => {
            *count -= 1;
            false
        }
        _ => true,
    });
    read.retain(|name| !bound.contains(name));
    read.sort();
    read.dedup();
    read
}

// ---------------------------------------------------------------------------------------------
// Markup formulas
// ---------------------------------------------------------------------------------------------

/// What the program declares, for telling markup types from data types.
pub(crate) struct Declared {
    /// Every record, union case set and component, by declaration key: the field types of a
    /// record or union, `None` for a component.
    by_key: FxHashMap<Key, Option<Vec<CodegenTypeRef>>>,
    /// The keys declared under each name, for a type that names its declaration only by name.
    by_name: FxHashMap<String, Vec<Key>>,
    /// Each type alias's target, which the markup tests follow.
    aliases: FxHashMap<Key, nx_hir::ast::TypeRef>,
}

impl Declared {
    pub(crate) fn new(modules: &[CodegenModule]) -> Self {
        let mut by_key = FxHashMap::default();
        let mut by_name: FxHashMap<String, Vec<Key>> = FxHashMap::default();
        let mut aliases = FxHashMap::default();
        for declaration in modules.iter().flat_map(|module| &module.declarations) {
            let entry = match &declaration.kind {
                CodegenDeclarationKind::Record { fields, .. } => Some(
                    fields
                        .iter()
                        .map(|field| field.resolved_ty.clone())
                        .collect(),
                ),
                CodegenDeclarationKind::Union { cases, .. } => Some(
                    cases
                        .iter()
                        .flat_map(|case| &case.fields)
                        .map(|field| field.resolved_ty.clone())
                        .collect(),
                ),
                CodegenDeclarationKind::Component(_) => None,
                CodegenDeclarationKind::TypeAlias { target } => {
                    aliases.insert(key(&declaration.reference), target.clone());
                    Some(Vec::new())
                }
                _ => continue,
            };
            let key = key(&declaration.reference);
            by_key.insert(key, entry);
            by_name
                .entry(declaration.reference.name.clone())
                .or_default()
                .push(key);
        }
        Declared {
            by_key,
            by_name,
            aliases,
        }
    }

    /// Whether a value of `ty` is, or may be, markup itself: an element or component type,
    /// `Element`, `object`, or a type the checker did not give.
    pub(crate) fn may_be_markup(&self, ty: Option<&Type>) -> bool {
        let Some(ty) = ty else {
            return true;
        };
        match ty {
            Type::Seq { item, .. } => self.may_be_markup(Some(item)),
            Type::Named(named) => self.name_may_be_markup(named.name.as_str()),
            Type::Primitive(_)
            | Type::Constrained { .. }
            | Type::Function { .. }
            | Type::AnyFunction { .. }
            | Type::Union(_)
            | Type::UnionCase(_) => false,
            _ => true,
        }
    }

    fn name_may_be_markup(&self, name: &str) -> bool {
        self.name_is_markup(name, &mut FxHashSet::default())
    }

    fn name_is_markup(&self, name: &str, seen: &mut FxHashSet<Key>) -> bool {
        if matches!(name, "Element" | "object") {
            return true;
        }
        if is_data_primitive(name) {
            return false;
        }
        match self.by_name.get(name) {
            // A component, or an element tag no declaration has.
            None => true,
            Some(keys) => keys.iter().any(|key| match self.aliases.get(key) {
                // An alias is markup when its target is.
                Some(target) => seen.insert(*key) && self.alias_is_markup(target, seen),
                None => matches!(self.by_key.get(key), Some(None)),
            }),
        }
    }

    fn alias_is_markup(&self, target: &nx_hir::ast::TypeRef, seen: &mut FxHashSet<Key>) -> bool {
        match target {
            nx_hir::ast::TypeRef::Name(name) => self.name_is_markup(name.as_str(), seen),
            nx_hir::ast::TypeRef::Seq { inner, .. } => self.alias_is_markup(inner, seen),
            nx_hir::ast::TypeRef::Applied { .. } | nx_hir::ast::TypeRef::Function { .. } => false,
            _ => true,
        }
    }

    /// Whether an alias's target may be or hold markup at any depth.
    fn alias_holds_markup(&self, target: &nx_hir::ast::TypeRef, seen: &mut FxHashSet<Key>) -> bool {
        match target {
            nx_hir::ast::TypeRef::Name(name) => {
                let name = name.as_str();
                self.name_is_markup(name, &mut seen.clone())
                    || self
                        .by_name
                        .get(name)
                        .into_iter()
                        .flatten()
                        .any(|key| self.key_holds_markup(*key, seen))
            }
            nx_hir::ast::TypeRef::Seq { inner, .. } => self.alias_holds_markup(inner, seen),
            nx_hir::ast::TypeRef::Function { .. } => false,
            _ => true,
        }
    }

    /// Whether a value of `ty` may be or hold markup at any depth.
    pub(crate) fn may_hold_markup(&self, ty: Option<&Type>) -> bool {
        let Some(ty) = ty else {
            return true;
        };
        match ty {
            Type::Seq { item, .. } => self.may_hold_markup(Some(item)),
            Type::Named(named) => {
                let name = named.name.as_str();
                if self.name_may_be_markup(name) {
                    return true;
                }
                let mut seen = FxHashSet::default();
                self.by_name
                    .get(name)
                    .into_iter()
                    .flatten()
                    .any(|key| self.key_holds_markup(*key, &mut seen))
            }
            Type::Union(_) | Type::UnionCase(_) => true,
            Type::Primitive(_)
            | Type::Constrained { .. }
            | Type::Function { .. }
            | Type::AnyFunction { .. } => false,
            _ => true,
        }
    }

    /// Whether a value of the declared `ty` may be or hold markup at any depth.
    pub(crate) fn type_ref_may_hold_markup(&self, ty: &CodegenTypeRef) -> bool {
        self.type_ref_holds_markup(ty, &mut FxHashSet::default())
    }

    fn key_holds_markup(&self, key: Key, seen: &mut FxHashSet<Key>) -> bool {
        if !seen.insert(key) {
            return false;
        }
        if let Some(target) = self.aliases.get(&key) {
            return self.alias_holds_markup(target, seen);
        }
        match self.by_key.get(&key) {
            None | Some(None) => true,
            Some(Some(fields)) => fields.iter().any(|ty| self.type_ref_holds_markup(ty, seen)),
        }
    }

    fn type_ref_holds_markup(&self, ty: &CodegenTypeRef, seen: &mut FxHashSet<Key>) -> bool {
        match ty {
            // `object` is any value, markup included.
            CodegenTypeRef::Primitive { name } => name == "object",
            CodegenTypeRef::Constrained { .. }
            | CodegenTypeRef::Function { .. }
            | CodegenTypeRef::AnyFunction { .. } => false,
            CodegenTypeRef::Seq { item, .. } => self.type_ref_holds_markup(item, seen),
            CodegenTypeRef::Nominal { reference, display } => {
                if matches!(display.as_str(), "Element" | "object") {
                    return true;
                }
                self.key_holds_markup(key(reference), seen)
            }
        }
    }
}

/// Whether one node is, by itself, a read of the markup reading set: an `env.` read, a call whose
/// callee is known only at run time, a name in `reading`, or an operation that runs a markup
/// formula (a member read or field pattern whose operand may be markup, `==` or `!=` whose operand
/// may hold markup).
fn node_reads(
    expression: &CodegenExpression,
    reading: &FxHashSet<Key>,
    declared: &Declared,
) -> bool {
    match &expression.kind {
        CodegenExpressionKind::EnvRead { .. } => true,
        // A named call of a declared function is a read of that function, counted by its name.
        CodegenExpressionKind::NamedCall { callee, .. } => !matches!(
            &callee.kind,
            CodegenExpressionKind::Identifier {
                reference: Some(reference),
                ..
            } if reference.kind == ResolvedItemKind::Function
        ),
        CodegenExpressionKind::Call { callee, .. } => matches!(
            callee.kind,
            CodegenExpressionKind::Identifier {
                reference: None,
                ..
            }
        ),
        CodegenExpressionKind::Identifier {
            reference: Some(reference),
            ..
        } if matches!(
            reference.kind,
            ResolvedItemKind::Function | ResolvedItemKind::Value
        ) =>
        {
            reading.contains(&key(reference))
        }
        CodegenExpressionKind::Member {
            reference: Some(reference),
            ..
        } => {
            matches!(
                reference.kind,
                ResolvedItemKind::Function | ResolvedItemKind::Value
            ) && reading.contains(&key(reference))
        }
        CodegenExpressionKind::Member {
            base,
            reference: None,
            ..
        }
        | CodegenExpressionKind::OptionalMember { base, .. } => {
            declared.may_be_markup(base.ty.as_ref())
        }
        CodegenExpressionKind::Binary {
            lhs,
            op: nx_hir::ast::BinOp::Eq | nx_hir::ast::BinOp::Ne,
            rhs,
        } => declared.may_hold_markup(lhs.ty.as_ref()) || declared.may_hold_markup(rhs.ty.as_ref()),
        CodegenExpressionKind::Match {
            scrutinee, arms, ..
        } => {
            declared.may_be_markup(scrutinee.ty.as_ref())
                && arms.iter().flat_map(|arm| &arm.patterns).any(|pattern| {
                    matches!(
                        pattern.kind,
                        CodegenExpressionKind::Record { .. }
                            | CodegenExpressionKind::UnionCase { .. }
                            | CodegenExpressionKind::ComponentDescriptor(_)
                            | CodegenExpressionKind::Element(_)
                    )
                })
        }
        CodegenExpressionKind::ComponentDescriptor(descriptor) => {
            reading.contains(&key(&descriptor.component))
        }
        _ => false,
    }
}

/// Whether an expression is markup: a plain element or a component use. A binding bag is not.
fn is_markup(expression: &CodegenExpression) -> bool {
    match &expression.kind {
        CodegenExpressionKind::Element(element) => element.tag != "$bindings",
        CodegenExpressionKind::ComponentDescriptor(_) => true,
        _ => false,
    }
}

/// The children of an expression whose evaluation is part of its own: everything but an action
/// handler's body and the value of a formula override or bundle entry, which are captured.
fn evaluated_children<'a>(expression: &'a CodegenExpression, out: &mut Vec<&'a CodegenExpression>) {
    match &expression.kind {
        CodegenExpressionKind::ActionHandler(_) => {}
        CodegenExpressionKind::Provide { overrides, body } => {
            out.extend(
                overrides
                    .iter()
                    .filter(|provided| !provided.formula)
                    .map(|provided| &provided.value),
            );
            out.push(body);
        }
        CodegenExpressionKind::EnvUpdate { base, overrides } => {
            out.extend(base.as_deref());
            out.extend(
                overrides
                    .iter()
                    .filter(|provided| !provided.formula)
                    .map(|provided| &provided.value),
            );
        }
        _ => direct_children(expression, out),
    }
}

/// The direct children of an expression, in evaluation order.
fn direct_children<'a>(expression: &'a CodegenExpression, out: &mut Vec<&'a CodegenExpression>) {
    use CodegenExpressionKind as K;
    match &expression.kind {
        K::Literal(_) | K::Identifier { .. } | K::Unsupported(_) | K::IntervalPattern { .. } => {}
        K::EnvRead { .. } => {}
        K::Binary { lhs, rhs, .. } | K::Concat { lhs, rhs } | K::Coalesce { lhs, rhs } => {
            out.push(lhs);
            out.push(rhs);
        }
        K::Unary { expr, .. }
        | K::ToText { expr, .. }
        | K::ConstraintCheck { operand: expr, .. }
        | K::Exists { operand: expr } => out.push(expr),
        K::Call { callee, args } => {
            out.push(callee);
            out.extend(args.iter().flatten());
        }
        K::NamedCall { callee, args } => {
            out.push(callee);
            out.extend(args.iter().map(|arg| &arg.value));
        }
        K::IntrinsicCall { args, .. }
        | K::StandardColor { args, .. }
        | K::StandardMath { args, .. } => out.extend(args.iter()),
        K::If {
            condition,
            then_branch,
            else_branch,
        } => {
            out.push(condition);
            out.push(then_branch);
            out.extend(else_branch.as_deref());
        }
        K::Match {
            scrutinee,
            arms,
            else_branch,
        } => {
            out.push(scrutinee);
            for arm in arms {
                out.extend(arm.patterns.iter());
                out.push(&arm.body);
            }
            out.extend(else_branch.as_deref());
        }
        K::Let { value, body, .. } => {
            out.push(value);
            out.push(body);
        }
        K::Block {
            statements,
            expression,
        } => {
            for statement in statements {
                match statement {
                    CodegenStatement::Let { init, .. } => out.push(init),
                    CodegenStatement::Expr(expr) => out.push(expr),
                }
            }
            out.extend(expression.as_deref());
        }
        K::Array(items) => out.extend(items.iter()),
        K::For {
            iterable,
            body,
            key,
            ..
        } => {
            out.push(iterable);
            out.push(body);
            out.extend(key.as_deref());
        }
        K::Index { base, index } => {
            out.push(base);
            out.push(index);
        }
        K::Member { base, .. } | K::OptionalMember { base, .. } => out.push(base),
        K::UnionCase {
            properties,
            content,
            fields,
            ..
        }
        | K::Record {
            properties,
            content,
            fields,
            ..
        } => {
            out.extend(properties.iter().map(|property| &property.value));
            out.extend(content.iter());
            out.extend(fields.iter().filter_map(|field| field.default.as_ref()));
        }
        K::ComponentDescriptor(descriptor) => {
            out.extend(descriptor.properties.iter().map(|property| &property.value));
            out.extend(descriptor.content.iter());
        }
        K::Element(element) => {
            out.extend(element.properties.iter().map(|property| &property.value));
            out.extend(element.content.iter());
        }
        K::Provide { overrides, body } => {
            out.extend(overrides.iter().map(|provided| &provided.value));
            out.push(body);
        }
        K::EnvUpdate { base, overrides } => {
            out.extend(base.as_deref());
            out.extend(overrides.iter().map(|provided| &provided.value));
        }
        K::ActionHandler(handler) => out.push(&handler.body),
    }
}

/// Whether evaluating `expression` reads the markup reading set, leaving out action handler
/// bodies, formula override values and every markup node beneath it (which is either a formula,
/// captured, or reads nothing).
fn scan_reads(
    expression: &CodegenExpression,
    reading: &FxHashSet<Key>,
    declared: &Declared,
) -> bool {
    if node_reads(expression, reading, declared) {
        return true;
    }
    let mut children = Vec::new();
    evaluated_children(expression, &mut children);
    children
        .into_iter()
        .filter(|child| !is_markup(child))
        .any(|child| scan_reads(child, reading, declared))
}

/// Whether a markup node's own read set is not empty: its property values and content items,
/// and, for a component use, the prop defaults construction evaluates.
fn own_reads(markup: &CodegenExpression, reading: &FxHashSet<Key>, declared: &Declared) -> bool {
    scan_reads(markup, reading, declared)
}

/// The declarations whose evaluation reads the markup reading set: the same set as
/// [`reading_declarations`], but with action handler bodies, formula override values and markup
/// left out, and with the operations that run a markup formula counted.
fn markup_reading_declarations(modules: &[CodegenModule], declared: &Declared) -> FxHashSet<Key> {
    // Each declaration's expressions, evaluated by its reads.
    let mut roots: Vec<(Key, Vec<&CodegenExpression>)> = Vec::new();
    for declaration in modules.iter().flat_map(|module| &module.declarations) {
        let expressions: Vec<&CodegenExpression> = match &declaration.kind {
            CodegenDeclarationKind::Function { params, body, .. } => params
                .iter()
                .filter_map(|param| param.default.as_ref())
                .chain(std::iter::once(body))
                .collect(),
            CodegenDeclarationKind::Value { value, .. } => vec![value],
            CodegenDeclarationKind::Component(component) => component
                .props
                .iter()
                .filter_map(|prop| prop.default.as_ref())
                .collect(),
            _ => continue,
        };
        roots.push((key(&declaration.reference), expressions));
    }
    let mut reading = FxHashSet::default();
    loop {
        let before = reading.len();
        for (declaration, expressions) in &roots {
            if !reading.contains(declaration)
                && expressions
                    .iter()
                    .filter(|expression| !is_markup(expression))
                    .any(|expression| scan_reads(expression, &reading, declared))
            {
                reading.insert(*declaration);
            }
        }
        if reading.len() == before {
            return reading;
        }
    }
}

/// Sets the deferred flag on every markup node whose own read set is not empty and whose place is
/// not known, so it is emitted as a markup formula. Runs after [`mark_formulas`].
pub(crate) fn mark_markup_formulas(modules: &mut [CodegenModule]) {
    let declared = Declared::new(modules);
    let reading = markup_reading_declarations(modules, &declared);
    let context = MarkContext {
        reading: &reading,
        declared: &declared,
    };
    for module in modules.iter_mut() {
        for declaration in module.declarations.iter_mut() {
            match &mut declaration.kind {
                CodegenDeclarationKind::Component(component) => {
                    for field in component.props.iter_mut().chain(component.state.iter_mut()) {
                        if let Some(default) = &mut field.default {
                            context.mark(default, false);
                        }
                    }
                    if let Some(body) = &mut component.body {
                        context.mark(body, true);
                    }
                }
                _ => visit_top_expressions_mut(declaration, &mut |expression| {
                    context.mark(expression, false)
                }),
            }
        }
        for provide in module.provides.iter_mut() {
            context.mark(&mut provide.value, false);
        }
    }
}

/// Calls `visit` on each expression a declaration that is not a component owns at its top.
fn visit_top_expressions_mut(
    declaration: &mut crate::model::CodegenDeclaration,
    visit: &mut dyn FnMut(&mut CodegenExpression),
) {
    let fields = |fields: &mut [crate::model::CodegenRecordField],
                  visit: &mut dyn FnMut(&mut CodegenExpression)| {
        for field in fields {
            if let Some(default) = &mut field.default {
                visit(default);
            }
        }
    };
    match &mut declaration.kind {
        CodegenDeclarationKind::Function { params, body, .. } => {
            for default in params.iter_mut().filter_map(|param| param.default.as_mut()) {
                visit(default);
            }
            visit(body);
        }
        CodegenDeclarationKind::Value { value, .. } => visit(value),
        CodegenDeclarationKind::Environment { default, .. } => visit(default),
        CodegenDeclarationKind::Record { fields: items, .. } => fields(items, visit),
        CodegenDeclarationKind::Union { cases, .. } => {
            for case in cases {
                fields(&mut case.fields, visit);
            }
        }
        CodegenDeclarationKind::Component(_)
        | CodegenDeclarationKind::TypeAlias { .. }
        | CodegenDeclarationKind::Unsupported(_) => {}
    }
}

struct MarkContext<'a> {
    reading: &'a FxHashSet<Key>,
    declared: &'a Declared,
}

impl MarkContext<'_> {
    /// Marks the markup beneath `expression`; `output` says whether `expression` is in output
    /// position of a component body.
    fn mark(&self, expression: &mut CodegenExpression, output: bool) {
        use CodegenExpressionKind as K;
        if is_markup(expression) && !output && own_reads(expression, self.reading, self.declared) {
            match &mut expression.kind {
                K::Element(element) => element.deferred = true,
                K::ComponentDescriptor(descriptor) => descriptor.deferred = true,
                _ => {}
            }
        }
        match &mut expression.kind {
            K::Provide { overrides, body } => {
                for provided in overrides.iter_mut() {
                    self.mark(&mut provided.value, false);
                }
                self.mark(body, output);
            }
            K::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.mark(condition, false);
                self.mark(then_branch, output);
                if let Some(else_branch) = else_branch {
                    self.mark(else_branch, output);
                }
            }
            K::Match {
                scrutinee,
                arms,
                else_branch,
            } => {
                self.mark(scrutinee, false);
                for arm in arms.iter_mut() {
                    for pattern in arm.patterns.iter_mut() {
                        self.mark(pattern, false);
                    }
                    self.mark(&mut arm.body, output);
                }
                if let Some(else_branch) = else_branch {
                    self.mark(else_branch, output);
                }
            }
            K::For {
                iterable,
                body,
                key,
                ..
            } => {
                self.mark(iterable, false);
                self.mark(body, output);
                if let Some(key) = key {
                    self.mark(key, false);
                }
            }
            K::Block {
                statements,
                expression,
            } => {
                for statement in statements.iter_mut() {
                    match statement {
                        CodegenStatement::Let { init, .. } => self.mark(init, false),
                        CodegenStatement::Expr(expr) => self.mark(expr, output),
                    }
                }
                if let Some(expression) = expression {
                    self.mark(expression, output);
                }
            }
            K::Let { value, body, .. } => {
                self.mark(value, false);
                self.mark(body, output);
            }
            K::Array(items) => {
                for item in items.iter_mut() {
                    self.mark(item, output);
                }
            }
            K::Element(element) => {
                let inner = output && element.tag != "$bindings";
                for property in element.properties.iter_mut() {
                    self.mark(&mut property.value, inner);
                }
                for item in element.content.iter_mut() {
                    self.mark(item, inner);
                }
            }
            K::ComponentDescriptor(descriptor) => {
                let inner = output
                    && descriptor.target_kind == crate::model::CodegenComponentTargetKind::External;
                for property in descriptor.properties.iter_mut() {
                    self.mark(&mut property.value, inner);
                }
                for item in descriptor.content.iter_mut() {
                    self.mark(item, inner);
                }
            }
            _ => visit_children_mut(expression, &mut |child| self.mark(child, false)),
        }
    }
}

/// Calls `visit` on each direct child of an expression.
fn visit_children_mut(
    expression: &mut CodegenExpression,
    visit: &mut dyn FnMut(&mut CodegenExpression),
) {
    use CodegenExpressionKind as K;
    match &mut expression.kind {
        K::Literal(_) | K::Identifier { .. } | K::Unsupported(_) | K::IntervalPattern { .. } => {}
        K::EnvRead { .. } => {}
        K::Binary { lhs, rhs, .. } | K::Concat { lhs, rhs } | K::Coalesce { lhs, rhs } => {
            visit(lhs);
            visit(rhs);
        }
        K::Unary { expr, .. }
        | K::ToText { expr, .. }
        | K::ConstraintCheck { operand: expr, .. }
        | K::Exists { operand: expr } => visit(expr),
        K::Call { callee, args } => {
            visit(callee);
            args.iter_mut().flatten().for_each(&mut *visit);
        }
        K::NamedCall { callee, args } => {
            visit(callee);
            args.iter_mut().for_each(|arg| visit(&mut arg.value));
        }
        K::IntrinsicCall { args, .. }
        | K::StandardColor { args, .. }
        | K::StandardMath { args, .. } => args.iter_mut().for_each(&mut *visit),
        K::If {
            condition,
            then_branch,
            else_branch,
        } => {
            visit(condition);
            visit(then_branch);
            if let Some(else_branch) = else_branch {
                visit(else_branch);
            }
        }
        K::Match {
            scrutinee,
            arms,
            else_branch,
        } => {
            visit(scrutinee);
            for arm in arms.iter_mut() {
                arm.patterns.iter_mut().for_each(&mut *visit);
                visit(&mut arm.body);
            }
            if let Some(else_branch) = else_branch {
                visit(else_branch);
            }
        }
        K::Let { value, body, .. } => {
            visit(value);
            visit(body);
        }
        K::Block {
            statements,
            expression,
        } => {
            for statement in statements.iter_mut() {
                match statement {
                    CodegenStatement::Let { init, .. } => visit(init),
                    CodegenStatement::Expr(expr) => visit(expr),
                }
            }
            if let Some(expression) = expression {
                visit(expression);
            }
        }
        K::Array(items) => items.iter_mut().for_each(&mut *visit),
        K::For {
            iterable,
            body,
            key,
            ..
        } => {
            visit(iterable);
            visit(body);
            if let Some(key) = key {
                visit(key);
            }
        }
        K::Index { base, index } => {
            visit(base);
            visit(index);
        }
        K::Member { base, .. } | K::OptionalMember { base, .. } => visit(base),
        K::UnionCase {
            properties,
            content,
            fields,
            ..
        }
        | K::Record {
            properties,
            content,
            fields,
            ..
        } => {
            properties
                .iter_mut()
                .for_each(|property| visit(&mut property.value));
            content.iter_mut().for_each(&mut *visit);
            fields
                .iter_mut()
                .filter_map(|field| field.default.as_mut())
                .for_each(&mut *visit);
        }
        K::ComponentDescriptor(descriptor) => {
            descriptor
                .properties
                .iter_mut()
                .for_each(|property| visit(&mut property.value));
            descriptor.content.iter_mut().for_each(&mut *visit);
        }
        K::Element(element) => {
            element
                .properties
                .iter_mut()
                .for_each(|property| visit(&mut property.value));
            element.content.iter_mut().for_each(&mut *visit);
        }
        K::Provide { overrides, body } => {
            overrides
                .iter_mut()
                .for_each(|provided| visit(&mut provided.value));
            visit(body);
        }
        K::EnvUpdate { base, overrides } => {
            if let Some(base) = base {
                visit(base);
            }
            overrides
                .iter_mut()
                .for_each(|provided| visit(&mut provided.value));
        }
        K::ActionHandler(handler) => visit(&mut handler.body),
    }
}

/// Whether any markup node of the program is a markup formula.
pub(crate) fn has_markup_formulas(modules: &[CodegenModule]) -> bool {
    let mut found = false;
    for module in modules {
        for declaration in &module.declarations {
            crate::ir::visit_declaration_expressions(declaration, &mut |expression| {
                found |= is_deferred(expression);
            });
        }
        for provide in &module.provides {
            visit_expression(&provide.value, &mut |expression| {
                found |= is_deferred(expression);
            });
        }
    }
    found
}

/// Whether an expression is a markup formula.
pub(crate) fn is_deferred(expression: &CodegenExpression) -> bool {
    match &expression.kind {
        CodegenExpressionKind::Element(element) => element.deferred,
        CodegenExpressionKind::ComponentDescriptor(descriptor) => descriptor.deferred,
        _ => false,
    }
}

/// Whether `name` is a primitive type other than `object`, whose values are never markup.
fn is_data_primitive(name: &str) -> bool {
    matches!(
        name,
        "int" | "int32" | "int64" | "float" | "float32" | "float64" | "string" | "boolean" | "void"
    )
}
