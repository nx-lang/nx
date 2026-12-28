//! High-level type checking and source-analysis API.

use crate::{
    order::{cycle_diagnostic, Order, OrderedModule, Untyped},
    resolve_doc_links, ConstraintCheckSite, Construction, ConstructionTarget, ContextualResolution,
    FunctionValueCall, ImplicitCase, InferenceContext, InferredTypes, ModuleInferredTypes,
    ResolvedDocLink, SpreadSite, Type, TypeEnvironment, UnionType, UnitLiteral, UnitMeaning,
};
use nx_diagnostics::{Diagnostic, Label, Severity};
use nx_hir::{
    ast::{self, Literal},
    lower, DeclaringOrigin, ElementId, ExprId, Import, LocalDefinitionId, LoweredModule,
    LoweringDiagnostic, Name, PreparedBinding, PreparedModule, PreparedNamespace, SourceId,
    TopLevelUse, UnitRewrite, ValuelessName,
};
use nx_syntax::{parse_file as syntax_parse_file, parse_str as syntax_parse_str};
use rustc_hash::{FxHashMap, FxHashSet};
use std::io;
use std::path::Path;
use std::sync::Arc;

/// File-scoped analysis artifact for one NX source file.
///
/// This artifact preserves the parse outcome, lowered HIR, inferred type environment, static
/// diagnostics, and import metadata produced while parsing, lowering, preparing an analysis
/// module, building scopes, and type checking one source file.
#[derive(Debug, Clone)]
pub struct ModuleArtifact {
    /// Source file name used for diagnostics.
    pub file_name: String,
    /// Source file ID.
    pub source_id: SourceId,
    /// Whether parsing produced a syntax tree for this file.
    pub parse_succeeded: bool,
    /// The lowered module produced during analysis, if parsing succeeded.
    pub lowered_module: Option<Arc<LoweredModule>>,
    /// Type environment with all inferred bindings
    pub type_env: TypeEnvironment,
    /// Diagnostics from parsing, lowering, scope building, and type checking
    pub diagnostics: Vec<Diagnostic>,
    /// Import metadata preserved from the lowered module.
    pub imports: Vec<Import>,
    /// Prepared semantic bindings used during analysis.
    pub prepared_bindings: Vec<PreparedBinding>,
    /// The type each component use site bound to each of its target's type parameters.
    ///
    /// <para>The bindings themselves are removed from the lowered module once the checker has
    /// consumed them, so this is the only record of them below type checking. Nothing reads it
    /// yet; it is what a later change carries into generated output.</para>
    pub element_type_arguments: FxHashMap<ElementId, Vec<(Name, Type)>>,
    /// Elements whose tag named a function-typed value — a prop, a parameter or a `let` — so the
    /// element is a call of that value with arguments bound by name, not a declared element.
    pub function_value_calls: FxHashMap<ElementId, FunctionValueCall>,
    /// The union that each bare name was looked up in, where it is not a case of it.
    ///
    /// <para>Each is an error, so this is only what an editor asks for: which cases could stand
    /// there.</para>
    pub names_that_are_no_case: FxHashMap<ExprId, UnionType>,
    /// The `for` expressions whose iterable is a range rather than a list.
    ///
    /// <para>After checking, a range expression is an ordinary record construction, so the iterable
    /// alone no longer says which loop counts and which walks a list. NX IR encodes the two as
    /// different nodes, so the checker's answer is carried here.</para>
    pub range_for_expressions: FxHashSet<ExprId>,
    /// The key of every `for` loop that has one: the expression it writes, or the fields of its
    /// item type's key.
    ///
    /// <para>A key taken from the item type has no expression in the HIR, so this is what tells
    /// the IR builder to emit one.</para>
    pub loop_keys: FxHashMap<ExprId, crate::LoopKey>,
    /// What each number with a unit resolved to.
    ///
    /// <para>After checking, such a literal is the number or the union case it means, so this is
    /// what tells an editor its unit and the type that gave it a meaning.</para>
    pub unit_literals: FxHashMap<ExprId, UnitLiteral>,
    /// The number type expected of each value that is written where one with units is, for an
    /// editor of the value.
    pub unit_sites: FxHashMap<ExprId, Type>,
    /// What each construction by position constructs: `(10, 20)`, `Point(10, 20)` or `rotate(45)`.
    ///
    /// <para>After checking, it is the record or the case with its fields named, so this is what
    /// tells an editor that the author wrote it by position.</para>
    pub constructions: FxHashMap<ExprId, Construction>,
    /// The case each value that was read as a union's implicit case became, by the value.
    ///
    /// <para>After checking, the case is what stands at the site, with the value in its field. This
    /// is what tells an editor that the author wrote the value alone.</para>
    pub implicit_cases: FxHashMap<ExprId, ImplicitCase>,
    /// The type inferred for each value that writes none, and the result type inferred for each
    /// function that writes none. A module that imports this one's library reads them here.
    pub inferred_types: ModuleInferredTypes,
    /// What each spread in a property list sets, by its operand.
    ///
    /// <para>After checking, a spread is the entries it stands for, so this is what tells an editor
    /// what the author wrote.</para>
    pub spreads: FxHashMap<ExprId, SpreadSite>,
    /// The prepared module analysis ran against, with its imports resolved, if parsing succeeded.
    ///
    /// <para>A consumer that needs a declaration's effective shape across modules — a record's
    /// inherited fields from a library base, say — resolves through this rather than through a
    /// parallel resolver of its own.</para>
    pub prepared_module: Option<Arc<PreparedModule>>,
    /// The doc links in this module's documentation that resolve, with what each names.
    ///
    /// <para>An editor renders a resolved link as code and answers a hover on it as a hover on
    /// its target; a link that is not here did not resolve.</para>
    pub doc_links: Vec<ResolvedDocLink>,
}

impl ModuleArtifact {
    /// Returns true if analysis succeeded without any error diagnostics.
    pub fn is_ok(&self) -> bool {
        self.errors().is_empty()
    }

    /// Returns all error diagnostics.
    pub fn errors(&self) -> Vec<&Diagnostic> {
        self.diagnostics
            .iter()
            .filter(|d| d.severity() == nx_diagnostics::Severity::Error)
            .collect()
    }

    /// Returns the type of an expression, if available.
    pub fn type_of(&self, expr: ExprId) -> Option<&Type> {
        self.type_env.get_expr_type(expr)
    }

    /// Returns all diagnostics (errors + warnings).
    pub fn all_diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }
}

/// Backward-compatible alias for callers that still think of shared analysis as a result object.
pub type SourceAnalysisResult = ModuleArtifact;

/// Alias for callers that use shared analysis as a type-checking entry point.
pub type TypeCheckResult = ModuleArtifact;

/// Analyzes NX source code from a string.
///
/// This performs parsing, lowering, scope building, and type checking in one pass. If parsing
/// produces a syntax tree, the returned analysis result preserves the lowered module even when
/// later phases report diagnostics.
pub fn analyze_str(source: &str, file_name: &str) -> ModuleArtifact {
    let parse_result = syntax_parse_str(source, file_name);
    analyze_string_parse_result(parse_result, file_name)
}

/// Type checks NX source code from a string.
///
/// # Example
///
/// ```
/// use nx_types::check_str;
///
/// let source = r#"
///     let <Button text:string /> = <button>{text}</button>
/// "#;
///
/// let result = check_str(source, "example.nx");
/// // Parse should succeed
/// assert!(result.lowered_module.is_some());
/// ```
pub fn check_str(source: &str, file_name: &str) -> TypeCheckResult {
    analyze_str(source, file_name)
}

/// Type checks an NX source file.
///
/// # Example
///
/// ```no_run
/// use nx_types::check_file;
///
/// let result = check_file("example.nx").expect("Failed to read file");
/// if result.is_ok() {
///     println!("Type checking passed!");
/// } else {
///     for error in result.errors() {
///         println!("Error: {:?}", error);
///     }
/// }
/// ```
///
/// # Errors
///
/// Returns an error if the file cannot be read or is not valid UTF-8.
pub fn check_file(path: impl AsRef<Path>) -> io::Result<TypeCheckResult> {
    let path = path.as_ref();
    let parse_result = syntax_parse_file(path)?;
    let file_name = path.display().to_string();
    Ok(analyze_parse_result(parse_result, &file_name))
}

/// One module to analyze, its visible bindings already constructed.
#[derive(Debug, Clone)]
pub struct ModuleInput {
    /// Source file name used for diagnostics.
    pub file_name: String,
    /// The module and what it can see of others.
    pub module: PreparedModule,
    /// What parsing and preparing the module reported.
    pub diagnostics: Vec<Diagnostic>,
}

/// Analyzes a caller-prepared module where visible bindings have already been constructed.
///
/// <para>A declaration of another module that writes no type is unknown here. Modules that read
/// each other are analyzed together, with [`analyze_prepared_modules`].</para>
pub fn analyze_prepared_module(
    file_name: &str,
    prepared_module: PreparedModule,
    diagnostics: Vec<Diagnostic>,
) -> ModuleArtifact {
    let input = ModuleInput {
        file_name: file_name.to_string(),
        module: prepared_module,
        diagnostics,
    };
    analyze_prepared_modules(vec![input], InferredTypes::default(), false)
        .pop()
        .expect("each module has an artifact")
}

/// Analyzes the modules of a program or a library together, so that each knows the types the
/// others leave out.
///
/// <para>The types of the declarations without one are inferred first, each after the ones it
/// reads, wherever they are; then every module is checked. `libraries` has the types inferred in
/// the libraries the modules import. `has_errors` says that a module left out of `modules` has an
/// error, as one that doesn't parse.</para>
///
/// <para>The artifacts are in the order of `modules`, and don't depend on it.</para>
pub fn analyze_prepared_modules(
    modules: Vec<ModuleInput>,
    libraries: InferredTypes<'_>,
    has_errors: bool,
) -> Vec<ModuleArtifact> {
    let mut started: Vec<StartedModule> = modules.into_iter().map(start_module).collect();
    let checked = check_modules(&mut started, libraries);
    let has_errors = has_errors
        || started
            .iter()
            .flat_map(|module| &module.diagnostics)
            .any(|diagnostic| diagnostic.severity() == Severity::Error);
    started
        .into_iter()
        .zip(checked)
        .map(|(module, checked)| finish_module(module, checked, has_errors))
        .collect()
}

/// A module whose declarations and names are checked, but no types.
struct StartedModule {
    file_name: String,
    module: PreparedModule,
    diagnostics: Vec<Diagnostic>,
    /// The top-level names each function and value uses.
    uses: FxHashMap<LocalDefinitionId, Vec<TopLevelUse>>,
    /// The names that no visible value has, which checking the types reads as cases or reports.
    valueless: FxHashMap<ExprId, ValuelessName>,
}

