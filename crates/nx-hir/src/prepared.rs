use crate::{
    ast, Component, ComponentEmit, Doc, FunctionForm, Item, LoweredModule, LoweringDiagnostic,
    Name, RecordField, RecordKind, SourceId, TypeAlias, TypeParameter, UnionCaseDef,
    UnionCaseField, UnionDef, Visibility,
};
use nx_diagnostics::TextSpan;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Stable identity for one top-level definition inside a raw lowered module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LocalDefinitionId(u32);

impl LocalDefinitionId {
    /// Creates a new local definition identifier from an item index.
    pub fn new(id: u32) -> Self {
        Self(id)
    }

    /// Returns the underlying numeric value.
    pub fn as_u32(self) -> u32 {
        self.0
    }

    /// Returns the raw item index for this definition.
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// Top-level namespace used by prepared binding lookup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PreparedNamespace {
    Value,
    Type,
    Element,
}

/// Kind of top-level declaration reachable through prepared bindings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PreparedItemKind {
    Function,
    Value,
    Component,
    TypeAlias,
    Union,
    Record,
}

impl PreparedItemKind {
    /// Returns every prepared namespace this kind contributes to.
    pub fn namespaces(self) -> &'static [PreparedNamespace] {
        match self {
            PreparedItemKind::Function => &[PreparedNamespace::Value, PreparedNamespace::Element],
            PreparedItemKind::Value => &[PreparedNamespace::Value],
            PreparedItemKind::Component => &[PreparedNamespace::Element],
            PreparedItemKind::TypeAlias => &[PreparedNamespace::Type],
            PreparedItemKind::Union => &[PreparedNamespace::Type],
            PreparedItemKind::Record => &[PreparedNamespace::Type, PreparedNamespace::Element],
        }
    }
}

/// Imported function parameter metadata published through a library interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterfaceParam {
    pub name: Name,
    pub ty: ast::TypeRef,
    pub is_content: bool,
    /// Whether the parameter carries the `?` mark.
    pub optional: bool,
    /// Whether the parameter has a default, which the declaring function evaluates.
    pub has_default: bool,
    pub doc: Option<Doc>,
    pub span: TextSpan,
}

impl InterfaceParam {
    /// Whether a caller may leave the parameter out: it is optional or has a default.
    pub fn is_omissible(&self) -> bool {
        self.optional || self.has_default
    }
}

/// Imported field metadata published through a library interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterfaceField {
    pub name: Name,
    pub ty: ast::TypeRef,
    pub is_content: bool,
    /// Whether the field carries the `?` mark.
    pub optional: bool,
    pub is_required: bool,
    pub doc: Option<Doc>,
    pub span: TextSpan,
}

/// Imported discriminated union case metadata published through a library interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterfaceUnionCase {
    pub name: Name,
    pub implicit: Option<TextSpan>,
    pub fields: Vec<InterfaceField>,
    /// Whether the case's fields are declared in parentheses.
    pub positional: bool,
    pub units: Option<crate::UnitsClause>,
    pub doc: Option<Doc>,
    pub span: TextSpan,
}

/// Optional back-reference from imported interface metadata to a raw lowered item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedRawRef {
    pub module_identity: String,
    pub definition_id: LocalDefinitionId,
}

/// Interface-only representation of one published declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InterfaceItemKind {
    Function {
        form: FunctionForm,
        params: Vec<InterfaceParam>,
        /// The declared result type. `None` when the result type is inferred: it is then the one
        /// the declaring module's own analysis found.
        return_type: Option<ast::TypeRef>,
        span: TextSpan,
    },
    Value {
        /// The declared type, or `None` when it is inferred, as for a function's result.
        ty: Option<ast::TypeRef>,
        span: TextSpan,
    },
    Component {
        is_abstract: bool,
        is_external: bool,
        base: Option<Name>,
        type_params: Vec<TypeParameter>,
        props: Vec<InterfaceField>,
        emits: Vec<ComponentEmit>,
        state: Vec<InterfaceField>,
        span: TextSpan,
    },
    TypeAlias {
        ty: ast::TypeRef,
        units: Option<crate::UnitsClause>,
        span: TextSpan,
    },
    Union {
        base: Option<Name>,
        cases: Vec<InterfaceUnionCase>,
        /// The target of a derived `<Target>.Property` union, when this is one.
        property_target: Option<Name>,
        span: TextSpan,
    },
    Record {
        kind: RecordKind,
        is_abstract: bool,
        base: Option<Name>,
        /// Type parameters, in declaration order, so an importing module can apply the record.
        type_params: Vec<TypeParameter>,
        properties: Vec<InterfaceField>,
        /// Whether the record's fields are declared in parentheses.
        positional: bool,
        /// The record's own key clause, so a record that extends it and a loop over its items in
        /// another module see the key.
        key: Option<crate::KeyClause>,
        span: TextSpan,
    },
}

