use nx_diagnostics::TextSpan;
use nx_hir::{ast, ast::Occurrence, ElementId, ExprId, LocalDefinitionId, Name, UpdateIntrinsic};
use nx_program::{ModuleQualifiedItemRef, ResolvedItemKind, RuntimeModuleId};
use nx_types::Type;
use std::path::PathBuf;

/// Resolved backend-facing model for one executable NX program.
#[derive(Debug, Clone, PartialEq)]
pub struct CodegenProgram {
    pub fingerprint: u64,
    /// The workspace identity of the module the program was built for.
    pub entry_identity: String,
    pub modules: Vec<CodegenModule>,
    pub entrypoints: Vec<CodegenEntrypoint>,
    pub component_entrypoints: Vec<CodegenEntrypoint>,
    pub source_entries: Vec<CodegenSourceEntry>,
    /// The modules that declare a concrete subtype of an abstract record a function of the program
    /// takes or returns, by identity, in the program's module order.
    ///
    /// <para>The entry module's image lists them in its module table beside the modules it
    /// references, so a runtime that links the program from its entry can resolve every subtype a
    /// host may name by `$type` at such a site, including one declared in a module nothing
    /// references.</para>
    pub boundary_subtype_modules: Vec<String>,
}

impl CodegenProgram {
    pub fn module(&self, module_id: RuntimeModuleId) -> Option<&CodegenModule> {
        self.modules.iter().find(|module| module.id == module_id)
    }

    pub fn entrypoint(&self, name: &str) -> Option<&CodegenEntrypoint> {
        self.entrypoints
            .iter()
            .find(|entrypoint| entrypoint.name == name)
    }
}

/// One source-map input preserved from the originating artifact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodegenSourceEntry {
    pub identity: String,
    pub source: String,
    /// The version string the host gave the module, if any.
    pub version: Option<String>,
}

/// One lowered module prepared for target emission.
#[derive(Debug, Clone, PartialEq)]
pub struct CodegenModule {
    pub id: RuntimeModuleId,
    pub provenance: CodegenModuleProvenance,
    /// The identity a [`nx_hir::DeclaringOrigin`] names this module by.
    pub prepared_identity: String,
    pub declarations: Vec<CodegenDeclaration>,
    pub imports: Vec<CodegenReference>,
    /// The module's top-level provides, in source order. Only the entry module's take effect.
    pub provides: Vec<CodegenProvide>,
}

/// One top-level `provide`: an override of one environment value, or a bundle.
#[derive(Debug, Clone, PartialEq)]
pub struct CodegenProvide {
    /// The environment declaration set, or `None` for a bundle, whose value is an `env.Update`.
    pub target: Option<CodegenReference>,
    /// The field path the override sets, empty for the whole value and for a bundle.
    pub path: Vec<String>,
    pub value: CodegenExpression,
}

/// One override of a `provide` block, an element's `env.` attribute or an `env.Update` entry,
/// or a bundle applied by `provide env with`.
#[derive(Debug, Clone, PartialEq)]
pub struct CodegenEnvOverride {
    /// The environment declaration the override sets, or `None` for a bundle, whose value is an
    /// `env.Update` contributing its own entries. A list holds either overrides with targets or
    /// one bundle, never both.
    pub target: Option<CodegenReference>,
    /// The field path it sets, empty for the whole value and for a bundle.
    pub path: Vec<String>,
    pub value: CodegenExpression,
    /// Whether the value is a formula: its static read set is not empty, so it is computed where
    /// the value is read rather than where it is written. Never set on a bundle.
    pub formula: bool,
}

/// Origin of one generated module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodegenModuleProvenance {
    SourceProvider {
        identity: String,
    },
    Library {
        root_path: PathBuf,
        module_path: PathBuf,
    },
}

/// Callable public entrypoint selected from the resolved program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodegenEntrypoint {
    pub name: String,
    pub reference: CodegenReference,
}

