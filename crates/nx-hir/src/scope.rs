//! Scope and symbol resolution.
//!
//! This module provides the infrastructure for resolving identifiers to their
//! definitions, tracking scopes, and detecting undefined references.

use crate::{
    ast, ElementId, ExprId, Item, LocalDefinitionId, Name, PreparedItemKind, PreparedModule,
    PreparedNamespace, PropertyEntry, PROPS_VALUE_NAME,
};
use la_arena::{Arena, Idx};
use nx_diagnostics::{Diagnostic, Label, TextSize, TextSpan};
use rustc_hash::{FxHashMap, FxHashSet};

/// Index into the scope arena.
pub type ScopeId = Idx<Scope>;

/// The kind of symbol (what the identifier refers to).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SymbolKind {
    /// A function definition
    Function,
    /// A component definition
    Component,
    /// A variable (from let bindings)
    Variable,
    /// A function parameter
    Parameter,
    /// A type definition
    Type,
}

impl SymbolKind {
    /// Returns a human-readable name for this symbol kind.
    pub fn as_str(&self) -> &'static str {
        match self {
            SymbolKind::Function => "function",
            SymbolKind::Component => "component",
            SymbolKind::Variable => "variable",
            SymbolKind::Parameter => "parameter",
            SymbolKind::Type => "type",
        }
    }
}

/// A resolved symbol in the program.
///
/// Symbols represent named entities (functions, variables, types, etc.)
/// that can be referenced by identifiers in the source code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol {
    /// The name of the symbol
    pub name: Name,
    /// The kind of symbol
    pub kind: SymbolKind,
    /// The source location where this symbol is defined
    pub span: TextSpan,
    /// Optional expression ID for value symbols (variables, parameters)
    pub expr: Option<ExprId>,
}

impl Symbol {
    /// Creates a new symbol.
    pub fn new(name: Name, kind: SymbolKind, span: TextSpan) -> Self {
        Self {
            name,
            kind,
            span,
            expr: None,
        }
    }

    /// Creates a symbol with an associated expression.
    pub fn with_expr(name: Name, kind: SymbolKind, span: TextSpan, expr: ExprId) -> Self {
        Self {
            name,
            kind,
            span,
            expr: Some(expr),
        }
    }
}

/// A lexical scope containing symbol bindings.
///
/// Scopes form a tree structure via parent references, enabling
/// nested scope lookups (e.g., finding variables from outer scopes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
    /// Parent scope (None for the root/module scope)
    pub parent: Option<ScopeId>,
    /// Symbols defined in this scope
    symbols: FxHashMap<Name, Symbol>,
}

impl Scope {
    /// Creates a new empty scope with no parent (root scope).
    pub fn new() -> Self {
        Self {
            parent: None,
            symbols: FxHashMap::default(),
        }
    }

    /// Creates a new scope with a parent.
    pub fn with_parent(parent: ScopeId) -> Self {
        Self {
            parent: Some(parent),
            symbols: FxHashMap::default(),
        }
    }

    /// Defines a symbol in this scope.
    ///
    /// If a symbol with the same name already exists, it is shadowed.
    pub fn define(&mut self, symbol: Symbol) {
        self.symbols.insert(symbol.name.clone(), symbol);
    }

    /// Looks up a symbol by name in this scope only (does not check parent scopes).
    pub fn lookup_local(&self, name: &Name) -> Option<&Symbol> {
        self.symbols.get(name)
    }

    /// Returns an iterator over all symbols in this scope.
    pub fn symbols(&self) -> impl Iterator<Item = &Symbol> {
        self.symbols.values()
    }

    /// Returns the number of symbols in this scope.
    pub fn len(&self) -> usize {
        self.symbols.len()
    }

    /// Returns true if this scope has no symbols.
    pub fn is_empty(&self) -> bool {
        self.symbols.is_empty()
    }
}

impl Default for Scope {
    fn default() -> Self {
        Self::new()
    }
}

/// Manager for scopes and symbol resolution.
///
/// This provides arena-based storage for scopes and methods for
/// looking up symbols across the scope hierarchy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeManager {
    /// Arena storing all scopes
    scopes: Arena<Scope>,
    /// Root scope (module-level)
    root: ScopeId,
}

impl ScopeManager {
    /// Creates a new scope manager with a root scope.
    pub fn new() -> Self {
        let mut scopes = Arena::new();
        let root = scopes.alloc(Scope::new());
        Self { scopes, root }
    }

    /// Returns the root scope ID.
    pub fn root(&self) -> ScopeId {
        self.root
    }

    /// Creates a new child scope.
    pub fn create_child(&mut self, parent: ScopeId) -> ScopeId {
        let scope = Scope::with_parent(parent);
        self.scopes.alloc(scope)
    }

    /// Gets a scope by ID.
    pub fn get(&self, id: ScopeId) -> &Scope {
        &self.scopes[id]
    }

    /// Gets a mutable reference to a scope by ID.
    pub fn get_mut(&mut self, id: ScopeId) -> &mut Scope {
        &mut self.scopes[id]
    }

    /// Resolves a name by searching the scope hierarchy.
    ///
    /// Starts at the given scope and walks up the parent chain until
    /// the symbol is found or we reach the root.
    pub fn resolve(&self, name: &Name, scope: ScopeId) -> Option<&Symbol> {
        let mut current = Some(scope);

        while let Some(scope_id) = current {
            let scope = &self.scopes[scope_id];

            if let Some(symbol) = scope.lookup_local(name) {
                return Some(symbol);
            }

            current = scope.parent;
        }

        None
    }

    /// Whether `name`, looked up from `scope`, is bound by a scope nested in the root rather than by
    /// the root scope itself.
    pub fn resolves_below_root(&self, name: &Name, scope: ScopeId) -> bool {
        let root = self.root();
        let mut current = Some(scope);
        while let Some(scope_id) = current {
            if scope_id == root {
                return false;
            }
            let scope = &self.scopes[scope_id];
            if scope.lookup_local(name).is_some() {
                return true;
            }
            current = scope.parent;
        }
        false
    }

    /// The names that the scopes nested in the root bind around `scope`, innermost first, each once.
    fn names_below_root(&self, scope: ScopeId) -> Vec<Name> {
        let mut names = Vec::new();
        let mut current = Some(scope).filter(|scope| *scope != self.root);
        while let Some(scope_id) = current {
            let scope = &self.scopes[scope_id];
            let mut own: Vec<_> = scope.symbols().map(|symbol| symbol.name.clone()).collect();
            own.sort_by(|a, b| a.as_str().cmp(b.as_str()));
            own.retain(|name| !names.contains(name));
            names.extend(own);
            current = scope.parent.filter(|parent| *parent != self.root);
        }
        names
    }