impl InterfaceItemKind {
    /// Returns the declaration kind described by this interface item.
    pub fn kind(&self) -> PreparedItemKind {
        match self {
            Self::Function { .. } => PreparedItemKind::Function,
            Self::Value { .. } => PreparedItemKind::Value,
            Self::Component { .. } => PreparedItemKind::Component,
            Self::TypeAlias { .. } => PreparedItemKind::TypeAlias,
            Self::Union { .. } => PreparedItemKind::Union,
            Self::Record { .. } => PreparedItemKind::Record,
        }
    }
}

/// Published interface metadata for one stable top-level definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterfaceItem {
    pub module_identity: String,
    pub item_name: String,
    pub definition_id: LocalDefinitionId,
    pub visibility: Visibility,
    pub item: InterfaceItemKind,
    pub doc: Option<Doc>,
}

/// Origin of one prepared visible binding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreparedBindingOrigin {
    Local,
    Peer { module_identity: String },
    Imported { module_identity: String },
}

/// Stable target reached by a prepared binding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreparedBindingTarget {
    Local {
        definition_id: LocalDefinitionId,
    },
    Peer {
        module_identity: String,
        definition_id: LocalDefinitionId,
    },
    Imported {
        /// Boxed, since an interface item is several times the size of the other variants.
        item: Box<InterfaceItem>,
        raw: Option<ImportedRawRef>,
    },
}

/// One prepared visible binding in a single namespace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedBinding {
    pub visible_name: Name,
    pub namespace: PreparedNamespace,
    pub kind: PreparedItemKind,
    pub origin: PreparedBindingOrigin,
    pub target: PreparedBindingTarget,
}

impl PreparedBinding {
    /// Returns the stable target module identity for this binding.
    pub fn module_identity<'a>(&'a self, current_module_identity: &'a str) -> &'a str {
        match &self.target {
            PreparedBindingTarget::Local { .. } => current_module_identity,
            PreparedBindingTarget::Peer {
                module_identity, ..
            } => module_identity,
            PreparedBindingTarget::Imported { item, .. } => item.module_identity.as_str(),
        }
    }

    /// Returns the stable target definition identity for this binding.
    pub fn definition_id(&self) -> LocalDefinitionId {
        match &self.target {
            PreparedBindingTarget::Local { definition_id }
            | PreparedBindingTarget::Peer { definition_id, .. } => *definition_id,
            PreparedBindingTarget::Imported { item, .. } => item.definition_id,
        }
    }
}

/// One resolved prepared binding target used by later semantic phases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedPreparedItem {
    Raw {
        module_identity: String,
        definition_id: LocalDefinitionId,
        item: Item,
        origin: PreparedBindingOrigin,
    },
    Imported {
        item: InterfaceItem,
        raw: Option<ImportedRawRef>,
        origin: PreparedBindingOrigin,
    },
}

impl ResolvedPreparedItem {
    /// Returns the kind of declaration this resolved item represents.
    pub fn kind(&self) -> PreparedItemKind {
        match self {
            ResolvedPreparedItem::Raw { item, .. } => prepared_item_kind(item),
            ResolvedPreparedItem::Imported { item, .. } => item.item.kind(),
        }
    }

