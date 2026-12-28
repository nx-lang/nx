//! NX HIR (High-level Intermediate Representation) - AST and semantic model.
//!
//! This crate provides the typed Abstract Syntax Tree (AST) layer for NX, built
//! by lowering the Concrete Syntax Tree (CST) from tree-sitter. The HIR is used
//! for semantic analysis, type checking, and code generation.
//!
//! # Architecture
//!
//! - **CST** (from nx-syntax): Full-fidelity parse tree with all tokens
//! - **HIR** (this crate): Simplified, typed AST for semantic analysis
//! - **Type System** (nx-types): Type checking and inference
//!
//! # Example
//!
//! ```ignore
//! use nx_syntax::parse_str;
//! use nx_hir::lower;
//!
//! let parse_result = parse_str("fn add(a: int, b: int) { a + b }", "example.nx");
//! let module = lower(parse_result.root().unwrap(), parse_result.source_id);
//! ```

pub mod ast;
pub mod components;
pub mod db;
pub mod declarations;
pub mod doc;
mod fnv;
pub mod lower;
pub mod prepared;
pub mod records;
pub mod scope;
pub mod unions;
mod units;
pub mod visualizers;

use la_arena::{Arena, Idx};
use nx_diagnostics::{Diagnostic, Label, Severity, TextSize, TextSpan};
use rustc_hash::{FxHashMap, FxHashSet};
use smol_str::SmolStr;

pub use doc::{Doc, DocData, DocLink};
pub use fnv::Fnv1a64;
// Re-export lowering function
pub use lower::{lower, lower_with_color_runtime, lower_with_runtime_functions};
pub use prepared::{
    binding_specs_for_item, interface_component, interface_function_signature, interface_record,
    interface_type_alias, interface_union, local_definition_id, module_namespace_from_bindings,
    prepared_item_kind, same_declaration, DeclarationKey, DeclaringOrigin, ImportedRawRef,
    InterfaceField, InterfaceFunction, InterfaceItem, InterfaceItemKind, InterfaceParam,
    InterfaceUnionCase, LocalDefinitionId, ModuleNamespace, PreparedBinding, PreparedBindingOrigin,
    PreparedBindingTarget, PreparedItemKind, PreparedModule, PreparedNamespace,
    ResolvedPreparedItem,
};

pub use components::{
    apply_constant_folds, apply_constraint_checks, apply_constructions,
    apply_contextual_name_resolutions, apply_environment_bindings, apply_implicit_cases,
    apply_join_lifts, apply_join_widenings, apply_literal_conversions, apply_range_constructions,
    apply_string_conversions, apply_unit_literals, component_declaration_origin,
    effective_component_contract, effective_component_contract_at,
    effective_component_contract_for_name, erase_type_parameters, is_component_subtype,
    promote_component_handler_bindings, remove_property_entries, resolve_component_definition,
    validate_component_definitions, ComponentAncestor, ComponentResolutionError,
    ConstraintCheckRewrite, ConstructionRewrite, ContextualRewrite, CreatedImplicitCase,
    CreatedImplicitLoop, EffectiveComponentContract, ImplicitCaseRewrite,
    InvalidComponentBaseReason, StringConversions, UnitRewrite,
};

// Re-export database types
pub use db::{DatabaseImpl, NxDatabase};
pub use declarations::{validate_declaration_names, DuplicateDeclarationError};

// Re-export scope and symbol types
pub use records::{
    effective_record_shape, effective_record_shape_at, effective_record_shape_for_name,
    effective_record_shape_for_name_in, is_record_subtype, record_declaration_origin,
    resolve_record_definition, resolve_record_definition_at, resolve_record_definition_with_module,
    validate_record_definitions, EffectiveKey, EffectiveRecordShape, InvalidBaseReason,
    RecordAncestor, RecordResolutionError,
};
pub use scope::{
    build_scopes, check_names, local_references, locals_visible_at, make_value_tags, NameCheck,
    Scope, ScopeId, ScopeManager, Symbol, SymbolKind, TopLevelUse, ValuelessName,
    ValuelessNameKind,
};
pub use unions::{
    complete_property_unions, resolve_union_definition, validate_union_definitions,
    InvalidUnionBaseReason, UnionValidationError,
};
pub use units::{UnitDef, UnitsClause};
pub use visualizers::{
    resolve_visualizer_target, VisualizerRecord, VisualizerTarget, VisualizerTargetError,
    VISUALIZER_LIBRARY_MODULE, VISUALIZER_LIBRARY_ROOT, VISUALIZER_TARGET_PARAMETER,
};

/// The reserved module identity of the NX prelude.
///
/// <para>The prelude is a module the compiler carries and every other module sees without an
/// import. Its identity is reserved: a workspace may not supply a module under it, and the checker
/// names it to tell the prelude's `Range` from a module's own declaration of that name.</para>
///
/// <para>It has to be a legal file name on every platform, because the prelude's image is written
/// like any module's, with `/` replaced by `__`.</para>
pub const PRELUDE_MODULE_IDENTITY: &str = "@nx/prelude.nx";

/// The version of the prelude's contract, recorded in every image that links against it.
///
/// <para>The prelude is the one module a host never supplies, so a runtime carries its own copy and
/// linking has to decide whether that copy is the one the image was compiled against. The module
/// fingerprint cannot answer that: it hashes the source text, so a reworded comment would reject
/// every image already in the wild. This is the semantic answer instead — bump it when a prelude
/// declaration's shape changes, and leave it alone for an edit that changes none, a new declaration
/// included. Linking then reports a mismatch as `nx-ir-link-version`, the same way it does for any
/// other library.</para>
///
/// <para>`prelude_declaration_shape_is_pinned_to_the_prelude_version` fails when the shape changes
/// without a bump, so this cannot silently fall behind.</para>
pub const PRELUDE_VERSION: &str = "1";

/// The reserved root that every module the compiler carries lives under.
///
/// <para>The prelude and the standard libraries live here. No workspace module and no host library
/// may be named under it, so a check that means "this module is the compiler's own, not the
/// author's" is a prefix test rather than a list of identities.</para>
pub const NX_RESERVED_ROOT_PREFIX: &str = "@nx/";

/// The name of the prelude's range record, which the two range operators construct.
pub const PRELUDE_RANGE_NAME: &str = "Range";

/// The field of the prelude's `Range` that says where the range starts.
pub const PRELUDE_RANGE_START: &str = "start";

/// The field of the prelude's `Range` that says where the range stops.
pub const PRELUDE_RANGE_END: &str = "end";

/// The field of the prelude's `Range` that says whether `end` is part of the range.
pub const PRELUDE_RANGE_END_INCLUSIVE: &str = "endInclusive";

/// The name of the prelude's percentage type, whose numbers are to be written with `%`.
pub const PRELUDE_PERCENTAGE_NAME: &str = "Percentage";

/// Parses, lowers, and validates a module from source text.
///
/// `file_name` is used for diagnostic labels. Import resolution is intentionally out of scope for
/// this helper; callers that need library-aware analysis should do that in a higher-level layer.
pub fn lower_source_module(
    source: &str,
    file_name: &str,
) -> Result<LoweredModule, Vec<Diagnostic>> {
    let parse_result = nx_syntax::parse_str(source, file_name);

    if parse_result
        .errors
        .iter()
        .any(|diagnostic| diagnostic.severity() == Severity::Error)
    {
        return Err(parse_result.errors);
    }

    let tree = match parse_result.tree {
        Some(tree) => tree,
        None => {
            let diagnostic = Diagnostic::error("parse-failed")
                .with_message("Failed to parse source")
                .build();
            return Err(vec![diagnostic]);
        }
    };

    let source_id = SourceId::new(parse_result.source_id.as_u32());
    let module = lower(tree.root(), source_id);

    if !module.diagnostics().is_empty() {
        let diagnostics = module
            .diagnostics()
            .iter()
            .map(|diagnostic| {
                Diagnostic::error(diagnostic.code())
                    .with_message(diagnostic.message.clone())
                    .with_label(Label::primary(file_name, diagnostic.span))
                    .build()
            })
            .collect();
        return Err(diagnostics);
    }

    Ok(module)
}