    /// Defines a symbol in the given scope.
    pub fn define(&mut self, scope: ScopeId, symbol: Symbol) {
        self.scopes[scope].define(symbol);
    }
}

impl Default for ScopeManager {
    fn default() -> Self {
        Self::new()
    }
}

/// Builds scopes from a prepared module and seeds the root scope with prepared top-level bindings.
///
/// Returns a scope manager and a list of diagnostics for undefined identifiers.
pub fn build_scopes(module: &PreparedModule) -> (ScopeManager, Vec<Diagnostic>) {
    let mut manager = ScopeManager::new();
    let diagnostics = Vec::new();

    for namespace in [
        PreparedNamespace::Value,
        PreparedNamespace::Element,
        PreparedNamespace::Type,
    ] {
        for binding in module.bindings(namespace) {
            if manager
                .get(manager.root())
                .lookup_local(&binding.visible_name)
                .is_some()
            {
                continue;
            }

            let Some(resolved) = module.resolve_prepared_item(binding) else {
                continue;
            };
            let Some(span) = resolved_item_span(&resolved) else {
                continue;
            };
            let symbol = Symbol::new(
                binding.visible_name.clone(),
                symbol_kind_from_prepared_kind(binding.kind),
                span,
            );
            manager.define(manager.root(), symbol);
        }
    }

    (manager, diagnostics)
}

/// One use of a visible top-level name in a declaration's source, after scoping: a name that a
/// parameter or a local binding shadows is not one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TopLevelUse {
    /// The name as the source writes it, import alias included: `red`, `q.red`.
    pub name: Name,
    /// Whether it is an element's tag, `<red />`, rather than an expression.
    pub is_tag: bool,
}

/// A name in an expression that no visible value has.
///
/// <para>Where a union is expected it can be a case, `end` in `align={end}`. Only checking the types
/// can tell, so that is also what reports the name.</para>
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValuelessName {
    pub name: Name,
    pub span: TextSpan,
    pub kind: ValuelessNameKind,
}

/// Why a [`ValuelessName`] has no value, and so whether it can be a case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValuelessNameKind {
    /// Nothing declares it.
    Undeclared,
    /// It names a type, a component or an action, which can't be read as a value.
    NotAValue,
    /// It is a mistake wherever it is written: the start of a member access, a field that a
    /// default names before it is built, or a name that two imports provide.
    NeverACase,
}

/// What one walk over the names of a prepared module finds.
#[derive(Debug, Default)]
pub struct NameCheck {
    /// The reserved names used as names.
    pub diagnostics: Vec<Diagnostic>,
    /// The names that no visible value has, by the expression that is the name.
    pub valueless: FxHashMap<ExprId, ValuelessName>,
    /// The top-level names that each function and value uses, once each, in source order.
    pub uses: FxHashMap<LocalDefinitionId, Vec<TopLevelUse>>,
    /// The elements whose dotted tag starts with a value, for [`make_value_tags`].
    pub value_tags: Vec<ElementId>,
}

/// Checks the names in a prepared module, and lists the top-level names each function and value
/// uses.
pub fn check_names(module: &PreparedModule, scope_manager: &ScopeManager) -> NameCheck {
    let mut checker = NameChecker::new(module, scope_manager);
    checker.check();
    NameCheck {
        diagnostics: checker.diagnostics,
        valueless: checker.valueless,
        uses: checker.uses,
        value_tags: checker.value_tags,
    }
}

/// Gives each of `elements` its tag as an expression, spelled as the tag is.
pub fn make_value_tags(module: &mut PreparedModule, elements: &[ElementId]) {
    let raw_module = module.raw_module_mut();
    for id in elements {
        let element = raw_module.element(*id);
        let (tag, start) = (element.tag.clone(), element.tag_span.start());
        let mut value: Option<ExprId> = None;
        let mut end = start;
        for (index, part) in tag.as_str().split('.').enumerate() {
            let dot = if index == 0 { "" } else { "." };
            end += TextSize::of(dot) + TextSize::of(part);
            let span = TextSpan::new(start, end);
            let name = Name::new(part);
            let expr = match value {
                None => ast::Expr::Ident(name),
                Some(base) => match raw_module.expr(base) {
                    ast::Expr::Ident(root) if root.as_str() == "env" => ast::Expr::EnvRead {
                        name,
                        binding: None,
                        span,
                    },
                    _ => ast::Expr::Member {
                        base,
                        member: name,
                        span,
                    },
                },
            };
            let expr = raw_module.alloc_expr(expr);
            raw_module.set_expr_span(expr, span);
            value = Some(expr);
        }
        raw_module.element_mut(*id).tag_value = value;
    }
}

/// The identifier expressions in a prepared module that name a local binding — a parameter, a
/// component property or `state` field, a `let`, or a `for` binding — rather than a top-level
/// declaration of the same spelling, which a local shadows.
///
/// <para>Resolved by the same scope walk that finds the names without a value, so an editor that asks
/// which declaration a name means gets the compiler's answer rather than a guess from its
/// type.</para>
pub fn local_references(module: &PreparedModule) -> FxHashSet<ExprId> {
    let (scope_manager, _) = build_scopes(module);
    let mut checker = NameChecker::new(module, &scope_manager);
    checker.check();
    checker.local_references
}

/// The local bindings that a name where the expression `at` is could name, innermost first, each
/// once: what an editor asks before it offers or writes a name there.
pub fn locals_visible_at(module: &PreparedModule, at: ExprId) -> Vec<Name> {
    let (scope_manager, _) = build_scopes(module);
    let mut checker = NameChecker::new(module, &scope_manager);
    checker.probe = Some(at);
    checker.check();
    checker.probed
}

fn symbol_kind_from_prepared_kind(kind: PreparedItemKind) -> SymbolKind {
    match kind {
        PreparedItemKind::Function => SymbolKind::Function,
        PreparedItemKind::Value => SymbolKind::Variable,
        PreparedItemKind::Component => SymbolKind::Component,
        PreparedItemKind::TypeAlias | PreparedItemKind::Union | PreparedItemKind::Record => {
            SymbolKind::Type
        }
    }
}

fn resolved_item_span(item: &crate::ResolvedPreparedItem) -> Option<TextSpan> {
    match item {
        crate::ResolvedPreparedItem::Raw { item, .. } => Some(match item {
            Item::Function(function) => function.span,
            Item::Value(value) => value.span,
            Item::Component(component) => component.span,
            Item::TypeAlias(alias) => alias.span,
            Item::Union(union_def) => union_def.span,
            Item::Record(record) => record.span,
        }),
        crate::ResolvedPreparedItem::Imported { item, .. } => Some(match &item.item {
            crate::InterfaceItemKind::Function { span, .. }
            | crate::InterfaceItemKind::Value { span, .. }
            | crate::InterfaceItemKind::Component { span, .. }
            | crate::InterfaceItemKind::TypeAlias { span, .. }
            | crate::InterfaceItemKind::Union { span, .. }
            | crate::InterfaceItemKind::Record { span, .. } => *span,
        }),
    }
}