    /// Returns the stable target module identity.
    pub fn module_identity(&self) -> &str {
        match self {
            ResolvedPreparedItem::Raw {
                module_identity, ..
            } => module_identity.as_str(),
            ResolvedPreparedItem::Imported { item, .. } => item.module_identity.as_str(),
        }
    }

    /// Returns the stable local definition identity within the owning module.
    pub fn definition_id(&self) -> LocalDefinitionId {
        match self {
            ResolvedPreparedItem::Raw { definition_id, .. } => *definition_id,
            ResolvedPreparedItem::Imported { item, .. } => item.definition_id,
        }
    }

    /// Returns the declaration this resolved item addresses.
    pub fn declaring_origin(&self) -> DeclaringOrigin {
        DeclaringOrigin::new(self.module_identity(), self.definition_id())
    }
}

#[derive(Debug, Clone, Default)]
struct PreparedBindings {
    value: FxHashMap<Name, PreparedBinding>,
    ty: FxHashMap<Name, PreparedBinding>,
    element: FxHashMap<Name, PreparedBinding>,
}

impl PreparedBindings {
    fn map(&self, namespace: PreparedNamespace) -> &FxHashMap<Name, PreparedBinding> {
        match namespace {
            PreparedNamespace::Value => &self.value,
            PreparedNamespace::Type => &self.ty,
            PreparedNamespace::Element => &self.element,
        }
    }

    fn map_mut(&mut self, namespace: PreparedNamespace) -> &mut FxHashMap<Name, PreparedBinding> {
        match namespace {
            PreparedNamespace::Value => &mut self.value,
            PreparedNamespace::Type => &mut self.ty,
            PreparedNamespace::Element => &mut self.element,
        }
    }
}

/// The declaration a nominal type comes from.
///
/// `(module identity, definition id)` is the address a resolved program already uses to reach an
/// item, so a type built during analysis and a reference resolved during code generation name the
/// same declaration by the same key. A `Name` carried alongside this is display information: it is
/// whatever spelling the observer happened to reach the declaration under.
///
/// <para>This is also what a module's own namespace resolves a type name to. A declaration's type
/// references are written in the namespace of the module that wrote them, which includes what that
/// module imported. Resolving such a reference among the declaring module's own top-level items
/// alone finds nothing when the type came from a third module, and falling back to the consumer's
/// namespace is what lets an unrelated same-named local declaration stand in for it.</para>
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DeclaringOrigin {
    module_identity: Arc<str>,
    definition_id: LocalDefinitionId,
}

impl DeclaringOrigin {
    /// Creates an origin addressing one definition in one module.
    pub fn new(module_identity: impl AsRef<str>, definition_id: LocalDefinitionId) -> Self {
        Self {
            module_identity: Arc::from(module_identity.as_ref()),
            definition_id,
        }
    }

    /// Returns the stable identity of the declaring module.
    pub fn module_identity(&self) -> &str {
        &self.module_identity
    }

    /// Returns the declaration's stable identity within its module.
    pub fn definition_id(&self) -> LocalDefinitionId {
        self.definition_id
    }
}

/// Decides whether two nominal references denote the same declaration.
///
/// <para>Two origins are the same declaration or they are not; what each side spells the type is
/// display information and never decides. A name decides only where neither side could be given an
/// origin at all, which is what a context holding no resolved program has. A reference that knows
/// its origin is never the same as one that does not, so a path that forgets to carry origin fails
/// loudly rather than quietly matching on spelling again.</para>
///
/// <para>This is the one rule, for records, components, unions, and union cases alike. Written
/// once per kind it drifts, and a kind whose copy drifts is a kind where a same-named foreign
/// declaration is accepted again.</para>
pub fn same_declaration(
    lhs_origin: Option<&DeclaringOrigin>,
    lhs_name: &Name,
    rhs_origin: Option<&DeclaringOrigin>,
    rhs_name: &Name,
) -> bool {
    match (lhs_origin, rhs_origin) {
        (Some(lhs), Some(rhs)) => lhs == rhs,
        (None, None) => lhs_name == rhs_name,
        _ => false,
    }
}