/// Module-qualified declaration/reference captured before emission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodegenReference {
    pub module_id: RuntimeModuleId,
    pub definition_id: LocalDefinitionId,
    pub name: String,
    pub kind: ResolvedItemKind,
}

impl CodegenReference {
    pub fn from_resolved(name: impl Into<String>, reference: &ModuleQualifiedItemRef) -> Self {
        Self {
            module_id: reference.module_id,
            definition_id: reference.definition_id,
            name: name.into(),
            kind: reference.kind,
        }
    }
}

/// Top-level declaration preserved in codegen form.
#[derive(Debug, Clone, PartialEq)]
pub struct CodegenDeclaration {
    pub reference: CodegenReference,
    pub span: TextSpan,
    pub kind: CodegenDeclarationKind,
}

/// Supported top-level declaration forms.
#[derive(Debug, Clone, PartialEq)]
pub enum CodegenDeclarationKind {
    Function {
        params: Vec<CodegenParam>,
        body: CodegenExpression,
        /// The result type, declared or inferred, as the checker bound it.
        return_type: Option<Type>,
        /// The declared result type, which a runtime normalizes the body's value to; `None` for a
        /// function that declares none, whose result is the body's value as it is.
        declared_return_type: Option<CodegenTypeRef>,
    },
    Value {
        value: CodegenExpression,
        /// The value's type, declared or inferred, as the checker bound it.
        ty: Option<Type>,
        /// The declared type, which a runtime normalizes the value to; `None` for a value that
        /// declares none.
        declared_ty: Option<CodegenTypeRef>,
    },
    /// An environment value: its default, evaluated at each read that uses it, and its type.
    Environment {
        default: CodegenExpression,
        ty: Option<Type>,
        declared_ty: CodegenTypeRef,
    },
    Record {
        fields: Vec<CodegenRecordField>,
        /// The record's own type parameters, in declaration order, for a plain generic record.
        ///
        /// <para>Empty for every other record, including a generic record's `<Target>.Update`
        /// companion, which erases them. Each field's `ty` names these where it uses one, while
        /// its `resolved_ty` has them erased to the top type — IR carries no type arguments, and
        /// an emitter that declares the record generically reads `ty`.</para>
        type_params: Vec<String>,
        /// The record's abstract bases, nearest first.
        ///
        /// A value of this record is acceptable wherever any of them is expected. The fields are
        /// already flattened, so this exists only to answer that question — a runtime holding a
        /// value stamped with this record's name needs it to tell a subtype from a foreign type.
        bases: Vec<CodegenReference>,
        /// Whether the record was declared `abstract`, and so has no values of its own.
        ///
        /// A base-typed site accepts a value of a record that extends it, never one of the base
        /// itself. A runtime taking host input needs this to hold that line, the way analysis holds
        /// it for NX source.
        is_abstract: bool,
        /// The record, component, or state record this derived `<Target>.Update` record patches,
        /// if it is one.
        ///
        /// <para>An update record's fields are all optional and carry no defaults, so a runtime
        /// normalizing one keeps an absent field absent rather than filling it.</para>
        update_target: Option<CodegenReference>,
        /// The fields of the record's key clause, its own or inherited, in written order. Empty
        /// for a record without one, and for a derived record.
        key_fields: Vec<String>,
    },
    Component(CodegenComponent),
    Union {
        cases: Vec<CodegenUnionCase>,
        /// The union's abstract bases, nearest first, inherited by every case.
        bases: Vec<CodegenReference>,
        /// The record, action, or component state record a derived `<Target>.Property` union
        /// names the fields of. Present only on property unions, whose cases are all constant.
        property_target: Option<CodegenReference>,
    },
    /// A type alias. TypeScript output declares it as a type alias of its own; JavaScript and
    /// the IR resolve it away.
    TypeAlias {
        /// The aliased type, as written in the declaring module.
        target: ast::TypeRef,
    },
    Unsupported(CodegenUnsupportedConstruct),
}