struct NameChecker<'a> {
    module: &'a PreparedModule,
    scope_manager: ScopeManager,
    diagnostics: Vec<Diagnostic>,
    valueless: FxHashMap<ExprId, ValuelessName>,
    /// The fields and parameters that the default being checked can't read: its own, and those
    /// declared after it.
    unbuilt: Vec<Name>,
    /// The identifier expressions that resolved to a binding below the module scope.
    local_references: FxHashSet<ExprId>,
    /// The function or value being walked, whose uses of top-level names are listed.
    user: Option<LocalDefinitionId>,
    uses: FxHashMap<LocalDefinitionId, Vec<TopLevelUse>>,
    seen_uses: FxHashSet<TopLevelUse>,
    value_tags: Vec<ElementId>,
    /// Whether the declaration being checked has `props`, the value of its props, so that nothing
    /// in it can take the name.
    has_props: bool,
    /// Whether a prop's default of such a declaration is being checked: `props` is not whole yet.
    in_prop_default: bool,
    /// The expression whose visible locals are asked for, and those locals.
    probe: Option<ExprId>,
    probed: Vec<Name>,
}

impl<'a> NameChecker<'a> {
    fn new(module: &'a PreparedModule, scope_manager: &'a ScopeManager) -> Self {
        Self {
            module,
            scope_manager: scope_manager.clone(),
            diagnostics: Vec::new(),
            valueless: FxHashMap::default(),
            unbuilt: Vec::new(),
            local_references: FxHashSet::default(),
            user: None,
            uses: FxHashMap::default(),
            seen_uses: FxHashSet::default(),
            value_tags: Vec::new(),
            has_props: false,
            in_prop_default: false,
            probe: None,
            probed: Vec::new(),
        }
    }

    /// Lists a use of the top-level name `name` in the function or value being walked.
    fn record_use(&mut self, name: &Name, is_tag: bool) {
        let Some(user) = self.user else {
            return;
        };
        let found = TopLevelUse {
            name: name.clone(),
            is_tag,
        };
        if self.seen_uses.insert(found.clone()) {
            self.uses.entry(user).or_default().push(found);
        }
    }

    fn check(&mut self) {
        for item in self.module.raw_module().items() {
            if item.name().as_str() == "env" {
                self.report_reserved_env(item.span(), Some(SymbolKind::Variable));
            }
            if item.name().as_str() == "provide" {
                self.report_reserved_provide(item.span());
            }
            if item.name().as_str() == "with" {
                self.report_reserved_with(item.span());
            }
        }
        for (index, item) in self.module.raw_module().items().iter().enumerate() {
            self.user = matches!(item, Item::Function(_) | Item::Value(_))
                .then(|| crate::local_definition_id(index));
            self.seen_uses.clear();
            match item {
                Item::Function(function) => {
                    let scope = self.scope_manager.create_child(self.scope_manager.root());
                    self.has_props = function.form == crate::FunctionForm::Element;
                    self.define_params(scope, &function.params);
                    self.define_props_value(scope, function.span);
                    self.check_expr(function.body, scope);
                    self.has_props = false;
                }
                Item::Value(value) => {
                    self.check_expr(value.value, self.scope_manager.root());
                }
                Item::Component(component) => {
                    let scope = self.scope_manager.create_child(self.scope_manager.root());
                    let props =
                        crate::effective_component_contract_for_name(self.module, &component.name)
                            .ok()
                            .flatten()
                            .map(|contract| {
                                contract
                                    .props
                                    .into_iter()
                                    .map(|field| (field.name, field.span))
                                    .collect::<Vec<_>>()
                            })
                            .unwrap_or_else(|| {
                                component
                                    .props
                                    .iter()
                                    .map(|field| (field.name.clone(), field.span))
                                    .collect::<Vec<_>>()
                            });

                    // A default is built where the field it defaults is materialized: the props in
                    // order, then the state. So a default sees the fields before it and nothing
                    // else — naming a later one has no value to read at the moment it runs, which
                    // is why the name is reported here rather than left to fail at run time.
                    self.has_props = component.body.is_some();
                    let state = component.state.iter().map(|field| field.name.clone());
                    self.unbuilt = props.iter().map(|(name, _)| name.clone()).collect();
                    self.unbuilt.extend(state);
                    for (name, span) in props {
                        let own = component.props.iter().find(|field| field.name == name);
                        // An inherited prop was written elsewhere; this declaration's own mistake
                        // is to extend a base that has it.
                        let span = match own {
                            None if name.as_str() == PROPS_VALUE_NAME => {
                                component.base_span.unwrap_or(span)
                            }
                            _ => span,
                        };
                        if let Some(default) = own.and_then(|field| field.default) {
                            self.in_prop_default = self.has_props;
                            self.check_expr(default, scope);
                            self.in_prop_default = false;
                        }
                        self.define_built(scope, name, SymbolKind::Parameter, span);
                    }
                    self.define_props_value(scope, component.span);
                    for field in &component.state {
                        if let Some(default) = field.default {
                            self.check_expr(default, scope);
                        }
                        self.define_built(
                            scope,
                            field.name.clone(),
                            SymbolKind::Variable,
                            field.span,
                        );
                    }

                    if let Some(body) = component.body {
                        self.check_expr(body, scope);
                    }
                    self.has_props = false;
                }
                // As for a component: a default sees the inherited fields and the ones declared
                // before it.
                Item::Record(record) => {
                    let inherited = self.record_fields(&record.name);
                    let fields = record.properties.iter();
                    self.check_field_defaults(
                        inherited,
                        fields.map(|field| (&field.name, field.default, field.span)),
                    );
                }
                Item::Union(union_def) => {
                    let inherited = match &union_def.base {
                        Some(base) => self.record_fields(base),
                        None => Vec::new(),
                    };
                    for case in &union_def.cases {
                        let fields = case.fields.iter();
                        self.check_field_defaults(
                            inherited.clone(),
                            fields.map(|field| (&field.name, field.default, field.span)),
                        );
                    }
                }
                Item::TypeAlias(_) => {}
            }
        }
    }