/// The identity an inheritance walk is keyed by.
///
/// <para>A walk that crosses module boundaries cannot key itself by spelling: `Shape extends
/// ui.Shape` is two declarations, and a name-keyed stack reads the second visit as a cycle. Where a
/// context reached no declaration at all — one holding no resolved program — the spelling is all
/// there is, and two of those are the same only when they spell the same name, which mirrors
/// `same_declaration`.</para>
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum DeclarationKey {
    /// The declaration a reference reached.
    Declared(DeclaringOrigin),
    /// The spelling a reference used, where it reached no declaration.
    Spelled(Name),
}

impl DeclarationKey {
    /// Keys a reference by the declaration it reached, falling back to its spelling.
    pub fn new(origin: Option<DeclaringOrigin>, name: &Name) -> Self {
        match origin {
            Some(origin) => Self::Declared(origin),
            None => Self::Spelled(name.clone()),
        }
    }
}

/// Every name one module resolves in the namespaces that can name a type, and the declaration
/// each resolves to.
///
/// Records and unions are reached through the type namespace, components through the element
/// namespace. Both can type a property, so both are needed to resolve a contract where it was
/// written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModuleNamespace {
    types: FxHashMap<Name, DeclaringOrigin>,
    elements: FxHashMap<Name, DeclaringOrigin>,
}

impl ModuleNamespace {
    /// Returns the declaration one name reaches in the given namespace.
    pub fn entry(&self, namespace: PreparedNamespace, name: &Name) -> Option<&DeclaringOrigin> {
        match namespace {
            PreparedNamespace::Type => self.types.get(name),
            PreparedNamespace::Element => self.elements.get(name),
            PreparedNamespace::Value => None,
        }
    }

    /// Returns every type name this namespace resolves, with the declaration each reaches.
    pub fn types(&self) -> impl Iterator<Item = (&Name, &DeclaringOrigin)> {
        self.types.iter()
    }
}

/// Collects the namespace described by one module's prepared bindings.
pub fn module_namespace_from_bindings<'a>(
    module_identity: &str,
    bindings: impl IntoIterator<Item = &'a PreparedBinding>,
) -> ModuleNamespace {
    let mut namespace = ModuleNamespace::default();
    for binding in bindings {
        let target = match binding.namespace {
            PreparedNamespace::Type => &mut namespace.types,
            PreparedNamespace::Element => &mut namespace.elements,
            PreparedNamespace::Value => continue,
        };
        target.insert(
            binding.visible_name.clone(),
            DeclaringOrigin::new(
                binding.module_identity(module_identity),
                binding.definition_id(),
            ),
        );
    }
    namespace
}

/// Prepared analysis surface for one source file.
///
/// This preserves the raw file-local module while exposing explicit visible bindings for the
/// caller-prepared namespace used by semantic validation, scope building, and type analysis.
#[derive(Debug, Clone)]
pub struct PreparedModule {
    module_identity: String,
    raw_module: LoweredModule,
    bindings: PreparedBindings,
    peer_modules: FxHashMap<String, Arc<LoweredModule>>,
    peer_namespaces: FxHashMap<String, Arc<ModuleNamespace>>,
    diagnostics: Vec<LoweringDiagnostic>,
    /// The spans of the imports whose names are not all there: ones that did not resolve, and
    /// ones whose target module lost a declaration to an error.
    incomplete_imports: Vec<TextSpan>,
    /// Bindings of environment values that another binding of the same visible name kept out of
    /// the namespace: a second import of `env.colorMode`. An `env.` read sees every one of them,
    /// so it can report the name as ambiguous rather than resolve it to whichever came first.
    hidden_environment_bindings: Vec<PreparedBinding>,
    /// The visible names two imports both provide, which a diagnostic reports as ambiguous.
    ambiguous_names: Vec<String>,
}