fn start_module(input: ModuleInput) -> StartedModule {
    let ModuleInput {
        file_name,
        module: mut prepared_module,
        mut diagnostics,
    } = input;
    let file_name = file_name.as_str();

    // A property union's inherited cases can only be filled in once the module can reach its
    // target's base chain, which may cross into another module. Everything below reads the
    // complete case list from the declaration.
    nx_hir::complete_property_unions(&mut prepared_module);

    for error in nx_hir::validate_declaration_names(prepared_module.raw_module()) {
        diagnostics.push(
            Diagnostic::error(error.code())
                .with_message(error.message())
                .with_label(Label::primary(file_name, error.span))
                .with_label(Label::secondary(file_name, error.first_span))
                .build(),
        );
    }

    for error in nx_hir::validate_record_definitions(&prepared_module) {
        prepared_module.add_diagnostic(LoweringDiagnostic {
            message: error.message(),
            span: error.span(),
        });
    }
    for error in nx_hir::validate_component_definitions(&prepared_module) {
        prepared_module.add_diagnostic(LoweringDiagnostic {
            message: error.message(),
            span: error.span(),
        });
    }
    let suppress_hir_duplicate_union_cases = diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code() == Some("duplicate-union-case"));
    for error in nx_hir::validate_union_definitions(&prepared_module) {
        if suppress_hir_duplicate_union_cases && error.code() == "union-duplicate-case" {
            continue;
        }

        prepared_module.add_diagnostic(LoweringDiagnostic {
            message: error.message(),
            span: error.span(),
        });
    }

    nx_hir::promote_component_handler_bindings(&mut prepared_module);

    diagnostics.extend(lowering_diagnostics(
        prepared_module.raw_module().diagnostics(),
        file_name,
    ));
    diagnostics.extend(lowering_diagnostics(
        prepared_module.diagnostics(),
        file_name,
    ));

    let (scope_manager, scope_diagnostics) = nx_hir::build_scopes(&prepared_module);
    diagnostics.extend(normalize_diagnostics_file_name(
        scope_diagnostics,
        file_name,
    ));
    let names = nx_hir::check_names(&prepared_module, &scope_manager);
    nx_hir::make_value_tags(&mut prepared_module, &names.value_tags);
    diagnostics.extend(normalize_diagnostics_file_name(
        names.diagnostics,
        file_name,
    ));

    StartedModule {
        file_name: file_name.to_string(),
        module: prepared_module,
        diagnostics,
        uses: names.uses,
        valueless: names.valueless,
    }
}

/// Infers the types that the modules leave out, then checks every module.
fn check_modules(
    modules: &mut [StartedModule],
    mut inferred: InferredTypes<'_>,
) -> Vec<CheckedModule> {
    let ordered: Vec<OrderedModule<'_>> = modules
        .iter()
        .map(|module| OrderedModule {
            module: &module.module,
            uses: &module.uses,
        })
        .collect();
    let order = Order::new(&ordered);
    let origin = |untyped: &Untyped| {
        let module = ordered[untyped.module].module.module_identity();
        DeclaringOrigin::new(module, untyped.definition)
    };
    // The values that tags turned out to call after the tag was taken for an element. Nearly
    // always there are none, and otherwise everything is inferred again with that known.
    let mut functions = FxHashSet::default();
    let (groups, mut contexts) = loop {
        let mut contexts: Vec<InferenceContext<'_>> = modules
            .iter()
            .map(|module| {
                let file_name = module.file_name.as_str();
                let mut ctx = InferenceContext::with_file_name(&module.module, file_name);
                ctx.set_valueless_names(&module.valueless);
                ctx
            })
            .collect();
        inferred.clear_analyzed();
        let groups = order.groups(&functions);
        for group in &groups {
            for untyped in &group.members {
                let ctx = &mut contexts[untyped.module];
                // Reads of the group itself are unknown, since `inferred` has no type for them yet.
                let uses = ordered[untyped.module].uses.get(&untyped.definition);
                for used in uses.into_iter().flatten() {
                    ctx.bind_inferred_name(&used.name, &inferred);
                }
                let ty = ctx.infer_declaration(untyped.definition);
                if group.cycle.is_empty() && !ty.contains_error() {
                    inferred.insert(origin(untyped), ty);
                }
            }
        }
        let missed = order.missed_functions(&groups, |value| {
            let ty = inferred.get(&origin(value));
            ty.is_some_and(|ty| ty.is_function_like() || ty.item().is_any_function())
        });
        if missed.is_empty() {
            break (groups, contexts);
        }
        functions.extend(missed);
    };

    let cycles = groups.iter().map(|group| &group.cycle);
    for cycle in cycles.filter(|cycle| !cycle.is_empty()) {
        let module = cycle[0].module;
        let diagnostic = cycle_diagnostic(&ordered, modules[module].file_name.as_str(), cycle);
        contexts[module].report(diagnostic);
    }
    for ctx in &mut contexts {
        ctx.bind_inferred(&inferred);
        ctx.check();
    }
    let inferred_types = ordered
        .iter()
        .map(|module| inferred.of_module(module.module))
        .collect::<Vec<_>>();
    let (checked, diagnostics): (Vec<_>, Vec<_>) = contexts
        .into_iter()
        .zip(inferred_types)
        .map(|(ctx, inferred)| CheckedModule::new(ctx, inferred))
        .unzip();
    for (module, diagnostics) in modules.iter_mut().zip(diagnostics) {
        module.diagnostics.extend(normalize_diagnostics_file_name(
            diagnostics,
            &module.file_name,
        ));
    }
    checked
}

/// What checking a module's types found, for the rewrites that follow and the artifact.
struct CheckedModule {
    type_env: TypeEnvironment,
    inferred_types: ModuleInferredTypes,
    contextual_resolutions: FxHashMap<ExprId, ContextualResolution>,
    converted_literals: FxHashMap<ExprId, ast::PrimitiveType>,
    folded_constants: FxHashMap<ExprId, Literal>,
    string_conversions: nx_hir::StringConversions,
    lifted_joins: FxHashSet<ExprId>,
    widened_joins: FxHashMap<ExprId, ast::PrimitiveType>,
    constraint_checks: FxHashMap<ExprId, nx_hir::ConstraintCheckRewrite>,
    implicit_cases: FxHashMap<ExprId, ImplicitCase>,
    unknown_implicit_values: FxHashMap<ExprId, String>,
    unknown_spreads: FxHashMap<ExprId, String>,
    consumed_type_arguments: FxHashSet<ExprId>,
    range_for_expressions: FxHashSet<ExprId>,
    loop_keys: FxHashMap<ExprId, crate::LoopKey>,
    element_type_arguments: FxHashMap<ElementId, Vec<(Name, Type)>>,
    function_value_calls: FxHashMap<ElementId, FunctionValueCall>,
    names_that_are_no_case: FxHashMap<ExprId, UnionType>,
    environment_bindings: FxHashMap<ExprId, Name>,
    override_bindings: FxHashMap<ExprId, Name>,
    with_sites: FxHashMap<ExprId, crate::infer::WithSite>,
    unit_literals: FxHashMap<ExprId, UnitLiteral>,
    unit_sites: FxHashMap<ExprId, Type>,
    constructions: FxHashMap<ExprId, Construction>,
    props_reads: FxHashMap<ExprId, Name>,
    props_values: FxHashMap<ExprId, Vec<(Name, Type)>>,
    spread_reads: crate::infer::SpreadReads,
    spread_sites: FxHashMap<ExprId, SpreadSite>,
}

impl CheckedModule {
    /// What `ctx` found, and its diagnostics.
    fn new(
        ctx: InferenceContext<'_>,
        inferred_types: ModuleInferredTypes,
    ) -> (Self, Vec<Diagnostic>) {
        // Apply contextual name resolutions before the module is snapshotted, so every consumer after
        // type checking sees the qualified member access rather than the bare source spelling.
        let contextual_resolutions = ctx.resolved_contextual_names().clone();
        let converted_literals: FxHashMap<_, _> = ctx
            .converted_literals()
            .iter()
            .filter_map(|(expr, primitive)| Some((*expr, primitive.hir_type()?)))
            .collect();
        let folded_constants = ctx.folded_constants().clone();
        let string_conversions = ctx.string_conversions().clone();
        let lifted_joins = ctx.lifted_joins().clone();
        let widened_joins: FxHashMap<_, _> = ctx
            .widened_joins()
            .iter()
            .filter_map(|(expr, primitive)| Some((*expr, primitive.hir_type()?)))
            .collect();
        let constraint_checks: FxHashMap<_, _> = ctx
            .constraint_checks()
            .iter()
            .filter_map(|(expr, check)| Some((*expr, constraint_rewrite(check)?)))
            .collect();
        let implicit_cases = ctx.implicit_cases().clone();
        let unknown_implicit_values = ctx.unknown_implicit_values().clone();
        let unknown_spreads = ctx.unknown_spreads().clone();
        let consumed_type_arguments = ctx.consumed_type_arguments().clone();
        let range_for_expressions = ctx.range_for_expressions().clone();
        let loop_keys = ctx.loop_keys().clone();
        let element_type_arguments = ctx.resolved_type_arguments().clone();
        let function_value_calls = ctx.function_value_calls().clone();
        let names_that_are_no_case = ctx.names_that_are_no_case().clone();
        let environment_bindings = ctx.environment_bindings().clone();
        let override_bindings = ctx.override_bindings().clone();
        let with_sites = ctx.with_sites().clone();
        let unit_literals = ctx.unit_literals().clone();
        let unit_sites = ctx.unit_sites().clone();
        let constructions = ctx.constructions();
        let props_reads = ctx.props_reads().clone();
        let props_values = ctx.props_values().clone();
        let spread_reads = ctx.spread_reads().clone();
        let spread_sites = ctx.spread_sites().clone();
        let (type_env, diagnostics) = ctx.finish();
        let checked = Self {
            type_env,
            inferred_types,
            contextual_resolutions,
            converted_literals,
            folded_constants,
            string_conversions,
            lifted_joins,
            widened_joins,
            constraint_checks,
            implicit_cases,
            unknown_implicit_values,
            unknown_spreads,
            consumed_type_arguments,
            range_for_expressions,
            loop_keys,
            element_type_arguments,
            function_value_calls,
            names_that_are_no_case,
            environment_bindings,
            override_bindings,
            with_sites,
            unit_literals,
            unit_sites,
            constructions,
            props_reads,
            props_values,
            spread_reads,
            spread_sites,
        };
        (checked, diagnostics)
    }
}