/// Interned string identifier for names.
///
/// Uses `SmolStr` for efficient storage and cloning of small strings.
/// Most identifiers in code are short, so this optimizes for the common case.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Name(SmolStr);

impl Name {
    /// Create a new name from a string slice.
    pub fn new(s: &str) -> Self {
        Self(SmolStr::new(s))
    }

    /// Get the name as a string slice.
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl From<&str> for Name {
    fn from(s: &str) -> Self {
        Self::new(s)
    }
}

impl From<String> for Name {
    fn from(s: String) -> Self {
        Self(SmolStr::new(s))
    }
}

impl std::fmt::Display for Name {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Visibility for top-level declarations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Visibility {
    /// Visible to the declaring file, peer library files, and consumers.
    Export,
    /// Visible only within the declaring library.
    #[default]
    Internal,
    /// Visible only within the declaring source file.
    Private,
}

/// Unique identifier for a source file.
///
/// This is used to track which source file AST nodes came from, enabling
/// proper error reporting and cross-file analysis.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub struct SourceId(u32);

impl SourceId {
    /// Create a new source ID.
    pub fn new(id: u32) -> Self {
        Self(id)
    }

    /// Get the numeric ID.
    pub fn as_u32(self) -> u32 {
        self.0
    }
}

/// Function parameter with name and type annotation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Param {
    /// Parameter name
    pub name: Name,
    /// Parameter type (must be explicit per spec)
    pub ty: ast::TypeRef,
    /// Whether this parameter receives markup body content for element-style invocation.
    pub is_content: bool,
    /// Whether the parameter carries the `?` mark: it may be omitted, and reads inside the body
    /// as a type that admits zero.
    pub optional: bool,
    /// The value an omitted parameter takes. The function evaluates it, not the caller, so a
    /// library can change a default without its callers being rebuilt; it may read the
    /// parameters declared before it.
    pub default: Option<ExprId>,
    /// Documentation from `///` doc comments, if any.
    pub doc: Option<Doc>,
    /// Source location
    pub span: TextSpan,
}

impl Param {
    /// Create a new parameter.
    pub fn new(name: Name, ty: ast::TypeRef, span: TextSpan) -> Self {
        Self::with_content(name, ty, false, span)
    }

    /// Create a new parameter with explicit content metadata.
    pub fn with_content(name: Name, ty: ast::TypeRef, is_content: bool, span: TextSpan) -> Self {
        Self {
            name,
            ty,
            is_content,
            optional: false,
            default: None,
            doc: None,
            span,
        }
    }

    /// Marks the parameter optional.
    pub fn optional(mut self) -> Self {
        self.optional = true;
        self
    }

    /// Whether a caller may leave the parameter out: it is optional or has a default.
    pub fn is_omissible(&self) -> bool {
        self.optional || self.default.is_some()
    }
}

/// How a function declares its parameters, which decides how it may be called.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FunctionForm {
    /// `let <Name a:T />`: called only as an element, binding arguments by name.
    #[default]
    Element,
    /// `let name(a:T)`: called by position, `name(x)`, or as an element.
    Paren,
}

/// Function declaration with parameters, return type, and body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    /// Function name
    pub name: Name,
    /// Declaration visibility
    pub visibility: Visibility,
    /// How the parameters were declared
    pub form: FunctionForm,
    /// Whether the source declares a runtime-provided function with `external`.
    pub is_external: bool,
    /// Parameter list
    pub params: Vec<Param>,
    /// Return type annotation (None means inferred)
    pub return_type: Option<ast::TypeRef>,
    /// Function body expression
    pub body: ExprId,
    /// Documentation from `///` doc comments, if any.
    pub doc: Option<Doc>,
    /// Source location
    pub span: TextSpan,
}

impl Function {
    /// Returns the declared content parameter, if any.
    pub fn content_param(&self) -> Option<&Param> {
        self.params.iter().find(|param| param.is_content)
    }
}

/// Top-level value declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValueDef {
    /// Bound name
    pub name: Name,
    /// Declaration visibility
    pub visibility: Visibility,
    /// Optional type annotation
    pub ty: Option<ast::TypeRef>,
    /// Initializer expression
    pub value: ExprId,
    /// Documentation from `///` doc comments, if any.
    pub doc: Option<Doc>,
    /// Source location
    pub span: TextSpan,
}

/// Type alias definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeAlias {
    /// Alias name
    pub name: Name,
    /// Declaration visibility
    pub visibility: Visibility,
    /// Target type reference
    pub ty: ast::TypeRef,
    /// The suffixes a number of this type may be written with. `None` without a `units` clause.
    pub units: Option<UnitsClause>,
    /// Documentation from `///` doc comments, if any.
    pub doc: Option<Doc>,
    /// Source span
    pub span: TextSpan,
}

/// Field declared on one discriminated union case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnionCaseField {
    /// Field name
    pub name: Name,
    /// Field type
    pub ty: ast::TypeRef,
    /// Whether this field receives markup body content for element-style construction.
    pub is_content: bool,
    /// Whether the field carries the `?` mark: omitted at construction it is the empty value.
    pub optional: bool,
    /// Default value expression, if present in this module.
    pub default: Option<ExprId>,
    /// Whether the field declares a default. True wherever `default` is, and also for a field
    /// imported from another module's interface, which publishes that a default exists but not
    /// its expression. The parser rejects `?` together with a default
    /// (`optional-property-with-default`), so `has_default` and `optional` are never both true.
    pub has_default: bool,
    /// Documentation from `///` doc comments, if any.
    pub doc: Option<Doc>,
    /// Source span
    pub span: TextSpan,
}

impl UnionCaseField {
    /// Creates a union case field with explicit content metadata.
    pub fn with_content(
        name: Name,
        ty: ast::TypeRef,
        is_content: bool,
        default: Option<ExprId>,
        span: TextSpan,
    ) -> Self {
        Self {
            name,
            ty,
            is_content,
            optional: false,
            has_default: default.is_some(),
            default,
            doc: None,
            span,
        }
    }

    /// Converts a record-style field parsed from a case payload into union case metadata.
    pub fn from_record_field(field: RecordField) -> Self {
        Self {
            name: field.name,
            ty: field.ty,
            is_content: field.is_content,
            optional: field.optional,
            has_default: field.default.is_some(),
            default: field.default,
            doc: field.doc,
            span: field.span,
        }
    }

    /// Converts imported interface metadata into union case metadata without a raw default body.
    ///
    /// The interface publishes whether a field is required, not its default expression. Since `?`
    /// and a default are mutually exclusive, a field that is neither required nor optional is
    /// exactly one with a default; this is the inverse of [`UnionCaseField::is_required`].
    pub fn from_interface_field(field: &crate::prepared::InterfaceField) -> Self {
        Self {
            name: field.name.clone(),
            ty: field.ty.clone(),
            is_content: field.is_content,
            optional: field.optional,
            default: None,
            has_default: !field.is_required && !field.optional,
            doc: field.doc.clone(),
            span: field.span,
        }
    }

    /// Whether a construction must supply the field: it has neither a default nor the `?` mark.
    pub fn is_required(&self) -> bool {
        !self.has_default && !self.optional
    }
}

/// One case in a discriminated union declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnionCaseDef {
    /// Case name scoped to the owning union.
    pub name: Name,
    /// The `implicit` modifier, when a plain value at the union becomes this case.
    pub implicit: Option<TextSpan>,
    /// Case-specific payload fields.
    pub fields: Vec<UnionCaseField>,
    /// Whether the fields are declared in parentheses, so that `rotate(45)` constructs the case.
    pub positional: bool,
    /// The suffixes that write this case as a number. `None` without a `units` clause.
    pub units: Option<UnitsClause>,
    /// Documentation from `///` doc comments, if any.
    pub doc: Option<Doc>,
    /// Source span
    pub span: TextSpan,
}

impl UnionCaseDef {
    /// Returns true when this case has no payload fields.
    pub fn is_fieldless(&self) -> bool {
        self.fields.is_empty()
    }

    /// Whether a number with the suffix `unit` is written as this case.
    pub fn lists_unit(&self, unit: &str) -> bool {
        self.units.iter().any(|clause| {
            clause
                .units
                .iter()
                .any(|listed| listed.name.as_str() == unit)
        })
    }
}