impl PreparedModule {
    /// Creates a prepared module with local bindings for the raw file-local definitions.
    pub fn new(module_identity: impl Into<String>, raw_module: LoweredModule) -> Self {
        let module_identity = module_identity.into();
        let mut prepared = Self {
            module_identity,
            raw_module,
            bindings: PreparedBindings::default(),
            peer_modules: FxHashMap::default(),
            peer_namespaces: FxHashMap::default(),
            diagnostics: Vec::new(),
            incomplete_imports: Vec::new(),
            hidden_environment_bindings: Vec::new(),
            ambiguous_names: Vec::new(),
        };
        prepared.add_local_bindings();
        prepared
    }

    /// Creates a trivial standalone prepared module from one raw lowered module.
    pub fn standalone(module_identity: impl Into<String>, raw_module: LoweredModule) -> Self {
        Self::new(module_identity, raw_module)
    }

    /// Returns the preserved raw module identity.
    pub fn module_identity(&self) -> &str {
        self.module_identity.as_str()
    }

    /// Returns the preserved raw lowered module.
    pub fn raw_module(&self) -> &LoweredModule {
        &self.raw_module
    }

    /// Returns mutable access to the preserved raw lowered module.
    pub fn raw_module_mut(&mut self) -> &mut LoweredModule {
        &mut self.raw_module
    }

    /// Consumes the prepared module and returns the preserved raw lowered module.
    pub fn into_raw_module(self) -> LoweredModule {
        self.raw_module
    }

    /// Returns the preserved source id.
    pub fn source_id(&self) -> SourceId {
        self.raw_module.source_id
    }

    /// Returns prepared binding diagnostics accumulated during namespace construction.
    pub fn diagnostics(&self) -> &[LoweringDiagnostic] {
        &self.diagnostics
    }

    /// Records one prepared-binding diagnostic.
    pub fn add_diagnostic(&mut self, diagnostic: LoweringDiagnostic) {
        self.diagnostics.push(diagnostic);
    }

    /// Records that two imports both provide the visible name `name`, as the diagnostic recorded
    /// with it reports, so tools can leave the name out without reading the diagnostic's text.
    pub fn mark_name_ambiguous(&mut self, name: impl Into<String>) {
        let name = name.into();
        if !self.ambiguous_names.contains(&name) {
            self.ambiguous_names.push(name);
        }
    }

    /// The visible names two imports both provide, in the order they were found.
    pub fn ambiguous_names(&self) -> &[String] {
        &self.ambiguous_names
    }

    /// Records that the import written at `span` did not bind every name its author meant it
    /// to: it did not resolve, or its target module lost a declaration to an error and binds only
    /// the declarations that survived.
    ///
    /// <para>A diagnostic already says why — at the import, or in the target. A later phase uses
    /// this to leave alone the names such an import would have made visible, rather than
    /// reporting each one as missing. It changes nothing about what the import binds.</para>
    pub fn mark_import_incomplete(&mut self, span: TextSpan) {
        self.incomplete_imports.push(span);
    }

    /// Whether the import written at `span` did not bind every name its author meant it to.
    pub fn is_import_incomplete(&self, span: TextSpan) -> bool {
        self.incomplete_imports.contains(&span)
    }

    /// Registers a peer raw module that local prepared bindings may resolve into.
    pub fn add_peer_module(
        &mut self,
        module_identity: impl Into<String>,
        module: Arc<LoweredModule>,
    ) {
        self.peer_modules.insert(module_identity.into(), module);
    }

    /// Registers the namespace one peer module resolves in, so a type reference that peer wrote
    /// is resolved where it was written rather than re-resolved here.
    pub fn add_peer_namespace(
        &mut self,
        module_identity: impl Into<String>,
        namespace: Arc<ModuleNamespace>,
    ) {
        self.peer_namespaces
            .insert(module_identity.into(), namespace);
    }

    /// Retains the dependency modules and namespaces needed to read another module's types.
    /// This shares peer context without importing any names into the consumer's bindings.
    pub fn add_peer_context(&mut self, source: &PreparedModule) {
        self.peer_modules.extend(
            source
                .peer_modules
                .iter()
                .map(|(identity, module)| (identity.clone(), module.clone())),
        );
        self.peer_namespaces.extend(
            source
                .peer_namespaces
                .iter()
                .map(|(identity, namespace)| (identity.clone(), namespace.clone())),
        );
    }