/// Applies what checking a module found to its source, and builds its artifact. `has_errors` says
/// whether any module analyzed with it has an error.
fn finish_module(
    module: StartedModule,
    checked: CheckedModule,
    has_errors: bool,
) -> ModuleArtifact {
    let StartedModule {
        file_name,
        module: mut prepared_module,
        mut diagnostics,
        ..
    } = module;
    let file_name = file_name.as_str();
    let CheckedModule {
        mut type_env,
        inferred_types,
        contextual_resolutions,
        converted_literals,
        folded_constants,
        string_conversions,
        lifted_joins,
        widened_joins,
        constraint_checks,
        implicit_cases,
        unknown_implicit_values,
        unknown_spreads,
        consumed_type_arguments,
        mut range_for_expressions,
        mut loop_keys,
        element_type_arguments,
        function_value_calls,
        names_that_are_no_case,
        environment_bindings,
        override_bindings,
        with_sites,
        mut unit_literals,
        unit_sites,
        mut constructions,
        props_reads,
        props_values,
        spread_reads,
        spread_sites,
    } = checked;
    // Checking gave these ids, right after those the module had, so they come before anything else
    // that is made.
    crate::spread_rewrite::make_spread_reads(&mut prepared_module, &spread_reads, &spread_sites);

    let (doc_links, doc_link_diagnostics) = resolve_doc_links(&prepared_module, file_name);
    diagnostics.extend(doc_link_diagnostics);
    // A resolution reached a union declaration, so it has an origin. One without cannot be
    // rewritten, and an unrewritten contextual name is not an error anywhere below type checking:
    // the interpreter fails on it as an undefined name. Reporting it here is what keeps that
    // impossible rather than merely unlikely.
    for (expr_id, resolution) in &contextual_resolutions {
        if resolution.origin.is_some() {
            continue;
        }
        diagnostics.push(
            Diagnostic::error("contextual-name-origin-missing")
                .with_message(format!(
                    "Internal error: '{}' resolved to '{}.{}', but the resolution carries no declaring module",
                    resolution.member, resolution.type_name, resolution.member
                ))
                .with_label(Label::primary(
                    file_name,
                    prepared_module.raw_module().expr_span(*expr_id),
                ))
                .build(),
        );
    }

    // A number with a unit beside a value of unknown type is not reported where it is read, since
    // the unknown type may be an error already reported, here or in a module analyzed with this
    // one. When there is no error, the value is one of a module that wasn't analyzed with it.
    let has_errors = has_errors
        || diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity() == Severity::Error);
    let unit_rewrites: FxHashMap<_, _> = unit_literals
        .iter()
        .filter_map(|(expr, literal)| Some((*expr, unit_rewrite(literal)?)))
        .collect();
    if !has_errors {
        for (id, expr) in prepared_module.raw_module().exprs() {
            let ast::Expr::SuffixedLiteral { number, unit, span } = expr else {
                continue;
            };
            if unit_rewrites.contains_key(&id) {
                continue;
            }
            diagnostics.push(
                Diagnostic::error("unit-literal-without-type")
                    .with_message(format!(
                        "Nothing here says what `{unit}` means in `{number}{unit}`: the value it \
                         is used with has no known type; add a type annotation where that value is \
                         declared"
                    ))
                    .with_label(Label::primary(file_name, *span))
                    .build(),
            );
        }
        for (id, expr) in prepared_module.raw_module().exprs() {
            let is_pending = matches!(expr, ast::Expr::Construct { .. } | ast::Expr::Call { .. })
                && type_env.get_expr_type(id) == Some(&Type::PendingUnits);
            if !is_pending {
                continue;
            }
            diagnostics.push(
                Diagnostic::error("construction-without-type")
                    .with_message(
                        "Nothing here says what these values are: the value they are used with \
                         has no known type; add a type annotation where that value is declared",
                    )
                    .with_label(Label::primary(
                        file_name,
                        prepared_module.raw_module().expr_span(id),
                    ))
                    .build(),
            );
        }
        // The same goes for a value of unknown type at a union with an implicit case: whether it
        // is one of the union's, or a plain value to read as that case, is not known.
        for (id, _) in prepared_module.raw_module().exprs() {
            let Some(union) = unknown_implicit_values.get(&id) else {
                continue;
            };
            let fix = match prepared_module.raw_module().expr(id) {
                ast::Expr::Call { .. } => "add a result type to the function",
                _ => "add a type annotation where it is declared",
            };
            diagnostics.push(
                Diagnostic::error("implicit-case-without-type")
                    .with_message(format!(
                        "Nothing says whether this is a `{union}` or a plain value: its type is \
                         not known here; {fix}"
                    ))
                    .with_label(Label::primary(
                        file_name,
                        prepared_module.raw_module().expr_span(id),
                    ))
                    .build(),
            );
        }
        // And for a spread of one: which properties it sets is not known.
        for (id, _) in prepared_module.raw_module().exprs() {
            let Some(message) = unknown_spreads.get(&id) else {
                continue;
            };
            diagnostics.push(
                Diagnostic::error("spread-without-type")
                    .with_message(message.clone())
                    .with_label(Label::primary(
                        file_name,
                        prepared_module.raw_module().expr_span(id),
                    ))
                    .build(),
            );
        }
    }

    // A number with a unit becomes the number or the union case it means before anything else, so
    // that every pass below, and everything after checking, sees what the author could have
    // written in its place.
    for (created, literal) in nx_hir::apply_unit_literals(&mut prepared_module, unit_rewrites) {
        let ty = match literal {
            Literal::Int(_) => Type::int(),
            Literal::Int32(_) => Type::int32(),
            Literal::Float32(_) => Type::float32(),
            _ => Type::float64(),
        };
        type_env.set_expr_type(created, ty);
    }

    // Values in parentheses become the record or the case that they construct, on the same terms.
    let construction_rewrites: Vec<_> = constructions
        .iter()
        .filter_map(|(expr, construction)| {
            let rewrite = construction_rewrite(construction)?;
            Some((*expr, rewrite, construction.fields.clone()))
        })
        .collect();
    nx_hir::apply_constructions(&mut prepared_module, construction_rewrites);

    // A numeric literal that took a type from its site becomes a literal of that width, for the
    // same reason and at the same point: below here, `24` at a float property is the float literal
    // `24.0` and nothing else. The passes are independent — a contextual name is not a numeric
    // literal — so their order does not matter. A constant expression that took a type is first
    // replaced by the literal it folded to, which the conversion then gives the site's width.
    // `props` becomes the props themselves, before a `with` that has it on its left is rewritten.
    crate::spread_rewrite::apply_props_values(
        &mut prepared_module,
        &props_reads,
        &props_values,
        &mut type_env,
    );
    // A `with` becomes the `apply`, `merge` or bundle it means, first, so the bundles it makes
    // get their bindings below like the ones source wrote.
    crate::with_rewrite::apply_with_rewrites(&mut prepared_module, &with_sites, &mut type_env);
    // A spread becomes the properties it sets. The values it reads are the ones checking recorded
    // conversions for, which the passes below apply.
    crate::spread_rewrite::apply_spreads(
        &mut prepared_module,
        &spread_sites,
        &implicit_cases,
        &mut type_env,
    );
    nx_hir::apply_environment_bindings(
        &mut prepared_module,
        &environment_bindings,
        &override_bindings,
    );
    nx_hir::apply_constant_folds(&mut prepared_module, &folded_constants);
    nx_hir::apply_literal_conversions(&mut prepared_module, &converted_literals);

    // A `+` the checker found to concatenate becomes a `Concat`, its non-string operands wrapped
    // in their text conversions, and a text body at a `string` content property becomes one
    // `Concat` chain. Every node the rewrite creates is a string, and is typed as one so the IR
    // builder sees a type for it like for any other expression.
    for created in nx_hir::apply_string_conversions(&mut prepared_module, &string_conversions) {
        type_env.set_expr_type(created, Type::string());
    }

    // A branch the join lifted from an item to a sequence is wrapped as a one-item sequence, so
    // its value is what its type says in every engine. This runs before the widenings, which then
    // find a lifted branch as its wrapper's one element and widen it there.
    let lifts = nx_hir::apply_join_lifts(&mut prepared_module, &lifted_joins);

    // A branch of a join that widens is wrapped so it produces a value of the join's numeric
    // type. The wrapper is typed as the widened branch, which is what the join expects of it.
    for (wrapped, branch) in nx_hir::apply_join_widenings(&mut prepared_module, &widened_joins) {
        let target = widened_joins[&branch];
        let branch_ty = type_env
            .get_expr_type(branch)
            .cloned()
            .unwrap_or(Type::Error);
        type_env.set_expr_type(wrapped, crate::infer::widened_type(&branch_ty, target));
    }

    // Each lift wrapper is a sequence of its branch's items, typed after the widenings so that a
    // branch that also widened gives a sequence of the widened type: `[1.0]` is a `float64+`. A
    // branch that may be empty lifts to a sequence that may be too: an `int?` branch beside an
    // `int+` one is `int*` once lifted.
    for (wrapped, branch) in lifts {
        let branch_ty = type_env
            .get_expr_type(branch)
            .cloned()
            .unwrap_or(Type::Error);
        let branch_ty = match widened_joins.get(&branch) {
            Some(target) => crate::infer::widened_type(&branch_ty, *target),
            None => branch_ty,
        };
        let (item, occ) = branch_ty.split();
        let lifted = Type::seq(item.clone(), occ.join(nx_hir::ast::Occurrence::ONE_OR_MORE));
        type_env.set_expr_type(wrapped, lifted);
    }

    nx_hir::apply_contextual_name_resolutions(
        &mut prepared_module,
        &contextual_resolutions,
        case_rewrite,
    );

    // A type argument is a spelling only the checker understands, removed on the same terms as
    // the two rewrites above: below here, an element carries value bindings and nothing else.
    nx_hir::remove_property_entries(&mut prepared_module, &consumed_type_arguments);

    // A range expression becomes the record construction it always meant. Below here the operators
    // leave no trace, so nothing but the checker knows the prelude's `Range` by name. The one node
    // the pass creates is the `endInclusive` literal, typed so the IR builder sees a type for it
    // like for every other expression.
    for created in nx_hir::apply_range_constructions(&mut prepared_module) {
        type_env.set_expr_type(created, Type::boolean());
    }

    // A value read as a union's implicit case is typed as the case so far, which is what the joins
    // above needed. Its check, and the case around it, are given the value itself.
    for (expr, implicit) in &implicit_cases {
        type_env.set_expr_type(*expr, implicit.value_ty.clone());
    }

    // A value that binds to a constrained site its own type does not prove is wrapped in a
    // runtime check, last, so the check holds the value every other rewrite produced. The check
    // takes the value's id and the value moves; what is keyed by the id moves with it.
    let mut checked_values = FxHashMap::default();
    for (check, moved) in nx_hir::apply_constraint_checks(&mut prepared_module, &constraint_checks)
    {
        checked_values.insert(check, moved);
        let value_ty = type_env
            .get_expr_type(check)
            .cloned()
            .unwrap_or(Type::Error);
        let rewrite = &constraint_checks[&check];
        let item = Type::constrained(
            crate::Primitive::from_hir_type(rewrite.base),
            rewrite.interval,
        );
        type_env.set_expr_type(moved, value_ty.clone());
        type_env.set_expr_type(check, Type::seq(item, value_ty.occurrence()));
        if range_for_expressions.remove(&check) {
            range_for_expressions.insert(moved);
        }
        if let Some(key) = loop_keys.remove(&check) {
            loop_keys.insert(moved, key);
        }
    }

    // The case is wrapped around the value last of all, so that it holds what every other rewrite
    // produced. The value moves, as above, and is found by its new id from here on.
    let rewrites: Vec<_> = implicit_cases
        .iter()
        .filter_map(|(expr, implicit)| Some((*expr, implicit_rewrite(implicit)?)))
        .collect();
    let mut written_cases = FxHashMap::default();
    for created in nx_hir::apply_implicit_cases(&mut prepared_module, rewrites) {
        let implicit = &implicit_cases[&created.site];
        let held_ty = type_env
            .get_expr_type(created.site)
            .cloned()
            .unwrap_or(Type::Error);
        let (item_ty, occurrence) = held_ty.split();
        if let Some(each) = created.each {
            type_env.set_expr_type(each.item, item_ty.clone());
            if let (Some(check), Some(site)) = (each.check, &implicit.item_check) {
                type_env.set_expr_type(check, Type::constrained(site.base, site.interval));
            }
            type_env.set_expr_type(each.case, implicit.case_ty.clone());
        }
        type_env.set_expr_type(
            created.site,
            Type::seq(implicit.case_ty.clone(), occurrence),
        );
        type_env.set_expr_type(created.value, held_ty);
        if let Some(literal) = unit_literals.remove(&created.site) {
            unit_literals.insert(created.value, literal);
        }
        if let Some(construction) = constructions.remove(&created.site) {
            constructions.insert(created.value, construction);
        }
        let written = checked_values.get(&created.site).copied();
        written_cases.insert(written.unwrap_or(created.value), implicit.clone());
    }

    let prepared_bindings = collect_prepared_bindings(&prepared_module);
    let preserved_module = prepared_module.raw_module().clone();
    let source_id = prepared_module.source_id();
    let imports = preserved_module.imports.clone();

    ModuleArtifact {
        file_name: file_name.to_string(),
        source_id,
        parse_succeeded: true,
        lowered_module: Some(Arc::new(preserved_module)),
        type_env,
        diagnostics,
        imports,
        prepared_bindings,
        element_type_arguments,
        function_value_calls,
        names_that_are_no_case,
        unit_literals,
        unit_sites,
        constructions,
        spreads: spread_sites,
        implicit_cases: written_cases,
        range_for_expressions,
        loop_keys,
        inferred_types,
        prepared_module: Some(Arc::new(prepared_module)),
        doc_links,
    }
}