impl UnionDef {
    /// Returns true when `case` is a constant case: it declares no fields and this union declares
    /// no base, so the case carries nothing beyond its own name.
    ///
    /// <para>A fieldless case of a union that extends an abstract base is not constant. It inherits
    /// the base's fields, so it still needs the record representation.</para>
    pub fn is_constant_case(&self, case: &UnionCaseDef) -> bool {
        self.base.is_none() && case.is_fieldless()
    }

    /// Returns true when every case is constant. This is what an `enum` declared.
    pub fn is_constant_union(&self) -> bool {
        self.base.is_none() && self.cases.iter().all(UnionCaseDef::is_fieldless)
    }

    /// Returns the name of the record, action, or component state record whose fields this union
    /// names, when this is a derived `<Target>.Property` union.
    pub fn property_target(&self) -> Option<&Name> {
        self.property_target.as_ref()
    }
}

/// Discriminated union definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnionDef {
    /// Union name
    pub name: Name,
    /// Declaration visibility
    pub visibility: Visibility,
    /// Optional abstract record base inherited by every case.
    pub base: Option<Name>,
    /// Cases in source order.
    pub cases: Vec<UnionCaseDef>,
    /// The record, action, or component state record this union is the derived
    /// `<Target>.Property` of.
    ///
    /// <para>A property union has one constant case per effective field of its target, in
    /// declaration order with inherited fields first. It has no
    /// base, cannot be extended, and has no derived declarations of its own.</para>
    pub property_target: Option<Name>,
    /// Documentation from `///` doc comments, if any.
    pub doc: Option<Doc>,
    /// Source span
    pub span: TextSpan,
}

/// Suffix of the derived property union name: `<Target>.Property`.
pub const PROPERTY_UNION_SUFFIX: &str = "Property";

/// Returns the name of the derived property union for `target`.
pub fn property_union_name(target: &str) -> Name {
    Name::new(&format!("{}.{}", target, PROPERTY_UNION_SUFFIX))
}

/// Returns true when `name` is spelled like a derived property union, `<Target>.Property`.
pub fn is_property_union_name(name: &str) -> bool {
    name.strip_suffix(PROPERTY_UNION_SUFFIX)
        .is_some_and(|prefix| prefix.ends_with('.'))
}

/// The intrinsic functions over update records.
///
/// <para>An intrinsic is typed by rule from its arguments rather than by a declared signature, and
/// its name resolves before any lexical binding: a parameter, `let`, loop variable, or import
/// cannot shadow one, and a top-level declaration cannot take one of the names.</para>
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UpdateIntrinsic {
    /// `apply(record, update): T` — the record with each present field of the update replaced.
    Apply,
    /// `merge(first, second): T.Update` — every present field of either, the second winning.
    Merge,
    /// `diff(before, after): T.Update` — the fields whose values differ, taken from `after`.
    Diff,
    /// `changed(update): T.Property*` — the present fields, in declaration order.
    Changed,
}

impl UpdateIntrinsic {
    /// Every intrinsic, in the order the language reference lists them.
    pub const ALL: [UpdateIntrinsic; 4] = [
        UpdateIntrinsic::Apply,
        UpdateIntrinsic::Merge,
        UpdateIntrinsic::Diff,
        UpdateIntrinsic::Changed,
    ];

    /// Returns the intrinsic `name` denotes, if it is one of the reserved names.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|intrinsic| intrinsic.name() == name)
    }

    /// The reserved name this intrinsic is called by.
    pub fn name(self) -> &'static str {
        match self {
            UpdateIntrinsic::Apply => "apply",
            UpdateIntrinsic::Merge => "merge",
            UpdateIntrinsic::Diff => "diff",
            UpdateIntrinsic::Changed => "changed",
        }
    }

    /// The number of arguments this intrinsic takes.
    pub fn arity(self) -> usize {
        match self {
            UpdateIntrinsic::Apply | UpdateIntrinsic::Merge | UpdateIntrinsic::Diff => 2,
            UpdateIntrinsic::Changed => 1,
        }
    }
}

/// Returns true when `name` is one of the reserved intrinsic function names.
pub fn is_update_intrinsic(name: &str) -> bool {
    UpdateIntrinsic::from_name(name).is_some()
}

/// Every type annotation one declaration writes.
///
/// This is the definition of which annotations count as a reference to a declaration — the one
/// IR emission and typegen both use to find the derived declarations a program names.
pub fn item_type_refs(item: &Item) -> Vec<&ast::TypeRef> {
    match item {
        Item::Function(function) => function
            .params
            .iter()
            .map(|param| &param.ty)
            .chain(function.return_type.as_ref())
            .collect(),
        Item::Value(value) => value.ty.iter().collect(),
        Item::Component(component) => component
            .props
            .iter()
            .chain(component.state.iter())
            .map(|field| &field.ty)
            .collect(),
        Item::TypeAlias(alias) => vec![&alias.ty],
        Item::Union(union_def) => union_def
            .cases
            .iter()
            .flat_map(|case| case.fields.iter().map(|field| &field.ty))
            .collect(),
        Item::Record(record) => record.properties.iter().map(|field| &field.ty).collect(),
    }
}

/// Every type name `ty` mentions, in the order written.
pub fn type_ref_names(ty: &ast::TypeRef) -> Vec<&Name> {
    fn collect<'a>(ty: &'a ast::TypeRef, names: &mut Vec<&'a Name>) {
        match ty {
            ast::TypeRef::Name(name) => names.push(name),
            ast::TypeRef::Applied { name, args } => {
                names.push(name);
                for (_, arg) in args {
                    collect(arg, names);
                }
            }
            ast::TypeRef::Seq { inner, .. } => collect(inner, names),
            ast::TypeRef::Function {
                params,
                return_type,
            } => {
                for param in params {
                    collect(&param.ty, names);
                }
                collect(return_type, names);
            }
            ast::TypeRef::AnyFunction { return_type } => collect(return_type, names),
            ast::TypeRef::Constrained { base, .. } => collect(base, names),
        }
    }
    let mut names = Vec::new();
    collect(ty, &mut names);
    names
}

/// Record field definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordField {
    /// Field name
    pub name: Name,
    /// Field type
    pub ty: ast::TypeRef,
    /// Whether this field receives markup body content for element-style construction.
    pub is_content: bool,
    /// Whether the field carries the `?` mark (`subtitle?:string`): it may be omitted at
    /// construction, in which case it is the empty value, and it reads as a type that admits
    /// zero. The mark lives here rather than on `ty`, so an update record's clearable rule and
    /// the read type can each see the mark and the declared type separately.
    pub optional: bool,
    /// Default value expression (if present)
    pub default: Option<ExprId>,
    /// Documentation from `///` doc comments, if any.
    pub doc: Option<Doc>,
    /// Source span
    pub span: TextSpan,
}

impl RecordField {
    /// Create a new record field with explicit content metadata.
    pub fn with_content(
        name: Name,
        ty: ast::TypeRef,
        is_content: bool,
        default: Option<ExprId>,
        span: TextSpan,
    ) -> Self {
        Self {
            name,
            ty,
            is_content,
            optional: false,
            default,
            doc: None,
            span,
        }
    }

    /// Marks the field optional.
    pub fn optional(mut self) -> Self {
        self.optional = true;
        self
    }
}

/// Reference to an expression together with the lowered module that owns it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QualifiedExprRef {
    /// Stable prepared-module identity of the expression owner.
    pub module_identity: String,
    /// Arena-local expression id within the owning module.
    pub expr_id: ExprId,
}

impl QualifiedExprRef {
    /// Creates one module-qualified expression reference.
    pub fn new(module_identity: impl Into<String>, expr_id: ExprId) -> Self {
        Self {
            module_identity: module_identity.into(),
            expr_id,
        }
    }
}

/// One type parameter declared on a component signature (`TItem:type`).
///
/// <para>A type parameter is not a prop: it carries no value, no default, and no modifier, and it
/// is kept apart from [`Component::props`] so that every consumer of props — binding checks, the
/// runtime record, generated contracts — excludes it by construction.</para>
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeParameter {
    /// Parameter name
    pub name: Name,
    /// Source span of the declaration
    pub span: TextSpan,
}