    /// Resolves one name in a peer module's own namespace.
    pub fn peer_entry(
        &self,
        namespace: PreparedNamespace,
        module_identity: &str,
        name: &Name,
    ) -> Option<&DeclaringOrigin> {
        self.peer_namespaces
            .get(module_identity)?
            .entry(namespace, name)
    }

    /// Resolves one name in the namespace of `module_identity`, wherever that module is.
    ///
    /// The local module resolves through its own prepared bindings; any other module resolves
    /// through the namespace registered for it, falling back to its own top-level items when no
    /// namespace was registered — which is what a module analyzed outside a graph has.
    pub fn resolve_in_module(
        &self,
        namespace: PreparedNamespace,
        module_identity: &str,
        name: &Name,
    ) -> Option<ResolvedPreparedItem> {
        if module_identity == self.module_identity {
            return self
                .resolve_binding(namespace, name)
                .and_then(|binding| self.resolve_prepared_item(binding));
        }

        if let Some(origin) = self.peer_entry(namespace, module_identity, name) {
            if let Some(item) = self.item_at(origin.module_identity(), origin.definition_id()) {
                return Some(ResolvedPreparedItem::Raw {
                    module_identity: origin.module_identity().to_string(),
                    definition_id: origin.definition_id(),
                    item: item.clone(),
                    origin: PreparedBindingOrigin::Peer {
                        module_identity: origin.module_identity().to_string(),
                    },
                });
            }
        }

        let peer = self.peer_modules.get(module_identity)?;
        let (definition_id, item) = peer.find_item_with_definition(name.as_str())?;
        Some(ResolvedPreparedItem::Raw {
            module_identity: module_identity.to_string(),
            definition_id,
            item: item.clone(),
            origin: PreparedBindingOrigin::Peer {
                module_identity: module_identity.to_string(),
            },
        })
    }

    /// Returns one item by its declaring address, wherever that module is.
    ///
    /// <para>A peer's namespace can name a declaration back in *this* module — a peer that imports
    /// something this module exports — so the local raw module is a candidate address like any
    /// peer, not just the starting point.</para>
    pub fn item_at(
        &self,
        module_identity: &str,
        definition_id: LocalDefinitionId,
    ) -> Option<&Item> {
        if module_identity == self.module_identity {
            return self.raw_module.item_by_definition(definition_id);
        }

        self.peer_modules
            .get(module_identity)
            .and_then(|module| module.item_by_definition(definition_id))
    }

    /// Inserts one prepared visible binding.
    pub fn insert_binding(&mut self, binding: PreparedBinding) {
        self.bindings
            .map_mut(binding.namespace)
            .insert(binding.visible_name.clone(), binding);
    }

    /// Keeps a binding of an environment value that a binding of the same visible name kept out
    /// of the namespace, for [`Self::environment_bindings`].
    pub fn hide_environment_binding(&mut self, binding: PreparedBinding) {
        if crate::environment_binding_name(binding.visible_name.as_str()).is_some() {
            self.hidden_environment_bindings.push(binding);
        }
    }

    /// Every value binding of an environment value, those another binding of the same visible
    /// name kept out of the namespace included.
    pub fn environment_bindings(&self) -> impl Iterator<Item = &PreparedBinding> {
        self.bindings(PreparedNamespace::Value)
            .filter(|binding| {
                crate::environment_binding_name(binding.visible_name.as_str()).is_some()
            })
            .chain(self.hidden_environment_bindings.iter())
    }

    /// Returns true when a visible binding already exists in the given namespace.
    pub fn has_binding(&self, namespace: PreparedNamespace, name: &Name) -> bool {
        self.bindings.map(namespace).contains_key(name)
    }

    /// Resolves a visible binding by namespace and name.
    pub fn resolve_binding(
        &self,
        namespace: PreparedNamespace,
        name: &Name,
    ) -> Option<&PreparedBinding> {
        self.bindings.map(namespace).get(name)
    }

    /// Returns every visible binding in one namespace.
    pub fn bindings(&self, namespace: PreparedNamespace) -> impl Iterator<Item = &PreparedBinding> {
        self.bindings.map(namespace).values()
    }