/// The rewrite that makes a resolved number with a unit the value it means, or `None` for a case
/// of a union with no known declaration.
fn unit_rewrite(literal: &UnitLiteral) -> Option<UnitRewrite> {
    Some(match &literal.meaning {
        UnitMeaning::Number(literal) => UnitRewrite::Number(literal.clone()),
        UnitMeaning::Case { case, field, value } => UnitRewrite::Case {
            case: case_rewrite(case)?,
            field: field.clone(),
            value: value.clone(),
        },
    })
}

/// The rewrite that makes values in parentheses what they construct, or `None` for a case of a
/// union with no known declaration.
fn construction_rewrite(construction: &Construction) -> Option<nx_hir::ConstructionRewrite> {
    Some(match &construction.target {
        ConstructionTarget::Record(named) => nx_hir::ConstructionRewrite::Record {
            record: named.name.clone(),
            declared_in: named.origin().cloned(),
        },
        ConstructionTarget::Case(case) => nx_hir::ConstructionRewrite::Case(case_rewrite(case)?),
    })
}

/// The rewrite that makes a value the implicit case it was read as, or `None` for a case of a union
/// with no known declaration.
fn implicit_rewrite(implicit: &ImplicitCase) -> Option<nx_hir::ImplicitCaseRewrite> {
    Some(nx_hir::ImplicitCaseRewrite {
        case: case_rewrite(&implicit.case)?,
        field: implicit.field.clone(),
        each: implicit.each,
        item_check: implicit.item_check.as_ref().and_then(constraint_rewrite),
    })
}

fn case_rewrite(case: &ContextualResolution) -> Option<nx_hir::ContextualRewrite> {
    let origin = case.origin.as_ref()?;
    Some(nx_hir::ContextualRewrite {
        union: case.type_name.clone(),
        case: case.member.clone(),
        module_identity: origin.module_identity().to_string(),
        definition_id: origin.definition_id(),
    })
}

fn constraint_rewrite(check: &ConstraintCheckSite) -> Option<nx_hir::ConstraintCheckRewrite> {
    Some(nx_hir::ConstraintCheckRewrite {
        base: check.base.hir_type()?,
        interval: check.interval,
        site: check.site.clone(),
    })
}

fn collect_prepared_bindings(prepared_module: &PreparedModule) -> Vec<PreparedBinding> {
    let mut bindings = [
        PreparedNamespace::Value,
        PreparedNamespace::Type,
        PreparedNamespace::Element,
    ]
    .into_iter()
    .flat_map(|namespace| prepared_module.bindings(namespace).cloned())
    .collect::<Vec<_>>();
    let module_identity = prepared_module.module_identity().to_string();

    bindings.sort_by(|lhs, rhs| {
        namespace_order(lhs.namespace)
            .cmp(&namespace_order(rhs.namespace))
            .then_with(|| lhs.visible_name.as_str().cmp(rhs.visible_name.as_str()))
            .then_with(|| {
                lhs.module_identity(&module_identity)
                    .cmp(rhs.module_identity(&module_identity))
            })
            .then_with(|| {
                lhs.definition_id()
                    .index()
                    .cmp(&rhs.definition_id().index())
            })
    });

    bindings
}

fn namespace_order(namespace: PreparedNamespace) -> u8 {
    match namespace {
        PreparedNamespace::Value => 0,
        PreparedNamespace::Type => 1,
        PreparedNamespace::Element => 2,
    }
}

fn analyze_string_parse_result(
    parse_result: nx_syntax::ParseResult,
    file_name: &str,
) -> ModuleArtifact {
    let source_id = SourceId::new(parse_result.source_id.as_u32());
    let diagnostics = normalize_diagnostics_file_name(parse_result.errors, file_name);

    let Some(tree) = parse_result.tree else {
        return parse_failure_artifact(file_name, source_id, diagnostics);
    };

    let module = lower(tree.root(), source_id);
    analyze_prepared_module(
        file_name,
        PreparedModule::standalone(file_name, module),
        diagnostics,
    )
}

fn analyze_parse_result(parse_result: nx_syntax::ParseResult, file_name: &str) -> ModuleArtifact {
    let source_id = SourceId::new(parse_result.source_id.as_u32());
    let diagnostics = normalize_diagnostics_file_name(parse_result.errors, file_name);

    let Some(tree) = parse_result.tree else {
        return parse_failure_artifact(file_name, source_id, diagnostics);
    };

    let module = lower(tree.root(), source_id);
    analyze_prepared_module(
        file_name,
        PreparedModule::standalone(file_name, module),
        diagnostics,
    )
}

fn parse_failure_artifact(
    file_name: &str,
    source_id: SourceId,
    diagnostics: Vec<Diagnostic>,
) -> ModuleArtifact {
    module_artifact(
        file_name,
        source_id,
        false,
        None,
        TypeEnvironment::new(),
        diagnostics,
    )
}

fn module_artifact(
    file_name: &str,
    source_id: SourceId,
    parse_succeeded: bool,
    lowered_module: Option<Arc<LoweredModule>>,
    type_env: TypeEnvironment,
    diagnostics: Vec<Diagnostic>,
) -> ModuleArtifact {
    let imports = lowered_module
        .as_ref()
        .map(|module| module.imports.clone())
        .unwrap_or_default();

    ModuleArtifact {
        file_name: file_name.to_string(),
        source_id,
        parse_succeeded,
        lowered_module,
        type_env,
        diagnostics,
        imports,
        prepared_bindings: Vec::new(),
        element_type_arguments: FxHashMap::default(),
        function_value_calls: FxHashMap::default(),
        names_that_are_no_case: FxHashMap::default(),
        unit_literals: FxHashMap::default(),
        unit_sites: FxHashMap::default(),
        constructions: FxHashMap::default(),
        spreads: FxHashMap::default(),
        implicit_cases: FxHashMap::default(),
        range_for_expressions: FxHashSet::default(),
        loop_keys: FxHashMap::default(),
        inferred_types: ModuleInferredTypes::default(),
        prepared_module: None,
        doc_links: Vec::new(),
    }
}

fn lowering_diagnostics(diagnostics: &[LoweringDiagnostic], file_name: &str) -> Vec<Diagnostic> {
    diagnostics
        .iter()
        .map(|diagnostic| {
            Diagnostic::error(diagnostic.code())
                .with_message(diagnostic.message.clone())
                .with_label(Label::primary(file_name, diagnostic.span))
                .build()
        })
        .collect()
}

fn normalize_diagnostics_file_name(
    diagnostics: Vec<Diagnostic>,
    file_name: &str,
) -> Vec<Diagnostic> {
    diagnostics
        .into_iter()
        .map(|diagnostic| {
            let labels = diagnostic
                .labels()
                .iter()
                .cloned()
                .map(|mut label| {
                    if label.file.is_empty() {
                        label.file = file_name.to_string();
                    }
                    label
                })
                .collect::<Vec<_>>();

            let code = diagnostic.code().unwrap_or("diagnostic");
            let mut builder = match diagnostic.severity() {
                Severity::Error => Diagnostic::error(code),
                Severity::Warning => Diagnostic::warning(code),
                Severity::Info => Diagnostic::info(code),
                Severity::Hint => Diagnostic::hint(code),
            }
            .with_message(diagnostic.message())
            .with_labels(labels);

            if let Some(help) = diagnostic.help() {
                builder = builder.with_help(help);
            }

            if let Some(note) = diagnostic.note() {
                builder = builder.with_note(note);
            }

            builder.build()
        })
        .collect()
}