/// One type parameter on a resolved component contract, with the module that declared it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectiveTypeParameter {
    /// Parameter name
    pub name: Name,
    /// Stable identity of the module that declared the parameter.
    pub module_identity: String,
    /// Source span of the declaration
    pub span: TextSpan,
}

impl EffectiveTypeParameter {
    /// Converts one declared type parameter into its effective inherited form.
    pub fn from_type_parameter(param: TypeParameter, module_identity: impl Into<String>) -> Self {
        Self {
            name: param.name,
            module_identity: module_identity.into(),
            span: param.span,
        }
    }
}

/// Effective inherited field metadata used after prepared-module resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectiveField {
    /// Field name
    pub name: Name,
    /// Field type
    pub ty: ast::TypeRef,
    /// Whether this field receives markup body content for element-style construction.
    pub is_content: bool,
    /// Whether the field carries the `?` mark; see [`RecordField::optional`].
    pub optional: bool,
    /// Stable identity of the module that declared the field.
    pub module_identity: String,
    /// Default expression together with the module that owns it.
    pub default: Option<QualifiedExprRef>,
    /// Whether callers must provide this field explicitly.
    pub is_required: bool,
    /// Documentation from `///` doc comments, if any.
    pub doc: Option<Doc>,
    /// Source span
    pub span: TextSpan,
}

impl EffectiveField {
    /// Converts one raw declared field into its effective inherited form.
    pub fn from_record_field(field: RecordField, module_identity: impl Into<String>) -> Self {
        let module_identity = module_identity.into();
        let default = field
            .default
            .map(|expr_id| QualifiedExprRef::new(module_identity.clone(), expr_id));
        let is_required = field.default.is_none() && !field.optional;
        Self {
            name: field.name,
            ty: field.ty,
            is_content: field.is_content,
            optional: field.optional,
            module_identity,
            default,
            is_required,
            doc: field.doc,
            span: field.span,
        }
    }

    /// Converts imported interface metadata into an effective field without a raw default body.
    pub fn from_interface_field(
        field: &crate::prepared::InterfaceField,
        module_identity: impl Into<String>,
    ) -> Self {
        Self {
            name: field.name.clone(),
            ty: field.ty.clone(),
            is_content: field.is_content,
            optional: field.optional,
            module_identity: module_identity.into(),
            default: None,
            is_required: field.is_required,
            doc: field.doc.clone(),
            span: field.span,
        }
    }
}

/// One emitted action on a resolved component contract, with the module that declared the emit.
///
/// <para>An emit's action record is named in the module that wrote the `emits` clause, which need
/// not be the module binding a handler to it. Carrying the declaring identity here is what lets a
/// handler binding resolve the action where it was written — the same rule
/// [`EffectiveField::module_identity`] applies to a field's declared type.</para>
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectiveEmit {
    /// The emit as it was declared.
    pub emit: ComponentEmit,
    /// Stable identity of the module that declared the emit.
    pub module_identity: String,
}

/// Distinguishes ordinary records from action records and derived update records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordKind {
    /// Standard `type Name = { ... }` record declaration.
    Plain,
    /// `action Name = { ... }` declaration.
    Action,
    /// Derived `<Target>.Update` patch record, synthesized for every record, action, inline
    /// emitted action, and component state record.
    ///
    /// <para>An update record has the target's effective fields, every one optional and none
    /// carrying a default. An absent field means "unchanged"; a present empty value clears the
    /// field, which only a field the target declares optional admits.</para>
    Update {
        /// Name of the record, action, or component state record this update record patches.
        target: Name,
    },
    /// Derived `<Component>.State` record, synthesized for every component that declares state.
    ///
    /// <para>A state record has the component's state fields in declaration order, with their
    /// types and optional marks and without defaults. In every other respect it is a plain record:
    /// it has its own update record and property union, and it cannot be extended.</para>
    State {
        /// Name of the component whose state this record describes.
        component: Name,
    },
    /// Derived `<Component>.Props` record, synthesized for every component.
    ///
    /// <para>A props record has the component's props, inherited props first, with their types,
    /// optional marks and content modifiers and without defaults. A component with a base gets
    /// the inherited props through the record's base, the base component's props record; that
    /// link is internal, and a props record cannot be named in an `extends` clause. In every other
    /// respect it is a plain record: it has its own update record and property union.</para>
    Props {
        /// Name of the component whose props this record describes.
        component: Name,
    },
}

impl RecordKind {
    /// Returns the `(Label, singular, plural)` wording diagnostics use for this kind.
    pub fn labels(&self) -> (&'static str, &'static str, &'static str) {
        match self {
            RecordKind::Plain | RecordKind::State { .. } | RecordKind::Props { .. } => {
                ("Record", "record", "records")
            }
            RecordKind::Action => ("Action", "action", "actions"),
            RecordKind::Update { .. } => ("Update record", "update record", "update records"),
        }
    }
}

/// Suffix of the derived update record name: `<Target>.Update`.
pub const UPDATE_RECORD_SUFFIX: &str = "Update";

/// Returns the name of the derived update record for `target`.
pub fn update_record_name(target: &str) -> Name {
    Name::new(&format!("{}.{}", target, UPDATE_RECORD_SUFFIX))
}

/// Returns true when `name` is spelled like a derived update record, `<Target>.Update`.
pub fn is_update_record_name(name: &str) -> bool {
    name.strip_suffix(UPDATE_RECORD_SUFFIX)
        .is_some_and(|prefix| prefix.ends_with('.'))
}

/// Suffix of the derived state record name: `<Component>.State`.
pub const STATE_RECORD_SUFFIX: &str = "State";

/// Returns the name of the derived state record for `component`.
pub fn state_record_name(component: &str) -> Name {
    Name::new(&format!("{}.{}", component, STATE_RECORD_SUFFIX))
}

/// Returns true when `name` is spelled like a derived state record, `<Component>.State`.
pub fn is_state_record_name(name: &str) -> bool {
    name.strip_suffix(STATE_RECORD_SUFFIX)
        .is_some_and(|prefix| prefix.ends_with('.'))
}

/// Suffix of the derived props record name: `<Component>.Props`.
pub const PROPS_RECORD_SUFFIX: &str = "Props";

/// Returns the name of the derived props record for `component`.
pub fn props_record_name(component: &str) -> Name {
    Name::new(&format!("{}.{}", component, PROPS_RECORD_SUFFIX))
}

/// The name of the value that holds a declaration's props, inside a component with a body or an
/// element function.
pub const PROPS_VALUE_NAME: &str = "props";

/// What starts the name of a read of a prop that no loop variable or state field can hide.
///
/// <para>No source can spell it. The rewrite after checking writes `props.opacity` as the name
/// `$props.opacity`, and code generation finds the prop itself by it.</para>
pub const PROP_READ_PREFIX: &str = "$props.";

/// The name that reads the prop `name` whatever else has that name.
pub fn prop_read_name(name: &str) -> Name {
    Name::new(&format!("{PROP_READ_PREFIX}{name}"))
}

/// Returns true when `name` is spelled like a derived props record, `<Component>.Props`.
pub fn is_props_record_name(name: &str) -> bool {
    name.strip_suffix(PROPS_RECORD_SUFFIX)
        .is_some_and(|prefix| prefix.ends_with('.'))
}

/// Record type definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordDef {
    /// Record name
    pub name: Name,
    /// Declaration visibility
    pub visibility: Visibility,
    /// Whether this record came from `type` or `action` syntax.
    pub kind: RecordKind,
    /// Whether the record was declared with the `abstract` modifier.
    pub is_abstract: bool,
    /// Optional abstract base record or alias name.
    pub base: Option<Name>,
    /// Type parameters, in declaration order.
    ///
    /// <para>A generic record is named in a type position only as an applied type,
    /// `<Range T=int/>`. Parameters are kept out of [`properties`](Self::properties) so that every
    /// value-level surface — fields, the derived property union, a construction's bindings — is
    /// free of them by construction.</para>
    pub type_params: Vec<TypeParameter>,
    /// Property definitions
    pub properties: Vec<RecordField>,
    /// Whether the fields are declared in parentheses, so that `Point(10, 20)` constructs the
    /// record. No derived companion is.
    pub positional: bool,
    /// The key clause the record declares, if any: `key email` or `key { workspace email }`.
    ///
    /// <para>The clause names the fields that form the type's default key, which a `for` over
    /// the record's items uses when it writes no key of its own. It declares no type. Whether the
    /// fields exist, and are of key types, is the checker's question, because they may be
    /// inherited from a base in another module.</para>
    pub key: Option<KeyClause>,
    /// Documentation from `///` doc comments, if any.
    pub doc: Option<Doc>,
    /// Source span
    pub span: TextSpan,
}