    /// Resolves the stable target reached by one prepared binding.
    pub fn resolve_prepared_item(&self, binding: &PreparedBinding) -> Option<ResolvedPreparedItem> {
        match &binding.target {
            PreparedBindingTarget::Local { definition_id } => self
                .raw_module
                .item_by_definition(*definition_id)
                .cloned()
                .map(|item| ResolvedPreparedItem::Raw {
                    module_identity: self.module_identity.clone(),
                    definition_id: *definition_id,
                    item,
                    origin: binding.origin.clone(),
                }),
            PreparedBindingTarget::Peer {
                module_identity,
                definition_id,
            } => self
                .peer_modules
                .get(module_identity)
                .and_then(|module| module.item_by_definition(*definition_id).cloned())
                .map(|item| ResolvedPreparedItem::Raw {
                    module_identity: module_identity.clone(),
                    definition_id: *definition_id,
                    item,
                    origin: binding.origin.clone(),
                }),
            PreparedBindingTarget::Imported { item, raw } => Some(ResolvedPreparedItem::Imported {
                item: item.as_ref().clone(),
                raw: raw.clone(),
                origin: binding.origin.clone(),
            }),
        }
    }

    /// Returns a peer module's lowered form by its stable module identity.
    ///
    /// A declaration's own module is the right context in which to resolve the type references it
    /// writes: `fit: Fit` in a library means *that library's* `Fit`, whatever the consumer can see.
    pub fn peer_module(&self, module_identity: &str) -> Option<&LoweredModule> {
        self.peer_modules
            .get(module_identity)
            .map(|module| module.as_ref())
    }

    /// Resolves an imported raw item reference back to a lowered item when available.
    pub fn resolve_imported_raw_item(&self, raw: &ImportedRawRef) -> Option<Item> {
        self.peer_modules
            .get(&raw.module_identity)
            .and_then(|module| module.item_by_definition(raw.definition_id).cloned())
    }