/// Function parameter metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct CodegenParam {
    pub name: String,
    pub ty: ast::TypeRef,
    pub resolved_ty: CodegenTypeRef,
    pub is_content: bool,
    /// Whether the parameter carries the `?` mark, so a call may leave it out.
    pub optional: bool,
    /// The value the function gives the parameter when a call leaves it out. It is built in the
    /// declaring function, where it may read the parameters before it.
    pub default: Option<CodegenExpression>,
    pub span: TextSpan,
}

/// Resolved type reference metadata preserved for NX IR boundary normalization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodegenTypeRef {
    Primitive {
        name: String,
    },
    Nominal {
        reference: CodegenReference,
        display: String,
    },
    /// An exactly-one item type under an occurrence: `?`, `+` or `*`.
    Seq {
        item: Box<CodegenTypeRef>,
        occ: Occurrence,
    },
    Function {
        params: Vec<CodegenFunctionParam>,
        return_type: Box<CodegenTypeRef>,
    },
    /// A function type whose parameters are not stated, `<function ... />: R`.
    AnyFunction {
        return_type: Box<CodegenTypeRef>,
    },
    /// A numeric primitive narrowed to an interval, `float32 where in 0.0..=1.0`, with every alias
    /// and term that contributed already intersected. An integer base's exclusive ends are already
    /// the inclusive ends next to them.
    Constrained {
        /// The base primitive's IR name.
        base: String,
        interval: ast::Interval,
    },
}

/// One parameter of a resolved function type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodegenFunctionParam {
    pub name: String,
    /// The parameter's read type: `T?` for a parameter declared `p?:T`.
    pub ty: CodegenTypeRef,
    pub is_content: bool,
    pub optional: bool,
}

/// Record field metadata preserved for strongly typed target emission.
#[derive(Debug, Clone, PartialEq)]
pub struct CodegenRecordField {
    pub name: String,
    /// The field's declared type, as source wrote it.
    pub ty: ast::TypeRef,
    /// The field's read type, resolved: `T?` for a field declared `p?:T`, `T*` for `p?:T+`. This
    /// is what IR types the field by, so a runtime normalizes an omitted optional field to the
    /// empty value with no second flag.
    pub resolved_ty: CodegenTypeRef,
    pub is_content: bool,
    /// Whether the field carries the `?` mark.
    pub optional: bool,
    pub is_required: bool,
    pub default: Option<CodegenExpression>,
    /// The module that declared the field, which is the module its default's spans belong to.
    pub owner_module_id: RuntimeModuleId,
    pub span: TextSpan,
}

/// Component declaration metadata preserved for executable entrypoint emission.
#[derive(Debug, Clone, PartialEq)]
pub struct CodegenComponent {
    pub is_abstract: bool,
    pub is_external: bool,
    /// The component's effective type parameters, inherited first. Prop types in `props` are
    /// unerased and may name these; each emitter decides whether to carry or erase them.
    pub type_params: Vec<String>,
    pub props: Vec<CodegenComponentField>,
    pub state: Vec<CodegenComponentField>,
    /// The component's effective emits, inherited first, in declaration order.
    pub emits: Vec<CodegenComponentEmit>,
    pub body: Option<CodegenExpression>,
    /// The component's derived `<Component>.State` record, when the module emits it.
    ///
    /// <para>A handler result whose update target is this record is a patch of the component's
    /// state. Absent when the component declares no state, or when nothing references its state
    /// record, that record's update record, or its property union.</para>
    pub state_record: Option<CodegenReference>,
}

/// One action a component emits: the local name a parent binds as `on<Name>`, and the action
/// record the handler accepts, resolved in the module that declared the emit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodegenComponentEmit {
    pub name: String,
    pub action: CodegenReference,
}