/// A record's key clause: the fields that form its default key, in written order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyClause {
    /// The named fields, in the order the clause writes them.
    pub fields: Vec<KeyField>,
    /// The span of the whole clause, from `key` to its last field or closing brace.
    pub span: TextSpan,
}

impl KeyClause {
    /// Returns the field names in clause order.
    pub fn field_names(&self) -> impl Iterator<Item = &Name> {
        self.fields.iter().map(|field| &field.name)
    }
}

/// One field a key clause names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyField {
    pub name: Name,
    pub span: TextSpan,
}

impl RecordDef {
    /// Returns true when this record was declared with the `action` keyword.
    pub fn is_action(&self) -> bool {
        self.kind == RecordKind::Action
    }

    /// Returns the patched target's name when this is a derived update record.
    pub fn update_target(&self) -> Option<&Name> {
        match &self.kind {
            RecordKind::Update { target } => Some(target),
            _ => None,
        }
    }

    /// Returns the component whose state this record describes, when it is a derived
    /// `<Component>.State` record.
    pub fn state_component(&self) -> Option<&Name> {
        match &self.kind {
            RecordKind::State { component } => Some(component),
            _ => None,
        }
    }

    /// Returns the component whose props this record describes, when it is a derived
    /// `<Component>.Props` record.
    pub fn props_component(&self) -> Option<&Name> {
        match &self.kind {
            RecordKind::Props { component } => Some(component),
            _ => None,
        }
    }

    /// Returns true when this record is derived rather than declared: an update record or a
    /// component's state or props record.
    pub fn is_derived(&self) -> bool {
        matches!(
            self.kind,
            RecordKind::Update { .. } | RecordKind::State { .. } | RecordKind::Props { .. }
        )
    }

    /// Returns true when this record is declared as abstract.
    pub fn is_abstract(&self) -> bool {
        self.is_abstract
    }

    /// Returns the declared content property, if any.
    pub fn content_property(&self) -> Option<&RecordField> {
        self.properties.iter().find(|field| field.is_content)
    }
}

/// Distinguishes inline emitted actions from shared emitted action references.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComponentEmitKind {
    /// `ActionName { ... }` declared inline inside `emits`.
    Inline,
    /// `ActionName` or `Namespace.ActionName` referenced from `emits`.
    Shared,
}

/// Metadata for a component-emitted action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentEmit {
    /// Local emitted action name used for `on<ActionName>` bindings.
    pub name: Name,
    /// Exported action type name. Inline emits use `<Component>.<Action>`.
    pub action_name: Name,
    /// Whether this emit was defined inline or referenced.
    pub kind: ComponentEmitKind,
    /// Documentation from `///` doc comments, if any.
    pub doc: Option<Doc>,
    /// Source span
    pub span: TextSpan,
}

/// Executable component declaration preserved in HIR.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Component {
    /// Component name
    pub name: Name,
    /// Declaration visibility
    pub visibility: Visibility,
    /// Whether this component is contract-only and cannot be instantiated.
    pub is_abstract: bool,
    /// Whether this component is implemented outside NX and intentionally bodyless.
    pub is_external: bool,
    /// Optional base component name.
    pub base: Option<Name>,
    /// Where this module wrote the base's name.
    pub base_span: Option<TextSpan>,
    /// Declared type parameters, in declaration order. Never part of `props`.
    pub type_params: Vec<TypeParameter>,
    /// Declared props, including optional default expressions
    pub props: Vec<RecordField>,
    /// Declared emitted actions
    pub emits: Vec<ComponentEmit>,
    /// Declared state fields, including optional default expressions
    pub state: Vec<RecordField>,
    /// Lowered component body expression when this is a concrete NX-bodied component.
    pub body: Option<ExprId>,
    /// Documentation from `///` doc comments, if any.
    pub doc: Option<Doc>,
    /// Source span
    pub span: TextSpan,
}

impl Component {
    /// Returns the declared content prop, if any.
    pub fn content_prop(&self) -> Option<&RecordField> {
        self.props.iter().find(|field| field.is_content)
    }
}

/// Element property (key-value pair).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Property {
    /// Property key
    pub key: Name,
    /// Property value expression
    pub value: ExprId,
    /// Source location
    pub span: TextSpan,
}

/// One arm in a condition-list property fragment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyConditionArm {
    /// Boolean condition that activates this arm.
    pub condition: ExprId,
    /// Property entries produced by this arm.
    pub entries: Vec<PropertyEntry>,
    /// Source location.
    pub span: TextSpan,
}

/// One arm in a match-style property fragment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyMatchArm {
    /// Patterns accepted by this arm.
    pub patterns: Vec<ExprId>,
    /// Property entries produced by this arm.
    pub entries: Vec<PropertyEntry>,
    /// Source location.
    pub span: TextSpan,
}

/// Ordered entry in an element property list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PropertyEntry {
    /// Direct key/value property.
    Value(Property),
    /// Simple conditional property fragment.
    If {
        /// Boolean condition that selects the then branch.
        condition: ExprId,
        /// Entries active when the condition is true.
        then_entries: Vec<PropertyEntry>,
        /// Entries active when the condition is false.
        else_entries: Vec<PropertyEntry>,
        /// Source location.
        span: TextSpan,
    },
    /// Condition-list property fragment.
    ConditionList {
        /// Ordered condition arms.
        arms: Vec<PropertyConditionArm>,
        /// Entries active when no condition arm matches.
        else_entries: Vec<PropertyEntry>,
        /// Source location.
        span: TextSpan,
    },
    /// Match-style property fragment.
    Match {
        /// Scrutinee matched against each arm.
        scrutinee: ExprId,
        /// Ordered match arms.
        arms: Vec<PropertyMatchArm>,
        /// Entries active when no match arm matches.
        else_entries: Vec<PropertyEntry>,
        /// Source location.
        span: TextSpan,
    },
    /// `...operand`: the properties the operand holds.
    ///
    /// <para>Only the checker sees one. It is replaced after checking by the entries above that it
    /// means, since which properties those are takes the operand's type.</para>
    Spread {
        /// The value whose fields set properties.
        operand: ExprId,
        /// Whether the operand was written in braces.
        braced: bool,
        /// Source location.
        span: TextSpan,
    },
}

impl PropertyEntry {
    /// Returns the source span for this entry.
    pub fn span(&self) -> TextSpan {
        match self {
            PropertyEntry::Value(property) => property.span,
            PropertyEntry::If { span, .. }
            | PropertyEntry::ConditionList { span, .. }
            | PropertyEntry::Match { span, .. }
            | PropertyEntry::Spread { span, .. } => *span,
        }
    }
}

/// The whitespace written between two pieces of an element body, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WhitespaceRun {
    /// The index of the content piece the run precedes, which is never the first.
    pub before: usize,
    /// The run as written.
    pub text: SmolStr,
}