    fn add_local_bindings(&mut self) {
        let bindings = self
            .raw_module
            .items()
            .iter()
            .enumerate()
            .flat_map(|(index, item)| {
                let definition_id = LocalDefinitionId::new(index as u32);
                binding_specs_for_item(item)
                    .iter()
                    .copied()
                    .map(move |(namespace, kind)| PreparedBinding {
                        visible_name: item.name().clone(),
                        namespace,
                        kind,
                        origin: PreparedBindingOrigin::Local,
                        target: PreparedBindingTarget::Local { definition_id },
                    })
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();

        for binding in bindings {
            self.insert_binding(binding);
        }
    }
}

/// Returns the stable local definition identity for one raw top-level item index.
pub fn local_definition_id(index: usize) -> LocalDefinitionId {
    LocalDefinitionId::new(index as u32)
}

/// Returns the prepared item kind for one raw HIR item.
pub fn prepared_item_kind(item: &Item) -> PreparedItemKind {
    match item {
        Item::Function(_) => PreparedItemKind::Function,
        Item::Value(_) => PreparedItemKind::Value,
        Item::Component(_) => PreparedItemKind::Component,
        Item::TypeAlias(_) => PreparedItemKind::TypeAlias,
        Item::Union(_) => PreparedItemKind::Union,
        Item::Record(_) => PreparedItemKind::Record,
    }
}

/// Returns the visible namespaces contributed by one raw HIR item.
pub fn binding_specs_for_item(item: &Item) -> Vec<(PreparedNamespace, PreparedItemKind)> {
    let kind = prepared_item_kind(item);
    kind.namespaces()
        .iter()
        .copied()
        .map(|namespace| (namespace, kind))
        .collect()
}

/// Converts imported interface metadata into a type-alias-like view when possible.
pub fn interface_type_alias(item: &InterfaceItem) -> Option<TypeAlias> {
    match &item.item {
        InterfaceItemKind::TypeAlias { ty, units, span } => Some(TypeAlias {
            name: Name::new(item.item_name.as_str()),
            visibility: item.visibility,
            ty: ty.clone(),
            units: units.clone(),
            doc: item.doc.clone(),
            span: *span,
        }),
        _ => None,
    }
}

/// Converts imported interface metadata into record-like view when possible.
pub fn interface_record(item: &InterfaceItem) -> Option<crate::RecordDef> {
    match &item.item {
        InterfaceItemKind::Record {
            kind,
            is_abstract,
            base,
            type_params,
            properties,
            positional,
            key,
            span,
        } => Some(crate::RecordDef {
            name: Name::new(item.item_name.as_str()),
            doc: item.doc.clone(),
            visibility: item.visibility,
            kind: kind.clone(),
            is_abstract: *is_abstract,
            base: base.clone(),
            type_params: type_params.clone(),
            properties: properties
                .iter()
                .map(|field| RecordField {
                    name: field.name.clone(),
                    ty: field.ty.clone(),
                    is_content: field.is_content,
                    optional: field.optional,
                    default: None,
                    doc: field.doc.clone(),
                    span: field.span,
                })
                .collect(),
            positional: *positional,
            key: key.clone(),
            span: *span,
        }),
        _ => None,
    }
}

/// Converts imported interface metadata into component-like view when possible.
pub fn interface_component(item: &InterfaceItem) -> Option<Component> {
    match &item.item {
        InterfaceItemKind::Component {
            is_abstract,
            is_external,
            base,
            type_params,
            props,
            emits,
            state,
            span,
        } => Some(Component {
            name: Name::new(item.item_name.as_str()),
            doc: item.doc.clone(),
            visibility: item.visibility,
            is_abstract: *is_abstract,
            is_external: *is_external,
            base: base.clone(),
            base_span: None,
            type_params: type_params.clone(),
            props: props
                .iter()
                .map(|field| RecordField {
                    name: field.name.clone(),
                    ty: field.ty.clone(),
                    is_content: field.is_content,
                    optional: field.optional,
                    default: None,
                    doc: field.doc.clone(),
                    span: field.span,
                })
                .collect(),
            emits: emits.clone(),
            state: state
                .iter()
                .map(|field| RecordField {
                    name: field.name.clone(),
                    ty: field.ty.clone(),
                    is_content: field.is_content,
                    optional: field.optional,
                    default: None,
                    doc: field.doc.clone(),
                    span: field.span,
                })
                .collect(),
            body: None,
            span: *span,
        }),
        _ => None,
    }
}

/// Converts imported interface metadata into union-like view when possible.
pub fn interface_union(item: &InterfaceItem) -> Option<UnionDef> {
    match &item.item {
        InterfaceItemKind::Union {
            base,
            cases,
            property_target,
            span,
        } => Some(UnionDef {
            name: Name::new(item.item_name.as_str()),
            doc: item.doc.clone(),
            visibility: item.visibility,
            base: base.clone(),
            property_target: property_target.clone(),
            cases: cases
                .iter()
                .map(|case| UnionCaseDef {
                    name: case.name.clone(),
                    implicit: case.implicit,
                    fields: case
                        .fields
                        .iter()
                        .map(UnionCaseField::from_interface_field)
                        .collect(),
                    positional: case.positional,
                    units: case.units.clone(),
                    doc: case.doc.clone(),
                    span: case.span,
                })
                .collect(),
            span: *span,
        }),
        _ => None,
    }
}

/// The signature of an imported function.
#[derive(Debug, Clone, Copy)]
pub struct InterfaceFunction<'a> {
    pub form: FunctionForm,
    pub params: &'a [InterfaceParam],
    /// `None` when the function doesn't write one.
    pub return_type: Option<&'a ast::TypeRef>,
}

/// Views imported interface metadata as a function signature when it is one.
pub fn interface_function_signature(item: &InterfaceItem) -> Option<InterfaceFunction<'_>> {
    match &item.item {
        InterfaceItemKind::Function {
            form,
            params,
            return_type,
            ..
        } => Some(InterfaceFunction {
            form: *form,
            params,
            return_type: return_type.as_ref(),
        }),
        _ => None,
    }
}