/// A session for batch type checking multiple files.
///
/// This allows efficient type checking of multiple files with shared
/// type information and caching.
///
/// # Example
///
/// ```
/// use nx_types::TypeCheckSession;
///
/// let mut session = TypeCheckSession::new();
///
/// // Add files
/// session.add_file("file1.nx", "let <Button text:string /> = <button>{text}</button>");
/// session.add_file("file2.nx", "let <Input /> = <input />");
///
/// // Check all
/// let results = session.check_all();
///
/// for (name, result) in results {
///     if !result.is_ok() {
///         println!("{}: {} errors", name, result.errors().len());
///     }
/// }
/// ```
#[derive(Debug, Clone, Default)]
pub struct TypeCheckSession {
    /// Files in the session
    files: FxHashMap<String, String>,
    /// Next source ID to allocate
    _next_id: u32,
}

impl TypeCheckSession {
    /// Creates a new type checking session.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a source file to the session.
    pub fn add_file(&mut self, name: impl Into<String>, source: impl Into<String>) {
        self.files.insert(name.into(), source.into());
    }

    /// Type checks a specific file in the session.
    pub fn check_file(&self, name: &str) -> Option<TypeCheckResult> {
        self.files.get(name).map(|source| check_str(source, name))
    }

    /// Type checks all files in the session.
    pub fn check_all(&self) -> Vec<(String, TypeCheckResult)> {
        self.files
            .iter()
            .map(|(name, source)| (name.clone(), check_str(source, name)))
            .collect()
    }

