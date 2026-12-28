//! Type inference for expressions.

use crate::{
    inferred::InferredTypes,
    numeric_literal_target,
    semantics::{common_item_supertype, PRIMITIVE_TYPE_NAMES},
    ty::{
        check_function_types, read_type, DeclaringOrigin, FunctionMismatch, FunctionParam,
        NamedType, Occurrence, Primitive, TypeParameterRef, UnionCaseType, UnionType,
    },
    type_satisfies_expected as generic_type_satisfies_expected,
    units::{Decimal, Units},
    Type, TypeEnvironment,
};
use nx_diagnostics::{Diagnostic, Label, TextSpan};
use nx_hir::{
    ast, effective_component_contract_for_name, effective_record_shape_for_name,
    interface_component, interface_function_signature, interface_type_alias, interface_union,
    is_record_subtype, ElementId, ExprId, InterfaceItem, InterfaceItemKind, Item, Name,
    PreparedBindingOrigin, PreparedItemKind, PreparedModule, PreparedNamespace, PropertyEntry,
    ResolvedPreparedItem, StringConversions, UnionCaseDef, UnionDef, UpdateIntrinsic, ValueDef,
};
use rustc_hash::{FxHashMap, FxHashSet};
use units::UnitSite;

mod bare_cases;
mod constraints;
mod implicit;
mod keys;
mod positional;
mod spread;
mod units;
mod with;

pub use constraints::{pattern_interval_at, ConstraintCheckSite};
pub use implicit::ImplicitCase;
use implicit::{BindingReport, CaseField, ImplicitSite};
pub use keys::LoopKey;
use positional::{count_problem, BindingPlace, CallErrors, ConstructionState};
pub use positional::{Construction, ConstructionTarget};
pub use spread::{FieldPresence, SpreadField, SpreadRead, SpreadReads, SpreadSite};
use spread::{PropsScope, SpreadOperand};
pub use units::{UnitLiteral, UnitMeaning};
pub use with::{WithKind, WithPathStep, WithSite};

/// What kind of value an editor hint edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HintValueKind {
    /// An `int`, `float32`, `float64` or other number.
    Number,
    /// A string.
    String,
    /// A union of cases with no properties.
    Cases,
    /// Anything else.
    Other,
    /// A type analysis already reported, which no hint is checked against.
    Unknown,
}

/// What the name `Range` means in the module being checked.
enum PreludeRangeName {
    /// The prelude's declaration, which is what the range operators construct.
    Prelude(DeclaringOrigin),
    /// Another declaration or import took the name; `by` is the module that declares it.
    Hidden { by: String },
    /// Nothing is visible under the name, which is a build with no prelude at all.
    Absent,
}

/// One component's lineage, nearest first: the component itself, then each ancestor.
fn component_lineage(
    contract: &nx_hir::EffectiveComponentContract,
) -> Vec<nx_hir::ComponentAncestor> {
    let mut lineage = vec![nx_hir::ComponentAncestor {
        name: contract.component.name.clone(),
        origin: contract.origin.clone(),
    }];
    lineage.extend(contract.ancestors.iter().cloned());
    lineage
}

/// One record's lineage, nearest first: the record itself, then each ancestor.
fn record_lineage(shape: &nx_hir::EffectiveRecordShape) -> Vec<nx_hir::RecordAncestor> {
    let mut lineage = vec![nx_hir::RecordAncestor {
        name: shape.record.name.clone(),
        origin: shape.origin.clone(),
    }];
    lineage.extend(shape.ancestors.iter().cloned());
    lineage
}

/// One type alias's target, under whatever name this module reaches the alias by.
///
/// <para>There is deliberately no span here. An alias in this map may have been declared by
/// another module, and that declaration's span cannot underline anything in this file -- it can
/// run past the end of it. A diagnostic raised while resolving an alias target takes its span
/// from `local_type_alias_spans` when this module wrote the alias, and from the reference that
/// reached it otherwise.</para>
struct TypeAliasInfo {
    target: ast::TypeRef,
    /// The suffixes the alias declares, which replace those of its target.
    units: Option<nx_hir::UnitsClause>,
    /// Namespace in which the target was written, including its import aliases.
    origin: DeclaringOrigin,
    /// Whether another module wrote the alias. A name its target fails to resolve is that
    /// module's to report, when it is analyzed, not this one's.
    foreign: bool,
}

/// One discriminated union definition together with the declaration it came from.
///
/// A union is registered under whatever name this module reaches it by, which is not necessarily
/// the name it was declared with. The origin is what says which declaration that name reached.
#[derive(Clone)]
struct UnionEntry {
    def: UnionDef,
    origin: Option<DeclaringOrigin>,
}

impl UnionEntry {
    /// The `UnionType` shape of this definition, carrying its declaring origin.
    fn shape(&self) -> UnionType {
        UnionType::new(
            self.def.name.clone(),
            self.def
                .cases
                .iter()
                .map(|case| case.name.clone())
                .collect(),
            self.def.base.clone(),
            self.origin.clone(),
        )
    }

    /// The case type for one of this union's cases, carrying the union's declaring origin.
    fn case_type(&self, case: Name) -> Type {
        Type::union_case_type(self.def.name.clone(), case, self.origin.clone())
    }
}

/// A call's callee when it names a declared function: how it was declared, and each parameter as
/// its name and whether a caller may omit it.
struct DeclaredCallee {
    name: Name,
    form: nx_hir::FunctionForm,
    params: Vec<(Name, bool)>,
}

struct ElementBindingSpec {
    content_property: Option<Name>,
    properties: FxHashMap<Name, ElementPropertySpec>,
    handler_properties: FxHashSet<Name>,
    /// The target's type parameters. A binding under one of these names is a type argument, which
    /// is consumed (or reported) before the value bindings are checked, never a property.
    type_parameters: FxHashSet<Name>,
}

/// One property that an element's target declares or inherits.
struct DeclaredProperty<'a> {
    /// The module that wrote the property's type, which for an inherited property isn't always
    /// the target's. `None` is the module being checked.
    module: Option<&'a str>,
    name: &'a Name,
    ty: &'a ast::TypeRef,
    is_content: bool,
    is_required: bool,
    optional: bool,
}

struct ElementPropertySpec {
    ty: Type,
    is_required: bool,
    /// The type parameter this property's declared type mentioned and the use site left
    /// unspecified, if any. `ty` then has the bottom type in that parameter's place, and a binding
    /// that fails against it is reported by naming the parameter rather than the bottom type.
    unspecified_parameter: Option<Name>,
}

impl ElementPropertySpec {
    fn new(ty: Type, is_required: bool) -> Self {
        Self {
            ty,
            is_required,
            unspecified_parameter: None,
        }
    }
}

/// The type arguments one use site bound, resolved and ready to instantiate the target's contract.
struct ResolvedTypeArguments {
    /// Every effective type parameter of the target: the argument it was bound to, or its rigid
    /// type when the use site bound none.
    scope: FxHashMap<Name, Type>,
    /// The parameters the use site bound nothing to.
    unspecified: FxHashSet<Name>,
    /// The bindings that resolved, in declaration order of the parameters.
    resolved: Vec<(Name, Type)>,
    /// The value expressions of every plain type-argument binding, for removal after analysis.
    consumed: Vec<ExprId>,
}

/// One resolved contextual name, and everything needed to rewrite it to a reference.
#[derive(Clone, Debug, PartialEq)]
pub struct ContextualResolution {
    /// The union that the bare name resolved against, as the declaring module displays it.
    pub type_name: Name,
    /// The case it named.
    pub member: Name,
    /// Where that union is declared.
    ///
    /// This is what the rewrite carries in place of a name, so the case reaches code generation and
    /// evaluation without the union being nameable at the use site.
    pub origin: Option<DeclaringOrigin>,
}

#[derive(Clone, Default)]
struct PropertyPath {
    entries: Vec<PathEntry>,
}

/// What sets properties on a path.
#[derive(Clone)]
enum PathEntry {
    /// A property that is written.
    Written(PropertyPathBinding),
    /// A spread, by its operand.
    Spread(ExprId),
}

impl PropertyPath {
    /// The properties that are written on the path, those a spread sets left out.
    fn written(&self) -> impl Iterator<Item = &PropertyPathBinding> {
        self.entries.iter().filter_map(|entry| match entry {
            PathEntry::Written(property) => Some(property),
            PathEntry::Spread(_) => None,
        })
    }

    /// The operands of the path's spreads.
    fn spreads(&self) -> impl Iterator<Item = ExprId> + '_ {
        self.entries.iter().filter_map(|entry| match entry {
            PathEntry::Spread(operand) => Some(*operand),
            PathEntry::Written(_) => None,
        })
    }

    /// Where the spread of `operand` stands on the path, if it does.
    fn position_of_spread(&self, operand: ExprId) -> Option<usize> {
        self.entries
            .iter()
            .position(|entry| matches!(entry, PathEntry::Spread(found) if *found == operand))
    }
}

#[derive(Clone)]
struct PropertyPathBinding {
    key: Name,
    ty: Type,
    span: TextSpan,
    /// The expression the type was inferred from, so a contextual name can be recorded once it
    /// resolves against this binding's expected type.
    value: ExprId,
}

/// What to write instead when an operator that takes exactly one value meets a value that may
/// be empty (supply one with `??`) or may be many (take its items with `for`).
fn occurrence_operand_hint(ty: &Type) -> &'static str {
    if ty.admits_many() {
        "take its items with `for`"
    } else {
        "supply a value for the empty case with `??`"
    }
}

/// The source spelling of a binary operator, for diagnostics.
fn binop_spelling(op: ast::BinOp) -> &'static str {
    use ast::BinOp::*;
    match op {
        Add => "+",
        Sub => "-",
        Mul => "*",
        Div => "/",
        Mod => "%",
        Eq => "==",
        Ne => "!=",
        Lt => "<",
        Le => "<=",
        Gt => ">",
        Ge => ">=",
        And => "&&",
        Or => "||",
    }
}

/// Why a constant expression has no value.
enum ConstantProblem {
    DivisionByZero,
    Overflow,
}

/// Applies an arithmetic operator to two folded constants, as evaluation would: two integers as an
/// `int`, and anything else as a `float64`.
fn fold_binary(
    op: ast::BinOp,
    lhs: ast::Literal,
    rhs: ast::Literal,
) -> Result<ast::Literal, ConstantProblem> {
    use ast::{BinOp, Literal, OrderedFloat};

    if let (Literal::Int(a), Literal::Int(b)) = (&lhs, &rhs) {
        let (a, b) = (*a, *b);
        if matches!(op, BinOp::Div | BinOp::Mod) && b == 0 {
            return Err(ConstantProblem::DivisionByZero);
        }
        let value = match op {
            BinOp::Add => a.checked_add(b),
            BinOp::Sub => a.checked_sub(b),
            BinOp::Mul => a.checked_mul(b),
            BinOp::Div => a.checked_div(b),
            _ => a.checked_rem(b),
        };
        return value.map(Literal::Int).ok_or(ConstantProblem::Overflow);
    }

    let real = |literal: &Literal| match literal {
        Literal::Int(value) => *value as f64,
        Literal::Float(value) => value.0,
        _ => unreachable!("only numeric literals are folded"),
    };
    let (a, b) = (real(&lhs), real(&rhs));
    if matches!(op, BinOp::Div | BinOp::Mod) && b == 0.0 {
        return Err(ConstantProblem::DivisionByZero);
    }
    let value = match op {
        BinOp::Add => a + b,
        BinOp::Sub => a - b,
        BinOp::Mul => a * b,
        BinOp::Div => a / b,
        _ => a % b,
    };
    Ok(Literal::Float(OrderedFloat(value)))
}

fn handler_prop_name(emit_name: &str) -> String {
    format!("on{}", emit_name)
}

/// An element that calls the function its tag's value is, rather than constructing a declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionValueCall {
    /// The function type that the arguments were checked against.
    pub ty: Type,
    /// The type's content parameter, which body content binds to, when it has one.
    pub content: Option<Name>,
}

/// Type inference context.
///
/// Manages type inference state and provides methods for inferring types
/// of expressions within a module.
pub struct InferenceContext<'a> {
    /// The module being type-checked
    module: &'a PreparedModule,
    /// Original caller-provided file name for diagnostics.
    file_name: String,
    /// Type environment (name → type, expr → type)
    env: TypeEnvironment,
    /// Type errors collected during inference
    diagnostics: Vec<Diagnostic>,
    /// The visible names of values without a type and functions without a result type, here and in
    /// other modules. Each is bound as unknown until its type is inferred.
    untyped_names: FxHashMap<Name, UntypedName>,
    /// The functions without a result type that a name reaches only as a tag, since the name is
    /// another value's: `<Title />` beside a `let Title = 1`.
    untyped_tags: FxHashMap<Name, DeclaringOrigin>,
    /// What each visible function returns, for an element that calls it.
    function_results: FxHashMap<DeclaringOrigin, Type>,
    /// Registered type aliases
    type_aliases: FxHashMap<Name, TypeAliasInfo>,
    /// Registered discriminated union definitions.
    union_defs: FxHashMap<Name, UnionEntry>,
    /// The declaration each visible record name reaches.
    ///
    /// A record type is a `Type::Named`, so without this the type carries only a spelling and an
    /// unrelated same-named record in another module satisfies it.
    record_origins: FxHashMap<Name, DeclaringOrigin>,
    /// The declaration each visible component name reaches, for the same reason.
    ///
    /// Components live in the element namespace rather than the type namespace, but a property may
    /// still be typed by one, so they are reached the same way.
    component_origins: FxHashMap<Name, DeclaringOrigin>,
    /// Union definitions reached through a foreign declaration's own signature.
    ///
    /// <para>Keyed by the declaration each entry is, not by the name it was reached under. Two
    /// foreign unions a module receives under one spelling are two declarations, and a map keyed
    /// by that spelling would keep only whichever arrived last — dropping the other exactly where
    /// a post-resolution lookup needs it. Consulted only for a type that came from another module,
    /// so it can neither shadow a local union nor make a foreign name spellable in source.</para>
    foreign_union_defs: FxHashMap<DeclaringOrigin, UnionEntry>,
    /// Foreign type aliases currently being followed, so a cycle among them terminates.
    ///
    /// <para>A foreign alias is resolved by resolving what it names, which may be another alias in
    /// the same module. The declaring module reports its own cycle; this only stops the consumer
    /// from following one forever.</para>
    foreign_alias_stack: FxHashSet<DeclaringOrigin>,
    /// Cycles discovered during quiet foreign resolution, reported by local declarations.
    cyclic_alias_origins: FxHashSet<DeclaringOrigin>,
    /// How many imported alias targets are being walked. A name one of them fails to resolve is
    /// left as it was written rather than reported: its module reports it, and a library that
    /// names an unresolved type does not load.
    foreign_alias_depth: usize,
    /// How many times each type name has been visited in the reference being walked, in source
    /// order, so a report about one occurrence of a name the reference writes twice underlines
    /// that occurrence. See [`Self::next_type_name_ordinal`].
    type_name_ordinals: FxHashMap<Name, usize>,
    /// The names in braces that no visible value has, and the cases they are.
    bare_names: FxHashMap<ExprId, bare_cases::BareName>,
    /// Contextual names resolved at binding sites, as `expr → (declaring type, member)`.
    ///
    /// Consumed after analysis to rewrite each `Expr::ContextualName` into the qualified member
    /// access it resolved to, so nothing downstream of type checking can observe the bare spelling.
    resolved_contextual_names: FxHashMap<ExprId, ContextualResolution>,
    /// Numeric literals that took a numeric type from their site, and the type each took.
    ///
    /// Consumed after analysis to rewrite each one into a literal of that width, on the same terms
    /// and for the same reason as `resolved_contextual_names`: nothing downstream of type checking
    /// should have to know that the author wrote `24` where `24.0` was expected, or `1` where an
    /// `int32` was, or be able to tell.
    converted_literals: FxHashMap<ExprId, Primitive>,
    /// Constant expressions that took a numeric type from their site, and the value each folded
    /// to, at the type its literals have on their own.
    ///
    /// Consumed after analysis to replace each with that literal, before `converted_literals`
    /// gives the literal the site's width. The expression is also in `converted_literals`.
    folded_constants: FxHashMap<ExprId, ast::Literal>,
    /// The additions that concatenate, the operands rendered as text, and the text bodies joined
    /// into one string.
    ///
    /// Consumed after analysis to rewrite each into `Concat` and `ToText` nodes, on the same
    /// terms as `converted_literals`. Whether a `+` adds or concatenates is decided here, where
    /// every operand's type is known, and nowhere else.
    string_conversions: StringConversions,
    /// The values bound to a constrained site whose own types do not prove the constraint, and
    /// the check each needs.
    ///
    /// <para>Consumed after analysis to wrap each in an `Expr::ConstraintCheck`, on the same terms
    /// as `widened_joins`. A constant is never here: it is checked at compile time.</para>
    constraint_checks: FxHashMap<ExprId, ConstraintCheckSite>,
    /// The branches of a join that widen, and the numeric type each widens to.
    ///
    /// Joining an `int` branch with a `float64` one types the join as `float64`, but the `int`
    /// branch still produces an integer. Consumed after analysis to wrap each such branch in an
    /// `Expr::Widen`, on the same terms as `converted_literals`, so a runtime that tells the two
    /// apart produces the value the join's type says.
    widened_joins: FxHashMap<ExprId, Primitive>,
    /// The branches of an `if`, match or `??` that the join lifted from an item to a sequence.
    ///
    /// <para>The join types a branch producing `T` beside a sequence as `T[]`, and the lifting is
    /// only a claim about the type until the branch's value follows it. Each branch recorded here
    /// is wrapped as a one-item sequence after analysis, beside the widenings, so every engine
    /// evaluates a taken `if c { 1 }` to `[1]` — the value its `int[]` type promises — rather
    /// than to a bare `1` that iterating would reject or, in generated JavaScript, misread.</para>
    lifted_joins: FxHashSet<ExprId>,
    /// What each local type alias's target resolved to, so each target is walked once.
    ///
    /// <para>An alias's target used to be walked again at every use, which reported whatever was
    /// wrong with it once per use as well as once at the alias -- `type Rows = Names[]` used
    /// twice was three diagnostics, two of them pointing at a line that names neither `Names` nor
    /// a `[]`. Resolving once is also what keeps the eager alias pass from doubling every report
    /// it was added to make. `Type::Error` is cached like any other answer, because it is the
    /// answer.</para>
    resolved_type_aliases: FxHashMap<Name, Type>,
    /// Where each alias *this* module declares was written.
    ///
    /// <para>`type_aliases` holds imported aliases too, under the name this module reaches them
    /// by and with the span the declaring module wrote them at. A span from another file cannot
    /// underline anything in this one, so only the aliases here are ones a diagnostic raised
    /// while resolving a target may be moved onto.</para>
    local_type_alias_spans: FxHashMap<Name, TextSpan>,
    /// The type parameters a type annotation can currently name, and what each one denotes.
    ///
    /// <para>While a component's signature, defaults, and body are checked, each of its effective
    /// type parameters denotes its own rigid type. While a use site's contract is instantiated,
    /// each of the target's parameters denotes the argument the site bound — or the rigid type,
    /// so the parameter can be found and replaced by the bottom type afterwards. Empty everywhere
    /// else, which is what keeps a parameter from being a type outside its declaration.</para>
    ///
    /// <para>Consulted only for the names a type reference spells directly. A name an alias
    /// expands to was written where the alias was declared, outside any component, and is resolved
    /// there.</para>
    type_parameter_scope: FxHashMap<Name, Type>,
    /// The type a `visualizer` declaration binds `Target` to, while its value is being checked.
    ///
    /// <para>Every construction of an `@nx/visualizer` record in the value that leaves `Target`
    /// unbound gets this, and one that binds it to anything else is reported. `None` everywhere
    /// else, where a generic record binds every parameter itself.</para>
    ///
    /// <para>The visualizer record the target calls for comes with it, when the target resolved. A
    /// visualizer record that does not fit it binds the error type instead, so the one
    /// `visualizer-record-mismatch` stands alone rather than above an error for each
    /// property.</para>
    visualizer_target: Option<(Type, Option<nx_hir::VisualizerRecord>)>,
    /// The first visualizer declaration of each target in this module, by the declaration the
    /// target names.
    visualizer_targets: FxHashMap<nx_hir::DeclaringOrigin, (Name, TextSpan)>,
    /// The component whose declaration is being checked, if any.
    ///
    /// <para>Only diagnostics read it: an unknown bare `Update` or `Property` written inside a
    /// component with state suggests the `State` spelling.</para>
    current_component: Option<Name>,
    /// The value expression of every plain type-argument binding the checker consumed.
    ///
    /// Consumed after analysis to remove each binding from its element, on the same terms as
    /// `resolved_contextual_names`: a type argument is a spelling only the checker understands.
    consumed_type_arguments: FxHashSet<ExprId>,
    /// Elements whose tag named a function-typed value rather than a declared element, so the
    /// element is a call of that value with arguments bound by name.
    function_value_calls: FxHashMap<ElementId, FunctionValueCall>,
    /// The union that each bare name was looked up in, where it is not a case of it.
    names_that_are_no_case: FxHashMap<ExprId, UnionType>,
    /// The visible binding each environment read and override resolved to, keyed by the read's
    /// expression and, for an override, by its value expression.
    environment_bindings: FxHashMap<ExprId, Name>,
    /// The binding each override resolved to, by the override's value expression. Kept apart
    /// from the reads' bindings, since an override's value may itself be a read of another value.
    override_bindings: FxHashMap<ExprId, Name>,
    /// What each `with` does, decided by its left side's type, for the rewrite after checking.
    with_sites: FxHashMap<ExprId, WithSite>,
    /// The type each use site bound to each of its target's type parameters, by element.
    ///
    /// Nothing in analysis reads this back; it is kept in the analysis result so that carrying
    /// use-site arguments into generated output later is an additive change below the checker.
    resolved_type_arguments: FxHashMap<ElementId, Vec<(Name, Type)>>,
    /// The `for` expressions whose iterable is a range rather than a list.
    ///
    /// <para>The two iterate differently below the checker — NX IR encodes a range loop as its own
    /// node — and only the checker knows which is which, because the interpreter and the builder
    /// see the iterable after the range expression has become an ordinary record
    /// construction.</para>
    range_for_expressions: FxHashSet<ExprId>,
    /// The key of every `for` loop that has one, written or taken from its item type.
    loop_keys: FxHashMap<ExprId, LoopKey>,
    /// What each number with a unit resolved to.
    unit_literals: FxHashMap<ExprId, UnitLiteral>,
    /// The number type with units that each value written where one is expected has to fit.
    unit_sites: FxHashMap<ExprId, Type>,
    /// The numbers with a unit that were reported to mean nothing where they are written.
    rejected_unit_literals: FxHashSet<ExprId>,
    /// The percentages read as hundredths: those that scale a number, and those a type says so of.
    fraction_percentages: FxHashSet<ExprId>,
    /// The numbers written without a unit where the type expected needs one.
    unsuffixed_numbers: FxHashMap<ExprId, units::UnsuffixedNumber>,
    /// The values written at the number of a union case that lists `%`, with what one is there.
    percent_case_values: FxHashMap<ExprId, Decimal>,
    /// What one `%` is, while the units being resolved are of one of [`Self::percent_case_values`].
    case_percent: Option<Decimal>,
    /// What each construction by position became, and the calls that are one.
    constructions: FxHashMap<ExprId, ConstructionState>,
    /// The errors of calls whose function has the name of a case.
    call_errors: CallErrors,
    /// The binding being checked, for messages about the value written there.
    binding_place: Option<BindingPlace>,
    /// The matches that leave a value unmatched without an `else`, so that they also give the empty
    /// value. A site that gives an arm its type types the match again.
    uncovered_matches: FxHashSet<ExprId>,
    /// The values that were read as the implicit case of the union expected of them.
    implicit_cases: FxHashMap<ExprId, ImplicitCase>,
    /// The values of unknown type at a union with an implicit case, and that union's name.
    unknown_implicit_values: FxHashMap<ExprId, String>,
    /// The operands of spreads whose type is not known, and what to report for each.
    unknown_spreads: FxHashMap<ExprId, String>,
    /// The component or element function being checked, while it has `props`.
    props_scope: Option<PropsScope>,
    /// Each `props.name`, and the prop it reads.
    props_reads: FxHashMap<ExprId, Name>,
    /// Each use of `props` as a whole value, and the props it holds with their types.
    props_values: FxHashMap<ExprId, Vec<(Name, Type)>>,
    /// Each spread that was inferred, by its operand.
    spread_operands: FxHashMap<ExprId, SpreadOperand>,
    /// The reads of spread fields that the rewrite after checking makes.
    spread_reads: SpreadReads,
    /// What each spread sets, by its operand.
    spread_sites: FxHashMap<ExprId, SpreadSite>,
    /// The `for` loops with an index whose body is being checked, innermost last.
    ///
    /// Read when a type error is reported, to say which name is the item and which the index
    /// when the error reads like the two were swapped.
    indexed_loops: Vec<IndexedLoop>,
    /// The paths a presence test has narrowed, innermost last: `b.author` read as `Person` inside
    /// `if b.author? { … }`.
    ///
    /// <para>An entry is pushed when a branch is entered under a narrowing condition and popped
    /// when the branch is left, so nothing escapes its branch. Values are immutable, so nothing in
    /// the branch invalidates an entry. A path is an identifier followed by member names.</para>
    narrowings: Vec<Narrowing>,
    /// Where a diagnostic about a type *reference* is reported.
    ///
    /// <para>A `TypeRef` carries no span of its own, so a problem with one — an applied type that
    /// omits an argument, a generic record's name written bare — is reported at the nearest
    /// construct that does have one, which is the annotation or field that wrote it. Callers that
    /// know the construct set it around the conversion.</para>
    type_ref_span: TextSpan,
}

/// A path a presence test or a match arm has narrowed, and the binding it narrowed.
struct Narrowing {
    path: Vec<Name>,
    ty: Type,
    /// The depth of the scope the path's root identifier resolved in when the narrowing was
    /// pushed. A binding of the same name in an inner scope shadows the narrowed one, so the
    /// narrowing applies only while the root still resolves at this depth.
    root_depth: Option<usize>,
}

/// The declaration without a type that a visible name reaches.
#[derive(Clone)]
struct UntypedName {
    origin: DeclaringOrigin,
    /// Whether it is a function, whose result type is the one inferred.
    is_function: bool,
}

/// The names an indexed `for` binds, and where its body uses them.
struct IndexedLoop {
    item: Name,
    index: Name,
    item_ty: Type,
    /// The depth of the scope the loop binds its names in.
    scope_depth: usize,
    item_uses: Vec<TextSpan>,
    index_uses: Vec<TextSpan>,
}

impl<'a> InferenceContext<'a> {
    /// Creates a new inference context for a module.
    pub fn new(module: &'a PreparedModule) -> Self {
        Self::with_file_name(module, "")
    }

    /// Creates a new inference context for a module with a diagnostic file name.
    ///
    /// <para>It knows every type that is written. The declarations without one are unknown until
    /// [`Self::infer_declaration`] or [`Self::bind_inferred`] gives them theirs, and nothing is
    /// checked before [`Self::check`].</para>
    pub fn with_file_name(module: &'a PreparedModule, file_name: impl Into<String>) -> Self {
        let mut ctx = Self {
            module,
            file_name: file_name.into(),
            env: TypeEnvironment::new(),
            diagnostics: Vec::new(),
            untyped_names: FxHashMap::default(),
            untyped_tags: FxHashMap::default(),
            function_results: FxHashMap::default(),
            type_aliases: FxHashMap::default(),
            foreign_union_defs: FxHashMap::default(),
            foreign_alias_stack: FxHashSet::default(),
            cyclic_alias_origins: FxHashSet::default(),
            foreign_alias_depth: 0,
            type_name_ordinals: FxHashMap::default(),
            union_defs: FxHashMap::default(),
            record_origins: FxHashMap::default(),
            component_origins: FxHashMap::default(),
            bare_names: FxHashMap::default(),
            resolved_contextual_names: FxHashMap::default(),
            converted_literals: FxHashMap::default(),
            folded_constants: FxHashMap::default(),
            string_conversions: StringConversions::default(),
            widened_joins: FxHashMap::default(),
            constraint_checks: FxHashMap::default(),
            lifted_joins: FxHashSet::default(),
            resolved_type_aliases: FxHashMap::default(),
            local_type_alias_spans: FxHashMap::default(),
            type_parameter_scope: FxHashMap::default(),
            visualizer_target: None,
            visualizer_targets: FxHashMap::default(),
            current_component: None,
            type_ref_span: TextSpan::new(0.into(), 0.into()),
            consumed_type_arguments: FxHashSet::default(),
            function_value_calls: FxHashMap::default(),
            names_that_are_no_case: FxHashMap::default(),
            environment_bindings: FxHashMap::default(),
            override_bindings: FxHashMap::default(),
            with_sites: FxHashMap::default(),
            resolved_type_arguments: FxHashMap::default(),
            range_for_expressions: FxHashSet::default(),
            loop_keys: FxHashMap::default(),
            unit_literals: FxHashMap::default(),
            unit_sites: FxHashMap::default(),
            rejected_unit_literals: FxHashSet::default(),
            fraction_percentages: FxHashSet::default(),
            unsuffixed_numbers: FxHashMap::default(),
            percent_case_values: FxHashMap::default(),
            case_percent: None,
            constructions: FxHashMap::default(),
            call_errors: CallErrors::default(),
            binding_place: None,
            uncovered_matches: FxHashSet::default(),
            implicit_cases: FxHashMap::default(),
            unknown_implicit_values: FxHashMap::default(),
            unknown_spreads: FxHashMap::default(),
            props_scope: None,
            props_reads: FxHashMap::default(),
            props_values: FxHashMap::default(),
            spread_operands: FxHashMap::default(),
            spread_reads: SpreadReads::default(),
            spread_sites: FxHashMap::default(),
            indexed_loops: Vec::new(),
            narrowings: Vec::new(),
        };
        ctx.register_type_definitions();
        // Aliases before anything that can resolve one, so a target that nests a sequence is
        // reported at the alias itself rather than at whichever signature, binding or field
        // happens to reach it first.
        ctx.validate_local_type_aliases();
        ctx.register_function_signatures();
        ctx.register_values();
        ctx
    }

    /// Checks everything in the module but the declarations without a type, whose types
    /// [`Self::infer_declaration`] finds and [`Self::bind_inferred`] has bound.
    pub fn check(&mut self) {
        let module = self.module.raw_module();
        for item in module.items() {
            if let Item::Value(value) = item {
                self.check_annotated_value(value);
            }
        }
        self.validate_local_record_defaults();
        self.validate_local_union_defaults();
        self.validate_local_record_keys();
        self.validate_units_clauses();
        self.validate_implicit_cases();
        self.validate_positional_bases();
        for item in module.items() {
            match item {
                Item::Function(function) if function.return_type.is_some() => {
                    self.infer_function(function);
                }
                Item::Component(component) => self.infer_component(component),
                _ => {}
            }
        }
        for visualizer in module.visualizers() {
            self.infer_visualizer(visualizer);
        }
        self.infer_module_provides(module.provides());
    }

    /// Infers one declaration of this module that writes no type, and returns the type of the
    /// value, or the function's result type. The ones it reads must be bound already.
    pub(crate) fn infer_declaration(&mut self, definition: nx_hir::LocalDefinitionId) -> Type {
        match self.module.raw_module().item_by_definition(definition) {
            Some(Item::Value(value)) => self.infer_untyped_value(value),
            Some(Item::Function(function)) => self.infer_function(function),
            _ => unreachable!("only a value or a function has an inferred type"),
        }
    }

    /// Binds each visible name of a declaration without a type to the type `inferred` has for it,
    /// or as unknown where it has none.
    pub(crate) fn bind_inferred(&mut self, inferred: &InferredTypes<'_>) {
        let names: FxHashSet<Name> = self
            .untyped_names
            .keys()
            .chain(self.untyped_tags.keys())
            .cloned()
            .collect();
        for name in &names {
            self.bind_inferred_name(name, inferred);
        }
    }

    /// As [`Self::bind_inferred`], for one name. A name whose type is written is left alone.
    pub(crate) fn bind_inferred_name(&mut self, name: &Name, inferred: &InferredTypes<'_>) {
        if let Some(origin) = self.untyped_tags.get(name).cloned() {
            let ty = self.inferred_type(&origin, inferred);
            self.function_results.insert(origin, ty);
        }
        let Some(untyped) = self.untyped_names.get(name).cloned() else {
            return;
        };
        let ty = self.inferred_type(&untyped.origin, inferred);
        let ty = match self.env.lookup(name) {
            Some(Type::Function { params, .. }) if untyped.is_function => {
                let signature = Type::function(params.clone(), ty.clone());
                self.function_results.insert(untyped.origin, ty);
                signature
            }
            _ => ty,
        };
        self.env.bind(name.clone(), ty);
    }

    /// The type `inferred` has for the declaration at `origin`, as this module has it.
    fn inferred_type(&mut self, origin: &DeclaringOrigin, inferred: &InferredTypes<'_>) -> Type {
        match inferred.get(origin) {
            Some(ty) if origin.module_identity() == self.module.module_identity() => ty.clone(),
            Some(ty) => self.adopt_type(ty),
            None => Type::Error,
        }
    }

    /// Adds a diagnostic found outside inference.
    pub(crate) fn report(&mut self, diagnostic: Diagnostic) {
        self.diagnostics.push(diagnostic);
    }

    /// A type inferred in another module, as this one has it: every declaration it names can be
    /// looked up here by its origin, and shows the name that a written reference to it would.
    fn adopt_type(&mut self, ty: &Type) -> Type {
        ty.map_declarations(&mut |name, origin| {
            let Some(item) = self
                .module
                .item_at(origin.module_identity(), origin.definition_id())
                .cloned()
            else {
                return name.clone();
            };
            let name = &Name::new(crate::ty::public_type_name(name));
            match self.foreign_nominal_type(name, &item, origin.clone()) {
                Some(Type::Union(union)) => union.name.clone(),
                Some(Type::Named(named)) => named.name.clone(),
                _ => name.clone(),
            }
        })
    }

    fn flattened_expr_name(&self, expr_id: ExprId) -> Option<Name> {
        match self.expr(expr_id) {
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

    /// The path an expression spells — an identifier followed by member names, written with `.`
    /// or `?.` — or `None` for any other expression.
    fn expr_path(&self, expr_id: ExprId) -> Option<Vec<Name>> {
        match self.expr(expr_id) {
            ast::Expr::Ident(name) => Some(vec![name.clone()]),
            ast::Expr::Member { base, member, .. }
            | ast::Expr::OptionalMember { base, member, .. } => {
                let mut path = self.expr_path(*base)?;
                path.push(member.clone());
                Some(path)
            }
            _ => None,
        }
    }

    /// The type a presence test has narrowed `path` to, innermost narrowing first.
    fn narrowed_type(&self, path: &[Name]) -> Option<Type> {
        let root_depth = self.env.binding_depth(path.first()?);
        self.narrowings
            .iter()
            .rev()
            .find(|narrowing| narrowing.path == path && narrowing.root_depth == root_depth)
            .map(|narrowing| narrowing.ty.clone())
    }

    /// Puts `narrowings` in force, returning the depth to pass to `pop_narrowings` when the
    /// branch they apply to is left.
    fn push_narrowings(&mut self, narrowings: Vec<(Vec<Name>, Type)>) -> usize {
        let depth = self.narrowings.len();
        for (path, ty) in narrowings {
            let root_depth = path.first().and_then(|root| self.env.binding_depth(root));
            self.narrowings.push(Narrowing {
                path,
                ty,
                root_depth,
            });
        }
        depth
    }

    /// Removes the narrowings pushed since `push_narrowings` returned `depth`.
    fn pop_narrowings(&mut self, depth: usize) {
        self.narrowings.truncate(depth);
    }

    /// `ty`, unless the expression is a path a presence test has narrowed, in which case the
    /// narrowed type wins.
    fn narrowed_or(&self, expr_id: ExprId, ty: Type) -> Type {
        match self
            .expr_path(expr_id)
            .and_then(|path| self.narrowed_type(&path))
        {
            Some(narrowed) if !ty.is_error() => narrowed,
            _ => ty,
        }
    }

    /// Infers `expr` with `narrowings` in force, and removes them afterwards.
    ///
    /// <para>The expression is a branch, so a number with a unit in it stays pending.</para>
    fn infer_under_narrowings(&mut self, narrowings: Vec<(Vec<Name>, Type)>, expr: ExprId) -> Type {
        let depth = self.push_narrowings(narrowings);
        let ty = self.infer_for_site(expr);
        self.pop_narrowings(depth);
        ty
    }

    /// True when two values whose occurrences differ can still be compared for equality: every
    /// value compares as a sequence, so `int?` and `int+` compare item by item. The item types
    /// must be comparable as exactly-one values are, and the empty type compares with anything.
    fn items_comparable(&mut self, lhs_ty: &Type, rhs_ty: &Type) -> bool {
        let (lhs_item, rhs_item) = (lhs_ty.item().clone(), rhs_ty.item().clone());
        if lhs_item == Type::never() || rhs_item == Type::never() {
            return true;
        }
        match (&lhs_item, &rhs_item) {
            (Type::Primitive(a), Type::Primitive(b)) if a.is_numeric() && b.is_numeric() => {
                Primitive::numeric_promotion(*a, *b).is_some()
            }
            (Type::UnionCase(lhs_case), Type::UnionCase(rhs_case)) => {
                lhs_case.shares_union_with(rhs_case)
            }
            // Function values compare by the declaration they name, whatever type either side
            // was declared at: one function can satisfy two function types neither of which
            // satisfies the other.
            _ if lhs_item.is_function_like() && rhs_item.is_function_like() => true,
            _ => {
                self.type_satisfies_expected(&lhs_item, &rhs_item)
                    || self.type_satisfies_expected(&rhs_item, &lhs_item)
            }
        }
    }

    /// The narrowings a condition establishes in the branch it proves (`when` is `true`) or
    /// refutes (`when` is `false`).
    ///
    /// <para>Four forms narrow and nothing else does: `p?` narrows `p` where it is true; `!c`
    /// swaps the branches of `c`; `a && b` narrows by both operands where it is true; and a
    /// tested chain `a?.b?` narrows every receiver along it, since the chain can only hold a value
    /// when each step did. A disjunction narrows nothing in either branch, and a call, a `for`
    /// body or a `let` binding of a test result narrows nothing at all. The types are read from
    /// the condition's own inference, which ran before this.</para>
    fn condition_narrowings(&self, condition: ExprId, when: bool) -> Vec<(Vec<Name>, Type)> {
        let mut narrowings = Vec::new();
        match self.expr(condition) {
            ast::Expr::Exists { operand, .. } if when => {
                self.presence_narrowings(*operand, &mut narrowings);
            }
            ast::Expr::UnaryOp {
                op: ast::UnOp::Not,
                expr,
                ..
            } => return self.condition_narrowings(*expr, !when),
            ast::Expr::BinaryOp {
                lhs,
                op: ast::BinOp::And,
                rhs,
                ..
            } if when => {
                narrowings.extend(self.condition_narrowings(*lhs, true));
                narrowings.extend(self.condition_narrowings(*rhs, true));
            }
            _ => {}
        }
        narrowings
    }

    /// The narrowings a presence test of `operand` establishes: the operand's own path, and the
    /// receiver of every `?.` step along it, each read with zero removed.
    fn presence_narrowings(&self, operand: ExprId, narrowings: &mut Vec<(Vec<Name>, Type)>) {
        if let ast::Expr::OptionalMember { base, .. } = self.expr(operand) {
            self.presence_narrowings(*base, narrowings);
        }
        let Some(path) = self.expr_path(operand) else {
            return;
        };
        let Some(ty) = self.env.get_expr_type(operand) else {
            return;
        };
        if ty.is_error() || !ty.admits_zero() {
            return;
        }
        let narrowed = ty.with_occurrence(ty.occurrence().without_zero());
        narrowings.push((path, narrowed));
    }

    /// Infers the type of an expression written where nothing is expected of its type: a number
    /// with a unit there is an error.
    pub fn infer_expr(&mut self, expr_id: ExprId) -> Type {
        match self.infer_for_site(expr_id) {
            Type::PendingUnits => self.resolve_units(expr_id, &UnitSite::Untyped),
            ty => ty,
        }
    }

    /// Infers the type of an expression whose binding site may supply a type.
    ///
    /// <para>The type is [`Type::PendingUnits`] when that type reaches a number with a unit in the
    /// expression, and the caller then settles it, with [`Self::check_typed_binding_for`] or
    /// [`Self::settled_at`]. Every other caller wants [`Self::infer_expr`].</para>
    fn infer_for_site(&mut self, expr_id: ExprId) -> Type {
        if self.spread_read(expr_id).is_some() {
            return self.recorded_type(expr_id);
        }
        let expr = self.expr(expr_id);

        let ty = match expr {
            // Literals have known types
            ast::Expr::Literal(lit) => self.infer_literal(lit),
            ast::Expr::SuffixedLiteral { .. } => self.infer_suffixed_literal(expr_id),
            ast::Expr::Construct { args, .. } => self.infer_construct(expr_id, args),
            // A numeric pattern is typed by the match that holds it, against the scrutinee.
            ast::Expr::NumericPattern { .. } => Type::Error,
            // A check is inserted after analysis; a re-inference reads it as its interval.
            ast::Expr::ConstraintCheck {
                expr,
                base,
                interval,
                ..
            } => {
                let (expr, base, interval) = (*expr, *base, *interval);
                let operand = self.infer_expr(expr);
                let item = Type::constrained(Primitive::from_hir_type(base), interval);
                Type::seq(item, operand.occurrence())
            }
            ast::Expr::StandardColor { args, result, .. } => {
                for arg in args {
                    self.infer_expr(*arg);
                }
                self.type_from_type_ref_in(None, result)
            }
            ast::Expr::StandardMath { op, args } => {
                debug_assert_eq!(op.arity(), args.len());
                for arg in args {
                    self.infer_expr(*arg);
                }
                Type::float64()
            }

            // A bare name has no context-free type. It carries its own name forward as a pending
            // marker and is resolved at the binding site, which is the only place that knows the
            // expected type.
            ast::Expr::ContextualName { name, .. } => Type::ContextualName(name.clone()),

            // Already resolved, and typed by the union it names rather than by anything visible
            // here. Re-inference reaches this only when a caller types an expression twice.
            ast::Expr::ResolvedUnionCase {
                union,
                case,
                module_identity,
                definition_id,
                ..
            } => Type::union_case_type(
                union.clone(),
                case.clone(),
                Some(DeclaringOrigin::new(module_identity, *definition_id)),
            ),

            // `env.name`: the declared type of the environment value it resolves to.
            ast::Expr::EnvRead { name, span, .. } => {
                let (name, span) = (name.clone(), *span);
                match self.resolve_environment_value(&name, span) {
                    Some((binding, ty)) => {
                        self.environment_bindings.insert(expr_id, binding);
                        ty
                    }
                    None => Type::Error,
                }
            }

            // The overrides are checked where they are written, and the block is its body.
            ast::Expr::Provide {
                overrides,
                bundle,
                body,
                ..
            } => {
                let (overrides, bundle, body) = (overrides.clone(), *bundle, *body);
                self.check_environment_overrides(&overrides);
                if let Some(bundle) = bundle {
                    let actual = self.infer_expr(bundle);
                    let span = self.expr_span(bundle);
                    self.check_environment_bundle(&actual, span);
                }
                self.infer_for_site(body)
            }

            // A bundle: each entry is checked as an override, a record value also taking its
            // update record, and the bundle is an `env.Update`. Its bases are bundles too.
            ast::Expr::EnvUpdate {
                bases, overrides, ..
            } => {
                let (bases, overrides) = (bases.clone(), overrides.clone());
                for base in bases {
                    let actual = self.infer_expr(base);
                    let span = self.expr_span(base);
                    self.check_environment_bundle(&actual, span);
                }
                self.check_environment_duplicates(&overrides);
                for provided in &overrides {
                    self.check_environment_entry(provided, true);
                }
                Type::named(nx_hir::ENVIRONMENT_UPDATE_TYPE)
            }

            // `left with right`: typed by the left side, which decides what the `with` does.
            ast::Expr::With { left, right, span } => {
                let (left, right, span) = (*left, right.clone(), *span);
                self.infer_with(expr_id, left, &right, span)
            }

            // Identifiers look up in environment, then in the narrowings in force.
            ast::Expr::Ident(name) => {
                if let Some(ty) = self.infer_bare_name(expr_id) {
                    ty
                } else {
                    self.record_loop_name_use(expr_id, name);
                    self.record_prop_name_use(name);
                    let ty = match self.env.lookup(name) {
                        Some(ty) => ty.clone(),
                        None => Type::Error,
                    };
                    if self.is_props_value(expr_id) {
                        self.record_props_value_use(expr_id, &ty);
                    }
                    self.narrowed_or(expr_id, ty)
                }
            }

            // Binary operations
            ast::Expr::BinaryOp { lhs, op, rhs, span } => {
                self.infer_binop(expr_id, *op, *lhs, *rhs, *span)
            }

            // A range expression means the prelude's `Range`, and nothing else.
            ast::Expr::Range {
                start,
                end,
                inclusive,
                span,
            } => self.infer_range(*start, *end, *inclusive, *span),

            // Only reached by re-inference: both are produced by the rewrite that runs after
            // analysis, from decisions this checker made.
            ast::Expr::Concat { .. } | ast::Expr::ToText { .. } => Type::string(),
            ast::Expr::Widen { expr, ty, .. } => {
                let inner = self.infer_expr(*expr);
                widened_type(&inner, *ty)
            }

            // Unary operations
            ast::Expr::UnaryOp { op, expr, span } => {
                let (op, operand, span) = (*op, *expr, *span);
                match self.infer_for_site(operand) {
                    Type::PendingUnits if op == ast::UnOp::Neg => Type::PendingUnits,
                    Type::PendingUnits => {
                        let ty = self.resolve_units(operand, &UnitSite::Untyped);
                        self.infer_unop(op, &ty, span)
                    }
                    ty => self.infer_unop(op, &ty.unconstrained(), span),
                }
            }

            // Function calls
            ast::Expr::Call { func, args, span } => {
                // An intrinsic resolves before anything in scope, so the callee is never looked
                // up: a parameter or local named `merge` is invisible at a call.
                if let Some(intrinsic) = self.intrinsic_callee(*func) {
                    let before = self.diagnostics.len();
                    let ty = self.infer_intrinsic_call(intrinsic, args, *span);
                    self.record_call_error(expr_id, before);
                    ty
                } else if let Some(ty) = self.infer_construction_call(expr_id, *func, args, *span) {
                    ty
                } else {
                    self.infer_function_call(expr_id, *func, args, *span)
                }
            }

            // If expressions
            ast::Expr::If {
                condition,
                then_branch,
                else_branch,
                span,
            } => {
                let cond_ty = self.infer_expr(*condition);

                // Condition must be boolean
                if !cond_ty.is_compatible_with(&Type::boolean()) && !cond_ty.is_error() {
                    self.error(
                        "type-mismatch",
                        format!("If condition must be boolean, found {}", cond_ty),
                        *span,
                    );
                }

                // A presence test in the condition narrows the tested path in the branch it
                // proves: `p?` in the `then`, `!p?` in the `else`.
                let then_narrowings = self.condition_narrowings(*condition, true);
                self.infer_under_narrowings(then_narrowings, *then_branch);

                let mut branches = vec![*then_branch];
                if let Some(else_id) = else_branch {
                    let else_narrowings = self.condition_narrowings(*condition, false);
                    self.infer_under_narrowings(else_narrowings, *else_id);
                    branches.push(*else_id);
                }
                if self.any_pending(&branches) {
                    Type::PendingUnits
                } else {
                    self.type_if(*then_branch, *else_branch)
                }
            }

            ast::Expr::Match {
                scrutinee,
                arms,
                else_branch,
                span,
            } => self.infer_match_expr(expr_id, *scrutinee, arms, *else_branch, *span),

            // Braced values
            ast::Expr::Array { elements, span } => {
                if elements.is_empty() {
                    // `{}` is the empty value, and its type is the empty type: the bottom item
                    // type under `?`. That is its type outright, not a placeholder for one the
                    // site has yet to supply: `never` is below every item type and `?` below `*`,
                    // so the one value is usable at every `?` and `*` site without anything
                    // having to be resolved later.
                    Type::empty()
                } else if elements.len() == 1 {
                    // A single item is itself: `{x}` is `x`.
                    self.infer_for_site(elements[0])
                } else {
                    for element in elements {
                        self.infer_for_site(*element);
                    }
                    self.report_separated_values(elements);
                    if self.any_pending(elements) {
                        Type::PendingUnits
                    } else {
                        self.type_array(elements, *span)
                    }
                }
            }

            // Index operation
            ast::Expr::Index { base, index, span } => {
                let base_ty = self.infer_expr(*base);
                let index_ty = self.infer_expr(*index);

                // Index must be an integer of any width
                if !index_ty.is_compatible_with(&Type::int()) && !index_ty.is_error() {
                    self.error(
                        "type-mismatch",
                        format!("Index must be an integer, found {}", index_ty),
                        *span,
                    );
                }

                // Base must be a sequence
                match base_ty {
                    Type::Seq { item, .. } => *item,
                    Type::Error => Type::Error,
                    _ => {
                        self.error(
                            "type-mismatch",
                            format!("Cannot index into {}, which is not a sequence", base_ty),
                            *span,
                        );
                        Type::Error
                    }
                }
            }

            // Member access
            ast::Expr::Member { base, member, span } => {
                let ty = if let Some(ty) = self.infer_props_member(expr_id, *base, member, *span) {
                    ty
                } else if let Some(name) = self.flattened_expr_name(expr_id) {
                    if let Some(ty) = self.env.lookup(&name) {
                        ty.clone()
                    } else if self.report_unresolved_property_reference(&name, *span) {
                        Type::Error
                    } else if let Some((entry, case)) = {
                        self.resolve_union_case_alias(&name);
                        self.union_case_from_qualified_name(&name)
                    } {
                        let union_name = entry.def.name.clone();
                        let case_name = case.name.clone();
                        let is_fieldless = case.fields.is_empty();
                        let case_ty = entry.case_type(case_name.clone());
                        if is_fieldless {
                            case_ty
                        } else {
                            let message = if case.positional {
                                format!(
                                    "Union case '{union_name}.{case_name}' takes values; write \
                                     `{name}(...)`"
                                )
                            } else {
                                format!(
                                    "Union case '{union_name}.{case_name}' requires element-style \
                                     payload construction"
                                )
                            };
                            self.error("payload-union-case-requires-constructor", message, *span);
                            Type::Error
                        }
                    } else if let Some(union_info) = self.union_info_for_expr(*base) {
                        self.union_case_by_member(&union_info, member, *span)
                    } else {
                        let base_ty = self.infer_expr(*base);
                        self.infer_member_access(*base, &base_ty, member, *span)
                    }
                } else if let Some(union_info) = self.union_info_for_expr(*base) {
                    self.union_case_by_member(&union_info, member, *span)
                } else {
                    let base_ty = self.infer_expr(*base);
                    self.infer_member_access(*base, &base_ty, member, *span)
                };
                self.narrowed_or(expr_id, ty)
            }

            // `x?.m`: a step through a receiver that may be empty.
            ast::Expr::OptionalMember { base, member, span } => {
                let base_ty = self.infer_expr(*base);
                let ty = self.infer_optional_member_access(&base_ty, member, *span);
                self.narrowed_or(expr_id, ty)
            }

            // `x?`: true when `x` holds an item. The operand must be able to be empty, or the
            // test is always true and is reported as such.
            ast::Expr::Exists { operand, span } => {
                let operand_ty = self.infer_expr(*operand);
                if !operand_ty.is_error() && !operand_ty.admits_zero() {
                    self.warn(
                        "presence-test-always-true",
                        format!(
                            "A value of type {} is always present, so the `?` test is always true",
                            operand_ty
                        ),
                        *span,
                    );
                }
                Type::boolean()
            }

            ast::Expr::Coalesce { left, right, span } => {
                self.infer_for_site(*left);
                self.infer_for_site(*right);
                if self.any_pending(&[*left, *right]) {
                    Type::PendingUnits
                } else {
                    self.type_coalesce(*left, *right, *span)
                }
            }

            ast::Expr::Element { element, span } => {
                let element_ref = self.module.raw_module().element(*element).clone();
                self.infer_element_expression(*element, &element_ref, *span)
            }

            ast::Expr::RecordLiteral {
                record,
                properties,
                span,
                ..
            } => self.infer_record_literal(record, properties, *span),
            ast::Expr::ActionHandler {
                action_name,
                action_module_identity,
                owner,
                body,
                ..
            } => self.infer_action_handler(
                action_name,
                action_module_identity.as_deref(),
                owner.as_ref(),
                *body,
            ),

            // Block expressions
            ast::Expr::Block { stmts: _, expr, .. } => {
                // TODO: Process statements
                if let Some(expr_id) = expr {
                    self.infer_for_site(*expr_id)
                } else {
                    // Unreachable from source: lowering builds no `Block`, so a block with no
                    // trailing expression exists only in hand-written HIR. The bottom type is the
                    // honest answer for an expression that produces no value, and it keeps every
                    // inferred type one an author could be shown.
                    Type::never()
                }
            }

            // For loop expressions
            ast::Expr::For {
                item,
                index,
                iterable,
                key,
                body,
                ..
            } => {
                // Infer iterable type: a sequence or an optional, or a range of an integer type.
                let iterable_ty = self.infer_expr(*iterable);
                let (item_ty, iterated_occ) = match iterable_ty.clone() {
                    Type::Seq { item, occ } => (*item, occ),
                    Type::Error => (Type::Error, Occurrence::ZERO_OR_MORE),
                    // An optional range is not accepted, exactly as an optional sequence is
                    // iterated as what it holds: `prelude_range_argument` matches the type as it
                    // stands. A range may be empty, so it iterates zero or more times.
                    other => match self.prelude_range_argument(&other) {
                        // A range of an integer type counts; the item is an integer of that type
                        // and the index, as for a sequence, an `int`.
                        Some(bound) if Self::is_integral(&bound) => {
                            self.range_for_expressions.insert(expr_id);
                            (bound, Occurrence::ZERO_OR_MORE)
                        }
                        // Any other range is rejected rather than given a guessed step.
                        Some(_) => {
                            self.error(
                                "range-not-iterable",
                                format!(
                                    "A for iterable must be a sequence or a range of an integer \
                                     type, found {other}: only a range of an integer type iterates"
                                ),
                                expr.span(),
                            );
                            (Type::Error, Occurrence::ZERO_OR_MORE)
                        }
                        None => {
                            self.error(
                                "type-mismatch",
                                format!(
                                    "For iterable must be a sequence or an optional value, found {}",
                                    other
                                ),
                                expr.span(),
                            );
                            (Type::Error, Occurrence::ZERO_OR_MORE)
                        }
                    },
                };

                // A loop that writes no key takes its item type's, aliases resolved and type
                // arguments ignored.
                let default_key = match key {
                    Some(_) => None,
                    None => self.default_loop_key(&item_ty),
                };
                self.env.push_scope();
                self.env.bind(item.clone(), item_ty.clone());
                if let Some(index_name) = index {
                    self.env.bind(index_name.clone(), Type::int());
                    self.indexed_loops.push(IndexedLoop {
                        item: item.clone(),
                        index: index_name.clone(),
                        item_ty,
                        scope_depth: self.env.scope_depth(),
                        item_uses: Vec::new(),
                        index_uses: Vec::new(),
                    });
                }
                self.infer_for_site(*body);
                // The key is typed with the item and index in scope, after the body, and does
                // not change the loop's type.
                let loop_key = match key {
                    Some(key) => {
                        self.check_for_key(*key);
                        Some(LoopKey::Written(*key))
                    }
                    None => default_key.map(LoopKey::Fields),
                };
                self.record_loop_key(expr_id, loop_key);
                if index.is_some() {
                    self.indexed_loops.pop();
                }
                self.env.pop_scope();

                if self.any_pending(&[*body]) {
                    Type::PendingUnits
                } else {
                    self.type_for(iterated_occ, *body)
                }
            }

            // Let expressions (used for match lowering)
            ast::Expr::Let {
                name, value, body, ..
            } => {
                // Infer the type of the value
                let value_ty = self.infer_expr(*value);

                // Create a new scope for the let binding
                self.env.push_scope();

                // Bind the name to the value type in this scope
                self.env.bind(name.clone(), value_ty);

                // Infer the body with the binding in scope
                let body_ty = self.infer_for_site(*body);

                // Pop the scope to remove the binding
                self.env.pop_scope();

                body_ty
            }

            // Error expressions
            ast::Expr::Error(_) => Type::Error,
        };

        // Record the inferred type
        self.env.set_expr_type(expr_id, ty.clone());
        ty
    }

    /// The type of an `if` from the types of its branches.
    fn type_if(&mut self, then_branch: ExprId, else_branch: Option<ExprId>) -> Type {
        // A missing `else` is an `else { }`. Joining with the empty value is the whole of the
        // rule: the join takes the least upper bound of the occurrences, so a branch producing `T`
        // gives `T?` and one producing `T+` gives `T*` -- including a branch that is itself a
        // conditional with no `else`, which is why nesting needs nothing of its own. Only branches
        // that exist can be widened.
        let then_ty = self.recorded_type(then_branch);
        let mut members = vec![(then_branch, then_ty.clone())];
        let else_ty = match else_branch {
            Some(else_branch) => {
                let else_ty = self.recorded_type(else_branch);
                members.push((else_branch, else_ty.clone()));
                else_ty
            }
            None => Type::empty(),
        };
        let joined = self.common_supertype(&then_ty, &else_ty);
        self.record_join_lifts(&members, &joined);
        self.record_join_widenings(&members, &joined);
        joined
    }

    /// The type of a braced list from the types of its items.
    ///
    /// <para>Items splice: each contributes its item type and its occurrence, and the occurrences
    /// add -- two items that may each be present may be two, and the collection is at least one
    /// when any item is. The join is over item types, and so is the widening that follows it: what
    /// `{ns 1.5}` has to widen to `float64` is the `int` inside `ns`, not `ns` itself. The
    /// widening is still recorded against the item, because the item is what a widening wraps --
    /// and wrapping a sequence widens it element by element.</para>
    fn type_array(&mut self, elements: &[ExprId], span: TextSpan) -> Type {
        if let [only] = elements {
            return self.recorded_type(*only);
        }
        let contributions: Vec<_> = elements
            .iter()
            .map(|element| self.item_contribution_of(*element))
            .collect();
        let item_types: Vec<_> = contributions.iter().map(|(ty, _)| ty.clone()).collect();
        let item_ty = self.common_sequence_item_type(&item_types, span);
        let occ = Self::summed_occurrence(contributions.iter().map(|(_, occ)| *occ));
        let members = elements.iter().copied().zip(item_types).collect::<Vec<_>>();
        self.record_join_widenings(&members, &item_ty);
        Type::seq(item_ty, occ)
    }

    /// The type of `x ?? y`, which is `x` when it holds an item and `y` otherwise: what `x` admits
    /// with zero removed, joined with what `y` admits.
    fn type_coalesce(&mut self, left: ExprId, right: ExprId, span: TextSpan) -> Type {
        let left_ty = self.recorded_type(left);
        let right_ty = self.recorded_type(right);
        if left_ty.is_error() || right_ty.is_error() {
            return Type::Error;
        }
        if !left_ty.admits_zero() {
            self.warn(
                "fallback-never-taken",
                format!(
                    "A value of type {} is always present, so the `??` fallback is never taken",
                    left_ty
                ),
                span,
            );
        }
        self.join_coalesce(left, right)
    }

    /// The type of `x ?? y` from the types of its sides, reporting nothing.
    fn join_coalesce(&mut self, left: ExprId, right: ExprId) -> Type {
        let left_ty = self.recorded_type(left);
        let right_ty = self.recorded_type(right);
        if left_ty.is_error() || right_ty.is_error() {
            return Type::Error;
        }
        let present = left_ty.with_occurrence(left_ty.occurrence().without_zero());
        let joined = self.common_supertype(&present, &right_ty);
        let members = [(left, present), (right, right_ty)];
        self.record_join_lifts(&members, &joined);
        self.record_join_widenings(&members, &joined);
        joined
    }

    /// The type of a `for` from its body's.
    ///
    /// <para>A `for` concatenates what its body yields, so the result's item type is what one
    /// iteration contributes, and its occurrence is the product of the iterated occurrence and the
    /// body's: at least one only when both are, bounded by one only when both are. Over `int+` a
    /// body of `int` yields `int+`, a body that may yield nothing yields `int*`, and over an
    /// optional a body of `string` yields `string?`.</para>
    fn type_for(&self, iterated: Occurrence, body: ExprId) -> Type {
        let (item, occ) = self.item_contribution_of(body);
        Type::seq(item, iterated.product(occ))
    }

    /// Infers all types within a function, binding parameters while visiting the body.
    ///
    /// <para>Returns the function's result type: the declared one, or the body's.</para>
    pub fn infer_function(&mut self, func: &nx_hir::Function) -> Type {
        // Parameters get a scope of their own, so one that shares a name with a top-level binding
        // — a function-typed parameter `Row` beside a declared function `Row` — shadows it for
        // the body and leaves it in place afterwards.
        self.env.push_scope();
        let has_props = func.form == nx_hir::FunctionForm::Element;
        let outer_props = has_props.then(|| self.enter_props_scope(&func.name, Vec::new()));
        // Each annotation is resolved once, here, where the parameter's span says where a
        // problem with it was written; the signature below reuses these types rather than
        // resolving them a second time.
        let mut param_types = Vec::with_capacity(func.params.len());
        for param in &func.params {
            let param_ty = self.property_slot_type(param.span, &param.name, &param.ty);
            // A default is checked before its own parameter is bound, so it sees the parameters
            // declared before it and nothing later.
            if let Some(default) = param.default {
                let actual = self.infer_for_site(default);
                self.check_typed_binding_for(
                    Some(default),
                    &actual,
                    &param_ty,
                    param.span,
                    "parameter-default-type-mismatch",
                    format!("Default value for parameter '{}'", param.name),
                    param.name.as_str(),
                );
            }
            // The body reads an optional parameter at a type that admits zero.
            self.env
                .bind(param.name.clone(), read_type(&param_ty, param.optional));
            param_types.push(self.signature_param(param, param_ty));
        }

        if has_props {
            self.bind_props_value(&[]);
        }
        let body_ty = match func.return_type {
            Some(_) => self.infer_for_site(func.body),
            None => self.infer_expr(func.body),
        };
        if let Some(outer_props) = outer_props {
            self.leave_props_scope(outer_props, None);
        }
        self.env.pop_scope();

        let return_ty = if let Some(ty) = func.return_type.as_ref() {
            let annotation_span = self.annotation_span(func.span);
            let expected = self.type_from_type_ref_at(annotation_span, ty);
            self.check_typed_binding_for(
                Some(func.body),
                &body_ty,
                &expected,
                func.span,
                "return-type-mismatch",
                format!("Return value for function '{}'", func.name),
                "result",
            );
            expected
        } else {
            // The same rule as an unannotated value binding, at the other place a binding's type
            // can be fixed by an empty value. `{}` is a type this function could simply have; it
            // is reported because a signature saying only "nothing in particular" tells a caller
            // nothing, and the annotation is where that gets said.
            if Self::mentions_never(&body_ty) {
                self.error(
                    "empty-value-type-unknown",
                    format!(
                        "Cannot determine the item type of the empty value returned by '{}'; \
                         annotate the return type with the type you mean, as in \
                         'let {}(): string* = {{}}'",
                        func.name, func.name
                    ),
                    func.span,
                );
            }
            body_ty.clone()
        };

        self.env.bind(
            func.name.clone(),
            Type::function(param_types, return_ty.clone()),
        );
        return_ty
    }

    /// How a function's signature has a parameter whose annotation resolved to `ty`.
    ///
    /// <para>A parameter rejected for a type that admits zero stays an error in the body, but the
    /// signature reads it as the fix-it writes it, `b?:T` for `b:T?`, so a call still checks the
    /// argument written for it, as an element's property does.</para>
    fn signature_param(&mut self, param: &nx_hir::Param, ty: Type) -> FunctionParam {
        let (ty, optional) = match ty {
            Type::Error => {
                let declared = self.type_from_type_ref_in_quietly(None, &param.ty);
                if declared.admits_zero() {
                    let marked = if declared.admits_many() {
                        Occurrence::ONE_OR_MORE
                    } else {
                        Occurrence::ONE
                    };
                    (declared.with_occurrence(marked), true)
                } else {
                    (Type::Error, param.optional)
                }
            }
            ty => (ty, param.optional),
        };
        FunctionParam {
            name: param.name.clone(),
            ty,
            is_content: param.is_content,
            optional,
        }
    }

    /// Infers a component's prop and state defaults and its body.
    ///
    /// <para>A component body is markup written against the same binding sites an element in a
    /// function body has, so it is inferred the same way. Props and state are bound by name,
    /// because the body reads them, and they are bound in a pushed scope so a prop cannot outlive
    /// the component that declared it.</para>
    ///
    /// <para>The props bound are the component's *effective* ones, so a prop reached through the
    /// base chain reads at its declared type the way a directly declared one does. Scope building
    /// already resolves an inherited name, so leaving it unbound would not fail the read — it would
    /// make it infer vacuously, which is the one outcome worse than either. Each inherited type is
    /// resolved in the module that declared the field, since that is the module whose names it was
    /// written against.</para>
    ///
    /// <para>Fields are bound in the order both runtimes materialize them — the effective props,
    /// then the state — and each default is checked *before* its own field is bound. That is what
    /// makes a default's environment here the same one it will have when it runs: it sees the
    /// fields materialized before it and nothing else. A name from later in the declaration is
    /// reported as undefined by scope checking, so nothing is silently accepted; it simply is not
    /// this pass's diagnostic to give.</para>
    ///
    /// <para>A defaulted prop is checked against its own declared type, which is also what lets a
    /// contextual literal be written as a default: the default's binding site is the declaration
    /// itself.</para>
    pub fn infer_component(&mut self, component: &nx_hir::Component) {
        self.env.push_scope();
        let previous_component = self.current_component.replace(component.name.clone());

        let contract = self
            .effective_component_contract(&component.name)
            .ok()
            .flatten();
        let type_param_names: Vec<Name> = match contract.as_ref() {
            Some(contract) => contract
                .type_params
                .iter()
                .map(|param| param.name.clone())
                .collect(),
            None => component
                .type_params
                .iter()
                .map(|param| param.name.clone())
                .collect(),
        };
        // Every effective type parameter is a rigid type from here to the end of the body, ahead
        // of whatever else the name might reach. The scope is replaced rather than extended
        // because components do not nest: nothing enclosing has parameters of its own.
        let owner = nx_hir::component_declaration_origin(self.module, &component.name);
        let previous_scope = std::mem::replace(
            &mut self.type_parameter_scope,
            Self::rigid_type_parameter_scope(&type_param_names, owner),
        );
        let effective_props = contract.map(|contract| contract.props);
        // The value `props`, and the warning about inherited props that go nowhere, are for a
        // component that has a body to use them in.
        let outer_props = component.body.is_some().then(|| {
            let inherited = effective_props
                .iter()
                .flatten()
                .map(|field| &field.name)
                .filter(|name| !component.props.iter().any(|own| own.name == **name))
                .cloned()
                .collect();
            self.enter_props_scope(&component.name, inherited)
        });

        match effective_props {
            Some(props) => {
                for field in &props {
                    // Only a prop *this* component declared is reported here, at the span it was
                    // written at. An inherited one belongs to the base, whose own pass reports it
                    // — in this module if the base is local, and in its own module's check if not,
                    // where its span means something. Reporting it again here would be a second
                    // copy of the same message, and for a base in another module it would land at
                    // offset 0 of this file.
                    let declared_here = component
                        .props
                        .iter()
                        .any(|declared| declared.name == field.name);
                    let field_ty = if declared_here {
                        self.property_slot_type_in(
                            field.span,
                            Some(&field.module_identity),
                            &field.name,
                            &field.ty,
                        )
                    } else {
                        self.type_from_type_ref_in_quietly(Some(&field.module_identity), &field.ty)
                    };
                    self.check_component_field_default(
                        &component.name,
                        &component.props,
                        &field.name,
                        &field_ty,
                    );
                    // The body reads an optional prop at a type that admits zero.
                    self.env
                        .bind(field.name.clone(), read_type(&field_ty, field.optional));
                }
            }
            // Without a contract there is no base chain to read, and the component's own props are
            // the whole of what its body and its defaults can see.
            None => {
                for field in &component.props {
                    let field_ty = self.property_slot_type(field.span, &field.name, &field.ty);
                    self.check_component_field_default(
                        &component.name,
                        &component.props,
                        &field.name,
                        &field_ty,
                    );
                    self.env
                        .bind(field.name.clone(), read_type(&field_ty, field.optional));
                }
            }
        }

        if outer_props.is_some() {
            self.bind_props_value(&type_param_names);
        }

        // A shared emit names an action declared elsewhere, as a type reference this component
        // wrote; an inline one declares its action here, and its payload is a record of its own.
        for emit in &component.emits {
            if emit.kind == nx_hir::ComponentEmitKind::Shared {
                self.type_from_type_ref_at(
                    emit.span,
                    &ast::TypeRef::name(emit.action_name.as_str()),
                );
            }
        }

        for field in &component.state {
            let field_ty = self.property_slot_type(field.span, &field.name, &field.ty);
            self.check_component_field_default(
                &component.name,
                &component.state,
                &field.name,
                &field_ty,
            );
            // Optional state starts empty and reads at a type that admits zero.
            self.env
                .bind(field.name.clone(), read_type(&field_ty, field.optional));
            self.hide_prop(&field.name);
        }

        // A body is absent exactly when the component is abstract or external, and there is then
        // nothing below the declaration to infer.
        if let Some(body) = component.body {
            self.infer_expr(body);
        }
        if let Some(outer_props) = outer_props {
            self.leave_props_scope(
                outer_props,
                component.base.as_ref().zip(component.base_span),
            );
        }

        self.type_parameter_scope = previous_scope;
        self.current_component = previous_component;
        self.env.pop_scope();
    }

    /// The scope in which each of `names` denotes its own rigid type, owned by `owner`.
    fn rigid_type_parameter_scope(
        names: &[Name],
        owner: Option<DeclaringOrigin>,
    ) -> FxHashMap<Name, Type> {
        names
            .iter()
            .enumerate()
            .map(|(ordinal, name)| {
                (
                    name.clone(),
                    Type::parameter(name.clone(), owner.clone(), ordinal),
                )
            })
            .collect()
    }

    /// Binds `Target` for a construction of an `@nx/visualizer` record inside a visualizer
    /// declaration's value: to the declaration's target when the construction leaves it unbound,
    /// and reports a construction that binds it to anything else.
    fn bind_visualizer_target(
        &mut self,
        arguments: &mut ResolvedTypeArguments,
        record_name: &Name,
        type_params: &[Name],
        span: TextSpan,
    ) {
        let Some((target, expected)) = self.visualizer_target.clone() else {
            return;
        };
        let target = match expected {
            Some(expected) if !visualizer_record_fits(expected, record_name.as_str()) => {
                Type::Error
            }
            _ => target,
        };
        let param = Name::new(nx_hir::VISUALIZER_TARGET_PARAMETER);
        if !type_params.contains(&param) {
            return;
        }
        if arguments.unspecified.remove(&param) {
            arguments.scope.insert(param.clone(), target.clone());
            arguments.resolved.push((param, target));
            arguments.resolved.sort_by_key(|(name, _)| {
                type_params
                    .iter()
                    .position(|candidate| candidate == name)
                    .unwrap_or(usize::MAX)
            });
            return;
        }
        let Some(bound) = arguments.scope.get(&param).cloned() else {
            return;
        };
        if bound != target && !matches!(bound, Type::Error) && !matches!(target, Type::Error) {
            self.error(
                "visualizer-target-mismatch",
                format!(
                    "'{}' binds Target={}, but this visualizer declaration's target is '{}'; leave Target out and the declaration binds it",
                    record_name, bound, target
                ),
                span,
            );
        }
    }

    /// Checks one `visualizer Target = Value` declaration.
    ///
    /// <para>The target must name a declaration that can have a visualizer, and the value must be
    /// the `@nx/visualizer` record for the target's kind. While the value is checked, every
    /// visualizer record in it binds `Target` to the target, or to its props record for a
    /// component, so property and case names check against the target. A second visualizer
    /// declaration of one target in a module is reported.</para>
    pub fn infer_visualizer(&mut self, visualizer: &nx_hir::VisualizerDecl) {
        let target = match nx_hir::resolve_visualizer_target(self.module, &visualizer.target) {
            Ok(target) => Some(target),
            Err(nx_hir::VisualizerTargetError::Unknown) => {
                self.error(
                    "unknown-visualizer-target",
                    format!(
                        "Unknown name '{}': a visualizer declaration's target must name a declaration visible here",
                        visualizer.target
                    ),
                    visualizer.target_span,
                );
                None
            }
            Err(nx_hir::VisualizerTargetError::NotAllowed { reason }) => {
                self.error(
                    "visualizer-target-not-allowed",
                    format!(
                        "'{}' cannot have a visualizer: {}",
                        visualizer.target, reason
                    ),
                    visualizer.target_span,
                );
                None
            }
        };

        if let Some(target) = target.as_ref() {
            match self.visualizer_targets.get(&target.origin).cloned() {
                Some((first, first_span)) => {
                    let builder = Diagnostic::error("duplicate-visualizer")
                        .with_message(format!(
                            "'{}' already has a visualizer in this module, declared as 'visualizer {}'; a module declares at most one visualizer for a declaration",
                            visualizer.target, first
                        ))
                        .with_label(Label::primary(self.file_name.clone(), visualizer.span))
                        .with_label(
                            Label::secondary(self.file_name.clone(), first_span)
                                .with_message("the first visualizer is declared here"),
                        );
                    self.diagnostics.push(builder.build());
                }
                None => {
                    self.visualizer_targets.insert(
                        target.origin.clone(),
                        (visualizer.target.clone(), visualizer.span),
                    );
                }
            }
        }

        let target_ty = target
            .as_ref()
            .and_then(|target| target.target_type.as_ref())
            .map(|name| {
                self.type_from_type_ref_in_quietly(None, &ast::TypeRef::name(name.as_str()))
            })
            .unwrap_or(Type::Error);
        let binding = Some((
            target_ty.clone(),
            target.as_ref().map(|target| target.record),
        ));
        let previous = std::mem::replace(&mut self.visualizer_target, binding);
        let actual = self.infer_expr(visualizer.value);
        self.visualizer_target = previous;

        let Some(target) = target else {
            return;
        };
        let expected = target.record.name();
        let found = match &actual {
            Type::Error => return,
            Type::Named(named) => match named.origin() {
                Some(origin) if origin.module_identity() == nx_hir::VISUALIZER_LIBRARY_MODULE => {
                    self.record_definition_for(named)
                        .map(|record| record.name.as_str().to_string())
                }
                _ => None,
            },
            _ => None,
        };
        if found.as_deref() != Some(expected) {
            let written = found.unwrap_or_else(|| actual.to_string());
            // The right name from somewhere else, most often because the library is not imported.
            let message = if written == expected {
                let imported = self
                    .module
                    .raw_module()
                    .imports
                    .iter()
                    .any(|import| import.library_path == nx_hir::VISUALIZER_LIBRARY_ROOT);
                format!(
                    "The visualizer of {} '{}' must be {} '{}' from \"{}\", and this '{}' is not that one{}",
                    target.kind_label,
                    visualizer.target,
                    article(expected),
                    expected,
                    nx_hir::VISUALIZER_LIBRARY_ROOT,
                    expected,
                    if imported {
                        String::new()
                    } else {
                        format!("; add `import \"{}\"`", nx_hir::VISUALIZER_LIBRARY_ROOT)
                    }
                )
            } else {
                format!(
                    "The visualizer of {} '{}' must be {} '{}' from \"{}\", not '{}'",
                    target.kind_label,
                    visualizer.target,
                    article(expected),
                    expected,
                    nx_hir::VISUALIZER_LIBRARY_ROOT,
                    written
                )
            };
            self.error(
                "visualizer-record-mismatch",
                message,
                self.expr_span(visualizer.value),
            );
            return;
        }
        if let Some((properties, _)) = self.visualizer_element_parts(visualizer.value) {
            if let Some(preview) = properties
                .iter()
                .find(|property| property.key.as_str() == "preview")
            {
                let renderer =
                    self.visualizer_element_parts(preview.value)
                        .and_then(|(properties, _)| {
                            properties
                                .into_iter()
                                .find(|property| property.key.as_str() == "renderer")
                        });
                let already_reported = self
                    .module
                    .raw_module()
                    .diagnostics()
                    .iter()
                    .any(|diagnostic| preview.span.contains_range(diagnostic.span))
                    || self.diagnostics.iter().any(|diagnostic| {
                        diagnostic.severity() == nx_diagnostics::Severity::Error
                            && diagnostic.labels().iter().any(|label| {
                                label.primary && preview.span.contains_range(label.range)
                            })
                    });
                if let Some(renderer) = renderer.filter(|_| !already_reported) {
                    if !matches!(self.expr(renderer.value), ast::Expr::Literal(ast::Literal::String(text)) if !text.trim().is_empty())
                    {
                        self.error("preview-renderer-literal", "A preview renderer must be a nonempty string literal in a PreviewVisualizer descriptor".to_string(), renderer.span);
                    }
                }
            }
        }
        self.check_editor_hints(visualizer.value, target.record, &target_ty);
    }

    /// Reports each editor hint of a visualizer declaration's value that does not fit the type it
    /// resolves for: a `ValueVisualizer`'s against its target, and a `PropertyVisualizer`'s against
    /// its property. A hint never changes what a program means, so these are warnings, and a viewer
    /// ignores such a hint.
    fn check_editor_hints(
        &mut self,
        value: ExprId,
        record: nx_hir::VisualizerRecord,
        target_ty: &Type,
    ) {
        let Some((properties, content)) = self.visualizer_element_parts(value) else {
            return;
        };
        match record {
            nx_hir::VisualizerRecord::Value => {
                let kind = self.hint_value_kind(target_ty);
                self.check_hint_attributes(&properties, kind, None, target_ty);
                let integral = Self::is_integral(target_ty);
                self.check_choices(&content, kind, integral, None);
            }
            // A union's cases take no editor hints.
            nx_hir::VisualizerRecord::Union => {}
            nx_hir::VisualizerRecord::Element | nx_hir::VisualizerRecord::Function => {
                let shape = match target_ty {
                    Type::Named(named) => self.record_shape_of(named).ok().flatten(),
                    _ => None,
                };
                for child in content {
                    let Some((child_properties, choices)) = self.visualizer_element_parts(child)
                    else {
                        continue;
                    };
                    let property = child_properties.iter().find_map(|property| {
                        (property.key.as_str() == "property").then(|| {
                            match self.expr(property.value) {
                                ast::Expr::Ident(name) => Some(name.clone()),
                                ast::Expr::ContextualName { name, .. } => Some(name.clone()),
                                ast::Expr::ResolvedUnionCase { case, .. } => Some(case.clone()),
                                _ => None,
                            }
                        })?
                    });
                    let field = property.as_ref().and_then(|name| {
                        shape
                            .as_ref()?
                            .fields
                            .iter()
                            .find(|field| &field.name == name)
                            .cloned()
                    });
                    let Some(field) = field else {
                        continue;
                    };
                    let field_ty =
                        self.type_from_type_ref_in_quietly(Some(&field.module_identity), &field.ty);
                    let kind = self.hint_value_kind(&field_ty);
                    self.check_hint_attributes(
                        &child_properties,
                        kind,
                        Some(&field.name),
                        &field_ty,
                    );
                    let integral = Self::is_integral(&field_ty);
                    self.check_choices(&choices, kind, integral, Some(&field.name));
                }
            }
        }
    }

    /// The attributes and content of an element in a visualizer declaration's value.
    fn visualizer_element_parts(
        &self,
        expr: ExprId,
    ) -> Option<(Vec<nx_hir::Property>, Vec<ExprId>)> {
        match self.expr(expr) {
            ast::Expr::Element { element, .. } => {
                let element = self.module.raw_module().element(*element);
                Some((element.properties.clone(), element.content.clone()))
            }
            _ => None,
        }
    }

    /// What kind of value an editor hint edits, for a value of type `ty`.
    fn hint_value_kind(&self, ty: &Type) -> HintValueKind {
        // A constrained number takes numeric hints as its base does; the viewer intersects a
        // hint's range with the constraint.
        if ty.numeric_item().is_some() {
            return HintValueKind::Number;
        }
        match ty.item() {
            Type::Primitive(
                Primitive::Int
                | Primitive::Int32
                | Primitive::Int64
                | Primitive::Float32
                | Primitive::Float64,
            ) => HintValueKind::Number,
            Type::Primitive(Primitive::String) => HintValueKind::String,
            Type::Union(union) => {
                let constant = nx_hir::resolve_union_definition(self.module, &union.name)
                    .is_none_or(|definition| {
                        definition.cases.iter().all(UnionCaseDef::is_fieldless)
                    });
                if constant {
                    HintValueKind::Cases
                } else {
                    HintValueKind::Other
                }
            }
            Type::Error | Type::Unknown => HintValueKind::Unknown,
            _ => HintValueKind::Other,
        }
    }

    /// Checks the hints among `attributes` against a value of `kind` and type `ty`, the value of
    /// the property `property` when there is one.
    fn check_hint_attributes(
        &mut self,
        attributes: &[nx_hir::Property],
        kind: HintValueKind,
        property: Option<&Name>,
        ty: &Type,
    ) {
        if kind == HintValueKind::Unknown {
            return;
        }
        let subject = match property {
            Some(name) => format!("'{name}'"),
            None => "this type".to_string(),
        };
        let mut min = None;
        let mut max = None;
        for attribute in attributes {
            let name = attribute.key.as_str();
            let needs = match name {
                "editor" => match self.expr(attribute.value) {
                    ast::Expr::Ident(case)
                    | ast::Expr::ContextualName { name: case, .. }
                    | ast::Expr::ResolvedUnionCase { case, .. } => match case.as_str() {
                        "field" => HintValueKind::Number,
                        "dropdown" => HintValueKind::Cases,
                        _ => continue,
                    },
                    _ => continue,
                },
                "min" | "max" | "step" => HintValueKind::Number,
                "multiline" | "placeholder" => HintValueKind::String,
                _ => continue,
            };
            if name == "min" {
                min = self
                    .hint_number(attribute.value)
                    .map(|value| (value, attribute.span));
            } else if name == "max" {
                max = self
                    .hint_number(attribute.value)
                    .map(|value| (value, attribute.span));
            }
            if needs != kind {
                let what = match needs {
                    HintValueKind::Number => "a number",
                    HintValueKind::String => "a string",
                    _ => "a union of cases with no properties",
                };
                self.warn(
                    "editor-hint-mismatch",
                    format!(
                        "The editor hint '{name}' applies to {what}, and {subject} is not one; a viewer ignores it"
                    ),
                    attribute.span,
                );
            }
        }
        // A min or max the value's constraint does not admit widens the range past it. The viewer
        // keeps within the constraint whatever the hint says, so the hint is only misleading.
        if let Some((base, interval)) = ty.constraint() {
            for (end, hint) in [("min", min), ("max", max)] {
                let Some((value, span)) = hint else {
                    continue;
                };
                let at_base = if base == Primitive::Float32 {
                    f64::from(value as f32)
                } else {
                    value
                };
                if !interval.contains(at_base) {
                    self.warn(
                        "editor-hint-range",
                        format!(
                            "The editor hint '{end}' ({value}) is outside the constraint of {subject}, `{}`; a viewer keeps within the constraint",
                            ty.item()
                        ),
                        span,
                    );
                }
            }
        }
        if let (Some((min, span)), Some((max, _))) = (min, max) {
            if min > max {
                self.warn(
                    "editor-hint-range",
                    format!(
                        "The editor hint 'min' ({min}) is greater than 'max' ({max}), so the range is empty"
                    ),
                    span,
                );
            }
        }
    }

    /// Whether a value of `ty` is a whole number: an `int`, `int32` or `int64`.
    fn is_integral(ty: &Type) -> bool {
        ty.numeric_item()
            .is_some_and(|primitive| primitive.is_integer())
    }

    /// Checks each `ValueChoice` among `content` against a value of `kind`, a whole number when
    /// `integral`, the value of the property `property` when there is one: a number takes number
    /// literals, a string string literals, and nothing else takes choices.
    fn check_choices(
        &mut self,
        content: &[ExprId],
        kind: HintValueKind,
        integral: bool,
        property: Option<&Name>,
    ) {
        if kind == HintValueKind::Unknown {
            return;
        }
        let subject = match property {
            Some(name) => format!("'{name}'"),
            None => "this type".to_string(),
        };
        for choice in content {
            let Some((attributes, _)) = self.visualizer_choice_parts(*choice) else {
                continue;
            };
            let Some(value) = attributes
                .iter()
                .find(|attribute| attribute.key.as_str() == "value")
            else {
                continue;
            };
            let number = self.hint_number(value.value);
            if kind == HintValueKind::Number && integral && number.is_some_and(|n| n.fract() != 0.0)
            {
                self.warn(
                    "editor-hint-mismatch",
                    format!(
                        "A choice for {subject} must be a whole number; a viewer ignores this one"
                    ),
                    value.span,
                );
                continue;
            }
            let written = if number.is_some() {
                HintValueKind::Number
            } else if matches!(
                self.expr(value.value),
                ast::Expr::Literal(ast::Literal::String(_))
            ) {
                HintValueKind::String
            } else {
                HintValueKind::Other
            };
            let message = match kind {
                HintValueKind::Number | HintValueKind::String if written == kind => continue,
                HintValueKind::Number => format!(
                    "A choice for {subject} must be a number literal; a viewer ignores this one"
                ),
                HintValueKind::String => format!(
                    "A choice for {subject} must be a string literal; a viewer ignores this one"
                ),
                _ => format!(
                    "Choices apply to a number or a string, and {subject} is neither; a viewer ignores them"
                ),
            };
            self.warn("editor-hint-mismatch", message, value.span);
        }
    }

    /// The attributes of a `ValueChoice` element or record in a visualizer declaration's value.
    fn visualizer_choice_parts(
        &self,
        expr: ExprId,
    ) -> Option<(Vec<nx_hir::Property>, Vec<ExprId>)> {
        let parts = self.visualizer_element_parts(expr)?;
        match self.expr(expr) {
            ast::Expr::Element { element, .. }
                if self.module.raw_module().element(*element).tag.as_str() == "ValueChoice" =>
            {
                Some(parts)
            }
            _ => None,
        }
    }

    /// A number literal written as a hint, signed or not.
    fn hint_number(&self, expr: ExprId) -> Option<f64> {
        match self.numeric_literal(expr) {
            Some(ast::Literal::Int(value)) => return Some(value as f64),
            Some(ast::Literal::Int32(value)) => return Some(f64::from(value)),
            Some(ast::Literal::Float(value) | ast::Literal::Float32(value)) => {
                return Some(value.0)
            }
            _ => {}
        }
        match self.expr(expr) {
            ast::Expr::UnaryOp {
                op: ast::UnOp::Neg,
                expr,
                ..
            } => self.hint_number(*expr).map(|value| -value),
            _ => None,
        }
    }

    /// Binds `P.Property` beside each of a record's type parameters `P` in `scope`: the property
    /// union of the type `P` is bound to there.
    ///
    /// <para>A record field may be typed by its own type parameter's property union. Inside the
    /// record `P` is rigid, and so is `P.Property`; where the record is applied with `P=A`, it is
    /// `A.Property`. An argument with no property union binds the error type, so a field typed by
    /// it checks nothing further; where `construction` names the record being built and where,
    /// each such field is reported once, naming the argument and the field.</para>
    ///
    /// <para>Only a record's parameters get this. A component's never do, so `P.Property` written
    /// in a component signature reaches nothing and is reported as unresolved.</para>
    fn bind_parameter_property_unions(
        &mut self,
        scope: &mut FxHashMap<Name, Type>,
        params: &[Name],
        construction: Option<(&Name, TextSpan)>,
    ) {
        for param in params {
            let Some(arg) = scope.get(param).cloned() else {
                continue;
            };
            let union_name = nx_hir::property_union_name(param.as_str());
            let union = self.parameter_property_union(&arg);
            if union.is_none() && !matches!(arg, Type::Error) {
                if let Some((record_name, span)) = construction {
                    self.report_argument_without_property_union(
                        record_name,
                        param,
                        &union_name,
                        &arg,
                        span,
                    );
                }
            }
            scope.insert(union_name, union.unwrap_or(Type::Error));
        }
    }

    /// The property union of the type a record type parameter is bound to, `None` when it has
    /// none: a record or action has one, and a type parameter stands for its own `.Property`.
    fn parameter_property_union(&mut self, arg: &Type) -> Option<Type> {
        match arg {
            Type::Parameter(param) => Some(Type::parameter(
                nx_hir::property_union_name(param.name.as_str()),
                param.owner.clone(),
                param.ordinal,
            )),
            Type::Named(named) => {
                let record = self.record_definition_for(named)?;
                if record.update_target().is_some() {
                    return None;
                }
                let union_name = nx_hir::property_union_name(record.name.as_str());
                let module_identity = named
                    .origin()
                    .map(|origin| origin.module_identity().to_string());
                let ty = match module_identity {
                    Some(module_identity) => self
                        .nominal_type_in_module(&module_identity, &union_name)
                        .unwrap_or_else(|| {
                            self.resolve_named_type(&union_name, &mut FxHashSet::default())
                        }),
                    None => self.resolve_named_type(&union_name, &mut FxHashSet::default()),
                };
                matches!(ty, Type::Union(_)).then_some(ty)
            }
            _ => None,
        }
    }

    /// Reports each field of `record_name` typed by `P.Property` where `P` is bound to a type with
    /// no property union.
    fn report_argument_without_property_union(
        &mut self,
        record_name: &Name,
        param: &Name,
        union_name: &Name,
        arg: &Type,
        span: TextSpan,
    ) {
        let fields = match self.effective_record_shape(record_name) {
            Ok(Some(shape)) => shape
                .fields
                .iter()
                .filter(|field| type_ref_mentions(&field.ty, union_name))
                .map(|field| field.name.clone())
                .collect::<Vec<_>>(),
            _ => Vec::new(),
        };
        for field in fields {
            self.error(
                "type-argument-without-property-union",
                format!(
                    "Type argument '{}' for '{}' on '{}' has no property union, which field '{}' needs as '{}'; bind '{}' to a record or action",
                    arg, param, record_name, field, union_name, param
                ),
                span,
            );
        }
    }

    /// Infers a handler body where it is bound, then checks where each of its results can go.
    ///
    /// <para>The body sees what its binding site sees — the owner's props and state, enclosing
    /// `let` bindings and loop variables, all already in the environment — plus `action`, typed by
    /// the action the component emits. That action is resolved in the module that declared the
    /// emit, since that is where its name was written.</para>
    ///
    /// <para>The handler value itself has no first-class type, so the expression stays
    /// `Type::Error`, which no binding site reports. A handler property has no declared type to
    /// check against; the body is what gets checked, here.</para>
    fn infer_action_handler(
        &mut self,
        action_name: &Name,
        action_module_identity: Option<&str>,
        owner: Option<&Name>,
        body: ExprId,
    ) -> Type {
        // An action name the emit wrote that reaches nothing is reported at the emit, by the
        // module that wrote it, not at every handler bound to it.
        let action_ty = self.type_from_type_ref_in_quietly(
            action_module_identity,
            &ast::TypeRef::name(action_name.as_str()),
        );
        self.env.push_scope();
        self.env.bind(Name::new("action"), action_ty);
        self.infer_expr(body);
        self.env.pop_scope();

        let mut results = Vec::new();
        self.collect_handler_results(body, &mut results);
        if results.is_empty() {
            self.error(
                "handler-result-empty",
                "This handler does nothing: it is always empty. Return an action or an update \
                 record, or leave the handler out"
                    .to_string(),
                self.expr_span(body),
            );
        }
        for (ty, span) in results {
            self.check_handler_result_item(owner, &ty, span);
        }

        Type::Error
    }

    /// Adds the values that a handler body can return, each with where it was written.
    ///
    /// <para>Each list item and each branch is judged on its own type rather than on a join of
    /// unrelated records, and a sequence by its item type. A value that is always empty returns
    /// nothing, so it isn't one.</para>
    fn collect_handler_results(&self, expr: ExprId, results: &mut Vec<(Type, TextSpan)>) {
        let reached = self.reached_values(expr);
        for value in &reached {
            self.collect_handler_results(*value, results);
        }
        if reached.is_empty() {
            let ty = self.recorded_type(expr);
            if ty != Type::empty() {
                results.push((ty.item().clone(), self.expr_span(expr)));
            }
        }
    }

    /// Checks one handler result against where a handler bound at this site may send it.
    ///
    /// <para>Inside a component a result either patches that component's state — its state
    /// record's update record — or goes to its parent, which only an action the component emits
    /// may do. At the root there is no component to patch or parent to reach, so any action or
    /// update record is an effect for the host.</para>
    fn check_handler_result_item(&mut self, owner: Option<&Name>, ty: &Type, span: TextSpan) {
        let named = match ty {
            Type::Error => return,
            Type::Named(named) => named,
            other => {
                self.report_handler_result_not_action(&other.to_string(), span);
                return;
            }
        };
        let Some(record) = self.record_definition_for(named) else {
            // An unresolved `X.Update`, `X.State` or bare `Update` was already reported where it
            // was written, so a second diagnostic here would only repeat that the record does not
            // exist.
            let name = named.name.as_str();
            if !(nx_hir::is_update_record_name(name)
                || nx_hir::is_state_record_name(name)
                || nx_hir::is_props_record_name(name)
                || name == nx_hir::UPDATE_RECORD_SUFFIX)
            {
                self.report_handler_result_not_action(named.name.as_str(), span);
            }
            return;
        };
        let Some(owner) = owner else {
            if matches!(
                record.kind,
                nx_hir::RecordKind::Plain
                    | nx_hir::RecordKind::State { .. }
                    | nx_hir::RecordKind::Props { .. }
            ) {
                self.report_handler_result_not_action(named.name.as_str(), span);
            }
            return;
        };

        match &record.kind {
            nx_hir::RecordKind::Plain
            | nx_hir::RecordKind::State { .. }
            | nx_hir::RecordKind::Props { .. } => {
                self.report_handler_result_not_action(named.name.as_str(), span)
            }
            nx_hir::RecordKind::Update { .. } => {
                let state_update =
                    nx_hir::update_record_name(nx_hir::state_record_name(owner.as_str()).as_str());
                let expected = self.declared_named_type(&state_update);
                if expected
                    .as_ref()
                    .is_some_and(|expected| named.is_same_declaration_as(expected))
                {
                    return;
                }
                let message = if expected.is_some() {
                    format!(
                        "Action handler inside component '{}' returns '{}', but only '{}' can change this component's state",
                        owner, named.name, state_update
                    )
                } else {
                    // A component without state has no state record, so there is nothing to
                    // change and no own record to name.
                    format!(
                        "Action handler inside component '{}' returns '{}', but '{}' declares no state to change",
                        owner, named.name, owner
                    )
                };
                self.error("handler-update-wrong-target", message, span);
            }
            nx_hir::RecordKind::Action => {
                if !self.component_emits_action(owner, named) {
                    self.error(
                        "handler-action-not-emitted",
                        format!(
                            "Action handler inside component '{}' returns action '{}', which '{}' does not emit; add '{}' to the component's emits to send it to the parent",
                            owner, named.name, owner, named.name
                        ),
                        span,
                    );
                }
            }
        }
    }

    /// The nominal type `name` reaches here, when a declaration stands behind it.
    fn declared_named_type(&mut self, name: &Name) -> Option<NamedType> {
        match self.nominal_named_type(name) {
            Type::Named(named) if named.origin().is_some() => Some(named),
            _ => None,
        }
    }

    fn report_handler_result_not_action(&mut self, found: &str, span: TextSpan) {
        self.error(
            "handler-result-not-action",
            format!(
                "Action handler must return an action, an update record, or a list of those; found '{}'",
                found
            ),
            span,
        );
    }

    /// The record a named type denotes, read from its declaration where the type reached one.
    fn record_definition_for(&self, named: &NamedType) -> Option<nx_hir::RecordDef> {
        match named.origin() {
            Some(origin) => nx_hir::resolve_record_definition_at(self.module, origin),
            None => self.resolve_record_definition(&named.name),
        }
    }

    /// Returns true when `component` declares or inherits an emit of exactly this action.
    ///
    /// <para>Each emit's action is resolved in the module that wrote the `emits` clause, and
    /// compared by declaration, so a same-named action elsewhere does not count.</para>
    fn component_emits_action(&mut self, component: &Name, action: &NamedType) -> bool {
        let Some(contract) = self.effective_component_contract(component).ok().flatten() else {
            return false;
        };
        contract.emits.iter().any(|emit| {
            let emit_ty = self.type_from_type_ref_in_quietly(
                Some(emit.module_identity.as_str()),
                &ast::TypeRef::name(emit.emit.action_name.as_str()),
            );
            matches!(&emit_ty, Type::Named(emitted) if emitted.is_same_declaration_as(action))
        })
    }

    /// Checks the default this component declares for one of its fields, where it declares one.
    ///
    /// An inherited field's default belongs to the module that declared it and is checked there;
    /// what is checked here is only what this declaration wrote.
    fn check_component_field_default(
        &mut self,
        component: &Name,
        fields: &[nx_hir::RecordField],
        name: &Name,
        field_ty: &Type,
    ) {
        let Some(field) = fields.iter().find(|field| &field.name == name) else {
            return;
        };
        let Some(default) = field.default else {
            return;
        };

        let actual = self.infer_for_site(default);
        self.check_typed_binding_for(
            Some(default),
            &actual,
            field_ty,
            field.span,
            "component-default-type-mismatch",
            format!("Default value for '{component}.{}'", field.name),
            field.name.as_str(),
        );
    }

    /// Infers the type of a literal.
    fn infer_literal(&mut self, lit: &ast::Literal) -> Type {
        match lit {
            ast::Literal::String(_) => Type::string(),
            ast::Literal::Int(_) => Type::int(),
            ast::Literal::Int32(_) => Type::int32(),
            ast::Literal::Float(_) => Type::float64(),
            ast::Literal::Float32(_) => Type::float32(),
            ast::Literal::Boolean(_) => Type::boolean(),
        }
    }

    fn infer_match_expr(
        &mut self,
        expr_id: ExprId,
        scrutinee: ExprId,
        arms: &[ast::MatchArm],
        else_branch: Option<ExprId>,
        span: TextSpan,
    ) -> Type {
        let scrutinee_ty = self.infer_expr(scrutinee);
        let scrutinee_path = self.expr_path(scrutinee);
        // A union under `?` still matches by case; the `{}` arm is what covers its absence.
        let union_ty = match scrutinee_ty.item() {
            Type::Union(union_ty) => Some(union_ty.clone()),
            _ => None,
        };

        let mut covered_cases = FxHashSet::default();
        let mut covered_empty = false;
        let mut bodies = Vec::new();

        for arm in arms {
            // The arms after a `{}` arm can only be reached by a value that holds an item, so a
            // path scrutinee reads as present in them, exactly as a presence test narrows it.
            let present_narrowings = self.present_scrutinee_narrowings(
                scrutinee_path.as_deref(),
                &scrutinee_ty,
                covered_empty,
            );
            let pattern_tys = arm
                .patterns
                .iter()
                .map(|pattern| {
                    if let Some(ty) = self.infer_numeric_match_pattern(*pattern, &scrutinee_ty) {
                        return ty;
                    }
                    let pattern_ty = self.infer_match_pattern(*pattern, &scrutinee_ty);
                    self.check_match_pattern(
                        &scrutinee_ty,
                        union_ty.as_ref(),
                        &pattern_ty,
                        &mut covered_cases,
                        &mut covered_empty,
                        self.expr(*pattern).span(),
                    );
                    pattern_ty
                })
                .collect::<Vec<_>>();

            let narrowed_case = self.match_arm_narrowed_case(union_ty.as_ref(), &pattern_tys);
            let mut narrowings = present_narrowings;
            if let (Some(path), Some(case_ty)) = (scrutinee_path.as_ref(), narrowed_case) {
                narrowings.push((path.clone(), Type::UnionCase(case_ty)));
            }
            // An arm whose one pattern is numeric proves the scrutinee lies in its interval, and
            // that it is present: the empty value matches no numeric pattern.
            if let (Some(path), [pattern], [pattern_ty]) = (
                scrutinee_path.as_ref(),
                arm.patterns.as_slice(),
                pattern_tys.as_slice(),
            ) {
                if matches!(self.expr(*pattern), ast::Expr::NumericPattern { .. })
                    && pattern_ty.constraint().is_some()
                {
                    narrowings.push((path.clone(), pattern_ty.clone()));
                }
            }
            self.infer_under_narrowings(narrowings, arm.body);
            bodies.push(arm.body);
        }

        let is_exhaustive = union_ty.as_ref().is_some_and(|union_ty| {
            union_ty
                .cases
                .iter()
                .all(|case| covered_cases.contains(case))
                && (covered_empty || !scrutinee_ty.admits_zero())
        });

        // A path no arm covers is the match's own absent `else`: the arms that are there decide
        // the item type, and the uncovered path contributes the empty value.
        let mut uncovered = false;
        if let Some(else_id) = else_branch {
            let narrowings = self.present_scrutinee_narrowings(
                scrutinee_path.as_deref(),
                &scrutinee_ty,
                covered_empty,
            );
            self.infer_under_narrowings(narrowings, else_id);
            bodies.push(else_id);
        } else if let Some(union_ty) = union_ty.as_ref() {
            if !is_exhaustive {
                let mut missing = union_ty
                    .cases
                    .iter()
                    .filter(|case| !covered_cases.contains(*case))
                    .map(|case| case.as_str().to_string())
                    .collect::<Vec<_>>();
                if scrutinee_ty.admits_zero() && !covered_empty {
                    missing.push("{}".to_string());
                }
                self.error(
                    "non-exhaustive-union-match",
                    format!(
                        "Union match on '{}' is missing cases: {}",
                        union_ty.name,
                        missing.join(", ")
                    ),
                    span,
                );
                // The missing cases are the mistake, and they are reported. Reading them as an
                // `else { }` too would add a mismatch against the result type on top of it.
            }
        } else {
            uncovered = true;
        }

        if uncovered {
            self.uncovered_matches.insert(expr_id);
        } else {
            self.uncovered_matches.remove(&expr_id);
        }
        if self.any_pending(&bodies) {
            return Type::PendingUnits;
        }
        self.type_match(&bodies, uncovered)
    }

    /// The type of a match from the types of its arms' bodies, the `else` arm's last. `uncovered`
    /// is whether no arm covers some path.
    fn type_match(&mut self, bodies: &[ExprId], uncovered: bool) -> Type {
        let members: Vec<_> = bodies
            .iter()
            .map(|body| (*body, self.recorded_type(*body)))
            .collect();
        let mut result_tys: Vec<_> = members.iter().map(|(_, ty)| ty.clone()).collect();
        // A path no arm covers is this match's missing `else`, and is read as an `else { }` --
        // the same rule an `if` without one follows, joined over arms rather than over a branch.
        if uncovered && !result_tys.is_empty() {
            result_tys.push(Type::empty());
        }
        let joined = self.common_result_type(&result_tys);
        self.record_join_lifts(&members, &joined);
        self.record_join_widenings(&members, &joined);
        joined
    }

    /// The narrowing the arms after a `{}` arm, and the `else` arm of a match with one, read a
    /// path scrutinee under: present, with zero removed from its occurrence.
    fn present_scrutinee_narrowings(
        &self,
        scrutinee_path: Option<&[Name]>,
        scrutinee_ty: &Type,
        covered_empty: bool,
    ) -> Vec<(Vec<Name>, Type)> {
        let Some(path) = scrutinee_path else {
            return Vec::new();
        };
        if !covered_empty || scrutinee_ty.is_error() || !scrutinee_ty.admits_zero() {
            return Vec::new();
        }
        let narrowed = scrutinee_ty.with_occurrence(scrutinee_ty.occurrence().without_zero());
        vec![(path.to_vec(), narrowed)]
    }

    /// Types a numeric pattern in a match arm as the scrutinee's base narrowed to the pattern's
    /// interval, intersected with the scrutinee's own constraint.
    ///
    /// <para>The scrutinee must be numeric, possibly constrained and possibly empty. A pattern that
    /// matches values but none the scrutinee's constraint admits is the warning
    /// `unreachable-pattern`; one that matches no value at all was reported as
    /// `empty-constraint` while its interval was built. The type is recorded on the pattern so
    /// the IR builder reads the interval from it.</para>
    fn infer_numeric_pattern(
        &mut self,
        pattern: ExprId,
        numeric: &ast::NumericPattern,
        scrutinee_ty: &Type,
        is_union: bool,
        span: TextSpan,
    ) -> Type {
        if scrutinee_ty.is_error() {
            self.env.set_expr_type(pattern, Type::Error);
            return Type::Error;
        }
        let Some(base) = scrutinee_ty.numeric_item().filter(|_| !is_union) else {
            self.error(
                "type-mismatch",
                format!(
                    "A numeric pattern needs a numeric scrutinee; `{}` is not one, so `{}` cannot match it",
                    scrutinee_ty,
                    numeric.spelling()
                ),
                span,
            );
            self.env.set_expr_type(pattern, Type::Error);
            return Type::Error;
        };
        let context = base.to_string();
        let Some(interval) = self.pattern_interval(base, numeric, &context, true) else {
            self.env.set_expr_type(pattern, Type::Error);
            return Type::Error;
        };
        let ty = match scrutinee_ty.constraint() {
            Some((_, admitted)) => {
                let reachable = interval.intersect(&admitted);
                let reachable = if base.is_integer() {
                    reachable.normalized_for_integers()
                } else {
                    reachable
                };
                if reachable.is_empty() {
                    self.warn(
                        "unreachable-pattern",
                        format!(
                            "`{}` never matches: a value of type `{}` lies outside it",
                            numeric.spelling(),
                            scrutinee_ty.item()
                        ),
                        span,
                    );
                }
                // The narrowed type is what the arm proves; the pattern node itself keeps its own
                // interval, which is what the runtime tests.
                self.env
                    .set_expr_type(pattern, Type::constrained(base, interval));
                if reachable.is_empty() {
                    return Type::constrained(base, interval);
                }
                Type::constrained(base, reachable)
            }
            None => {
                let ty = Type::constrained(base, interval);
                self.env.set_expr_type(pattern, ty.clone());
                ty
            }
        };
        ty
    }

    /// Numeric pattern typing is shared by value matches and property-fragment matches.
    fn infer_numeric_match_pattern(
        &mut self,
        pattern: ExprId,
        scrutinee_ty: &Type,
    ) -> Option<Type> {
        let ast::Expr::NumericPattern {
            pattern: numeric,
            span,
        } = self.expr(pattern)
        else {
            return None;
        };
        let is_union = matches!(scrutinee_ty.item(), Type::Union(_));
        if is_union && matches!(numeric.terms.as_slice(), [ast::PatternTerm::Finite]) {
            return None;
        }
        let (numeric, span) = (numeric.clone(), *span);
        Some(self.infer_numeric_pattern(pattern, &numeric, scrutinee_ty, is_union, span))
    }

    fn infer_match_pattern(&mut self, pattern: ExprId, scrutinee_ty: &Type) -> Type {
        // A bare pattern resolves against the scrutinee's type in preference to any lexically
        // visible binding of the same name. The preference is reported so a pattern that used to
        // compare against a variable never changes meaning silently.
        let contextual = match self.expr(pattern) {
            ast::Expr::ContextualName { name, span, .. } => Some((name.clone(), *span)),
            ast::Expr::NumericPattern { pattern, span }
                if matches!(scrutinee_ty.item(), Type::Union(_))
                    && matches!(pattern.terms.as_slice(), [ast::PatternTerm::Finite]) =>
            {
                Some((Name::new("finite"), *span))
            }
            _ => None,
        };
        if let Some((name, span)) = contextual {
            if self.env.lookup(&name).is_some() {
                self.error(
                    "contextual-name-displaces-binding",
                    format!(
                        "Pattern '{}' resolves as a case of '{}', not as the binding named '{}' \
                         that is in scope here",
                        name, scrutinee_ty, name
                    ),
                    span,
                );
            }
            let context = format!("Pattern '{}'", name);
            let resolved =
                self.resolve_contextual_name_in(pattern, &name, scrutinee_ty, span, &context, true);
            let ty = resolved.unwrap_or(Type::Error);
            self.env.set_expr_type(pattern, ty.clone());
            return ty;
        }

        if let Some(name) = self.flattened_expr_name(pattern) {
            self.resolve_union_case_alias(&name);
            if let Some((entry, case)) = self.union_case_from_qualified_name(&name) {
                let ty = entry.case_type(case.name.clone());
                self.env.set_expr_type(pattern, ty.clone());
                return ty;
            }
        }

        self.infer_expr(pattern)
    }

    fn check_match_pattern(
        &mut self,
        scrutinee_ty: &Type,
        union_ty: Option<&UnionType>,
        pattern_ty: &Type,
        covered_cases: &mut FxHashSet<Name>,
        covered_empty: &mut bool,
        span: TextSpan,
    ) {
        if pattern_ty.is_error() || scrutinee_ty.is_error() {
            return;
        }

        // The `{}` pattern matches the empty value, so it is only worth writing where the
        // scrutinee can be empty.
        if pattern_ty.is_empty_type() {
            if scrutinee_ty.admits_zero() {
                *covered_empty = true;
            } else {
                self.warn(
                    "empty-pattern-never-matches",
                    format!(
                        "A value of type {} is always present, so the `{{}}` pattern never matches",
                        scrutinee_ty
                    ),
                    span,
                );
            }
            return;
        }

        if let Some(union_ty) = union_ty {
            match pattern_ty {
                Type::UnionCase(case_ty) if case_ty.is_same_union_as(union_ty) => {
                    covered_cases.insert(case_ty.case.clone());
                }
                Type::UnionCase(case_ty) => {
                    self.error(
                        "wrong-union-pattern",
                        format!(
                            "Pattern '{}.{}' is not a case of union '{}'",
                            case_ty.union, case_ty.case, union_ty.name
                        ),
                        span,
                    );
                }
                _ => {
                    self.error(
                        "invalid-union-case-pattern",
                        format!(
                            "Union match on '{}' requires union case patterns",
                            union_ty.name
                        ),
                        span,
                    );
                }
            }
            return;
        }

        // A constraint limits which patterns match, not which can be compared.
        let compared = scrutinee_ty.unconstrained();
        if !self.type_satisfies_expected(&compared, pattern_ty)
            && !self.type_satisfies_expected(pattern_ty, &compared)
        {
            self.error(
                "type-mismatch",
                format!("Cannot compare types {} and {}", scrutinee_ty, pattern_ty),
                span,
            );
        }
    }

    fn match_arm_narrowed_case(
        &self,
        union_ty: Option<&UnionType>,
        pattern_tys: &[Type],
    ) -> Option<UnionCaseType> {
        if pattern_tys.len() != 1 {
            return None;
        }

        let union_ty = union_ty?;
        match &pattern_tys[0] {
            Type::UnionCase(case_ty) if case_ty.is_same_union_as(union_ty) => Some(case_ty.clone()),
            _ => None,
        }
    }

    /// Records each branch of a join that the join lifted from an item to a sequence.
    ///
    /// <para>Each one is wrapped as a one-item sequence after analysis, so the branch's value is
    /// what the join's type says: a taken `if c { 1 } else { xs }` evaluates to `[1]`. A join to
    /// `?` lifts nothing, since an optional value that holds an item is the item itself.</para>
    fn record_join_lifts(&mut self, members: &[(ExprId, Type)], joined: &Type) {
        // A branch is lifted when the join admits many and the branch does not: the join made a
        // sequence of it. A branch that is already a sequence, the empty value, and one of type
        // `never` or an error, contributes nothing of its own to lift. Forgotten otherwise, since
        // inference can visit a join more than once.
        let joined_is_sequence = joined.admits_many();
        for (expr, ty) in members {
            let lifted = joined_is_sequence
                && !ty.admits_many()
                && !ty.is_empty_type()
                && !ty.is_error()
                && !matches!(ty, Type::Primitive(Primitive::Never));
            if lifted {
                self.lifted_joins.insert(*expr);
            } else {
                self.lifted_joins.remove(expr);
            }
        }
    }

    /// Records each branch of a join whose numeric type is narrower than the join's.
    ///
    /// <para>A branch is recorded against the join's numeric type, which is also what it widens
    /// to under an occurrence. A branch that already has the join's type, or that
    /// the join did not widen (an `object` join, say), is forgotten, since inference can visit a
    /// join more than once.</para>
    fn record_join_widenings(&mut self, members: &[(ExprId, Type)], joined: &Type) {
        for (expr, ty) in members {
            match join_widening(ty, joined) {
                Some(target) => {
                    self.widened_joins.insert(*expr, target);
                }
                None => {
                    self.widened_joins.remove(expr);
                }
            }
        }
    }

    fn common_result_type(&self, result_tys: &[Type]) -> Type {
        // Nothing to join is the bottom type, the identity of the join.
        let mut current = result_tys.first().cloned().unwrap_or_else(Type::never);

        for ty in result_tys.iter().skip(1) {
            current = self.common_supertype(&current, ty);
        }

        current
    }

    /// The type of a binary operation from the types of its operands.
    ///
    /// <para>Two numeric operands are typed at the narrowest type both widen to, for arithmetic
    /// and comparison alike; a pair with no such type is rejected naming both. A literal operand
    /// first takes the other operand's numeric type, on the same terms as at a binding site, so a
    /// width the author chose for one operand is not lost to the literal's default: `w * 1.5` is
    /// a `float32` when `w` is.</para>
    ///
    /// <para>`+` with a string operand is concatenation. That is decided here, the one place both
    /// operand types are known, and recorded for the rewrite that makes it an `Expr::Concat` with
    /// each non-string operand wrapped in its text conversion.</para>
    /// Types `a..b` and `a..=b`: the prelude's `Range` over the operands' common numeric type.
    ///
    /// <para>The operators are sugar for a construction of the prelude's `Range`, so they are only
    /// meaningful where the name `Range` still means that declaration. `T` is the operands' common
    /// numeric type here; a site that expects a `<Range T=X/>` binds the operands to `X` instead,
    /// which the literal conversion of a binding site does.</para>
    fn infer_range(&mut self, start: ExprId, end: ExprId, inclusive: bool, span: TextSpan) -> Type {
        match self.prelude_range_name() {
            PreludeRangeName::Prelude(_) => {}
            PreludeRangeName::Hidden { by } => {
                self.report_range_hidden(&by, span);
                // The operands are still typed, so a fault inside one is reported too.
                self.infer_expr(start);
                self.infer_expr(end);
                return Type::Error;
            }
            PreludeRangeName::Absent => {
                self.error(
                    "range-prelude-unavailable",
                    format!(
                        "The range operator builds the built-in '{}' record, and the prelude is \
                         not available in this build",
                        nx_hir::PRELUDE_RANGE_NAME
                    ),
                    span,
                );
                self.infer_expr(start);
                self.infer_expr(end);
                return Type::Error;
            }
        }

        self.infer_for_site(start);
        self.infer_for_site(end);
        if self.any_pending(&[start, end]) {
            return Type::PendingUnits;
        }
        self.type_range(start, end, inclusive, span)
    }

    /// The type of a range from the types of its bounds.
    fn type_range(&mut self, start: ExprId, end: ExprId, inclusive: bool, span: TextSpan) -> Type {
        let PreludeRangeName::Prelude(origin) = self.prelude_range_name() else {
            return Type::Error;
        };
        let start_ty = self.recorded_type(start).unconstrained();
        let end_ty = self.recorded_type(end).unconstrained();
        if start_ty.is_error() || end_ty.is_error() {
            return Type::Error;
        }

        let argument = match (&start_ty, &end_ty) {
            (Type::Primitive(lhs), Type::Primitive(rhs))
                if lhs.is_numeric() && rhs.is_numeric() =>
            {
                match Primitive::numeric_promotion(*lhs, *rhs) {
                    Some(promoted) => Type::Primitive(promoted),
                    None => {
                        self.error(
                            "type-mismatch",
                            format!(
                                "Cannot build a range from {} and {}: neither converts to the \
                                 other without loss, so the conversion is not implicit",
                                start_ty, end_ty
                            ),
                            span,
                        );
                        return Type::Error;
                    }
                }
            }
            _ => {
                let offender = if matches!(&start_ty, Type::Primitive(primitive) if primitive.is_numeric())
                {
                    &end_ty
                } else {
                    &start_ty
                };
                // The element form is the way to build a range of a non-numeric type, so it is the
                // help to offer — except when the offender is itself a range, where naming it as
                // `T` would advise a range of ranges rather than the mistake the author made.
                let message = if self.prelude_range_argument(offender).is_some() {
                    format!("A range operand must be numeric, found {offender}: a range is not a numeric bound")
                } else {
                    format!(
                        "A range operand must be numeric, found {offender}; write the element form \
                         <{} T={offender} start={{…}} end={{…}} endInclusive={{{inclusive}}} /> for \
                         a range of another type",
                        nx_hir::PRELUDE_RANGE_NAME
                    )
                };
                self.error("range-operand-not-numeric", message, span);
                return Type::Error;
            }
        };

        Type::Named(NamedType::applied(
            Name::new(nx_hir::PRELUDE_RANGE_NAME),
            Some(origin),
            vec![(Name::new("T"), argument)],
        ))
    }

    /// What the name `Range` means in this module.
    ///
    /// <para>The module's bindings decide it, and every namespace counts: a declaration of the
    /// module's own hides the prelude's whatever namespace it occupies, because the construction
    /// this operator rewrites to resolves `Range` by name alone. Asking the record origins first
    /// would miss a `let Range = 5`, which leaves the type namespace free.</para>
    fn prelude_range_name(&self) -> PreludeRangeName {
        let name = Name::new(nx_hir::PRELUDE_RANGE_NAME);

        for namespace in [
            PreparedNamespace::Type,
            PreparedNamespace::Element,
            PreparedNamespace::Value,
        ] {
            let Some(binding) = self.module.resolve_binding(namespace, &name) else {
                continue;
            };
            let by = match &binding.origin {
                PreparedBindingOrigin::Imported { module_identity }
                | PreparedBindingOrigin::Peer { module_identity } => module_identity.clone(),
                PreparedBindingOrigin::Local => self.module.module_identity().to_string(),
            };
            if by != nx_hir::PRELUDE_MODULE_IDENTITY {
                return PreludeRangeName::Hidden { by };
            }
        }

        // Every namespace holding the name holds the prelude's declaration. Its origin is the one
        // the record bindings recorded; nothing under the name at all is a build with no prelude.
        match self.record_origins.get(&name) {
            Some(origin) if origin.module_identity() == nx_hir::PRELUDE_MODULE_IDENTITY => {
                PreludeRangeName::Prelude(origin.clone())
            }
            Some(origin) => PreludeRangeName::Hidden {
                by: origin.module_identity().to_string(),
            },
            None => PreludeRangeName::Absent,
        }
    }

    /// Reports that the name `Range` in this module is not the prelude's, naming what took it.
    fn report_range_hidden(&mut self, hiding_module: &str, span: TextSpan) {
        let here = hiding_module == self.module.module_identity();
        let declaration_span = here
            .then(|| {
                self.module
                    .raw_module()
                    .items()
                    .iter()
                    // Whatever kind of declaration took the name, pointing at it is the help the
                    // author needs: a `let Range = 5` hides the prelude's record as surely as a
                    // record of the module's own does.
                    .find(|item| item.name().as_str() == nx_hir::PRELUDE_RANGE_NAME)
                    .map(Item::span)
            })
            .flatten();

        let message = if here {
            format!(
                "The range operator builds the built-in '{}' record, and this module declares its \
                 own '{}'",
                nx_hir::PRELUDE_RANGE_NAME,
                nx_hir::PRELUDE_RANGE_NAME
            )
        } else {
            format!(
                "The range operator builds the built-in '{}' record, and '{}' here is the one \
                 imported from '{hiding_module}'",
                nx_hir::PRELUDE_RANGE_NAME,
                nx_hir::PRELUDE_RANGE_NAME
            )
        };

        let mut builder = Diagnostic::error("range-hidden")
            .with_message(message)
            .with_label(Label::primary(self.file_name.clone(), span))
            .with_help(format!(
                "Construct the module's own '{}' with the element form, or rename it to use the \
                 range operator here",
                nx_hir::PRELUDE_RANGE_NAME
            ));
        if let Some(declaration_span) = declaration_span {
            builder = builder.with_label(
                Label::secondary(self.file_name.clone(), declaration_span)
                    .with_message(format!("'{}' is declared here", nx_hir::PRELUDE_RANGE_NAME)),
            );
        }
        self.diagnostics.push(builder.build());
    }

    /// The type argument of a `<Range T=X/>` that is the prelude's, if `ty` is one.
    ///
    /// <para>`ty` is matched as it stands, so an optional `<Range T=X/>?` is not one: a caller that
    /// accepts an optional range — a binding site, where `range={0..1}` at an optional field is
    /// ordinary — strips the nullability itself.</para>
    fn prelude_range_argument(&self, ty: &Type) -> Option<Type> {
        let Type::Named(named) = ty else {
            return None;
        };
        if named.name.as_str() != nx_hir::PRELUDE_RANGE_NAME {
            return None;
        }
        if named.origin().map(DeclaringOrigin::module_identity)
            != Some(nx_hir::PRELUDE_MODULE_IDENTITY)
        {
            return None;
        }
        named
            .args()
            .iter()
            .find(|(parameter, _)| parameter.as_str() == "T")
            .map(|(_, argument)| argument.clone())
    }

    fn type_binop(
        &mut self,
        expr_id: ExprId,
        op: ast::BinOp,
        (lhs, lhs_ty): (ExprId, Type),
        (rhs, rhs_ty): (ExprId, Type),
        span: nx_diagnostics::TextSpan,
    ) -> Type {
        use ast::BinOp::*;

        // An operator computes at its operands' base types: a constrained value is a value of its
        // base, and the result carries no constraint.
        let mut lhs_ty = lhs_ty.unconstrained();
        let mut rhs_ty = rhs_ty.unconstrained();

        // Skip error checking if either operand is error
        if lhs_ty.is_error() || rhs_ty.is_error() {
            return Type::Error;
        }

        if !matches!(op, And | Or) {
            match self.convert_literal_operand(op, lhs, &rhs_ty, span) {
                Some(Ok(ty)) => lhs_ty = ty,
                Some(Err(())) => return Type::Error,
                None => {}
            }
            match self.convert_literal_operand(op, rhs, &lhs_ty, span) {
                Some(Ok(ty)) => rhs_ty = ty,
                Some(Err(())) => return Type::Error,
                None => {}
            }
        }
        let (lhs_ty, rhs_ty) = (lhs_ty, rhs_ty);

        let numeric_pair = match (&lhs_ty, &rhs_ty) {
            (Type::Primitive(a), Type::Primitive(b)) if a.is_numeric() && b.is_numeric() => {
                Some((*a, *b))
            }
            _ => None,
        };

        match op {
            // Arithmetic: the narrowest type both operands widen to
            Add | Sub | Mul | Div | Mod => {
                if let Some((a, b)) = numeric_pair {
                    return match Primitive::numeric_promotion(a, b) {
                        Some(promoted) => Type::Primitive(promoted),
                        None => {
                            self.error(
                                "type-mismatch",
                                format!(
                                    "Cannot apply {} to {} and {}: neither converts to the other \
                                     without loss, so the conversion is not implicit",
                                    binop_spelling(op),
                                    lhs_ty,
                                    rhs_ty
                                ),
                                span,
                            );
                            Type::Error
                        }
                    };
                }
                if op == Add {
                    if let Some(ty) =
                        self.infer_concatenation(expr_id, lhs, &lhs_ty, rhs, &rhs_ty, span)
                    {
                        return ty;
                    }
                }
                let hint = [&lhs_ty, &rhs_ty]
                    .into_iter()
                    .find(|ty| !ty.occurrence().is_one())
                    .map(|ty| {
                        format!(
                            "; {} is not exactly one value: {}",
                            ty,
                            occurrence_operand_hint(ty)
                        )
                    })
                    .unwrap_or_default();
                self.error(
                    "type-mismatch",
                    format!(
                        "Binary operator {:?} cannot be applied to types {} and {}{}",
                        op, lhs_ty, rhs_ty, hint
                    ),
                    span,
                );
                Type::Error
            }

            // Comparison: T × T → bool (where T supports comparison). Two numeric operands compare
            // at the narrowest type both widen to. Two cases of one union are comparable for
            // equality with each other, since a value of that union is either of them; union
            // cases have no order, so the relational operators stay rejected.
            Eq | Ne | Lt | Le | Gt | Ge => {
                // Ordering is defined on exactly one value per side; a value that may be empty or
                // may be many has no order, and the runtime would fail on it.
                if matches!(op, Lt | Le | Gt | Ge)
                    && (!lhs_ty.occurrence().is_one() || !rhs_ty.occurrence().is_one())
                {
                    let hint = if lhs_ty.admits_many() || rhs_ty.admits_many() {
                        "compare the items inside a `for`"
                    } else {
                        "supply a value with `??` first"
                    };
                    self.error(
                        "type-mismatch",
                        format!(
                            "Cannot apply {} to {} and {}: it orders exactly one value on each \
                             side; {}",
                            binop_spelling(op),
                            lhs_ty,
                            rhs_ty,
                            hint
                        ),
                        span,
                    );
                    return Type::Error;
                }
                if let Some((a, b)) = numeric_pair {
                    if Primitive::numeric_promotion(a, b).is_some() {
                        return Type::boolean();
                    }
                    self.error(
                        "type-mismatch",
                        format!(
                            "Cannot compare {} and {}: neither converts to the other without \
                             loss, so the conversion is not implicit",
                            lhs_ty, rhs_ty
                        ),
                        span,
                    );
                    return Type::Error;
                }
                let sibling_cases = matches!(op, Eq | Ne)
                    && matches!(
                        (&lhs_ty, &rhs_ty),
                        (Type::UnionCase(lhs_case), Type::UnionCase(rhs_case))
                            if lhs_case.shares_union_with(rhs_case)
                    );
                if sibling_cases
                    || self.type_satisfies_expected(&lhs_ty, &rhs_ty)
                    || self.type_satisfies_expected(&rhs_ty, &lhs_ty)
                    || (matches!(op, Eq | Ne) && self.items_comparable(&lhs_ty, &rhs_ty))
                {
                    Type::boolean()
                } else {
                    // Two union values compare for equality only, so writing the case out would
                    // not make an ordering work.
                    let hint = if matches!(op, Eq | Ne) {
                        let hidden_case = self.hidden_case_hint(rhs, &lhs_ty, None)
                            + &self.hidden_case_hint(lhs, &rhs_ty, None);
                        if hidden_case.is_empty() {
                            self.implicit_comparison_hint(&lhs_ty, &rhs_ty)
                                .or_else(|| self.implicit_comparison_hint(&rhs_ty, &lhs_ty))
                                .unwrap_or_default()
                        } else {
                            hidden_case
                        }
                    } else {
                        String::new()
                    };
                    self.error(
                        "type-mismatch",
                        format!("Cannot compare types {} and {}{hint}", lhs_ty, rhs_ty),
                        span,
                    );
                    Type::Error
                }
            }

            // Logical: boolean × boolean → boolean
            And | Or => {
                if lhs_ty == Type::boolean() && rhs_ty == Type::boolean() {
                    Type::boolean()
                } else {
                    self.error(
                        "type-mismatch",
                        format!(
                            "Logical operator {:?} requires boolean operands, found {} and {}",
                            op, lhs_ty, rhs_ty
                        ),
                        span,
                    );
                    Type::Error
                }
            }
        }
    }

    /// Types a literal operand by the other operand's numeric type, if it is one.
    ///
    /// <para>`None` when `operand` is not a numeric literal or `other` is not numeric, so the
    /// operand keeps the type it has. `Some(Ok(ty))` is the type the literal now has, and
    /// `Some(Err(()))` means it could not take the type — out of range, or not exact — and the
    /// diagnostic is already reported.</para>
    fn convert_literal_operand(
        &mut self,
        op: ast::BinOp,
        operand: ExprId,
        other: &Type,
        span: TextSpan,
    ) -> Option<Result<Type, ()>> {
        // Equality compares every value as a sequence, so a literal beside `float32?` or
        // `int32+` is typed by that side's item type; every other operator takes exactly one.
        let other = if matches!(op, ast::BinOp::Eq | ast::BinOp::Ne) {
            other.item()
        } else {
            other
        };
        if !matches!(other, Type::Primitive(primitive) if primitive.is_numeric()) {
            return None;
        }
        let context = format!("An operand of {}", binop_spelling(op));
        match self.convert_literals(operand, other, span, &context)? {
            true => Some(Ok(self
                .env
                .get_expr_type(operand)
                .cloned()
                .unwrap_or(Type::Error))),
            false => Some(Err(())),
        }
    }

    /// Types a `+` as string concatenation when either operand is a string.
    ///
    /// <para>`None` when neither operand is a string, so the caller reports the addition as it
    /// would any other mistyped one. With a string operand, the other must be a string or a
    /// stringifiable primitive — a number or a boolean — and is recorded for its text conversion;
    /// anything else is rejected naming its type. A value that admits zero or many is among the
    /// rejected: there is no one text a missing value, or several, obviously has.</para>
    fn infer_concatenation(
        &mut self,
        expr_id: ExprId,
        lhs: ExprId,
        lhs_ty: &Type,
        rhs: ExprId,
        rhs_ty: &Type,
        span: TextSpan,
    ) -> Option<Type> {
        let string = Type::string();
        if lhs_ty != &string && rhs_ty != &string {
            return None;
        }

        let mut accepted = true;
        for (operand, ty) in [(lhs, lhs_ty), (rhs, rhs_ty)] {
            if ty == &string {
                continue;
            }
            match Self::stringifiable_primitive(ty) {
                Some(primitive) => {
                    self.string_conversions
                        .text_conversions
                        .insert(operand, primitive);
                }
                None => {
                    let message = if !ty.occurrence().is_one() {
                        format!(
                            "Cannot join {} to a string with +: + takes exactly one value on each \
                             side; {}",
                            ty,
                            occurrence_operand_hint(ty)
                        )
                    } else {
                        format!(
                            "Cannot join {} to a string with +: only a string, a number or a \
                             boolean has a text form",
                            ty
                        )
                    };
                    self.error("type-mismatch", message, span);
                    accepted = false;
                }
            }
        }
        if !accepted {
            return Some(Type::Error);
        }
        self.string_conversions.concatenations.insert(expr_id);
        Some(string)
    }

    /// The HIR name of `ty` when it is a primitive with a canonical text form.
    fn stringifiable_primitive(ty: &Type) -> Option<ast::PrimitiveType> {
        match ty.unconstrained() {
            Type::Primitive(primitive) if primitive.is_stringifiable() => primitive.hir_type(),
            _ => None,
        }
    }

    /// Infers the result type of a unary operation.
    fn infer_unop(
        &mut self,
        op: ast::UnOp,
        operand: &Type,
        span: nx_diagnostics::TextSpan,
    ) -> Type {
        if operand.is_error() {
            return Type::Error;
        }
        let hint = if operand.occurrence().is_one() {
            String::new()
        } else {
            format!(
                "; {} is not exactly one value: {}",
                operand,
                occurrence_operand_hint(operand)
            )
        };

        match op {
            ast::UnOp::Neg => {
                if let Type::Primitive(p) = operand {
                    if p.is_numeric() {
                        return operand.clone();
                    }
                }
                self.error(
                    "type-mismatch",
                    format!(
                        "Negation requires a numeric type, found {}{}",
                        operand, hint
                    ),
                    span,
                );
                Type::Error
            }
            ast::UnOp::Not => {
                if operand == &Type::boolean() {
                    Type::boolean()
                } else {
                    self.error(
                        "type-mismatch",
                        format!("Logical NOT requires boolean, found {}{}", operand, hint),
                        span,
                    );
                    Type::Error
                }
            }
        }
    }

    /// Infers a call of a function, and says of its errors which are its own, for the hint that the
    /// union expected there has a case of the function's name.
    fn infer_function_call(
        &mut self,
        expr: ExprId,
        func: ExprId,
        args: &[ExprId],
        span: TextSpan,
    ) -> Type {
        let func_ty = self.infer_expr(func);
        let before = self.diagnostics.len();

        // A function reference value cannot be called at all: its parameters are not
        // stated, so no argument could be checked.
        if func_ty.item().is_any_function() {
            let name = match self.expr(func) {
                ast::Expr::Ident(name) => Some(name.clone()),
                _ => None,
            };
            self.report_function_reference_call(name.as_ref(), &func_ty, span);
            self.record_call_error(expr, before);
            for arg in args {
                self.infer_expr(*arg);
            }
            return Type::Error;
        }

        // An element-style function binds its arguments by name only: its signature
        // lists them as attributes, in no order a caller is meant to rely on. Any
        // other declared function takes them by position.
        let declared = self.declared_function_callee(func);

        // A function-typed value is called as an element, never by position: the
        // value's own declaration may order — or omit — parameters differently from
        // the type, so positions would mean nothing at run time.
        let value_params = match &declared {
            Some(_) => None,
            None => func_ty
                .item()
                .function_parts()
                .map(|(params, _)| params.to_vec()),
        };
        if let Some(params) = value_params {
            self.report_function_value_call(func, &params, span);
            self.record_call_error(expr, before);
            for arg in args {
                self.infer_expr(*arg);
            }
            return Type::Error;
        }

        if let Some(callee) = declared
            .as_ref()
            .filter(|callee| callee.form == nx_hir::FunctionForm::Element)
        {
            let form = std::iter::once(format!("<{}", callee.name))
                .chain(callee.params.iter().map(|(name, _)| format!("{name}=...")))
                .collect::<Vec<_>>()
                .join(" ")
                + " />";
            self.error(
                "positional-call-of-element-function",
                format!(
                    "'{}' is declared in element style, so its arguments bind by \
                     name; call it as an element, {form}",
                    callee.name
                ),
                span,
            );
            self.record_call_error(expr, before);
            for arg in args {
                self.infer_expr(*arg);
            }
            return Type::Error;
        }

        // A call may leave off the trailing parameters a caller may omit; the function
        // fills each with its default, or with empty.
        let required = declared.as_ref().map(|callee| {
            callee
                .params
                .iter()
                .rposition(|(_, omissible)| !omissible)
                .map_or(0, |last| last + 1)
        });

        // Infer argument types
        let arg_tys: Vec<_> = args.iter().map(|arg| self.infer_for_site(*arg)).collect();

        let before = self.diagnostics.len();
        let ty = self.infer_call(func, &func_ty, args, &arg_tys, required, span);
        self.record_call_error(expr, before);
        ty
    }

    /// Infers the result type of a function call. `required` is how many leading arguments the
    /// call must supply when the callee is a declaration that lets trailing ones be omitted;
    /// otherwise every parameter is required.
    fn infer_call(
        &mut self,
        func: ExprId,
        func_ty: &Type,
        args: &[ExprId],
        arg_tys: &[Type],
        required: Option<usize>,
        span: nx_diagnostics::TextSpan,
    ) -> Type {
        // A call that cannot be checked has already reported what is wrong with it. Adding a
        // second diagnostic about its arguments would point the author at something downstream of
        // the thing they actually have to fix.
        if func_ty.is_error() {
            return Type::Error;
        }

        match func_ty {
            Type::Function { params, ret } => {
                // Check argument count
                let required = required.unwrap_or(params.len()).min(params.len());
                let names: Vec<&str> = params.iter().map(|param| param.name.as_str()).collect();
                if let Some(problem) = count_problem("argument", &names, required, args.len()) {
                    let callee = match self.flattened_expr_name(func) {
                        Some(name) => format!("'{name}'"),
                        None => "Function".to_string(),
                    };
                    self.error("arg-count-mismatch", format!("{callee} {problem}"), span);
                    for arg in args {
                        self.abandon(*arg);
                    }
                    return Type::Error;
                }

                // Check argument types against each parameter's read type, so an optional
                // parameter accepts `{}` and a `?` value. The argument expression is passed so a
                // literal written there can take the parameter's type.
                for (param, (arg, arg_ty)) in params.iter().zip(args.iter().zip(arg_tys)) {
                    let at = self.expr_span(*arg);
                    self.check_typed_binding_for(
                        Some(*arg),
                        arg_ty,
                        &param.read_type(),
                        at,
                        "type-mismatch",
                        format!("Parameter '{}'", param.name),
                        param.name.as_str(),
                    );
                }

                (**ret).clone()
            }
            Type::AnyFunction { .. } => {
                self.report_function_reference_call(None, func_ty, span);
                Type::Error
            }
            _ => {
                self.error(
                    "not-a-function",
                    format!("Cannot call non-function type {}", func_ty),
                    span,
                );
                Type::Error
            }
        }
    }

    fn infer_member_access(
        &mut self,
        base: ExprId,
        base_ty: &Type,
        member: &Name,
        span: TextSpan,
    ) -> Type {
        // A space splits `?.`, so `x? .m` reads a member of the presence test, a `boolean`.
        if let ast::Expr::Exists { operand, .. } = self.expr(base) {
            let fix = match self.flattened_expr_name(*operand) {
                Some(receiver) => format!("{}?.{}", receiver, member),
                None => format!("?.{}", member),
            };
            self.error(
                "member-access-on-presence-test",
                format!(
                    "A presence test is a boolean, which has no member '{}'; to read a member \
                     of a value that may be empty, write `{}` with no space",
                    member, fix
                ),
                span,
            );
            return Type::Error;
        }
        // A receiver that may be empty is read with `?.`, and a sequence has no members at all:
        // the occurrence is decided here, and the field is read from the item type below.
        match base_ty.occurrence() {
            Occurrence::ONE => {}
            Occurrence::OPTIONAL => {
                // Show the whole access with `?.` when the receiver is a path the author can
                // copy, and the step alone otherwise.
                let fix = match self.flattened_expr_name(base) {
                    Some(receiver) => format!("{}?.{}", receiver, member),
                    None => format!("?.{}", member),
                };
                self.error_involving(
                    "member-access-on-optional",
                    format!(
                        "A value of type {} may be empty, so `.{}` cannot read it; write `{}`, \
                         which is empty when the receiver is empty",
                        base_ty, member, fix
                    ),
                    span,
                    Some(base_ty),
                );
                return Type::Error;
            }
            _ => return self.member_access_on_sequence(base_ty, member, span),
        }
        self.infer_item_member_access(base_ty, member, span)
    }

    /// Types `x?.m`: the member's read type, admitting zero because the receiver may.
    fn infer_optional_member_access(
        &mut self,
        base_ty: &Type,
        member: &Name,
        span: TextSpan,
    ) -> Type {
        match base_ty.occurrence() {
            Occurrence::OPTIONAL => {}
            Occurrence::ONE => {
                if !base_ty.is_error() {
                    self.warn(
                        "unnecessary-optional-step",
                        format!(
                            "A value of type {} is always present, so `?.{}` is unnecessary; \
                             write `.{}`",
                            base_ty, member, member
                        ),
                        span,
                    );
                }
                return self.infer_item_member_access(base_ty, member, span);
            }
            _ => return self.member_access_on_sequence(base_ty, member, span),
        }
        let member_ty = self.infer_item_member_access(base_ty.item(), member, span);
        if member_ty.is_error() {
            return member_ty;
        }
        member_ty.with_occurrence(member_ty.occurrence().join(Occurrence::OPTIONAL))
    }

    /// Rejects `.m` and `?.m` on a `+` or `*` receiver, which has no members.
    fn member_access_on_sequence(&mut self, base_ty: &Type, member: &Name, span: TextSpan) -> Type {
        if base_ty.is_error() {
            return Type::Error;
        }
        self.error_involving(
            "member-access-on-sequence",
            format!(
                "A value of type {} is a sequence, which has no members; read `.{}` from each \
                 item with `for`",
                base_ty, member
            ),
            span,
            Some(base_ty),
        );
        Type::Error
    }

    /// The read type of `member` on an exactly-one receiver: a record's field at its read type
    /// (`T?` for a field declared `p?:T`), a union's shared field, or a case's field.
    fn infer_item_member_access(&mut self, base_ty: &Type, member: &Name, span: TextSpan) -> Type {
        match base_ty {
            Type::Union(union_ty) => {
                if let Some(ty) =
                    self.union_shared_field_type(&union_ty.name, union_ty.origin(), member)
                {
                    return ty;
                }

                if self.union_has_case_field(&union_ty.name, union_ty.origin(), member) {
                    self.error(
                        "union-case-field-requires-narrowing",
                        format!(
                            "Field '{}' is case-specific on union '{}' and requires narrowing",
                            member, union_ty.name
                        ),
                        span,
                    );
                    Type::Error
                } else {
                    self.error(
                        "unknown-union-field",
                        format!("Union '{}' has no shared field '{}'", union_ty.name, member),
                        span,
                    );
                    Type::Error
                }
            }
            Type::UnionCase(case_ty) => self
                .union_case_field_type(&case_ty.union, case_ty.origin(), &case_ty.case, member)
                .unwrap_or_else(|| {
                    self.error(
                        "unknown-union-case-field",
                        format!(
                            "Union case '{}.{}' has no field '{}'",
                            case_ty.union, case_ty.case, member
                        ),
                        span,
                    );
                    Type::Error
                }),
            // A record's field, reached through the effective shape so an inherited field is
            // found as readily as a declared one. Each field's type is resolved in the module that
            // declared *that field*, which is not always the module the record itself came from.
            Type::Named(named) => {
                let Ok(Some(shape)) = self.record_shape_of(named) else {
                    return self.unknown_member(member, span, base_ty);
                };
                let Some(field) = shape.fields.iter().find(|field| field.name == *member) else {
                    let known = shape
                        .fields
                        .iter()
                        .map(|field| field.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ");
                    self.error(
                        "unknown-record-field",
                        format!(
                            "Record '{}' has no field '{}'; it has: {}",
                            named.name, member, known
                        ),
                        span,
                    );
                    return Type::Error;
                };
                let declaring_module = field.module_identity.clone();
                let field_ty = field.ty.clone();
                // Every field of an update record may be absent, and an absent field reads as
                // the empty value, so each reads as an optional field does whatever the target
                // declared. Absent and cleared read alike; `changed` tells them apart.
                let is_update = self
                    .record_definition_for(named)
                    .is_some_and(|record| matches!(record.kind, nx_hir::RecordKind::Update { .. }));
                let optional = field.optional || is_update;
                let declared = if named.args().is_empty() {
                    self.type_from_type_ref_in_quietly(Some(&declaring_module), &field_ty)
                } else {
                    // Reading a field of an instantiation gives the field's declared type with
                    // each parameter replaced by its argument, which is what binding the
                    // parameters into the scope the annotation resolves in does in one step.
                    let mut scope: FxHashMap<Name, Type> = named.args().iter().cloned().collect();
                    let params = named
                        .args()
                        .iter()
                        .map(|(param, _)| param.clone())
                        .collect::<Vec<_>>();
                    self.bind_parameter_property_unions(&mut scope, &params, None);
                    let previous_scope = std::mem::replace(&mut self.type_parameter_scope, scope);
                    let ty = self.type_from_type_ref_in_quietly(Some(&declaring_module), &field_ty);
                    self.type_parameter_scope = previous_scope;
                    ty
                };
                // A field declared `p?:T` reads as `T?`, and `p?:T+` as `T*`; so does any field
                // of an update record.
                read_type(&declared, optional)
            }
            Type::Error => Type::Error,
            _ => self.unknown_member(member, span, base_ty),
        }
    }

    /// Reports a member access on a value whose type has no such member.
    fn unknown_member(&mut self, member: &Name, span: TextSpan, base_ty: &Type) -> Type {
        self.error_involving(
            "unknown-member",
            format!("A value of type {} has no member '{}'", base_ty, member),
            span,
            Some(base_ty),
        );
        Type::Error
    }

    /// Returns the union declaration a resolved union type denotes.
    ///
    /// <para>A resolved `Type::Union` or `Type::UnionCase` already names one declaration, so the
    /// entry is selected by that declaration. Looking it up by spelling alone would let a
    /// same-named union visible here answer for a foreign one — the capture that carrying an
    /// origin exists to prevent. A foreign entry is addressed by its origin outright. The local
    /// map is keyed by the name this module reaches a union under, so there the name is tried
    /// first, because it is the common case and reaches the same entry, and a scan covers a
    /// collision.</para>
    fn union_entry_for(
        &self,
        union_name: &Name,
        union_origin: Option<&DeclaringOrigin>,
    ) -> Option<&UnionEntry> {
        let denotes = |entry: &&UnionEntry| {
            nx_hir::same_declaration(
                entry.origin.as_ref(),
                &entry.def.name,
                union_origin,
                union_name,
            )
        };

        self.union_defs
            .get(union_name)
            .filter(denotes)
            .or_else(|| {
                union_origin
                    .and_then(|origin| self.foreign_union_defs.get(origin))
                    .filter(denotes)
            })
            .or_else(|| self.union_defs.values().find(denotes))
    }

    /// The type of a field every case of a union shares, through the union's abstract base.
    ///
    /// <para>The base is a name the union's own module wrote, so it is resolved there, and each
    /// inherited field's type is resolved in the module that declared that field. Resolving either
    /// here would let an unrelated local record supply the fields of a foreign union.</para>
    fn union_shared_field_type(
        &mut self,
        union_name: &Name,
        union_origin: Option<&DeclaringOrigin>,
        member: &Name,
    ) -> Option<Type> {
        let entry = self.union_entry_for(union_name, union_origin)?;
        let base_name = entry.def.base.clone()?;
        let declaring_module = entry
            .origin
            .as_ref()
            .map(|origin| origin.module_identity().to_string());
        let fields = self.union_base_fields(declaring_module.as_deref(), &base_name);

        let field = fields.iter().find(|field| field.name == *member)?;
        let field_module = field.module_identity.clone();
        let field_ty = field.ty.clone();
        let optional = field.optional;
        let declared = self.type_from_type_ref_in_quietly(Some(&field_module), &field_ty);
        Some(read_type(&declared, optional))
    }

    /// The fields a union's cases inherit from `base`, the abstract record that the module
    /// `declaring_module` named as the union's base.
    fn union_base_fields(
        &self,
        declaring_module: Option<&str>,
        base: &Name,
    ) -> Vec<nx_hir::EffectiveField> {
        let origin = declaring_module.and_then(|module| self.record_origin_in(module, base));
        match origin.as_ref() {
            Some(origin) => nx_hir::effective_record_shape_at(self.module, origin),
            None => effective_record_shape_for_name(self.module, base),
        }
        .ok()
        .flatten()
        .map(|shape| shape.fields)
        .unwrap_or_default()
    }

    fn union_has_case_field(
        &self,
        union_name: &Name,
        union_origin: Option<&DeclaringOrigin>,
        member: &Name,
    ) -> bool {
        self.union_entry_for(union_name, union_origin)
            .map(|entry| {
                entry
                    .def
                    .cases
                    .iter()
                    .any(|case| case.fields.iter().any(|field| field.name == *member))
            })
            .unwrap_or(false)
    }

    /// The type of a field on one case of a union, shared fields included.
    ///
    /// <para>A case's own field types are written in the union's module, so they are resolved
    /// there rather than here.</para>
    fn union_case_field_type(
        &mut self,
        union_name: &Name,
        union_origin: Option<&DeclaringOrigin>,
        case_name: &Name,
        member: &Name,
    ) -> Option<Type> {
        if let Some(ty) = self.union_shared_field_type(union_name, union_origin, member) {
            return Some(ty);
        }

        let entry = self.union_entry_for(union_name, union_origin)?;
        let declaring_module = entry
            .origin
            .as_ref()
            .map(|origin| origin.module_identity().to_string());
        let union_def = entry.def.clone();
        let case = union_def
            .cases
            .iter()
            .find(|case| case.name == *case_name)?;
        let field = case.fields.iter().find(|field| field.name == *member)?;
        let field_ty = field.ty.clone();
        let optional = field.optional;
        let declared = self.type_from_type_ref_in_quietly(declaring_module.as_deref(), &field_ty);
        Some(read_type(&declared, optional))
    }

    fn infer_record_literal(
        &mut self,
        record: &Name,
        properties: &[ast::RecordLiteralProperty],
        span: TextSpan,
    ) -> Type {
        if let Some(record_def) = self.resolve_record_definition(record) {
            if record_def.is_abstract {
                self.error(
                    "abstract-record-instantiation",
                    format!("Cannot instantiate abstract record '{}'", record_def.name),
                    span,
                );
            }

            let effective_shape = self.effective_record_shape(record).ok().flatten();
            let type_params: Vec<Name> = record_def
                .type_params
                .iter()
                .map(|param| param.name.clone())
                .collect();
            let owner = self.record_origins.get(record).cloned();
            let arguments = (!type_params.is_empty()).then(|| {
                let bindings = properties
                    .iter()
                    .filter(|property| type_params.contains(&property.name))
                    .map(|property| (property.name.clone(), property.value, property.span))
                    .collect();
                self.resolve_record_type_arguments(
                    bindings,
                    record,
                    &type_params,
                    owner.clone(),
                    span,
                )
            });
            let unspecified = arguments
                .as_ref()
                .map(|arguments| arguments.unspecified.clone())
                .unwrap_or_default();
            let is_unspecified = |param: &TypeParameterRef| {
                param.owner == owner && unspecified.contains(&param.name)
            };

            for property in properties {
                // A type-argument binding is not a field; it was resolved above and is removed
                // from the construction once analysis is done.
                if type_params.contains(&property.name) {
                    continue;
                }
                match self.record_field_type_ref(
                    &record_def,
                    effective_shape.as_ref(),
                    &property.name,
                ) {
                    Some((module, field_ty, optional)) => {
                        // A written value is checked against the field's read type, so an
                        // optional field accepts `{}` and a required one does not.
                        let expected = self.under_type_arguments(arguments.as_ref(), |this| {
                            read_type(
                                &this.type_from_type_ref_in_quietly(module.as_deref(), &field_ty),
                                optional,
                            )
                        });
                        let actual = self.infer_for_site(property.value);
                        // A field typed by a parameter the construction left unbound is skipped:
                        // the missing argument is the one real problem and is already reported.
                        if expected.find_parameter(&is_unspecified).is_some() {
                            continue;
                        }
                        self.check_typed_binding_for(
                            Some(property.value),
                            &actual,
                            &expected,
                            property.span,
                            "record-field-type-mismatch",
                            format!("Record field '{}' on '{}'", property.name, record),
                            property.name.as_str(),
                        );
                    }
                    None => {
                        self.error(
                            "unknown-record-field",
                            format!("Record '{}' has no field '{}'", record, property.name),
                            property.span,
                        );
                    }
                }
            }

            // A field that is not written binds its default, or the empty value when it is
            // optional; otherwise it is missing. A field whose declared type admits zero was
            // rejected at the declaration and reads as marked, as an element's property does.
            let required: Vec<Name> = match effective_shape.as_ref() {
                Some(shape) => shape
                    .fields
                    .iter()
                    .filter(|field| {
                        field.is_required
                            && !self
                                .type_from_type_ref_in_quietly(
                                    Some(&field.module_identity),
                                    &field.ty,
                                )
                                .admits_zero()
                    })
                    .map(|field| field.name.clone())
                    .collect(),
                None => record_def
                    .properties
                    .iter()
                    .filter(|field| {
                        field.default.is_none()
                            && !field.optional
                            && !self
                                .type_from_type_ref_in_quietly(None, &field.ty)
                                .admits_zero()
                    })
                    .map(|field| field.name.clone())
                    .collect(),
            };
            for name in required {
                if !properties.iter().any(|property| property.name == name) {
                    self.error(
                        "missing-property",
                        format!("Element '{}' requires property '{}'", record, name),
                        span,
                    );
                }
            }

            let resolved = arguments.map(|arguments| {
                self.consumed_type_arguments.extend(arguments.consumed);
                arguments.resolved
            });
            match (self.nominal_named_type(record), resolved) {
                (Type::Named(named), Some(resolved)) => Type::Named(named.with_args(resolved)),
                (ty, _) => ty,
            }
        } else {
            self.nominal_named_type(record)
        }
    }

    /// The module that declares a record field, where the shape tells it, the field's declared type
    /// reference, and whether it carries the `?` mark.
    fn record_field_type_ref(
        &self,
        record_def: &nx_hir::RecordDef,
        effective_shape: Option<&nx_hir::EffectiveRecordShape>,
        name: &Name,
    ) -> Option<(Option<String>, ast::TypeRef, bool)> {
        if let Some(shape) = effective_shape {
            return shape
                .fields
                .iter()
                .find(|field| field.name == *name)
                .map(|field| {
                    let module = Some(field.module_identity.clone());
                    (module, field.ty.clone(), field.optional)
                });
        }

        record_def
            .properties
            .iter()
            .find(|field| field.name == *name)
            .map(|field| (None, field.ty.clone(), field.optional))
    }

    fn infer_element_expression(
        &mut self,
        element_id: ElementId,
        element: &nx_hir::Element,
        span: TextSpan,
    ) -> Type {
        self.record_prop_name_use(&element.tag);
        let value = self.tag_value(element);
        // A tag that names a value of a function reference type is an attempt to call it, and is
        // reported as that rather than falling through to an element with no declaration.
        if let Some(ty) = value.as_ref().filter(|ty| ty.item().is_any_function()) {
            self.report_function_reference_call(Some(&element.tag), ty, span);
            return self.infer_rejected_element(element);
        }

        // A tag that is a function-typed value — a prop, a parameter, a `let`, a field or an
        // environment value — is a call of that value: every parameter of the type is required,
        // since the value's own declaration may need any of them, and an argument the type lacks
        // has nowhere to go.
        if let Some((params, ret)) = value.as_ref().and_then(|ty| ty.item().function_parts()) {
            let ty = value.as_ref().expect("the function type was found in it");
            if !ty.occurrence().is_one() {
                self.report_uncertain_tag(&element.tag, ty, element.tag_span);
                return self.infer_rejected_element(element);
            }
            let (params, ret) = (params.to_vec(), ret.clone());
            let content_property = params
                .iter()
                .find(|param| param.is_content)
                .map(|param| param.name.clone());
            let spec = ElementBindingSpec {
                content_property: content_property.clone(),
                properties: params
                    .iter()
                    .map(|param| {
                        (
                            param.name.clone(),
                            ElementPropertySpec::new(param.read_type(), !param.optional),
                        )
                    })
                    .collect(),
                handler_properties: FxHashSet::default(),
                type_parameters: FxHashSet::default(),
            };
            self.check_element_bindings(element_id, element, span, &spec);
            let call = FunctionValueCall {
                ty: ty.clone(),
                content: content_property,
            };
            self.function_value_calls.insert(element_id, call);
            return ret;
        }

        if let Some(function) = self.resolve_function_definition(&element.tag) {
            let declaring_module = function.module_identity().to_string();
            let origin = function.declaring_origin();
            match function {
                ResolvedPreparedItem::Raw {
                    item: Item::Function(function),
                    ..
                } => {
                    self.check_element_bindings_against_function(
                        element_id,
                        element,
                        &function,
                        span,
                        Some(declaring_module.as_str()),
                    );
                    return self.function_result(&origin);
                }
                ResolvedPreparedItem::Imported { item, .. } => {
                    if let Some(function) = interface_function_signature(&item) {
                        let declaring_module = item.module_identity.clone();
                        let spec =
                            self.build_element_binding_spec(function.params.iter().map(|param| {
                                DeclaredProperty {
                                    module: Some(declaring_module.as_str()),
                                    name: &param.name,
                                    ty: &param.ty,
                                    is_content: param.is_content,
                                    is_required: !param.is_omissible(),
                                    optional: param.optional,
                                }
                            }));
                        self.check_element_bindings(element_id, element, span, &spec);
                        return self.function_result(&origin);
                    }
                }
                _ => {}
            }
        }

        if let Some(component) = self.resolve_component_definition(&element.tag) {
            let declaring_module = component.module_identity().to_string();
            match component {
                ResolvedPreparedItem::Raw {
                    item: Item::Component(component),
                    ..
                } => {
                    if component.is_abstract {
                        self.error(
                            "abstract-component-instantiation",
                            format!("Cannot instantiate abstract component '{}'", component.name),
                            span,
                        );
                    }
                    self.check_element_bindings_against_component(
                        element_id,
                        element,
                        &component,
                        span,
                        Some(declaring_module.as_str()),
                    );
                    return self.nominal_named_type(&element.tag);
                }
                ResolvedPreparedItem::Imported { item, .. } => {
                    if let Some(component) = interface_component(&item) {
                        if component.is_abstract {
                            self.error(
                                "abstract-component-instantiation",
                                format!(
                                    "Cannot instantiate abstract component '{}'",
                                    component.name
                                ),
                                span,
                            );
                        }
                        self.check_element_bindings_against_component(
                            element_id,
                            element,
                            &component,
                            span,
                            Some(declaring_module.as_str()),
                        );
                        return self.nominal_named_type(&element.tag);
                    }
                }
                _ => {}
            }
        }

        if let Some((declaring_module, record_def)) =
            self.resolve_record_definition_with_origin(&element.tag)
        {
            if record_def.is_abstract {
                self.error(
                    "abstract-record-instantiation",
                    format!("Cannot instantiate abstract record '{}'", record_def.name),
                    span,
                );
            }
            return self.check_element_bindings_against_record(
                element_id,
                element,
                &record_def,
                span,
                Some(declaring_module.as_str()),
            );
        }

        self.resolve_union_case_alias(&element.tag);
        if let Some((entry, case)) = self.union_case_from_qualified_name(&element.tag) {
            let entry = entry.clone();
            let case = case.clone();
            let declaring_module = entry
                .origin
                .as_ref()
                .map(|origin| origin.module_identity().to_string());
            self.check_element_bindings_against_union_case(
                element_id,
                element,
                &entry.def,
                &case,
                span,
                declaring_module.as_deref(),
            );
            return entry.case_type(case.name);
        }

        if let Some(value) = element.tag_value {
            self.report_value_tag(&element.tag, value, element.tag_span);
            return self.infer_rejected_element(element);
        }
        self.report_unresolved_derived_tag(&element.tag, span);

        // A tag that resolves to nothing has no binding contract, so there is nothing to check the
        // element's properties and content against. Every expression written inside it is still an
        // expression, though, and the four resolved paths above infer theirs as a side effect of
        // checking bindings. Infer these on their own terms so that the absent tag is the only
        // thing left unchecked, and so that the recorded types reach callers reading the type
        // environment.
        let property_paths = self.infer_unbound_properties(element);
        // Supplying one property twice is a defect in the element, not in its contract, so it is
        // reported here as it is on every resolved path: the absent tag is the only thing left
        // unchecked.
        self.report_duplicate_property_paths(&property_paths, &element.tag);
        let content = Name::new("content");
        let body = (!element.content.is_empty()).then_some(&content);
        self.resolve_spreads(&property_paths, None, &element.tag, body);
        if !element.content.is_empty()
            && property_paths.iter().any(|path| {
                path.written()
                    .any(|property| property.key.as_str() == "content")
            })
        {
            self.error("intrinsic-content-conflict",
                "an intrinsic element cannot have both a 'content' property and element body content".to_string(),
                span);
        }

        for content in &element.content {
            self.infer_expr(*content);
        }

        self.nominal_named_type(&element.tag)
    }

    /// The type of the value that an element's tag is, when it is one that it could call: a binding
    /// for a tag of one name, and the path that a dotted tag spells when it starts with a value.
    /// The type is the one the same words have as an expression, narrowing included.
    ///
    /// <para>`None` for a declared function's own name, whose tag calls the declaration. A path
    /// with no function in it reports nothing here, since the tag may still name a
    /// declaration.</para>
    fn tag_value(&mut self, element: &nx_hir::Element) -> Option<Type> {
        let Some(value) = element.tag_value else {
            let ty = self.env.lookup(&element.tag)?.clone();
            let is_declared = self.resolve_function_definition(&element.tag).is_some();
            if is_declared && !self.is_local(&element.tag) {
                return None;
            }
            let path = [element.tag.clone()];
            return Some(self.narrowed_type(&path).unwrap_or(ty));
        };
        let reported = self.diagnostics.len();
        let ty = self.infer_expr(value);
        if ty.item().is_any_function() || ty.item().function_parts().is_some() {
            return Some(ty);
        }
        self.diagnostics.truncate(reported);
        None
    }

    /// Whether `name` is a parameter, a prop or another binding below the module's own.
    fn is_local(&self, name: &Name) -> bool {
        self.env.binding_depth(name).is_some_and(|depth| depth > 1)
    }

    /// Reports a tag whose function may be empty, or several.
    fn report_uncertain_tag(&mut self, tag: &Name, ty: &Type, span: TextSpan) {
        let message = if ty.admits_many() {
            format!(
                "`{tag}` is a {ty}, which can be several functions, so it can't be used as a tag; \
                 draw each with `for`, as in `for item in {tag} {{ <item ... /> }}`"
            )
        } else {
            format!(
                "`{tag}` may be empty, so it can't be used as a tag; test it first, as in \
                 `if {tag}? {{ <{tag} ... /> }}`"
            )
        };
        self.error("tag-may-be-empty", message, span);
    }

    /// Reports a dotted tag that starts with a value and is neither a function nor the name of a
    /// declaration: with what is wrong with the path, or with what it is.
    fn report_value_tag(&mut self, tag: &Name, value: ExprId, span: TextSpan) {
        let ty = self.infer_expr(value);
        if !ty.is_error() {
            self.error(
                "tag-not-a-function",
                format!(
                    "`{tag}` is a value of type {ty}, so it can't be used as a tag; a tag that \
                     starts with a value calls a function"
                ),
                span,
            );
        }
    }

    /// Infers what a rejected element holds. Nothing states what its arguments bind to, so they are
    /// inferred on their own terms, as they are for a tag that resolves to nothing.
    fn infer_rejected_element(&mut self, element: &nx_hir::Element) -> Type {
        self.infer_unbound_properties(element);
        for content in &element.content {
            self.infer_expr(*content);
        }
        Type::Error
    }

    /// Reports an unresolved tag spelled like a derived record, which is never a host element.
    ///
    /// <para>`X.Update` that did not resolve names a declaration with no update record: a derived
    /// declaration, since those have none of their own, a component without state when `X` is its
    /// state record, or nothing at all. `X.State` that did not resolve names a component without
    /// state, or something that is not a component. Inside a component, lowering already rewrote
    /// a bare `State` to the component's qualified state record, so a bare `State` inside a
    /// component without state arrives here as that qualified name, and this is the one diagnostic
    /// it gets. A bare `Update` is an ordinary name; when nothing declares it, the diagnostic
    /// points to the spelling meant.</para>
    fn report_unresolved_derived_tag(&mut self, tag: &Name, span: TextSpan) {
        if tag.as_str() == nx_hir::UPDATE_RECORD_SUFFIX {
            let message = match self.stateful_current_component() {
                Some(component) => format!(
                    "Unknown element 'Update'; to change the state of component '{}', write '<State.Update ... />'",
                    component
                ),
                None => "Unknown element 'Update'; to patch a record, write the qualified form, as in '<Type.Update ... />'"
                    .to_string(),
            };
            self.error("unknown-bare-update", message, span);
            return;
        }
        if let Some(message) = self.unresolved_derived_name_message(tag.as_str()) {
            let code = if nx_hir::is_state_record_name(tag.as_str()) {
                "unknown-state-record"
            } else if nx_hir::is_props_record_name(tag.as_str()) {
                "unknown-props-record"
            } else {
                "unknown-update-record"
            };
            self.error(code, message, span);
        }
    }

    /// The component being checked, when it declares state.
    fn stateful_current_component(&mut self) -> Option<Name> {
        let component = self.current_component.clone()?;
        let state = nx_hir::state_record_name(component.as_str());
        self.declared_named_type(&state).map(|_| component)
    }

    /// Says why `name`, spelled like a derived update record, property union, state record or
    /// props record, reaches nothing; `None` when it is not spelled like one.
    fn unresolved_derived_name_message(&mut self, name: &str) -> Option<String> {
        let (target, kind) = if let Some(target) = name.strip_suffix(".Update") {
            (target, "update record")
        } else if let Some(target) = name.strip_suffix(".Property") {
            (target, "property union")
        } else if let Some(target) = name.strip_suffix(".State") {
            (target, "state record")
        } else {
            (name.strip_suffix(".Props")?, "props record")
        };
        if target.is_empty() {
            return None;
        }
        if self.type_parameter_scope.contains_key(&Name::new(target)) {
            return Some(format!(
                "Unknown type '{}': '{}' is a type parameter, and only a record's own type parameter has a derived name, its property union '{}.Property', in the record's field types",
                name, target, target
            ));
        }
        if kind == "props record" {
            let target_name = Name::new(target);
            if self.resolve_component_definition(&target_name).is_some() {
                // The component and its props record both exist; it was only not reached here.
                return None;
            }
            let reason = if self.resolve_record_definition(&target_name).is_some()
                || self.is_property_union(&target_name)
            {
                format!(
                    "only a component has a props record, and '{}' is not one",
                    target
                )
            } else {
                format!("'{}' is not a component", target)
            };
            return Some(format!("Unknown type '{}': {}", name, reason));
        }
        let target_name = Name::new(target);
        let record = self.resolve_record_definition(&target_name);
        let own = |of: &str| if of == kind { " of their own" } else { "" };
        let reason = match record.as_ref().map(|record| &record.kind) {
            Some(nx_hir::RecordKind::Update { .. }) => format!(
                "'{}' is an update record, and update records have no {}{}",
                target,
                kind,
                own("update record")
            ),
            // A state record has an update record and a property union like any record.
            Some(nx_hir::RecordKind::State { .. }) if kind == "state record" => format!(
                "'{}' is a state record, and state records have no state record of their own",
                target
            ),
            _ if self.is_property_union(&target_name) => format!(
                "'{}' is a property union, and property unions have no {}{}",
                target,
                kind,
                own("property union")
            ),
            _ => {
                let stateless_component = if kind == "state record" {
                    Some(target)
                } else {
                    target.strip_suffix(".State")
                }
                .filter(|component| {
                    self.resolve_component_definition(&Name::new(component))
                        .is_some()
                });
                if let Some(component) = stateless_component {
                    format!(
                        "component '{}' declares no state, so it has no state record",
                        component
                    )
                } else if kind == "state record" {
                    format!("'{}' is not a component with state", target)
                } else if record.is_none()
                    && self.resolve_component_definition(&target_name).is_some()
                {
                    // A component is not a record, so only its state and props records have these.
                    let state = nx_hir::state_record_name(target);
                    if self.resolve_record_definition(&state).is_none() {
                        let props = nx_hir::props_record_name(target);
                        let (suffix, use_) = if kind == "update record" {
                            (nx_hir::UPDATE_RECORD_SUFFIX, "to patch its props")
                        } else {
                            (nx_hir::PROPERTY_UNION_SUFFIX, "to name a prop")
                        };
                        format!(
                            "component '{}' is not a record, so it has no {}; write '{}.{}' {}",
                            target, kind, props, suffix, use_
                        )
                    } else {
                        let (suffix, use_) = if kind == "update record" {
                            (nx_hir::UPDATE_RECORD_SUFFIX, "to patch its state")
                        } else {
                            (nx_hir::PROPERTY_UNION_SUFFIX, "to name a state field")
                        };
                        format!(
                            "component '{}' is not a record, so it has no {}; write '{}.{}' {}",
                            target, kind, state, suffix, use_
                        )
                    }
                } else if record.is_some() {
                    // The target exists and so does its derived declaration; it was only not
                    // reached here.
                    return None;
                } else {
                    format!("'{}' is not a record, action, or component", target)
                }
            }
        };
        Some(format!("Unknown type '{}': {}", name, reason))
    }

    /// Returns true when `name` reaches a derived property union here.
    fn is_property_union(&self, name: &Name) -> bool {
        self.union_defs
            .get(name)
            .is_some_and(|entry| entry.def.property_target().is_some())
    }

    /// Reports a member access whose base is spelled like a property union that resolves to
    /// nothing, and returns whether it did.
    ///
    /// <para>A bare `Property` is an ordinary name: when something declared here is named
    /// `Property`, the access means that, and when nothing is, the diagnostic points to the
    /// spelling meant. `X.Property` that did not resolve names a declaration with no property
    /// union: a derived declaration, a component without state when `X` is its state record, or
    /// nothing at all. Reporting here, at the first member access on the missing union, is what
    /// keeps the access from cascading into a diagnostic about every segment after it.</para>
    fn report_unresolved_property_reference(&mut self, name: &Name, span: TextSpan) -> bool {
        let Some((base, _member)) = name.as_str().rsplit_once('.') else {
            return false;
        };
        let suffix = nx_hir::PROPERTY_UNION_SUFFIX;
        if base == suffix {
            let base_name = Name::new(base);
            if self.env.lookup(&base_name).is_some()
                || self.union_defs.contains_key(&base_name)
                || self.type_aliases.contains_key(&base_name)
                || self.resolve_record_definition(&base_name).is_some()
                || self.resolve_component_definition(&base_name).is_some()
            {
                return false;
            }
            let message = match self.stateful_current_component() {
                Some(component) => format!(
                    "Unknown name 'Property'; to name a state field of component '{}', write 'State.Property.field'",
                    component
                ),
                None => "Unknown name 'Property'; to name a field, write the qualified form for the declaration that has it, as in 'Type.Property.field'"
                    .to_string(),
            };
            self.error("unknown-bare-property", message, span);
            return true;
        }
        if !nx_hir::is_property_union_name(base) || self.union_defs.contains_key(&Name::new(base)) {
            return false;
        }
        let Some(message) = self.unresolved_derived_name_message(base) else {
            return false;
        };
        self.error("unknown-property-union", message, span);
        true
    }

    /// The intrinsic a call's callee names, when the callee is a bare identifier naming one.
    fn intrinsic_callee(&self, func: ExprId) -> Option<UpdateIntrinsic> {
        match self.expr(func) {
            ast::Expr::Ident(name) => UpdateIntrinsic::from_name(name.as_str()),
            _ => None,
        }
    }

    /// Types a call to one of the update intrinsics by rule.
    ///
    /// <para>These are the typing rules the four prelude signatures would state if the language
    /// had generics — `apply<T>(record:T, update:T.Update): T` and its siblings — and nothing
    /// else, so that the day they become declared signatures this is a deletion. "Same `T`" is
    /// decided by declaring origin: `Named.Update` is not `User.Update` even though `User` extends
    /// `Named`, and a same-named record in another module is not this one.</para>
    fn infer_intrinsic_call(
        &mut self,
        intrinsic: UpdateIntrinsic,
        args: &[ExprId],
        span: TextSpan,
    ) -> Type {
        let arg_tys: Vec<_> = args.iter().map(|arg| self.infer_expr(*arg)).collect();
        if arg_tys.len() != intrinsic.arity() {
            self.error(
                "intrinsic-arg-count",
                format!(
                    "Intrinsic '{}' expects {} argument{}, got {}",
                    intrinsic.name(),
                    intrinsic.arity(),
                    if intrinsic.arity() == 1 { "" } else { "s" },
                    arg_tys.len()
                ),
                span,
            );
            return Type::Error;
        }
        if arg_tys.iter().any(Type::is_error) {
            return Type::Error;
        }

        match intrinsic {
            UpdateIntrinsic::Apply => {
                let record = self.intrinsic_record_argument(intrinsic, 0, &arg_tys[0], span);
                let update = self.intrinsic_update_argument(intrinsic, 1, &arg_tys[1], span);
                let (Some(record), Some((update, target))) = (record, update) else {
                    return Type::Error;
                };
                if !self.update_patches_record(&update, &target, &record)
                    || update.args() != record.args()
                {
                    let expected = Type::Named(
                        NamedType::new(nx_hir::update_record_name(record.name.as_str()), None)
                            .with_args(record.args().to_vec()),
                    );
                    self.error(
                        "intrinsic-target-mismatch",
                        format!(
                            "Intrinsic 'apply' takes a record and its own update record: '{}' is not '{}'",
                            Type::Named(update.clone()),
                            expected
                        ),
                        span,
                    );
                    return Type::Error;
                }
                Type::Named(record)
            }
            UpdateIntrinsic::Merge => {
                let first = self.intrinsic_update_argument(intrinsic, 0, &arg_tys[0], span);
                let second = self.intrinsic_update_argument(intrinsic, 1, &arg_tys[1], span);
                let (Some((first, _)), Some((second, _))) = (first, second) else {
                    return Type::Error;
                };
                if first != second {
                    self.error(
                        "intrinsic-target-mismatch",
                        format!(
                            "Intrinsic 'merge' takes two updates of one record: '{}' and '{}' target different records",
                            Type::Named(first.clone()),
                            Type::Named(second.clone())
                        ),
                        span,
                    );
                    return Type::Error;
                }
                Type::Named(first)
            }
            UpdateIntrinsic::Diff => {
                let before = self.intrinsic_record_argument(intrinsic, 0, &arg_tys[0], span);
                let after = self.intrinsic_record_argument(intrinsic, 1, &arg_tys[1], span);
                let (Some(before), Some(after)) = (before, after) else {
                    return Type::Error;
                };
                if before != after {
                    self.error(
                        "intrinsic-target-mismatch",
                        format!(
                            "Intrinsic 'diff' takes two records of one type: '{}' is not '{}'",
                            Type::Named(after.clone()),
                            Type::Named(before.clone())
                        ),
                        span,
                    );
                    return Type::Error;
                }
                if self
                    .record_definition_for(&before)
                    .is_some_and(|record| record.is_abstract)
                {
                    self.error(
                        "intrinsic-argument-type",
                        format!(
                            "Intrinsic 'diff' takes concrete records, and '{}' is abstract",
                            before.name
                        ),
                        span,
                    );
                    return Type::Error;
                }
                let update = self.derived_type_of(&before, nx_hir::update_record_name);
                Self::carry_type_arguments(&before, update)
            }
            UpdateIntrinsic::Changed => {
                let Some((update, target)) =
                    self.intrinsic_update_argument(intrinsic, 0, &arg_tys[0], span)
                else {
                    return Type::Error;
                };
                let property_union = self.property_union_of_update(&update, &target);
                if property_union.is_error() {
                    self.error(
                        "unknown-property-union",
                        format!(
                            "Intrinsic 'changed' yields '{}' cases, but that property union could not be reached from here",
                            nx_hir::property_union_name(target.as_str())
                        ),
                        span,
                    );
                    return Type::Error;
                }
                Type::zero_or_more(property_union)
            }
        }
    }

    /// The record-shaped, non-derived type an intrinsic argument must have, or a diagnostic.
    fn intrinsic_record_argument(
        &mut self,
        intrinsic: UpdateIntrinsic,
        index: usize,
        ty: &Type,
        span: TextSpan,
    ) -> Option<NamedType> {
        if let Type::Named(named) = ty {
            if let Some(record) = self.record_definition_for(named) {
                if record.update_target().is_none() {
                    return Some(named.clone());
                }
            } else if Self::is_derived_record_name(named) {
                // The unknown `X.Update` or `X.State` was already reported where it was written.
                return None;
            }
        }
        self.error(
            "intrinsic-argument-type",
            format!(
                "Argument {} to intrinsic '{}' must be a record or action; found '{}'",
                index + 1,
                intrinsic.name(),
                ty
            ),
            span,
        );
        None
    }

    /// Whether `named` is spelled as a derived update, state or props record, `X.Update`,
    /// `X.State` or `X.Props`.
    fn is_derived_record_name(named: &NamedType) -> bool {
        let name = named.name.as_str();
        nx_hir::is_update_record_name(name)
            || nx_hir::is_state_record_name(name)
            || nx_hir::is_props_record_name(name)
    }

    /// The update-record type an intrinsic argument must have, with the name of the declaration
    /// it patches, or a diagnostic.
    fn intrinsic_update_argument(
        &mut self,
        intrinsic: UpdateIntrinsic,
        index: usize,
        ty: &Type,
        span: TextSpan,
    ) -> Option<(NamedType, Name)> {
        if let Type::Named(named) = ty {
            if let Some(target) = self
                .record_definition_for(named)
                .and_then(|record| record.update_target().cloned())
            {
                return Some((named.clone(), target));
            }
            if Self::is_derived_record_name(named) && self.record_definition_for(named).is_none() {
                // The unknown `X.Update` or `X.State` was already reported where it was written.
                return None;
            }
        }
        self.error(
            "intrinsic-argument-type",
            format!(
                "Argument {} to intrinsic '{}' must be an update record; found '{}'",
                index + 1,
                intrinsic.name(),
                ty
            ),
            span,
        );
        None
    }

    /// Returns true when `update` is the update record of exactly the declaration `record` is.
    ///
    /// <para>The update record's target is a name its own module wrote, so it is resolved there
    /// and compared to the record by declaration rather than by spelling.</para>
    fn update_patches_record(&self, update: &NamedType, target: &Name, record: &NamedType) -> bool {
        let Some(update_origin) = update.origin() else {
            return update.name.as_str()
                == nx_hir::update_record_name(record.name.as_str()).as_str();
        };
        let target_origin = self
            .module
            .resolve_in_module(
                PreparedNamespace::Type,
                update_origin.module_identity(),
                target,
            )
            .map(|resolved| resolved.declaring_origin());
        nx_hir::same_declaration(
            target_origin.as_ref(),
            target,
            record.origin(),
            &record.name,
        )
    }

    /// The type of a declaration derived from `record` — its update record or property union —
    /// reached through the module that declared the record, so it resolves whether or not this
    /// module can spell it.
    fn derived_type_of(&mut self, record: &NamedType, derive: fn(&str) -> Name) -> Type {
        let derived = derive(record.name.as_str());
        if let Some(origin) = record.origin() {
            let module_identity = origin.module_identity().to_string();
            if let Some(ty) = self.nominal_type_in_module(&module_identity, &derived) {
                return ty;
            }
        }
        let mut seen = FxHashSet::default();
        self.resolve_named_type(&derived, &mut seen)
    }

    /// Gives `derived` the type arguments `record` was instantiated with.
    ///
    /// <para>A generic record's update companion declares the same parameters, so `<Range T=int/>`
    /// diffs to `<Range.Update T=int/>` by carrying the arguments across rather than resolving
    /// them again. A non-generic record carries none and the type is unchanged.</para>
    fn carry_type_arguments(record: &NamedType, derived: Type) -> Type {
        match derived {
            Type::Named(named) if record.args().is_empty() => Type::Named(named),
            Type::Named(named) => Type::Named(named.with_args(record.args().to_vec())),
            other => other,
        }
    }

    /// The property union of the declaration `update` patches, resolved in the update record's
    /// own module.
    fn property_union_of_update(&mut self, update: &NamedType, target: &Name) -> Type {
        let property_union = nx_hir::property_union_name(target.as_str());
        if let Some(origin) = update.origin() {
            let module_identity = origin.module_identity().to_string();
            if let Some(ty) = self.nominal_type_in_module(&module_identity, &property_union) {
                return ty;
            }
        }
        match self.union_defs.get(&property_union) {
            Some(entry) => Type::Union(entry.shape()),
            None => Type::Error,
        }
    }

    fn check_element_bindings_against_function(
        &mut self,
        element_id: ElementId,
        element: &nx_hir::Element,
        function: &nx_hir::Function,
        span: TextSpan,
        declaring_module: Option<&str>,
    ) {
        let spec =
            self.build_element_binding_spec(function.params.iter().map(|param| DeclaredProperty {
                module: declaring_module,
                name: &param.name,
                ty: &param.ty,
                is_content: param.is_content,
                is_required: !param.is_omissible(),
                optional: param.optional,
            }));
        self.check_element_bindings(element_id, element, span, &spec);
    }

    /// Checks a use site of a component: its type arguments first, then its value bindings
    /// against the contract those arguments instantiate.
    ///
    /// <para>A type argument is a plain `Name=Type` binding under one of the target's type
    /// parameters. Each is resolved as a type name here, and the contract's prop types are then
    /// resolved with every parameter denoting its argument — or, for a parameter the site left
    /// unbound, the bottom type, so that a site binding nothing typed by the parameter needs no
    /// argument. The arguments are recorded for removal from the element afterwards; below the
    /// checker, nothing sees them.</para>
    ///
    /// <para>Substituting before any binding is checked is deliberate: it is the shape inference
    /// slots into later, by filling the gaps in the argument map from the bound values, with an
    /// explicit argument always winning.</para>
    fn check_element_bindings_against_component(
        &mut self,
        element_id: ElementId,
        element: &nx_hir::Element,
        component: &nx_hir::Component,
        span: TextSpan,
        declaring_module: Option<&str>,
    ) {
        let effective_contract = self
            .effective_component_contract(&element.tag)
            .ok()
            .flatten();
        let type_param_names: Vec<Name> = match effective_contract.as_ref() {
            Some(contract) => contract
                .type_params
                .iter()
                .map(|param| param.name.clone())
                .collect(),
            None => component
                .type_params
                .iter()
                .map(|param| param.name.clone())
                .collect(),
        };
        let owner = self.component_origins.get(&component.name).cloned();
        let arguments = (!type_param_names.is_empty()).then(|| {
            self.resolve_type_arguments(element, &component.name, &type_param_names, owner.clone())
        });
        let mut spec = self.under_type_arguments(arguments.as_ref(), |this| {
            if let Some(contract) = effective_contract.as_ref() {
                this.build_element_binding_spec(contract.props.iter().map(|field| {
                    DeclaredProperty {
                        module: Some(&field.module_identity),
                        name: &field.name,
                        ty: &field.ty,
                        is_content: field.is_content,
                        is_required: field.is_required,
                        optional: field.optional,
                    }
                }))
            } else {
                this.build_element_binding_spec(component.props.iter().map(|field| {
                    DeclaredProperty {
                        module: declaring_module,
                        name: &field.name,
                        ty: &field.ty,
                        is_content: field.is_content,
                        is_required: field.default.is_none() && !field.optional,
                        optional: field.optional,
                    }
                }))
            }
        });
        if let Some(arguments) = arguments {
            // A prop typed by a parameter the site left unbound is checked against a type no
            // value can be assumed to have, and remembers the parameter so a failure can be
            // reported by its name. Where the prop *produces* a value of the parameter — a
            // sequence of items — that is the bottom type, so only the empty value binds. Where
            // the prop *consumes* one — a template's `Item` parameter, which the host will call
            // with whatever the items are — it is the top type, so a template that assumes any
            // particular item type fails and the diagnostic asks for the argument.
            let unspecified = arguments.unspecified;
            let is_unspecified = |param: &TypeParameterRef| {
                param.owner == owner && unspecified.contains(&param.name)
            };
            for entry in spec.properties.values_mut() {
                let Some(param) = entry.ty.find_parameter(&is_unspecified).cloned() else {
                    continue;
                };
                entry.unspecified_parameter = Some(param.name);
                entry.ty = entry
                    .ty
                    .substitute_parameters_by_variance(true, &|param, covariant| {
                        is_unspecified(param).then(|| {
                            if covariant {
                                Type::never()
                            } else {
                                Type::named("object")
                            }
                        })
                    });
            }
            spec.type_parameters = type_param_names.iter().cloned().collect();
            self.consumed_type_arguments.extend(arguments.consumed);
            self.resolved_type_arguments
                .insert(element_id, arguments.resolved);
        }
        let emit_names: Vec<&Name> = match effective_contract.as_ref() {
            Some(contract) => contract.emits.iter().map(|emit| &emit.emit.name).collect(),
            None => component.emits.iter().map(|emit| &emit.name).collect(),
        };
        spec.handler_properties.extend(
            emit_names
                .into_iter()
                .map(|name| Name::new(&handler_prop_name(name.as_str()))),
        );
        self.check_element_bindings(element_id, element, span, &spec);
    }

    /// Runs `build` with each of the target's type parameters standing for the argument the use
    /// site bound it to, then restores the scope.
    ///
    /// <para>This is the whole of what a generic use site shares: every field type of the target's
    /// contract is resolved once, with the arguments already substituted, which is what makes a
    /// binding check against the instantiated type rather than against the parameter.</para>
    fn under_type_arguments<R>(
        &mut self,
        arguments: Option<&ResolvedTypeArguments>,
        build: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let previous_scope = arguments.map(|arguments| {
            std::mem::replace(&mut self.type_parameter_scope, arguments.scope.clone())
        });
        let result = build(self);
        if let Some(previous_scope) = previous_scope {
            self.type_parameter_scope = previous_scope;
        }
        result
    }

    /// Resolves the type arguments a record construction bound, reporting each parameter it left
    /// unbound once, by name and in the form to write.
    ///
    /// <para>A record has no bottom-type fallback the way a component does: the constructed
    /// value's own type is what the argument decides, so an unbound parameter is an error rather
    /// than an erasure.</para>
    fn resolve_record_type_arguments(
        &mut self,
        bindings: Vec<(Name, ExprId, TextSpan)>,
        record_name: &Name,
        type_params: &[Name],
        owner: Option<DeclaringOrigin>,
        span: TextSpan,
    ) -> ResolvedTypeArguments {
        let visualizer_record = owner
            .as_ref()
            .is_some_and(|origin| origin.module_identity() == nx_hir::VISUALIZER_LIBRARY_MODULE);
        let mut arguments =
            self.resolve_type_argument_bindings(bindings, record_name, type_params, owner);
        if visualizer_record {
            self.bind_visualizer_target(&mut arguments, record_name, type_params, span);
        }
        self.bind_parameter_property_unions(
            &mut arguments.scope,
            type_params,
            Some((record_name, span)),
        );
        for param in type_params {
            if arguments.unspecified.contains(param) {
                self.error(
                    "type-parameter-not-specified",
                    format!(
                        "Type parameter '{}' of record '{}' was not specified; write {}=<type>",
                        param, record_name, param
                    ),
                    span,
                );
            }
        }
        arguments
    }

    /// Blanks out every field whose type mentions a parameter the site left unbound, and records
    /// the arguments for removal from the construction.
    ///
    /// <para>The field is neither required nor checked: the author's one real problem is the
    /// missing argument, already reported, and checking `start` against a type nothing satisfies
    /// would bury it.</para>
    fn apply_record_type_arguments(
        &mut self,
        spec: &mut ElementBindingSpec,
        arguments: ResolvedTypeArguments,
        type_params: &[Name],
        owner: Option<&DeclaringOrigin>,
    ) -> Vec<(Name, Type)> {
        let unspecified = arguments.unspecified;
        let is_unspecified = |param: &TypeParameterRef| {
            param.owner.as_ref() == owner && unspecified.contains(&param.name)
        };
        for entry in spec.properties.values_mut() {
            if entry.ty.find_parameter(&is_unspecified).is_some() {
                entry.ty = Type::Error;
                entry.is_required = false;
            }
        }
        spec.type_parameters = type_params.iter().cloned().collect();
        self.consumed_type_arguments.extend(arguments.consumed);
        arguments.resolved
    }

    /// Resolves the type arguments a use site binds for `type_params`, the target's effective
    /// type parameters, and reports every binding that is not a plain bare type name.
    fn resolve_type_arguments(
        &mut self,
        element: &nx_hir::Element,
        component_name: &Name,
        type_params: &[Name],
        owner: Option<DeclaringOrigin>,
    ) -> ResolvedTypeArguments {
        let mut bindings = Vec::new();
        for entry in element.property_entries() {
            match entry {
                PropertyEntry::Value(property) if type_params.contains(&property.key) => {
                    bindings.push((property.key.clone(), property.value, property.span));
                }
                PropertyEntry::Value(_) => {}
                entry => self.report_conditional_type_arguments(entry, component_name, type_params),
            }
        }
        self.resolve_type_argument_bindings(bindings, component_name, type_params, owner)
    }

    /// Resolves the type arguments a use site bound, whatever shape the site is.
    ///
    /// <para>A component element and a record element write their arguments as property entries; a
    /// content-free same-module record construction lowers to a record literal and writes them as
    /// literal properties. Both arrive here as `(parameter, value expression, span)`, so the rules
    /// — bare name only, first binding wins, unbound parameters recorded — are one set.</para>
    fn resolve_type_argument_bindings(
        &mut self,
        bindings: Vec<(Name, ExprId, TextSpan)>,
        target_name: &Name,
        type_params: &[Name],
        owner: Option<DeclaringOrigin>,
    ) -> ResolvedTypeArguments {
        let component_name = target_name;
        let mut bound: FxHashMap<Name, Type> = FxHashMap::default();
        let mut consumed = Vec::new();

        for (key, value, span) in bindings {
            consumed.push(value);
            // An argument that was written but rejected still binds its parameter, as the error
            // type: the rejection is the one problem, and the parameter is not also unspecified.
            let ty = self
                .resolve_type_argument(value, &key, component_name, span)
                .unwrap_or(Type::Error);
            // A second binding of one parameter is reported as a duplicate property on the
            // same terms as any other; the first is the one that counts.
            bound.entry(key).or_insert(ty);
        }

        let mut scope = FxHashMap::default();
        let mut unspecified = FxHashSet::default();
        let mut resolved = Vec::new();
        for (ordinal, name) in type_params.iter().enumerate() {
            match bound.remove(name) {
                Some(ty) => {
                    resolved.push((name.clone(), ty.clone()));
                    scope.insert(name.clone(), ty);
                }
                None => {
                    unspecified.insert(name.clone());
                    scope.insert(
                        name.clone(),
                        Type::parameter(name.clone(), owner.clone(), ordinal),
                    );
                }
            }
        }

        ResolvedTypeArguments {
            scope,
            unspecified,
            resolved,
            consumed,
        }
    }

    /// Resolves one type argument: a bare name, resolved against the types visible here and never
    /// against value bindings. Anything else is reported with the bare form to write instead.
    fn resolve_type_argument(
        &mut self,
        value: ExprId,
        param: &Name,
        component_name: &Name,
        span: TextSpan,
    ) -> Option<Type> {
        let expr = self.expr(value).clone();
        let (name, occurrence) = match &expr {
            ast::Expr::ContextualName {
                name, occurrence, ..
            } => (name.clone(), *occurrence),
            other => {
                let suggested = match other {
                    ast::Expr::Literal(ast::Literal::String(text)) => text.to_string(),
                    _ => self
                        .flattened_expr_name(value)
                        .map(|name| name.as_str().to_string())
                        .unwrap_or_else(|| "<type>".to_string()),
                };
                self.error(
                    "type-argument-not-a-type-name",
                    format!(
                        "Type parameter '{}' on '{}' expects a bare type name; write {}={}",
                        param, component_name, param, suggested
                    ),
                    span,
                );
                return None;
            }
        };

        if self.is_visible_type_name(&name) {
            // The argument is a name this use site wrote, not a declaration's, so a problem with
            // it — a generic record named without its own arguments, say — is reported here, at
            // the element that wrote it.
            let ty = self.type_from_type_ref_at(span, &ast::TypeRef::Name(name.clone()));
            // A suffix written on the argument (`T=int?`) is reported on the same terms as one an
            // alias carries (`T=Maybe`), naming the argument as written.
            if let Some(occurrence) = occurrence {
                let written = Name::new(&format!("{name}{occurrence}"));
                let suffixed = ty.with_occurrence(occurrence);
                self.reject_occurrence_type_argument(&suffixed, Some(&written), span);
                return None;
            }
            if self.reject_occurrence_type_argument(&ty, Some(&name), span) {
                return None;
            }
            return Some(ty);
        }

        let candidates = self.visible_type_names();
        let suggestion = Self::closest_candidate(&name, &candidates)
            .map(|candidate| format!("; did you mean `{}`?", candidate))
            .unwrap_or_default();
        self.error(
            "unresolved-type-argument",
            format!(
                "Type parameter '{}' on '{}' expects a type name, and '{}' is not a visible type{}",
                param, component_name, name, suggestion
            ),
            span,
        );
        None
    }

    /// Reports every type-argument binding inside a conditional property fragment.
    fn report_conditional_type_arguments(
        &mut self,
        entry: &PropertyEntry,
        component_name: &Name,
        type_params: &[Name],
    ) {
        let nested: Vec<&PropertyEntry> = match entry {
            PropertyEntry::Value(_) | PropertyEntry::Spread { .. } => Vec::new(),
            PropertyEntry::If {
                then_entries,
                else_entries,
                ..
            } => then_entries.iter().chain(else_entries).collect(),
            PropertyEntry::ConditionList {
                arms, else_entries, ..
            } => arms
                .iter()
                .flat_map(|arm| arm.entries.iter())
                .chain(else_entries)
                .collect(),
            PropertyEntry::Match {
                arms, else_entries, ..
            } => arms
                .iter()
                .flat_map(|arm| arm.entries.iter())
                .chain(else_entries)
                .collect(),
        };
        for nested in nested {
            match nested {
                PropertyEntry::Value(property) if type_params.contains(&property.key) => {
                    self.error(
                        "conditional-type-argument",
                        format!(
                            "Type parameter '{}' on '{}' cannot be bound conditionally; write {}=<type> as a plain property",
                            property.key, component_name, property.key
                        ),
                        property.span,
                    );
                }
                PropertyEntry::Value(_) | PropertyEntry::Spread { .. } => {}
                nested => {
                    self.report_conditional_type_arguments(nested, component_name, type_params)
                }
            }
        }
    }

    /// True when `name` denotes a type here: a primitive, an alias, a union, a record, a component,
    /// or a type parameter in scope. Value bindings are never consulted.
    fn is_visible_type_name(&self, name: &Name) -> bool {
        self.type_parameter_scope.contains_key(name)
            || PRIMITIVE_TYPE_NAMES.contains(&name.as_str())
            || self.type_aliases.contains_key(name)
            || self.union_defs.contains_key(name)
            || self.record_origins.contains_key(name)
            || self.component_origins.contains_key(name)
            || nx_syntax::BUILTIN_TYPE_NAMES.contains(&name.as_str())
    }

    /// Every user-spellable name `is_visible_type_name` answers for, for a did-you-mean.
    fn visible_type_names(&self) -> Vec<Name> {
        let mut names: Vec<Name> = PRIMITIVE_TYPE_NAMES.into_iter().map(Name::new).collect();
        names.extend(self.type_parameter_scope.keys().cloned());
        names.extend(self.type_aliases.keys().cloned());
        names.extend(self.union_defs.keys().cloned());
        names.extend(self.record_origins.keys().cloned());
        names.extend(self.component_origins.keys().cloned());
        names.extend(nx_syntax::BUILTIN_TYPE_NAMES.into_iter().map(Name::new));
        names.retain(|name| !name.as_str().starts_with('$'));
        names.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        names.dedup();
        names
    }

    fn check_element_bindings_against_record(
        &mut self,
        element_id: ElementId,
        element: &nx_hir::Element,
        record_def: &nx_hir::RecordDef,
        span: TextSpan,
        declaring_module: Option<&str>,
    ) -> Type {
        let effective_shape = self.effective_record_shape(&element.tag).ok().flatten();
        let type_params: Vec<Name> = record_def
            .type_params
            .iter()
            .map(|param| param.name.clone())
            .collect();
        let owner = self.record_origins.get(&element.tag).cloned();
        let arguments = (!type_params.is_empty()).then(|| {
            let bindings = element
                .property_entries()
                .iter()
                .filter_map(|entry| match entry {
                    PropertyEntry::Value(property) if type_params.contains(&property.key) => {
                        Some((property.key.clone(), property.value, property.span))
                    }
                    _ => None,
                })
                .collect();
            for entry in element.property_entries() {
                if !matches!(entry, PropertyEntry::Value(_)) {
                    self.report_conditional_type_arguments(entry, &element.tag, &type_params);
                }
            }
            self.resolve_record_type_arguments(
                bindings,
                &element.tag,
                &type_params,
                owner.clone(),
                span,
            )
        });
        let mut spec = self.under_type_arguments(arguments.as_ref(), |this| {
            if let Some(shape) = effective_shape.as_ref() {
                this.build_element_binding_spec(shape.fields.iter().map(|field| DeclaredProperty {
                    module: Some(&field.module_identity),
                    name: &field.name,
                    ty: &field.ty,
                    is_content: field.is_content,
                    is_required: field.is_required,
                    optional: field.optional,
                }))
            } else {
                this.build_element_binding_spec(record_def.properties.iter().map(|field| {
                    DeclaredProperty {
                        module: declaring_module,
                        name: &field.name,
                        ty: &field.ty,
                        is_content: field.is_content,
                        is_required: field.default.is_none() && !field.optional,
                        optional: field.optional,
                    }
                }))
            }
        });
        let resolved = arguments.map(|arguments| {
            self.apply_record_type_arguments(&mut spec, arguments, &type_params, owner.as_ref())
        });
        self.check_record_element_bindings(element_id, element, span, &spec);
        // A constructor tag may be a re-exported type alias. Its result has the
        // target declaration's identity, just as an annotation naming that alias does.
        let result = self.resolve_named_type(&element.tag, &mut FxHashSet::default());
        match (result, resolved) {
            (Type::Named(named), Some(resolved)) => Type::Named(named.with_args(resolved)),
            (ty, _) => ty,
        }
    }

    fn check_record_element_bindings(
        &mut self,
        element_id: ElementId,
        element: &nx_hir::Element,
        span: TextSpan,
        spec: &ElementBindingSpec,
    ) {
        let property_paths = self.property_paths_for_entries(element.property_entries());
        self.report_duplicate_property_paths(&property_paths, &element.tag);

        let content_from_body = if !element.content.is_empty() {
            if let Some(content_name) = spec.content_property.as_ref() {
                if property_paths
                    .iter()
                    .any(|path| path.written().any(|property| property.key == *content_name))
                {
                    self.error(
                        "content-binding-conflict",
                        format!(
                            "Record '{}' passes content for '{}' both as a property and as body content",
                            element.tag, content_name
                        ),
                        span,
                    );
                    false
                } else if let Some(expected) = spec.properties.get(content_name) {
                    self.check_content_binding(
                        element_id,
                        &element.content,
                        &expected.ty,
                        span,
                        format!("Content for '{}' binds to '{}'", element.tag, content_name),
                    );
                    true
                } else {
                    false
                }
            } else {
                self.error(
                    "missing-content-property",
                    format!(
                        "Record '{}' passes body content, but '{}' does not declare a content field",
                        element.tag, element.tag
                    ),
                    span,
                );
                false
            }
        } else {
            false
        };

        self.check_property_path_bindings(
            &property_paths,
            spec,
            &element.tag,
            content_from_body,
            span,
            "record-field-type-mismatch",
            "unknown-record-field",
            "missing-property",
        );
    }

    /// Checks `<Union.case ... />` against the case's declared fields.
    ///
    /// <para>`declaring_module` is the module that wrote the union. Its base and its field types
    /// are names that module wrote, so both are resolved there — an imported union's `n:Size` means
    /// its module's `Size`, not a same-named record visible here.</para>
    fn check_element_bindings_against_union_case(
        &mut self,
        element_id: ElementId,
        element: &nx_hir::Element,
        union_def: &UnionDef,
        case: &UnionCaseDef,
        span: TextSpan,
        declaring_module: Option<&str>,
    ) {
        let mut content_property: Option<Name> = None;
        let mut properties = FxHashMap::<Name, ElementPropertySpec>::default();

        if let Some(base_name) = union_def.base.as_ref() {
            for field in self.union_base_fields(declaring_module, base_name) {
                let ty =
                    self.type_from_type_ref_in_quietly(Some(&field.module_identity), &field.ty);
                if field.is_content {
                    content_property = Some(field.name.clone());
                }
                properties.insert(
                    field.name,
                    ElementPropertySpec::new(read_type(&ty, field.optional), field.is_required),
                );
            }
        }

        for field in &case.fields {
            let ty = self.type_from_type_ref_in_quietly(declaring_module, &field.ty);
            let is_required = field.is_required();
            if field.is_content {
                content_property = Some(field.name.clone());
            }
            properties.insert(
                field.name.clone(),
                ElementPropertySpec::new(read_type(&ty, field.optional), is_required),
            );
        }

        let spec = ElementBindingSpec {
            content_property,
            properties,
            handler_properties: FxHashSet::default(),
            type_parameters: FxHashSet::default(),
        };
        let property_paths = self.property_paths_for_entries(element.property_entries());
        self.report_duplicate_property_paths(&property_paths, &element.tag);
        if let Some(percent) = Self::percent_of_case(case) {
            let written = property_paths.iter().flat_map(PropertyPath::written);
            let values = written.map(|property| property.value);
            for value in values.chain(element.content.iter().copied()) {
                self.percent_case_values.insert(value, percent.clone());
            }
        }

        let content_from_body = if !element.content.is_empty() {
            if let Some(content_name) = spec.content_property.as_ref() {
                if property_paths
                    .iter()
                    .any(|path| path.written().any(|prop| prop.key == *content_name))
                {
                    self.error(
                        "content-binding-conflict",
                        format!(
                            "Union case '{}.{}' passes content for '{}' both as a property and as body content",
                            union_def.name, case.name, content_name
                        ),
                        span,
                    );
                    false
                } else if let Some(expected) = spec.properties.get(content_name) {
                    self.check_content_binding(
                        element_id,
                        &element.content,
                        &expected.ty,
                        span,
                        format!(
                            "Content for '{}.{}' binds to '{}'",
                            union_def.name, case.name, content_name
                        ),
                    );
                    true
                } else {
                    false
                }
            } else {
                self.error(
                    "missing-content-property",
                    format!(
                        "Union case '{}.{}' receives body content but does not declare a content field",
                        union_def.name, case.name
                    ),
                    span,
                );
                false
            }
        } else {
            false
        };

        self.check_property_path_bindings(
            &property_paths,
            &spec,
            &element.tag,
            content_from_body,
            span,
            "union-case-field-type-mismatch",
            "unknown-union-case-field",
            "missing-union-case-field",
        );
    }

    /// Resolves a nominal name written by a declaration in `module_identity`.
    ///
    /// A declaration's type references are written in its own namespace: `fit: Fit` in a library
    /// means that library's `Fit`. Resolving it in the consumer's scope is what leaves the type as
    /// an unresolved `Type::Named`, and what lets an unrelated local `Fit` stand in for it.
    fn nominal_type_in_module(&mut self, module_identity: &str, name: &Name) -> Option<Type> {
        if module_identity == self.module.module_identity() {
            return None;
        }

        // Resolve through the declaring namespace, including references back to this module.
        // Looking only in peer_modules misses local declarations reached through a peer import.
        let resolved = self
            .module
            .resolve_in_module(PreparedNamespace::Type, module_identity, name)
            .or_else(|| {
                self.module
                    .resolve_in_module(PreparedNamespace::Element, module_identity, name)
            });
        if let Some(ResolvedPreparedItem::Raw {
            module_identity,
            definition_id,
            item,
            ..
        }) = resolved
        {
            let origin = DeclaringOrigin::new(module_identity, definition_id);
            return self.foreign_nominal_type(name, &item, origin);
        }

        None
    }

    /// Builds the nominal type one foreign declaration denotes, under the name the reference used.
    ///
    /// The name is the contract's spelling and need not be the name the declaration was given —
    /// the declaring module may have imported it under an alias — so it is display information
    /// only. The origin decides what type this is.
    fn foreign_nominal_type(
        &mut self,
        name: &Name,
        item: &Item,
        origin: DeclaringOrigin,
    ) -> Option<Type> {
        // A qualified spelling here belongs to the declaring module's imports, not the
        // consumer's. Use the declaration address rather than leaking that private alias.
        let display_name = |declared_name: &Name| {
            if name.as_str().contains('.') {
                Name::new(&format!("{}:{}", origin.module_identity(), declared_name))
            } else {
                declared_name.clone()
            }
        };
        match item {
            Item::Union(union_def) => {
                let mut union_def = union_def.clone();
                union_def.name = display_name(&union_def.name);
                let entry = UnionEntry {
                    def: union_def,
                    origin: Some(origin.clone()),
                };
                let ty = Type::Union(entry.shape());
                self.foreign_union_defs.insert(origin, entry);
                Some(ty)
            }
            Item::Record(record) => Some(Type::named_at(display_name(&record.name), Some(origin))),
            Item::Component(component) => {
                Some(Type::named_at(display_name(&component.name), Some(origin)))
            }
            // An alias is a type reference the declaring module wrote, so what it names is
            // resolved there too. Stopping at the alias would hand the reference back to the
            // consumer's namespace, where an unrelated same-named declaration answers for it.
            Item::TypeAlias(alias) => {
                if !self.foreign_alias_stack.insert(origin.clone()) {
                    self.cyclic_alias_origins
                        .extend(self.foreign_alias_stack.iter().cloned());
                    return Some(Type::Error);
                }
                let target = alias.ty.clone();
                let ty =
                    self.type_from_type_ref_in_quietly(Some(origin.module_identity()), &target);
                self.foreign_alias_stack.remove(&origin);
                Some(Self::with_declared_units(ty, alias.units.as_ref()))
            }
            _ => None,
        }
    }

    /// Converts a type reference written by a declaration owned by `declaring_module`.
    ///
    /// The declaring module is tried first, so an unrelated local type that merely shares the
    /// spelling cannot stand in for the one the declaration actually named.
    fn type_from_type_ref_in(
        &mut self,
        declaring_module: Option<&str>,
        type_ref: &ast::TypeRef,
    ) -> Type {
        let mut seen = FxHashSet::default();
        let enclosing = std::mem::take(&mut self.type_name_ordinals);
        let ty = self.type_from_type_ref_walk(declaring_module, type_ref, &mut seen, true);
        self.type_name_ordinals = enclosing;
        ty
    }

    /// Reports an occurrence suffix applied to something that already carries one, once per name.
    ///
    /// <para>A second suffix written directly on a spelled one -- `string??`, `(string+)*` -- is
    /// post-parse validation's to reject, at the suffix itself. Saying it again from here would
    /// say the same thing twice, in vaguer words and at a whole declaration's span, so only what
    /// the parser cannot see is reported: a name that resolves to a suffixed type.</para>
    fn report_second_occurrence(&mut self, inner: &ast::TypeRef) {
        if matches!(inner, ast::TypeRef::Seq { .. }) {
            return;
        }
        let span = self.type_ref_span;
        let message = match inner {
            ast::TypeRef::Name(name) => format!(
                "Type already carries an occurrence; '{name}' says how many values it admits, \
                 so no suffix can be applied to it"
            ),
            _ => "Type already carries an occurrence".to_string(),
        };
        self.error("second-occurrence-suffix", message, span);
    }

    /// Converts a type reference one layer at a time, so that an applied type is reached wherever
    /// one can be written and resolved where the declarations it names are known.
    ///
    /// <para>`scoped` is whether a bare name may denote a type parameter currently in scope. A
    /// declaration's own annotation may; the target of a module-level type alias may not, since
    /// the alias was written outside the declaration whose parameters those are.</para>
    fn type_from_type_ref_walk(
        &mut self,
        declaring_module: Option<&str>,
        type_ref: &ast::TypeRef,
        seen: &mut FxHashSet<Name>,
        scoped: bool,
    ) -> Type {
        match type_ref {
            // The bundle type has no declaration: it is every environment value, optional.
            ast::TypeRef::Name(name) if name.as_str() == nx_hir::ENVIRONMENT_UPDATE_TYPE => {
                Type::named(name.clone())
            }
            ast::TypeRef::Name(name) => {
                let ordinal = self.next_type_name_ordinal(name);
                let ty = self.type_from_type_name(declaring_module, name, seen, scoped);
                if self.foreign_alias_depth == 0 && self.is_unresolved_type_name(name, &ty) {
                    self.report_unresolved_type(name, ordinal);
                    return Type::Error;
                }
                ty
            }
            ast::TypeRef::Applied { name, args } => {
                self.applied_type(declaring_module, name, args, seen, scoped)
            }
            ast::TypeRef::Seq { inner, occ } => {
                let item = self.type_from_type_ref_walk(declaring_module, inner, seen, scoped);
                // A suffix on nothing usable is nothing usable, not a sequence. Wrapping the
                // error would make an enclosing suffix believe the inner reference named a
                // suffixed type, so `type A = A+` would report its cycle and then claim `A`
                // already carries an occurrence -- on top of a name that is not a type at all.
                if item.is_error() {
                    return Type::Error;
                }
                if matches!(item, Type::Seq { .. }) {
                    self.report_second_occurrence(inner);
                    return Type::Error;
                }
                Type::seq(item, *occ)
            }
            ast::TypeRef::Function {
                params,
                return_type,
            } => {
                let params: Vec<FunctionParam> = params
                    .iter()
                    .map(|param| {
                        let ty =
                            self.type_from_type_ref_walk(declaring_module, &param.ty, seen, scoped);
                        // A function type's parameter is a property definition, so it takes the
                        // `?` mark and refuses `?` and `*` in its type slot on the same terms.
                        let ty = self.check_property_slot(&param.name, &param.ty, ty);
                        FunctionParam {
                            name: param.name.clone(),
                            ty,
                            is_content: param.is_content,
                            optional: param.optional,
                        }
                    })
                    .collect();
                let ret = self.type_from_type_ref_walk(declaring_module, return_type, seen, scoped);
                // A function value carries no checks, so its type cannot promise a constraint.
                let span = self.type_ref_span;
                let nested = params
                    .iter()
                    .map(|param: &FunctionParam| param.ty.clone())
                    .chain(std::iter::once(ret.clone()))
                    .find(|ty| ty.constraint().is_some());
                if let Some(nested) = nested {
                    self.reject_nested_constraint(&nested, "part of a function type", span);
                    return Type::Error;
                }
                Type::function(params, ret)
            }
            ast::TypeRef::AnyFunction { return_type } => Type::any_function(
                self.type_from_type_ref_walk(declaring_module, return_type, seen, scoped),
            ),
            ast::TypeRef::Constrained { base, pattern } => {
                let base_ty = self.type_from_type_ref_walk(declaring_module, base, seen, scoped);
                self.constrained_type(base, base_ty, pattern)
            }
        }
    }

    /// Resolves a bare type name the way [`Self::type_from_type_ref_walk`] does, without reporting
    /// a name that reaches nothing: that is left to the caller, which knows what the name was
    /// written as.
    fn type_from_type_name(
        &mut self,
        declaring_module: Option<&str>,
        name: &Name,
        seen: &mut FxHashSet<Name>,
        scoped: bool,
    ) -> Type {
        // Lowering's stand-in for a type it could not lower; the syntax or validation error
        // there already says what is wrong.
        if ast::TypeRef::is_recovery_name(name) {
            return Type::Error;
        }
        if scoped {
            if let Some(ty) = self.type_parameter_scope.get(name) {
                return ty.clone();
            }
        }
        if let Some(ty) = crate::semantics::builtin_type(name) {
            return ty;
        }
        if let Some(module_identity) = declaring_module {
            let module_identity = module_identity.to_string();
            if let Some(ty) = self.nominal_type_in_module(&module_identity, name) {
                return self.require_type_arguments(name, ty);
            }
        }
        let ty = self.resolve_named_type(name, seen);
        self.require_type_arguments(name, ty)
    }

    /// True when a bare name resolved to a nominal type no declaration stands behind, and is not
    /// one of the names that denote a type without a declaration (`object`, `Element`).
    ///
    /// <para>Such a `Type::Named` satisfies only itself, so left alone it surfaces far away as a
    /// mismatch ("expects MissingType, found string"), or not at all.</para>
    fn is_unresolved_type_name(&self, name: &Name, ty: &Type) -> bool {
        matches!(ty, Type::Named(named) if named.origin().is_none())
            && !self.is_visible_type_name(name)
    }

    /// Reports a written type name that denotes no visible type, with the closest visible name.
    ///
    /// <para>A name an import would have made visible, had it resolved, is not reported: the
    /// import's own diagnostic says what is wrong, and saying "not a visible type" at every use
    /// of every name it would have bound turns one error into dozens.</para>
    fn report_unresolved_type(&mut self, name: &Name, ordinal: usize) {
        if self.is_name_of_failed_import(name) {
            return;
        }
        let bare_state_suggestion = match name.as_str() {
            "Property" | "Update" => self
                .stateful_current_component()
                .map(|_| format!("; did you mean `State.{}`?", name)),
            _ => None,
        };
        let message = match self.union_of_case_written_as_type(name) {
            Some(union) => format!(
                "`{}` is not a visible type; it is a case of the union `{}`, which is the type to write",
                name, union
            ),
            None => match (
                bare_state_suggestion,
                self.unresolved_derived_name_message(name.as_str()),
            ) {
                (Some(suggestion), _) => format!("`{}` is not a visible type{}", name, suggestion),
                (None, Some(message)) => message,
                (None, None) => format!(
                    "`{}` is not a visible type{}",
                    name,
                    self.did_you_mean_type(name)
                ),
            },
        };
        let span = self.type_name_span(name, ordinal);
        self.error("unresolved-type", message, span);
    }

    /// `"; did you mean `<name>`?"` for the visible type name closest to `name`, or nothing when
    /// none is close enough to be the one meant.
    fn did_you_mean_type(&self, name: &Name) -> String {
        let candidates = self.visible_type_names();
        Self::closest_type_name(name, &candidates)
            .map(|candidate| format!("; did you mean `{}`?", candidate))
            .unwrap_or_default()
    }

    /// The candidate closest to a written type name, when it is close enough to be a misspelling
    /// of it.
    ///
    /// <para>Stricter than [`Self::closest_candidate`], because a type name can be short: the
    /// edits allowed are a third of the shorter name, at least one, and must leave some of the
    /// written name in place. Letter case is not counted as an edit, since `Strin` means
    /// `string` as surely as `strin` does; among equally close names the one whose case matches
    /// better wins. So `Contatc` finds `Contact` and `Txt` finds `Text`, but `Txt` is not
    /// "corrected" to `int`, nor `T` to `A`.</para>
    fn closest_type_name(name: &Name, candidates: &[Name]) -> Option<Name> {
        let written = name.as_str().to_lowercase();
        let written_len = written.chars().count();
        candidates
            .iter()
            .filter_map(|candidate| {
                let distance = Self::edit_distance(&written, &candidate.as_str().to_lowercase());
                let shorter = written_len.min(candidate.as_str().chars().count());
                (distance < written_len && distance <= 1.max(shorter / 3)).then(|| {
                    let exact = Self::edit_distance(name.as_str(), candidate.as_str());
                    ((distance, exact), candidate)
                })
            })
            .min_by_key(|(distance, _)| *distance)
            .map(|(_, candidate)| candidate.clone())
    }

    /// Where the declaration spanning `declaration` wrote its return type or value annotation,
    /// or the declaration itself when lowering recorded none.
    ///
    /// <para>A problem with the annotation is underlined there, not across the whole declaration,
    /// which for a function runs through its parameters and body.</para>
    fn annotation_span(&self, declaration: TextSpan) -> TextSpan {
        self.module
            .raw_module()
            .annotation_span(declaration)
            .unwrap_or(declaration)
    }

    /// Where a diagnostic about the `ordinal`th occurrence of the type name `name` in the
    /// reference being walked goes: that occurrence, when lowering recorded it inside the
    /// reference's enclosing span, or else that span.
    fn type_name_span(&self, name: &Name, ordinal: usize) -> TextSpan {
        self.module
            .raw_module()
            .type_name_span_within(name, self.type_ref_span, ordinal)
            .unwrap_or(self.type_ref_span)
    }

    /// Counts a visit to the type name `name` in the reference being walked, and returns how
    /// many visits preceded it.
    ///
    /// <para>The walk visits a reference's names in the order they are written, so the count is
    /// which occurrence of the name inside the enclosing span this one is. Every entry into a
    /// reference of its own — a new annotation, an alias's target — starts the count afresh.</para>
    fn next_type_name_ordinal(&mut self, name: &Name) -> usize {
        let count = self.type_name_ordinals.entry(name.clone()).or_default();
        *count += 1;
        *count - 1
    }

    /// Counts the names of a part of the reference the walk skips, so the occurrences written
    /// after it keep their place.
    fn skip_type_name_ordinals(&mut self, type_ref: &ast::TypeRef) {
        for name in nx_hir::type_ref_names(type_ref) {
            self.next_type_name_ordinal(name);
        }
    }

    /// The union `name` spells a case of, when it is written `<Union>.<case>`.
    ///
    /// <para>A case is a value of its union, not a type of its own, so `Shape.circle` in type
    /// position names nothing; the union is the type to write.</para>
    fn union_of_case_written_as_type(&self, name: &Name) -> Option<Name> {
        let (union, case) = name.as_str().rsplit_once('.')?;
        let entry = self.union_defs.get(&Name::new(union))?;
        entry
            .def
            .cases
            .iter()
            .any(|candidate| candidate.name.as_str() == case)
            .then(|| Name::new(union))
    }

    /// Whether `name` is one an import that did not bind all its names would have made visible.
    ///
    /// <para>A selective import claims the names it lists (and their derived `.Property` and
    /// `.Update`), and a namespace import every name under its alias; either failed when nothing
    /// is bound under what it claims, or when preparation recorded it as incomplete — it did not
    /// resolve, or its target lost a declaration to an error. An unaliased wildcard import claims
    /// names that cannot be known without its target, so one recorded as incomplete claims every
    /// name. One that resolved to a module that kept its declarations but carries another
    /// diagnostic, such as a repeated import, claims nothing it did not bind.</para>
    fn is_name_of_failed_import(&self, name: &Name) -> bool {
        const NAMESPACES: [PreparedNamespace; 3] = [
            PreparedNamespace::Value,
            PreparedNamespace::Type,
            PreparedNamespace::Element,
        ];
        let module = self.module;
        let written = name.as_str();
        let under = |prefix: &str| {
            written == prefix
                || written
                    .strip_prefix(prefix)
                    .is_some_and(|rest| rest.starts_with('.'))
        };
        module
            .raw_module()
            .imports
            .iter()
            .any(|import| match &import.kind {
                nx_hir::ImportKind::Wildcard { alias: None } => {
                    module.is_import_incomplete(import.span)
                }
                nx_hir::ImportKind::Wildcard { alias: Some(alias) } => {
                    let prefix = format!("{}.", alias);
                    written.starts_with(&prefix)
                        && (module.is_import_incomplete(import.span)
                            || !NAMESPACES.iter().any(|namespace| {
                                module.bindings(*namespace).any(|binding| {
                                    binding.visible_name.as_str().starts_with(&prefix)
                                })
                            }))
                }
                nx_hir::ImportKind::Selective { entries } => entries.iter().any(|entry| {
                    let visible = match &entry.qualifier {
                        Some(qualifier) => {
                            Name::new(format!("{}.{}", qualifier, entry.name).as_str())
                        }
                        None => entry.name.clone(),
                    };
                    under(visible.as_str())
                        && (module.is_import_incomplete(import.span)
                            || !NAMESPACES
                                .iter()
                                .any(|namespace| module.has_binding(*namespace, &visible)))
                }),
            })
    }

    /// The type parameters of the record `ty` names, empty when it names no generic record.
    fn record_type_params_of(&self, ty: &Type) -> Vec<Name> {
        let Type::Named(named) = ty else {
            return Vec::new();
        };
        let record = match named.origin() {
            Some(origin) => nx_hir::resolve_record_definition_at(self.module, origin),
            None => nx_hir::resolve_record_definition(self.module, &named.name),
        };
        record
            .map(|record| {
                record
                    .type_params
                    .iter()
                    .map(|param| param.name.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Rejects a generic record's name written with no arguments: it is not a type on its own.
    ///
    /// <para>This is what keeps an argument-less instantiation from existing at all. `NamedType`
    /// equality includes the arguments, so such a type would be unequal to every real one and
    /// every later mismatch would be reported far from the annotation that caused it.</para>
    fn require_type_arguments(&mut self, name: &Name, ty: Type) -> Type {
        // An alias whose target is an applied type arrives already instantiated.
        if matches!(&ty, Type::Named(named) if !named.args().is_empty()) {
            return ty;
        }
        let params = self.record_type_params_of(&ty);
        if params.is_empty() {
            return ty;
        }
        let span = self.type_ref_span;
        self.error(
            "type-parameter-not-specified",
            format!(
                "Type parameter '{}' of record '{}' was not specified; write {}",
                params[0],
                name,
                nx_hir::ast::spell_applied_type(
                    name.as_str(),
                    params
                        .iter()
                        .map(|param| (param.as_str(), "...".to_string()))
                        .collect::<Vec<_>>(),
                )
            ),
            span,
        );
        Type::Error
    }

    /// The occurrence suffix glued to `expr`, when it is a contextual name written with one.
    fn contextual_name_occurrence(&self, expr: ExprId) -> Option<Occurrence> {
        match self.expr(expr) {
            ast::Expr::ContextualName { occurrence, .. } => *occurrence,
            _ => None,
        }
    }

    /// Rejects a type argument that carries an occurrence, naming the alias when one was written.
    ///
    /// <para>A type parameter stands where an item type stands: a record declaring `items:T+`
    /// instantiated with `T=int?` would have a field whose item admits zero, which no NX type
    /// is. Checking the resolved argument covers `T=int?`, `T=Maybe` and a parameter forwarded
    /// from an enclosing declaration alike, since all three arrive here as a `Type`. Optionality
    /// belongs to the slot: `value?:T`.</para>
    fn reject_occurrence_type_argument(
        &mut self,
        ty: &Type,
        written: Option<&Name>,
        span: TextSpan,
    ) -> bool {
        if !matches!(ty, Type::Seq { .. }) {
            return false;
        }
        self.error(
            "occurrence-type-argument",
            match written {
                Some(name) => format!(
                    "A type argument must be exactly one value; '{name}' carries an occurrence"
                ),
                None => "A type argument must be exactly one value".to_string(),
            },
            span,
        );
        true
    }

    /// Resolves `<Range T=int/>`: the tag to a generic record, each argument to a type, and the
    /// two into one instantiation whose arguments stand in the record's declaration order.
    ///
    /// <para>Every way of getting it wrong is reported by record and argument name, and every one
    /// of them yields `Type::Error`, so one mistake is one diagnostic rather than a cascade from a
    /// half-built type.</para>
    fn applied_type(
        &mut self,
        declaring_module: Option<&str>,
        name: &Name,
        args: &[(Name, ast::TypeRef)],
        seen: &mut FxHashSet<Name>,
        scoped: bool,
    ) -> Type {
        let span = self.type_ref_span;
        self.next_type_name_ordinal(name);
        // Whatever returns before the arguments are walked leaves their names counted.
        let skip_arguments = |this: &mut Self| {
            for (_, arg) in args {
                this.skip_type_name_ordinals(arg);
            }
        };
        if ast::TypeRef::is_recovery_name(name) {
            skip_arguments(self);
            return Type::Error;
        }
        // The tag names a record, never a type parameter or a primitive, so it skips both.
        let base = match declaring_module
            .map(|module_identity| module_identity.to_string())
            .and_then(|module_identity| self.nominal_type_in_module(&module_identity, name))
        {
            Some(ty) => ty,
            None => self.resolve_named_type(name, seen),
        };
        let params = self.record_type_params_of(&base);
        // A tag an import that failed would have bound is that import's error, not this one's.
        if params.is_empty()
            && self.is_unresolved_type_name(name, &base)
            && self.is_name_of_failed_import(name)
        {
            skip_arguments(self);
            return Type::Error;
        }
        if params.is_empty() {
            skip_arguments(self);
            self.error(
                "applied-type-not-generic",
                match &base {
                    Type::Named(named) if named.origin().is_some() => format!(
                        "Record '{}' has no type parameters, so it cannot be applied",
                        name
                    ),
                    _ => format!(
                        "'{}' is not a generic record, so it cannot be applied",
                        name
                    ),
                },
                span,
            );
            return Type::Error;
        }

        let mut bound: FxHashMap<Name, Type> = FxHashMap::default();
        let mut failed = false;
        for (param, arg) in args {
            // A bare argument is counted here, since it is resolved below without the walk; a
            // composite one is counted by the walk, or skipped when it is not walked.
            let arg_ordinal = match arg {
                ast::TypeRef::Name(arg_name) => self.next_type_name_ordinal(arg_name),
                _ => 0,
            };
            if (!params.contains(param) || bound.contains_key(param))
                && !matches!(arg, ast::TypeRef::Name(_))
            {
                self.skip_type_name_ordinals(arg);
            }
            if !params.contains(param) {
                self.error(
                    "unknown-type-argument",
                    format!(
                        "'{}' is not a type parameter of record '{}'; it declares {}",
                        param,
                        name,
                        params
                            .iter()
                            .map(|param| param.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    span,
                );
                failed = true;
                continue;
            }
            if bound.contains_key(param) {
                self.error(
                    "duplicate-type-argument",
                    format!(
                        "Type parameter '{}' of record '{}' is already bound",
                        param, name
                    ),
                    span,
                );
                failed = true;
                continue;
            }
            // A bare argument is resolved without the walk's own report, so a name that reaches
            // nothing is reported once, as the argument it was written as, below.
            let ty = match arg {
                ast::TypeRef::Name(arg_name) => {
                    self.type_from_type_name(declaring_module, arg_name, seen, scoped)
                }
                _ => self.type_from_type_ref_walk(declaring_module, arg, seen, scoped),
            };
            if ty.is_error() {
                failed = true;
            }
            let written = match arg {
                ast::TypeRef::Name(arg_name) => Some(arg_name.clone()),
                _ => None,
            };
            if self.reject_occurrence_type_argument(&ty, written.as_ref(), span) {
                failed = true;
            }
            if self.reject_nested_constraint(&ty, "a type argument", span) {
                failed = true;
            }
            // A bare name that reached no declaration is a misspelling, not a type, and is named
            // here as the argument it was written for rather than as a bare `unresolved-type`.
            if let ast::TypeRef::Name(arg_name) = arg {
                if self.is_unresolved_type_name(arg_name, &ty) {
                    if !self.is_name_of_failed_import(arg_name) {
                        let suggestion = self.did_you_mean_type(arg_name);
                        let arg_span = self.type_name_span(arg_name, arg_ordinal);
                        self.error(
                            "unresolved-type-argument",
                            format!(
                                "Type parameter '{}' of record '{}' expects a type, and '{}' is not a visible type{}",
                                param, name, arg_name, suggestion
                            ),
                            arg_span,
                        );
                    }
                    failed = true;
                }
            }
            bound.insert(param.clone(), ty);
        }
        // A rejected argument is most often the missing one misspelled or misplaced, so the
        // parameters it leaves unbound are not reported on top of it.
        if failed {
            return Type::Error;
        }

        let mut resolved = Vec::with_capacity(params.len());
        for param in &params {
            match bound.remove(param) {
                Some(ty) => resolved.push((param.clone(), ty)),
                None => {
                    self.error(
                        "type-parameter-not-specified",
                        format!(
                            "Type parameter '{}' of record '{}' was not specified; write {}",
                            param,
                            name,
                            nx_hir::ast::spell_applied_type(
                                name.as_str(),
                                params
                                    .iter()
                                    .map(|param| (param.as_str(), "...".to_string()))
                                    .collect::<Vec<_>>()
                            )
                        ),
                        span,
                    );
                    failed = true;
                }
            }
        }

        if failed {
            return Type::Error;
        }
        match base {
            Type::Named(named) => Type::Named(named.with_args(resolved)),
            other => other,
        }
    }

    /// Builds the binding contract of a use site from `(name, declared type, is content, is
    /// required, is optional)` per property. A written value is checked against the property's
    /// read type, so an optional property accepts `{}` and a required or defaulted one does not.
    fn build_element_binding_spec<'b>(
        &mut self,
        bindings: impl IntoIterator<Item = DeclaredProperty<'b>>,
    ) -> ElementBindingSpec {
        let mut content_property = None;
        let mut properties = FxHashMap::default();

        for DeclaredProperty {
            module,
            name,
            ty,
            is_content,
            is_required,
            optional,
        } in bindings
        {
            let ty = self.type_from_type_ref_in_quietly(module, ty);
            // A declared type that admits zero was rejected at the declaration, whose fix-it is to
            // mark the name. It is read as marked, so a use that leaves it out is not a second
            // report of the same mistake. A type argument is exactly one, so nothing else admits
            // zero here.
            let is_required = is_required && !ty.admits_zero();
            if is_content {
                content_property = Some(name.clone());
            }
            properties.insert(
                name.clone(),
                ElementPropertySpec::new(read_type(&ty, optional), is_required),
            );
        }

        ElementBindingSpec {
            content_property,
            properties,
            handler_properties: FxHashSet::default(),
            type_parameters: FxHashSet::default(),
        }
    }

    fn check_element_bindings(
        &mut self,
        element_id: ElementId,
        element: &nx_hir::Element,
        span: TextSpan,
        spec: &ElementBindingSpec,
    ) {
        let property_paths = self.property_paths_for_entries(element.property_entries());
        self.report_duplicate_property_paths(&property_paths, &element.tag);

        let content_from_body = if !element.content.is_empty() {
            if let Some(content_name) = spec.content_property.as_ref() {
                if property_paths
                    .iter()
                    .any(|path| path.written().any(|property| property.key == *content_name))
                {
                    self.error(
                        "content-binding-conflict",
                        format!(
                            "Element '{}' passes content for '{}' both as a property and as body content",
                            element.tag, content_name
                        ),
                        span,
                    );
                    false
                } else if let Some(expected) = spec.properties.get(content_name) {
                    self.check_content_binding(
                        element_id,
                        &element.content,
                        &expected.ty,
                        span,
                        format!("Content for '{}' binds to '{}'", element.tag, content_name),
                    );
                    true
                } else {
                    false
                }
            } else {
                self.error(
                    "missing-content-property",
                    format!(
                        "Element '{}' passes body content, but '{}' does not declare a content property",
                        element.tag, element.tag
                    ),
                    span,
                );
                false
            }
        } else {
            false
        };

        self.check_property_path_bindings(
            &property_paths,
            spec,
            &element.tag,
            content_from_body,
            span,
            "property-type-mismatch",
            "unknown-property",
            "missing-property",
        );
    }

    /// Infers the properties of an element that declares no types for them.
    fn infer_unbound_properties(&mut self, element: &nx_hir::Element) -> Vec<PropertyPath> {
        let paths = self.property_paths_for_entries(element.property_entries());
        for property in paths.iter().flat_map(PropertyPath::written) {
            self.resolve_units(property.value, &UnitSite::Untyped);
        }
        paths
    }

    fn property_paths_for_entries(&mut self, entries: &[PropertyEntry]) -> Vec<PropertyPath> {
        let mut paths = vec![PropertyPath::default()];

        for entry in entries {
            let alternatives = self.property_paths_for_entry(entry);
            let mut next_paths = Vec::new();
            for path in &paths {
                for alternative in &alternatives {
                    let mut entries = path.entries.clone();
                    entries.extend(alternative.entries.clone());
                    next_paths.push(PropertyPath { entries });
                }
            }
            paths = next_paths;
        }

        paths
    }

    fn property_paths_for_entry(&mut self, entry: &PropertyEntry) -> Vec<PropertyPath> {
        match entry {
            PropertyEntry::Value(property) => vec![PropertyPath {
                entries: vec![PathEntry::Written(PropertyPathBinding {
                    key: property.key.clone(),
                    ty: self.infer_for_site(property.value),
                    span: property.span,
                    value: property.value,
                })],
            }],
            PropertyEntry::Spread {
                operand,
                braced,
                span,
            } => vec![PropertyPath {
                entries: vec![self.infer_spread(*operand, *braced, *span)],
            }],
            PropertyEntry::If {
                condition,
                then_entries,
                else_entries,
                span,
            } => {
                self.check_boolean_condition(*condition, *span, "property-list if condition");
                // A presence test narrows here exactly as it does in an expression `if`.
                let then_narrowings = self.condition_narrowings(*condition, true);
                let depth = self.push_narrowings(then_narrowings);
                let mut paths = self.property_paths_for_entries(then_entries);
                self.pop_narrowings(depth);
                let else_narrowings = self.condition_narrowings(*condition, false);
                let depth = self.push_narrowings(else_narrowings);
                paths.extend(self.property_paths_for_entries(else_entries));
                self.pop_narrowings(depth);
                paths
            }
            PropertyEntry::ConditionList {
                arms, else_entries, ..
            } => {
                // Arms are tried in order, as nested `if`/`else`: an arm is reached only when every
                // earlier condition was false, so it and the `else` see each earlier condition's
                // false-branch narrowings as well as their own.
                let mut paths = Vec::new();
                let outer = self.narrowings.len();
                for arm in arms {
                    self.check_boolean_condition(
                        arm.condition,
                        arm.span,
                        "property-list condition arm",
                    );
                    let narrowings = self.condition_narrowings(arm.condition, true);
                    let depth = self.push_narrowings(narrowings);
                    paths.extend(self.property_paths_for_entries(&arm.entries));
                    self.pop_narrowings(depth);
                    let refuted = self.condition_narrowings(arm.condition, false);
                    self.push_narrowings(refuted);
                }
                paths.extend(self.property_paths_for_entries(else_entries));
                self.pop_narrowings(outer);
                paths
            }
            PropertyEntry::Match {
                scrutinee,
                arms,
                else_entries,
                span,
            } => self.property_paths_for_match(*scrutinee, arms, else_entries, *span),
        }
    }

    fn property_paths_for_match(
        &mut self,
        scrutinee: ExprId,
        arms: &[nx_hir::PropertyMatchArm],
        else_entries: &[PropertyEntry],
        span: TextSpan,
    ) -> Vec<PropertyPath> {
        let scrutinee_ty = self.infer_expr(scrutinee);
        let scrutinee_path = self.expr_path(scrutinee);
        let union_ty = match scrutinee_ty.item() {
            Type::Union(union_ty) => Some(union_ty.clone()),
            _ => None,
        };

        let mut covered_cases = FxHashSet::default();
        let mut covered_empty = false;
        let mut paths = Vec::new();

        for arm in arms {
            let present_narrowings = self.present_scrutinee_narrowings(
                scrutinee_path.as_deref(),
                &scrutinee_ty,
                covered_empty,
            );
            let pattern_tys = arm
                .patterns
                .iter()
                .map(|pattern| {
                    if let Some(ty) = self.infer_numeric_match_pattern(*pattern, &scrutinee_ty) {
                        return ty;
                    }
                    let pattern_ty = self.infer_match_pattern(*pattern, &scrutinee_ty);
                    self.check_match_pattern(
                        &scrutinee_ty,
                        union_ty.as_ref(),
                        &pattern_ty,
                        &mut covered_cases,
                        &mut covered_empty,
                        self.expr(*pattern).span(),
                    );
                    pattern_ty
                })
                .collect::<Vec<_>>();

            let narrowed_case = self.match_arm_narrowed_case(union_ty.as_ref(), &pattern_tys);
            let mut narrowings = present_narrowings;
            if let (Some(path), Some(case_ty)) = (scrutinee_path.as_ref(), narrowed_case) {
                narrowings.push((path.clone(), Type::UnionCase(case_ty)));
            }
            if let (Some(path), [pattern], [pattern_ty]) = (
                scrutinee_path.as_ref(),
                arm.patterns.as_slice(),
                pattern_tys.as_slice(),
            ) {
                if matches!(self.expr(*pattern), ast::Expr::NumericPattern { .. })
                    && pattern_ty.constraint().is_some()
                {
                    narrowings.push((path.clone(), pattern_ty.clone()));
                }
            }
            let depth = self.push_narrowings(narrowings);
            paths.extend(self.property_paths_for_entries(&arm.entries));
            self.pop_narrowings(depth);
        }

        let is_exhaustive = union_ty.as_ref().is_some_and(|union_ty| {
            union_ty
                .cases
                .iter()
                .all(|case| covered_cases.contains(case))
                && (covered_empty || !scrutinee_ty.admits_zero())
        });

        if !else_entries.is_empty() {
            let narrowings = self.present_scrutinee_narrowings(
                scrutinee_path.as_deref(),
                &scrutinee_ty,
                covered_empty,
            );
            let depth = self.push_narrowings(narrowings);
            paths.extend(self.property_paths_for_entries(else_entries));
            self.pop_narrowings(depth);
        } else if let Some(union_ty) = union_ty.as_ref() {
            if !is_exhaustive {
                let mut missing = union_ty
                    .cases
                    .iter()
                    .filter(|case| !covered_cases.contains(*case))
                    .map(|case| case.as_str().to_string())
                    .collect::<Vec<_>>();
                if scrutinee_ty.admits_zero() && !covered_empty {
                    missing.push("{}".to_string());
                }
                let missing = missing.join(", ");
                self.error(
                    "non-exhaustive-union-match",
                    format!(
                        "Union match on '{}' is missing cases: {}",
                        union_ty.name, missing
                    ),
                    span,
                );
                paths.push(PropertyPath::default());
            }
        } else {
            paths.push(PropertyPath::default());
        }

        paths
    }

    fn check_boolean_condition(&mut self, condition: ExprId, span: TextSpan, context: &str) {
        let condition_ty = self.infer_expr(condition);
        if !condition_ty.is_error()
            && !self.type_satisfies_expected(&condition_ty, &Type::boolean())
        {
            self.error(
                "type-mismatch",
                format!("{} expects boolean, found {}", context, condition_ty),
                span,
            );
        }
    }

    fn report_duplicate_property_paths(&mut self, paths: &[PropertyPath], element_name: &Name) {
        let mut reported = FxHashSet::<(Name, usize, usize)>::default();
        for path in paths {
            let mut seen = FxHashSet::<Name>::default();
            for property in path.written() {
                if !seen.insert(property.key.clone()) {
                    let start: usize = property.span.start().into();
                    let end: usize = property.span.end().into();
                    if reported.insert((property.key.clone(), start, end)) {
                        self.error(
                            "duplicate-property",
                            format!(
                                "Property '{}' on '{}' can be supplied more than once on the same path",
                                property.key, element_name
                            ),
                            property.span,
                        );
                    }
                }
            }
        }
    }

    // The three diagnostic codes are what make this long: the same walk reports for an element, a
    // record literal and an update, and each names its own codes.
    #[allow(clippy::too_many_arguments)]
    fn check_property_path_bindings(
        &mut self,
        paths: &[PropertyPath],
        spec: &ElementBindingSpec,
        element_name: &Name,
        content_from_body: bool,
        span: TextSpan,
        type_mismatch_code: &str,
        unknown_property_code: &str,
        missing_property_code: &str,
    ) {
        let mut reported_unknown = FxHashSet::<(Name, usize, usize)>::default();
        let body = spec.content_property.as_ref().filter(|_| content_from_body);
        let spreads = self.resolve_spreads(paths, Some(spec), element_name, body);

        for path in paths {
            for property in path.written() {
                if let Some(expected) = spec.properties.get(&property.key) {
                    // A property whose type an unspecified parameter fixed is checked quietly
                    // first: the empty value still binds. Only a failure is reported, and it
                    // names the parameter and the form that supplies it, because `never*` is not
                    // something the author can act on.
                    if let Some(param) = expected.unspecified_parameter.as_ref() {
                        if !self.type_satisfies_expected(&property.ty, &expected.ty) {
                            self.error(
                                "type-parameter-not-specified",
                                format!(
                                    "Property '{}' on '{}' is typed by '{}', which was not specified; add {}=<type>",
                                    property.key, element_name, param, param
                                ),
                                property.span,
                            );
                            continue;
                        }
                    }
                    self.check_typed_binding_for(
                        Some(property.value),
                        &property.ty,
                        &expected.ty,
                        property.span,
                        type_mismatch_code,
                        format!("Property '{}' on '{}'", property.key, element_name),
                        property.key.as_str(),
                    );
                } else if spec.handler_properties.contains(&property.key)
                    || spec.type_parameters.contains(&property.key)
                {
                    continue;
                } else {
                    let start: usize = property.span.start().into();
                    let end: usize = property.span.end().into();
                    if reported_unknown.insert((property.key.clone(), start, end)) {
                        self.error(
                            unknown_property_code,
                            format!(
                                "Element '{}' has no property '{}'",
                                element_name, property.key
                            ),
                            property.span,
                        );
                    }
                }
            }
        }

        for (name, expected) in &spec.properties {
            if !expected.is_required {
                continue;
            }

            let supplied_by_body = content_from_body
                && spec
                    .content_property
                    .as_ref()
                    .is_some_and(|prop| prop == name);
            if supplied_by_body {
                continue;
            }

            if paths.iter().any(|path| !spreads.supplies(path, name)) {
                self.error(
                    missing_property_code,
                    format!("Element '{}' requires property '{}'", element_name, name),
                    span,
                );
            }
        }
    }

    /// The type of several content expressions, already inferred, collected into one sequence: the
    /// join of their item types under the sum of their occurrences.
    fn normalized_sequence_type(&self, exprs: &[ExprId], span: TextSpan) -> Type {
        if exprs.is_empty() {
            return Type::empty();
        }

        // Content is spliced, so what an item contributes is its item type and its occurrence.
        // The empty value contributes `never`, which the join discards in favour of its siblings,
        // and `?`, which adds nothing to the sum.
        let contributions: Vec<_> = exprs
            .iter()
            .map(|expr_id| self.item_contribution_of(*expr_id))
            .collect();
        let item_types: Vec<_> = contributions.iter().map(|(ty, _)| ty.clone()).collect();
        let occ = Self::summed_occurrence(contributions.iter().map(|(_, occ)| *occ));

        Type::seq(self.common_sequence_item_type(&item_types, span), occ)
    }

    /// The occurrence of a collection of items with these occurrences: the sum, folded left,
    /// with a single item left unchanged.
    fn summed_occurrence(occurrences: impl IntoIterator<Item = Occurrence>) -> Occurrence {
        let mut occurrences = occurrences.into_iter();
        let first = occurrences.next().unwrap_or(Occurrence::OPTIONAL);
        occurrences.fold(first, Occurrence::sum)
    }

    /// What an item whose type has already been inferred contributes to the sequence it sits in.
    ///
    /// <para>Every item contributes its item type and its occurrence: a sequence-typed item its
    /// items, an optional one zero or one, anything else exactly one. An `object` item contributes
    /// `object`: it may hold a sequence, but it is one item to the type system.</para>
    fn item_contribution_of(&self, expr_id: ExprId) -> (Type, Occurrence) {
        let ty = self
            .env
            .get_expr_type(expr_id)
            .cloned()
            .unwrap_or(Type::Error);
        let (item, occ) = ty.split();
        (item.clone(), occ)
    }

    fn common_sequence_item_type(&self, item_types: &[Type], _span: TextSpan) -> Type {
        let mut current = item_types
            .first()
            .cloned()
            .unwrap_or_else(|| Type::named("object"));

        for ty in item_types.iter().skip(1) {
            current = self.common_supertype(&current, ty);
        }

        current
    }

    /// Strips the occurrence a contextual name is allowed to resolve through, so `Fit?` and
    /// `Fit+` both resolve against `Fit` and the one-level lift applies to the resolved value.
    fn contextual_target(expected: &Type) -> &Type {
        expected.item()
    }

    /// Suggests the closest candidate to `name`, for a did-you-mean on an unresolved bare name.
    fn closest_candidate(name: &Name, candidates: &[Name]) -> Option<Name> {
        candidates
            .iter()
            .map(|candidate| {
                (
                    Self::edit_distance(name.as_str(), candidate.as_str()),
                    candidate,
                )
            })
            .filter(|(distance, candidate)| *distance <= 2.max(candidate.as_str().len() / 3))
            .min_by_key(|(distance, _)| *distance)
            .map(|(_, candidate)| candidate.clone())
    }

    fn edit_distance(a: &str, b: &str) -> usize {
        let b_chars: Vec<char> = b.chars().collect();
        let mut prev: Vec<usize> = (0..=b_chars.len()).collect();
        let mut current = vec![0usize; b_chars.len() + 1];
        for (i, a_char) in a.chars().enumerate() {
            current[0] = i + 1;
            for (j, b_char) in b_chars.iter().enumerate() {
                let cost = usize::from(a_char != *b_char);
                current[j + 1] = (prev[j] + cost).min(prev[j + 1] + 1).min(current[j] + 1);
            }
            std::mem::swap(&mut prev, &mut current);
        }
        prev[b_chars.len()]
    }

    fn candidate_list(candidates: &[Name]) -> String {
        candidates
            .iter()
            .map(|c| c.as_str().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Resolves a bare name against the expected type of its binding site.
    ///
    /// The single entry point for contextual literal resolution, shared by every binding site so
    /// the rule cannot drift between them. Resolves only against the closed nominal set — the
    /// constant cases of a union — and never falls back to treating the name as a string.
    fn resolve_contextual_name(
        &mut self,
        expr: ExprId,
        name: &Name,
        expected: &Type,
        span: TextSpan,
        context: &str,
    ) -> Option<Type> {
        self.resolve_contextual_name_in(expr, name, expected, span, context, false)
    }

    /// Resolves a bare name, optionally admitting union cases that carry a payload.
    ///
    /// A pattern matches on the discriminator, so `failed` is a valid pattern for a payload case
    /// even though it is not a valid way to construct one.
    fn resolve_contextual_name_in(
        &mut self,
        expr: ExprId,
        name: &Name,
        expected: &Type,
        span: TextSpan,
        context: &str,
        allow_payload_cases: bool,
    ) -> Option<Type> {
        let target = Self::contextual_target(expected).clone();

        // One nominal kind. What `enum` declared is a union whose cases are all constant, so a
        // bare name resolves against one closed set rather than two.
        //
        // Only a resolved `Type::Union` counts. A `Type::Named` reaching here is a name resolution
        // did not find a declaration for, and looking it up again in *this* module's namespace is
        // what let a same-named local declaration stand in for a foreign one.
        let union_info = match &target {
            Type::Union(info) => Some(info.clone()),
            _ => None,
        };
        if let Some(info) = union_info {
            let union_name = info.name.clone();

            // The resolved type's own cases are authoritative. Looking the name up again here
            // would find whatever declaration *this* module binds to that spelling, which need
            // not be the same type — that is how a same-named local declaration used to stand in
            // for a foreign one.
            if !info.cases.iter().any(|case| case == name) {
                if !allow_payload_cases {
                    self.names_that_are_no_case.insert(expr, info.clone());
                }
                let suggestion = Self::closest_candidate(name, &info.cases)
                    .map(|s| format!("; did you mean `{}`?", s))
                    .unwrap_or_default();
                self.error(
                    "unresolved-contextual-name",
                    format!(
                        "'{}' is not a case of union '{}'{} Cases: {}",
                        name,
                        self.display_union_name(&info),
                        suggestion,
                        Self::candidate_list(&info.cases)
                    ),
                    span,
                );
                return Some(Type::Error);
            }

            // The declaration reached under that name, and only when it really is that type.
            // Whether this module can *name* the union does not matter: the case it resolved to
            // carries the union's declaring origin from here on, so nothing below type checking
            // has to find the declaration again by a spelling that is visible here.
            let entry = self.union_entry_for(&union_name, info.origin()).cloned();

            let Some(entry) = entry else {
                // The expected type resolved to this union, so its definition was reached to build
                // it. Not finding it again is an internal inconsistency, not an authoring error.
                self.error(
                    "unresolved-contextual-name",
                    format!(
                        "'{}' resolves to '{}.{}', but the definition of '{}' could not be reached",
                        name, union_name, name, union_name
                    ),
                    span,
                );
                return Some(Type::Error);
            };
            let case = entry
                .def
                .cases
                .iter()
                .find(|case| case.name == *name)
                .expect("the resolved type lists this case");
            let case_name = case.name.clone();
            // A fieldless case of a union with an abstract base still constructs — it takes the
            // base's fields and their defaults — so nameability, not constant-ness, is what the
            // bare form needs here.
            let is_fieldless = case.fields.is_empty();

            if is_fieldless || allow_payload_cases {
                self.resolved_contextual_names.insert(
                    expr,
                    ContextualResolution {
                        type_name: union_name.clone(),
                        member: case_name.clone(),
                        origin: entry.origin.clone(),
                    },
                );
                let resolved = entry.case_type(case_name);
                self.env.set_expr_type(expr, resolved.clone());
                return Some(resolved);
            }

            let requires = match case.positional {
                true => "takes values",
                false => "requires element-style payload construction",
            };
            self.error(
                "payload-union-case-requires-constructor",
                format!(
                    "Union case '{union_name}.{case_name}' {requires}; write `{}`",
                    self.case_constructor(&entry, case)
                ),
                span,
            );
            return Some(Type::Error);
        }

        // The site's type is already an error, reported where it was written: there is nothing
        // to resolve the name against, and nothing more worth saying about it.
        if expected.is_error() {
            return Some(Type::Error);
        }

        // Not a nominal type: a bare name never falls back to being a string. Whatever fix the
        // message names has to be one this site would take — offering `"r"` at an `int` site sends
        // the author to a second error — so a binding in scope is pointed at in its braced form
        // only when its own type satisfies the site, the quoted form is offered only where a
        // string satisfies the site, and neither being true still leaves the accepted shape to
        // name.
        let binding_fits = self
            .env
            .lookup(name)
            .is_some_and(|bound| self.type_satisfies_expected(bound, expected));
        let fix = if name.as_str() == "null" && !binding_fits {
            // NX has no `null`; quoting it would send the author to a string.
            "; NX has no `null`: the absent value is written `{}`, and an optional property is \
             simply omitted"
                .to_string()
        } else if binding_fits {
            format!("; to use the value bound to '{}' write {{{}}}", name, name)
        } else if self
            .type_satisfies_expected(&Type::Primitive(crate::ty::Primitive::String), expected)
        {
            format!("; for a string value write \"{}\"", name)
        } else {
            // Nothing can be pointed at by this name, but the form the site takes is still worth
            // saying: a value that is not a literal reaches a site in braces.
            "; a value here is written as a literal, or in braces as `{...}`".to_string()
        };
        self.error(
            "contextual-name-requires-nominal-type",
            format!(
                "{} expects {}, and a bare name resolves only against a union's cases{}",
                context, expected, fix
            ),
            span,
        );
        Some(Type::Error)
    }

    /// Suggests the bare form when a string was written at a site that wants a nominal value.
    ///
    /// A quoted string never resolves to a union case, so the fix is the bare
    /// spelling rather than a different string.
    fn bare_form_hint(&self, actual: &Type, expected: &Type) -> String {
        if !matches!(actual, Type::Primitive(crate::ty::Primitive::String)) {
            return String::new();
        }
        let target = Self::contextual_target(expected);
        let candidates: Vec<Name> = match target {
            Type::Union(info) => info.cases.clone(),
            _ => Vec::new(),
        };
        if candidates.is_empty() {
            return String::new();
        }
        format!(
            "; a quoted string is never a member of {}, so write the bare form, one of: {}",
            expected,
            Self::candidate_list(&candidates)
        )
    }

    /// Checks body content against the type its content property declares.
    ///
    /// <para>Content is a sequence of expressions with no expression of its own, so a rule that
    /// attaches to an expression — a contextual name, an integer literal at a float site — cannot
    /// reach it the way it reaches a property binding. At a `string` property a body of several
    /// pieces, or a single text run, number or boolean, is joined into one string; any other single
    /// content expression is checked as itself, and several anywhere else are checked as the
    /// elements of the declared list.</para>
    fn check_content_binding(
        &mut self,
        element_id: ElementId,
        content: &[ExprId],
        expected: &Type,
        span: TextSpan,
        context: String,
    ) -> bool {
        if let Some(site) = self.implicit_site(expected) {
            let report = BindingReport {
                span,
                code: "content-type-mismatch",
                context: &context,
                property: None,
            };
            return self.bind_content_at_union(element_id, content, expected, &site, report);
        }

        if content.len() == 1 {
            let actual = self.infer_for_site(content[0]);
            let actual = self.settled_at(content[0], actual, expected);
            // A lone braced number or boolean at a `string` property is a join of one piece, and so
            // is a lone text run, whose layout the join removes.
            let lone_text_run = self.module.raw_module().element(element_id).text_runs == [0];
            if expected.item() == &Type::string()
                && (lone_text_run || Self::stringifiable_primitive(&actual).is_some())
            {
                let accepted = self.check_string_content_piece(content[0], &actual, span, &context);
                if accepted {
                    self.string_conversions.joined_bodies.insert(element_id);
                }
                return accepted;
            }
            return self.check_typed_binding_for(
                Some(content[0]),
                &actual,
                expected,
                span,
                "content-type-mismatch",
                context,
                "content",
            );
        }

        if expected.item() == &Type::string() {
            return self.check_string_content_join(element_id, content, span, &context);
        }

        for item in content {
            let ty = self.infer_for_site(*item);
            self.settled_at(*item, ty, expected);
        }
        let actual = self.normalized_sequence_type(content, span);

        if expected.admits_many() {
            // Each constant item is checked against the item type's constraint at compile time,
            // as a braced list is at a property, so one inside it needs no runtime check.
            if let Some((base, interval)) = expected.constraint() {
                let mut violated = false;
                for item in content {
                    violated |= self.check_constant_constraint(
                        *item, base, &interval, expected, span, "content",
                    ) == Some(false);
                }
                if violated {
                    return false;
                }
            }
            match self.convert_literals_in(content, expected.item(), span, &context) {
                Some(true) => return true,
                // The diagnostic is already reported.
                Some(false) => return false,
                None => {}
            }
        }

        if self.type_satisfies_expected(&actual, expected) {
            return true;
        }

        self.check_typed_binding(&actual, expected, span, "content-type-mismatch", context)
    }

    /// Checks a text body that binds to a `string` content property as a join of its pieces.
    ///
    /// <para>The body binds as one string: each text run as written and each braced value in its
    /// canonical text form, so every braced piece must be a string or a stringifiable primitive.
    /// The join itself is recorded for the rewrite after analysis, which replaces the content list
    /// with a `Concat` chain; below the checker a joined body is just a string expression bound to
    /// the property.</para>
    fn check_string_content_join(
        &mut self,
        element_id: ElementId,
        content: &[ExprId],
        span: TextSpan,
        context: &str,
    ) -> bool {
        let mut accepted = true;
        for piece in content {
            let ty = self.infer_for_site(*piece);
            let ty = self.settled_at(*piece, ty, &Type::string());
            accepted &= self.check_string_content_piece(*piece, &ty, span, context);
        }
        if accepted {
            self.string_conversions.joined_bodies.insert(element_id);
        }
        accepted
    }

    /// Checks one piece of a joined `string` body, already inferred as `ty`, recording its text
    /// conversion when it is a number or a boolean.
    fn check_string_content_piece(
        &mut self,
        piece: ExprId,
        ty: &Type,
        span: TextSpan,
        context: &str,
    ) -> bool {
        if ty.is_error() {
            return false;
        }
        if *ty == Type::string() {
            return true;
        }
        match Self::stringifiable_primitive(ty) {
            Some(primitive) => {
                self.string_conversions
                    .text_conversions
                    .insert(piece, primitive);
                true
            }
            None => {
                self.error(
                    "content-type-mismatch",
                    format!(
                        "{}: a value of type {} cannot be written into text; only a string, \
                         a number or a boolean has a text form",
                        context, ty
                    ),
                    span,
                );
                false
            }
        }
    }

    fn check_typed_binding(
        &mut self,
        actual: &Type,
        expected: &Type,
        span: TextSpan,
        code: &str,
        context: String,
    ) -> bool {
        self.check_typed_binding_for(None, actual, expected, span, code, context, "")
    }

    /// Checks a binding, recording the resolution when `expr` is a contextual name.
    ///
    /// Sites that know which expression they are checking pass it, so a resolved contextual name
    /// can be rewritten to its qualified form after analysis. Sites that do not pass `None`, and a
    /// contextual name reaching one of those is reported rather than silently accepted.
    #[allow(clippy::too_many_arguments)]
    fn check_typed_binding_for(
        &mut self,
        expr: Option<ExprId>,
        actual: &Type,
        expected: &Type,
        span: TextSpan,
        code: &str,
        context: String,
        site: &str,
    ) -> bool {
        // The property that the value is written at, for a hint in the form `align=end`.
        let is_property = matches!(
            code,
            "property-type-mismatch"
                | "record-field-type-mismatch"
                | "union-case-field-type-mismatch"
        );
        let property = is_property.then_some(site);

        let previous_place = expr.map(|expr| {
            self.hint_at_hidden_cases(expr, expected, property);
            self.enter_binding(expr, &context, property, expected)
        });
        let accepted =
            self.check_binding_at(expr, actual, expected, span, code, context, site, property);
        if let Some(previous) = previous_place {
            self.binding_place = previous;
        }
        accepted
    }

    /// [`Self::check_typed_binding_for`], once the place is known to messages about the value.
    #[allow(clippy::too_many_arguments)]
    fn check_binding_at(
        &mut self,
        expr: Option<ExprId>,
        actual: &Type,
        expected: &Type,
        span: TextSpan,
        code: &str,
        context: String,
        site: &str,
        property: Option<&str>,
    ) -> bool {
        // A value that is not one of the union's is read as its implicit case. A bare name is
        // always one of the union's.
        if let Some(expr) = expr.filter(|_| !matches!(actual, Type::ContextualName(_))) {
            if let Some(implicit) = self.implicit_site(expected) {
                let report = BindingReport {
                    span,
                    code,
                    context: &context,
                    property,
                };
                return self.bind_at_union(expr, expected, &implicit, report);
            }
        }

        // Numbers with units get their values here, and the binding is then checked as if those
        // had been written.
        let settled = expr.map(|expr| self.settled_at(expr, actual.clone(), expected));
        let actual = settled.as_ref().unwrap_or(actual);

        // A pending contextual name resolves here, where the expected type is finally known.
        if let Type::ContextualName(name) = actual {
            let name = name.clone();
            if let Some(occurrence) = expr.and_then(|expr| self.contextual_name_occurrence(expr)) {
                self.error(
                    "occurrence-suffix-on-value",
                    format!(
                        "{}: '{}{}' puts an occurrence suffix on a value; only a type takes one, \
                         so write '{}'",
                        context, name, occurrence, name
                    ),
                    span,
                );
                return false;
            }
            let Some(expr) = expr else {
                self.error(
                    "contextual-name-without-expected-type",
                    format!(
                        "{}: a bare name is only allowed where the declared type is known;                          write the qualified form in braces instead",
                        context
                    ),
                    span,
                );
                return false;
            };
            let resolved = self.resolve_contextual_name(expr, &name, expected, span, &context);
            return match resolved {
                Some(Type::Error) => false,
                Some(resolved) => self
                    .check_typed_binding_for(None, &resolved, expected, span, code, context, site),
                None => false,
            };
        }

        let bound = match expr {
            Some(expr) => self.bind_value(expr, actual, expected, span, &context, site),
            None => self
                .type_satisfies_expected(&actual.unconstrained(), &expected.unconstrained())
                .then_some(true),
        };
        if let Some(accepted) = bound {
            return accepted;
        }

        // Two same-named types are told apart by their declaring modules; one nominal type in
        // a message is left unqualified. The empty type renders as `{}`, the form the author
        // wrote, rather than naming the bottom type.
        let (expected_display, actual_display) = crate::display_type_pair(expected, actual);
        // A sequence where something else was expected gets the plain message and none of the
        // hints below, which are about scalars: a bare-form hint, a function signature's reason,
        // and a lossy numeric conversion are all beside the point when the mismatch is a sequence.
        // The suffix in the type already says it is a sequence, so the message does not repeat it.
        let hidden_case = expr
            .map(|expr| self.hidden_case_hint(expr, expected, property))
            .unwrap_or_default();
        let message = if actual.admits_many() && !expected.admits_many() {
            format!(
                "{} expects {}, found {}{}",
                context, expected_display, actual_display, hidden_case
            )
        } else {
            let mut hint = if hidden_case.is_empty() {
                self.bare_form_hint(actual, expected)
            } else {
                hidden_case
            };
            // Two function signatures side by side leave the reader to compare them; the reason
            // names the parameter that decided it.
            if let Err(reason) = self.function_satisfies_expected(actual, expected.item()) {
                hint = format!("{hint}; {reason}");
            }
            let without_units = |ty: &Type| ty.with_units(Units::default());
            let lossy = match (&without_units(actual), &without_units(expected.item())) {
                (Type::Primitive(found), Type::Primitive(wanted))
                    if found.is_numeric() && wanted.is_numeric() =>
                {
                    format!(
                        "; {} does not convert to {} without loss, so the conversion is not implicit",
                        found, wanted
                    )
                }
                _ => String::new(),
            };
            format!(
                "{} expects {}, found {}{}{}",
                context, expected_display, actual_display, hint, lossy
            )
        };
        self.error(code, message, span);
        false
    }

    /// Binds a value of type `actual` where `expected` is, converting the literals `expr` is made
    /// of and recording the check it needs when it runs.
    ///
    /// <para>`None` when the value's type does not fit, for the caller to report. `Some(false)`
    /// when the type fits but the value does not, which is reported here.</para>
    fn bind_value(
        &mut self,
        expr: ExprId,
        actual: &Type,
        expected: &Type,
        span: TextSpan,
        context: &str,
        site: &str,
    ) -> Option<bool> {
        // A numeric literal takes the numeric type its site declares. Tried before ordinary
        // satisfaction so that `1` at an `int64` site is recorded at `int64`, not left an `int`
        // that merely widens; `numeric_literal_target` declines `object` and an undecided type
        // variable, so a site that accepts any value keeps the literal's default type.
        // A constant bound to a constrained site is checked here, against the interval: a value
        // outside it is `constraint-violation`, and one inside needs no runtime check.
        let constrained = expected.constraint();
        let mut proven = false;
        if let Some((base, interval)) = constrained {
            match self.check_constant_constraint(expr, base, &interval, expected, span, site) {
                Some(false) => return Some(false),
                Some(true) => proven = true,
                None => {}
            }
        }

        if let Some(converted) = self.convert_literals(expr, expected, span, context) {
            return Some(converted);
        }

        if self.type_satisfies_expected(actual, expected) {
            // A value whose type is not known here satisfies any site vacuously, so it cannot prove
            // a constraint either. It is checked when it runs.
            if let Some((base, interval)) = constrained.filter(|_| actual.is_error() && !proven) {
                self.require_constraint_check(expr, base, interval, site);
            }
            return Some(true);
        }

        // A value whose own type does not prove the constraint binds with a runtime check when it
        // would bind to the base: the check yields the value, or fails naming the site.
        if let Some((base, interval)) = constrained {
            if self.type_satisfies_expected(&actual.unconstrained(), &expected.unconstrained()) {
                if !proven {
                    self.require_constraint_check(expr, base, interval, site);
                }
                return Some(true);
            }
        }
        None
    }

    fn require_constraint_check(
        &mut self,
        expr: ExprId,
        base: Primitive,
        interval: ast::Interval,
        site: &str,
    ) {
        self.constraint_checks.insert(
            expr,
            ConstraintCheckSite {
                base,
                interval,
                site: Name::new(site),
            },
        );
    }

    /// Types the numeric literals `expr` is made of by the numeric type expected of them.
    ///
    /// <para>Returns `None` when the rule does not reach this expression — it is not a numeric
    /// literal or constant expression, the site expects no numeric type, or the value already has
    /// the type — so the caller checks the binding as it would any other; `Some(true)` when every
    /// literal converted, and `Some(false)` when one could not take the type and the diagnostic has
    /// already been reported.</para>
    ///
    /// <para>An integer literal takes any numeric width: an integer one after a range check, a
    /// floating-point one after an exactness check. A real literal takes `float32` by rounding, as
    /// a `float32` literal does in any language, and takes no integer type. The recorded type moves
    /// with the value, so the literal is typed as the width the site chose and the rewrite after
    /// analysis gives it that width in the module.</para>
    ///
    /// <para>A constant expression, arithmetic over numeric literals only, is folded first at the
    /// types its literals have on their own, so `7 / 2` is `3` wherever it is written. The folded
    /// value then takes the site's type on a literal's terms: `1.5 * 2` binds at `float32`, and
    /// `1000000 * 3000` is out of range for `int32`.</para>
    ///
    /// <para>A list is walked because its elements are each written at the element type, and the
    /// binding site names only the list. A single literal at a list-typed site is reached the same
    /// way, since a scalar binds there by coercion.</para>
    fn convert_literals(
        &mut self,
        expr: ExprId,
        expected: &Type,
        span: TextSpan,
        context: &str,
    ) -> Option<bool> {
        if let Some(literal) = self.numeric_literal(expr) {
            return self.convert_numeric_literal(expr, &literal, expected, span, context);
        }
        match self.expr(expr).clone() {
            ast::Expr::BinaryOp { .. } | ast::Expr::UnaryOp { .. } => {
                // Nothing to fold unless the site would give the value another type: an `int`
                // expression at an `int` or `int64` site, or a `float64` one anywhere but a
                // `float32` site, is left for evaluation, as a literal is left as written.
                let target = numeric_literal_target(expected)?;
                match self.env.get_expr_type(expr)? {
                    Type::Primitive(Primitive::Int)
                        if matches!(target, Primitive::Int | Primitive::Int64) =>
                    {
                        return None;
                    }
                    Type::Primitive(Primitive::Float64) if target != Primitive::Float32 => {
                        return None;
                    }
                    Type::Primitive(Primitive::Int | Primitive::Float64) => {}
                    _ => return None,
                }
                let folded = match self.fold_constant(expr)? {
                    Ok(folded) => folded,
                    Err(problem) => {
                        let (code, message) = match problem {
                            ConstantProblem::DivisionByZero => (
                                "constant-division-by-zero",
                                format!("{}: the constant expression divides by zero", context),
                            ),
                            ConstantProblem::Overflow => (
                                "constant-overflow",
                                format!(
                                    "{}: the constant expression overflows {}",
                                    context,
                                    Primitive::Int
                                ),
                            ),
                        };
                        self.error(code, message, span);
                        return Some(false);
                    }
                };
                let converted =
                    self.convert_numeric_literal(expr, &folded, expected, span, context)?;
                if converted {
                    self.folded_constants.insert(expr, folded);
                }
                Some(converted)
            }
            ast::Expr::Range { start, end, .. } => {
                // The site's `T` is what the operands are checked against, so `range={0..1}` at a
                // `<Range T=float64/>` field binds two `float64` bounds, exactly as `start={0}`
                // would. The recorded type is rebuilt for the same reason a list's is: it was
                // inferred from operands that were still integers.
                let argument = self.prelude_range_argument(expected.item())?;
                if !self.convert_literals_in(&[start, end], &argument, span, context)? {
                    return Some(false);
                }
                let Type::Named(named) = expected.item() else {
                    return None;
                };
                self.env.set_expr_type(expr, Type::Named(named.clone()));
                Some(true)
            }
            ast::Expr::Array { elements, .. } => {
                if !expected.admits_many() || elements.len() < 2 {
                    return None;
                }
                if !self.convert_literals_in(&elements, expected.item(), span, context)? {
                    return Some(false);
                }
                // The braced value's own recorded type was inferred from elements that were still
                // integers, so it says `int+` over elements that are now floats. Recomputing it
                // the way inference would have is what keeps the value indistinguishable from one
                // whose elements were written as real literals.
                let contributions: Vec<_> = elements
                    .iter()
                    .map(|element| {
                        self.env
                            .get_expr_type(*element)
                            .cloned()
                            .unwrap_or(Type::Error)
                            .split()
                            .0
                            .clone()
                    })
                    .collect();
                let occ = Self::summed_occurrence(elements.iter().map(|element| {
                    self.env
                        .get_expr_type(*element)
                        .map(Type::occurrence)
                        .unwrap_or(Occurrence::ONE)
                }));
                let item_ty = self.common_sequence_item_type(&contributions, span);
                self.env.set_expr_type(expr, Type::seq(item_ty, occ));
                Some(true)
            }
            _ => None,
        }
    }

    /// Types one numeric literal, written as `expr` or folded from it, by the numeric type
    /// expected of it. Returns what [`Self::convert_literals`] does.
    fn convert_numeric_literal(
        &mut self,
        expr: ExprId,
        literal: &ast::Literal,
        expected: &Type,
        span: TextSpan,
        context: &str,
    ) -> Option<bool> {
        match literal {
            ast::Literal::Int(value) => {
                let value = *value;
                let target = numeric_literal_target(expected)?;
                match target {
                    // Its own type already.
                    Primitive::Int => return None,
                    Primitive::Int32 => {
                        if i32::try_from(value).is_err() {
                            self.error(
                                "integer-literal-out-of-range",
                                format!(
                                    "{}: {} is out of range for {}, which holds {} to {}",
                                    context,
                                    value,
                                    target,
                                    i32::MIN,
                                    i32::MAX
                                ),
                                span,
                            );
                            return Some(false);
                        }
                    }
                    Primitive::Int64 => {}
                    _ => {
                        if !target.represents_integer_exactly(value) {
                            self.error(
                                "float-literal-not-exact",
                                format!(
                                    "{}: {} is not exactly representable as {}; write the value \
                                     you mean as a {} literal",
                                    context, value, target, target
                                ),
                                span,
                            );
                            return Some(false);
                        }
                    }
                }
                self.env.set_expr_type(expr, Type::Primitive(target));
                self.converted_literals.insert(expr, target);
                Some(true)
            }
            ast::Literal::Float(_) => {
                if numeric_literal_target(expected)? != Primitive::Float32 {
                    return None;
                }
                self.narrow_unit_literal(expr);
                self.env.set_expr_type(expr, Type::float32());
                self.converted_literals.insert(expr, Primitive::Float32);
                Some(true)
            }
            _ => None,
        }
    }

    /// Folds a constant expression: arithmetic whose operands are all numeric literals.
    ///
    /// <para>`None` when `expr` is not one. Otherwise the value, computed at the types the literals
    /// have on their own, as evaluation would compute it: two integers as an `int`, with `/`
    /// truncating, and anything with a real operand as a `float64`. A division by zero, or an
    /// integer result an `int` cannot hold, is a problem rather than a value.</para>
    fn fold_constant(&self, expr: ExprId) -> Option<Result<ast::Literal, ConstantProblem>> {
        use ast::{BinOp, Literal};

        if let Some(literal @ (Literal::Int(_) | Literal::Float(_))) = self.numeric_literal(expr) {
            return Some(Ok(literal));
        }
        match self.expr(expr) {
            ast::Expr::UnaryOp {
                op: ast::UnOp::Neg,
                expr: operand,
                ..
            } => Some(match self.fold_constant(*operand)? {
                Ok(Literal::Int(value)) => value
                    .checked_neg()
                    .map(Literal::Int)
                    .ok_or(ConstantProblem::Overflow),
                Ok(Literal::Float(value)) => Ok(Literal::Float(ast::OrderedFloat(-value.0))),
                other => other,
            }),
            ast::Expr::BinaryOp { lhs, op, rhs, .. } => {
                let (lhs, op, rhs) = (*lhs, *op, *rhs);
                if !matches!(
                    op,
                    BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod
                ) {
                    return None;
                }
                let lhs = self.fold_constant(lhs)?;
                let rhs = self.fold_constant(rhs)?;
                Some(lhs.and_then(|lhs| fold_binary(op, lhs, rhs?)))
            }
            _ => None,
        }
    }

    /// Types the numeric literals in a sequence of expressions by the type expected of each one.
    ///
    /// <para>Every element has to end up satisfying the element type. One that is not a convertible
    /// literal must already do so on its own, or the sequence as a whole does not bind and the
    /// caller's mismatch is the right diagnostic.</para>
    fn convert_literals_in(
        &mut self,
        elements: &[ExprId],
        element_expected: &Type,
        span: TextSpan,
        context: &str,
    ) -> Option<bool> {
        let mut converted_any = false;
        for element in elements {
            match self.convert_literals(*element, element_expected, span, context) {
                Some(true) => converted_any = true,
                Some(false) => return Some(false),
                None => {
                    let actual = self.env.get_expr_type(*element)?.clone();
                    if !self.type_satisfies_expected(&actual, element_expected) {
                        return None;
                    }
                }
            }
        }
        if converted_any {
            Some(true)
        } else {
            None
        }
    }

    /// Records a type error.
    fn error(&mut self, code: &str, message: String, span: nx_diagnostics::TextSpan) {
        self.error_involving(code, message, span, None);
    }

    /// Reports a call of a value whose type is a function reference type, `<function ... />: R`.
    /// Such a value is passed, stored and compared, never called: nothing states its parameters.
    fn report_function_reference_call(
        &mut self,
        name: Option<&Name>,
        ty: &Type,
        span: nx_diagnostics::TextSpan,
    ) {
        let (subject, binding) = match name {
            Some(name) => (format!("'{name}'"), format!("'{name}'")),
            None => ("This value".to_string(), "the binding".to_string()),
        };
        // An optional or sequence binding of the type is no more callable than one function is.
        let result = match ty.item() {
            Type::AnyFunction { ret } => ret.to_string(),
            other => other.to_string(),
        };
        self.error(
            "function-reference-not-callable",
            format!(
                "{subject} cannot be called because its parameters are not stated: its type is \
                 `{ty}`; to call it, declare {binding} at a function type with its parameters, \
                 such as `<function Item:string />: {result}`"
            ),
            span,
        );
    }

    /// Records a warning: something the author should look at that does not make the program
    /// wrong, such as a presence test on a value that is always present.
    fn warn(&mut self, code: &str, message: String, span: nx_diagnostics::TextSpan) {
        self.diagnostics.push(
            Diagnostic::warning(code)
                .with_message(message)
                .with_label(Label::primary(self.file_name.clone(), span))
                .build(),
        );
    }

    /// Resolves a property definition's type and enforces the rule of its slot: the type admits
    /// zero only through the `?` mark on the name.
    ///
    /// <para>The slot is checked once the type is resolved, because that is the only place an
    /// alias to a `?` or `*` type is visible, and the message is the same whether the author wrote
    /// `string?` or `Maybe`. A resolved `?` or `*` is rejected with the `name?:` form — with the
    /// same base type, and with `+` where the type was `*`, since that is what `name?:T+` reads
    /// as. The other slot rule, that an optional property has no default, is checked on the
    /// syntax tree, where the default can be quoted as written.</para>
    fn property_slot_type(&mut self, span: TextSpan, name: &Name, type_ref: &ast::TypeRef) -> Type {
        self.property_slot_type_in(span, None, name, type_ref)
    }

    /// [`Self::property_slot_type`] for a definition written by `declaring_module`.
    fn property_slot_type_in(
        &mut self,
        span: TextSpan,
        declaring_module: Option<&str>,
        name: &Name,
        type_ref: &ast::TypeRef,
    ) -> Type {
        let ty = self.type_from_type_ref_in_at(span, declaring_module, type_ref);
        let previous = std::mem::replace(&mut self.type_ref_span, span);
        let ty = self.check_property_slot(name, type_ref, ty);
        self.type_ref_span = previous;
        ty
    }

    /// Enforces the property-slot rules on an already resolved type; see
    /// [`Self::property_slot_type`]. Reported at `type_ref_span`.
    fn check_property_slot(&mut self, name: &Name, written: &ast::TypeRef, ty: Type) -> Type {
        let span = self.type_ref_span;
        if ty.admits_zero() {
            // `T*` becomes `name?:T+`, spelled through the type's own display so that a function
            // type under the suffix keeps its parentheses.
            // A constrained item is named as written, `r?:Ratio`, not spelled out as its interval.
            let written_item = match written {
                ast::TypeRef::Seq { inner, .. } if ty.item().constraint().is_some() => {
                    Some(ast::spell_type_ref(inner))
                }
                _ => None,
            };
            let fix = match (written_item, ty.admits_many()) {
                (Some(item), true) => format!("{name}?:{item}+"),
                (Some(item), false) => format!("{name}?:{item}"),
                (None, true) => format!("{name}?:{}", Type::one_or_more(ty.item().clone())),
                (None, false) => format!("{name}?:{}", ty.item()),
            };
            // A bare name whose resolved type carries the occurrence is an alias: name it, since
            // the suffix the rule is about is written at the alias, not here.
            let carrier = match written {
                ast::TypeRef::Name(alias) => format!("{} (an alias to {})", alias, ty),
                _ => ty.to_string(),
            };
            self.error(
                "optional-in-type-slot",
                format!(
                    "Property '{}' has type {}, which admits zero; a property admits zero only \
                     through the `?` mark on its name: write `{}`",
                    name, carrier, fix
                ),
                span,
            );
            return Type::Error;
        }
        ty
    }

    /// Reports an error whose message may not name every type it is about.
    ///
    /// `involved` is a type the error concerns beyond those the message names, such as the base
    /// of a member access, and is considered by the swapped-loop-names hint.
    fn error_involving(
        &mut self,
        code: &str,
        message: String,
        span: nx_diagnostics::TextSpan,
        involved: Option<&Type>,
    ) {
        let help = self.swapped_loop_names_help(&message, span, involved);
        let mut builder = Diagnostic::error(code)
            .with_message(message)
            .with_label(Label::primary(self.file_name.clone(), span));
        if let Some(help) = help {
            builder = builder.with_help(help);
        }
        self.diagnostics.push(builder.build());
    }

    /// Notes a use of an indexed loop's item or index name, when the name resolves to the loop.
    fn record_loop_name_use(&mut self, expr_id: ExprId, name: &Name) {
        let Some(depth) = self.env.binding_depth(name) else {
            return;
        };
        let Some(position) = self
            .indexed_loops
            .iter()
            .rposition(|indexed_loop| indexed_loop.scope_depth == depth)
        else {
            return;
        };
        let span = self.expr_span(expr_id);
        let indexed_loop = &mut self.indexed_loops[position];
        if *name == indexed_loop.item {
            indexed_loop.item_uses.push(span);
        } else if *name == indexed_loop.index {
            indexed_loop.index_uses.push(span);
        }
    }

    /// Says which name is the item and which the index, for an error that reads like the two
    /// were swapped.
    ///
    /// <para>`for index, row in rows` binds `index` to each row and `row` to its position, the
    /// reverse of what the names say. The mistake surfaces far from the loop, as an operator or
    /// member access on the wrong type, so the hint is given when the error's span uses one of the
    /// loop's names and the error is about the type that name really has alongside the type the
    /// other name has: the item beside an `int`, or the index where the item was expected. A loop
    /// over `int` items is skipped, since there a swap is not a type error.</para>
    fn swapped_loop_names_help(
        &self,
        message: &str,
        span: TextSpan,
        involved: Option<&Type>,
    ) -> Option<String> {
        let int = Type::int();
        let concerns = |ty: &Type| involved == Some(ty) || mentions_word(message, &ty.to_string());
        let uses_within =
            |uses: &[TextSpan]| uses.iter().any(|use_span| span.contains_range(*use_span));
        let indexed_loop = self.indexed_loops.iter().rev().find(|indexed_loop| {
            let item_ty = &indexed_loop.item_ty;
            if *item_ty == int || *item_ty == Type::Error {
                return false;
            }
            let item_as_index =
                uses_within(&indexed_loop.item_uses) && concerns(item_ty) && concerns(&int);
            let index_as_item = uses_within(&indexed_loop.index_uses) && concerns(&int);
            item_as_index || index_as_item
        })?;
        Some(format!(
            "In `for {item}, {index} in ...`, `{item}` is each item ({item_ty}) and `{index}` is \
             its zero-based index (int): the item comes first",
            item = indexed_loop.item,
            index = indexed_loop.index,
            item_ty = indexed_loop.item_ty,
        ))
    }

    /// Resolves a type as `declaring_module` writes it, or as this module does when it is `None`,
    /// without reporting anything: a tool's question about a type, not a check of the program.
    pub fn resolve_written_type(
        &mut self,
        declaring_module: Option<&str>,
        type_ref: &ast::TypeRef,
    ) -> Type {
        self.type_from_type_ref_in_quietly(declaring_module, type_ref)
    }

    /// Whether a value of type `actual` satisfies a site of type `expected`, by the rules the checker
    /// applies to a binding: aliases, subtypes, union cases and occurrences included.
    pub fn satisfies(&self, actual: &Type, expected: &Type) -> bool {
        self.type_satisfies_expected(actual, expected)
    }

    /// Returns the contextual names resolved during analysis, as `expr → (type, member)`.
    pub fn resolved_contextual_names(&self) -> &FxHashMap<ExprId, ContextualResolution> {
        &self.resolved_contextual_names
    }

    /// The value expression of every plain type-argument binding the checker consumed.
    ///
    /// Read after analysis to remove each binding from its element, so nothing below the checker
    /// sees a type argument.
    pub fn range_for_expressions(&self) -> &FxHashSet<ExprId> {
        &self.range_for_expressions
    }

    /// The key of every `for` loop that has one, written or taken from its item type.
    pub fn loop_keys(&self) -> &FxHashMap<ExprId, LoopKey> {
        &self.loop_keys
    }

    pub fn consumed_type_arguments(&self) -> &FxHashSet<ExprId> {
        &self.consumed_type_arguments
    }

    /// Elements that call a function-typed value.
    pub fn function_value_calls(&self) -> &FxHashMap<ElementId, FunctionValueCall> {
        &self.function_value_calls
    }

    /// The union that each bare name was looked up in, where it is not a case of it.
    pub(crate) fn names_that_are_no_case(&self) -> &FxHashMap<ExprId, UnionType> {
        &self.names_that_are_no_case
    }

    /// The visible binding each environment read resolved to, by the read's expression.
    pub fn environment_bindings(&self) -> &FxHashMap<ExprId, Name> {
        &self.environment_bindings
    }

    /// The visible binding each override resolved to, by its value expression.
    pub fn override_bindings(&self) -> &FxHashMap<ExprId, Name> {
        &self.override_bindings
    }

    /// Resolves `env.name` among the environment values the module can see: its own, the
    /// internal ones of its library and the exported ones of its imports, under any alias.
    /// Returns the visible binding and the value's declared type, or reports
    /// `unknown-environment-value` or `ambiguous-environment-value` and returns `None`.
    fn resolve_environment_value(&mut self, name: &Name, span: TextSpan) -> Option<(Name, Type)> {
        let mut candidates: Vec<(Name, ResolvedPreparedItem)> = Vec::new();
        let bindings = self
            .module
            .environment_bindings()
            .filter(|binding| {
                nx_hir::environment_binding_name(binding.visible_name.as_str())
                    == Some(name.as_str())
            })
            .cloned()
            .collect::<Vec<_>>();
        for binding in bindings {
            let Some(resolved) = self.module.resolve_prepared_item(&binding) else {
                continue;
            };
            if candidates
                .iter()
                .any(|(_, seen)| seen.declaring_origin() == resolved.declaring_origin())
            {
                continue;
            }
            candidates.push((binding.visible_name.clone(), resolved));
        }
        candidates.sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));
        match candidates.len() {
            0 => {
                self.error(
                    "unknown-environment-value",
                    format!(
                        "No environment value named '{name}' is visible here; declare it with \
                         `environment {name}: Type = default`, or import the module that \
                         exports it"
                    ),
                    span,
                );
                None
            }
            1 => {
                let (visible, resolved) = candidates.pop()?;
                let declaring_module = resolved.module_identity().to_string();
                let ty_ref = match &resolved {
                    ResolvedPreparedItem::Raw {
                        item: Item::Value(value),
                        ..
                    } => value.ty.clone(),
                    ResolvedPreparedItem::Imported { item, .. } => match &item.item {
                        InterfaceItemKind::Value { ty, .. } => ty.clone(),
                        _ => None,
                    },
                    _ => None,
                };
                let ty = ty_ref
                    .map(|ty_ref| {
                        self.type_from_type_ref_in_quietly(Some(&declaring_module), &ty_ref)
                    })
                    .unwrap_or(Type::Error);
                Some((visible, ty))
            }
            _ => {
                let modules = candidates
                    .iter()
                    .map(|(_, resolved)| format!("'{}'", resolved.module_identity()))
                    .collect::<Vec<_>>()
                    .join(" and ");
                self.error(
                    "ambiguous-environment-value",
                    format!(
                        "'env.{name}' is ambiguous: environment values named '{name}' are \
                         declared in {modules}"
                    ),
                    span,
                );
                None
            }
        }
    }

    /// The type an override with `path` sets, starting from the value's declared type, or `None`
    /// after reporting `environment-path` when a step is not a field of a record.
    fn environment_path_type(
        &mut self,
        name: &Name,
        ty: Type,
        path: &[Name],
        span: TextSpan,
    ) -> Option<Type> {
        let mut current = ty;
        let mut spelled = format!("env.{name}");
        for field_name in path {
            if current.is_error() {
                return Some(Type::Error);
            }
            let field = match &current {
                Type::Named(named) if named.args().is_empty() => {
                    match self.record_shape_of(named) {
                        Ok(Some(shape)) => shape
                            .fields
                            .iter()
                            .find(|field| field.name == *field_name)
                            .map(|field| (field.module_identity.clone(), field.ty.clone())),
                        _ => None,
                    }
                }
                _ => None,
            };
            let Some((declaring_module, field_ty)) = field else {
                self.error(
                    "environment-path",
                    format!(
                        "'{spelled}.{field_name}' does not name a field: '{spelled}' is a {current}, \
                         and an override path can only step through fields of a record"
                    ),
                    span,
                );
                return None;
            };
            current = self.type_from_type_ref_in_quietly(Some(&declaring_module), &field_ty);
            spelled = format!("{spelled}.{field_name}");
        }
        Some(current)
    }

    /// Checks one override: resolves the value it names, the field its path reaches, and its
    /// value against that field's type. The value is inferred in any case.
    fn check_environment_override(&mut self, provided: &nx_hir::ast::EnvOverride) {
        self.check_environment_entry(provided, false);
    }

    /// Checks one override, or with `in_bundle` one `env.Update` entry, which may also give a
    /// record-typed value or field that record's update record to patch it with.
    fn check_environment_entry(&mut self, provided: &nx_hir::ast::EnvOverride, in_bundle: bool) {
        let actual = self.infer_for_site(provided.value);
        let Some((binding, ty)) = self.resolve_environment_value(&provided.name, provided.span)
        else {
            return;
        };
        self.override_bindings.insert(provided.value, binding);
        let Some(expected) =
            self.environment_path_type(&provided.name, ty, &provided.path, provided.span)
        else {
            return;
        };
        if in_bundle {
            if let (Type::Named(actual), Type::Named(expected)) = (&actual, &expected) {
                let target = self
                    .record_definition_for(actual)
                    .and_then(|record| record.update_target().cloned());
                let patches = target
                    .is_some_and(|target| self.update_patches_record(actual, &target, expected));
                if patches && actual.args() == expected.args() {
                    return;
                }
            }
        }
        let mut spelled = format!("env.{}", provided.name);
        for field in &provided.path {
            spelled = format!("{spelled}.{field}");
        }
        self.check_typed_binding_for(
            Some(provided.value),
            &actual,
            &expected,
            provided.span,
            "value-type-mismatch",
            format!("Override of '{spelled}'"),
            &spelled,
        );
    }

    /// Checks the module's top-level provides: an override as an element's is, and a bundle
    /// against `env.Update`.
    pub fn infer_module_provides(&mut self, provides: &[nx_hir::ProvideDecl]) {
        let mut overrides = Vec::new();
        for provide in provides {
            match provide {
                nx_hir::ProvideDecl::Override(provided) => {
                    self.check_environment_override(provided);
                    overrides.push(provided.clone());
                }
                nx_hir::ProvideDecl::Bundle { value, span } => {
                    let actual = self.infer_expr(*value);
                    self.check_environment_bundle(&actual, *span);
                }
            }
        }
    }

    /// Checks that a bundle applied by a top-level `provide` is an `env.Update`.
    fn check_environment_bundle(&mut self, actual: &Type, span: TextSpan) {
        if actual.is_error() || Self::is_environment_update_type(actual) {
            return;
        }
        self.error(
            "value-type-mismatch",
            format!(
                "`provide env with` applies an `env.Update` bundle, but this is a {actual}; to \
                 set one value, write `env.name=value`"
            ),
            span,
        );
    }

    /// Whether `ty` is the bundle type `env.Update`.
    fn is_environment_update_type(ty: &Type) -> bool {
        matches!(ty, Type::Named(named) if named.name.as_str() == nx_hir::ENVIRONMENT_UPDATE_TYPE)
    }

    /// Checks the overrides of one element or `provide` block: each on its own, and the same
    /// path written twice.
    fn check_environment_overrides(&mut self, overrides: &[nx_hir::ast::EnvOverride]) {
        self.check_environment_duplicates(overrides);
        for provided in overrides {
            self.check_environment_override(provided);
        }
    }

    /// Reports a path written twice in one list of overrides.
    fn check_environment_duplicates(&mut self, overrides: &[nx_hir::ast::EnvOverride]) {
        let mut seen: Vec<(Name, Vec<Name>)> = Vec::new();
        for provided in overrides {
            let key = (provided.name.clone(), provided.path.clone());
            if seen.contains(&key) {
                let mut spelled = format!("env.{}", provided.name);
                for field in &provided.path {
                    spelled = format!("{spelled}.{field}");
                }
                self.error(
                    "duplicate-property",
                    format!("'{spelled}' is overridden more than once here"),
                    provided.span,
                );
            }
            seen.push(key);
        }
    }

    /// The type each use site bound to each of its target's type parameters, by element.
    pub fn resolved_type_arguments(&self) -> &FxHashMap<ElementId, Vec<(Name, Type)>> {
        &self.resolved_type_arguments
    }

    /// Returns what each number with a unit resolved to.
    pub fn unit_literals(&self) -> &FxHashMap<ExprId, UnitLiteral> {
        &self.unit_literals
    }

    /// Returns the number type expected of each value written where one with units is.
    pub fn unit_sites(&self) -> &FxHashMap<ExprId, Type> {
        &self.unit_sites
    }

    /// Returns the values that were read as the implicit case of the union expected of them.
    pub fn implicit_cases(&self) -> &FxHashMap<ExprId, ImplicitCase> {
        &self.implicit_cases
    }

    /// Returns the values of unknown type at a union with an implicit case, and the union's name.
    ///
    /// <para>Each is an error unless one has been reported already: such a value cannot be told
    /// from one of the union's.</para>
    pub fn unknown_implicit_values(&self) -> &FxHashMap<ExprId, String> {
        &self.unknown_implicit_values
    }

    /// Returns the operands of spreads whose type is not known, and what to report for each when no
    /// error has been reported already.
    pub fn unknown_spreads(&self) -> &FxHashMap<ExprId, String> {
        &self.unknown_spreads
    }

    /// Returns the numeric literals that took a numeric type from their site, and the type each
    /// took.
    pub fn converted_literals(&self) -> &FxHashMap<ExprId, Primitive> {
        &self.converted_literals
    }

    /// Returns the constant expressions that took a numeric type from their site, and the literal
    /// each folded to before taking it.
    pub fn folded_constants(&self) -> &FxHashMap<ExprId, ast::Literal> {
        &self.folded_constants
    }

    /// Returns the string conversions analysis decided on: the additions that concatenate, the
    /// operands rendered as text, and the text bodies joined into one string.
    pub fn string_conversions(&self) -> &StringConversions {
        &self.string_conversions
    }

    /// The branches of a join that widen, and the numeric type each widens to.
    pub fn lifted_joins(&self) -> &FxHashSet<ExprId> {
        &self.lifted_joins
    }

    /// The values that bind to a constrained site with a runtime check. See
    /// [`Self::constraint_checks`]'s field.
    pub fn constraint_checks(&self) -> &FxHashMap<ExprId, ConstraintCheckSite> {
        &self.constraint_checks
    }

    pub fn widened_joins(&self) -> &FxHashMap<ExprId, Primitive> {
        &self.widened_joins
    }

    /// Returns each `props.name`, and the prop it reads.
    pub fn props_reads(&self) -> &FxHashMap<ExprId, Name> {
        &self.props_reads
    }

    /// Returns each use of `props` as a whole value, and the props it holds with their types.
    pub fn props_values(&self) -> &FxHashMap<ExprId, Vec<(Name, Type)>> {
        &self.props_values
    }

    /// Returns the reads of spread fields that were promised an id.
    pub fn spread_reads(&self) -> &SpreadReads {
        &self.spread_reads
    }

    /// Returns what each construction by position constructs.
    pub fn constructions(&self) -> FxHashMap<ExprId, Construction> {
        let built = self.constructions.iter().filter_map(|(expr, state)| {
            let ConstructionState::Built(construction) = state else {
                return None;
            };
            Some((*expr, construction.clone()))
        });
        built.collect()
    }

    /// Returns what each spread sets, by its operand.
    pub fn spread_sites(&self) -> &FxHashMap<ExprId, SpreadSite> {
        &self.spread_sites
    }

    /// Returns the collected diagnostics.
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// Returns the type environment.
    pub fn env(&self) -> &TypeEnvironment {
        &self.env
    }

    /// Consumes the context and returns the environment and diagnostics.
    ///
    /// <para>The diagnostics are in source order, whatever order the declarations were checked
    /// in.</para>
    pub fn finish(mut self) -> (TypeEnvironment, Vec<Diagnostic>) {
        self.report_bare_names();
        self.report_missing_units();
        self.apply_call_hints();
        let mut diagnostics = without_repeats(self.diagnostics);
        diagnostics.sort_by_key(|diagnostic| {
            diagnostic
                .labels()
                .iter()
                .find(|label| label.primary)
                .map(|label| label.range.start())
        });
        (self.env, diagnostics)
    }

    fn register_type_definitions(&mut self) {
        let bindings = self
            .module
            .bindings(PreparedNamespace::Type)
            .cloned()
            .collect::<Vec<_>>();

        for binding in bindings {
            let Some(resolved) = self.module.resolve_prepared_item(&binding) else {
                continue;
            };
            // The declaration this name reaches, which is what makes the type it denotes the same
            // type wherever else it is reached — under another name, or from another module.
            let origin = DeclaringOrigin::new(resolved.module_identity(), resolved.definition_id());

            match resolved {
                ResolvedPreparedItem::Raw {
                    item: Item::TypeAlias(ref alias),
                    ..
                } => {
                    self.type_aliases.insert(
                        binding.visible_name.clone(),
                        TypeAliasInfo {
                            target: alias.ty.clone(),
                            units: alias.units.clone(),
                            origin: origin.clone(),
                            // A workspace peer's alias arrives raw, just as a local one does.
                            foreign: origin.module_identity() != self.module.module_identity(),
                        },
                    );
                }
                ResolvedPreparedItem::Imported { ref item, .. } => {
                    if let Some(alias) = interface_type_alias(item) {
                        self.type_aliases.insert(
                            binding.visible_name.clone(),
                            TypeAliasInfo {
                                target: alias.ty,
                                units: alias.units,
                                origin: origin.clone(),
                                foreign: true,
                            },
                        );
                    } else if let Some(mut union_def) = interface_union(item) {
                        union_def.name = binding.visible_name.clone();
                        self.union_defs.insert(
                            binding.visible_name.clone(),
                            UnionEntry {
                                def: union_def,
                                origin: Some(origin),
                            },
                        );
                    } else if matches!(item.item, InterfaceItemKind::Record { .. }) {
                        self.record_origins
                            .insert(binding.visible_name.clone(), origin);
                    }
                }
                ResolvedPreparedItem::Raw {
                    item: Item::Record(_),
                    ..
                } => {
                    self.record_origins
                        .insert(binding.visible_name.clone(), origin);
                }
                ResolvedPreparedItem::Raw {
                    item: Item::Union(ref union_def),
                    ..
                } => {
                    let mut union_def = union_def.clone();
                    union_def.name = binding.visible_name.clone();
                    self.union_defs.insert(
                        binding.visible_name.clone(),
                        UnionEntry {
                            def: union_def,
                            origin: Some(origin),
                        },
                    );
                }
                _ => {}
            }
        }

        let element_bindings = self
            .module
            .bindings(PreparedNamespace::Element)
            .cloned()
            .collect::<Vec<_>>();

        for binding in element_bindings {
            if binding.kind != PreparedItemKind::Component {
                continue;
            }
            let Some(resolved) = self.module.resolve_prepared_item(&binding) else {
                continue;
            };
            self.component_origins
                .insert(binding.visible_name.clone(), resolved.declaring_origin());
        }
    }

    /// Checks every locally declared record's own field types and defaults.
    ///
    /// <para>A generic record's fields are checked under a rigid scope, where each of its type
    /// parameters denotes its own type and nothing else: that is what makes `value:T = "text"` a
    /// mismatch and `items:T[]` fine. Resolving each field type, default or not, is also what
    /// reports a malformed applied type where it was written.</para>
    fn validate_local_record_defaults(&mut self) {
        let local_items = self.module.raw_module().items().to_vec();
        // The inline emit payloads of a component that resolution already rejected for typing a
        // payload field by one of its type parameters, each with the parameter names that are no
        // type outside the component. Those names resolve to an error in the payload, so the
        // rejected field is not reported again as an unresolved type, while every other name the
        // payloads write still is.
        let rejected_payload_parameters: FxHashMap<Name, Vec<Name>> = local_items
            .iter()
            .filter_map(|item| match item {
                Item::Component(component) => Some(component),
                _ => None,
            })
            .filter_map(
                |component| match self.effective_component_contract(&component.name) {
                    Err(nx_hir::ComponentResolutionError::TypeParameterInEmitPayload {
                        parameter,
                        ..
                    }) => Some((component, parameter)),
                    _ => None,
                },
            )
            .flat_map(|(component, parameter)| {
                // The rejected parameter may be inherited, so it is not always a declared one.
                let mut parameters: Vec<Name> = component
                    .type_params
                    .iter()
                    .map(|param| param.name.clone())
                    .collect();
                parameters.push(parameter);
                component
                    .emits
                    .iter()
                    .filter(|emit| emit.kind == nx_hir::ComponentEmitKind::Inline)
                    .map(|emit| (emit.action_name.clone(), parameters.clone()))
                    .collect::<Vec<_>>()
            })
            .collect();
        for item in local_items {
            if let Item::Record(record_def) = item {
                // A derived update or state record's fields are copies of its target's, with
                // defaults stripped, so there is nothing here that the target's own pass does not
                // already cover — and resolving them again would report each malformed field type
                // twice.
                if record_def.is_derived() {
                    continue;
                }
                let owner = self.record_origins.get(&record_def.name).cloned();
                let type_param_names: Vec<Name> = record_def
                    .type_params
                    .iter()
                    .map(|param| param.name.clone())
                    .collect();
                let mut scope = Self::rigid_type_parameter_scope(&type_param_names, owner);
                self.bind_parameter_property_unions(&mut scope, &type_param_names, None);
                if let Some(parameters) = rejected_payload_parameters.get(&record_def.name) {
                    for parameter in parameters {
                        scope.entry(parameter.clone()).or_insert(Type::Error);
                    }
                }
                let previous_scope = std::mem::replace(&mut self.type_parameter_scope, scope);
                // A record's fields are built in order, the inherited ones first, so a default
                // reads the ones before it. Any other name, its own included, is the module's.
                let mut inherited = match self.effective_record_shape(&record_def.name) {
                    Ok(Some(shape)) => shape.fields,
                    _ => Vec::new(),
                };
                inherited.retain(|field| {
                    record_def
                        .properties
                        .iter()
                        .all(|prop| prop.name != field.name)
                });
                self.env.push_scope();
                self.bind_sibling_fields(inherited.iter().map(|field| {
                    let module = Some(field.module_identity.as_str());
                    (&field.name, module, &field.ty, field.optional)
                }));
                for prop in &record_def.properties {
                    let expected = self.property_slot_type(prop.span, &prop.name, &prop.ty);
                    if let Some(default_expr) = prop.default {
                        let actual = self.infer_for_site(default_expr);
                        self.check_typed_binding_for(
                            Some(default_expr),
                            &actual,
                            &expected,
                            prop.span,
                            "record-default-type-mismatch",
                            format!("Default value for record property '{}'", prop.name),
                            prop.name.as_str(),
                        );
                    }
                    self.bind_sibling_fields([(&prop.name, None, &prop.ty, prop.optional)]);
                }
                self.env.pop_scope();
                self.type_parameter_scope = previous_scope;
            }
        }
    }

    /// Resolves each local type alias's target, so a target that is not a type is reported where
    /// the alias was written rather than at whichever use site reaches it first.
    ///
    /// <para>`type Rows = Names*` where `Names` already carries an occurrence is the case this
    /// exists for: the parse validator sees no second suffix to object to, and an alias nobody
    /// uses would otherwise never be resolved at all.</para>
    fn validate_local_type_aliases(&mut self) {
        let local_items = self.module.raw_module().items().to_vec();
        // Recorded before any of them is resolved, because resolving one alias can reach another
        // declared after it, and that one's report belongs on its own declaration too.
        for item in &local_items {
            if let Item::TypeAlias(alias) = item {
                self.local_type_alias_spans
                    .insert(alias.name.clone(), alias.span);
            }
        }
        for item in local_items {
            if let Item::TypeAlias(alias) = item {
                // An alias an earlier one already reached is resolved and reported already: this
                // loop walks declarations in source order, and an alias may name one declared
                // after it. Walking it again here would report whatever is wrong with its target
                // a second time, and whether that happened would depend on declaration order.
                if self.resolved_type_aliases.contains_key(&alias.name) {
                    if self
                        .type_aliases
                        .get(&alias.name)
                        .is_some_and(|info| self.cyclic_alias_origins.contains(&info.origin))
                    {
                        self.error(
                            "type-alias-cycle",
                            format!("Type alias '{}' forms a cycle", alias.name),
                            alias.span,
                        );
                    }
                    continue;
                }
                // The answer is cached under the alias's name, so this is the resolution every
                // use of the alias reads. Resolving the target here and again at the first use
                // would report whatever is wrong with it twice, once at each span.
                let ty = self.resolve_local_alias_target(&alias.name, alias.span, &alias.ty);
                let ty = Self::with_declared_units(ty, alias.units.as_ref());
                self.resolved_type_aliases.insert(alias.name.clone(), ty);
            }
        }
    }

    /// Resolves one local alias's target exactly as a use site reaching that alias would.
    ///
    /// <para>`seen` starts with the alias's own name and the target resolves unscoped, which is
    /// what [`Self::resolve_named_type`] does, so the eager pass and a use site cannot disagree
    /// about the answer they cache. It matters most for a cycle: entering the walk at the target
    /// instead of at the alias leaves the alias out of `seen` until the loop comes back round, so
    /// the cycle closes on whichever name completes it -- which may be one another module
    /// declared, leaving the report naming that alias while underlining this one.</para>
    fn resolve_local_alias_target(
        &mut self,
        name: &Name,
        span: TextSpan,
        target: &ast::TypeRef,
    ) -> Type {
        let mut seen = FxHashSet::default();
        seen.insert(name.clone());
        let enclosing_span = std::mem::replace(&mut self.type_ref_span, span);
        let enclosing_ordinals = std::mem::take(&mut self.type_name_ordinals);
        let origin = self
            .type_aliases
            .get(name)
            .map(|alias| alias.origin.clone());
        if let Some(origin) = &origin {
            self.foreign_alias_stack.insert(origin.clone());
        }
        let ty = self.type_from_type_ref_walk(None, target, &mut seen, false);
        if let Some(origin) = &origin {
            self.foreign_alias_stack.remove(origin);
            if self.cyclic_alias_origins.contains(origin) {
                self.error(
                    "type-alias-cycle",
                    format!("Type alias '{}' forms a cycle", name),
                    span,
                );
            }
        }
        self.type_name_ordinals = enclosing_ordinals;
        self.type_ref_span = enclosing_span;
        ty
    }

    fn validate_local_union_defaults(&mut self) {
        let local_items = self.module.raw_module().items().to_vec();
        for item in local_items {
            if let Item::Union(union_def) = item {
                // As for a record: a default reads the fields of the union's abstract base, and the
                // case's own fields before it.
                let inherited = match union_def.base.as_ref() {
                    Some(base) => self.union_base_fields(None, base),
                    None => Vec::new(),
                };
                for case in &union_def.cases {
                    self.env.push_scope();
                    self.bind_sibling_fields(inherited.iter().map(|field| {
                        let module = Some(field.module_identity.as_str());
                        (&field.name, module, &field.ty, field.optional)
                    }));
                    for field in &case.fields {
                        // Resolved whether or not it has a default, so a type reference that names
                        // nothing usable — a generic record with no arguments, say — is reported
                        // where it was written.
                        let expected = self.property_slot_type(field.span, &field.name, &field.ty);
                        if let Some(default_expr) = field.default {
                            if let Some(percent) = Self::percent_of_case(case) {
                                self.percent_case_values.insert(default_expr, percent);
                            }
                            let actual = self.infer_for_site(default_expr);
                            self.check_typed_binding_for(
                                Some(default_expr),
                                &actual,
                                &expected,
                                field.span,
                                "union-case-default-type-mismatch",
                                format!(
                                    "Default value for union case field '{}.{}.{}'",
                                    union_def.name, case.name, field.name
                                ),
                                field.name.as_str(),
                            );
                        }
                        self.bind_sibling_fields([(&field.name, None, &field.ty, field.optional)]);
                    }
                    self.env.pop_scope();
                }
            }
        }
    }

    /// Binds every visible function to its signature, its result unknown when it declares none.
    fn register_function_signatures(&mut self) {
        let functions = |module: &PreparedModule, namespace| {
            module
                .bindings(namespace)
                .filter(|binding| binding.kind == PreparedItemKind::Function)
                .cloned()
                .collect::<Vec<_>>()
        };
        for binding in functions(self.module, PreparedNamespace::Value) {
            let name = binding.visible_name.clone();
            let Some(resolved) = self.module.resolve_prepared_item(&binding) else {
                continue;
            };
            let Some((params, result)) = self.declared_signature(&resolved) else {
                continue;
            };
            let origin = resolved.declaring_origin();
            if let Some(result) = &result {
                self.function_results.insert(origin.clone(), result.clone());
            }
            let result = result.unwrap_or_else(|| self.untyped_name(&name, origin, true));
            self.env.bind(name, Type::function(params, result));
        }
        // A name can be a value's and, as a tag, still a function's.
        for binding in functions(self.module, PreparedNamespace::Element) {
            let origin = DeclaringOrigin::new(
                binding.module_identity(self.module.module_identity()),
                binding.definition_id(),
            );
            let name = binding.visible_name.clone();
            let is_bound = self
                .untyped_names
                .get(&name)
                .is_some_and(|untyped| untyped.origin == origin);
            if is_bound || self.function_results.contains_key(&origin) {
                continue;
            }
            let resolved = self.module.resolve_prepared_item(&binding);
            match resolved.and_then(|resolved| self.declared_signature(&resolved)) {
                Some((_, Some(result))) => {
                    self.function_results.insert(origin, result);
                }
                Some((_, None)) => {
                    self.untyped_tags.insert(name, origin);
                }
                None => {}
            }
        }
    }

    /// The parameters of a function and the result type it declares, or `None` for another item.
    ///
    /// <para>A function's parameter and return annotations are names the *declaring* module wrote,
    /// so they are resolved there. Resolving them here would let an unrelated local declaration
    /// sharing the spelling become an imported function's signature. A local signature is the one
    /// its declaration is checked with, so a call has the same one above and below it, and what
    /// resolving it reports is reported once.</para>
    fn declared_signature(
        &mut self,
        resolved: &ResolvedPreparedItem,
    ) -> Option<(Vec<FunctionParam>, Option<Type>)> {
        let module = resolved.module_identity();
        Some(match resolved {
            ResolvedPreparedItem::Raw {
                item: Item::Function(func),
                origin: PreparedBindingOrigin::Local,
                ..
            } => {
                self.reject_reserved_intrinsic_name(&func.name, "function", func.span);
                let mut params = Vec::with_capacity(func.params.len());
                for param in &func.params {
                    let ty = self.property_slot_type(param.span, &param.name, &param.ty);
                    params.push(self.signature_param(param, ty));
                }
                let result = func
                    .return_type
                    .as_ref()
                    .map(|ty| self.type_from_type_ref_at(self.annotation_span(func.span), ty));
                (params, result)
            }
            ResolvedPreparedItem::Raw {
                item: Item::Function(func),
                ..
            } => (
                self.foreign_signature_params(
                    module,
                    func.params
                        .iter()
                        .map(|param| (&param.name, &param.ty, param.is_content, param.optional)),
                ),
                func.return_type
                    .as_ref()
                    .map(|ty| self.type_from_type_ref_in_quietly(Some(module), ty)),
            ),
            ResolvedPreparedItem::Imported { item, .. } => {
                let function = interface_function_signature(item)?;
                (
                    self.foreign_signature_params(
                        module,
                        function.params.iter().map(|param| {
                            (&param.name, &param.ty, param.is_content, param.optional)
                        }),
                    ),
                    function
                        .return_type
                        .map(|ty| self.type_from_type_ref_in_quietly(Some(module), ty)),
                )
            }
            _ => return None,
        })
    }

    /// Rejects a top-level declaration that would bind an intrinsic's name.
    ///
    /// <para>The intrinsic resolves first at every call, so the declaration could never be reached
    /// through that name; saying so here is what keeps the author from writing it and wondering
    /// why it does nothing.</para>
    fn reject_reserved_intrinsic_name(&mut self, name: &Name, kind: &str, span: TextSpan) {
        if nx_hir::is_update_intrinsic(name.as_str()) {
            self.error(
                "intrinsic-name-reserved",
                format!(
                    "'{}' is an intrinsic function and cannot be declared as a {}",
                    name, kind
                ),
                span,
            );
        }
    }

    /// Binds every visible value to its declared type, or as unknown when it has none.
    fn register_values(&mut self) {
        let bindings = self
            .module
            .bindings(PreparedNamespace::Value)
            .cloned()
            .collect::<Vec<_>>();
        for binding in bindings {
            let Some(resolved) = self.module.resolve_prepared_item(&binding) else {
                continue;
            };
            let origin = resolved.declaring_origin();
            let ty = match &resolved {
                ResolvedPreparedItem::Raw {
                    item: Item::Value(value),
                    origin: PreparedBindingOrigin::Local,
                    ..
                } => value
                    .ty
                    .as_ref()
                    .map(|ty| self.type_from_type_ref_at(self.annotation_span(value.span), ty)),
                // An imported value's annotation is a name the *declaring* module wrote, so it is
                // resolved there. Resolving it here would let an unrelated local declaration
                // sharing the spelling become the imported value's type.
                ResolvedPreparedItem::Raw {
                    item: Item::Value(ValueDef { ty, .. }),
                    ..
                }
                | ResolvedPreparedItem::Imported {
                    item:
                        InterfaceItem {
                            item: InterfaceItemKind::Value { ty, .. },
                            ..
                        },
                    ..
                } => ty.as_ref().map(|ty| {
                    self.type_from_type_ref_in_quietly(Some(origin.module_identity()), ty)
                }),
                _ => continue,
            };
            let ty = match ty {
                Some(ty) => ty,
                None => self.untyped_name(&binding.visible_name, origin, false),
            };
            self.env.bind(binding.visible_name.clone(), ty);
        }
    }

    /// Checks the initializer of a value of this module against the type it declares, if any.
    fn check_annotated_value(&mut self, value: &ValueDef) {
        let Some(ty_ref) = value.ty.as_ref() else {
            return;
        };
        self.reject_reserved_intrinsic_name(&value.name, "value", value.span);
        let actual = self.infer_for_site(value.value);
        let expected = self.type_from_type_ref_at(self.annotation_span(value.span), ty_ref);
        self.check_typed_binding_for(
            Some(value.value),
            &actual,
            &expected,
            value.span,
            "value-type-mismatch",
            format!("Initializer for value '{}'", value.name),
            value.name.as_str(),
        );
    }

    /// The type of a value of this module that declares none.
    fn infer_untyped_value(&mut self, value: &ValueDef) -> Type {
        self.reject_reserved_intrinsic_name(&value.name, "value", value.span);
        let actual = self.infer_expr(value.value);
        if let Type::ContextualName(name) = &actual {
            // A bare name has no type of its own: it resolves only against a declared type, which
            // an unannotated binding does not supply.
            let message = if name.as_str() == "null" {
                "`null` is not a value; the absent value is written `{}`".to_string()
            } else {
                format!(
                    "'{}' is a bare name, which resolves only against a declared type; annotate \
                     '{}' with the type it should resolve against, or write the value in braces",
                    name, value.name
                )
            };
            self.error("contextual-name-without-expected-type", message, value.span);
            return Type::Error;
        }
        if Self::mentions_never(&actual) {
            // `{}` has a real type and this binding could simply take it. It is reported anyway,
            // and only here, where the binding has a name to put in the message: a binding whose
            // type is fixed by the empty value says nothing about what it holds, and the next
            // reader has no way to find out. The annotation is required for legibility, not
            // because the system cannot type it, so the binding keeps the type it has rather than
            // poisoning to `Error` — exactly as `infer_function` does for a result. A legibility
            // rule reports once and leaves the program otherwise typed.
            self.error(
                "empty-value-type-unknown",
                format!(
                    "Cannot determine the item type of the empty value bound to '{}'; annotate \
                     the binding with the type you mean, as in 'let {}: string* = {{}}'",
                    value.name, value.name
                ),
                value.span,
            );
        }
        actual
    }

    fn resolve_function_definition(&self, name: &Name) -> Option<ResolvedPreparedItem> {
        self.module
            .resolve_binding(PreparedNamespace::Element, name)
            .and_then(|binding| self.module.resolve_prepared_item(binding))
            .and_then(|resolved| match &resolved {
                ResolvedPreparedItem::Raw {
                    item: Item::Function(_),
                    ..
                } => Some(resolved),
                ResolvedPreparedItem::Imported { item, .. }
                    if matches!(item.item, InterfaceItemKind::Function { .. }) =>
                {
                    Some(resolved)
                }
                _ => None,
            })
    }

    fn resolve_component_definition(&self, name: &Name) -> Option<ResolvedPreparedItem> {
        self.module
            .resolve_binding(PreparedNamespace::Element, name)
            .and_then(|binding| self.module.resolve_prepared_item(binding))
            .and_then(|resolved| match &resolved {
                ResolvedPreparedItem::Raw {
                    item: Item::Component(_),
                    ..
                } => Some(resolved),
                ResolvedPreparedItem::Imported { item, .. }
                    if matches!(item.item, InterfaceItemKind::Component { .. }) =>
                {
                    Some(resolved)
                }
                _ => None,
            })
    }

    fn resolve_record_definition(&self, name: &Name) -> Option<nx_hir::RecordDef> {
        nx_hir::resolve_record_definition(self.module, name)
    }

    fn resolve_record_definition_with_origin(
        &self,
        name: &Name,
    ) -> Option<(String, nx_hir::RecordDef)> {
        nx_hir::resolve_record_definition_with_module(self.module, name)
    }

    /// The union an expression names, when it is a bare or dotted type name such as `Status` or
    /// `User.Property`.
    fn union_info_for_expr(&self, expr_id: ExprId) -> Option<UnionType> {
        let name = self.flattened_expr_name(expr_id)?;
        let mut seen = FxHashSet::default();
        self.union_info_from_name(&name, &mut seen)
    }

    /// The union a type name denotes here, following type aliases.
    fn union_info_from_name(&self, name: &Name, seen: &mut FxHashSet<Name>) -> Option<UnionType> {
        if let Some(entry) = self.union_defs.get(name) {
            return Some(entry.shape());
        }

        if let Some(alias) = self.type_aliases.get(name) {
            if !seen.insert(name.clone()) {
                return None;
            }
            if let ast::TypeRef::Name(target) = &alias.target {
                let target_info = self.union_info_from_name(target, seen);
                seen.remove(name);
                return target_info;
            }
            seen.remove(name);
        }

        None
    }

    /// Types a member access against a union whose type is already resolved.
    fn union_case_by_member(
        &mut self,
        union_info: &UnionType,
        member: &Name,
        span: TextSpan,
    ) -> Type {
        if union_info.cases.iter().any(|case| case == member) {
            return Type::union_case_type(
                union_info.name.clone(),
                member.clone(),
                union_info.origin().cloned(),
            );
        }
        self.report_unknown_union_case(union_info, member, span);
        Type::Error
    }

    /// Reports a member access that names something the union does not declare.
    fn report_unknown_union_case(&mut self, union_info: &UnionType, case: &Name, span: TextSpan) {
        let suggestion = Self::closest_candidate(case, &union_info.cases)
            .map(|s| format!("; did you mean `{}`?", s))
            .unwrap_or_default();
        self.error(
            "undefined-union-case",
            format!(
                "Union '{}' has no case named '{}'{} Cases: {}",
                self.display_union_name(union_info),
                case,
                suggestion,
                Self::candidate_list(&union_info.cases)
            ),
            span,
        );
    }

    /// Renders a union's name for a diagnostic, qualified when another union here shares it.
    ///
    /// <para>A message that says `union 'Fit'` while a different `Fit` is declared in the module
    /// the author is reading describes the wrong declaration to them: theirs does have the case the
    /// message says does not exist. Naming the declaring module is what tells the two apart, and it
    /// is added only when there are two to tell apart.</para>
    fn display_union_name(&self, union_info: &UnionType) -> String {
        let Some(origin) = union_info.origin() else {
            return union_info.name.to_string();
        };
        let shares_the_name_here = self
            .union_defs
            .get(&union_info.name)
            .is_some_and(|entry| entry.origin.as_ref() != Some(origin));
        if shares_the_name_here {
            format!("{}:{}", origin.module_identity(), union_info.name)
        } else {
            union_info.name.to_string()
        }
    }

    fn union_case_from_qualified_name<'info>(
        &'info self,
        name: &Name,
    ) -> Option<(&'info UnionEntry, &'info UnionCaseDef)> {
        let (union_name, case_name) = name.as_str().rsplit_once('.')?;
        let union_name = Name::new(union_name);
        let case_name = Name::new(case_name);
        let entry = match self.union_defs.get(&union_name) {
            Some(entry) => entry,
            None => self.union_entry_through_alias(&union_name)?,
        };
        let case = entry.def.cases.iter().find(|case| case.name == case_name)?;
        Some((entry, case))
    }

    /// The union an alias names, as in `g.Color.srgb` where `g.Color` aliases a union.
    ///
    /// <para>Reads only aliases already resolved, so callers resolve the alias first with
    /// [`Self::resolve_union_case_alias`].</para>
    fn union_entry_through_alias(&self, alias: &Name) -> Option<&UnionEntry> {
        let Some(Type::Union(union)) = self.resolved_type_aliases.get(alias) else {
            return None;
        };
        let origin = union.origin()?;
        self.foreign_union_defs.get(origin).or_else(|| {
            self.union_defs
                .values()
                .find(|entry| entry.origin.as_ref() == Some(origin))
        })
    }

    /// Resolves the alias a qualified case name starts with, so that
    /// [`Self::union_case_from_qualified_name`] can reach the union it names.
    fn resolve_union_case_alias(&mut self, name: &Name) {
        let Some((prefix, _)) = name.as_str().rsplit_once('.') else {
            return;
        };
        let prefix = Name::new(prefix);
        if !self.union_defs.contains_key(&prefix) {
            self.resolve_alias(&prefix);
        }
    }

    /// Resolves the alias this module knows as `alias`, if it hasn't been.
    fn resolve_alias(&mut self, alias: &Name) {
        if !self.type_aliases.contains_key(alias) || self.resolved_type_aliases.contains_key(alias)
        {
            return;
        }
        let before = self.diagnostics.len();
        self.resolve_named_type(alias, &mut FxHashSet::default());
        self.diagnostics.truncate(before);
    }

    /// The shortest name of an alias, visible here, of the union declared at `origin`.
    fn visible_union_alias(&mut self, origin: &DeclaringOrigin) -> Option<Name> {
        let aliases: Vec<Name> = self.type_aliases.keys().cloned().collect();
        // As in `type_from_type_ref_in_quietly`, this leaves no trace.
        let resolved_before = self.resolved_type_aliases.clone();
        for alias in &aliases {
            self.resolve_alias(alias);
        }
        let shortest = aliases
            .into_iter()
            .filter(|alias| {
                matches!(
                    self.resolved_type_aliases.get(alias),
                    Some(Type::Union(union)) if union.origin() == Some(origin)
                )
            })
            .min_by_key(|alias| (alias.as_str().len(), alias.to_string()));
        self.resolved_type_aliases = resolved_before;
        shortest
    }

    /// Converts a type reference, reporting a problem with the reference itself at `span`.
    ///
    /// <para>Every caller that knows where the reference was written goes through this, so that an
    /// applied type missing an argument or a bare generic record name underlines the annotation
    /// rather than the start of the file. See [`Self::type_ref_span`].</para>
    fn type_from_type_ref_at(&mut self, span: TextSpan, type_ref: &ast::TypeRef) -> Type {
        self.type_from_type_ref_in_at(span, None, type_ref)
    }

    /// Converts a type reference without reporting a problem with the reference itself.
    ///
    /// <para>For the signature pre-pass, which resolves every function's annotations before any
    /// body is inferred. A local function's annotations are resolved again by
    /// [`Self::infer_function`], which knows each one's span, so only that pass reports and one
    /// malformed annotation is one diagnostic underlined where it was written. An imported
    /// declaration's annotations are diagnosed by the check of the module that wrote them, where
    /// their spans mean something.</para>
    fn type_from_type_ref_in_quietly(
        &mut self,
        declaring_module: Option<&str>,
        type_ref: &ast::TypeRef,
    ) -> Type {
        let before = self.diagnostics.len();
        // A quiet resolution has to leave no trace: an alias it resolved for the first time would
        // otherwise answer every later use from the cache, with the diagnostics that resolution
        // produced already thrown away. So the cache is rolled back with them.
        let resolved_before = self.resolved_type_aliases.clone();
        let ty = self.type_from_type_ref_in(declaring_module, type_ref);
        self.diagnostics.truncate(before);
        self.resolved_type_aliases = resolved_before;
        ty
    }

    /// [`Self::type_from_type_ref_at`] for a reference written by `declaring_module`.
    fn type_from_type_ref_in_at(
        &mut self,
        span: TextSpan,
        declaring_module: Option<&str>,
        type_ref: &ast::TypeRef,
    ) -> Type {
        let previous = std::mem::replace(&mut self.type_ref_span, span);
        let ty = self.type_from_type_ref_in(declaring_module, type_ref);
        self.type_ref_span = previous;
        ty
    }

    /// Resolves a type reference's own names through the type-parameter scope first.
    ///
    /// <para>Only the names the reference spells directly are looked up there. Everything
    /// else — an alias's target, a foreign declaration's own signature — goes through the ordinary
    /// resolver, so a parameter shadows a type only where the author wrote the name.</para>
    fn resolve_named_type(&mut self, name: &Name, seen: &mut FxHashSet<Name>) -> Type {
        if let Some(alias) = self.type_aliases.get(name) {
            if let Some(resolved) = self.resolved_type_aliases.get(name) {
                return resolved.clone();
            }
            if !seen.insert(name.clone()) {
                self.cyclic_alias_origins
                    .extend(self.foreign_alias_stack.iter().cloned());
                self.cyclic_alias_origins.insert(alias.origin.clone());
                // The alias a cycle closes on is not always one this module wrote: the eager
                // alias pass enters the cycle from a local alias, so it closes on whichever name
                // completes the loop, which may be an imported one. That alias's span belongs to
                // the file that declared it and cannot underline anything here -- it can even run
                // past the end of this one. Where the name is not local, the reference that
                // reached it is the best span this file has.
                let span = self
                    .local_type_alias_spans
                    .get(name)
                    .copied()
                    .unwrap_or(self.type_ref_span);
                self.error(
                    "type-alias-cycle",
                    format!("Type alias '{}' forms a cycle", name),
                    span,
                );
                return Type::Error;
            }

            // An alias target was written outside any declaration, so no type parameter is in
            // scope for it; it may still be an applied type, which the walker resolves.
            //
            // A problem with the target belongs to the alias that wrote it, not to whatever
            // reference reached the alias first — which may be another alias, or a binding on a
            // line that names neither the target nor what is wrong with it. So the span is the
            // alias's for the length of the walk, and the caller's is put back afterwards.
            let target = alias.target.clone();
            let foreign = alias.foreign;
            let units = alias.units.clone();
            let origin = alias.origin.clone();
            let declaring_module = origin.module_identity().to_string();
            let enclosing_span = self
                .local_type_alias_spans
                .get(name)
                .copied()
                .map(|alias_span| std::mem::replace(&mut self.type_ref_span, alias_span));
            // The target is a reference of its own, whose names are counted apart from the
            // reference that reached the alias.
            let enclosing_ordinals = std::mem::take(&mut self.type_name_ordinals);
            let inserted = self.foreign_alias_stack.insert(origin.clone());
            if !inserted {
                self.cyclic_alias_origins
                    .extend(self.foreign_alias_stack.iter().cloned());
            }
            self.foreign_alias_depth += usize::from(foreign);
            let ty = self.type_from_type_ref_walk(Some(&declaring_module), &target, seen, false);
            self.foreign_alias_depth -= usize::from(foreign);
            if inserted {
                self.foreign_alias_stack.remove(&origin);
            }
            let ty = Self::with_declared_units(ty, units.as_ref());
            let ty = if foreign {
                match ty {
                    Type::Named(mut named) => {
                        named.name = name.clone();
                        Type::Named(named)
                    }
                    other => other,
                }
            } else {
                ty
            };
            self.type_name_ordinals = enclosing_ordinals;
            if let Some(enclosing_span) = enclosing_span {
                self.type_ref_span = enclosing_span;
            }
            seen.remove(name);
            self.resolved_type_aliases.insert(name.clone(), ty.clone());
            return ty;
        }

        if let Some(entry) = self.union_defs.get(name) {
            return Type::Union(entry.shape());
        }

        self.nominal_named_type(name)
    }

    /// The nominal type one visible name denotes, carrying the declaration it reaches.
    ///
    /// A record or component name reaches a declaration; `Element`, `object`, and a name that
    /// reaches nothing do not, and stay origin-less.
    fn nominal_named_type(&self, name: &Name) -> Type {
        let origin = self
            .record_origins
            .get(name)
            .or_else(|| self.component_origins.get(name))
            .cloned();
        Type::named_at(name.clone(), origin)
    }

    /// The parameters of a function that `declaring_module` declares, each type resolved there.
    fn foreign_signature_params<'p>(
        &mut self,
        declaring_module: &str,
        params: impl Iterator<Item = (&'p Name, &'p ast::TypeRef, bool, bool)>,
    ) -> Vec<FunctionParam> {
        params
            .map(|(name, ty, is_content, optional)| FunctionParam {
                name: name.clone(),
                ty: self.type_from_type_ref_in_quietly(Some(declaring_module), ty),
                is_content,
                optional,
            })
            .collect()
    }

    /// Records that `name` reaches a declaration without a type, which is unknown for now.
    fn untyped_name(&mut self, name: &Name, origin: DeclaringOrigin, is_function: bool) -> Type {
        let untyped = UntypedName {
            origin,
            is_function,
        };
        self.untyped_names.insert(name.clone(), untyped);
        Type::Error
    }

    /// What the declared function at `origin` returns.
    fn function_result(&self, origin: &DeclaringOrigin) -> Type {
        self.function_results
            .get(origin)
            .cloned()
            .unwrap_or(Type::Error)
    }

    /// Reports a call by position of a function-typed value, with the form that calls it.
    fn report_function_value_call(
        &mut self,
        callee: ExprId,
        params: &[FunctionParam],
        span: TextSpan,
    ) {
        let form = |name: &str| {
            std::iter::once(format!("<{name}"))
                .chain(params.iter().map(|param| format!("{}=...", param.name)))
                .collect::<Vec<_>>()
                .join(" ")
                + " />"
        };
        let name = match self.expr(callee) {
            ast::Expr::EnvRead { name, .. } => Some(Name::new(&format!("env.{name}"))),
            _ => self.flattened_expr_name(callee),
        };
        let message = match name {
            Some(name) => format!(
                "'{name}' is a function-typed value, so its arguments bind by name; call it as an \
                 element, {}",
                form(name.as_str())
            ),
            None => format!(
                "This is a function-typed value, so its arguments bind by name; pass it to a \
                 function that has a parameter of its type, `draw`, and call that as an element, {}",
                form("draw")
            ),
        };
        self.error("positional-call-of-function-value", message, span);
    }

    /// The form and parameters of a call's callee when it names a declared function under its
    /// own name, each parameter as its name and whether a caller may omit it.
    fn declared_function_callee(&mut self, callee: ExprId) -> Option<DeclaredCallee> {
        let name = self.flattened_expr_name(callee)?;
        let root = Name::new(name.as_str().split('.').next().unwrap_or_default());
        if self.is_local(&root) {
            return None;
        }
        let resolved = self.resolve_function_definition(&name)?;
        let (form, params) = match &resolved {
            ResolvedPreparedItem::Raw {
                item: Item::Function(function),
                ..
            } => (
                function.form,
                function
                    .params
                    .iter()
                    .map(|param| (param.name.clone(), param.ty.clone(), param.is_omissible()))
                    .collect::<Vec<_>>(),
            ),
            ResolvedPreparedItem::Imported { item, .. } => {
                let function = interface_function_signature(item)?;
                (
                    function.form,
                    function
                        .params
                        .iter()
                        .map(|param| (param.name.clone(), param.ty.clone(), param.is_omissible()))
                        .collect::<Vec<_>>(),
                )
            }
            _ => return None,
        };
        // A parameter whose declared type admits zero was rejected at the declaration and reads as
        // marked, as an element's property does, so a call that leaves it off is not a second
        // report of the same mistake.
        let module_identity = resolved.module_identity().to_string();
        let params = params
            .into_iter()
            .map(|(param_name, ty, omissible)| {
                let omissible = omissible
                    || self
                        .type_from_type_ref_in_quietly(Some(&module_identity), &ty)
                        .admits_zero();
                (param_name, omissible)
            })
            .collect();
        Some(DeclaredCallee {
            name: name.clone(),
            form,
            params,
        })
    }

    // The `Err` is large for the reason `RecordResolutionError` records: it carries the spans its
    // diagnostic prints.
    #[allow(clippy::result_large_err)]
    fn effective_record_shape(
        &self,
        name: &Name,
    ) -> Result<Option<nx_hir::EffectiveRecordShape>, nx_hir::RecordResolutionError> {
        effective_record_shape_for_name(self.module, name)
    }

    fn effective_component_contract(
        &self,
        name: &Name,
    ) -> Result<Option<nx_hir::EffectiveComponentContract>, nx_hir::ComponentResolutionError> {
        effective_component_contract_for_name(self.module, name)
    }

    fn record_type_satisfies_expected(&self, actual: &NamedType, expected: &NamedType) -> bool {
        // Applied types are invariant: an instantiation satisfies an expectation only when both
        // bind every parameter to the same type. A generic record has no ancestors, so the
        // arguments and the declaration are the whole comparison.
        if actual.args() != expected.args() {
            return false;
        }
        is_record_subtype(
            self.module,
            &actual.name,
            actual.origin(),
            &expected.name,
            expected.origin(),
        )
        .unwrap_or(false)
    }

    fn component_type_satisfies_expected(&self, actual: &NamedType, expected: &NamedType) -> bool {
        nx_hir::is_component_subtype(
            self.module,
            &actual.name,
            actual.origin(),
            &expected.name,
            expected.origin(),
        )
        .unwrap_or(false)
    }

    fn named_type_satisfies_expected(&self, actual: &NamedType, expected: &NamedType) -> bool {
        self.record_type_satisfies_expected(actual, expected)
            || self.component_type_satisfies_expected(actual, expected)
    }

    /// Decides whether a union satisfies an expected record type through its abstract base.
    ///
    /// The base is a name the *union's* module wrote, so it is resolved there. Resolving it here
    /// would let an unrelated local record of that name make the union satisfy a foreign base.
    fn union_type_satisfies_record(
        &self,
        union_name: &Name,
        union_origin: Option<&DeclaringOrigin>,
        expected: &NamedType,
    ) -> bool {
        let Some(entry) = self.union_entry_for(union_name, union_origin) else {
            return false;
        };
        let Some(base) = entry.def.base.as_ref() else {
            return false;
        };

        let base_origin = entry
            .origin
            .as_ref()
            .and_then(|origin| self.record_origin_in(origin.module_identity(), base));

        is_record_subtype(
            self.module,
            base,
            base_origin.as_ref(),
            &expected.name,
            expected.origin(),
        )
        .unwrap_or(false)
    }

    /// Returns the declaration a record name reaches in `module_identity`'s own namespace.
    fn record_origin_in(&self, module_identity: &str, name: &Name) -> Option<DeclaringOrigin> {
        if module_identity == self.module.module_identity() {
            return self.record_origins.get(name).cloned();
        }

        self.module
            .resolve_in_module(PreparedNamespace::Type, module_identity, name)
            .filter(|resolved| resolved.kind() == PreparedItemKind::Record)
            .map(|resolved| resolved.declaring_origin())
    }

    fn named_type_is_element_like(&self, name: &Name) -> bool {
        if name.as_str() == "Element" {
            return true;
        }

        if self
            .module
            .resolve_binding(PreparedNamespace::Element, name)
            .is_some()
        {
            true
        } else {
            self.module
                .resolve_binding(PreparedNamespace::Type, name)
                .or_else(|| self.module.resolve_binding(PreparedNamespace::Value, name))
                .is_none()
        }
    }

    fn type_satisfies_expected(&self, actual: &Type, expected: &Type) -> bool {
        if generic_type_satisfies_expected(actual, expected) {
            return true;
        }

        match (actual, expected) {
            // The bottom type satisfies every expectation, which is what makes it the bottom.
            (Type::Primitive(Primitive::Never), _) => true,
            // Occurrences follow the lattice and items follow this relation. An exactly-one
            // value at a suffixed site is a sequence of one — the one-level lift — and a value
            // that admits zero or many never satisfies an exactly-one site.
            (Type::Seq { .. }, Type::Seq { .. }) | (_, Type::Seq { .. }) => {
                let (item, occ) = actual.split();
                let (expected_item, expected_occ) = expected.split();
                occ.satisfies(expected_occ) && self.type_satisfies_expected(item, expected_item)
            }
            (Type::Seq { .. }, _) => false,
            (Type::Named(actual_name), Type::Named(expected_name))
                if expected_name.name.as_str() == "Element" =>
            {
                self.named_type_is_element_like(&actual_name.name)
            }
            (Type::Named(actual_name), Type::Named(expected_name)) => {
                self.named_type_satisfies_expected(actual_name, expected_name)
            }
            // The case must be a case of *that* union — the one declared at the same origin.
            // Matching on the name alone, or on the name and the case list, would let a same-named
            // local declaration's case stand in for a foreign union's.
            (Type::UnionCase(case), Type::Union(union)) => case.is_case_of(union),
            (Type::UnionCase(case), Type::Named(expected_name)) => {
                self.union_type_satisfies_record(&case.union, case.origin(), expected_name)
            }
            (Type::Union(union), Type::Named(expected_name)) => {
                self.union_type_satisfies_record(&union.name, union.origin(), expected_name)
            }
            (
                Type::Function { .. } | Type::AnyFunction { .. },
                Type::Function { .. } | Type::AnyFunction { .. },
            ) => self.function_satisfies_expected(actual, expected).is_ok(),
            _ => false,
        }
    }

    /// Checks a function's type against a function type by parameter name, under this checker's
    /// own relation, so a parameter typed by a record or a component subtype pairs the way any
    /// other binding does.
    // The `Err` is large for the reason `check_function_satisfies` records.
    #[allow(clippy::result_large_err)]
    fn function_satisfies_expected(
        &self,
        actual: &Type,
        expected: &Type,
    ) -> Result<(), FunctionMismatch> {
        check_function_types(actual, expected, &mut |value, target| {
            self.type_satisfies_expected(value, target)
        })
        .unwrap_or(Ok(()))
    }

    /// True when `never` occurs anywhere in this type.
    ///
    /// <para>Only the empty value puts it there, so this asks whether the type was fixed by one.
    /// It looks through a function's return type as well as through an occurrence, because an
    /// unannotated `let f(x) = {}` is a binding whose type the empty value decided just as much as
    /// `let a = {}` is.</para>
    fn mentions_never(ty: &Type) -> bool {
        match ty {
            Type::Primitive(Primitive::Never) => true,
            Type::Seq { item, .. } => Self::mentions_never(item),
            Type::Function { ret, .. } | Type::AnyFunction { ret } => Self::mentions_never(ret),
            _ => false,
        }
    }

    /// The join of two types: the least type above both.
    ///
    /// <para>The occurrence is split off first and joined by the lattice, so the arms of an `if`
    /// join their item types however they are wrapped: `int` with `int+` is `int+`, `int?` with
    /// `int+` is `int*`, and `{}` — the bottom item type under `?` — with `T` is `T?`, which is
    /// what types a conditional with no `else`. The item types join by the record and component
    /// lineages, which only the inference context knows; the structural join in `semantics`
    /// answers `object` for two item types that are not equal.</para>
    fn common_supertype(&self, lhs: &Type, rhs: &Type) -> Type {
        if lhs.is_error() || rhs.is_error() {
            return Type::Error;
        }
        let (lhs_item, lhs_occ) = lhs.split();
        let (rhs_item, rhs_occ) = rhs.split();
        let item = self.common_item_supertype(lhs_item, rhs_item);
        Type::seq(item, lhs_occ.join(rhs_occ))
    }

    /// The join of two item types; see [`Self::common_supertype`].
    fn common_item_supertype(&self, lhs: &Type, rhs: &Type) -> Type {
        match (lhs, rhs) {
            // The bottom type is the identity of the join: it is below the other side already, so
            // the other side is the least type above both.
            (Type::Primitive(Primitive::Never), other) => other.clone(),
            (other, Type::Primitive(Primitive::Never)) => other.clone(),

            (Type::UnionCase(lhs_case), Type::UnionCase(rhs_case))
                if lhs_case.shares_union_with(rhs_case) =>
            {
                self.union_entry_for(&lhs_case.union, lhs_case.origin())
                    .map(|entry| Type::Union(entry.shape()))
                    .unwrap_or_else(|| common_item_supertype(lhs, rhs))
            }
            (Type::UnionCase(case), Type::Union(union))
            | (Type::Union(union), Type::UnionCase(case))
                if case.is_same_union_as(union) =>
            {
                Type::Union(union.clone())
            }
            // An applied type is invariant: two instantiations are one type exactly when they bind
            // every parameter alike, and two that differ share nothing below `object`, which every
            // applied type satisfies. Neither answer can come from the lineage walks below. A
            // generic record takes no part in inheritance, so the only ancestor they could find is
            // the declaration itself, and they name an ancestor by name alone — which for two
            // `<Box T=int/>` would be a bare `Box`, a spelling NX does not accept as a type and
            // whose fields still carry the declaration's own parameters.
            (Type::Named(lhs_name), Type::Named(rhs_name))
                if !lhs_name.args().is_empty() || !rhs_name.args().is_empty() =>
            {
                if lhs_name == rhs_name {
                    lhs.with_shared_units(rhs)
                } else {
                    common_item_supertype(lhs, rhs)
                }
            }
            (Type::Named(lhs_name), Type::Named(rhs_name)) => self
                .common_record_supertype(lhs_name, rhs_name)
                .or_else(|| self.common_component_supertype(lhs_name, rhs_name))
                .unwrap_or_else(|| common_item_supertype(lhs, rhs)),
            // Two function types join to the one both satisfy, under this checker's relation so
            // that a record or component subtype in a signature pairs as it does at a binding,
            // and otherwise to the widest function reference type. Their results are not joined.
            _ if lhs.is_function_like() && rhs.is_function_like() => {
                if self.type_satisfies_expected(lhs, rhs) {
                    rhs.clone()
                } else if self.type_satisfies_expected(rhs, lhs) {
                    lhs.clone()
                } else {
                    Type::widest_function()
                }
            }
            _ => common_item_supertype(lhs, rhs),
        }
    }

    /// The nearest record both lineages share, compared by declaration rather than by spelling.
    ///
    /// <para>The ancestor is named by name and origin, with no type arguments, which is why the
    /// caller answers a pair where either side is an applied type before reaching here: an
    /// instantiation's ancestor could only be its own declaration, and naming that bare would lose
    /// the arguments.</para>
    fn common_record_supertype(&self, lhs: &NamedType, rhs: &NamedType) -> Option<Type> {
        let lhs_shape = self.record_shape_of(lhs).ok().flatten()?;
        let rhs_shape = self.record_shape_of(rhs).ok().flatten()?;

        let lhs_lineage = record_lineage(&lhs_shape);
        let rhs_lineage = record_lineage(&rhs_shape);

        lhs_lineage
            .into_iter()
            .find(|candidate| {
                rhs_lineage.iter().any(|other| {
                    nx_hir::same_declaration(
                        candidate.origin.as_ref(),
                        &candidate.name,
                        other.origin.as_ref(),
                        &other.name,
                    )
                })
            })
            .map(|ancestor| Type::named_at(ancestor.name, ancestor.origin))
    }

    /// Returns the shape of the record a nominal type denotes.
    ///
    /// A type that carries an origin is read from the declaration it names, so a foreign record
    /// resolves whether or not the asking module can spell it.
    // The `Err` is large for the reason `RecordResolutionError` records.
    #[allow(clippy::result_large_err)]
    fn record_shape_of(
        &self,
        named: &NamedType,
    ) -> Result<Option<nx_hir::EffectiveRecordShape>, nx_hir::RecordResolutionError> {
        match named.origin() {
            Some(origin) => nx_hir::effective_record_shape_at(self.module, origin),
            None => self.effective_record_shape(&named.name),
        }
    }

    /// The nearest component both lineages share, compared by declaration rather than by spelling.
    fn common_component_supertype(&self, lhs: &NamedType, rhs: &NamedType) -> Option<Type> {
        let lhs_contract = self.component_contract_of(lhs).ok().flatten()?;
        let rhs_contract = self.component_contract_of(rhs).ok().flatten()?;

        let lhs_lineage = component_lineage(&lhs_contract);
        let rhs_lineage = component_lineage(&rhs_contract);

        lhs_lineage
            .into_iter()
            .find(|candidate| {
                rhs_lineage.iter().any(|other| {
                    nx_hir::same_declaration(
                        candidate.origin.as_ref(),
                        &candidate.name,
                        other.origin.as_ref(),
                        &other.name,
                    )
                })
            })
            .map(|ancestor| Type::named_at(ancestor.name, ancestor.origin))
    }

    /// Returns the contract of the component a nominal type denotes.
    fn component_contract_of(
        &self,
        named: &NamedType,
    ) -> Result<Option<nx_hir::EffectiveComponentContract>, nx_hir::ComponentResolutionError> {
        match named.origin() {
            Some(origin) => nx_hir::effective_component_contract_at(self.module, origin),
            None => self.effective_component_contract(&named.name),
        }
    }
}

/// Whether `text` contains `word` with no identifier character on either side.
fn mentions_word(text: &str, word: &str) -> bool {
    let is_ident = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(word).any(|(start, _)| {
        let before = text[..start].chars().next_back();
        let after = text[start + word.len()..].chars().next();
        !before.is_some_and(is_ident) && !after.is_some_and(is_ident)
    })
}

/// The numeric type a value of `member` type widens to when it is joined into `joined`, or `None`
/// when it does not widen.
fn join_widening(member: &Type, joined: &Type) -> Option<Primitive> {
    match (member, joined) {
        // A constrained branch widens as its base does: its value is a value of its base.
        (
            Type::Primitive(_) | Type::Constrained { .. },
            Type::Primitive(_) | Type::Constrained { .. },
        ) => {
            let (from, to) = (member.numeric_item()?, joined.numeric_item()?);
            (from != to && from.widens_to(to)).then_some(to)
        }
        // A branch widens to the join's item type whatever the occurrences: in
        // `if c { 1 } else { floats }` the `1` becomes the one-item `float64+` `[1.0]`.
        (Type::Seq { item: member, .. }, Type::Seq { item: joined, .. }) => {
            join_widening(member, joined)
        }
        (member, Type::Seq { item: joined, .. }) => join_widening(member, joined),
        _ => None,
    }
}

/// The type of a value of type `ty` once its numbers are widened to `target`.
pub(crate) fn widened_type(ty: &Type, target: nx_hir::ast::PrimitiveType) -> Type {
    fn widen(ty: &Type, target: Primitive) -> Type {
        match ty {
            Type::Primitive(primitive) if primitive.is_numeric() => Type::Primitive(target),
            // A widened value keeps its interval: widening is exact.
            Type::Constrained {
                interval, units, ..
            } => Type::constrained(target, *interval).with_units(units.clone()),
            Type::Seq { item, occ } => Type::seq(widen(item, target), *occ),
            other => other.clone(),
        }
    }
    widen(ty, Primitive::from_hir_type(target))
}

/// Whether the `@nx/visualizer` record `record` belongs in the value of a visualizer declaration
/// whose target calls for `expected`: that record itself, or the record of one of its children. A
/// record outside the library fits anywhere.
fn visualizer_record_fits(expected: nx_hir::VisualizerRecord, record: &str) -> bool {
    match record {
        "ElementVisualizer" | "ValueVisualizer" | "FunctionVisualizer" | "UnionVisualizer" => {
            record == expected.name()
        }
        "CaseVisualizer" => expected == nx_hir::VisualizerRecord::Union,
        "PropertyVisualizer" => matches!(
            expected,
            nx_hir::VisualizerRecord::Element | nx_hir::VisualizerRecord::Function
        ),
        _ => true,
    }
}

/// The indefinite article for a visualizer record's name: "an ElementVisualizer", "a
/// ValueVisualizer".
fn article(name: &str) -> &'static str {
    match name.chars().next() {
        Some('A' | 'E' | 'I' | 'O') => "an",
        _ => "a",
    }
}

/// Whether a written type mentions the type name `name` anywhere: under an occurrence, as an
/// applied type's tag or argument, or in a function type's parameters or result.
fn type_ref_mentions(ty: &ast::TypeRef, name: &Name) -> bool {
    match ty {
        ast::TypeRef::Name(written) => written == name,
        ast::TypeRef::Seq { inner, .. } => type_ref_mentions(inner, name),
        ast::TypeRef::Applied { name: tag, args } => {
            tag == name || args.iter().any(|(_, arg)| type_ref_mentions(arg, name))
        }
        ast::TypeRef::Function {
            params,
            return_type,
        } => {
            params
                .iter()
                .any(|param| type_ref_mentions(&param.ty, name))
                || type_ref_mentions(return_type, name)
        }
        ast::TypeRef::AnyFunction { return_type } => type_ref_mentions(return_type, name),
        ast::TypeRef::Constrained { base, .. } => type_ref_mentions(base, name),
    }
}

/// `diagnostics` with each one reported again, the same in every part, left out. An element with a
/// property-list condition checks its direct properties once per path through its branches, and a
/// mismatch found on each path is one defect.
fn without_repeats(diagnostics: Vec<Diagnostic>) -> Vec<Diagnostic> {
    let mut seen: FxHashSet<Diagnostic> = FxHashSet::default();
    diagnostics
        .into_iter()
        .filter(|diagnostic| seen.insert(diagnostic.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nx_diagnostics::{TextSize, TextSpan};
    use nx_hir::{
        ast::BinOp, ast::Expr, ast::Literal, ast::TypeRef, Function, Item, LoweredModule, Name,
        Param, PreparedModule, SourceId, TypeAlias,
    };

    fn prepared(module: &LoweredModule) -> PreparedModule {
        PreparedModule::standalone("test.nx", module.clone())
    }

    #[test]
    fn without_repeats_keeps_one_of_each_and_every_distinct_range() {
        let at = |start: u32| {
            Diagnostic::error("record-field-type-mismatch")
                .with_message("Property 'accent' on 'Theme' expects string, found int")
                .with_label(Label::primary(
                    "test.nx",
                    TextSpan::new(TextSize::from(start), TextSize::from(start + 4)),
                ))
                .build()
        };
        // Many diagnostics with one message at distinct ranges, each reported twice.
        let diagnostics: Vec<Diagnostic> = (0..20_000u32)
            .flat_map(|index| [at(index * 8), at(index * 8)])
            .collect();
        let kept = without_repeats(diagnostics);
        assert_eq!(kept.len(), 20_000);
        assert_eq!(kept[1], at(8), "the order is kept");
    }

    #[test]
    fn test_infer_int_literal() {
        let mut module = LoweredModule::new(SourceId::new(0));
        let expr_id = module.alloc_expr(Expr::Literal(Literal::Int(42)));

        let prepared = prepared(&module);
        let mut ctx = InferenceContext::new(&prepared);
        let ty = ctx.infer_expr(expr_id);

        assert_eq!(ty, Type::int());
        assert!(ctx.diagnostics().is_empty());
    }

    #[test]
    fn test_infer_string_literal() {
        let mut module = LoweredModule::new(SourceId::new(0));
        let expr_id = module.alloc_expr(Expr::Literal(Literal::String("hello".into())));

        let prepared = prepared(&module);
        let mut ctx = InferenceContext::new(&prepared);
        let ty = ctx.infer_expr(expr_id);

        assert_eq!(ty, Type::string());
    }

    #[test]
    fn test_infer_bool_literal() {
        let mut module = LoweredModule::new(SourceId::new(0));
        let expr_id = module.alloc_expr(Expr::Literal(Literal::Boolean(true)));

        let prepared = prepared(&module);
        let mut ctx = InferenceContext::new(&prepared);
        let ty = ctx.infer_expr(expr_id);

        assert_eq!(ty, Type::boolean());
    }

    #[test]
    fn test_element_supertype_requires_exact_case() {
        let module = LoweredModule::new(SourceId::new(0));
        let prepared = prepared(&module);
        let ctx = InferenceContext::new(&prepared);

        assert!(ctx.type_satisfies_expected(
            &Type::named(Name::new("div")),
            &Type::named(Name::new("Element"))
        ));
        assert!(!ctx.type_satisfies_expected(
            &Type::named(Name::new("div")),
            &Type::named(Name::new("element"))
        ));
    }

    #[test]
    fn test_converted_literals_records_only_the_literal_that_took_a_float_type() {
        let mut module = LoweredModule::new(SourceId::new(0));
        let span = TextSpan::new(TextSize::from(0), TextSize::from(0));

        // One literal at a declared float return type, one with nothing expecting anything.
        let converted_body = module.alloc_expr(Expr::Literal(Literal::Int(42)));
        let untouched_body = module.alloc_expr(Expr::Literal(Literal::Int(7)));

        module.add_item(Item::Function(Function {
            name: Name::new("declared"),
            visibility: nx_hir::Visibility::Export,
            form: nx_hir::FunctionForm::Paren,
            is_external: false,
            params: vec![],
            return_type: Some(TypeRef::name("float64")),
            body: converted_body,
            doc: None,
            span,
        }));
        module.add_item(Item::Function(Function {
            name: Name::new("inferred"),
            visibility: nx_hir::Visibility::Export,
            form: nx_hir::FunctionForm::Paren,
            is_external: false,
            params: vec![],
            return_type: None,
            body: untouched_body,
            doc: None,
            span,
        }));

        let prepared = prepared(&module);
        let mut ctx = InferenceContext::new(&prepared);
        for item in module.items() {
            if let Item::Function(func) = item {
                ctx.infer_function(func);
            }
        }

        assert_eq!(
            ctx.converted_literals().get(&converted_body),
            Some(&Primitive::Float64),
            "the literal at the declared float type should be recorded"
        );
        assert!(
            !ctx.converted_literals().contains_key(&untouched_body),
            "a literal with no float expectation should not be recorded"
        );
        assert!(ctx.diagnostics().is_empty());
    }

    #[test]
    fn test_infer_function_parameter_reference() {
        let mut module = LoweredModule::new(SourceId::new(0));
        let span = TextSpan::new(TextSize::from(0), TextSize::from(0));

        let body = module.alloc_expr(Expr::Ident(Name::new("text")));
        let param = Param::new(Name::new("text"), TypeRef::name("string"), span);

        let function = Function {
            name: Name::new("Button"),
            visibility: nx_hir::Visibility::Export,
            form: nx_hir::FunctionForm::Paren,
            is_external: false,
            params: vec![param],
            return_type: None,
            body,
            doc: None,
            span,
        };

        module.add_item(Item::Function(function));

        let prepared = prepared(&module);
        let mut ctx = InferenceContext::new(&prepared);

        if let Item::Function(func) = &module.items()[0] {
            ctx.infer_function(func);
        } else {
            panic!("Expected function item");
        }

        let (env, diagnostics) = ctx.finish();
        assert!(diagnostics.is_empty());
        let name = Name::new("text");
        assert!(env.lookup(&name).is_none());
    }

    #[test]
    fn test_infers_return_type_for_unannotated_function() {
        let mut module = LoweredModule::new(SourceId::new(0));
        let span = TextSpan::new(TextSize::from(0), TextSize::from(0));

        let body = module.alloc_expr(Expr::Ident(Name::new("value")));
        let function = Function {
            name: Name::new("identity"),
            visibility: nx_hir::Visibility::Export,
            form: nx_hir::FunctionForm::Paren,
            is_external: false,
            params: vec![Param::new(Name::new("value"), TypeRef::name("int"), span)],
            return_type: None,
            body,
            doc: None,
            span,
        };
        module.add_item(Item::Function(function));

        let prepared = prepared(&module);
        let mut ctx = InferenceContext::new(&prepared);
        if let Item::Function(func) = &module.items()[0] {
            ctx.infer_function(func);
        }

        let (env, diagnostics) = ctx.finish();
        assert!(
            diagnostics.is_empty(),
            "Unexpected diagnostics: {:?}",
            diagnostics
        );

        let func_ty = env
            .lookup(&Name::new("identity"))
            .expect("Function binding should exist");
        match func_ty {
            Type::Function { params, ret } => {
                assert_eq!(params.len(), 1);
                assert_eq!(params[0].ty, Type::int());
                assert_eq!(**ret, Type::int());
            }
            other => panic!("Expected function type, got {:?}", other),
        }
    }

    #[test]
    fn test_infer_paren_function_call() {
        let mut module = LoweredModule::new(SourceId::new(0));
        let span = TextSpan::new(TextSize::from(0), TextSize::from(0));

        // add(a:int, b:int): int = a + b
        let add_lhs = module.alloc_expr(Expr::Ident(Name::new("a")));
        let add_rhs = module.alloc_expr(Expr::Ident(Name::new("b")));
        let add_body = module.alloc_expr(Expr::BinaryOp {
            lhs: add_lhs,
            op: BinOp::Add,
            rhs: add_rhs,
            span,
        });
        let add_fn = Function {
            name: Name::new("add"),
            visibility: nx_hir::Visibility::Export,
            form: nx_hir::FunctionForm::Paren,
            is_external: false,
            params: vec![
                Param::new(Name::new("a"), TypeRef::name("int"), span),
                Param::new(Name::new("b"), TypeRef::name("int"), span),
            ],
            return_type: Some(TypeRef::name("int")),
            body: add_body,
            doc: None,
            span,
        };
        module.add_item(Item::Function(add_fn));

        // double(value:int): int = add(value, value)
        let double_callee = module.alloc_expr(Expr::Ident(Name::new("add")));
        let double_arg1 = module.alloc_expr(Expr::Ident(Name::new("value")));
        let double_arg2 = module.alloc_expr(Expr::Ident(Name::new("value")));
        let double_body = module.alloc_expr(Expr::Call {
            func: double_callee,
            args: vec![double_arg1, double_arg2],
            span,
        });
        let double_fn = Function {
            name: Name::new("double"),
            visibility: nx_hir::Visibility::Export,
            form: nx_hir::FunctionForm::Paren,
            is_external: false,
            params: vec![Param::new(Name::new("value"), TypeRef::name("int"), span)],
            return_type: Some(TypeRef::name("int")),
            body: double_body,
            doc: None,
            span,
        };
        module.add_item(Item::Function(double_fn));

        // compute(n:int): int = double(add(n, 1))
        let inner_add_callee = module.alloc_expr(Expr::Ident(Name::new("add")));
        let inner_arg_n = module.alloc_expr(Expr::Ident(Name::new("n")));
        let inner_arg_one = module.alloc_expr(Expr::Literal(Literal::Int(1)));
        let inner_call = module.alloc_expr(Expr::Call {
            func: inner_add_callee,
            args: vec![inner_arg_n, inner_arg_one],
            span,
        });
        let outer_callee = module.alloc_expr(Expr::Ident(Name::new("double")));
        let compute_body = module.alloc_expr(Expr::Call {
            func: outer_callee,
            args: vec![inner_call],
            span,
        });
        let compute_fn = Function {
            name: Name::new("compute"),
            visibility: nx_hir::Visibility::Export,
            form: nx_hir::FunctionForm::Paren,
            is_external: false,
            params: vec![Param::new(Name::new("n"), TypeRef::name("int"), span)],
            return_type: Some(TypeRef::name("int")),
            body: compute_body,
            doc: None,
            span,
        };
        module.add_item(Item::Function(compute_fn));

        let names: Vec<_> = module
            .exprs()
            .filter(|(_, expr)| matches!(expr, Expr::Ident(_)))
            .map(|(id, _)| id)
            .collect();
        for name in names {
            module.set_expr_span(name, span);
        }

        let prepared = prepared(&module);
        let mut ctx = InferenceContext::new(&prepared);
        for item in module.items() {
            if let Item::Function(func) = item {
                ctx.infer_function(func);
            }
        }

        let (env, diagnostics) = ctx.finish();
        assert!(
            diagnostics.is_empty(),
            "Expected no diagnostics, got {:?}",
            diagnostics
        );

        let add_ty = env.lookup(&Name::new("add")).expect("add type binding");
        match add_ty {
            Type::Function { params, ret } => {
                assert_eq!(params.len(), 2);
                assert_eq!(params[0].name.as_str(), "a");
                assert_eq!(params[0].ty, Type::int());
                assert_eq!(params[1].name.as_str(), "b");
                assert_eq!(params[1].ty, Type::int());
                assert_eq!(**ret, Type::int());
            }
            _ => panic!("expected function type"),
        }
    }

    #[test]
    fn test_infer_union_case_access() {
        let mut module = LoweredModule::new(SourceId::new(0));
        let span = TextSpan::new(TextSize::from(0), TextSize::from(0));
        let union_def = UnionDef {
            name: Name::new("Direction"),
            visibility: nx_hir::Visibility::Export,
            base: None,
            cases: vec![
                UnionCaseDef {
                    positional: false,
                    name: Name::new("north"),
                    implicit: None,
                    fields: Vec::new(),
                    units: None,
                    doc: None,
                    span,
                },
                UnionCaseDef {
                    positional: false,
                    name: Name::new("south"),
                    implicit: None,
                    fields: Vec::new(),
                    units: None,
                    doc: None,
                    span,
                },
            ],
            property_target: None,
            doc: None,
            span,
        };
        module.add_item(Item::Union(union_def));

        let base = module.alloc_expr(Expr::Ident(Name::new("Direction")));
        let expr_id = module.alloc_expr(Expr::Member {
            base,
            member: Name::new("north"),
            span,
        });

        let prepared = prepared(&module);
        let mut ctx = InferenceContext::new(&prepared);
        let ty = ctx.infer_expr(expr_id);

        match ty {
            Type::UnionCase(case_ty) => {
                assert_eq!(case_ty.union.as_str(), "Direction");
                assert_eq!(case_ty.case.as_str(), "north");
            }
            other => panic!("Expected enum type, got {:?}", other),
        }
        assert!(
            ctx.diagnostics().is_empty(),
            "Enum member access should not emit diagnostics"
        );
    }

    #[test]
    fn test_infer_invalid_union_case() {
        let mut module = LoweredModule::new(SourceId::new(0));
        let span = TextSpan::new(TextSize::from(0), TextSize::from(0));
        let union_def = UnionDef {
            name: Name::new("Status"),
            visibility: nx_hir::Visibility::Export,
            base: None,
            cases: vec![UnionCaseDef {
                positional: false,
                name: Name::new("active"),
                implicit: None,
                fields: Vec::new(),
                units: None,
                doc: None,
                span,
            }],
            property_target: None,
            doc: None,
            span,
        };
        module.add_item(Item::Union(union_def));

        let base = module.alloc_expr(Expr::Ident(Name::new("Status")));
        let expr_id = module.alloc_expr(Expr::Member {
            base,
            member: Name::new("pending_review"),
            span,
        });

        let prepared = prepared(&module);
        let mut ctx = InferenceContext::new(&prepared);
        let ty = ctx.infer_expr(expr_id);

        assert!(ty.is_error());
        assert_eq!(ctx.diagnostics().len(), 1);
    }

    #[test]
    fn test_union_case_access_via_alias() {
        let mut module = LoweredModule::new(SourceId::new(0));
        let span = TextSpan::new(TextSize::from(0), TextSize::from(0));
        let union_def = UnionDef {
            name: Name::new("Status"),
            visibility: nx_hir::Visibility::Export,
            base: None,
            cases: vec![UnionCaseDef {
                positional: false,
                name: Name::new("active"),
                implicit: None,
                fields: Vec::new(),
                units: None,
                doc: None,
                span,
            }],
            property_target: None,
            doc: None,
            span,
        };
        module.add_item(Item::Union(union_def));
        let alias = TypeAlias {
            name: Name::new("State"),
            visibility: nx_hir::Visibility::Export,
            ty: ast::TypeRef::name("Status"),
            units: None,
            doc: None,
            span,
        };
        module.add_item(Item::TypeAlias(alias));

        let base = module.alloc_expr(Expr::Ident(Name::new("State")));
        let expr_id = module.alloc_expr(Expr::Member {
            base,
            member: Name::new("active"),
            span,
        });

        let prepared = prepared(&module);
        let mut ctx = InferenceContext::new(&prepared);
        let ty = ctx.infer_expr(expr_id);

        match ty {
            Type::UnionCase(case_ty) => assert_eq!(case_ty.union.as_str(), "Status"),
            other => panic!("Expected enum type, got {:?}", other),
        }
        assert!(ctx.diagnostics().is_empty());
    }

    #[test]
    fn test_function_signature_uses_union_type() {
        let mut module = LoweredModule::new(SourceId::new(0));
        let span = TextSpan::new(TextSize::from(0), TextSize::from(0));
        let union_def = UnionDef {
            name: Name::new("Direction"),
            visibility: nx_hir::Visibility::Export,
            base: None,
            cases: vec![UnionCaseDef {
                positional: false,
                name: Name::new("north"),
                implicit: None,
                fields: Vec::new(),
                units: None,
                doc: None,
                span,
            }],
            property_target: None,
            doc: None,
            span,
        };
        module.add_item(Item::Union(union_def));

        let base = module.alloc_expr(Expr::Ident(Name::new("Direction")));
        let member = module.alloc_expr(Expr::Member {
            base,
            member: Name::new("north"),
            span,
        });
        let func = Function {
            name: Name::new("north"),
            visibility: nx_hir::Visibility::Export,
            form: nx_hir::FunctionForm::Paren,
            is_external: false,
            params: vec![],
            return_type: None,
            body: member,
            doc: None,
            span,
        };
        module.add_item(Item::Function(func));

        let prepared = prepared(&module);
        let mut ctx = InferenceContext::new(&prepared);
        if let Item::Function(func) = &module.items()[1] {
            ctx.infer_function(func);
        }
        let (env, diagnostics) = ctx.finish();
        assert!(diagnostics.is_empty());

        let func_ty = env.lookup(&Name::new("north")).expect("function type");
        match func_ty {
            Type::Function { ret, .. } => match ret.as_ref() {
                Type::UnionCase(case_ty) => assert_eq!(case_ty.union.as_str(), "Direction"),
                other => panic!("Expected enum return type, got {:?}", other),
            },
            other => panic!("Expected function type, got {:?}", other),
        }
    }
}