/// NX element (XML-like syntax).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    /// Element tag name
    pub tag: Name,
    /// Where the tag is written, after the `<`.
    pub tag_span: TextSpan,
    /// The tag as an expression, when it is dotted and starts with a value: `theme.button`,
    /// `env.template`.
    ///
    /// <para>Which names are values is known once the module's names are, so
    /// [`make_value_tags`] sets it before types are checked. Those decide whether the tag calls
    /// the value.</para>
    pub tag_value: Option<ExprId>,
    /// Direct top-level element properties.
    ///
    /// This preserves the historical flat property API for direct-property consumers. Use
    /// `property_entries` when conditional or match-style property fragments must be observed.
    pub properties: Vec<Property>,
    /// Ordered property-list entries, including conditional and match fragments.
    pub property_entries: Vec<PropertyEntry>,
    /// Nested body-content expressions in source order
    pub content: Vec<ExprId>,
    /// The whitespace written between two pieces of content, which is not itself content.
    ///
    /// <para>Whitespace in a body is layout, so it is in no piece of `content` and a body of
    /// elements never sees it. It is kept here because a body that binds to a `string` content
    /// property is joined as written, and there the space between `{first}` and `{last}` is part
    /// of the text.</para>
    pub whitespace_runs: Vec<WhitespaceRun>,
    /// The indices of the pieces of `content` written as plain text rather than in braces.
    ///
    /// <para>A text run and a braced string literal lower to the same expression, but only the
    /// text carries layout: a joined `string` body turns each line break in a run into a space and
    /// trims a run at its edges, and keeps a braced value, or raw text, as written.</para>
    pub text_runs: Vec<usize>,
    /// The text type a typed body names, as in `<Note:markdown>`.
    ///
    /// <para>A typed body is text for a processor the host supplies, so its line breaks are its
    /// own: it keeps its text as written, minus the indentation the source is written at, rather
    /// than reading line breaks as layout the way a plain body does.</para>
    pub text_type: Option<Name>,
    /// Closing tag name (must match opening tag)
    pub close_name: Option<Name>,
    /// Source location
    pub span: TextSpan,
}

impl Element {
    /// Returns the ordered property entries that should be used for analysis and runtime binding.
    pub fn property_entries(&self) -> &[PropertyEntry] {
        &self.property_entries
    }
}

/// Top-level item in a module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    /// Function declaration
    Function(Function),
    /// Top-level value declaration
    Value(ValueDef),
    /// Component declaration
    Component(Component),
    /// Type alias declaration
    TypeAlias(TypeAlias),
    /// Discriminated union declaration
    Union(UnionDef),
    /// Record declaration
    Record(RecordDef),
}

impl Item {
    /// Returns the declared item name.
    pub fn name(&self) -> &Name {
        match self {
            Item::Function(func) => &func.name,
            Item::Value(value) => &value.name,
            Item::Component(component) => &component.name,
            Item::TypeAlias(alias) => &alias.name,
            Item::Union(union_def) => &union_def.name,
            Item::Record(record_def) => &record_def.name,
        }
    }

    /// Returns the span of the declaration.
    pub fn span(&self) -> TextSpan {
        match self {
            Item::Function(func) => func.span,
            Item::Value(value) => value.span,
            Item::Component(component) => component.span,
            Item::TypeAlias(alias) => alias.span,
            Item::Union(union_def) => union_def.span,
            Item::Record(record_def) => record_def.span,
        }
    }

    /// Returns the declared item visibility.
    pub fn visibility(&self) -> Visibility {
        match self {
            Item::Function(func) => func.visibility,
            Item::Value(value) => value.visibility,
            Item::Component(component) => component.visibility,
            Item::TypeAlias(alias) => alias.visibility,
            Item::Union(union_def) => union_def.visibility,
            Item::Record(record_def) => record_def.visibility,
        }
    }

    /// Get the item's documentation, if it has any.
    pub fn doc(&self) -> Option<&Doc> {
        match self {
            Item::Function(func) => func.doc.as_ref(),
            Item::Value(value) => value.doc.as_ref(),
            Item::Component(component) => component.doc.as_ref(),
            Item::TypeAlias(alias) => alias.doc.as_ref(),
            Item::Union(union_def) => union_def.doc.as_ref(),
            Item::Record(record_def) => record_def.doc.as_ref(),
        }
    }
}

/// Import kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportKind {
    /// `import "<path>" [as Alias]`
    Wildcard {
        /// Optional wildcard namespace alias (`import "<path>" as Alias`)
        alias: Option<Name>,
    },
    /// `import { Name, Name as Alias } from "..."`
    Selective {
        /// Selective imports for `import { ... } ...`
        entries: Vec<SelectiveImport>,
    },
}

/// Individual selective import entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectiveImport {
    /// Imported symbol name
    pub name: Name,
    /// Optional qualifier prefix introduced by `as Prefix.Name`.
    pub qualifier: Option<Name>,
    /// Source span for this selective import entry.
    pub span: TextSpan,
}

/// Lowered import statement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Import {
    /// Library path from the import statement.
    pub library_path: String,
    /// Wildcard or selective import data
    pub kind: ImportKind,
    /// Source span for the full import statement.
    pub span: TextSpan,
}

/// Arena index for expressions.
pub type ExprId = Idx<ast::Expr>;

/// Arena index for elements.
pub type ElementId = Idx<Element>;

/// High-level intermediate representation of a module.
///
/// A module corresponds to a single .nx source file and contains all top-level
/// items (functions, type aliases, unions, records) along with the expression
/// and element arenas. Top-level elements are represented as implicit 'root'
/// functions rather than as separate items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoweredModule {
    /// Source file identifier
    pub source_id: SourceId,
    /// Import statements in source order.
    pub imports: Vec<Import>,
    /// Top-level items
    items: Vec<Item>,
    /// Lowering-time diagnostics
    diagnostics: Vec<LoweringDiagnostic>,
    /// Arena for all expressions
    exprs: Arena<ast::Expr>,
    /// Source spans for expressions that carry token-precise locations.
    expr_spans: FxHashMap<ExprId, TextSpan>,
    /// The expressions a rewrite put around a written one, whose span they share.
    implied_exprs: FxHashSet<ExprId>,
    /// Arena for all elements
    elements: Arena<Element>,
    /// Every type name written in a type position, as lowered, with where it was written.
    ///
    /// <para>A `TypeRef` carries no span, so a diagnostic about one is placed at the declaration
    /// or property that wrote it. This lets it narrow to the name itself.</para>
    type_name_spans: Vec<(Name, TextSpan)>,
    /// Where the annotation of a declaration that is not a property was written — a function's
    /// return type, a value's `: Type` — keyed by the declaration's span.
    annotation_spans: FxHashMap<TextSpan, TextSpan>,
    /// The module's `visualizer` declarations, in source order.
    ///
    /// <para>They are kept apart from [`items`](Self::items): a visualizer declaration has no name
    /// of its own, nothing refers to it, and it never reaches the module's exports, declaration
    /// schema or NX IR. The type checker checks each value, and tools gather them.</para>
    visualizers: Vec<VisualizerDecl>,
    /// The module's top-level `provide` declarations, in source order.
    ///
    /// <para>Only the main module of a program applies them, and a module another module imports
    /// may not have any. Like visualizers they are kept apart from [`items`](Self::items): they
    /// have no name and nothing refers to them.</para>
    provides: Vec<ProvideDecl>,
}

/// The prefix of the item name an `environment` declaration is lowered under.
///
/// <para>An environment value lives in its own namespace, reached only through `env.`, so
/// `environment space` and `let space` never collide. It is lowered to a value item named
/// `env.space`: `env` is reserved, so no other declaration can have that name, and the item takes
/// part in visibility, exports and imports as any value does. An aliased import binds it as
/// `alias.env.space`.</para>
pub const ENVIRONMENT_ITEM_PREFIX: &str = "env.";

/// The name of the bundle type, an update record over the environment values visible where it
/// is written.
pub const ENVIRONMENT_UPDATE_TYPE: &str = "env.Update";

/// The item name an environment value named `name` is lowered under.
pub fn environment_item_name(name: &str) -> Name {
    Name::new(&format!("{ENVIRONMENT_ITEM_PREFIX}{name}"))
}

/// The environment value's own name when `item_name` is the item name of an environment value.
pub fn environment_value_name(item_name: &str) -> Option<&str> {
    item_name.strip_prefix(ENVIRONMENT_ITEM_PREFIX)
}

/// The environment value's own name when `visible_name` binds one, directly (`env.space`) or
/// through an aliased import (`design.env.space`).
pub fn environment_binding_name(visible_name: &str) -> Option<&str> {
    environment_value_name(visible_name).or_else(|| {
        visible_name
            .find(".env.")
            .map(|index| &visible_name[index + ".env.".len()..])
    })
}