    /// Returns all diagnostics from all files.
    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        self.check_all()
            .into_iter()
            .flat_map(|(_, result)| result.diagnostics)
            .collect()
    }

    /// Returns the number of files in the session.
    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// Returns true if the session has no files.
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nx_hir::{Item, Name};

    /// The error codes and messages `source` produces, ignoring warnings.
    fn errors(source: &str) -> Vec<String> {
        check_str(source, "main.nx")
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity() == nx_diagnostics::Severity::Error)
            .map(|diagnostic| {
                format!(
                    "{}: {}",
                    diagnostic.code().unwrap_or(""),
                    diagnostic.message()
                )
            })
            .collect()
    }

    /// Only the types that a peer writes are known to a module analyzed without it, so the two
    /// places that need a type ask for one.
    #[test]
    fn a_module_analyzed_alone_asks_for_the_types_its_peers_leave_out() {
        let types = "type Length = | auto | implicit px { value: float64 }\n\
                     type Duration = float64 units { ms s=1000 }\n";
        let codes = |reads: &str| {
            let main = format!(
                "{types}external component <Box width?: Length />\n\
                               type Look = {{ width: int }}\n{reads}"
            );
            let peer = format!(
                "{types}let size = 12\nlet wide() = {{ size }}\nlet known: int = 12\n\
                 let delay = {{ later() }}\nlet later(): Duration = {{ 2s }}\n\
                 type Look = {{ width: int }}\nlet look = <Look width=1 />\n\
                 let made() = {{ look }}\n"
            );
            let modules = crate::order::tests::prepared_modules(&[
                ("main.nx", main.as_str()),
                ("peer.nx", peer.as_str()),
            ]);
            let main = modules.into_iter().next().expect("the module");
            analyze_prepared_module("main.nx", main, Vec::new())
                .diagnostics
                .iter()
                .map(|diagnostic| diagnostic.code().unwrap_or("").to_string())
                .collect::<Vec<_>>()
        };
        let value = "implicit-case-without-type";
        assert_eq!(codes("let box = <Box width={size} />\n"), [value]);
        assert_eq!(codes("let box = <Box width={wide()} />\n"), [value]);
        assert_eq!(
            codes("let long = { delay > 1s }\n"),
            ["unit-literal-without-type"]
        );
        assert_eq!(
            codes("let box = <Box ...look />\n"),
            ["spread-without-type"]
        );
        assert_eq!(
            codes("let box = <Box ...{made()} />\n"),
            ["spread-without-type"]
        );
        assert_eq!(codes("let box = <Box width={known} />\n"), [""; 0]);
        assert_eq!(codes("let text: string = { size }\n"), [""; 0]);
        // An error of its own can be what hides the type.
        assert_eq!(
            codes("let box = <Box width={size} />\nlet other = { nope }\n"),
            ["undefined-identifier"]
        );
    }

    fn assert_accepted(label: &str, source: &str) {
        assert!(
            errors(source).is_empty(),
            "{} should type check, but reported {:?}",
            label,
            errors(source)
        );
    }

    fn assert_rejected(label: &str, source: &str) -> String {
        let reported = errors(source);
        assert!(
            !reported.is_empty(),
            "{} should have been rejected, but type checked",
            label
        );
        reported.join("; ")
    }

    #[test]
    fn test_int_literal_binds_at_every_float_width() {
        assert_accepted(
            "an integer literal at float64",
            "external component <B v:float64 />\nlet root() = { <B v=1 /> }",
        );
        assert_accepted(
            "an integer literal at float32",
            "external component <B v:float32 />\nlet root() = { <B v=1 /> }",
        );
        assert_accepted(
            "a negative integer literal, which lowering folds into the literal",
            "external component <B v:float64 />\nlet root() = { <B v=-1 /> }",
        );
        assert_accepted(
            "an integer literal at an optional float",
            "external component <B v?:float64 />\nlet root() = { <B v=0 /> }",
        );
    }

    #[test]
    fn test_int_literal_binds_at_every_site_that_declares_a_float() {
        assert_accepted(
            "a component property default",
            "external component <C x: float64 = 0 />\nlet root() = { <C /> }",
        );
        assert_accepted(
            "a record field default",
            "type Opts = { x: float64 = 1 }\nlet root() = { <Opts /> }",
        );
        assert_accepted("an annotated let", "let x: float64 = 5");
        assert_accepted(
            "a constructed record field",
            "type T = { x:float64 }\nlet root() = { <T x=3 /> }",
        );
        assert_accepted(
            "a float-typed argument",
            "let f(x:float64) = { x }\nlet root() = { f(1) }",
        );
        assert_accepted("a declared return type", "let g():float64 = 1");
        assert_accepted(
            "the elements of a float sequence",
            "external component <B v:float64+ />\nlet root() = { <B v={1 2 3} /> }",
        );
        assert_accepted(
            "one value at a float sequence",
            "external component <B v:float64+ />\nlet root() = { <B v=1 /> }",
        );
    }

    #[test]
    fn test_int_literal_binds_as_element_body_content() {
        assert_accepted(
            "a single content expression at a float content property",
            "let <collect content item: float64 />: float64 = { item }\n\
             let root() = { <collect>{1}</collect> }",
        );
        assert_accepted(
            "several content expressions at a float sequence content property",
            "let <collect content items: float64+ />: float64+ = { items }\n\
             let root() = { <collect>{1} {2} {3}</collect> }",
        );
        assert_accepted(
            "a record's float content field",
            "type Wrap = { content value: float64 }\n\
             let root() = { <Wrap>{7}</Wrap> }",
        );

        let inexact = assert_rejected(
            "a content literal past the float64 exact-integer range",
            "let <collect content item: float64 />: float64 = { item }\n\
             let root() = { <collect>{9007199254740993}</collect> }",
        );
        assert!(
            inexact.contains("float-literal-not-exact") && inexact.contains("float64"),
            "the content diagnostic should name the literal and the type: {}",
            inexact
        );
    }

    #[test]
    fn test_an_expected_float_type_binds_the_same_for_both_literal_spellings() {
        // What a reader of the declaration observes is the type of the *binding*, and it is the
        // declared one at every width. The literal expression records that same width, for both
        // spellings; `test_a_numeric_literal_takes_the_width_of_its_site` covers that.
        for (source, declared) in [
            ("let x: float32 = 42", "float32"),
            ("let x: float32 = 42.0", "float32"),
            ("let x: float64 = 42", "float64"),
            ("let x: float64 = 42.0", "float64"),
        ] {
            let checked = check_str(source, "main.nx");
            assert_eq!(
                checked
                    .type_env
                    .lookup(&Name::new("x"))
                    .map(|ty| ty.to_string()),
                Some(declared.to_string()),
                "`{}` should bind x at {}",
                source,
                declared
            );
        }
    }

    #[test]
    fn test_int_literal_that_is_not_exactly_representable_is_rejected() {
        let float64 = assert_rejected(
            "a literal past the float64 exact-integer range",
            "external component <B v:float64 />\nlet root() = { <B v=9007199254740993 /> }",
        );
        assert!(
            float64.contains("float-literal-not-exact")
                && float64.contains("9007199254740993")
                && float64.contains("float64"),
            "the diagnostic should name the literal and the type: {}",
            float64
        );

        let float32 = assert_rejected(
            "a literal past the float32 exact-integer range",
            "external component <B v:float32 />\nlet root() = { <B v=16777217 /> }",
        );
        assert!(
            float32.contains("float-literal-not-exact") && float32.contains("float32"),
            "the diagnostic should name float32: {}",
            float32
        );

        assert_accepted(
            "the largest exactly representable float32 integer",
            "external component <B v:float32 />\nlet root() = { <B v=16777216 /> }",
        );
    }

    #[test]
    fn test_a_real_literal_takes_no_integer_type() {
        assert_rejected(
            "a float literal at an int site",
            "external component <B v:int />\nlet root() = { <B v=1.5 /> }",
        );
        assert_rejected(
            "a whole-valued float literal at an int site",
            "external component <B v:int />\nlet root() = { <B v=1.0 /> }",
        );
    }

    /// The declared or inferred return type of the function `name`, as the source spells it.
    fn return_type(source: &str, name: &str) -> String {
        let checked = check_str(source, "main.nx");
        assert!(
            errors(source).is_empty(),
            "`{}` should type check, but reported {:?}",
            source,
            errors(source)
        );
        match checked.type_env.lookup(&Name::new(name)) {
            Some(Type::Function { ret, .. }) => ret.to_string(),
            other => panic!("expected `{}` to be a function, found {:?}", name, other),
        }
    }

    /// Every literal of the analyzed module with the type recorded for it, in arena order.
    fn literals(source: &str) -> Vec<(nx_hir::ast::Literal, String)> {
        let checked = check_str(source, "main.nx");
        assert!(
            errors(source).is_empty(),
            "`{}` should type check, but reported {:?}",
            source,
            errors(source)
        );
        let module = checked.lowered_module.as_ref().expect("lowered module");
        module
            .exprs()
            .filter_map(|(id, expr)| match expr {
                nx_hir::ast::Expr::Literal(literal) => Some((
                    literal.clone(),
                    checked
                        .type_env
                        .get_expr_type(id)
                        .map(|ty| ty.to_string())
                        .unwrap_or_default(),
                )),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn test_mixed_numeric_operands_take_the_narrowest_common_widening() {
        assert_eq!(
            return_type("let f(n:int, x:float64) = { n + x }", "f"),
            "float64",
            "int plus float64 is float64"
        );
        assert_eq!(
            return_type("let f(n:int, x:float64) = { n == x }", "f"),
            "boolean",
            "int compared with float64 is boolean"
        );
        assert_eq!(
            return_type("let f(n:int32, x:float32) = { n + x }", "f"),
            "float64",
            "neither int32 nor float32 widens to the other, and both widen to float64"
        );
        assert_eq!(
            return_type("let f(n:int32, x:float32) = { n < x }", "f"),
            "boolean",
            "a comparison is typed at the common widening too"
        );
        assert_eq!(
            return_type("let f(n:int32, m:int) = { n / m }", "f"),
            "int",
            "integer division stays integer"
        );
        assert_eq!(
            return_type("let f(n:int, m:int64) = { n * m }", "f"),
            "int64"
        );
        assert_eq!(
            return_type("let f(x:float32, y:float64) = { x - y }", "f"),
            "float64"
        );
    }

    #[test]
    fn test_numeric_operands_with_no_common_widening_are_rejected_naming_both() {
        for source in [
            "let f(n:int64, x:float64) = { n + x }",
            "let f(n:int64, x:float64) = { n == x }",
        ] {
            let reported = assert_rejected("int64 with float64", source);
            assert!(
                reported.contains("int64")
                    && reported.contains("float64")
                    && reported.contains("without loss"),
                "the diagnostic should name both types and say the conversion is lossy: {}",
                reported
            );
        }
        let reported = assert_rejected(
            "int64 with float32",
            "let f(n:int64, x:float32) = { n * x }",
        );
        assert!(reported.contains("int64") && reported.contains("float32"));
    }

    #[test]
    fn test_a_numeric_expression_widens_at_every_binding_site() {
        assert_accepted(
            "an int parameter at a float64 property",
            "external component <B v:float64 />\ncomponent <A n:int /> = { <B v={n} /> }",
        );
        assert_accepted(
            "an int32 parameter at an int64 property",
            "external component <B v:int64 />\ncomponent <A n:int32 /> = { <B v={n} /> }",
        );
        assert_accepted(
            "a record field default reading an earlier int field",
            "type Opts = { n:int = 1  x:float64 = {n} }\nlet root() = { <Opts /> }",
        );
        assert_accepted(
            "a component property default reading an earlier int32 prop",
            "component <C n:int32 = 1 x:float64 = {n} /> = { <div /> }\nlet root() = { <C /> }",
        );
        assert_accepted(
            "a constructed record field",
            "type T = { x:float64 }\nlet f(n:int) = { <T x={n} /> }",
        );
        assert_accepted("an annotated let", "let k: int32 = 3\nlet x: float64 = {k}");
        assert_accepted(
            "a declared integer return type",
            "let f(n:int32): int = { n }",
        );
        assert_accepted(
            "a declared float64 return type",
            "let f(n:int): float64 = { n }",
        );
        assert_accepted(
            "an argument at a typed parameter",
            "let f(x:float64) = { x }\nlet g(n:int) = { f(n) }",
        );
        assert_accepted(
            "each item of a sequence",
            "external component <B v:float64+ />\nlet f(n:int, m:int32) = { <B v={n m} /> }",
        );
        assert_accepted(
            "an optional site",
            "external component <B v?:float64 />\ncomponent <A n:int /> = { <B v={n} /> }",
        );
        assert_accepted(
            "an optional int at an optional float64 site",
            "let a:int? = {3}\nlet b:float64? = {a}",
        );
        assert_accepted(
            "an optional int at an optional float64 return type",
            "let f(n?:int): float64? = { n }",
        );
        assert_accepted(
            "an optional sequence of ints at a zero-or-more float64 return type",
            "let f(ns?:int+): float64* = { ns }",
        );
        assert_accepted(
            "a content property",
            "let <collect content item: float64 />: float64 = { item }\n\
             let f(n:int) = { <collect>{n}</collect> }",
        );
        assert_accepted(
            "float32 at float64",
            "external component <B v:float64 />\ncomponent <A x:float32 /> = { <B v={x} /> }",
        );
    }

    #[test]
    fn test_a_narrowing_or_lossy_conversion_is_rejected_naming_both_types() {
        for (label, source, found, wanted) in [
            (
                "int64 at a declared int32 return type",
                "let f(n:int64): int32 = { n }",
                "int64",
                "int32",
            ),
            (
                "int64 at an int property",
                "external component <B v:int />\ncomponent <A n:int64 /> = { <B v={n} /> }",
                "int64",
                "int",
            ),
            (
                "int at an int32 property",
                "external component <B v:int32 />\ncomponent <A n:int /> = { <B v={n} /> }",
                "int",
                "int32",
            ),
            (
                "float64 at a float32 property",
                "external component <B v:float32 />\ncomponent <A x:float64 /> = { <B v={x} /> }",
                "float64",
                "float32",
            ),
            (
                "int at a float32 property",
                "external component <B v:float32 />\ncomponent <A n:int /> = { <B v={n} /> }",
                "int",
                "float32",
            ),
            (
                "int64 at a float64 property",
                "external component <B v:float64 />\ncomponent <A n:int64 /> = { <B v={n} /> }",
                "int64",
                "float64",
            ),
            (
                "an optional int64 at an optional float64 return type",
                "let f(n?:int64): float64? = { n }",
                "int64?",
                "float64?",
            ),
            (
                "an int64 item of a float64 sequence",
                "external component <B v:float64+ />\nlet f(n:int64) = { <B v={n 1} /> }",
                "int64",
                "float64",
            ),
        ] {
            let reported = assert_rejected(label, source);
            assert!(
                reported.contains(found) && reported.contains(wanted),
                "{}: the diagnostic should name {} and {}: {}",
                label,
                found,
                wanted,
                reported
            );
        }

        assert_rejected(
            "a string at an int site: more than one plausible result",
            "external component <B v:int />\ncomponent <A s:string /> = { <B v={s} /> }",
        );
        assert_rejected(
            "an optional int at an int site: undefined when absent",
            "external component <B v:int />\ncomponent <A n?:int /> = { <B v={n} /> }",
        );
    }

    #[test]
    fn test_a_numeric_literal_takes_the_width_of_its_site() {
        use nx_hir::ast::{Literal, OrderedFloat};

        assert_eq!(
            literals("external component <B v:int32 />\nlet root() = { <B v=1 /> }"),
            vec![(Literal::Int32(1), "int32".to_string())],
            "an integer literal at an int32 site is an int32 literal"
        );
        assert_eq!(
            literals("external component <B v:int32 />\nlet root() = { <B v=-7 /> }"),
            vec![(Literal::Int32(-7), "int32".to_string())],
            "a negated literal on the same terms"
        );
        assert_eq!(
            literals("external component <B v:int64 />\nlet root() = { <B v=1 /> }"),
            vec![(Literal::Int(1), "int64".to_string())],
            "int64 shares the int literal form and records its own type"
        );
        assert_eq!(
            literals("external component <B v:float32 />\nlet root() = { <B v=1.5 /> }"),
            vec![(Literal::Float32(OrderedFloat(1.5)), "float32".to_string())],
            "a real literal at a float32 site is a float32 literal"
        );
        assert_eq!(
            literals("external component <B v:float32 />\nlet root() = { <B v=0.1 /> }"),
            vec![(
                Literal::Float32(OrderedFloat(f64::from(0.1f32))),
                "float32".to_string()
            )],
            "and is rounded to the nearest float32, with no exactness check"
        );
        assert_eq!(
            literals("external component <B v:float32 />\nlet root() = { <B v=1 /> }"),
            vec![(Literal::Float32(OrderedFloat(1.0)), "float32".to_string())],
            "an integer literal at a float32 site is the literal `1.0` takes there"
        );
        assert_eq!(
            literals("external component <B v:float64 />\nlet root() = { <B v=1 /> }"),
            vec![(Literal::Float(OrderedFloat(1.0)), "float64".to_string())],
        );
        assert_eq!(
            literals("external component <B v:int32+ />\nlet root() = { <B v={1 2} /> }"),
            vec![
                (Literal::Int32(1), "int32".to_string()),
                (Literal::Int32(2), "int32".to_string())
            ],
            "each item of a sequence is written at the item type"
        );
    }

    #[test]
    fn test_an_integer_literal_out_of_range_for_int32_is_rejected() {
        let reported = assert_rejected(
            "one past the largest int32",
            "external component <B v:int32 />\nlet root() = { <B v=2147483648 /> }",
        );
        assert!(
            reported.contains("integer-literal-out-of-range")
                && reported.contains("2147483648")
                && reported.contains("int32"),
            "the diagnostic should name the literal and the type: {}",
            reported
        );
        assert_accepted(
            "the largest int32",
            "external component <B v:int32 />\nlet root() = { <B v=2147483647 /> }",
        );
        assert_accepted(
            "the smallest int32",
            "external component <B v:int32 />\nlet root() = { <B v=-2147483648 /> }",
        );
    }

    #[test]
    fn test_a_literal_operand_takes_the_other_operands_width() {
        assert_eq!(
            return_type("let f(w:float32) = { w * 1.5 }", "f"),
            "float32"
        );
        assert_eq!(return_type("let f(w:float32) = { 2 * w }", "f"), "float32");
        assert_eq!(return_type("let g(n:int32) = { n + 1 }", "g"), "int32");
        assert_eq!(return_type("let g(n:int64) = { n + 1 }", "g"), "int64");
        assert_eq!(
            return_type("let g(n:int32) = { n + 1.5 }", "g"),
            "float64",
            "a real literal takes no integer type, so the pair promotes"
        );
        assert_eq!(
            return_type("let g(w:float32) = { w < 1.5 }", "g"),
            "boolean"
        );

        let out_of_range = assert_rejected(
            "a literal operand past the other operand's range",
            "let g(n:int32) = { n + 3000000000 }",
        );
        assert!(out_of_range.contains("int32"), "{}", out_of_range);

        for (source, name, expected) in
            [("let n = 42", "n", "int"), ("let x = 1.5", "x", "float64")]
        {
            assert_eq!(
                check_str(source, "main.nx")
                    .type_env
                    .lookup(&Name::new(name))
                    .map(|ty| ty.to_string()),
                Some(expected.to_string()),
                "a literal with nothing expecting a type of it keeps its default"
            );
        }
    }

    #[test]
    fn test_plus_concatenates_when_either_operand_is_a_string() {
        assert_eq!(
            return_type("let f(count:int) = { \"Total: \" + count }", "f"),
            "string"
        );
        assert_eq!(
            return_type("let f(x:float64) = { x + \" px\" }", "f"),
            "string"
        );
        assert_eq!(
            return_type("let f(on:boolean) = { \"enabled: \" + on }", "f"),
            "string"
        );
        assert_eq!(
            return_type("let f() = { 1 + 2 + \" items\" }", "f"),
            "string"
        );
        assert_eq!(
            return_type(
                "type Item = { title:string }\nlet f(item:Item) = { \"Reorder \" + item.title }",
                "f"
            ),
            "string",
            "a field access concatenates exactly as a literal does"
        );
    }

    #[test]
    fn test_plus_rejects_a_string_with_anything_that_has_no_text_form() {
        let record = assert_rejected(
            "a string plus a record",
            "type Item = { title:string }\nlet f(item:Item) = { \"Item: \" + item }",
        );
        assert!(
            record.contains("Item"),
            "the diagnostic should name the operand type: {}",
            record
        );
        assert_rejected(
            "a string plus an optional string",
            "let f(s?:string) = { \"value: \" + s }",
        );
        assert_rejected(
            "a string plus a value that may be absent",
            "let f(c:boolean) = { \"value: \" + if c { 1 } }",
        );
        assert_rejected(
            "a string plus a sequence",
            "let f(xs:int+) = { \"items: \" + xs }",
        );
        assert_rejected("a string minus a number", "let f(n:int) = { \"a\" - n }");
        assert_rejected(
            "a boolean plus a number, neither a string",
            "let f(n:int, on:boolean) = { on + n }",
        );
    }

    /// The body of `f` in the analyzed module, rendered as nested constructor names.
    fn shape(source: &str) -> String {
        use nx_hir::ast::Expr;

        fn render(module: &nx_hir::LoweredModule, id: nx_hir::ExprId) -> String {
            match module.expr(id) {
                Expr::Literal(_) => "Literal".to_string(),
                Expr::Ident(_) => "Ident".to_string(),
                Expr::Member { .. } => "Member".to_string(),
                Expr::Concat { lhs, rhs, .. } => {
                    format!("Concat({}, {})", render(module, *lhs), render(module, *rhs))
                }
                Expr::BinaryOp { lhs, op, rhs, .. } => format!(
                    "{:?}({}, {})",
                    op,
                    render(module, *lhs),
                    render(module, *rhs)
                ),
                Expr::ToText { expr, ty, .. } => {
                    format!("ToText({}, {})", render(module, *expr), ty)
                }
                Expr::Widen { expr, ty, .. } => {
                    format!("Widen({}, {})", render(module, *expr), ty)
                }
                Expr::If {
                    then_branch,
                    else_branch: Some(else_branch),
                    ..
                } => format!(
                    "If({}, {})",
                    render(module, *then_branch),
                    render(module, *else_branch)
                ),
                Expr::Match { arms, .. } => {
                    let arms = arms
                        .iter()
                        .map(|arm| render(module, arm.body))
                        .collect::<Vec<_>>();
                    format!("Match[{}]", arms.join(", "))
                }
                Expr::Array { elements, .. } => {
                    let elements = elements
                        .iter()
                        .map(|element| render(module, *element))
                        .collect::<Vec<_>>();
                    format!("List[{}]", elements.join(", "))
                }
                Expr::Block {
                    expr: Some(expr), ..
                } => render(module, *expr),
                Expr::Element { element, .. } => {
                    let content = module
                        .element(*element)
                        .content
                        .iter()
                        .map(|piece| render(module, *piece))
                        .collect::<Vec<_>>();
                    format!("Element[{}]", content.join(", "))
                }
                other => format!("{:?}", other),
            }
        }

        let checked = check_str(source, "main.nx");
        assert!(
            errors(source).is_empty(),
            "`{}` should type check, but reported {:?}",
            source,
            errors(source)
        );
        let module = checked.lowered_module.as_ref().expect("lowered module");
        let body = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Function(function) if function.name.as_str() == "f" => Some(function.body),
                _ => None,
            })
            .expect("a function named f");
        render(module, body)
    }

    #[test]
    fn test_the_prepared_module_widens_the_narrower_branches_of_a_join() {
        assert_eq!(
            shape("let f(b:boolean, n:int, x:float64) = { if b { n } else { x } }"),
            "If(Widen(Ident, float64), Ident)"
        );
        assert_eq!(
            shape(
                "type Size = small | large\n\
                 let f(size:Size, n:int, x:float64) = { if size is { small => n  large => x } }"
            ),
            "Match[Widen(Ident, float64), Ident]"
        );
        assert_eq!(
            shape("let f(n:int32, m:int, x:float64) = { n m x }"),
            "List[Widen(Ident, float64), Widen(Ident, float64), Ident]"
        );
        assert_eq!(
            shape("let f(n:int32, m:int) = { n m }"),
            "List[Widen(Ident, int), Ident]"
        );
        assert_eq!(
            shape("let f(b:boolean, n:int, m:int) = { if b { n } else { m } }"),
            "If(Ident, Ident)"
        );
        assert_eq!(
            shape("let f(b:boolean, n:int, s:string) = { if b { n } else { s } }"),
            "If(Ident, Ident)",
            "a join that climbs to object widens nothing"
        );
    }

    #[test]
    fn test_a_widened_branch_is_typed_as_the_join_expects_it() {
        let source = "let f(b:boolean, n?:int, x?:float64) = { if b { n } else { x } }";
        let checked = check_str(source, "main.nx");
        let module = checked.lowered_module.as_ref().expect("lowered module");
        let (wrapper, _) = module
            .exprs()
            .find(|(_, expr)| matches!(expr, nx_hir::ast::Expr::Widen { .. }))
            .expect("a widened branch");
        assert_eq!(
            checked.type_env.get_expr_type(wrapper),
            Some(&Type::optional(Type::float64()))
        );
    }

    #[test]
    fn test_the_prepared_module_carries_the_concatenation_decision() {
        assert_eq!(
            shape("let f(count:int) = { \"Total: \" + count }"),
            "Concat(Literal, ToText(Ident, int))"
        );
        assert_eq!(
            shape("let f() = { \"a\" + \"b\" }"),
            "Concat(Literal, Literal)"
        );
        assert_eq!(
            shape("let f(w:float32) = { w + \" px\" }"),
            "Concat(ToText(Ident, float32), Literal)"
        );
        assert_eq!(
            shape("let f() = { 1 + 2 + \" items\" }"),
            "Concat(ToText(Add(Literal, Literal), int), Literal)",
            "`+` is left-associative, so the inner addition stays numeric"
        );
        assert_eq!(
            shape("let f() = { \"n=\" + 1 + 2 }"),
            "Concat(Concat(Literal, ToText(Literal, int)), ToText(Literal, int))"
        );
        assert_eq!(
            shape("type Item = { title:string }\nlet f(item:Item) = { \"Reorder \" + item.title }"),
            "Concat(Literal, Member)"
        );
        assert_eq!(
            shape("let f(a:int, b:int) = { a + b }"),
            "Add(Ident, Ident)",
            "an addition with no string operand is left alone"
        );
    }

    #[test]
    fn test_a_text_body_binds_to_a_string_content_property_as_one_string() {
        const LABEL: &str = "type Label = { content text:string }\n";

        assert_eq!(
            shape(&format!(
                "{LABEL}let f(count:int) = <Label>Total: {{count}}</Label>"
            )),
            "Element[Concat(Literal, ToText(Ident, int))]"
        );
        assert_eq!(
            shape(&format!(
                "{LABEL}let f(first:string, last:string) = <Label>{{first}} {{last}}</Label>"
            )),
            "Element[Concat(Concat(Ident, Literal), Ident)]",
            "the whitespace between two braced values is kept as a run"
        );
        assert_eq!(
            shape(&format!("{LABEL}let f() = <Label>Just text</Label>")),
            "Element[Literal]",
            "a single-run body binds as it always has"
        );
        assert_eq!(
            shape(&format!(
                "{LABEL}let f(count:int) = <Label>{{count}}</Label>"
            )),
            "Element[ToText(Ident, int)]",
            "a lone braced number is a join of one piece"
        );
        assert_eq!(
            shape(&format!(
                "{LABEL}let f(name:string) = <Label>{{name}}</Label>"
            )),
            "Element[Ident]",
            "a lone braced string binds as it always has"
        );
        assert_accepted(
            "a lone braced float literal",
            &format!("{LABEL}let f() = <Label>{{1.0}}</Label>"),
        );
        let optional = assert_rejected(
            "a lone braced optional int",
            &format!("{LABEL}let f(count?:int) = <Label>{{count}}</Label>"),
        );
        assert!(
            optional.contains("content-type-mismatch"),
            "an optional number has no text form: {}",
            optional
        );
        assert_accepted(
            "an optional string content property",
            "type Label = { content text?:string }\n\
             let f(on:boolean) = <Label>Enabled: {on}</Label>",
        );

        let record = assert_rejected(
            "a braced record in a string body",
            &format!(
                "{LABEL}type Item = {{ title:string }}\n\
                 let f(item:Item) = <Label>Item: {{item}}</Label>"
            ),
        );
        assert!(
            record.contains("content-type-mismatch") && record.contains("Item"),
            "the diagnostic should name the type: {}",
            record
        );
    }

    #[test]
    fn test_an_element_content_property_body_is_not_joined() {
        assert_eq!(
            shape(
                "component <Panel content body:Element /> = { <section>{body}</section> }\n\
                 let f(item:Element) = <Panel>{item}</Panel>"
            ),
            "Element[Ident]"
        );
        assert_eq!(
            shape(
                "let <collect content items: object+ />: object+ = { items }\n\
                 let f(count:int) = <collect>Total: {count}</collect>"
            ),
            "Element[Literal, Ident]",
            "a body at a sequence content property stays a sequence of pieces"
        );
    }

    #[test]
    fn test_a_site_with_no_float_expectation_leaves_the_literal_an_integer() {
        // `object` accepts the literal already, so the conversion must never be reached there:
        // converting would change the value a host receives on an expectation nobody declared.
        let object_site = check_str(
            "external component <B v:object />\nlet root() = { <B v=1 /> }",
            "main.nx",
        );
        assert!(object_site
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.severity() != nx_diagnostics::Severity::Error));

        let unannotated = check_str("let n = 42", "main.nx");
        assert_eq!(
            unannotated
                .type_env
                .lookup(&Name::new("n"))
                .map(|ty| ty.to_string()),
            Some("int".to_string()),
            "an unannotated integer literal still infers int"
        );
    }

    #[test]
    fn test_analyze_str_preserves_import_metadata_without_resolving_imports() {
        let source = r#"
            import { Button as Layout.Button } from "../ui"
            let root() = { <Layout.Button /> }
        "#;

        let result = analyze_str(source, "virtual/main.nx");

        assert!(
            result.parse_succeeded,
            "Expected parse metadata to be preserved"
        );
        assert!(
            result.lowered_module.is_some(),
            "Expected lowered module to be preserved"
        );
        assert_eq!(
            result.imports.len(),
            1,
            "Expected import metadata to be preserved"
        );
        assert!(
            result
                .diagnostics
                .iter()
                .all(|diagnostic| diagnostic.code() != Some("library-imports-require-path")),
            "Prepared-module analysis should not perform implicit import resolution"
        );
    }

    #[test]
    fn test_analyze_str_returns_parse_failure_module_artifact() {
        let diagnostic = Diagnostic::error("parse-failed")
            .with_message("Failed to parse source")
            .build();
        let parse_result = nx_syntax::ParseResult {
            tree: None,
            errors: vec![diagnostic],
            source_id: nx_syntax::SourceId::new(7),
        };
        let result = analyze_string_parse_result(parse_result, "widgets/search-box.nx");

        assert!(
            !result.parse_succeeded,
            "Expected parse-failure artifacts to record the parse outcome"
        );
        assert!(
            result.lowered_module.is_none(),
            "Expected parse-failure artifacts to omit the lowered module"
        );
        assert!(
            result.imports.is_empty(),
            "Expected parse-failure imports to be empty"
        );
        assert!(
            !result.diagnostics.is_empty(),
            "Expected parse diagnostics to be preserved"
        );
    }

    #[test]
    fn test_analyze_str_aggregates_lowering_and_type_diagnostics_with_file_name() {
        let file_name = "widgets/search-box.nx";
        let source = r#"
            abstract type Entity = {
              id: int
            }

            type User extends Entity = {
              name: string
            }

            type Admin extends User = {
              level: int
            }

            let root(): int = "oops"
        "#;

        let result = analyze_str(source, file_name);

        assert!(
            result.lowered_module.is_some(),
            "Expected lowered module to be preserved"
        );

        let lowering = result
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.code() == Some("lowering-error"))
            .expect("Expected lowering diagnostic");
        let return_type = result
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.code() == Some("return-type-mismatch"))
            .expect("Expected return type diagnostic");

        assert_eq!(lowering.labels()[0].file, file_name);
        assert_eq!(return_type.labels()[0].file, file_name);
    }

    #[test]
    fn test_check_str_simple() {
        let source = "let x = 42";
        let result = check_str(source, "test.nx");

        // Parse should succeed even though we don't have full lowering yet
        assert!(result.lowered_module.is_some());
    }

    #[test]
    fn test_check_str_with_error() {
        // Invalid syntax
        let source = "let x = ";
        let result = check_str(source, "test.nx");

        // Should have parse errors
        assert!(!result.diagnostics.is_empty());
    }

    #[test]
    fn test_type_check_result_is_ok() {
        let source = "let x = 42";
        let _result = check_str(source, "test.nx");

        // Should succeed (or have warnings, not errors)
        // Note: May have errors if lowering isn't complete
    }

    #[test]
    fn test_session_creation() {
        let session = TypeCheckSession::new();
        assert!(session.is_empty());
        assert_eq!(session.len(), 0);
    }

    #[test]
    fn test_session_add_file() {
        let mut session = TypeCheckSession::new();
        session.add_file("file1.nx", "let x = 42");
        session.add_file("file2.nx", "let y = 10");

        assert_eq!(session.len(), 2);
        assert!(!session.is_empty());
    }

    #[test]
    fn test_session_check_file() {
        let mut session = TypeCheckSession::new();
        session.add_file("test.nx", "let x = 42");

        let result = session.check_file("test.nx");
        assert!(result.is_some());
    }

    #[test]
    fn test_session_check_all() {
        let mut session = TypeCheckSession::new();
        session.add_file("file1.nx", "let x = 42");
        session.add_file("file2.nx", "let y = 10");

        let results = session.check_all();
        assert_eq!(results.len(), 2);
    }

    #[test]
    fn test_session_diagnostics() {
        let mut session = TypeCheckSession::new();
        session.add_file("file1.nx", "let x = 42");
        session.add_file("file2.nx", "let y = "); // Parse error

        let diagnostics = session.diagnostics();
        // Should have at least one diagnostic from the parse error
        assert!(!diagnostics.is_empty());
    }

    #[test]
    fn test_scalar_brace_return_satisfies_sequence_annotation() {
        let source = r#"
            let wrap(): int+ = { 1 }
        "#;
        let result = check_str(source, "coerce-return.nx");

        assert!(
            result.errors().is_empty(),
            "Expected no diagnostics, got {:?}",
            result.diagnostics
        );
    }

    #[test]
    fn test_multi_value_brace_return_rejected_for_scalar_annotation() {
        let source = r#"
            let fail(): int = { 1 2 }
        "#;
        let result = check_str(source, "reject-return.nx");

        assert!(
            result
                .diagnostics
                .iter()
                .any(|diag| diag.code() == Some("return-type-mismatch")),
            "Expected return type mismatch diagnostic, got {:?}",
            result.diagnostics
        );
    }

    #[test]
    fn test_unannotated_multi_value_element_brace_falls_back_to_object_sequence() {
        let source = r#"
            let root() = { <A /> <B /> }
        "#;
        let result = check_str(source, "object-fallback.nx");
        let module = result
            .lowered_module
            .as_ref()
            .expect("Expected lowered module");
        let root = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Function(func) if func.name.as_str() == "root" => Some(func),
                _ => None,
            })
            .expect("Expected root function");

        let root_ty = result
            .type_of(root.body)
            .expect("Expected inferred body type")
            .clone();
        assert_eq!(root_ty, Type::one_or_more(Type::named("object")));

        let func_ty = result
            .type_env
            .lookup(&Name::new("root"))
            .expect("Expected root function type");
        match func_ty {
            Type::Function { ret, .. } => {
                assert_eq!(**ret, Type::one_or_more(Type::named("object")))
            }
            other => panic!("Expected function type, got {:?}", other),
        }
    }

    #[test]
    fn test_unannotated_multi_value_literal_brace_infers_int_sequence() {
        let source = r#"
            let root() = { 1 2 3 }
        "#;
        let result = check_str(source, "int-array.nx");
        let module = result
            .lowered_module
            .as_ref()
            .expect("Expected lowered module");
        let root = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Function(func) if func.name.as_str() == "root" => Some(func),
                _ => None,
            })
            .expect("Expected root function");

        let root_ty = result
            .type_of(root.body)
            .expect("Expected inferred body type")
            .clone();
        assert_eq!(root_ty, Type::one_or_more(Type::int()));
    }

    #[test]
    fn test_element_property_type_mismatch_reports_diagnostic() {
        let source = r#"
            let <Counter count:int />: int = { count }
            let root(): int = { <Counter count="hello" /> }
        "#;
        let result = check_str(source, "property-type-mismatch.nx");

        assert!(
            result
                .diagnostics
                .iter()
                .any(|diag| diag.code() == Some("property-type-mismatch")),
            "Expected property type mismatch diagnostic, got {:?}",
            result.diagnostics
        );
    }

    #[test]
    fn test_content_binding_conflict_reports_diagnostic() {
        let source = r#"
            let <Collect content items: object+ />: object+ = { items }
            let root(): object+ = { <Collect items={<span />}><div /></Collect> }
        "#;
        let result = check_str(source, "content-binding-conflict.nx");

        assert!(
            result
                .diagnostics
                .iter()
                .any(|diag| diag.code() == Some("content-binding-conflict")),
            "Expected content binding conflict diagnostic, got {:?}",
            result.diagnostics
        );
    }

    #[test]
    fn test_content_scalar_satisfies_sequence_annotation() {
        let source = r#"
            let <Collect content items: object+ />: object+ = { items }
            let root(): object+ = { <Collect><div /></Collect> }
        "#;
        let result = check_str(source, "content-coerce.nx");

        assert!(
            result.errors().is_empty(),
            "Expected no diagnostics, got {:?}",
            result.diagnostics
        );
    }

    #[test]
    fn test_text_body_satisfies_scalar_string_content_annotation() {
        let source = r#"
            type Label = { content text:string }
            let root(): Label = { <Label>label text</Label> }
        "#;
        let result = check_str(source, "content-text-scalar.nx");

        assert!(
            result.errors().is_empty(),
            "Expected no diagnostics, got {:?}",
            result.diagnostics
        );
    }

    #[test]
    fn test_scalar_value_child_satisfies_sequence_content_annotation() {
        let source = r#"
            let <Collect content items: int+ />: int+ = { items }
            let root(): int+ = { <Collect>{1}</Collect> }
        "#;
        let result = check_str(source, "content-scalar-value-list.nx");

        assert!(
            result.errors().is_empty(),
            "Expected no diagnostics, got {:?}",
            result.diagnostics
        );
    }

    #[test]
    fn test_missing_content_property_reports_diagnostic() {
        let source = r#"
            let <Collect items: object+ />: object+ = { items }
            let root(): object+ = { <Collect><div /></Collect> }
        "#;
        let result = check_str(source, "missing-content-property.nx");

        assert!(
            result
                .diagnostics
                .iter()
                .any(|diag| diag.code() == Some("missing-content-property")),
            "Expected missing content property diagnostic, got {:?}",
            result.diagnostics
        );
    }

    #[test]
    fn test_content_multi_value_rejected_for_scalar_annotation() {
        let source = r#"
            let <Single content item: Element />: Element = { item }
            let root(): Element = { <Single><div /><span /></Single> }
        "#;
        let result = check_str(source, "content-reject.nx");

        assert!(
            result
                .diagnostics
                .iter()
                .any(|diag| diag.code() == Some("content-type-mismatch")),
            "Expected content type mismatch diagnostic, got {:?}",
            result.diagnostics
        );
    }

    #[test]
    fn test_paren_function_markup_invocation_accepts_declared_content_param() {
        let source = r#"
            let Wrap(title:string, content body:Element) = <section>{body}</section>
            let root() = <Wrap title="Docs"><Badge /></Wrap>
        "#;
        let result = check_str(source, "paren-content-invocation.nx");

        assert!(
            result.errors().is_empty(),
            "Expected no diagnostics, got {:?}",
            result.diagnostics
        );
    }

    #[test]
    fn test_component_markup_invocation_requires_declared_content_prop() {
        let source = r#"
            component <Panel title:string /> = {
                <section>{title}</section>
            }
            let root() = <Panel title="Docs"><Badge /></Panel>
        "#;
        let result = check_str(source, "component-missing-content.nx");

        assert!(
            result
                .diagnostics
                .iter()
                .any(|diag| diag.code() == Some("missing-content-property")),
            "Expected missing content property diagnostic, got {:?}",
            result.diagnostics
        );
    }

    #[test]
    fn test_component_markup_invocation_accepts_declared_content_prop() {
        let source = r#"
            component <Panel title:string content body:Element /> = {
                <section>{body}</section>
            }
            let root() = <Panel title="Docs"><Badge /></Panel>
        "#;
        let result = check_str(source, "component-content.nx");

        assert!(
            result.errors().is_empty(),
            "Expected no diagnostics, got {:?}",
            result.diagnostics
        );
    }
}