/// Prop or state field metadata for component normalization.
#[derive(Debug, Clone, PartialEq)]
pub struct CodegenComponentField {
    pub name: String,
    /// The field's declared type, as source wrote it.
    pub ty: ast::TypeRef,
    /// The field's read type, resolved; see [`CodegenRecordField::resolved_ty`].
    pub resolved_ty: CodegenTypeRef,
    pub is_content: bool,
    /// Whether the field carries the `?` mark.
    pub optional: bool,
    pub is_required: bool,
    pub default: Option<CodegenExpression>,
    pub owner_module_id: RuntimeModuleId,
    pub span: TextSpan,
}

/// One discriminated union case prepared for type and value emission.
#[derive(Debug, Clone, PartialEq)]
pub struct CodegenUnionCase {
    pub name: String,
    pub fields: Vec<CodegenRecordField>,
    /// Whether this case declares no fields in a union that declares no base.
    ///
    /// A constant case carries nothing beyond its own name, so it is emitted as a bare string
    /// rather than a `$type` object, and a union whose cases are all constant generates what an
    /// `enum` generated.
    pub is_constant: bool,
    pub span: TextSpan,
}

/// Codegen expression with source and type metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct CodegenExpression {
    pub expr_id: u32,
    pub span: TextSpan,
    pub ty: Option<Type>,
    pub kind: CodegenExpressionKind,
}