/// One top-level `provide` declaration of a module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProvideDecl {
    /// `provide env.name = value` or `provide env.name.field = value`.
    Override(ast::EnvOverride),
    /// `provide env with bundle`, where `bundle` is an `env.Update`, with any `with` steps.
    Bundle {
        /// The bundle expression.
        value: ExprId,
        /// Where the declaration was written.
        span: TextSpan,
    },
}

impl ProvideDecl {
    /// Where the declaration was written.
    pub fn span(&self) -> TextSpan {
        match self {
            ProvideDecl::Override(provided) => provided.span,
            ProvideDecl::Bundle { span, .. } => *span,
        }
    }
}

/// A `visualizer Target = Value` declaration: how a viewer presents the declaration `Target`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisualizerDecl {
    /// The target as written, possibly qualified (`ui.Choice`, `Form.Submitted`).
    pub target: Name,
    /// Where the target was written.
    pub target_span: TextSpan,
    /// The value, a construction of an `@nx/visualizer` record.
    pub value: ExprId,
    /// The arena indices of the value's expressions, which were allocated together. Code that
    /// scans every expression of a module for what the program uses skips these.
    pub exprs: std::ops::Range<usize>,
    /// The whole declaration.
    pub span: TextSpan,
}

impl LoweredModule {
    /// Create a new empty module.
    pub fn new(source_id: SourceId) -> Self {
        Self {
            source_id,
            imports: Vec::new(),
            items: Vec::new(),
            diagnostics: Vec::new(),
            exprs: Arena::new(),
            expr_spans: FxHashMap::default(),
            implied_exprs: FxHashSet::default(),
            elements: Arena::new(),
            type_name_spans: Vec::new(),
            annotation_spans: FxHashMap::default(),
            visualizers: Vec::new(),
            provides: Vec::new(),
        }
    }

    /// The module's top-level `provide` declarations, in source order.
    pub fn provides(&self) -> &[ProvideDecl] {
        &self.provides
    }

    /// The module's top-level `provide` declarations, for rewrites after type checking.
    pub fn provides_mut(&mut self) -> &mut [ProvideDecl] {
        &mut self.provides
    }

    /// Adds a top-level `provide` declaration.
    pub fn add_provide(&mut self, provide: ProvideDecl) {
        self.provides.push(provide);
    }

    /// The module's `visualizer` declarations, in source order.
    pub fn visualizers(&self) -> &[VisualizerDecl] {
        &self.visualizers
    }

    /// Whether the expression is part of a visualizer declaration's value, which no runtime
    /// evaluates.
    pub fn is_visualizer_expr(&self, id: ExprId) -> bool {
        let index = id.into_raw().into_u32() as usize;
        self.visualizers
            .iter()
            .any(|visualizer| visualizer.exprs.contains(&index))
    }

    /// Adds a `visualizer` declaration.
    pub fn add_visualizer(&mut self, visualizer: VisualizerDecl) {
        self.visualizers.push(visualizer);
    }

    /// Records every type name written in a type position, with where it was written.
    pub fn set_type_name_spans(&mut self, spans: Vec<(Name, TextSpan)>) {
        self.type_name_spans = spans;
    }

    /// Where the type name `name` was written for the `ordinal`th time (from zero, in source
    /// order) inside `within`, if lowering recorded that many there.
    ///
    /// <para>`within` is the declaration or property a diagnostic about the name would otherwise
    /// underline; the ordinal tells apart a name it writes more than once, as in
    /// `<function a:Dup />: Dup`. A module built by hand records nothing, and gets `None`.</para>
    pub fn type_name_span_within(
        &self,
        name: &Name,
        within: TextSpan,
        ordinal: usize,
    ) -> Option<TextSpan> {
        let mut spans: Vec<TextSpan> = self
            .type_name_spans
            .iter()
            .filter(|(written, span)| written == name && within.contains_range(*span))
            .map(|(_, span)| *span)
            .collect();
        // A declaration lowered twice (a component's state, say) records its names twice.
        spans.sort_by_key(|span| (span.start(), span.end()));
        spans.dedup();
        spans.get(ordinal).copied()
    }

    /// Records that the declaration spanning `declaration` wrote its annotation at `annotation`.
    pub fn set_annotation_span(&mut self, declaration: TextSpan, annotation: TextSpan) {
        self.annotation_spans.insert(declaration, annotation);
    }

    /// Where the declaration spanning `declaration` wrote its return type or value annotation.
    pub fn annotation_span(&self, declaration: TextSpan) -> Option<TextSpan> {
        self.annotation_spans.get(&declaration).copied()
    }

    /// Get all top-level items.
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// Get mutable access to all top-level items.
    pub fn items_mut(&mut self) -> &mut [Item] {
        &mut self.items
    }

    /// Get all lowering diagnostics.
    pub fn diagnostics(&self) -> &[LoweringDiagnostic] {
        &self.diagnostics
    }

    /// Get mutable access to lowering diagnostics.
    pub fn diagnostics_mut(&mut self) -> &mut Vec<LoweringDiagnostic> {
        &mut self.diagnostics
    }

    /// Find an item by name.
    pub fn find_item(&self, name: &str) -> Option<&Item> {
        self.items.iter().find(|item| item.name().as_str() == name)
    }

    /// Find an item by name, together with its stable local definition identity.
    pub fn find_item_with_definition(&self, name: &str) -> Option<(LocalDefinitionId, &Item)> {
        self.items
            .iter()
            .enumerate()
            .find(|(_, item)| item.name().as_str() == name)
            .map(|(index, item)| (LocalDefinitionId::new(index as u32), item))
    }

    /// Returns the stable local definition identity for one raw item index, if present.
    pub fn definition_id_at(&self, index: usize) -> Option<LocalDefinitionId> {
        (index < self.items.len()).then_some(LocalDefinitionId::new(index as u32))
    }

    /// Returns the raw item identified by one stable local definition identity.
    pub fn item_by_definition(&self, definition_id: LocalDefinitionId) -> Option<&Item> {
        self.items.get(definition_id.index())
    }

    /// Add a new item to the module.
    pub fn add_item(&mut self, item: Item) {
        self.items.push(item);
    }

    /// Add a lowering diagnostic.
    pub fn add_diagnostic(&mut self, diagnostic: LoweringDiagnostic) {
        self.diagnostics.push(diagnostic);
    }

    /// Allocate a new expression in the arena.
    pub fn alloc_expr(&mut self, expr: ast::Expr) -> ExprId {
        self.exprs.alloc(expr)
    }

    /// Records a source span for an already allocated expression.
    pub fn set_expr_span(&mut self, id: ExprId, span: TextSpan) {
        self.expr_spans.insert(id, span);
    }

    /// Records that no one wrote the expression `id`: a rewrite put it around the one written at
    /// its span.
    pub fn mark_implied(&mut self, id: ExprId) {
        self.implied_exprs.insert(id);
    }

    /// Whether [`Self::mark_implied`] recorded `id`, so that it is not what is written at its span.
    pub fn is_implied(&self, id: ExprId) -> bool {
        self.implied_exprs.contains(&id)
    }

    /// Returns an expression's source span when one is known: the recorded span, or else the
    /// expression's own, except for an identifier, which has only a recorded one.
    ///
    /// <para>Unlike [`Self::expr_span`], this does not assert, so it suits a caller that holds any
    /// expression, a runtime error locating where it failed for one, including in modules built by
    /// hand without spans.</para>
    pub fn known_expr_span(&self, id: ExprId) -> Option<TextSpan> {
        if let Some(span) = self.expr_spans.get(&id) {
            return Some(*span);
        }
        match self.expr(id) {
            ast::Expr::Ident(_) => None,
            expr => Some(expr.span()),
        }
    }

    /// Returns the best available source span for an expression.
    pub fn expr_span(&self, id: ExprId) -> TextSpan {
        if let Some(span) = self.expr_spans.get(&id) {
            return *span;
        }

        let expr = self.expr(id);
        debug_assert!(
            !matches!(expr, ast::Expr::Ident(_)),
            "identifier expression missing source span"
        );
        expr.span()
    }

    /// Get an expression by ID.
    pub fn expr(&self, id: ExprId) -> &ast::Expr {
        &self.exprs[id]
    }