    /// The fields of the record `name`, inherited ones included.
    fn record_fields(&self, name: &Name) -> Vec<(Name, TextSpan)> {
        crate::effective_record_shape_for_name(self.module, name)
            .ok()
            .flatten()
            .map(|shape| {
                shape
                    .fields
                    .into_iter()
                    .map(|field| (field.name, field.span))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Checks the defaults of a record's or union case's `fields` in the order they are built,
    /// after the `inherited` ones.
    fn check_field_defaults<'f>(
        &mut self,
        inherited: Vec<(Name, TextSpan)>,
        fields: impl Iterator<Item = (&'f Name, Option<ExprId>, TextSpan)> + Clone,
    ) {
        // Defined directly: a field may have a name that is reserved elsewhere, such as `with`.
        let scope = self.scope_manager.create_child(self.scope_manager.root());
        for (name, span) in inherited {
            if fields.clone().all(|(own, ..)| *own != name) {
                self.scope_manager
                    .define(scope, Symbol::new(name, SymbolKind::Parameter, span));
            }
        }
        self.unbuilt = fields.clone().map(|(name, ..)| name.clone()).collect();
        for (name, default, span) in fields {
            if let Some(default) = default {
                self.check_expr(default, scope);
            }
            self.unbuilt.retain(|unbuilt| unbuilt != name);
            self.scope_manager.define(
                scope,
                Symbol::new(name.clone(), SymbolKind::Parameter, span),
            );
        }
    }

    /// Defines a function's parameters in order, checking each default before its own
    /// parameter is defined: a default sees the parameters before it and nothing later.
    fn define_params(&mut self, scope: ScopeId, params: &[crate::Param]) {
        self.unbuilt = params.iter().map(|param| param.name.clone()).collect();
        for param in params {
            if let Some(default) = param.default {
                self.in_prop_default = self.has_props;
                self.check_expr(default, scope);
                self.in_prop_default = false;
            }
            self.define_built(scope, param.name.clone(), SymbolKind::Parameter, param.span);
        }
    }

    /// Defines a field or parameter whose own default has been checked, which the later defaults
    /// can read.
    fn define_built(&mut self, scope: ScopeId, name: Name, kind: SymbolKind, span: TextSpan) {
        self.unbuilt.retain(|unbuilt| *unbuilt != name);
        self.scope_manager_define(scope, name, kind, span);
    }

    /// Defines `props` in a declaration that has it: a component with a body, or an element
    /// function.
    fn define_props_value(&mut self, scope: ScopeId, span: TextSpan) {
        if self.has_props {
            // Defined directly: the name is reserved for exactly this.
            self.scope_manager.define(
                scope,
                Symbol::new(Name::new(PROPS_VALUE_NAME), SymbolKind::Parameter, span),
            );
        }
    }

    fn scope_manager_define(
        &mut self,
        scope: ScopeId,
        name: Name,
        kind: SymbolKind,
        span: TextSpan,
    ) {
        if name.as_str() == "env" {
            self.report_reserved_env(span, Some(kind));
        }
        if name.as_str() == "provide" {
            self.report_reserved_provide(span);
        }
        if name.as_str() == "with" {
            self.report_reserved_with(span);
        }
        if self.has_props && name.as_str() == PROPS_VALUE_NAME {
            self.report_reserved_props(span);
        }
        self.scope_manager
            .define(scope, Symbol::new(name, kind, span));
    }

    /// Reports `env` used as a name: it only ever starts an environment read, `env.name`.
    fn report_reserved_env(&mut self, span: TextSpan, binding: Option<SymbolKind>) {
        let message = if binding.is_some() {
            "'env' is reserved for environment values and can't be used as a name".to_string()
        } else {
            "'env' is reserved: read an environment value as `env.name`".to_string()
        };
        self.diagnostics.push(
            Diagnostic::error("reserved-name")
                .with_message(message)
                .with_label(Label::primary(
                    self.module.module_identity().to_string(),
                    span,
                ))
                .build(),
        );
    }

    /// Reports `props` used as a name where it is the value of the declaration's props.
    fn report_reserved_props(&mut self, span: TextSpan) {
        self.diagnostics.push(
            Diagnostic::error("reserved-name")
                .with_message(
                    "'props' is reserved here: it holds all of the declaration's props, so a prop, state field or loop variable can't have that name"
                        .to_string(),
                )
                .with_label(Label::primary(
                    self.module.module_identity().to_string(),
                    span,
                ))
                .build(),
        );
    }

    /// Reports a prop's default that reads `props`, which holds every prop's value and so exists
    /// only once the defaults do.
    fn report_props_in_default(&mut self, span: TextSpan) {
        self.diagnostics.push(
            Diagnostic::error("undefined-identifier")
                .with_message(
                    "A prop's default can't read `props`, which needs every default first; read an earlier prop by its name"
                        .to_string(),
                )
                .with_label(Label::primary(
                    self.module.module_identity().to_string(),
                    span,
                ))
                .build(),
        );
    }

    /// Reports `with` used as a name: after an operand it always continues a `with` expression,
    /// so a binding of that name could not be read where one is most often written.
    fn report_reserved_with(&mut self, span: TextSpan) {
        self.diagnostics.push(
            Diagnostic::error("reserved-name")
                .with_message(
                    "'with' is reserved: after a value it continues a `with` expression, so it can't name a declaration, parameter or binding"
                        .to_string(),
                )
                .with_label(Label::primary(
                    self.module.module_identity().to_string(),
                    span,
                ))
                .build(),
        );
    }

    /// Reports `env with` outside a `provide`: the environment is not a value, so it is patched
    /// only by applying a bundle with `provide env with bundle { … }`.
    fn report_reserved_env_with(&mut self, span: TextSpan) {
        self.diagnostics.push(
            Diagnostic::error("reserved-name")
                .with_message(
                    "'env' is reserved: `env with` is written only after `provide`, as `provide env with bundle { … }`"
                        .to_string(),
                )
                .with_label(Label::primary(
                    self.module.module_identity().to_string(),
                    span,
                ))
                .build(),
        );
    }

    /// Reports `provide` used as a name: at the start of an expression it always begins a
    /// `provide` block, so a function or value of that name could never be called or read.
    fn report_reserved_provide(&mut self, span: TextSpan) {
        self.diagnostics.push(
            Diagnostic::error("reserved-name")
                .with_message(
                    "'provide' is reserved: at the start of an expression it begins a `provide` block, so a name 'provide' could never be read"
                        .to_string(),
                )
                .with_label(Label::primary(
                    self.module.module_identity().to_string(),
                    span,
                ))
                .build(),
        );
    }

    fn flattened_expr_name(&self, expr_id: ExprId) -> Option<Name> {
        match self.module.raw_module().expr(expr_id) {
            ast::Expr::Ident(name) => Some(name.clone()),
            ast::Expr::Member { base, member, .. } => {
                let mut name = self.flattened_expr_name(*base)?.as_str().to_string();
                name.push('.');
                name.push_str(member.as_str());
                Some(Name::new(&name))
            }
            _ => None,
        }
    }

    fn resolves_prepared_binding(&self, name: &Name) -> bool {
        [
            PreparedNamespace::Value,
            PreparedNamespace::Element,
            PreparedNamespace::Type,
        ]
        .iter()
        .any(|namespace| self.module.resolve_binding(*namespace, name).is_some())
    }

    fn check_expr(&mut self, expr_id: ExprId, scope: ScopeId) {
        if self.probe == Some(expr_id) {
            self.probed = self.scope_manager.names_below_root(scope);
        }
        match self.module.raw_module().expr(expr_id) {
            // A contextual name resolves against the expected type at its binding site, never
            // against lexical scope, so it is deliberately not checked for an undefined name here.
            // Nor is the resolved case it becomes: it carries its declaring origin instead of a
            // name that has to be visible.
            ast::Expr::StandardColor { args, .. } | ast::Expr::StandardMath { args, .. } => {
                for arg in args {
                    self.check_expr(*arg, scope);
                }
            }
            // Nor does the name of a construction without braces, which is a case's.
            ast::Expr::Construct { args, .. } => {
                for arg in args {
                    self.check_expr(*arg, scope);
                }
            }
            ast::Expr::Literal(_)
            | ast::Expr::SuffixedLiteral { .. }
            | ast::Expr::ContextualName { .. }
            | ast::Expr::ResolvedUnionCase { .. }
            | ast::Expr::Error(_) => {}
            ast::Expr::EnvRead { .. } => {}
            ast::Expr::Provide {
                overrides,
                bundle,
                body,
                ..
            } => {
                for provided in overrides {
                    self.check_expr(provided.value, scope);
                }
                if let Some(bundle) = bundle {
                    self.check_expr(*bundle, scope);
                }
                self.check_expr(*body, scope);
            }
            ast::Expr::EnvUpdate {
                bases, overrides, ..
            } => {
                for base in bases {
                    self.check_expr(*base, scope);
                }
                for provided in overrides {
                    self.check_expr(provided.value, scope);
                }
            }
            ast::Expr::With { left, right, .. } => {
                let right = right.exprs();
                match self.module.raw_module().expr(*left) {
                    ast::Expr::Ident(name) if name.as_str() == "env" => {
                        self.report_reserved_env_with(self.module.raw_module().expr_span(expr_id));
                    }
                    _ => self.check_expr(*left, scope),
                }
                for value in right {
                    self.check_expr(value, scope);
                }
            }
            // A record's field may be called `env`, and a later default may read it.
            ast::Expr::Ident(name)
                if name.as_str() == "env"
                    && !self.scope_manager.resolves_below_root(name, scope) =>
            {
                self.report_reserved_env(self.module.raw_module().expr_span(expr_id), None);
            }
            ast::Expr::Ident(name) => {
                let kind = self.scope_manager.resolve(name, scope);
                match kind.map(|symbol| symbol.kind) {
                    None if self.in_prop_default && name.as_str() == PROPS_VALUE_NAME => {
                        self.report_props_in_default(self.module.raw_module().expr_span(expr_id));
                    }
                    None => self.record_valueless(expr_id, name, ValuelessNameKind::Undeclared),
                    Some(_) if self.scope_manager.resolves_below_root(name, scope) => {
                        self.local_references.insert(expr_id);
                    }
                    Some(SymbolKind::Type | SymbolKind::Component) => {
                        self.record_valueless(expr_id, name, ValuelessNameKind::NotAValue);
                    }
                    Some(_) => self.record_use(name, false),
                }
            }
            ast::Expr::BinaryOp { lhs, rhs, .. } | ast::Expr::Concat { lhs, rhs, .. } => {
                self.check_expr(*lhs, scope);
                self.check_expr(*rhs, scope);
            }
            ast::Expr::Range { start, end, .. } => {
                self.check_expr(*start, scope);
                self.check_expr(*end, scope);
            }
            ast::Expr::UnaryOp { expr, .. }
            | ast::Expr::ToText { expr, .. }
            | ast::Expr::Widen { expr, .. } => {
                self.check_expr(*expr, scope);
            }
            ast::Expr::Call { func, args, .. } => {
                // An intrinsic resolves before any lexical binding, so its name is never undefined
                // and never looked up in scope.
                let is_intrinsic = matches!(
                    self.module.raw_module().expr(*func),
                    ast::Expr::Ident(name) if crate::is_update_intrinsic(name.as_str())
                );
                if !is_intrinsic {
                    self.check_expr(*func, scope);
                }
                for arg in args {
                    self.check_expr(*arg, scope);
                }
            }
            ast::Expr::If {
                condition,
                then_branch,
                else_branch,
                ..
            } => {
                self.check_expr(*condition, scope);
                self.check_expr(*then_branch, scope);
                if let Some(else_branch) = else_branch {
                    self.check_expr(*else_branch, scope);
                }
            }
            ast::Expr::Match {
                scrutinee,
                arms,
                else_branch,
                ..
            } => {
                self.check_expr(*scrutinee, scope);
                for arm in arms {
                    for pattern in &arm.patterns {
                        self.check_expr(*pattern, scope);
                    }
                    self.check_expr(arm.body, scope);
                }
                if let Some(else_branch) = else_branch {
                    self.check_expr(*else_branch, scope);
                }
            }
            ast::Expr::Array { elements, .. } => {
                for element in elements {
                    self.check_expr(*element, scope);
                }
            }
            ast::Expr::Index { base, index, .. } => {
                self.check_expr(*base, scope);
                self.check_expr(*index, scope);
            }
            ast::Expr::OptionalMember { base, .. } => {
                self.check_expr(*base, scope);
            }
            ast::Expr::Exists { operand, .. } => {
                self.check_expr(*operand, scope);
            }
            ast::Expr::ConstraintCheck { expr, .. } => {
                self.check_expr(*expr, scope);
            }
            ast::Expr::NumericPattern { .. } => {}
            ast::Expr::Coalesce { left, right, .. } => {
                self.check_expr(*left, scope);
                self.check_expr(*right, scope);
            }
            ast::Expr::Member { base, .. } => {
                let flattened = self.flattened_expr_name(expr_id);
                let is_prepared_top_level = flattened
                    .as_ref()
                    .is_some_and(|name| self.resolves_prepared_binding(name));
                // An unresolved bare `Property` heading a member access is the checker's
                // diagnostic, which suggests the spelling meant; calling it undefined here as well
                // would only repeat that less usefully.
                let is_bare_property = flattened.as_ref().is_some_and(|name| {
                    name.as_str().split('.').next() == Some(crate::PROPERTY_UNION_SUFFIX)
                });

                if is_prepared_top_level {
                    self.record_use(&flattened.expect("a resolved name was flattened"), false);
                } else if !is_bare_property {
                    self.check_expr(*base, scope);
                    // The name before a `.` keeps its meaning: `Align.end` is not a case `Align`.
                    if let Some(name) = self.valueless.get_mut(base) {
                        name.kind = ValuelessNameKind::NeverACase;
                        // One that is a type is the checker's to read, also where a field that a
                        // default can't read has the name: `Theme:Theme = {Theme.light}`.
                        let symbol = self.scope_manager.resolve(&name.name, scope);
                        if symbol.is_some() {
                            self.valueless.remove(base);
                        }
                    }
                }
            }
            ast::Expr::RecordLiteral { properties, .. } => {
                for property in properties {
                    self.check_expr(property.value, scope);
                }
            }
            ast::Expr::Element { element: id, .. } => {
                let element = self.module.raw_module().element(*id);
                if !self.scope_manager.resolves_below_root(&element.tag, scope) {
                    self.record_use(&element.tag, true);
                }
                if let Some(value) = element.tag_value {
                    self.check_expr(value, scope);
                } else if self.tag_starts_with_value(&element.tag, scope) {
                    self.value_tags.push(*id);
                }
                self.check_property_entries(element.property_entries(), scope);
                for content in &element.content {
                    self.check_expr(*content, scope);
                }
            }
            ast::Expr::ActionHandler { body, span, .. } => {
                let handler_scope = self.scope_manager.create_child(scope);
                self.scope_manager_define(
                    handler_scope,
                    Name::new("action"),
                    SymbolKind::Variable,
                    *span,
                );
                self.check_expr(*body, handler_scope);
            }
            ast::Expr::Block { stmts, expr, .. } => {
                let block_scope = self.scope_manager.create_child(scope);
                for stmt in stmts {
                    match stmt {
                        ast::Stmt::Let {
                            name, init, span, ..
                        } => {
                            self.check_expr(*init, block_scope);
                            self.scope_manager_define(
                                block_scope,
                                name.clone(),
                                SymbolKind::Variable,
                                *span,
                            );
                        }
                        ast::Stmt::Expr(expr, _) => {
                            self.check_expr(*expr, block_scope);
                        }
                    }
                }
                if let Some(expr) = expr {
                    self.check_expr(*expr, block_scope);
                }
            }
            ast::Expr::For {
                item,
                index,
                iterable,
                key,
                body,
                ..
            } => {
                self.check_expr(*iterable, scope);
                let for_scope = self.scope_manager.create_child(scope);
                self.scope_manager_define(
                    for_scope,
                    item.clone(),
                    SymbolKind::Variable,
                    self.module.raw_module().expr(*body).span(),
                );
                if let Some(index_name) = index {
                    self.scope_manager_define(
                        for_scope,
                        index_name.clone(),
                        SymbolKind::Variable,
                        self.module.raw_module().expr(*body).span(),
                    );
                }
                // The key reads the item and index as the body does.
                if let Some(key) = key {
                    self.check_expr(*key, for_scope);
                }
                self.check_expr(*body, for_scope);
            }
            ast::Expr::Let {
                name, value, body, ..
            } => {
                self.check_expr(*value, scope);
                let let_scope = self.scope_manager.create_child(scope);
                self.scope_manager_define(
                    let_scope,
                    name.clone(),
                    SymbolKind::Variable,
                    self.module.raw_module().expr(*body).span(),
                );
                self.check_expr(*body, let_scope);
            }
        }
    }

    /// Whether a dotted tag starts with a value: `theme` in `theme.button`, `ui.theme` in
    /// `ui.theme.button`, `env`. The value is recorded as a use, since the tag reads it.
    ///
    /// <para>A tag that is a declared function's own name, `ui.row`, is a call of the
    /// declaration.</para>
    fn tag_starts_with_value(&mut self, tag: &Name, scope: ScopeId) -> bool {
        let Some((root, _)) = tag.as_str().split_once('.') else {
            return false;
        };
        if root == "env"
            || self
                .scope_manager
                .resolves_below_root(&Name::new(root), scope)
        {
            return true;
        }
        let ends = tag.as_str().match_indices('.').map(|(end, _)| end);
        for end in ends {
            let start = Name::new(&tag.as_str()[..end]);
            let symbol = self.scope_manager.resolve(&start, scope);
            if symbol.is_some_and(|symbol| {
                matches!(symbol.kind, SymbolKind::Function | SymbolKind::Variable)
            }) {
                self.record_use(&start, false);
                return true;
            }
        }
        let whole = self.scope_manager.resolve(tag, scope);
        whole.is_some_and(|symbol| symbol.kind == SymbolKind::Variable)
    }

    fn check_property_entries(&mut self, entries: &[PropertyEntry], scope: ScopeId) {
        for entry in entries {
            match entry {
                PropertyEntry::Value(property) => {
                    self.check_expr(property.value, scope);
                }
                PropertyEntry::Spread { operand, .. } => self.check_expr(*operand, scope),
                PropertyEntry::If {
                    condition,
                    then_entries,
                    else_entries,
                    ..
                } => {
                    self.check_expr(*condition, scope);
                    self.check_property_entries(then_entries, scope);
                    self.check_property_entries(else_entries, scope);
                }
                PropertyEntry::ConditionList {
                    arms, else_entries, ..
                } => {
                    for arm in arms {
                        self.check_expr(arm.condition, scope);
                        self.check_property_entries(&arm.entries, scope);
                    }
                    self.check_property_entries(else_entries, scope);
                }
                PropertyEntry::Match {
                    scrutinee,
                    arms,
                    else_entries,
                    ..
                } => {
                    self.check_expr(*scrutinee, scope);
                    for arm in arms {
                        for pattern in &arm.patterns {
                            self.check_expr(*pattern, scope);
                        }
                        self.check_property_entries(&arm.entries, scope);
                    }
                    self.check_property_entries(else_entries, scope);
                }
            }
        }
    }

    /// Records that no visible value has the name that the expression `expr` is.
    fn record_valueless(&mut self, expr: ExprId, name: &Name, kind: ValuelessNameKind) {
        let is_ambiguous = self
            .module
            .ambiguous_names()
            .iter()
            .any(|ambiguous| ambiguous == name.as_str());
        let kind = if is_ambiguous || self.unbuilt.contains(name) {
            ValuelessNameKind::NeverACase
        } else {
            kind
        };
        self.valueless.insert(
            expr,
            ValuelessName {
                name: name.clone(),
                span: self.module.raw_module().expr_span(expr),
                kind,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ast, InterfaceItem, InterfaceItemKind, InterfaceParam, LocalDefinitionId, LoweredModule,
        PreparedBinding, PreparedBindingOrigin, PreparedBindingTarget, PreparedItemKind,
        PreparedModule, PreparedNamespace, Visibility,
    };
    use nx_diagnostics::TextSize;

    #[test]
    fn test_symbol_creation() {
        let name = Name::new("x");
        let span = TextSpan::new(TextSize::from(0), TextSize::from(5));
        let symbol = Symbol::new(name.clone(), SymbolKind::Variable, span);

        assert_eq!(symbol.name, name);
        assert_eq!(symbol.kind, SymbolKind::Variable);
        assert_eq!(symbol.span, span);
        assert!(symbol.expr.is_none());
    }

    #[test]
    fn test_symbol_kind_str() {
        assert_eq!(SymbolKind::Function.as_str(), "function");
        assert_eq!(SymbolKind::Component.as_str(), "component");
        assert_eq!(SymbolKind::Variable.as_str(), "variable");
        assert_eq!(SymbolKind::Parameter.as_str(), "parameter");
        assert_eq!(SymbolKind::Type.as_str(), "type");
    }

    #[test]
    fn test_scope_creation() {
        let scope = Scope::new();
        assert!(scope.parent.is_none());
        assert!(scope.is_empty());
    }

    #[test]
    fn test_scope_define() {
        let mut scope = Scope::new();
        let name = Name::new("x");
        let span = TextSpan::new(TextSize::from(0), TextSize::from(1));
        let symbol = Symbol::new(name.clone(), SymbolKind::Variable, span);

        scope.define(symbol);
        assert_eq!(scope.len(), 1);
        assert!(scope.lookup_local(&name).is_some());
    }

    #[test]
    fn test_scope_lookup() {
        let mut scope = Scope::new();
        let name = Name::new("test");
        let span = TextSpan::new(TextSize::from(0), TextSize::from(4));
        let symbol = Symbol::new(name.clone(), SymbolKind::Function, span);

        scope.define(symbol.clone());

        let found = scope.lookup_local(&name);
        assert!(found.is_some());
        assert_eq!(found.unwrap().name, name);
        assert_eq!(found.unwrap().kind, SymbolKind::Function);
    }

    #[test]
    fn test_scope_manager_creation() {
        let manager = ScopeManager::new();
        let root_scope = manager.get(manager.root());
        assert!(root_scope.parent.is_none());
        assert!(root_scope.is_empty());
    }

    #[test]
    fn test_scope_manager_child() {
        let mut manager = ScopeManager::new();
        let root = manager.root();
        let child = manager.create_child(root);

        let child_scope = manager.get(child);
        assert_eq!(child_scope.parent, Some(root));
    }

    #[test]
    fn test_scope_manager_resolve_local() {
        let mut manager = ScopeManager::new();
        let root = manager.root();

        let name = Name::new("foo");
        let span = TextSpan::new(TextSize::from(0), TextSize::from(3));
        let symbol = Symbol::new(name.clone(), SymbolKind::Function, span);

        manager.define(root, symbol);

        let found = manager.resolve(&name, root);
        assert!(found.is_some());
        assert_eq!(found.unwrap().name, name);
    }

    #[test]
    fn test_scope_manager_resolve_parent() {
        let mut manager = ScopeManager::new();
        let root = manager.root();
        let child = manager.create_child(root);

        // Define symbol in root
        let name = Name::new("outer");
        let span = TextSpan::new(TextSize::from(0), TextSize::from(5));
        let symbol = Symbol::new(name.clone(), SymbolKind::Variable, span);
        manager.define(root, symbol);

        // Resolve from child - should find in parent
        let found = manager.resolve(&name, child);
        assert!(found.is_some());
        assert_eq!(found.unwrap().name, name);
    }

    #[test]
    fn test_scope_manager_shadowing() {
        let mut manager = ScopeManager::new();
        let root = manager.root();
        let child = manager.create_child(root);

        let name = Name::new("x");
        let span1 = TextSpan::new(TextSize::from(0), TextSize::from(1));
        let span2 = TextSpan::new(TextSize::from(10), TextSize::from(11));

        // Define in root
        let symbol1 = Symbol::new(name.clone(), SymbolKind::Variable, span1);
        manager.define(root, symbol1);

        // Shadow in child
        let symbol2 = Symbol::new(name.clone(), SymbolKind::Variable, span2);
        manager.define(child, symbol2);

        // Resolve from child - should find child's version
        let found = manager.resolve(&name, child);
        assert!(found.is_some());
        assert_eq!(found.unwrap().span, span2); // Child's span, not parent's
    }

    #[test]
    fn test_scope_manager_undefined() {
        let manager = ScopeManager::new();
        let root = manager.root();
        let name = Name::new("undefined");

        let found = manager.resolve(&name, root);
        assert!(found.is_none());
    }

    #[test]
    fn test_build_scopes_empty_module() {
        let module = LoweredModule::new(crate::SourceId::new(0));
        let prepared = PreparedModule::standalone("empty.nx", module);
        let (manager, diagnostics) = build_scopes(&prepared);

        assert!(manager.get(manager.root()).is_empty());
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn test_build_scopes_registers_component_symbols() {
        let mut module = LoweredModule::new(crate::SourceId::new(0));
        let span = TextSpan::new(TextSize::from(0), TextSize::from(9));
        let body = module.alloc_expr(crate::ast::Expr::Error(span));
        module.add_item(crate::Item::Component(crate::Component {
            name: Name::new("SearchBox"),
            visibility: crate::Visibility::Internal,
            is_abstract: false,
            is_external: false,
            base: None,
            base_span: None,
            type_params: Vec::new(),
            props: Vec::new(),
            emits: Vec::new(),
            state: Vec::new(),
            body: Some(body),
            doc: None,
            span,
        }));

        let prepared = PreparedModule::standalone("component.nx", module);
        let (manager, diagnostics) = build_scopes(&prepared);
        let symbol = manager
            .resolve(&Name::new("SearchBox"), manager.root())
            .expect("Expected component symbol in root scope");

        assert_eq!(symbol.kind, SymbolKind::Component);
        assert_eq!(symbol.name.as_str(), "SearchBox");
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn test_build_scopes_registers_top_level_value_symbols() {
        let mut module = LoweredModule::new(crate::SourceId::new(0));
        let span = TextSpan::new(TextSize::from(0), TextSize::from(5));
        let value = module.alloc_expr(crate::ast::Expr::Literal(crate::ast::Literal::Int(42)));
        module.add_item(crate::Item::Value(crate::ValueDef {
            name: Name::new("answer"),
            visibility: crate::Visibility::Export,
            ty: Some(crate::ast::TypeRef::name("int")),
            value,
            doc: None,
            span,
        }));

        let prepared = PreparedModule::standalone("value.nx", module);
        let (manager, diagnostics) = build_scopes(&prepared);
        let symbol = manager
            .resolve(&Name::new("answer"), manager.root())
            .expect("Expected top-level value symbol in root scope");

        assert_eq!(symbol.kind, SymbolKind::Variable);
        assert_eq!(symbol.name.as_str(), "answer");
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn test_build_scopes_registers_private_top_level_symbols() {
        let mut module = LoweredModule::new(crate::SourceId::new(0));
        let span = TextSpan::new(TextSize::from(0), TextSize::from(6));
        let value = module.alloc_expr(crate::ast::Expr::Literal(crate::ast::Literal::Int(7)));
        module.add_item(crate::Item::Value(crate::ValueDef {
            name: Name::new("secret"),
            visibility: crate::Visibility::Private,
            ty: Some(crate::ast::TypeRef::name("int")),
            value,
            doc: None,
            span,
        }));

        let prepared = PreparedModule::standalone("private.nx", module);
        let (manager, diagnostics) = build_scopes(&prepared);
        let symbol = manager
            .resolve(&Name::new("secret"), manager.root())
            .expect("Expected private symbol in the defining module scope");

        assert_eq!(symbol.kind, SymbolKind::Variable);
        assert_eq!(symbol.name.as_str(), "secret");
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn qualified_prepared_binding_does_not_report_undefined_base_identifier() {
        let source = r#"let root() = { Math.addOne(41) }"#;
        let parse = nx_syntax::parse_str(source, "qualified.nx");
        let tree = parse.tree.expect("Expected syntax tree");
        let mut prepared = PreparedModule::standalone(
            "qualified.nx",
            crate::lower(tree.root(), crate::SourceId::new(parse.source_id.as_u32())),
        );

        let imported_function = InterfaceItem {
            module_identity: "math/add.nx".to_string(),
            item_name: "addOne".to_string(),
            definition_id: LocalDefinitionId::new(0),
            visibility: Visibility::Export,
            item: InterfaceItemKind::Function {
                form: crate::FunctionForm::Paren,
                params: vec![InterfaceParam {
                    name: Name::new("n"),
                    ty: ast::TypeRef::name("int"),
                    is_content: false,
                    optional: false,
                    has_default: false,
                    doc: None,
                    span: TextSpan::default(),
                }],
                return_type: Some(ast::TypeRef::name("int")),
                span: TextSpan::default(),
            },
            doc: None,
        };
        prepared.insert_binding(PreparedBinding {
            visible_name: Name::new("Math.addOne"),
            namespace: PreparedNamespace::Value,
            kind: PreparedItemKind::Function,
            origin: PreparedBindingOrigin::Imported {
                module_identity: imported_function.module_identity.clone(),
            },
            target: PreparedBindingTarget::Imported {
                item: Box::new(imported_function),
                raw: None,
            },
        });

        let (scopes, _) = build_scopes(&prepared);
        let valueless = check_names(&prepared, &scopes).valueless;

        assert!(
            valueless.is_empty(),
            "Expected the qualified prepared binding to be found, got {valueless:?}"
        );
    }

    #[test]
    fn property_fragment_condition_branch_identifiers_are_checked() {
        let source = r#"
            let render(showLabel:boolean, label:string) = {
                <Button if showLabel { text={label} } />
            }
        "#;
        let parse = nx_syntax::parse_str(source, "property-fragment-scope.nx");
        let tree = parse.tree.expect("Expected syntax tree");
        let prepared = PreparedModule::standalone(
            "property-fragment-scope.nx",
            crate::lower(tree.root(), crate::SourceId::new(parse.source_id.as_u32())),
        );

        let (scopes, _) = build_scopes(&prepared);
        let valueless = check_names(&prepared, &scopes).valueless;

        assert!(
            valueless.is_empty(),
            "Expected property fragment identifiers to resolve, got {valueless:?}"
        );
    }

    #[test]
    fn property_fragment_match_branch_identifiers_are_checked() {
        let source = r#"
            type LoadState = idle | failed { message:string }
            let render(state:LoadState) = {
                <Notice if state is {
                    LoadState.failed => message={missing}
                    else => message=""
                } />
            }
        "#;
        let parse = nx_syntax::parse_str(source, "property-fragment-match-scope.nx");
        let tree = parse.tree.expect("Expected syntax tree");
        let prepared = PreparedModule::standalone(
            "property-fragment-match-scope.nx",
            crate::lower(tree.root(), crate::SourceId::new(parse.source_id.as_u32())),
        );

        let (scopes, _) = build_scopes(&prepared);
        let valueless = check_names(&prepared, &scopes).valueless;

        assert!(
            valueless
                .values()
                .any(|name| name.name.as_str() == "missing"),
            "Expected the name inside the property match branch, got {valueless:?}"
        );
    }

    #[test]
    fn undefined_identifier_has_identifier_span() {
        let source = r#"let render(label:string) = { missing }"#;
        let parse = nx_syntax::parse_str(source, "undefined-span.nx");
        let tree = parse.tree.expect("Expected syntax tree");
        let prepared = PreparedModule::standalone(
            "undefined-span.nx",
            crate::lower(tree.root(), crate::SourceId::new(parse.source_id.as_u32())),
        );

        let (scopes, _) = build_scopes(&prepared);
        let valueless = check_names(&prepared, &scopes).valueless;
        let [found] = valueless.values().collect::<Vec<_>>()[..] else {
            panic!("Expected one name without a value, got {valueless:?}");
        };
        assert_eq!(found.kind, ValuelessNameKind::Undeclared);
        let start = TextSize::try_from(source.find("missing").expect("Expected missing in source"))
            .expect("Expected identifier offset to fit in TextSize");
        let end = start + TextSize::try_from("missing".len()).expect("Expected identifier length");

        assert_eq!(found.span, TextSpan::new(start, end));
    }

    #[test]
    fn undefined_qualified_name_has_base_identifier_span() {
        let source = r#"let render() = { missing.prop }"#;
        let parse = nx_syntax::parse_str(source, "undefined-qualified-span.nx");
        let tree = parse.tree.expect("Expected syntax tree");
        let prepared = PreparedModule::standalone(
            "undefined-qualified-span.nx",
            crate::lower(tree.root(), crate::SourceId::new(parse.source_id.as_u32())),
        );

        let (scopes, _) = build_scopes(&prepared);
        let valueless = check_names(&prepared, &scopes).valueless;
        let [found] = valueless.values().collect::<Vec<_>>()[..] else {
            panic!("Expected one name without a value, got {valueless:?}");
        };
        assert_eq!(found.kind, ValuelessNameKind::NeverACase);
        let start = TextSize::try_from(source.find("missing").expect("Expected missing in source"))
            .expect("Expected identifier offset to fit in TextSize");
        let end = start + TextSize::try_from("missing".len()).expect("Expected identifier length");

        assert_eq!(found.span, TextSpan::new(start, end));
    }
}