/// Supported eager expression subset.
#[derive(Debug, Clone, PartialEq)]
pub enum CodegenExpressionKind {
    Literal(ast::Literal),
    Identifier {
        name: String,
        reference: Option<CodegenReference>,
    },
    Binary {
        lhs: Box<CodegenExpression>,
        op: ast::BinOp,
        rhs: Box<CodegenExpression>,
    },
    Unary {
        op: ast::UnOp,
        expr: Box<CodegenExpression>,
    },
    /// String concatenation: a `+` type analysis found to have a string operand. Both operands
    /// are strings, a non-string one having been wrapped in a [`CodegenExpressionKind::ToText`].
    Concat {
        lhs: Box<CodegenExpression>,
        rhs: Box<CodegenExpression>,
    },
    /// The conversion of a primitive value to its canonical text form, naming the operand's
    /// static type so a target that carries every number the same way can still print a
    /// `float32` as one.
    ToText {
        expr: Box<CodegenExpression>,
        ty: ast::PrimitiveType,
    },
    /// A call of a declared function with its arguments by position. `None` is a parameter the
    /// caller left out, which the function fills with its default, or with empty; a call may
    /// also stop before the trailing parameters it leaves out.
    Call {
        callee: Box<CodegenExpression>,
        args: Vec<Option<CodegenExpression>>,
    },
    /// A call of a function-typed value — a parameter, a prop or a local holding a function — with
    /// its arguments by name, `<Row Item={c} Index={i} />`. The callee's declaration is known only
    /// at run time, so the names travel with the call and the runtime binds them by the subset
    /// rule: a name the declaration lacks is dropped, one it has must be present.
    NamedCall {
        callee: Box<CodegenExpression>,
        args: Vec<CodegenProperty>,
    },
    /// A trusted standard-library declaration's numerical body.
    StandardColor {
        op: u32,
        args: Vec<CodegenExpression>,
    },
    StandardMath {
        op: nx_value::math::MathOp,
        args: Vec<CodegenExpression>,
    },
    /// A reserved update intrinsic, resolved by the checker before any ordinary binding.
    IntrinsicCall {
        intrinsic: UpdateIntrinsic,
        args: Vec<CodegenExpression>,
        /// For `changed`, the declared field order of the update record its argument is typed
        /// as, which the result is sorted by; `None` for the other intrinsics.
        field_order: Option<Vec<String>>,
    },
    If {
        condition: Box<CodegenExpression>,
        then_branch: Box<CodegenExpression>,
        else_branch: Option<Box<CodegenExpression>>,
    },
    Match {
        scrutinee: Box<CodegenExpression>,
        arms: Vec<CodegenMatchArm>,
        else_branch: Option<Box<CodegenExpression>>,
    },
    Let {
        name: String,
        value: Box<CodegenExpression>,
        body: Box<CodegenExpression>,
    },
    Block {
        statements: Vec<CodegenStatement>,
        expression: Option<Box<CodegenExpression>>,
    },
    Array(Vec<CodegenExpression>),
    For {
        item: String,
        index: Option<String>,
        iterable: Box<CodegenExpression>,
        body: Box<CodegenExpression>,
        /// The loop's key: the expression it writes, or its item type's key as a member read of
        /// the item (an array of them for several fields). Evaluated with the item and index
        /// bound. `None` for a loop that matches rows by position, and for every binding `for`
        /// a rewrite makes.
        key: Option<Box<CodegenExpression>>,
        /// True when the iterable is a range rather than a list, which type analysis decided.
        ///
        /// <para>The iterable is an ordinary record construction by the time it reaches here, so the
        /// expression alone no longer says which loop counts and which walks a list.</para>
        over_range: bool,
    },
    Index {
        base: Box<CodegenExpression>,
        index: Box<CodegenExpression>,
    },
    Member {
        base: Box<CodegenExpression>,
        member: String,
        reference: Option<CodegenReference>,
    },
    /// `x?.m`: the empty value when the receiver is empty, the member otherwise.
    OptionalMember {
        base: Box<CodegenExpression>,
        member: String,
    },
    /// `x?`: true when the operand holds at least one item.
    Exists {
        operand: Box<CodegenExpression>,
    },
    /// `x ?? y`: the left operand when it holds an item, else the right, evaluated only then.
    Coalesce {
        lhs: Box<CodegenExpression>,
        rhs: Box<CodegenExpression>,
    },
    UnionCase {
        union_reference: CodegenReference,
        case_name: String,
        fields: Vec<CodegenRecordField>,
        properties: Vec<CodegenProperty>,
        content_field: Option<String>,
        content: Vec<CodegenExpression>,
        /// Whether this case declares no fields in a union that declares no base.
        is_constant: bool,
        /// Whether every case of the declaring union is constant.
        ///
        /// A constant union emits a frozen value object, so its cases are reached through it; a
        /// constant case of a mixed union has no such object and is emitted as a bare string.
        union_is_constant: bool,
    },
    Record {
        name: String,
        /// The record declaration being constructed, when the name resolved to one.
        reference: Option<CodegenReference>,
        fields: Vec<CodegenRecordField>,
        properties: Vec<CodegenProperty>,
        content_field: Option<String>,
        content: Vec<CodegenExpression>,
        /// Whether this constructs a derived update record, whose absent fields stay absent.
        ///
        /// <para>Every other record fills an absent field from its default, or leaves an absent
        /// optional field empty; a patch must not, because an absent field means "unchanged".</para>
        is_update: bool,
    },
    ComponentDescriptor(CodegenComponentDescriptor),
    Element(CodegenElement),
    /// `env.name`: the value the environment gives the declaration.
    EnvRead {
        reference: CodegenReference,
    },
    /// The body with the overrides in effect: a `provide` block, or an element with `env.`
    /// attributes. The overrides are evaluated outside, in order.
    Provide {
        overrides: Vec<CodegenEnvOverride>,
        body: Box<CodegenExpression>,
    },
    /// `<env.Update …/>`: the overrides, evaluated, as one bundle value, after the entries of
    /// `base` when there is one (`brand with { space=2 }`).
    EnvUpdate {
        base: Option<Box<CodegenExpression>>,
        overrides: Vec<CodegenEnvOverride>,
    },
    /// An action-handler binding, `onTapped=<State.Update count={count + 1} />`.
    ///
    /// <para>Nothing here is evaluated when the binding is built: the body runs when a host
    /// dispatches the action, against the locals captured where the binding was written.</para>
    ActionHandler(CodegenActionHandler),
    /// A runtime constraint check the checker placed where a value enters a constrained site. The
    /// value is yielded when every item lies in `ty`'s interval; `site` names what is bound.
    ConstraintCheck {
        operand: Box<CodegenExpression>,
        /// Always a [`CodegenTypeRef::Constrained`].
        ty: CodegenTypeRef,
        site: String,
    },
    /// A numeric value pattern in a match arm's pattern list, `in 0..10` or `> 100`: it matches a
    /// scrutinee that lies in `ty`'s interval.
    IntervalPattern {
        /// Always a [`CodegenTypeRef::Constrained`].
        ty: CodegenTypeRef,
    },
    Unsupported(CodegenUnsupportedConstruct),
}