    /// Get mutable access to an expression by ID.
    pub fn expr_mut(&mut self, id: ExprId) -> &mut ast::Expr {
        &mut self.exprs[id]
    }

    /// Get the number of lowered expressions in the arena.
    pub fn expr_count(&self) -> usize {
        self.exprs.len()
    }

    /// Every lowered expression with its arena identity, in allocation order.
    pub fn exprs(&self) -> impl ExactSizeIterator<Item = (ExprId, &ast::Expr)> + '_ {
        self.exprs.iter()
    }

    /// The innermost expression lying within `within` whose span covers `offset`.
    ///
    /// <para>This is the question an editor asks: the caller has resolved a position to some
    /// construct and wants the expression the position names inside it. It is answered here
    /// because the arena and the spans live here — a caller outside this crate can only rebuild
    /// arena identities from raw indices to ask it, which is a reach around this type rather than
    /// a use of it.</para>
    ///
    /// <para>`within` is the span of the construct the position resolved to, and an expression
    /// must lie inside it, not merely cover the offset. Every enclosing expression covers the
    /// offset, so without that bound a position inside a construct carrying no expression of its
    /// own would be answered by whatever encloses it. An expression lowering recorded no span for
    /// is skipped: it cannot be located by offset, so it is not the answer to a question asked by
    /// offset. So is an implied one, whose span is that of the written expression it holds.</para>
    ///
    /// <para>The search is linear in the size of the arena. Modules are hundreds of expressions
    /// and this runs once per position query, so it is not worth an index yet; when it is, the
    /// index goes here and no caller changes.</para>
    pub fn innermost_expr_at(&self, within: TextSpan, offset: TextSize) -> Option<ExprId> {
        let mut best: Option<(ExprId, TextSize)> = None;
        for (id, _) in self.exprs.iter() {
            let span = self.expr_span(id);
            if span.is_empty() || !within.contains_range(span) || !span.contains_inclusive(offset) {
                continue;
            }
            if self.is_implied(id) {
                continue;
            }
            match best {
                Some((_, width)) if width <= span.len() => {}
                _ => best = Some((id, span.len())),
            }
        }
        best.map(|(id, _)| id)
    }

    /// Allocate a new element in the arena.
    pub fn alloc_element(&mut self, element: Element) -> ElementId {
        self.elements.alloc(element)
    }

    /// Get an element by ID.
    pub fn element(&self, id: ElementId) -> &Element {
        &self.elements[id]
    }

    /// Get mutable access to an element by ID.
    pub fn element_mut(&mut self, id: ElementId) -> &mut Element {
        &mut self.elements[id]
    }

    /// Immutable access to every element in the arena, in allocation order.
    pub fn elements(&self) -> impl Iterator<Item = (ElementId, &Element)> + '_ {
        self.elements.iter()
    }

    /// Mutable access to every element in the arena, in allocation order.
    pub fn elements_mut(&mut self) -> impl Iterator<Item = (ElementId, &mut Element)> + '_ {
        self.elements.iter_mut()
    }
}

/// Lowering diagnostic produced while converting syntax to HIR.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoweringDiagnostic {
    /// Human-readable message
    pub message: String,
    /// Source span
    pub span: TextSpan,
}

impl LoweringDiagnostic {
    /// The stable diagnostic category for this lowering failure.
    pub fn code(&self) -> &'static str {
        const PREFIXED: &[&str] = &[
            "color-literal",
            "environment-default-required",
            "environment-type-required",
            "environment-path",
            "misplaced-key-clause",
            "reserved-name",
        ];
        PREFIXED
            .iter()
            .find(|code| {
                self.message
                    .strip_prefix(**code)
                    .is_some_and(|rest| rest.starts_with(':'))
            })
            .copied()
            .unwrap_or("lowering-error")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nx_diagnostics::TextSize;

    #[test]
    fn test_name_creation() {
        let name = Name::new("hello");
        assert_eq!(name.as_str(), "hello");
    }

    #[test]
    fn test_name_equality() {
        let name1 = Name::new("test");
        let name2 = Name::new("test");
        assert_eq!(name1, name2);
    }

    #[test]
    fn test_source_id() {
        let id1 = SourceId::new(42);
        let id2 = SourceId::new(42);
        assert_eq!(id1, id2);
        assert_eq!(id1.as_u32(), 42);
    }

    #[test]
    fn test_module_creation() {
        let module = LoweredModule::new(SourceId::new(0));
        assert_eq!(module.items().len(), 0);
    }

    #[test]
    fn test_module_find_item() {
        let mut module = LoweredModule::new(SourceId::new(0));

        let func = Function {
            name: Name::new("test"),
            visibility: Visibility::Export,
            form: crate::FunctionForm::Paren,
            is_external: false,
            params: Vec::new(),
            return_type: None,
            body: module.alloc_expr(ast::Expr::Literal(ast::Literal::Int(0))),
            doc: None,
            span: TextSpan::new(TextSize::from(0), TextSize::from(10)),
        };

        module.add_item(Item::Function(func));

        assert!(module.find_item("test").is_some());
        assert!(module.find_item("nonexistent").is_none());
    }

    /// A span-addressed lookup has three ways to be wrong, and each is a case here: it can answer
    /// with an enclosing expression, with an expression outside the construct asked about, or with
    /// one lowering never located.
    #[test]
    fn innermost_expr_at_answers_within_the_construct_asked_about() {
        let mut module = LoweredModule::new(SourceId::new(0));
        let span = |start: u32, end: u32| TextSpan::new(start.into(), end.into());
        let at = |offset: u32| TextSize::from(offset);

        // `outer` covers `inner`, which covers `leaf`; `elsewhere` is disjoint from all three, and
        // `unlocated` is an expression lowering recorded no span for.
        let outer = module.alloc_expr(ast::Expr::Ident(Name::new("outer")));
        let inner = module.alloc_expr(ast::Expr::Ident(Name::new("inner")));
        let leaf = module.alloc_expr(ast::Expr::Ident(Name::new("leaf")));
        let elsewhere = module.alloc_expr(ast::Expr::Ident(Name::new("elsewhere")));
        let unlocated = module.alloc_expr(ast::Expr::Ident(Name::new("unlocated")));
        module.set_expr_span(outer, span(0, 100));
        module.set_expr_span(inner, span(10, 40));
        module.set_expr_span(leaf, span(20, 30));
        module.set_expr_span(elsewhere, span(60, 70));
        module.set_expr_span(unlocated, span(25, 25));

        // Asked across the whole module, the innermost expression wins.
        assert_eq!(module.innermost_expr_at(span(0, 100), at(25)), Some(leaf));
        assert_eq!(module.innermost_expr_at(span(0, 100), at(35)), Some(inner));
        assert_eq!(module.innermost_expr_at(span(0, 100), at(95)), Some(outer));

        // Bounded to a construct, an expression that merely encloses that construct is not the
        // answer, even though it covers the offset.
        assert_eq!(module.innermost_expr_at(span(20, 30), at(25)), Some(leaf));
        assert_eq!(module.innermost_expr_at(span(41, 50), at(45)), None);

        // An expression with no recorded span cannot be located by offset.
        assert_ne!(
            module.innermost_expr_at(span(25, 25), at(25)),
            Some(unlocated)
        );
        assert_eq!(module.innermost_expr_at(span(25, 25), at(25)), None);

        // A boundary belongs to the expression it touches.
        assert_eq!(module.innermost_expr_at(span(0, 100), at(20)), Some(leaf));
        assert_eq!(module.innermost_expr_at(span(0, 100), at(30)), Some(leaf));
    }

    /// The iterator is what replaced rebuilding arena identities from raw indices outside the
    /// crate, so it has to hand back the identities allocation actually returned.
    #[test]
    fn exprs_yields_every_expression_with_its_allocated_identity() {
        let mut module = LoweredModule::new(SourceId::new(0));
        let first = module.alloc_expr(ast::Expr::Ident(Name::new("first")));
        let second = module.alloc_expr(ast::Expr::Ident(Name::new("second")));

        let ids = module.exprs().map(|(id, _)| id).collect::<Vec<_>>();

        assert_eq!(ids, vec![first, second]);
        assert_eq!(module.exprs().len(), module.expr_count());
    }
}