/// The handler a parent binds to one of a component's emits.
#[derive(Debug, Clone, PartialEq)]
pub struct CodegenActionHandler {
    /// The component whose emit the handler answers.
    pub component: CodegenReference,
    /// The emit's local name: `Tapped` for `onTapped`.
    pub emit: String,
    /// The action record the handler accepts, resolved in the module that declared the emit.
    /// Its declaration name is the public name a rendered handler reports.
    pub action: CodegenReference,
    /// The component whose declaration the binding was written in, whose state the body may
    /// patch; `None` for a binding at the root.
    pub owner: Option<CodegenReference>,
    /// The body, with `action` bound as a local of the enclosing frame.
    pub body: Box<CodegenExpression>,
    /// Whether the body's static read set is not empty, so the handler captures the overrides of
    /// the provides around it. Set by `formulas::mark_formulas`.
    pub reads_environment: bool,
}

/// One authored-order arm in a match-style `if is` expression.
#[derive(Debug, Clone, PartialEq)]
pub struct CodegenMatchArm {
    pub patterns: Vec<CodegenExpression>,
    pub body: CodegenExpression,
}

/// Statement forms supported inside codegen blocks.
#[derive(Debug, Clone, PartialEq)]
pub enum CodegenStatement {
    Let {
        name: String,
        init: CodegenExpression,
        span: TextSpan,
    },
    Expr(CodegenExpression),
}

/// Record or element property in source order.
#[derive(Debug, Clone, PartialEq)]
pub struct CodegenProperty {
    /// Spread the binding bag produced by `value`; `name` is unused.
    pub spread: bool,
    pub name: String,
    pub value: CodegenExpression,
    pub span: TextSpan,
}

/// Element expression that resolves to a concrete component descriptor.
#[derive(Debug, Clone, PartialEq)]
pub struct CodegenComponentDescriptor {
    pub component: CodegenReference,
    pub target_kind: CodegenComponentTargetKind,
    pub properties: Vec<CodegenProperty>,
    pub content_field: Option<String>,
    pub content: Vec<CodegenExpression>,
    /// Whether the use is a markup formula: its own read set is not empty and its place is not
    /// known, so it is captured where it is written and run where it is placed. Set by
    /// `formulas::mark_markup_formulas`.
    pub deferred: bool,
}

/// Component element target behavior preserved for executable emission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodegenComponentTargetKind {
    Normal,
    External,
}

/// Element expression that serializes to a record-like NxValue payload.
#[derive(Debug, Clone, PartialEq)]
pub struct CodegenElement {
    pub element_id: u32,
    pub tag: String,
    pub properties: Vec<CodegenProperty>,
    pub content: Vec<CodegenExpression>,
    /// Whether the element is a markup formula; see [`CodegenComponentDescriptor::deferred`].
    pub deferred: bool,
}

impl CodegenElement {
    pub fn from_id(element_id: ElementId, tag: &Name) -> Self {
        Self {
            element_id: element_id.into_raw().into_u32(),
            tag: tag.as_str().to_string(),
            properties: Vec::new(),
            content: Vec::new(),
            deferred: false,
        }
    }
}

/// Unsupported executable construct captured with enough context to produce diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodegenUnsupportedConstruct {
    pub message: String,
    pub span: TextSpan,
}

pub(crate) fn expr_id_u32(expr_id: ExprId) -> u32 {
    expr_id.into_raw().into_u32()
}
