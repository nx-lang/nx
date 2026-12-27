use crate::builder::build_codegen_program;
use crate::formulas::{declaration_reads, environment_reading_values, Key, Reads};
use crate::ir::{module_identity, visit_declaration_expressions, visit_expression};
use crate::load_order::{load_order, values_without_load_order};
use crate::model::{
    CodegenComponent, CodegenComponentDescriptor, CodegenComponentField,
    CodegenComponentTargetKind, CodegenDeclaration, CodegenDeclarationKind, CodegenElement,
    CodegenEnvOverride, CodegenExpression, CodegenExpressionKind, CodegenModule,
    CodegenModuleProvenance, CodegenParam, CodegenProgram, CodegenProperty, CodegenRecordField,
    CodegenReference, CodegenStatement, CodegenTypeRef, CodegenUnionCase,
};
use crate::options::{
    CodegenError, CodegenOptions, CodegenOutput, CodegenTarget, GeneratedFile,
    GeneratedJsProgramModule, GeneratedJsProgramModuleComponentExport,
    GeneratedJsProgramModuleFunctionExport, JsProgramModuleOptions, NX_JS_RUNTIME_ABI,
};
use crate::runtime::runtime_helper_source;
use nx_diagnostics::{Diagnostic, Label};
use nx_hir::ast::{BinOp, Literal, Occurrence, TypeRef, UnOp};
use nx_hir::{is_update_record_name, DeclaringOrigin, UpdateIntrinsic};
use nx_program::{ProgramArtifact, ResolvedItemKind, RuntimeModuleId};
use nx_types::{Primitive, Type};
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const JS_PROGRAM_MODULE_MANIFEST_EXPORT_NAME: &str = "nxProgramModuleManifest";
/// What the runtime exports for TypeScript alone.
const RUNTIME_TYPES: &[&str] = &["NxEmpty", "NxResult", "NxValue"];
const JS_PROGRAM_MODULE_RESERVED_RUNTIME_NAMES: &[&str] = &[
    "NxEmpty",
    "NxResult",
    "NxValue",
    "nxApplyUpdate",
    "nxStandardColor",
    "nxStandardMath",
    "nxStandardMathNames",
    "nxStandardMathArities",
    "nxAssertRecord",
    "nxAnySchema",
    "nxArraySchema",
    "nxBooleanSchema",
    "nxChangedFields",
    "nxCheckConstraint",
    "nxCleared",
    "nxCoalesce",
    "nxComponentSchema",
    "nxDiagnosticsFromError",
    "nxDiffRecords",
    "nxDeclareComponents",
    "nxDiv",
    "nxElement",
    "nxBindings",
    "nxPatternMatches",
    "nxEmpty",
    "nxEntryProvides",
    "nxEnumSchema",
    "nxEnvironment",
    "nxEnvironmentDeclaration",
    "nxEnvRead",
    "nxEnvUpdate",
    "nxExists",
    "nxExternalComponentSchema",
    "nxField",
    "nxFloat32Schema",
    "nxForOne",
    "nxFormula",
    "nxContent",
    "nxHeld",
    "nxPlaceOutput",
    "nxRunIfContent",
    "nxSettle",
    "nxFloat32Text",
    "nxIntDiv",
    "nxItems",
    "nxMod",
    "nxMergeUpdates",
    "nxMissingField",
    "nxNamedRecordSchema",
    "nxNonEmptyArraySchema",
    "nxNormalizeValue",
    "nxNumberSchema",
    "nxOptional",
    "nxOptionalSchema",
    "nxProvide",
    "nxRejectUnknownFields",
    "nxRangeMap",
    "nxRecordSchema",
    "nxRuntimeError",
    "nxStep",
    "nxStringSchema",
    "nxUnionSchema",
    "nxValuesEqual",
    "nxValueThunk",
    "nxWithEnvironment",
];

/// Builds and emits executable files directly from a program artifact.
pub fn emit_program(
    artifact: &ProgramArtifact,
    options: &CodegenOptions,
) -> Result<CodegenOutput, CodegenError> {
    let program = build_codegen_program(artifact)?;
    emit_codegen_program(&program, options)
}

/// Emits executable files from an already-built codegen program.
pub fn emit_codegen_program(
    program: &CodegenProgram,
    options: &CodegenOptions,
) -> Result<CodegenOutput, CodegenError> {
    validate_source_codegen_program(program)?;

    let context = EmitContext::new(program, options.target);
    let mut files = Vec::new();
    files.push(GeneratedFile {
        relative_path: PathBuf::from(format!("nx-runtime.{}", options.target.extension())),
        content: runtime_helper_source(options.target),
    });

    for module in &program.modules {
        files.push(GeneratedFile {
            relative_path: PathBuf::from(context.module_file(module.id)),
            content: emit_module(program, module, &context, options.target),
        });
    }

    files.push(GeneratedFile {
        relative_path: PathBuf::from(format!("index.{}", options.target.extension())),
        content: emit_index(program, &context, options.target),
    });

    files.sort_by(|lhs, rhs| lhs.relative_path.cmp(&rhs.relative_path));
    Ok(CodegenOutput {
        files,
        warnings: Vec::new(),
        diagnostics: Vec::new(),
    })
}

/// Builds and emits a host-neutral JavaScript program module directly from a program artifact.
pub fn emit_js_program_module(
    artifact: &ProgramArtifact,
    options: &JsProgramModuleOptions,
) -> Result<GeneratedJsProgramModule, CodegenError> {
    let program = build_codegen_program(artifact)?;
    emit_codegen_js_program_module(&program, options)
}

/// Emits a host-neutral JavaScript program module from an already-built codegen program.
pub fn emit_codegen_js_program_module(
    program: &CodegenProgram,
    options: &JsProgramModuleOptions,
) -> Result<GeneratedJsProgramModule, CodegenError> {
    validate_source_codegen_program(program)?;

    let context = EmitContext::new_js_program_module(program);
    let source_text = emit_js_program_module_source(program, &context, options);

    Ok(GeneratedJsProgramModule {
        source_text,
        logical_module_name: options.logical_module_name.clone(),
        runtime_import_specifier: options.runtime_import_specifier.clone(),
        runtime_abi: NX_JS_RUNTIME_ABI.to_string(),
        program_fingerprint: program.fingerprint,
        function_exports: collect_js_program_module_function_exports(program, &context),
        component_exports: collect_js_program_module_component_exports(program, &context),
    })
}

fn validate_source_codegen_program(program: &CodegenProgram) -> Result<(), CodegenError> {
    let mut diagnostics = Vec::new();
    for module in &program.modules {
        for declaration in &module.declarations {
            collect_source_codegen_diagnostics(module, declaration, &mut diagnostics);
        }
        for provide in &module.provides {
            collect_expression_source_codegen_diagnostics(module, &provide.value, &mut diagnostics);
        }
    }

    if diagnostics.is_empty() {
        Ok(())
    } else {
        Err(CodegenError::new(diagnostics))
    }
}

fn collect_source_codegen_diagnostics(
    module: &CodegenModule,
    declaration: &CodegenDeclaration,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match &declaration.kind {
        CodegenDeclarationKind::Function { params, body, .. } => {
            for default in params.iter().filter_map(|param| param.default.as_ref()) {
                collect_expression_source_codegen_diagnostics(module, default, diagnostics);
            }
            collect_expression_source_codegen_diagnostics(module, body, diagnostics);
        }
        CodegenDeclarationKind::Value { value, .. } => {
            collect_expression_source_codegen_diagnostics(module, value, diagnostics);
        }
        CodegenDeclarationKind::Record { fields, .. } => {
            collect_record_field_source_codegen_diagnostics(module, fields, diagnostics);
        }
        CodegenDeclarationKind::Component(component) => {
            collect_component_field_source_codegen_diagnostics(
                module,
                &component.props,
                diagnostics,
            );
            collect_component_field_source_codegen_diagnostics(
                module,
                &component.state,
                diagnostics,
            );
            if let Some(body) = component.body.as_ref() {
                collect_expression_source_codegen_diagnostics(module, body, diagnostics);
            }
        }
        CodegenDeclarationKind::Union { cases, .. } => {
            for case in cases {
                collect_record_field_source_codegen_diagnostics(module, &case.fields, diagnostics);
            }
        }
        CodegenDeclarationKind::Environment { default, .. } => {
            collect_expression_source_codegen_diagnostics(module, default, diagnostics);
        }
        CodegenDeclarationKind::TypeAlias { .. } | CodegenDeclarationKind::Unsupported(_) => {}
    }
}

fn collect_component_field_source_codegen_diagnostics(
    module: &CodegenModule,
    fields: &[CodegenComponentField],
    diagnostics: &mut Vec<Diagnostic>,
) {
    for field in fields {
        if let Some(default) = field.default.as_ref() {
            collect_expression_source_codegen_diagnostics(module, default, diagnostics);
        }
    }
}

fn collect_record_field_source_codegen_diagnostics(
    module: &CodegenModule,
    fields: &[CodegenRecordField],
    diagnostics: &mut Vec<Diagnostic>,
) {
    for field in fields {
        if let Some(default) = field.default.as_ref() {
            collect_expression_source_codegen_diagnostics(module, default, diagnostics);
        }
    }
}

fn collect_expression_source_codegen_diagnostics(
    module: &CodegenModule,
    expression: &CodegenExpression,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match &expression.kind {
        CodegenExpressionKind::EnvRead { .. } => {}
        CodegenExpressionKind::Provide { overrides, body } => {
            for entry in overrides {
                collect_expression_source_codegen_diagnostics(module, &entry.value, diagnostics);
            }
            collect_expression_source_codegen_diagnostics(module, body, diagnostics);
        }
        CodegenExpressionKind::EnvUpdate { base, overrides } => {
            if let Some(base) = base {
                collect_expression_source_codegen_diagnostics(module, base, diagnostics);
            }
            for entry in overrides {
                collect_expression_source_codegen_diagnostics(module, &entry.value, diagnostics);
            }
        }
        // A handler is an unevaluated body a host dispatches later; these targets have no
        // instance to dispatch against, so the binding is refused before anything is emitted.
        CodegenExpressionKind::ActionHandler(_) => {
            diagnostics.push(source_codegen_unsupported_diagnostic(
                module,
                expression.span,
                "action-handler codegen is not supported by this non-reactive executable target",
            ));
        }
        CodegenExpressionKind::Match {
            scrutinee,
            arms,
            else_branch,
        } => {
            // A match whose arms all test union cases is emitted as case comparisons; other
            // patterns (records, `{}`, intervals) are not supported yet.
            let union_cases_only = arms.iter().all(|arm| {
                arm.patterns
                    .iter()
                    .all(|pattern| matches!(&pattern.kind, CodegenExpressionKind::UnionCase { .. }))
            });
            if !union_cases_only
                && !arms.iter().all(|arm| {
                    matches!(&arm.body.kind,
                    CodegenExpressionKind::Element(element) if element.tag == "$bindings")
                })
            {
                diagnostics.push(source_codegen_unsupported_diagnostic(
                    module,
                    expression.span,
                    "match expressions on patterns other than union cases are not supported by executable source codegen yet",
                ));
            }
            collect_expression_source_codegen_diagnostics(module, scrutinee, diagnostics);
            for arm in arms {
                for pattern in &arm.patterns {
                    collect_expression_source_codegen_diagnostics(module, pattern, diagnostics);
                }
                collect_expression_source_codegen_diagnostics(module, &arm.body, diagnostics);
            }
            if let Some(otherwise) = else_branch {
                collect_expression_source_codegen_diagnostics(module, otherwise, diagnostics);
            }
        }
        CodegenExpressionKind::NamedCall { callee, args } => {
            if !matches!(&callee.kind, CodegenExpressionKind::Identifier { reference: Some(reference), .. }
                if reference.kind == ResolvedItemKind::Function)
            {
                diagnostics.push(source_codegen_unsupported_diagnostic(module, expression.span,
                    "calls of function-typed values are not supported by executable source codegen yet"));
            }
            collect_expression_source_codegen_diagnostics(module, callee, diagnostics);
            for arg in args {
                collect_expression_source_codegen_diagnostics(module, &arg.value, diagnostics);
            }
        }
        CodegenExpressionKind::Binary { lhs, rhs, .. }
        | CodegenExpressionKind::Concat { lhs, rhs } => {
            collect_expression_source_codegen_diagnostics(module, lhs, diagnostics);
            collect_expression_source_codegen_diagnostics(module, rhs, diagnostics);
        }
        CodegenExpressionKind::Unary { expr, .. }
        | CodegenExpressionKind::ToText { expr, .. }
        | CodegenExpressionKind::ConstraintCheck { operand: expr, .. } => {
            collect_expression_source_codegen_diagnostics(module, expr, diagnostics);
        }
        CodegenExpressionKind::Call { callee, args } => {
            collect_expression_source_codegen_diagnostics(module, callee, diagnostics);
            for arg in args.iter().flatten() {
                collect_expression_source_codegen_diagnostics(module, arg, diagnostics);
            }
        }
        CodegenExpressionKind::IntrinsicCall { args, .. }
        | CodegenExpressionKind::StandardColor { args, .. }
        | CodegenExpressionKind::StandardMath { args, .. } => {
            for arg in args {
                collect_expression_source_codegen_diagnostics(module, arg, diagnostics);
            }
        }
        CodegenExpressionKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            collect_expression_source_codegen_diagnostics(module, condition, diagnostics);
            collect_expression_source_codegen_diagnostics(module, then_branch, diagnostics);
            if let Some(else_branch) = else_branch {
                collect_expression_source_codegen_diagnostics(module, else_branch, diagnostics);
            }
        }
        CodegenExpressionKind::Let { value, body, .. } => {
            collect_expression_source_codegen_diagnostics(module, value, diagnostics);
            collect_expression_source_codegen_diagnostics(module, body, diagnostics);
        }
        CodegenExpressionKind::Block {
            statements,
            expression,
        } => {
            for statement in statements {
                match statement {
                    CodegenStatement::Let { init, .. } => {
                        collect_expression_source_codegen_diagnostics(module, init, diagnostics);
                    }
                    CodegenStatement::Expr(expr) => {
                        collect_expression_source_codegen_diagnostics(module, expr, diagnostics);
                    }
                }
            }
            if let Some(expression) = expression {
                collect_expression_source_codegen_diagnostics(module, expression, diagnostics);
            }
        }
        CodegenExpressionKind::Array(elements) => {
            for element in elements {
                collect_expression_source_codegen_diagnostics(module, element, diagnostics);
            }
        }
        CodegenExpressionKind::For {
            iterable,
            body,
            key,
            ..
        } => {
            collect_expression_source_codegen_diagnostics(module, iterable, diagnostics);
            collect_expression_source_codegen_diagnostics(module, body, diagnostics);
            if let Some(key) = key {
                collect_expression_source_codegen_diagnostics(module, key, diagnostics);
            }
        }
        CodegenExpressionKind::Index { base, index } => {
            collect_expression_source_codegen_diagnostics(module, base, diagnostics);
            collect_expression_source_codegen_diagnostics(module, index, diagnostics);
        }
        CodegenExpressionKind::Member { base, .. }
        | CodegenExpressionKind::OptionalMember { base, .. } => {
            collect_expression_source_codegen_diagnostics(module, base, diagnostics);
        }
        CodegenExpressionKind::Exists { operand } => {
            collect_expression_source_codegen_diagnostics(module, operand, diagnostics);
        }
        CodegenExpressionKind::Coalesce { lhs, rhs } => {
            collect_expression_source_codegen_diagnostics(module, lhs, diagnostics);
            collect_expression_source_codegen_diagnostics(module, rhs, diagnostics);
        }
        CodegenExpressionKind::UnionCase {
            fields,
            properties,
            content,
            ..
        } => {
            collect_record_field_source_codegen_diagnostics(module, fields, diagnostics);
            for property in properties {
                collect_expression_source_codegen_diagnostics(module, &property.value, diagnostics);
            }
            for item in content {
                collect_expression_source_codegen_diagnostics(module, item, diagnostics);
            }
        }
        CodegenExpressionKind::Record {
            fields,
            properties,
            content,
            ..
        } => {
            collect_record_field_source_codegen_diagnostics(module, fields, diagnostics);
            for property in properties {
                collect_expression_source_codegen_diagnostics(module, &property.value, diagnostics);
            }
            for item in content {
                collect_expression_source_codegen_diagnostics(module, item, diagnostics);
            }
        }
        CodegenExpressionKind::ComponentDescriptor(descriptor) => {
            for property in &descriptor.properties {
                collect_expression_source_codegen_diagnostics(module, &property.value, diagnostics);
            }
            for item in &descriptor.content {
                collect_expression_source_codegen_diagnostics(module, item, diagnostics);
            }
        }
        CodegenExpressionKind::Element(element) => {
            for property in &element.properties {
                collect_expression_source_codegen_diagnostics(module, &property.value, diagnostics);
            }
            for item in &element.content {
                collect_expression_source_codegen_diagnostics(module, item, diagnostics);
            }
        }
        // Only a match holds one, and a match is refused above.
        CodegenExpressionKind::Literal(_)
        | CodegenExpressionKind::Identifier { .. }
        | CodegenExpressionKind::IntervalPattern { .. }
        | CodegenExpressionKind::Unsupported(_) => {}
    }
}

fn source_codegen_unsupported_diagnostic(
    module: &CodegenModule,
    span: nx_diagnostics::TextSpan,
    message: impl Into<String>,
) -> Diagnostic {
    Diagnostic::error("codegen-unsupported-construct")
        .with_message(message)
        .with_label(Label::primary(module_diagnostic_identity(module), span))
        .build()
}

fn module_diagnostic_identity(module: &CodegenModule) -> String {
    match &module.provenance {
        CodegenModuleProvenance::SourceProvider { identity } => identity.clone(),
        CodegenModuleProvenance::Library { module_path, .. } => module_path.display().to_string(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EmitMode {
    Files,
    JsProgramModule,
}

#[derive(Debug, Clone, Copy)]
enum ExportPolicy<'a> {
    All,
    Names(&'a FxHashSet<String>),
}

impl ExportPolicy<'_> {
    fn should_export(self, name: &str) -> bool {
        match self {
            Self::All => true,
            Self::Names(names) => names.contains(name),
        }
    }

    fn prefix(self, name: &str) -> &'static str {
        if self.should_export(name) {
            "export "
        } else {
            ""
        }
    }
}

struct EmitContext {
    mode: EmitMode,
    target: CodegenTarget,
    module_files: FxHashMap<RuntimeModuleId, String>,
    modules: FxHashMap<RuntimeModuleId, CodegenModule>,
    /// The program's type declarations by where they are declared, which is how a checked type
    /// names one.
    declared_types: DeclaredTypes,
    declaration_names: FxHashMap<ReferenceKey, String>,
    component_names: FxHashMap<ReferenceKey, ComponentGeneratedNames>,
    schema_declarations: FxHashMap<ReferenceKey, SchemaDeclaration>,
    import_aliases: FxHashMap<ReferenceKey, String>,
    /// The records and unions that extend an abstract base. TypeScript declares each as an
    /// interface extending its base, and pins each literal of one to its own type.
    extending: FxHashSet<ReferenceKey>,
    /// What each declaration reads, which orders the values of a generated module.
    reads: FxHashMap<Key, Reads>,
    /// The top-level values computed at each read: those that read the environment, which are
    /// computed in the environment of the read as the IR runtimes do, and those that can't be
    /// computed when their module loads. Each is emitted as a function of no arguments and every
    /// reference to it as a call.
    values_computed_at_read: FxHashSet<ReferenceKey>,
    /// Those of them whose type admits the empty value.
    optional_values_computed_at_read: FxHashSet<ReferenceKey>,
    /// The records that others extend: abstract ones, and the props of an abstract component.
    extended: FxHashSet<ReferenceKey>,
    /// What the program declares, for telling markup types from data, when the program holds a
    /// markup formula; `None` otherwise, so a program without one is emitted as it was before.
    markup_types: Option<crate::formulas::Declared>,
}

/// Each type declaration of a program, by where it is declared.
type DeclaredTypes = FxHashMap<DeclaringOrigin, CodegenReference>;

fn declared_types(program: &CodegenProgram) -> DeclaredTypes {
    program
        .modules
        .iter()
        .flat_map(|module| {
            module
                .declarations
                .iter()
                .map(|declaration| &declaration.reference)
                .filter(|reference| is_type_reference_kind(reference.kind))
                .map(|reference| {
                    let origin =
                        DeclaringOrigin::new(&module.prepared_identity, reference.definition_id);
                    (origin, reference.clone())
                })
        })
        .collect()
}

impl EmitContext {
    /// The type of an object that fragments put properties in, whose keys TypeScript can't know.
    fn bag_annotation(&self) -> &'static str {
        if self.target.is_typescript() {
            ": Record<string, any>"
        } else {
            ""
        }
    }

    fn new(program: &CodegenProgram, target: CodegenTarget) -> Self {
        Self::with_mode(program, target, EmitMode::Files)
    }

    fn new_js_program_module(program: &CodegenProgram) -> Self {
        Self::with_mode(
            program,
            CodegenTarget::JavaScript,
            EmitMode::JsProgramModule,
        )
    }

    fn with_mode(program: &CodegenProgram, target: CodegenTarget, mode: EmitMode) -> Self {
        let mut module_files = FxHashMap::default();
        let mut used_files = FxHashSet::default();
        for module in &program.modules {
            let stem = module_file_stem(module);
            let mut file_name = format!("{}.{}", stem, target.extension());
            let mut disambiguator = 2;
            while !used_files.insert(file_name.clone()) {
                file_name = format!("{}_{}.{}", stem, disambiguator, target.extension());
                disambiguator += 1;
            }
            module_files.insert(module.id, file_name);
        }

        let modules = program
            .modules
            .iter()
            .map(|module| (module.id, module.clone()))
            .collect::<FxHashMap<_, _>>();

        let mut declaration_names = FxHashMap::default();
        let mut component_names = FxHashMap::default();
        let mut schema_declarations = FxHashMap::default();
        let mut global_used_names = FxHashSet::default();
        if mode == EmitMode::JsProgramModule {
            reserve_js_program_module_names(&mut global_used_names);
        }
        for module in &program.modules {
            let mut module_used_names = FxHashSet::default();
            let used_names = match mode {
                EmitMode::Files => &mut module_used_names,
                EmitMode::JsProgramModule => &mut global_used_names,
            };
            for declaration in &module.declarations {
                let name =
                    unique_identifier(safe_identifier(&declaration.reference.name), used_names);
                declaration_names.insert(ReferenceKey::new(&declaration.reference), name);
                if let CodegenDeclarationKind::Component(component) = &declaration.kind {
                    let generated_names = ComponentGeneratedNames::new(
                        declaration_names
                            .get(&ReferenceKey::new(&declaration.reference))
                            .expect("component declaration name should be planned"),
                        component,
                        used_names,
                    );
                    component_names
                        .insert(ReferenceKey::new(&declaration.reference), generated_names);
                }
                if let Some(schema) = SchemaDeclaration::from_declaration(declaration) {
                    schema_declarations.insert(ReferenceKey::new(&declaration.reference), schema);
                }
            }
        }

        let extending = program
            .modules
            .iter()
            .flat_map(|module| &module.declarations)
            .filter(|declaration| nearest_base(declaration).is_some())
            .map(|declaration| ReferenceKey::new(&declaration.reference))
            .collect::<FxHashSet<_>>();
        let extended = program
            .modules
            .iter()
            .flat_map(|module| &module.declarations)
            .filter_map(nearest_base)
            .map(ReferenceKey::new)
            .collect();

        let declared_types = declared_types(program);
        let mut import_aliases = FxHashMap::default();
        if mode == EmitMode::Files {
            for module in &program.modules {
                let references =
                    collect_module_import_references(module, target, &extending, &declared_types);
                for reference in references {
                    import_aliases
                        .entry(ReferenceKey::new(&reference))
                        .or_insert_with(|| {
                            format!(
                                "{}_{}",
                                module_prefix(reference.module_id),
                                safe_identifier(&reference.name)
                            )
                        });
                }
            }
        }

        let reads = declaration_reads(&program.modules);
        let values_computed_at_read = environment_reading_values(&program.modules, &reads)
            .into_iter()
            .chain(values_without_load_order(&program.modules, &reads))
            .map(|(module_id, definition_index)| ReferenceKey {
                module_id,
                definition_index,
            })
            .collect::<FxHashSet<_>>();
        let optional_values_computed_at_read = program
            .modules
            .iter()
            .flat_map(|module| &module.declarations)
            .filter(|declaration| {
                matches!(&declaration.kind, CodegenDeclarationKind::Value { ty: Some(ty), .. }
                    if ty.admits_zero())
            })
            .map(|declaration| ReferenceKey::new(&declaration.reference))
            .filter(|key| values_computed_at_read.contains(key))
            .collect();

        Self {
            mode,
            target,
            module_files,
            modules,
            declared_types,
            declaration_names,
            component_names,
            schema_declarations,
            import_aliases,
            extending,
            reads,
            values_computed_at_read,
            optional_values_computed_at_read,
            extended,
            markup_types: crate::formulas::has_markup_formulas(&program.modules)
                .then(|| crate::formulas::Declared::new(&program.modules)),
        }
    }

    /// Whether an operand of `ty` may be a markup formula an operation must run first.
    fn may_be_content(&self, ty: Option<&Type>) -> bool {
        self.markup_types
            .as_ref()
            .is_some_and(|declared| declared.may_be_markup(ty))
    }

    /// Whether an operand of `ty` may hold a markup formula an equality must run first.
    fn may_hold_content(&self, ty: Option<&Type>) -> bool {
        self.markup_types
            .as_ref()
            .is_some_and(|declared| declared.may_hold_markup(ty))
    }

    /// Whether a value of the declared `ty` may hold a markup formula.
    fn type_ref_may_hold_content(&self, ty: &CodegenTypeRef) -> bool {
        self.markup_types
            .as_ref()
            .is_some_and(|declared| declared.type_ref_may_hold_markup(ty))
    }

    fn module(&self, module_id: RuntimeModuleId) -> Option<&CodegenModule> {
        self.modules.get(&module_id)
    }

    fn module_file(&self, module_id: RuntimeModuleId) -> &str {
        self.module_files
            .get(&module_id)
            .map(String::as_str)
            .expect("module should have an output file")
    }

    /// Whether `reference` names a top-level value generated as a function computed at each read.
    fn is_computed_at_read(&self, reference: &CodegenReference) -> bool {
        reference.kind == ResolvedItemKind::Value
            && self
                .values_computed_at_read
                .contains(&ReferenceKey::new(reference))
    }

    /// Whether `ty` is a record or a union's case that may leave out its field `name`.
    fn has_optional_field(
        &self,
        current_module_id: RuntimeModuleId,
        ty: Option<&Type>,
        name: &str,
    ) -> bool {
        let (declared, origin, case) = match ty.map(Type::item) {
            Some(Type::Named(named)) => (named.name.as_str(), named.origin(), None),
            Some(Type::UnionCase(case)) => {
                (case.union.as_str(), case.origin(), Some(case.case.as_str()))
            }
            _ => return false,
        };
        let Some(reference) = self.declared_type(current_module_id, declared, origin) else {
            return false;
        };
        let declaration = self.schema_declarations.get(&ReferenceKey::new(&reference));
        let fields = match declaration.map(|declaration| &declaration.kind) {
            Some(SchemaDeclarationKind::Record { fields }) => fields,
            Some(SchemaDeclarationKind::Union { cases }) => {
                let Some(case) = cases.iter().find(|found| case == Some(found.name.as_str()))
                else {
                    return false;
                };
                &case.fields
            }
            _ => return false,
        };
        let field = fields.iter().find(|field| field.name == name);
        // An update record may leave out any field.
        field.is_some_and(|field| field.optional || is_update_record_name(&reference.name))
    }

    fn reference_name(
        &self,
        current_module_id: RuntimeModuleId,
        reference: &CodegenReference,
    ) -> String {
        if reference.module_id == current_module_id || self.mode == EmitMode::JsProgramModule {
            self.declaration_name(reference)
        } else {
            self.import_aliases
                .get(&ReferenceKey::new(reference))
                .cloned()
                .unwrap_or_else(|| {
                    format!(
                        "{}_{}",
                        module_prefix(reference.module_id),
                        safe_identifier(&reference.name)
                    )
                })
        }
    }

    /// The TypeScript type a literal of the record `reference`, or of its union case `case`, is
    /// pinned to: its own type, when it extends an abstract base.
    ///
    /// <para>TypeScript checks a fresh object literal for properties the site's type does not
    /// declare, so a literal passed straight to a base-typed parameter would be refused for the
    /// fields the base lacks. `literal satisfies T as T` checks the literal against its own type
    /// and then hands on a value that is not fresh.</para>
    fn literal_pin(
        &self,
        current_module_id: RuntimeModuleId,
        reference: &CodegenReference,
        case: Option<&str>,
    ) -> Option<String> {
        if !self.target.is_typescript() || !self.extending.contains(&ReferenceKey::new(reference)) {
            return None;
        }
        Some(match case {
            None => self.reference_name(current_module_id, reference),
            Some(case) => self.union_case_type(current_module_id, reference, case),
        })
    }

    fn declaration_name(&self, reference: &CodegenReference) -> String {
        self.declaration_names
            .get(&ReferenceKey::new(reference))
            .cloned()
            .unwrap_or_else(|| safe_identifier(&reference.name))
    }

    fn component_names(&self, reference: &CodegenReference) -> &ComponentGeneratedNames {
        self.component_names
            .get(&ReferenceKey::new(reference))
            .expect("component should have generated names")
    }

    fn component(&self, reference: &CodegenReference) -> Option<&CodegenComponent> {
        self.module(reference.module_id)?
            .declarations
            .iter()
            .find(|declaration| {
                ReferenceKey::new(&declaration.reference) == ReferenceKey::new(reference)
            })
            .and_then(|declaration| match &declaration.kind {
                CodegenDeclarationKind::Component(component) => Some(component),
                _ => None,
            })
    }

    /// The type parameters of the record `reference` names, in declaration order.
    fn record_type_params(&self, reference: &CodegenReference) -> Vec<String> {
        self.module(reference.module_id)
            .and_then(|module| {
                module.declarations.iter().find(|declaration| {
                    ReferenceKey::new(&declaration.reference) == ReferenceKey::new(reference)
                })
            })
            .and_then(|declaration| match &declaration.kind {
                CodegenDeclarationKind::Record { type_params, .. } => Some(type_params.clone()),
                _ => None,
            })
            .unwrap_or_default()
    }

    fn type_reference(
        &self,
        current_module_id: RuntimeModuleId,
        name: &str,
    ) -> Option<CodegenReference> {
        let module = self.module(current_module_id)?;
        module
            .imports
            .iter()
            .find(|reference| reference.name == name && is_type_reference_kind(reference.kind))
            .cloned()
            .or_else(|| {
                module
                    .declarations
                    .iter()
                    .find(|declaration| {
                        declaration.reference.name == name
                            && is_type_reference_kind(declaration.reference.kind)
                    })
                    .map(|declaration| declaration.reference.clone())
            })
    }

    /// The declaration a checked type names: the one at its origin, or without one, whatever its
    /// name reaches in the current module.
    fn declared_type(
        &self,
        current_module_id: RuntimeModuleId,
        name: &str,
        origin: Option<&DeclaringOrigin>,
    ) -> Option<CodegenReference> {
        origin
            .and_then(|origin| self.declared_types.get(origin))
            .cloned()
            .or_else(|| self.type_reference(current_module_id, name))
    }

    /// The type of one case of a union that has a record type. A case of another module's union
    /// is named through the union, which is what that module's import brings in.
    fn union_case_type(
        &self,
        current_module_id: RuntimeModuleId,
        reference: &CodegenReference,
        case: &str,
    ) -> String {
        let name = self.reference_name(current_module_id, reference);
        if reference.module_id == current_module_id {
            return union_case_type_name(&name, case);
        }
        format!(
            "Extract<{}, {{ readonly $type: {} }}>",
            name,
            js_string(&format!("{}.{}", reference.name, case))
        )
    }

    /// The `$type` entry of an object literal NX constructs. TypeScript keeps it the literal type
    /// only where the object is contextually typed, which an item of a conditional or of a
    /// flattened list is not, so there it is written `as const`.
    fn type_tag_entry(&self, type_name: &str) -> String {
        if self.target.is_typescript() {
            format!("$type: {} as const", js_string(type_name))
        } else {
            format!("$type: {}", js_string(type_name))
        }
    }

    /// Whether code in `current_module_id` can name the schema of the component `reference`
    /// names: always within one program module, and otherwise where the module imports it.
    fn can_reach_component_schema(
        &self,
        current_module_id: RuntimeModuleId,
        reference: &CodegenReference,
    ) -> bool {
        self.mode == EmitMode::JsProgramModule
            || self.module(current_module_id).is_some_and(|module| {
                module
                    .imports
                    .iter()
                    .any(|import| ReferenceKey::new(import) == ReferenceKey::new(reference))
            })
    }

    fn generated_component_name(
        &self,
        current_module_id: RuntimeModuleId,
        reference: &CodegenReference,
        role: ComponentNameRole,
    ) -> String {
        let exported_name = self.component_names(reference).name(role);
        if reference.module_id == current_module_id || self.mode == EmitMode::JsProgramModule {
            exported_name.to_string()
        } else {
            format!("{}_{}", module_prefix(reference.module_id), exported_name)
        }
    }
}

fn reserve_js_program_module_names(used_names: &mut FxHashSet<String>) {
    used_names.insert(JS_PROGRAM_MODULE_MANIFEST_EXPORT_NAME.to_string());
    for name in JS_PROGRAM_MODULE_RESERVED_RUNTIME_NAMES {
        used_names.insert((*name).to_string());
    }
}

#[derive(Debug, Clone)]
struct ComponentGeneratedNames {
    props_type: String,
    resolved_props_type: String,
    element_type: Option<String>,
    state_type: Option<String>,
    schema_value: String,
    resolve_props_function: String,
    initial_state_function: Option<String>,
    render_function: Option<String>,
}

impl ComponentGeneratedNames {
    fn new(
        component_name: &str,
        component: &CodegenComponent,
        used_names: &mut FxHashSet<String>,
    ) -> Self {
        let props_type = unique_identifier(format!("{}Props", component_name), used_names);
        let resolved_props_type =
            unique_identifier(format!("{}ResolvedProps", component_name), used_names);
        let element_type = (!component.is_abstract)
            .then(|| unique_identifier(format!("{}Element", component_name), used_names));
        let state_type = (!component.state.is_empty())
            .then(|| unique_identifier(format!("{}State", component_name), used_names));
        let schema_value = unique_identifier(format!("{}Schema", component_name), used_names);
        let resolve_props_function =
            unique_identifier(format!("resolve{}Props", component_name), used_names);
        let initial_state_function = (!component.state.is_empty())
            .then(|| unique_identifier(format!("initial{}State", component_name), used_names));
        let render_function = (!component.is_external && !component.is_abstract)
            .then(|| unique_identifier(format!("render{}", component_name), used_names));

        Self {
            props_type,
            resolved_props_type,
            element_type,
            state_type,
            schema_value,
            resolve_props_function,
            initial_state_function,
            render_function,
        }
    }

    fn name(&self, role: ComponentNameRole) -> &str {
        match role {
            ComponentNameRole::Props => &self.props_type,
            ComponentNameRole::ResolvedProps => &self.resolved_props_type,
            ComponentNameRole::Element => self
                .element_type
                .as_deref()
                .expect("external component should have an element type"),
            ComponentNameRole::State => self
                .state_type
                .as_deref()
                .expect("stateful component should have a state type"),
            ComponentNameRole::Schema => &self.schema_value,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum ComponentNameRole {
    Props,
    ResolvedProps,
    Element,
    State,
    Schema,
}

#[derive(Debug, Clone)]
struct SchemaDeclaration {
    reference: CodegenReference,
    kind: SchemaDeclarationKind,
}

impl SchemaDeclaration {
    fn from_declaration(declaration: &CodegenDeclaration) -> Option<Self> {
        let kind = match &declaration.kind {
            CodegenDeclarationKind::Record { fields, .. } => SchemaDeclarationKind::Record {
                fields: fields.clone(),
            },
            CodegenDeclarationKind::Union { cases, .. } => SchemaDeclarationKind::Union {
                cases: cases.clone(),
            },
            CodegenDeclarationKind::Component(component) => SchemaDeclarationKind::Component {
                fields: component.props.clone(),
                is_abstract: component.is_abstract,
            },
            CodegenDeclarationKind::Function { .. }
            | CodegenDeclarationKind::Value { .. }
            | CodegenDeclarationKind::Environment { .. }
            | CodegenDeclarationKind::TypeAlias { .. }
            | CodegenDeclarationKind::Unsupported(_) => return None,
        };

        Some(Self {
            reference: declaration.reference.clone(),
            kind,
        })
    }
}

#[derive(Debug, Clone)]
enum SchemaDeclarationKind {
    Record {
        fields: Vec<CodegenRecordField>,
    },
    Union {
        cases: Vec<CodegenUnionCase>,
    },
    Component {
        fields: Vec<CodegenComponentField>,
        is_abstract: bool,
    },
}

fn emit_module(
    program: &CodegenProgram,
    module: &CodegenModule,
    context: &EmitContext,
    target: CodegenTarget,
) -> String {
    let mut out = String::new();
    out.push_str("// <auto-generated/>\n");
    out.push_str(&format!("// nx-fingerprint: {}\n", program.fingerprint));
    match &module.provenance {
        CodegenModuleProvenance::SourceProvider { identity } => {
            out.push_str(&format!("// nx-source: {}\n", identity));
        }
        CodegenModuleProvenance::Library { module_path, .. } => {
            out.push_str(&format!("// nx-source: {}\n", module_path.display()));
        }
    }
    out.push('\n');
    let mut runtime_helpers = collect_module_runtime_helpers(module, target);
    runtime_helpers.extend(module_environment_runtime_helpers(program, module, false));
    if module_has_value_thunks(module, context) {
        runtime_helpers.push("nxValueThunk");
    }
    // A program with markup formulas makes, runs and places them in any module.
    if context.markup_types.is_some() {
        runtime_helpers.push("nxContent");
        runtime_helpers.push("nxHeld");
        runtime_helpers.push("nxPlaceOutput");
        runtime_helpers.push("nxRunIfContent");
        runtime_helpers.push("nxSettle");
    }
    runtime_helpers.sort_unstable();
    runtime_helpers.dedup();
    if !runtime_helpers.is_empty() {
        out.push_str(&format!(
            "import {{ {} }} from \"./{}\";\n",
            runtime_helpers.join(", "),
            runtime_import_file(target)
        ));
    }

    let value_imports = collect_module_value_references(module);
    for reference in &value_imports {
        if reference.kind == ResolvedItemKind::Component
            && context
                .component(reference)
                .is_some_and(|component| component.is_abstract)
        {
            continue;
        }
        let alias = context.reference_name(module.id, reference);
        let source_file = context.module_file(reference.module_id);
        if reference.kind == ResolvedItemKind::Component
            && context
                .component(reference)
                .is_some_and(|component| !component.is_abstract)
        {
            out.push_str(&format!(
                "import {{ {} as {}, {} as {} }} from \"./{}\";\n",
                context.declaration_name(reference),
                alias,
                context
                    .component_names(reference)
                    .name(ComponentNameRole::Schema),
                context.generated_component_name(module.id, reference, ComponentNameRole::Schema),
                import_file(source_file, target)
            ));
        } else {
            out.push_str(&format!(
                "import {{ {} as {} }} from \"./{}\";\n",
                context.declaration_name(reference),
                alias,
                import_file(source_file, target)
            ));
        }
    }
    if target.is_typescript() {
        let value_keys = value_imports
            .iter()
            .map(ReferenceKey::new)
            .collect::<FxHashSet<_>>();
        for reference in
            collect_module_type_references(module, &context.extending, &context.declared_types)
        {
            if reference.kind == ResolvedItemKind::Component {
                let Some(component) = context.component(&reference) else {
                    continue;
                };
                if component.is_abstract || reference.module_id == module.id {
                    continue;
                }
                let alias = context.generated_component_name(
                    module.id,
                    &reference,
                    ComponentNameRole::Element,
                );
                let source_file = context.module_file(reference.module_id);
                out.push_str(&format!(
                    "import type {{ {} as {} }} from \"./{}\";\n",
                    context
                        .component_names(&reference)
                        .name(ComponentNameRole::Element),
                    alias,
                    import_file(source_file, target)
                ));
                continue;
            }
            if value_keys.contains(&ReferenceKey::new(&reference)) {
                continue;
            }
            let alias = context.reference_name(module.id, &reference);
            let source_file = context.module_file(reference.module_id);
            out.push_str(&format!(
                "import type {{ {} as {} }} from \"./{}\";\n",
                context.declaration_name(&reference),
                alias,
                import_file(source_file, target)
            ));
        }
    }
    out.push('\n');

    for declaration in load_order(module, &context.reads) {
        emit_declaration(
            module,
            declaration,
            context,
            target,
            ExportPolicy::All,
            &mut out,
        );
        out.push('\n');
    }
    emit_module_environment(program, &[module], module, context, &mut out);

    out
}

/// Whether a module of the program declares an environment value: only then does generated code
/// add `$env` to component descriptors and take the entry module's provides.
fn program_uses_environment(program: &CodegenProgram) -> bool {
    program.modules.iter().any(|module| {
        module.declarations.iter().any(|declaration| {
            matches!(declaration.kind, CodegenDeclarationKind::Environment { .. })
        })
    })
}

fn is_entry_module(program: &CodegenProgram, module: &CodegenModule) -> bool {
    module_identity(module) == program.entry_identity
}

/// The runtime helpers the statements `emit_module_environment` writes need: for `module`, or for
/// every module of the program when `all` is set.
fn module_environment_runtime_helpers(
    program: &CodegenProgram,
    module: &CodegenModule,
    all: bool,
) -> Vec<&'static str> {
    let mut helpers = FxHashSet::default();
    if !program_uses_environment(program) {
        return Vec::new();
    }
    let modules: Vec<&CodegenModule> = if all {
        program.modules.iter().collect()
    } else {
        vec![module]
    };
    if modules.iter().any(|module| {
        module
            .declarations
            .iter()
            .any(|declaration| matches!(declaration.kind, CodegenDeclarationKind::Component(_)))
    }) {
        helpers.insert("nxDeclareComponents");
    }
    for module in modules {
        if is_entry_module(program, module) && !module.provides.is_empty() {
            helpers.insert("nxEntryProvides");
            for provide in &module.provides {
                collect_expression_runtime_helpers(&provide.value, &mut helpers);
            }
        }
    }
    helpers.into_iter().collect()
}

/// The module-level statements environment values need: the names of the components of
/// `modules`, which a provide adds `$env` to the descriptors of, and the entry module's
/// top-level provides, each value evaluated at a read that reaches it.
fn emit_module_environment(
    program: &CodegenProgram,
    modules: &[&CodegenModule],
    current: &CodegenModule,
    context: &EmitContext,
    out: &mut String,
) {
    if !program_uses_environment(program) {
        return;
    }
    let components = modules
        .iter()
        .flat_map(|module| module.declarations.iter())
        // An external component's descriptor is the host's to interpret, like an intrinsic
        // element, so only an authored component takes `$env`.
        .filter(|declaration| {
            matches!(&declaration.kind, CodegenDeclarationKind::Component(component) if component.body.is_some())
        })
        .map(|declaration| js_string(&declaration.reference.name))
        .collect::<Vec<_>>();
    if !components.is_empty() {
        out.push_str(&format!(
            "nxDeclareComponents([{}]);\n",
            components.join(", ")
        ));
    }
    for module in modules {
        if !is_entry_module(program, module) || module.provides.is_empty() {
            continue;
        }
        let provides = module
            .provides
            .iter()
            .map(|provide| {
                format!(
                    "[{}, [{}], () => {}]",
                    provide
                        .target
                        .as_ref()
                        .map(|target| context.reference_name(current.id, target))
                        .unwrap_or_else(|| "null".to_string()),
                    provide
                        .path
                        .iter()
                        .map(|field| js_string(field))
                        .collect::<Vec<_>>()
                        .join(", "),
                    emit_expression(current.id, &provide.value, context)
                )
            })
            .collect::<Vec<_>>();
        out.push_str(&format!("nxEntryProvides([{}]);\n", provides.join(", ")));
    }
}

fn emit_js_program_module_source(
    program: &CodegenProgram,
    context: &EmitContext,
    options: &JsProgramModuleOptions,
) -> String {
    let mut out = String::new();
    out.push_str("// <auto-generated/>\n");
    out.push_str(&format!(
        "// nx-program-module: {}\n",
        options.logical_module_name
    ));
    out.push_str(&format!("// nx-fingerprint: {}\n", program.fingerprint));
    out.push_str(&format!("// nx-runtime-abi: {}\n\n", NX_JS_RUNTIME_ABI));

    let mut runtime_helpers = collect_js_program_module_runtime_helpers(program);
    if let Some(first) = program.modules.first() {
        runtime_helpers.extend(module_environment_runtime_helpers(program, first, true));
    }
    if program
        .modules
        .iter()
        .any(|module| module_has_value_thunks(module, context))
    {
        runtime_helpers.push("nxValueThunk");
    }
    if context.markup_types.is_some() {
        runtime_helpers.push("nxContent");
        runtime_helpers.push("nxHeld");
        runtime_helpers.push("nxPlaceOutput");
        runtime_helpers.push("nxRunIfContent");
        runtime_helpers.push("nxSettle");
    }
    runtime_helpers.sort_unstable();
    runtime_helpers.dedup();
    if !runtime_helpers.is_empty() {
        out.push_str(&format!(
            "import {{ {} }} from {};\n\n",
            runtime_helpers.join(", "),
            js_string(&options.runtime_import_specifier)
        ));
    }

    let exported_names = collect_js_program_module_public_names(program, context);
    let export_policy = ExportPolicy::Names(&exported_names);

    for module in js_program_module_ordered_modules(program) {
        out.push_str(&format!("// nx-source: {}\n", module_source_label(module)));
        for declaration in load_order(module, &context.reads) {
            emit_declaration(
                module,
                declaration,
                context,
                CodegenTarget::JavaScript,
                export_policy,
                &mut out,
            );
            out.push('\n');
        }
    }

    if let Some(first) = program.modules.first() {
        let modules = program.modules.iter().collect::<Vec<_>>();
        emit_module_environment(program, &modules, first, context, &mut out);
    }

    emit_js_program_module_manifest(program, context, options, &mut out);
    out
}

fn js_program_module_ordered_modules(program: &CodegenProgram) -> Vec<&CodegenModule> {
    let mut ordered_ids = Vec::new();
    let mut visited = FxHashSet::default();
    let mut visiting = FxHashSet::default();
    for module in &program.modules {
        push_module_after_dependencies(
            program,
            module.id,
            &mut ordered_ids,
            &mut visited,
            &mut visiting,
        );
    }

    ordered_ids
        .into_iter()
        .filter_map(|module_id| program.module(module_id))
        .collect()
}

fn push_module_after_dependencies(
    program: &CodegenProgram,
    module_id: RuntimeModuleId,
    ordered_ids: &mut Vec<RuntimeModuleId>,
    visited: &mut FxHashSet<RuntimeModuleId>,
    visiting: &mut FxHashSet<RuntimeModuleId>,
) {
    if visited.contains(&module_id) || !visiting.insert(module_id) {
        return;
    }

    if let Some(module) = program.module(module_id) {
        let mut dependency_ids = module
            .imports
            .iter()
            .map(|reference| reference.module_id)
            .filter(|dependency_id| *dependency_id != module_id)
            .collect::<Vec<_>>();
        dependency_ids.sort_by_key(RuntimeModuleId::as_u32);
        dependency_ids.dedup();
        for dependency_id in dependency_ids {
            push_module_after_dependencies(program, dependency_id, ordered_ids, visited, visiting);
        }
    }

    visiting.remove(&module_id);
    visited.insert(module_id);
    ordered_ids.push(module_id);
}

fn emit_js_program_module_manifest(
    program: &CodegenProgram,
    context: &EmitContext,
    options: &JsProgramModuleOptions,
    out: &mut String,
) {
    out.push_str(&format!(
        "export const {} = Object.freeze({{\n",
        JS_PROGRAM_MODULE_MANIFEST_EXPORT_NAME
    ));
    out.push_str(&format!(
        "  logicalModuleName: {},\n",
        js_string(&options.logical_module_name)
    ));
    out.push_str(&format!(
        "  runtimeImportSpecifier: {},\n",
        js_string(&options.runtime_import_specifier)
    ));
    out.push_str(&format!(
        "  runtimeAbi: {},\n",
        js_string(NX_JS_RUNTIME_ABI)
    ));
    out.push_str(&format!(
        "  programFingerprint: {},\n",
        js_string(&program.fingerprint.to_string())
    ));
    out.push_str("  functionExports: Object.freeze([\n");
    for export in collect_js_program_module_function_exports(program, context) {
        out.push_str(&format!(
            "    Object.freeze({{ entrypointName: {}, exportName: {} }}),\n",
            js_string(&export.entrypoint_name),
            js_string(&export.export_name)
        ));
    }
    out.push_str("  ]),\n");
    out.push_str("  componentExports: Object.freeze([\n");
    for export in collect_js_program_module_component_exports(program, context) {
        out.push_str(&format!(
            "    Object.freeze({{ componentName: {}, componentExportName: {}, schemaExportName: {}",
            js_string(&export.component_name),
            js_string(&export.component_export_name),
            js_string(&export.schema_export_name)
        ));
        if let Some(initial_state_export_name) = export.initial_state_export_name.as_deref() {
            out.push_str(&format!(
                ", initialStateExportName: {}",
                js_string(initial_state_export_name)
            ));
        }
        if let Some(render_export_name) = export.render_export_name.as_deref() {
            out.push_str(&format!(
                ", renderExportName: {}",
                js_string(render_export_name)
            ));
        }
        out.push_str(" }),\n");
    }
    out.push_str("  ]),\n");
    out.push_str("});\n");
}

fn collect_js_program_module_public_names(
    program: &CodegenProgram,
    context: &EmitContext,
) -> FxHashSet<String> {
    let mut names = FxHashSet::default();
    names.insert(JS_PROGRAM_MODULE_MANIFEST_EXPORT_NAME.to_string());
    for export in collect_js_program_module_function_exports(program, context) {
        names.insert(export.export_name);
    }
    for export in collect_js_program_module_component_exports(program, context) {
        names.insert(export.component_export_name);
        names.insert(export.schema_export_name);
        if let Some(initial_state_export_name) = export.initial_state_export_name {
            names.insert(initial_state_export_name);
        }
        if let Some(render_export_name) = export.render_export_name {
            names.insert(render_export_name);
        }
    }
    names
}

fn module_source_label(module: &CodegenModule) -> String {
    match &module.provenance {
        CodegenModuleProvenance::SourceProvider { identity } => identity.clone(),
        CodegenModuleProvenance::Library { module_path, .. } => module_path.display().to_string(),
    }
}

fn collect_js_program_module_function_exports(
    program: &CodegenProgram,
    context: &EmitContext,
) -> Vec<GeneratedJsProgramModuleFunctionExport> {
    program
        .entrypoints
        .iter()
        .map(|entrypoint| GeneratedJsProgramModuleFunctionExport {
            entrypoint_name: entrypoint.name.clone(),
            export_name: context.declaration_name(&entrypoint.reference),
        })
        .collect()
}

fn collect_js_program_module_component_exports(
    program: &CodegenProgram,
    context: &EmitContext,
) -> Vec<GeneratedJsProgramModuleComponentExport> {
    let mut exports = Vec::new();
    for module in &program.modules {
        for declaration in &module.declarations {
            let CodegenDeclarationKind::Component(component) = &declaration.kind else {
                continue;
            };
            if component.is_abstract {
                continue;
            }

            let names = context.component_names(&declaration.reference);
            let has_state_exports = !component.is_external && !component.state.is_empty();
            exports.push(GeneratedJsProgramModuleComponentExport {
                component_name: declaration.reference.name.clone(),
                component_export_name: context.declaration_name(&declaration.reference),
                schema_export_name: names.name(ComponentNameRole::Schema).to_string(),
                initial_state_export_name: has_state_exports.then(|| {
                    names
                        .initial_state_function
                        .as_deref()
                        .expect("stateful component should have an initial-state helper")
                        .to_string()
                }),
                render_export_name: has_state_exports.then(|| {
                    names
                        .render_function
                        .as_deref()
                        .expect("stateful component should have a render helper")
                        .to_string()
                }),
            });
        }
    }
    exports
}

fn emit_declaration(
    module: &CodegenModule,
    declaration: &CodegenDeclaration,
    context: &EmitContext,
    target: CodegenTarget,
    export_policy: ExportPolicy<'_>,
    out: &mut String,
) {
    let name = context.declaration_name(&declaration.reference);
    let export_prefix = export_policy.prefix(&name);
    match &declaration.kind {
        CodegenDeclarationKind::Function {
            params,
            body,
            return_type,
            declared_return_type,
        } => {
            // A parameter a call may leave out is a JavaScript default parameter, so the
            // function evaluates its own default, after the parameters before it; a call leaves
            // one out by passing `undefined` or stopping early.
            let params = params
                .iter()
                .map(|param| {
                    let declared = if target.is_typescript() {
                        format!(
                            "{}: {}",
                            safe_identifier(&param.name),
                            emit_type_ref(module.id, &param.ty, module, context)
                        )
                    } else {
                        safe_identifier(&param.name)
                    };
                    match &param.default {
                        Some(default) => format!(
                            "{declared} = {}",
                            lift_to_declared_occurrence(
                                emit_expression(module.id, default, context),
                                default,
                                &param.resolved_ty,
                            )
                        ),
                        None if param.optional => {
                            format!("{declared} = {}", empty_value_at(&param.resolved_ty))
                        }
                        None => declared,
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            if target.is_typescript() {
                out.push_str(&format!(
                    "{}function {}({}): {} {{\n",
                    export_prefix,
                    name,
                    params,
                    return_type
                        .as_ref()
                        .map(|ty| emit_type(module.id, ty, module, context))
                        .unwrap_or_else(|| "unknown".to_string())
                ));
            } else {
                out.push_str(&format!(
                    "{}function {}({}) {{\n",
                    export_prefix, name, params
                ));
            }
            emit_hidden_prop_aliases([body], out);
            // The body's value takes the declared result's occurrence, as the interpreter
            // coerces it there.
            out.push_str(&format!(
                "  return {};\n",
                emit_declared_result(module.id, body, declared_return_type.as_ref(), context)
            ));
            out.push_str("}\n");
        }
        CodegenDeclarationKind::Value {
            value,
            ty,
            declared_ty,
        } => {
            let value = emit_declared_result(module.id, value, declared_ty.as_ref(), context);
            // A value computed at each read is a function of no arguments and its references call
            // it. The helpers reuse its result within a call while what it read is unchanged.
            let lazy = context.is_computed_at_read(&declaration.reference);
            if target.is_typescript() {
                let ty = ty
                    .as_ref()
                    .map(|ty| emit_type(module.id, ty, module, context))
                    .unwrap_or_else(|| "unknown".to_string());
                if lazy {
                    out.push_str(&format!(
                        "{}const {} = nxValueThunk((): {} => ({}));\n",
                        export_prefix, name, ty, value
                    ));
                } else {
                    out.push_str(&format!(
                        "{}const {}: {} = {};\n",
                        export_prefix, name, ty, value
                    ));
                }
            } else if lazy {
                out.push_str(&format!(
                    "{}const {} = nxValueThunk(() => ({}));\n",
                    export_prefix, name, value
                ));
            } else {
                out.push_str(&format!("{}const {} = {};\n", export_prefix, name, value));
            }
        }
        CodegenDeclarationKind::Record {
            fields,
            type_params,
            is_abstract,
            ..
        } => {
            if target.is_typescript() {
                emit_record_type(
                    RecordTypeHeader {
                        name: &name,
                        runtime_name: &declaration.reference.name,
                        type_params,
                        is_update: is_update_record_name(&declaration.reference.name),
                        is_open: *is_abstract
                            || context
                                .extended
                                .contains(&ReferenceKey::new(&declaration.reference)),
                        base: nearest_base(declaration)
                            .map(|base| context.reference_name(module.id, base)),
                    },
                    fields,
                    module,
                    context,
                    export_policy,
                    out,
                );
                out.push('\n');
            }
        }
        CodegenDeclarationKind::Component(component) => {
            emit_component_declaration(
                module,
                &declaration.reference,
                &name,
                &declaration.reference.name,
                component,
                context,
                target,
                export_policy,
                out,
            );
        }
        CodegenDeclarationKind::Union { cases, .. } => {
            // A constant union is what `enum` declared, and generates what `enum` generated: a
            // frozen value object whose entries are the authored case names.
            if !cases.is_empty() && cases.iter().all(|case| case.is_constant) {
                let case_names = cases.iter().map(|case| case.name.as_str());
                if target.is_typescript() {
                    out.push_str(&format!("{}const {} = {{\n", export_prefix, name));
                    for case in case_names {
                        out.push_str(&format!(
                            "  {}: {},\n",
                            safe_object_key(case),
                            js_string(case)
                        ));
                    }
                    out.push_str("} as const;\n\n");
                    out.push_str(&format!(
                        "{}type {} = typeof {}[keyof typeof {}];\n",
                        export_prefix, name, name, name
                    ));
                } else {
                    out.push_str(&format!(
                        "{}const {} = Object.freeze({{\n",
                        export_prefix, name
                    ));
                    for case in case_names {
                        out.push_str(&format!(
                            "  {}: {},\n",
                            safe_object_key(case),
                            js_string(case)
                        ));
                    }
                    out.push_str("});\n");
                }
            } else if target.is_typescript() {
                emit_union_type(
                    &name,
                    &declaration.reference.name,
                    nearest_base(declaration).map(|base| context.reference_name(module.id, base)),
                    cases,
                    module,
                    context,
                    export_policy,
                    out,
                );
                out.push('\n');
            }
        }
        CodegenDeclarationKind::Environment {
            default,
            ty,
            declared_ty,
        } => {
            let key = environment_key(module, &declaration.reference.name);
            let value = emit_declared_result(module.id, default, Some(declared_ty), context);
            let schema = emit_type_schema(module.id, declared_ty, context);
            let type_argument = if target.is_typescript() {
                format!(
                    "<{}>",
                    ty.as_ref()
                        .map(|ty| emit_type(module.id, ty, module, context))
                        .unwrap_or_else(|| "unknown".to_string())
                )
            } else {
                String::new()
            };
            out.push_str(&format!(
                "{}const {} = nxEnvironmentDeclaration{}({}, () => {}, {});\n",
                export_prefix,
                name,
                type_argument,
                js_string(&key),
                value,
                schema
            ));
        }
        // A signature or field names an alias as written, so TypeScript needs the alias itself.
        CodegenDeclarationKind::TypeAlias { target: aliased } => {
            if target.is_typescript() {
                out.push_str(&format!(
                    "{}type {} = {};\n",
                    export_prefix,
                    name,
                    emit_type_ref(module.id, aliased, module, context)
                ));
            }
        }
        CodegenDeclarationKind::Unsupported(unsupported) => {
            out.push_str(&format!(
                "{}const {} = nxRuntimeError({});\n",
                export_prefix,
                name,
                js_string(&unsupported.message)
            ));
        }
    }
}

/// How a record type is named where it is declared: the generated name, the `$type` the runtime
/// stamps, and the type parameters it declares.
struct RecordTypeHeader<'a> {
    name: &'a str,
    runtime_name: &'a str,
    /// Empty for a union case and for a non-generic record.
    type_params: &'a [String],
    /// Whether this is a `<Target>.Update` companion, whose clearable fields admit `null`.
    is_update: bool,
    /// Whether a value of it can be stamped with another name: that of a record that extends it.
    is_open: bool,
    /// The TypeScript name of the abstract base the record or case extends directly.
    base: Option<String>,
}

fn emit_record_type(
    header: RecordTypeHeader<'_>,
    fields: &[CodegenRecordField],
    module: &CodegenModule,
    context: &EmitContext,
    export_policy: ExportPolicy<'_>,
    out: &mut String,
) {
    let RecordTypeHeader {
        name,
        runtime_name,
        type_params,
        is_update,
        is_open,
        base,
    } = header;
    // A generic record is a real generic here, with no default: NX never leaves a record's type
    // argument unspecified, so a TypeScript caller should not be able to either.
    let generics = if type_params.is_empty() {
        String::new()
    } else {
        format!("<{}>", type_params.join(", "))
    };
    // A record in an inheritance hierarchy is an interface, so a record extending an abstract
    // base is assignable wherever the base is expected. The base's `$type` is any string, the
    // way a virtual member is; each record extending it narrows it to its own name.
    let is_interface = is_open || base.is_some();
    if is_interface {
        let extends = base
            .map(|base| format!(" extends {base}"))
            .unwrap_or_default();
        out.push_str(&format!(
            "{}interface {}{}{} {{\n",
            export_policy.prefix(name),
            name,
            generics,
            extends
        ));
    } else {
        out.push_str(&format!(
            "{}type {}{} = {{\n",
            export_policy.prefix(name),
            name,
            generics
        ));
    }
    let type_tag = if is_open {
        "string".to_string()
    } else {
        js_string(runtime_name)
    };
    out.push_str(&format!("  readonly $type: {};\n", type_tag));
    for field in fields {
        let optional = if field.is_required { "" } else { "?" };
        // An update companion's clearable field — one whose target is optional — is written
        // `null` to clear it; every other field carries a value or is absent.
        let cleared = if is_update && field.optional {
            " | null"
        } else {
            ""
        };
        out.push_str(&format!(
            "  readonly {}{}: {}{};\n",
            safe_object_key(&field.name),
            optional,
            emit_record_field_type(module, &field.ty, type_params, context),
            cleared
        ));
    }
    out.push_str(if is_interface { "}\n" } else { "};\n" });
}

/// A record field's type with the record's own type parameters spelled as themselves.
fn emit_record_field_type(
    module: &CodegenModule,
    ty: &TypeRef,
    type_params: &[String],
    context: &EmitContext,
) -> String {
    match ty {
        TypeRef::Name(name) if type_params.iter().any(|param| param == name.as_str()) => {
            name.as_str().to_string()
        }
        TypeRef::Seq { inner, occ } => emit_occurrence_type(
            emit_record_field_type(module, inner, type_params, context),
            *occ,
        ),
        TypeRef::Applied { name, args } => {
            emit_applied_type(module, name.as_str(), args, context, &|inner| {
                emit_record_field_type(module, inner, type_params, context)
            })
        }
        _ => emit_type_ref(module.id, ty, module, context),
    }
}

/// Emits an applied type as the instantiation of its record, with arguments in the record's
/// declaration order whatever order the source wrote them in.
fn emit_applied_type(
    module: &CodegenModule,
    name: &str,
    args: &[(nx_hir::Name, TypeRef)],
    context: &EmitContext,
    emit_argument: &dyn Fn(&TypeRef) -> String,
) -> String {
    emit_instantiation(
        emit_named_type(module.id, name, module, context),
        context.type_reference(module.id, name).as_ref(),
        args,
        context,
        emit_argument,
    )
}

/// `base` with the arguments of the record `reference` declares, in the record's declaration order.
fn emit_instantiation<T>(
    base: String,
    reference: Option<&CodegenReference>,
    args: &[(nx_hir::Name, T)],
    context: &EmitContext,
    emit_argument: &dyn Fn(&T) -> String,
) -> String {
    let order = reference
        .map(|reference| context.record_type_params(reference))
        .unwrap_or_default();
    let rendered: Vec<String> = order
        .iter()
        .filter_map(|param| {
            args.iter()
                .find(|(arg, _)| arg.as_str() == param)
                .map(|(_, ty)| emit_argument(ty))
        })
        .collect();
    if rendered.is_empty() {
        return base;
    }
    format!("{}<{}>", base, rendered.join(", "))
}

fn emit_union_type(
    name: &str,
    runtime_name: &str,
    base: Option<String>,
    cases: &[CodegenUnionCase],
    module: &CodegenModule,
    context: &EmitContext,
    export_policy: ExportPolicy<'_>,
    out: &mut String,
) {
    let case_type_names = cases
        .iter()
        .map(|case| {
            if case.is_constant {
                // A constant case is a bare string on the wire, so it contributes a string
                // literal rather than a record type.
                js_string(&case.name)
            } else {
                union_case_type_name(name, &case.name)
            }
        })
        .collect::<Vec<_>>();
    for (case, case_type_name) in cases.iter().zip(case_type_names.iter()) {
        if case.is_constant {
            continue;
        }
        emit_record_type(
            RecordTypeHeader {
                name: case_type_name,
                runtime_name: &format!("{}.{}", runtime_name, case.name),
                // A union case takes no type parameters.
                type_params: &[],
                is_update: false,
                is_open: false,
                base: base.clone(),
            },
            &case.fields,
            module,
            context,
            export_policy,
            out,
        );
        out.push('\n');
    }
    let union = if case_type_names.is_empty() {
        "never".to_string()
    } else {
        case_type_names.join(" | ")
    };
    out.push_str(&format!(
        "{}type {} = {};\n",
        export_policy.prefix(name),
        name,
        union
    ));
}

fn emit_component_declaration(
    module: &CodegenModule,
    reference: &CodegenReference,
    name: &str,
    runtime_name: &str,
    component: &CodegenComponent,
    context: &EmitContext,
    target: CodegenTarget,
    export_policy: ExportPolicy<'_>,
    out: &mut String,
) {
    if target.is_typescript() {
        emit_component_props_type(module, reference, component, context, export_policy, out);
        out.push('\n');
        emit_component_resolved_props_type(module, reference, component, context, out);
        out.push('\n');
        if !component.is_abstract {
            emit_component_element_type(
                module,
                reference,
                runtime_name,
                component,
                context,
                export_policy,
                out,
            );
            out.push('\n');
        }
        if !component.state.is_empty() {
            emit_component_state_type(module, reference, component, context, export_policy, out);
            out.push('\n');
        }
    }

    if component.is_abstract {
        return;
    }

    emit_component_props_resolver(module, reference, component, context, target, out);
    out.push('\n');

    if component.is_external {
        emit_component_descriptor_factory(
            module,
            reference,
            name,
            runtime_name,
            component,
            context,
            target,
            export_policy,
            out,
        );
        out.push('\n');
        emit_external_component_schema(
            module,
            reference,
            runtime_name,
            component,
            context,
            target,
            export_policy,
            out,
        );
        return;
    }

    if !component.state.is_empty() {
        emit_component_initial_state(
            module,
            reference,
            runtime_name,
            component,
            context,
            target,
            export_policy,
            out,
        );
        out.push('\n');
    }
    emit_component_descriptor_factory(
        module,
        reference,
        name,
        runtime_name,
        component,
        context,
        target,
        export_policy,
        out,
    );
    out.push('\n');
    emit_normal_component_render_function(
        module,
        reference,
        component,
        context,
        target,
        export_policy,
        out,
    );
    out.push('\n');
    emit_normal_component_schema(
        module,
        reference,
        runtime_name,
        component,
        context,
        target,
        export_policy,
        out,
    );
}

/// The generic parameter list a component's `Props` type and factory declare, and the argument
/// list that names one instantiation of them.
///
/// <para>A TypeScript caller invokes the factory statically, so it can carry each NX type parameter
/// as a generic parameter at no runtime cost, inferred from the props it passes; `unknown` is the
/// default so a caller that names nothing gets the erased contract. Empty for a component without
/// type parameters, so nothing else in the output changes for one.</para>
struct ComponentGenerics {
    declaration: String,
    arguments: String,
}

fn component_generics(component: &CodegenComponent) -> ComponentGenerics {
    if component.type_params.is_empty() {
        return ComponentGenerics {
            declaration: String::new(),
            arguments: String::new(),
        };
    }
    ComponentGenerics {
        declaration: format!(
            "<{}>",
            component
                .type_params
                .iter()
                .map(|param| format!("{} = unknown", param))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        arguments: format!("<{}>", component.type_params.join(", ")),
    }
}

/// Emits a prop's declared type with the component's type parameters spelled as themselves, for a
/// surface that declares them generically.
fn emit_generic_prop_type(
    module: &CodegenModule,
    ty: &TypeRef,
    component: &CodegenComponent,
    context: &EmitContext,
) -> String {
    match ty {
        TypeRef::Name(name)
            if component
                .type_params
                .iter()
                .any(|param| param == name.as_str()) =>
        {
            name.as_str().to_string()
        }
        TypeRef::Name(_) => emit_type_ref(module.id, ty, module, context),
        TypeRef::Seq { inner, occ } => emit_occurrence_type(
            emit_generic_prop_type(module, inner, component, context),
            *occ,
        ),
        // An applied type's arguments follow the same rule as the prop itself, so a component
        // parameter used as one keeps its name.
        TypeRef::Applied { name, args } => {
            emit_applied_type(module, name.as_str(), args, context, &|inner| {
                emit_generic_prop_type(module, inner, component, context)
            })
        }
        TypeRef::Function { .. } | TypeRef::AnyFunction { .. } | TypeRef::Constrained { .. } => {
            emit_type_ref(module.id, ty, module, context)
        }
    }
}

/// Emits a prop or state field's declared type with the component's type parameters erased to
/// `unknown`, for a surface the host holds as data rather than names an instantiation of: the
/// serializable element type, which the wire carries no type argument for, and the state snapshot,
/// whose instantiation was fixed at an NX use site the host never sees.
fn emit_erased_field_type(
    module: &CodegenModule,
    ty: &TypeRef,
    component: &CodegenComponent,
    context: &EmitContext,
) -> String {
    match ty {
        TypeRef::Name(name)
            if component
                .type_params
                .iter()
                .any(|param| param == name.as_str()) =>
        {
            "unknown".to_string()
        }
        TypeRef::Name(_) => emit_type_ref(module.id, ty, module, context),
        TypeRef::Seq { inner, occ } => emit_occurrence_type(
            emit_erased_field_type(module, inner, component, context),
            *occ,
        ),
        TypeRef::Applied { name, args } => {
            emit_applied_type(module, name.as_str(), args, context, &|inner| {
                emit_erased_field_type(module, inner, component, context)
            })
        }
        TypeRef::Function { .. } | TypeRef::AnyFunction { .. } | TypeRef::Constrained { .. } => {
            emit_type_ref(module.id, ty, module, context)
        }
    }
}

fn emit_component_props_type(
    module: &CodegenModule,
    reference: &CodegenReference,
    component: &CodegenComponent,
    context: &EmitContext,
    export_policy: ExportPolicy<'_>,
    out: &mut String,
) {
    let props_type = context
        .component_names(reference)
        .name(ComponentNameRole::Props);
    let export_prefix = export_policy.prefix(props_type);
    let generics = component_generics(component);
    if component.props.is_empty() {
        out.push_str(&format!(
            "{}type {}{} = Record<string, never>;\n",
            export_prefix, props_type, generics.declaration
        ));
        return;
    }

    out.push_str(&format!(
        "{}type {}{} = {{\n",
        export_prefix, props_type, generics.declaration
    ));
    for field in &component.props {
        let optional = if field.is_required { "" } else { "?" };
        out.push_str(&format!(
            "  {}{}: {};\n",
            safe_object_key(&field.name),
            optional,
            emit_generic_prop_type(
                module,
                &field.ty.read_type(field.optional),
                component,
                context
            )
        ));
    }
    out.push_str("};\n");
}

fn emit_component_resolved_props_type(
    module: &CodegenModule,
    reference: &CodegenReference,
    component: &CodegenComponent,
    context: &EmitContext,
    out: &mut String,
) {
    let resolved_props_type = context
        .component_names(reference)
        .name(ComponentNameRole::ResolvedProps);
    let generics = component_generics(component);
    if component.props.is_empty() {
        out.push_str(&format!(
            "type {}{} = Record<string, never>;\n",
            resolved_props_type, generics.declaration
        ));
        return;
    }

    out.push_str(&format!(
        "type {}{} = {{\n",
        resolved_props_type, generics.declaration
    ));
    for field in &component.props {
        // A resolved prop is read at its read type: `T?` for `p?:T`.
        out.push_str(&format!(
            "  readonly {}: {};\n",
            safe_object_key(&field.name),
            emit_generic_prop_type(
                module,
                &field.ty.read_type(field.optional),
                component,
                context
            )
        ));
    }
    out.push_str("};\n");
}

fn emit_component_element_type(
    module: &CodegenModule,
    reference: &CodegenReference,
    runtime_name: &str,
    component: &CodegenComponent,
    context: &EmitContext,
    export_policy: ExportPolicy<'_>,
    out: &mut String,
) {
    let element_type = context
        .component_names(reference)
        .name(ComponentNameRole::Element);
    out.push_str(&format!(
        "{}type {} = {{\n",
        export_policy.prefix(element_type),
        element_type
    ));
    out.push_str(&format!("  readonly $type: {};\n", js_string(runtime_name)));
    for field in &component.props {
        // An empty optional prop is an omitted key.
        out.push_str(&format!(
            "  readonly {}{}: {};\n",
            safe_object_key(&field.name),
            if field.optional { "?" } else { "" },
            emit_erased_field_type(module, &field.ty, component, context)
        ));
    }
    out.push_str("};\n");
}

fn emit_component_state_type(
    module: &CodegenModule,
    reference: &CodegenReference,
    component: &CodegenComponent,
    context: &EmitContext,
    export_policy: ExportPolicy<'_>,
    out: &mut String,
) {
    let state_type = context
        .component_names(reference)
        .name(ComponentNameRole::State);
    out.push_str(&format!(
        "{}type {} = {{\n",
        export_policy.prefix(state_type),
        state_type
    ));
    for field in &component.state {
        // A state field is read at its read type: `T?` for `s?:T`. An empty optional one is an
        // omitted key.
        out.push_str(&format!(
            "  readonly {}{}: {};\n",
            safe_object_key(&field.name),
            if field.optional { "?" } else { "" },
            emit_erased_field_type(
                module,
                &field.ty.read_type(field.optional),
                component,
                context
            )
        ));
    }
    out.push_str("};\n");
}

fn emit_component_props_resolver(
    module: &CodegenModule,
    reference: &CodegenReference,
    component: &CodegenComponent,
    context: &EmitContext,
    target: CodegenTarget,
    out: &mut String,
) {
    let names = context.component_names(reference);
    let default_value = if component_props_can_default(component) {
        " = {}"
    } else {
        ""
    };
    if target.is_typescript() {
        let generics = component_generics(component);
        out.push_str(&format!(
            "function {}{}(props: {}{}{}): {}{} {{\n",
            names.resolve_props_function,
            generics.declaration,
            names.name(ComponentNameRole::Props),
            generics.arguments,
            default_value,
            names.name(ComponentNameRole::ResolvedProps),
            generics.arguments
        ));
    } else {
        out.push_str(&format!(
            "function {}(props{}) {{\n",
            names.resolve_props_function, default_value
        ));
    }

    emit_typed_field_initializers(
        module.id,
        &component.props,
        "props",
        &FxHashSet::default(),
        context,
        out,
    );
    emit_field_object_return(&component.props, "  ", out);
    out.push_str("}\n");
}

fn emit_component_descriptor_factory(
    _module: &CodegenModule,
    reference: &CodegenReference,
    name: &str,
    runtime_name: &str,
    component: &CodegenComponent,
    context: &EmitContext,
    target: CodegenTarget,
    export_policy: ExportPolicy<'_>,
    out: &mut String,
) {
    let names = context.component_names(reference);
    let default_value = if component_props_can_default(component) {
        " = {}"
    } else {
        ""
    };
    let export_prefix = export_policy.prefix(name);
    if target.is_typescript() {
        let generics = component_generics(component);
        out.push_str(&format!(
            "{}function {}{}(props: {}{}{}): {} {{\n",
            export_prefix,
            name,
            generics.declaration,
            names.name(ComponentNameRole::Props),
            generics.arguments,
            default_value,
            names.name(ComponentNameRole::Element)
        ));
    } else {
        out.push_str(&format!(
            "{}function {}(props{}) {{\n",
            export_prefix, name, default_value
        ));
    }
    out.push_str(&format!(
        "  const resolvedProps = {}(props);\n",
        names.resolve_props_function
    ));
    // With markup formulas in the program, the descriptor names itself and its props to the
    // formulas it holds, so serializing one names where it is held.
    let held = context.markup_types.is_some();
    out.push_str(&format!(
        "  return {}{{ $type: {}",
        if held { "nxHeld(" } else { "" },
        js_string(runtime_name)
    ));
    for field in &component.props {
        // An empty optional prop is an omitted key on the descriptor, as it is on a record.
        if field.optional {
            out.push_str(&format!(
                ", ...nxOptional({}, resolvedProps{}{})",
                js_string(&field.name),
                member_access(&field.name),
                if admits_many(&field.resolved_ty) {
                    ", true"
                } else {
                    ""
                }
            ));
        } else {
            out.push_str(&format!(
                ", {}: resolvedProps{}",
                safe_object_key(&field.name),
                member_access(&field.name)
            ));
        }
    }
    out.push_str(if held { " });\n" } else { " };\n" });
    out.push_str("}\n");
}

fn emit_component_initial_state(
    module: &CodegenModule,
    reference: &CodegenReference,
    runtime_name: &str,
    component: &CodegenComponent,
    context: &EmitContext,
    target: CodegenTarget,
    export_policy: ExportPolicy<'_>,
    out: &mut String,
) {
    let names = context.component_names(reference);
    let function_name = names
        .initial_state_function
        .as_deref()
        .expect("stateful component should have an initial state helper");
    let default_value = if component_props_can_default(component) {
        " = {}"
    } else {
        ""
    };
    let export_prefix = export_policy.prefix(function_name);
    if target.is_typescript() {
        out.push_str(&format!(
            "{}function {}(props: {}{}): {} {{\n",
            export_prefix,
            function_name,
            names.name(ComponentNameRole::Props),
            default_value,
            names.name(ComponentNameRole::State)
        ));
    } else {
        out.push_str(&format!(
            "{}function {}(props{}) {{\n",
            export_prefix, function_name, default_value
        ));
    }
    let mut predeclared = FxHashSet::default();
    for prop in &component.props {
        predeclared.insert(safe_identifier(&prop.name));
    }

    let mut generated_locals = predeclared.clone();
    let resolved_props_name = unique_identifier("resolvedProps".to_string(), &mut generated_locals);
    out.push_str(&format!(
        "  const {} = {}(props);\n",
        resolved_props_name, names.resolve_props_function
    ));

    for prop in &component.props {
        out.push_str(&format!(
            "  let {} = {}{};\n",
            safe_identifier(&prop.name),
            resolved_props_name,
            member_access(&prop.name)
        ));
    }
    let defaults = component
        .state
        .iter()
        .filter_map(|field| field.default.as_ref());
    emit_hidden_prop_aliases(defaults, out);
    emit_initial_state_field_initializers(
        module.id,
        runtime_name,
        component,
        &predeclared,
        context,
        out,
    );
    emit_state_object_return(&component.state, out);
    out.push_str("}\n");
}

/// Declares a second name for each prop that the expressions read where a loop variable or a state
/// field has its own.
fn emit_hidden_prop_aliases<'a>(
    expressions: impl IntoIterator<Item = &'a CodegenExpression>,
    out: &mut String,
) {
    let mut hidden = BTreeSet::new();
    for expression in expressions {
        visit_expression(expression, &mut |expression| {
            if let CodegenExpressionKind::Identifier {
                name,
                reference: None,
            } = &expression.kind
            {
                if let Some(prop) = name.strip_prefix(nx_hir::PROP_READ_PREFIX) {
                    hidden.insert((name.clone(), prop.to_string()));
                }
            }
        });
    }
    for (name, prop) in hidden {
        out.push_str(&format!(
            "  const {} = {};\n",
            safe_identifier(&name),
            safe_identifier(&prop)
        ));
    }
}

fn emit_normal_component_render_function(
    module: &CodegenModule,
    reference: &CodegenReference,
    component: &CodegenComponent,
    context: &EmitContext,
    target: CodegenTarget,
    export_policy: ExportPolicy<'_>,
    out: &mut String,
) {
    let names = context.component_names(reference);
    let render_function = names
        .render_function
        .as_deref()
        .expect("normal component should have a render helper");
    let export_prefix =
        if component.state.is_empty() || !export_policy.should_export(render_function) {
            ""
        } else {
            "export "
        };
    let return_type = component_render_return_type(module, component, context);
    if target.is_typescript() {
        if component.state.is_empty() {
            out.push_str(&format!(
                "{}function {}(props: {}): {} {{\n",
                export_prefix,
                render_function,
                names.name(ComponentNameRole::ResolvedProps),
                return_type
            ));
        } else {
            out.push_str(&format!(
                "{}function {}(props: {}, state: {}): {} {{\n",
                export_prefix,
                render_function,
                names.name(ComponentNameRole::ResolvedProps),
                names.name(ComponentNameRole::State),
                return_type
            ));
        }
    } else if component.state.is_empty() {
        out.push_str(&format!(
            "{}function {}(props) {{\n",
            export_prefix, render_function
        ));
    } else {
        out.push_str(&format!(
            "{}function {}(props, state) {{\n",
            export_prefix, render_function
        ));
    }

    let mut predeclared = FxHashSet::default();
    for prop in &component.props {
        predeclared.insert(safe_identifier(&prop.name));
        out.push_str(&format!(
            "  let {} = props{};\n",
            safe_identifier(&prop.name),
            member_access(&prop.name)
        ));
    }
    emit_hidden_prop_aliases(component.body.as_ref(), out);
    for field in &component.state {
        let local_name = safe_identifier(&field.name);
        // State stores no key for an empty optional field, so its read is the empty value where
        // the key is absent.
        let read = if field.optional {
            format!("(state{} ?? nxEmpty)", member_access(&field.name))
        } else {
            format!("state{}", member_access(&field.name))
        };
        // State holds no markup formula: one the host's state holds is settled where it is read.
        let read = if context.type_ref_may_hold_content(&field.resolved_ty) {
            format!("nxSettle({read})")
        } else {
            read
        };
        if predeclared.contains(&local_name) {
            out.push_str(&format!("  {} = {};\n", local_name, read));
        } else {
            out.push_str(&format!("  const {} = {};\n", local_name, read));
        }
    }
    match component.body.as_ref() {
        // A render's output is placed: every markup formula it holds outside authored descriptors
        // runs in the environment of the render, with the stamps of the provides it passed.
        Some(body) if context.markup_types.is_some() => {
            out.push_str(&format!(
                "  return nxPlaceOutput({});\n",
                emit_expression(module.id, body, context)
            ));
        }
        Some(body) => {
            out.push_str(&format!(
                "  return {};\n",
                emit_expression(module.id, body, context)
            ));
        }
        None => {
            out.push_str("  return [];\n");
        }
    }
    out.push_str("}\n");
}

fn emit_external_component_schema(
    module: &CodegenModule,
    reference: &CodegenReference,
    runtime_name: &str,
    component: &CodegenComponent,
    context: &EmitContext,
    target: CodegenTarget,
    export_policy: ExportPolicy<'_>,
    out: &mut String,
) {
    let names = context.component_names(reference);
    let schema_name = names.name(ComponentNameRole::Schema);
    let export_prefix = export_policy.prefix(schema_name);
    if target.is_typescript() {
        out.push_str(&format!(
            "{}const {} = nxExternalComponentSchema<{}, {}>({{\n",
            export_prefix,
            schema_name,
            names.name(ComponentNameRole::Props),
            names.name(ComponentNameRole::Element)
        ));
    } else {
        out.push_str(&format!(
            "{}const {} = nxExternalComponentSchema({{\n",
            export_prefix, schema_name
        ));
    }
    out.push_str(&format!("  name: {},\n", js_string(runtime_name)));
    out.push_str(&format!(
        "  props: {},\n",
        emit_component_boundary_schema(module.id, &component.props, false, context)
    ));
    out.push_str(&format!(
        "  create: {},\n",
        context.declaration_name(reference)
    ));
    out.push_str("});\n");
}

fn emit_normal_component_schema(
    module: &CodegenModule,
    reference: &CodegenReference,
    runtime_name: &str,
    component: &CodegenComponent,
    context: &EmitContext,
    target: CodegenTarget,
    export_policy: ExportPolicy<'_>,
    out: &mut String,
) {
    let names = context.component_names(reference);
    let schema_name = names.name(ComponentNameRole::Schema);
    let export_prefix = export_policy.prefix(schema_name);
    let state_type = names
        .state_type
        .as_deref()
        .unwrap_or("Record<string, never>");
    let return_type = component_render_return_type(module, component, context);
    if target.is_typescript() {
        out.push_str(&format!(
            "{}const {} = nxComponentSchema<{}, {}, {}>({{\n",
            export_prefix,
            schema_name,
            names.name(ComponentNameRole::Props),
            state_type,
            return_type
        ));
    } else {
        out.push_str(&format!(
            "{}const {} = nxComponentSchema({{\n",
            export_prefix, schema_name
        ));
    }
    out.push_str(&format!("  name: {},\n", js_string(runtime_name)));
    out.push_str(&format!(
        "  props: {},\n",
        emit_component_boundary_schema(module.id, &component.props, false, context)
    ));
    if !component.state.is_empty() {
        out.push_str(&format!(
            "  state: {},\n",
            emit_component_boundary_schema(module.id, &component.state, true, context)
        ));
    }
    if component.state.is_empty() {
        let render_function = names
            .render_function
            .as_deref()
            .expect("normal component should have a render helper");
        out.push_str(&format!(
            "  initialize: (props) => {{\n    const resolvedProps = {}(props);\n    return {{ rendered: {}(resolvedProps), state: {{}} }};\n  }},\n",
            names.resolve_props_function, render_function
        ));
        out.push_str(&format!(
            "  evaluate: (props) => {{\n    const resolvedProps = {}(props);\n    return {}(resolvedProps);\n  }},\n",
            names.resolve_props_function, render_function
        ));
    } else {
        let initial_state_function = names
            .initial_state_function
            .as_deref()
            .expect("stateful component should have an initial state helper");
        let render_function = names
            .render_function
            .as_deref()
            .expect("normal component should have a render helper");
        out.push_str("  initialize: (props) => {\n");
        out.push_str(&format!(
            "    const resolvedProps = {}(props);\n",
            names.resolve_props_function
        ));
        out.push_str(&format!(
            "    const initialState = {}(resolvedProps);\n",
            initial_state_function
        ));
        out.push_str(&format!(
            "    return {{ rendered: {}(resolvedProps, initialState), state: initialState }};\n",
            render_function
        ));
        out.push_str("  },\n");
        out.push_str("  evaluate: (props, state) => {\n");
        out.push_str(&format!(
            "    const resolvedProps = {}(props);\n",
            names.resolve_props_function
        ));
        out.push_str(&format!(
            "    const resolvedState = state ?? {}(resolvedProps);\n",
            initial_state_function
        ));
        out.push_str(&format!(
            "    return {}(resolvedProps, resolvedState);\n",
            render_function
        ));
        out.push_str("  },\n");
    }
    out.push_str("});\n");
}

fn component_props_can_default(component: &CodegenComponent) -> bool {
    component.props.iter().all(|field| !field.is_required)
}

fn component_render_return_type(
    module: &CodegenModule,
    component: &CodegenComponent,
    context: &EmitContext,
) -> String {
    let mut visiting = FxHashSet::default();
    component
        .body
        .as_ref()
        .and_then(|body| {
            expression_render_return_type(module.id, body, module, context, &mut visiting)
        })
        .unwrap_or_else(|| "unknown".to_string())
}

fn expression_render_return_type(
    current_module_id: RuntimeModuleId,
    expression: &CodegenExpression,
    module: &CodegenModule,
    context: &EmitContext,
    visiting: &mut FxHashSet<ReferenceKey>,
) -> Option<String> {
    if let Some(ty) = expression
        .ty
        .as_ref()
        .filter(|ty| !matches!(ty, Type::Unknown | Type::Error))
        .and_then(|ty| emit_known_type(current_module_id, ty, module, context))
    {
        return Some(ty);
    }

    match &expression.kind {
        CodegenExpressionKind::ComponentDescriptor(descriptor) => {
            component_descriptor_render_return_type(
                current_module_id,
                descriptor,
                context,
                visiting,
            )
        }
        CodegenExpressionKind::Call { .. } => referenced_function_return_type(expression, context)
            .as_ref()
            .and_then(|ty| emit_known_type(current_module_id, ty, module, context)),
        CodegenExpressionKind::IntrinsicCall { .. }
        | CodegenExpressionKind::StandardColor { .. }
        | CodegenExpressionKind::StandardMath { .. } => expression
            .ty
            .as_ref()
            .and_then(|ty| emit_known_type(current_module_id, ty, module, context)),
        CodegenExpressionKind::If {
            then_branch,
            else_branch: Some(else_branch),
            ..
        } => {
            let then_type = expression_render_return_type(
                current_module_id,
                then_branch,
                module,
                context,
                visiting,
            )?;
            let else_type = expression_render_return_type(
                current_module_id,
                else_branch,
                module,
                context,
                visiting,
            )?;
            if then_type == else_type {
                Some(then_type)
            } else {
                None
            }
        }
        CodegenExpressionKind::Match {
            arms,
            else_branch: Some(else_branch),
            ..
        } => {
            let mut expected = None;
            for arm in arms {
                let branch_type = expression_render_return_type(
                    current_module_id,
                    &arm.body,
                    module,
                    context,
                    visiting,
                )?;
                match &expected {
                    Some(expected) if expected != &branch_type => return None,
                    None => expected = Some(branch_type),
                    _ => {}
                }
            }
            let else_type = expression_render_return_type(
                current_module_id,
                else_branch,
                module,
                context,
                visiting,
            )?;
            match expected {
                Some(expected) if expected == else_type => Some(expected),
                None => Some(else_type),
                _ => None,
            }
        }
        CodegenExpressionKind::Let { body, .. } => {
            expression_render_return_type(current_module_id, body, module, context, visiting)
        }
        CodegenExpressionKind::Block {
            expression: Some(expression),
            ..
        } => {
            expression_render_return_type(current_module_id, expression, module, context, visiting)
        }
        _ => None,
    }
}

fn emit_known_type(
    current_module_id: RuntimeModuleId,
    ty: &Type,
    module: &CodegenModule,
    context: &EmitContext,
) -> Option<String> {
    let emitted = emit_type(current_module_id, ty, module, context);
    (emitted != "unknown").then_some(emitted)
}

fn component_descriptor_render_return_type(
    current_module_id: RuntimeModuleId,
    descriptor: &CodegenComponentDescriptor,
    context: &EmitContext,
    _visiting: &mut FxHashSet<ReferenceKey>,
) -> Option<String> {
    match descriptor.target_kind {
        CodegenComponentTargetKind::External | CodegenComponentTargetKind::Normal => {
            Some(context.generated_component_name(
                current_module_id,
                &descriptor.component,
                ComponentNameRole::Element,
            ))
        }
    }
}

/// The runtime helper that implements one update intrinsic in generated code.
fn intrinsic_runtime_helper(intrinsic: UpdateIntrinsic) -> &'static str {
    match intrinsic {
        UpdateIntrinsic::Apply => "nxApplyUpdate",
        UpdateIntrinsic::Merge => "nxMergeUpdates",
        UpdateIntrinsic::Diff => "nxDiffRecords",
        UpdateIntrinsic::Changed => "nxChangedFields",
    }
}

/// The parameters of the function declaration a call's callee names, when it names one.
fn referenced_function_params<'a>(
    callee: &CodegenExpression,
    context: &'a EmitContext,
) -> Option<&'a [CodegenParam]> {
    let CodegenExpressionKind::Identifier {
        reference: Some(reference),
        ..
    } = &callee.kind
    else {
        return None;
    };
    context
        .module(reference.module_id)?
        .declarations
        .iter()
        .find(|declaration| {
            ReferenceKey::new(&declaration.reference) == ReferenceKey::new(reference)
        })
        .and_then(|declaration| match &declaration.kind {
            CodegenDeclarationKind::Function { params, .. } => Some(params.as_slice()),
            _ => None,
        })
}

fn referenced_function_return_type(
    expression: &CodegenExpression,
    context: &EmitContext,
) -> Option<Type> {
    let CodegenExpressionKind::Call { callee, .. } = &expression.kind else {
        return None;
    };
    let CodegenExpressionKind::Identifier {
        reference: Some(reference),
        ..
    } = &callee.kind
    else {
        return None;
    };
    let module = context.module(reference.module_id)?;
    module
        .declarations
        .iter()
        .find(|declaration| {
            ReferenceKey::new(&declaration.reference) == ReferenceKey::new(reference)
        })
        .and_then(|declaration| match &declaration.kind {
            CodegenDeclarationKind::Function {
                return_type: Some(return_type),
                ..
            } => Some(return_type.clone()),
            _ => None,
        })
}

fn emit_typed_field_initializers(
    current_module_id: RuntimeModuleId,
    fields: &[CodegenComponentField],
    input_name: &str,
    predeclared_locals: &FxHashSet<String>,
    context: &EmitContext,
    out: &mut String,
) {
    for (index, field) in fields.iter().enumerate() {
        let has_name = format!("__nx_has_{}", index);
        let field_name = format!("__nx_field_{}", index);
        out.push_str(&format!(
            "  const {} = Object.prototype.hasOwnProperty.call({}, {});\n",
            has_name,
            input_name,
            js_string(&field.name)
        ));
        let fallback = typed_field_fallback(current_module_id, field, context);
        // An optional prop reads as the empty value when its key is present with no value, the
        // same as when it is absent.
        let present = if field.optional && field.default.is_none() {
            format!("({}{} ?? [])", input_name, member_access(&field.name))
        } else if context.target.is_typescript() {
            // The key is present, which TypeScript does not know of a prop that has a default.
            format!("{}{}!", input_name, member_access(&field.name))
        } else {
            format!("{}{}", input_name, member_access(&field.name))
        };
        out.push_str(&format!(
            "  const {} = {} ? {} : {};\n",
            field_name, has_name, present, fallback
        ));
        let local_name = safe_identifier(&field.name);
        if predeclared_locals.contains(&local_name) {
            out.push_str(&format!("  {} = {};\n", local_name, field_name));
        } else {
            out.push_str(&format!("  const {} = {};\n", local_name, field_name));
        }
    }
}

fn emit_initial_state_field_initializers(
    current_module_id: RuntimeModuleId,
    runtime_name: &str,
    component: &CodegenComponent,
    predeclared_locals: &FxHashSet<String>,
    context: &EmitContext,
    out: &mut String,
) {
    for (index, field) in component.state.iter().enumerate() {
        let field_name = format!("__nx_field_{}", index);
        // State holds no markup formula: a default's is settled as the state starts.
        let fallback = field
            .default
            .as_ref()
            .map(|default| {
                let value = emit_expression(current_module_id, default, context);
                if context.may_hold_content(default.ty.as_ref()) {
                    format!("nxSettle({value})")
                } else {
                    value
                }
            })
            // Optional state starts empty, and `nxEmpty` is typed as both the empty `T?` and the
            // empty `T*`.
            .or_else(|| field.optional.then(|| "nxEmpty".to_string()))
            .unwrap_or_else(|| {
                format!(
                    "nxMissingField({}, {})",
                    js_string(&format!("{} state.{}", runtime_name, field.name)),
                    js_string(&format!("{} state", runtime_name))
                )
            });
        out.push_str(&format!("  const {} = {};\n", field_name, fallback));
        let local_name = safe_identifier(&field.name);
        if predeclared_locals.contains(&local_name) {
            out.push_str(&format!("  {} = {};\n", local_name, field_name));
        } else {
            out.push_str(&format!("  const {} = {};\n", local_name, field_name));
        }
    }
}

fn typed_field_fallback(
    current_module_id: RuntimeModuleId,
    field: &CodegenComponentField,
    context: &EmitContext,
) -> String {
    field
        .default
        .as_ref()
        .map(|default| {
            lift_to_declared_occurrence(
                emit_expression(current_module_id, default, context),
                default,
                &field.resolved_ty,
            )
        })
        // An optional prop that was not written is empty.
        .or_else(|| {
            field
                .optional
                .then(|| empty_value_at(&field.resolved_ty).to_string())
        })
        .unwrap_or_else(|| format!("{}{}", "props", member_access(&field.name)))
}

fn emit_field_object_return(fields: &[CodegenComponentField], indent: &str, out: &mut String) {
    out.push_str(indent);
    out.push_str("return {");
    for (index, field) in fields.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str(&format!(
            " {}: __nx_field_{}",
            safe_object_key(&field.name),
            index
        ));
    }
    out.push_str(" };\n");
}

/// Returns the initial state object. An empty optional state field is an omitted key, as it is on
/// a record and as every other engine stores it.
fn emit_state_object_return(fields: &[CodegenComponentField], out: &mut String) {
    let entries = fields
        .iter()
        .enumerate()
        .map(|(index, field)| {
            if field.optional {
                format!(
                    "...nxOptional({}, __nx_field_{}{})",
                    js_string(&field.name),
                    index,
                    optional_many_argument(&field.resolved_ty)
                )
            } else {
                format!("{}: __nx_field_{}", safe_object_key(&field.name), index)
            }
        })
        .collect::<Vec<_>>();
    out.push_str(&format!("  return {{ {} }};\n", entries.join(", ")));
}

fn emit_component_boundary_schema(
    current_module_id: RuntimeModuleId,
    fields: &[CodegenComponentField],
    require_defaulted_fields: bool,
    context: &EmitContext,
) -> String {
    let fields = fields
        .iter()
        .map(|field| {
            let is_required = field.is_required
                || (require_defaulted_fields && field.default.is_some() && !field.optional);
            let options = if is_required {
                String::new()
            } else {
                ", { required: false }".to_string()
            };
            // A host value is validated at the read type: `p?:T` admits `null`, `[]` and a
            // missing key, and `p?:T+` an array that may be empty.
            format!(
                "{}: nxField({}{})",
                safe_object_key(&field.name),
                emit_type_schema(current_module_id, &field.resolved_ty, context),
                options
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!("nxRecordSchema({{ {} }})", fields)
}

/// The schema a host value is validated by at a site of type `ty`.
///
/// <para>The type is the resolved one, so an alias is the type it stands for and `xs?:Ints` for
/// `type Ints = int+` is validated as `int*`, exactly as `xs?:int+` is. A schema validates the
/// erased shape: an applied type is its record, and a type parameter is `object`.</para>
fn emit_type_schema(
    current_module_id: RuntimeModuleId,
    ty: &CodegenTypeRef,
    context: &EmitContext,
) -> String {
    let mut seen = FxHashSet::default();
    emit_type_schema_inner(current_module_id, ty, context, &mut seen)
}

fn emit_type_schema_inner(
    current_module_id: RuntimeModuleId,
    ty: &CodegenTypeRef,
    context: &EmitContext,
    seen: &mut FxHashSet<ReferenceKey>,
) -> String {
    match ty {
        CodegenTypeRef::Primitive { name } => match name.as_str() {
            "int" | "int32" | "int64" | "float64" => "nxNumberSchema".to_string(),
            "float32" => "nxFloat32Schema".to_string(),
            "string" => "nxStringSchema".to_string(),
            "boolean" => "nxBooleanSchema".to_string(),
            _ => js_string("any"),
        },
        CodegenTypeRef::Nominal { reference, .. } => {
            emit_named_type_schema(current_module_id, reference, context, seen)
        }
        CodegenTypeRef::Seq { item, occ } => format!(
            "{}({})",
            occurrence_schema_helper(*occ),
            emit_type_schema_inner(current_module_id, item, context, seen)
        ),
        CodegenTypeRef::Function { .. } | CodegenTypeRef::AnyFunction { .. } => {
            "nxAnySchema".to_string()
        }
        // Host types keep the base; the constraint is checked where a value enters the site.
        CodegenTypeRef::Constrained { base, .. } => emit_type_schema_inner(
            current_module_id,
            &CodegenTypeRef::Primitive { name: base.clone() },
            context,
            seen,
        ),
    }
}

/// The schema helper that validates a host value at a suffixed site: `?` admits the empty value
/// or one item, `*` an array that may be empty, `+` an array that may not.
fn occurrence_schema_helper(occ: Occurrence) -> &'static str {
    match (occ.may_be_empty, occ.may_be_many) {
        (true, false) => "nxOptionalSchema",
        (false, true) => "nxNonEmptyArraySchema",
        _ => "nxArraySchema",
    }
}

fn emit_named_type_schema(
    current_module_id: RuntimeModuleId,
    reference: &CodegenReference,
    context: &EmitContext,
    seen: &mut FxHashSet<ReferenceKey>,
) -> String {
    let key = ReferenceKey::new(reference);
    if !seen.insert(key) {
        return js_string("any");
    }

    let schema = context
        .schema_declarations
        .get(&key)
        .map(|declaration| match &declaration.kind {
            SchemaDeclarationKind::Record { fields } => emit_record_schema(
                current_module_id,
                &declaration.reference.name,
                is_update_record_name(&declaration.reference.name),
                fields,
                context,
                seen,
            ),
            SchemaDeclarationKind::Union { cases } => emit_union_schema(
                current_module_id,
                &declaration.reference.name,
                cases,
                context,
                seen,
            ),
            SchemaDeclarationKind::Component {
                fields,
                is_abstract,
                ..
            } => {
                // Another module's component is reached through its schema where this module
                // imports it; one reached only through an alias or another type is not imported,
                // and its schema is written out here as a same-module one is.
                if !*is_abstract
                    && declaration.reference.module_id != current_module_id
                    && context.can_reach_component_schema(current_module_id, reference)
                {
                    format!(
                        "{}.element",
                        context.generated_component_name(
                            current_module_id,
                            &declaration.reference,
                            ComponentNameRole::Schema,
                        )
                    )
                } else {
                    emit_component_schema(
                        current_module_id,
                        &declaration.reference.name,
                        fields,
                        !*is_abstract,
                        context,
                        seen,
                    )
                }
            }
        })
        .unwrap_or_else(|| js_string("any"));

    seen.remove(&key);
    schema
}

/// Reads a top-level value, or names what else `reference` is, where the checker found `ty`.
fn emit_value_read(
    current_module_id: RuntimeModuleId,
    reference: &CodegenReference,
    ty: Option<&Type>,
    context: &EmitContext,
) -> String {
    let name = context.reference_name(current_module_id, reference);
    if !context.is_computed_at_read(reference) {
        return name;
    }
    let tested = context
        .optional_values_computed_at_read
        .contains(&ReferenceKey::new(reference))
        && ty.is_some_and(|ty| !ty.admits_zero());
    if tested && context.target.is_typescript() {
        // Something tested that the value is there, which TypeScript forgets of a call's result.
        format!("({name}() as Exclude<ReturnType<typeof {name}>, null | readonly never[]>)")
    } else {
        format!("{name}()")
    }
}

/// Whether `expression` is a path from a top-level value computed at each read.
fn reads_value_computed_at_read(expression: &CodegenExpression, context: &EmitContext) -> bool {
    match &expression.kind {
        CodegenExpressionKind::Identifier {
            reference: Some(reference),
            ..
        }
        | CodegenExpressionKind::Member {
            reference: Some(reference),
            ..
        } => context.is_computed_at_read(reference),
        CodegenExpressionKind::Member { base, .. } => reads_value_computed_at_read(base, context),
        _ => false,
    }
}

/// Reads a member as it is, `undefined` where a record carries no key for it.
fn emit_member_access(
    current_module_id: RuntimeModuleId,
    base: &CodegenExpression,
    member: &str,
    context: &EmitContext,
) -> String {
    // A member read of a markup formula reads the element its run gives; only the receiver runs,
    // and the formulas the element holds stay as they are.
    let receiver = emit_expression(current_module_id, base, context);
    let receiver = if context.may_be_content(base.ty.as_ref()) {
        format!("nxRunIfContent({receiver})")
    } else {
        receiver
    };
    format!("{receiver}[{}]", js_string(member))
}

/// Whether a union's case declares no fields in a union that declares no base.
fn union_case_is_constant(
    reference: &CodegenReference,
    case_name: &str,
    context: &EmitContext,
) -> bool {
    let Some(declaration) = context
        .schema_declarations
        .get(&ReferenceKey::new(reference))
    else {
        return false;
    };
    let SchemaDeclarationKind::Union { cases } = &declaration.kind else {
        return false;
    };
    cases
        .iter()
        .any(|case| case.name == case_name && case.is_constant)
}

/// The schema for a set of constant cases.
///
/// The runtime helper keeps its `nxEnumSchema` name: it describes a closed set of authored
/// strings, which is exactly what a constant union is, and renaming it would change the runtime
/// ABI without changing what it does.
fn emit_constant_case_schema(cases: &[String]) -> String {
    let cases = cases
        .iter()
        .map(|case| js_string(case))
        .collect::<Vec<_>>()
        .join(", ");
    format!("nxEnumSchema([{}])", cases)
}

fn emit_record_schema(
    current_module_id: RuntimeModuleId,
    runtime_name: &str,
    is_update: bool,
    fields: &[CodegenRecordField],
    context: &EmitContext,
    seen: &mut FxHashSet<ReferenceKey>,
) -> String {
    let fields = fields
        .iter()
        .enumerate()
        .map(|(index, field)| {
            let default_metadata = field.default.as_ref().map(|default| {
                emit_schema_field_default(current_module_id, &fields[..index], default, context)
            });
            // A field is validated at its read type, and an optional one written empty is
            // dropped, as it is from a record NX builds.
            emit_schema_field(
                current_module_id,
                &field.name,
                &field.resolved_ty,
                field.is_required,
                field.optional,
                default_metadata,
                context,
                seen,
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    let update = if is_update { ", true" } else { "" };
    format!(
        "nxNamedRecordSchema({}, [{}]{update})",
        js_string(runtime_name),
        fields
    )
}

fn emit_union_schema(
    current_module_id: RuntimeModuleId,
    runtime_name: &str,
    cases: &[CodegenUnionCase],
    context: &EmitContext,
    seen: &mut FxHashSet<ReferenceKey>,
) -> String {
    // A constant union is a closed set of authored strings, which is what an enum was.
    if !cases.is_empty() && cases.iter().all(|case| case.is_constant) {
        return emit_constant_case_schema(
            &cases
                .iter()
                .map(|case| case.name.clone())
                .collect::<Vec<_>>(),
        );
    }

    let cases = cases
        .iter()
        .map(|case| {
            // Within a mixed union a constant case is still a bare string on the wire.
            if case.is_constant {
                return emit_constant_case_schema(std::slice::from_ref(&case.name));
            }
            emit_record_schema(
                current_module_id,
                &format!("{}.{}", runtime_name, case.name),
                false,
                &case.fields,
                context,
                seen,
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!("nxUnionSchema([{}])", cases)
}

fn emit_component_schema(
    current_module_id: RuntimeModuleId,
    runtime_name: &str,
    fields: &[CodegenComponentField],
    require_all_fields: bool,
    context: &EmitContext,
    seen: &mut FxHashSet<ReferenceKey>,
) -> String {
    let fields = fields
        .iter()
        .map(|field| {
            emit_schema_field(
                current_module_id,
                &field.name,
                &field.resolved_ty,
                field.is_required || require_all_fields,
                field.optional,
                None,
                context,
                seen,
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "nxNamedRecordSchema({}, [{}])",
        js_string(runtime_name),
        fields
    )
}

fn emit_schema_field(
    current_module_id: RuntimeModuleId,
    name: &str,
    ty: &CodegenTypeRef,
    is_required: bool,
    optional: bool,
    default_metadata: Option<String>,
    context: &EmitContext,
    seen: &mut FxHashSet<ReferenceKey>,
) -> String {
    let default = default_metadata
        .map(|metadata| format!(", {}", metadata))
        .unwrap_or_default();
    let optional = if optional { ", optional: true" } else { "" };
    format!(
        "{{ name: {}, schema: {}, required: {}{}{} }}",
        js_string(name),
        emit_type_schema_inner(current_module_id, ty, context, seen),
        is_required,
        optional,
        default
    )
}

fn emit_schema_field_default(
    current_module_id: RuntimeModuleId,
    available_fields: &[CodegenRecordField],
    default: &CodegenExpression,
    context: &EmitContext,
) -> String {
    if let Some(value) = emit_schema_literal_default(default) {
        return format!("hasDefault: true, defaultValue: {}", value);
    }

    format!(
        "hasDefault: true, defaultFactory: {}",
        emit_schema_default_factory(current_module_id, available_fields, default, context)
    )
}

fn emit_schema_literal_default(default: &CodegenExpression) -> Option<String> {
    match &default.kind {
        CodegenExpressionKind::Literal(literal) => Some(emit_literal(literal)),
        CodegenExpressionKind::UnionCase {
            case_name,
            is_constant: true,
            ..
        } => Some(js_string(case_name)),
        CodegenExpressionKind::Array(elements) => elements
            .iter()
            .map(emit_schema_literal_default)
            .collect::<Option<Vec<_>>>()
            .map(|values| format!("[{}]", values.join(", "))),
        _ => None,
    }
}

fn emit_schema_default_factory(
    current_module_id: RuntimeModuleId,
    available_fields: &[CodegenRecordField],
    default: &CodegenExpression,
    context: &EmitContext,
) -> String {
    let bindings = available_fields
        .iter()
        .map(|field| {
            format!(
                "const {} = __nx_record{};",
                safe_identifier(&field.name),
                member_access(&field.name)
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    format!(
        "(__nx_record) => {{ {} return {}; }}",
        bindings,
        emit_expression(current_module_id, default, context)
    )
}

/// The TypeScript spelling of an item type under an occurrence: `T | NxEmpty` for `?`, since an
/// empty value is `[]` in generated code and may be `null` from a host, and a readonly array for
/// `+` and `*`.
fn emit_occurrence_type(item: String, occ: Occurrence) -> String {
    if occ.may_be_many {
        emit_array_type(item)
    } else if item == "unknown" {
        // An erased type parameter already admits everything.
        item
    } else {
        format!("{item} | NxEmpty")
    }
}

/// The empty value at an optional field: `nxEmpty` where the read type is `T?`, and a plain empty
/// array where it is `T*`, which TypeScript reads as an array.
fn empty_value_at(declared: &CodegenTypeRef) -> &'static str {
    if admits_many(declared) {
        "[]"
    } else {
        "nxEmpty"
    }
}

/// Lifts a value written at a `+` or `*` site to the sequence the site binds, as the interpreter's
/// coercion does: an exactly-one value becomes a one-item array, a value that may be empty
/// becomes its items, and a sequence stays itself.
fn lift_to_declared_occurrence(
    value: String,
    expression: &CodegenExpression,
    declared: &CodegenTypeRef,
) -> String {
    lift_to_many(value, expression, admits_many(declared))
}

/// A function body or a value's initializer, lifted to the declared type's occurrence where there
/// is one.
fn emit_declared_result(
    current_module_id: RuntimeModuleId,
    expression: &CodegenExpression,
    declared: Option<&CodegenTypeRef>,
    context: &EmitContext,
) -> String {
    let value = emit_expression(current_module_id, expression, context);
    match declared {
        Some(declared) => lift_to_declared_occurrence(value, expression, declared),
        None => value,
    }
}

/// Whether a resolved type admits more than one item. Aliases are resolved, so `type Ints = int+`
/// answers as `int+` does.
fn admits_many(ty: &CodegenTypeRef) -> bool {
    matches!(ty, CodegenTypeRef::Seq { occ, .. } if occ.admits_many())
}

/// Lifts a value to a sequence where `many` says the site binds one, and leaves it alone
/// otherwise; see [`lift_to_declared_occurrence`].
fn lift_to_many(value: String, expression: &CodegenExpression, many: bool) -> String {
    if !many {
        return value;
    }
    match expression.ty.as_ref() {
        // A join of an item with a sequence, `xs ?? 5` or `if c { xs } else { 5 }`, is already a
        // sequence: the checker wraps the branch that supplies the item as a sequence of one.
        Some(ty) if ty.admits_many() || ty.is_empty_type() => value,
        Some(ty) if ty.admits_zero() => format!("[{value}].flat()"),
        Some(_) => format!("[{value}]"),
        None => value,
    }
}

fn emit_type_ref(
    current_module_id: RuntimeModuleId,
    ty: &TypeRef,
    module: &CodegenModule,
    context: &EmitContext,
) -> String {
    match ty {
        TypeRef::Name(name) => emit_named_type(current_module_id, name.as_str(), module, context),
        TypeRef::Applied { name, args } => {
            emit_applied_type(module, name.as_str(), args, context, &|inner| {
                emit_type_ref(current_module_id, inner, module, context)
            })
        }
        TypeRef::Seq { inner, occ } => emit_occurrence_type(
            emit_type_ref(current_module_id, inner, module, context),
            *occ,
        ),
        TypeRef::Function {
            params,
            return_type,
        } => emit_function_type(
            params.iter().map(|param| {
                (
                    param.name.as_str(),
                    emit_type_ref(
                        current_module_id,
                        &param.ty.read_type(param.optional),
                        module,
                        context,
                    ),
                )
            }),
            emit_type_ref(current_module_id, return_type, module, context),
        ),
        TypeRef::AnyFunction { .. } => emit_any_function_type(),
        // A generated host type keeps the base type.
        TypeRef::Constrained { base, .. } => {
            emit_type_ref(current_module_id, base, module, context)
        }
    }
}

fn emit_type(
    current_module_id: RuntimeModuleId,
    ty: &Type,
    module: &CodegenModule,
    context: &EmitContext,
) -> String {
    match ty {
        Type::Primitive(primitive) => emit_primitive_type(*primitive),
        Type::Seq { item, occ } => {
            emit_occurrence_type(emit_type(current_module_id, item, module, context), *occ)
        }
        Type::Function { params, ret } => emit_function_type(
            params.iter().map(|param| {
                (
                    param.name.as_str(),
                    emit_type(current_module_id, &param.read_type(), module, context),
                )
            }),
            emit_type(current_module_id, ret, module, context),
        ),
        Type::AnyFunction { .. } => emit_any_function_type(),
        Type::Constrained { base, .. } => emit_primitive_type(*base),
        Type::Named(named) => {
            let reference =
                context.declared_type(current_module_id, named.name.as_str(), named.origin());
            let base = match reference.as_ref() {
                Some(reference) => emit_declared_type(current_module_id, reference, context),
                None => emit_named_type(current_module_id, named.name.as_str(), module, context),
            };
            emit_instantiation(base, reference.as_ref(), named.args(), context, &|arg| {
                emit_type(current_module_id, arg, module, context)
            })
        }
        Type::Union(union_ty) => {
            let name = union_ty.name.as_str();
            match context.declared_type(current_module_id, name, union_ty.origin()) {
                Some(reference) => emit_declared_type(current_module_id, &reference, context),
                None => safe_identifier(name),
            }
        }
        Type::UnionCase(case_ty) => {
            let name = case_ty.union.as_str();
            let Some(reference) = context.declared_type(current_module_id, name, case_ty.origin())
            else {
                return union_case_type_name(name, case_ty.case.as_str());
            };
            // A constant case has no record type of its own, so it is named by its union — which
            // is also what the enum spelling produced for a member.
            if union_case_is_constant(&reference, case_ty.case.as_str(), context) {
                return emit_declared_type(current_module_id, &reference, context);
            }
            context.union_case_type(current_module_id, &reference, case_ty.case.as_str())
        }
        // A component type parameter is a type only inside the declaring component. Emitted
        // code receives the component's values dynamically and has nothing to bind it to, so
        // it is erased to the host's top type.
        Type::Parameter(_) => "unknown".to_string(),
        Type::ContextualName(_) | Type::PendingUnits | Type::Unknown | Type::Error => {
            "unknown".to_string()
        }
    }
}

fn emit_array_type(element: String) -> String {
    if should_parenthesize_array_element_type(&element) {
        format!("readonly ({})[]", element)
    } else {
        format!("readonly {}[]", element)
    }
}

fn should_parenthesize_array_element_type(element: &str) -> bool {
    element.contains(" | ") || element.starts_with("readonly ") || element.contains("=>")
}

fn emit_named_type(
    current_module_id: RuntimeModuleId,
    name: &str,
    _module: &CodegenModule,
    context: &EmitContext,
) -> String {
    match name {
        "int" | "int32" | "int64" | "float32" | "float64" => "number".to_string(),
        "string" => "string".to_string(),
        "boolean" => "boolean".to_string(),
        // A bundle of environment overrides, as `nxEnvUpdate` makes it.
        "env.Update" => {
            "{ readonly $type: \"env.Update\"; readonly $entries: readonly unknown[] }".to_string()
        }
        // `void` is not an NX type name and no longer a type in the checker either, so a `void`
        // here is a user declaration and falls through to the reference lookup.
        _ => context
            .type_reference(current_module_id, name)
            .map(|reference| emit_declared_type(current_module_id, &reference, context))
            .unwrap_or_else(|| match name {
                "object" => name.to_string(),
                // The type of an element with no declaration is its tag, which names nothing here.
                _ => "Record<string, any>".to_string(),
            }),
    }
}

/// The type `reference` declares, as the current module names it.
fn emit_declared_type(
    current_module_id: RuntimeModuleId,
    reference: &CodegenReference,
    context: &EmitContext,
) -> String {
    if reference.kind == ResolvedItemKind::Component {
        match context.component(reference) {
            Some(component) if !component.is_abstract => {
                return context.generated_component_name(
                    current_module_id,
                    reference,
                    ComponentNameRole::Element,
                )
            }
            Some(_) => return "unknown".to_string(),
            None => {}
        }
    }
    context.reference_name(current_module_id, reference)
}

fn emit_primitive_type(primitive: Primitive) -> String {
    match primitive {
        Primitive::Int
        | Primitive::Int32
        | Primitive::Int64
        | Primitive::Float32
        | Primitive::Float64 => "number".to_string(),
        Primitive::String => "string".to_string(),
        Primitive::Boolean => "boolean".to_string(),
        // TypeScript spells the bottom type, and `readonly never[]` is exactly what an empty list
        // is. Reaching here at all takes an unannotated binding, which is reported before code is
        // generated, so this is the honest rendering rather than a load-bearing one.
        Primitive::Never => "never".to_string(),
    }
}

/// True when a `for` iterable's static type holds at most one item (`T` or `T?`).
fn iterates_at_most_one(iterable: &CodegenExpression) -> bool {
    iterable.ty.as_ref().is_some_and(|ty| !ty.admits_many())
}

fn emit_expression(
    current_module_id: RuntimeModuleId,
    expression: &CodegenExpression,
    context: &EmitContext,
) -> String {
    match &expression.kind {
        CodegenExpressionKind::Literal(literal) => emit_literal(literal),
        CodegenExpressionKind::Identifier { name, reference } => reference
            .as_ref()
            .map(|reference| {
                emit_value_read(
                    current_module_id,
                    reference,
                    expression.ty.as_ref(),
                    context,
                )
            })
            .unwrap_or_else(|| safe_identifier(name)),
        // A division or remainder goes through a helper: integer division truncates, which
        // JavaScript's `/` does not, and a zero divisor is a runtime error on every other backend
        // rather than `Infinity` or `NaN`. A `float32` quotient is rounded like any `float32`
        // operation; a remainder is exact and needs no rounding.
        CodegenExpressionKind::Binary {
            lhs,
            op: op @ (BinOp::Div | BinOp::Mod),
            rhs,
        } => {
            let helper = match op {
                BinOp::Mod => "nxMod",
                _ if is_integer_type(expression.ty.as_ref()) => "nxIntDiv",
                _ => "nxDiv",
            };
            let text = format!(
                "{helper}({}, {})",
                emit_expression(current_module_id, lhs, context),
                emit_expression(current_module_id, rhs, context)
            );
            if helper == "nxDiv"
                && matches!(expression.ty, Some(Type::Primitive(Primitive::Float32)))
            {
                format!("Math.fround({text})")
            } else {
                text
            }
        }
        // `==` is structural: sequences compare by their items, records by their fields, an item
        // equals a sequence of one, and every spelling of the empty value is the one empty. Only
        // two exactly-one primitives compare as JavaScript's `===` would.
        CodegenExpressionKind::Binary {
            lhs,
            op: op @ (BinOp::Eq | BinOp::Ne),
            rhs,
        } if !equality_is_primitive(lhs, rhs) => {
            // Equality compares what placing would give: the formulas placing would run are run.
            let operand = |operand: &CodegenExpression| {
                let text = emit_expression(current_module_id, operand, context);
                if context.may_hold_content(operand.ty.as_ref()) {
                    format!("nxPlaceOutput({text})")
                } else {
                    text
                }
            };
            format!(
                "{}nxValuesEqual({}, {})",
                if *op == BinOp::Ne { "!" } else { "" },
                operand(lhs),
                operand(rhs)
            )
        }
        CodegenExpressionKind::Binary { lhs, op, rhs } => {
            let text = format!(
                "({} {} {})",
                emit_expression(current_module_id, lhs, context),
                binop_text(*op),
                emit_expression(current_module_id, rhs, context)
            );
            // A `float32` is carried as a `number`, so `float32` arithmetic is the `number`
            // operation rounded to the nearest `float32`, which is the `float32` operation itself.
            // A remainder is exact and needs no rounding.
            let float32 = matches!(
                expression.ty,
                Some(Type::Primitive(Primitive::Float32))
            );
            if float32 && matches!(op, BinOp::Add | BinOp::Sub | BinOp::Mul) {
                format!("Math.fround{text}")
            } else {
                text
            }
        }
        CodegenExpressionKind::Unary { op, expr } => format!(
            "({}{})",
            unop_text(*op),
            emit_expression(current_module_id, expr, context)
        ),
        // Both operands are strings, so JavaScript's `+` joins them.
        CodegenExpressionKind::Concat { lhs, rhs } => format!(
            "({} + {})",
            emit_expression(current_module_id, lhs, context),
            emit_expression(current_module_id, rhs, context)
        ),
        // `String()` is the ECMAScript number-to-string conversion, which is the canonical text
        // form by definition. A `float32` is carried as the `number` it widens to, so it goes
        // through the helper that prints the shortest digits that round-trip as a `float32`.
        CodegenExpressionKind::ToText { expr, ty } => format!(
            "{}({})",
            match ty {
                nx_hir::ast::PrimitiveType::Float32 => "nxFloat32Text",
                _ => "String",
            },
            emit_expression(current_module_id, expr, context)
        ),
        // An argument is lifted to its parameter's occurrence, as the interpreter binds it: an
        // item passed where the parameter is `+` or `*` becomes a sequence of one.
        // An argument left out is `undefined`, which a JavaScript default parameter replaces.
        CodegenExpressionKind::Call { callee, args } => {
            let params = referenced_function_params(callee, context);
            format!(
                "{}({})",
                emit_expression(current_module_id, callee, context),
                args.iter()
                    .enumerate()
                    .map(|(index, arg)| {
                        let Some(arg) = arg else {
                            return "undefined".to_string();
                        };
                        let value = emit_expression(current_module_id, arg, context);
                        match params.and_then(|params| params.get(index)) {
                            Some(param) => {
                                lift_to_declared_occurrence(value, arg, &param.resolved_ty)
                            }
                            None => value,
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }
        CodegenExpressionKind::StandardColor { op, args } => format!("nxStandardColor({}, [{}])", op, args.iter().map(|arg| emit_expression(current_module_id,arg,context)).collect::<Vec<_>>().join(", ")),
        CodegenExpressionKind::StandardMath { op, args } => format!("nxStandardMath({}, [{}])", *op as u8, args.iter().map(|arg| emit_expression(current_module_id, arg, context)).collect::<Vec<_>>().join(", ")),
        CodegenExpressionKind::IntrinsicCall {
            intrinsic,
            args,
            field_order,
        } => {
            let mut emitted_args = args
                .iter()
                .map(|arg| emit_expression(current_module_id, arg, context))
                .collect::<Vec<_>>();
            // `changed` lists fields in declaration order, which the runtime helper cannot know
            // from the value alone once updates have been merged, so the order is passed along.
            if let Some(order) = field_order {
                emitted_args.push(format!(
                    "[{}]",
                    order.iter().map(|name| js_string(name)).collect::<Vec<_>>().join(", ")
                ));
            }
            format!(
                "{}({})",
                intrinsic_runtime_helper(*intrinsic),
                emitted_args.join(", ")
            )
        }
        CodegenExpressionKind::If {
            condition,
            then_branch,
            else_branch,
        } => format!(
            "({} ? {} : {})",
            emit_expression(current_module_id, condition, context),
            emit_expression(current_module_id, then_branch, context),
            else_branch
                .as_ref()
                .map(|expr| emit_expression(current_module_id, expr, context))
                // A missing `else` is an `else { }`, so the untaken branch is the empty sequence.
                // Where the value is collected, `.flat()` splices it away; where it is bound, an
                // empty array is what a sequence-typed site expects. `nxEmpty` is that array typed
                // `readonly never[]`, which TypeScript drops from `T | NxEmpty` when it infers `T`.
                .unwrap_or_else(|| "nxEmpty".to_string())
        ),
        CodegenExpressionKind::Match { scrutinee, arms, else_branch } => {
            let mut code = format!("(() => {{ const __nx$match = {}; ", emit_expression(current_module_id, scrutinee, context));
            // A pattern that tests fields tests the markup a formula's run gives, so the formula
            // runs, once, when the first such pattern is reached; any other pattern answers from
            // the formula as it is.
            let tests_fields = |pattern: &CodegenExpression| {
                matches!(
                    pattern.kind,
                    CodegenExpressionKind::Record { .. }
                        | CodegenExpressionKind::UnionCase { .. }
                        | CodegenExpressionKind::ComponentDescriptor(_)
                        | CodegenExpressionKind::Element(_)
                )
            };
            let runs_formula = context.may_be_content(scrutinee.ty.as_ref())
                && arms.iter().flat_map(|arm| &arm.patterns).any(tests_fields);
            if runs_formula {
                code.push_str(if context.target.is_typescript() { "let __nx$fields: any; " } else { "let __nx$fields; " });
            }
            // An arm declares the value it matched again, as the case it found. One computed at
            // each read stays a function there, since the arm can read it in another environment.
            let (read, computed_at_read) = match &scrutinee.kind {
                _ if !context.target.is_typescript() => (None, false),
                CodegenExpressionKind::Identifier { reference: Some(reference), .. }
                | CodegenExpressionKind::Member { reference: Some(reference), .. } =>
                    (Some(context.reference_name(current_module_id, reference)), context.is_computed_at_read(reference)),
                CodegenExpressionKind::Identifier { name, reference: None } => (Some(safe_identifier(name)), false),
                _ => (None, false),
            };
            if let (Some(name), true) = (&read, computed_at_read) {
                code.push_str(&format!("const __nx$read = {name}; "));
            }
            for arm in arms {
                let tests = arm.patterns.iter().map(|pattern| {
                    // Union payload patterns compare just the case, without constructing its
                    // required fields or evaluating its defaults.
                    if let CodegenExpressionKind::IntervalPattern { ty: CodegenTypeRef::Constrained { base, interval } } = &pattern.kind {
                        let float = base.starts_with("float");
                        let mut tests = vec!["typeof __nx$match === \"number\"".to_string(), "!Number.isNaN(__nx$match)".to_string()];
                        if let Some(end) = interval.low {
                            tests.push(format!("__nx$match {} {}", if end.exclusive { ">" } else { ">=" }, nx_hir::ast::spell_bound(end.value.0, float)));
                        }
                        if let Some(end) = interval.high {
                            tests.push(format!("__nx$match {} {}", if end.exclusive { "<" } else { "<=" }, nx_hir::ast::spell_bound(end.value.0, float)));
                        }
                        return format!("({})", tests.join(" && "));
                    }
                    let pattern_value = match &pattern.kind {
                        CodegenExpressionKind::UnionCase { union_reference, case_name, is_constant: false, .. } =>
                            format!("({{ {} }})", context.type_tag_entry(&format!("{}.{}", union_reference.name, case_name))),
                        _ => emit_expression(current_module_id, pattern, context),
                    };
                    if runs_formula && tests_fields(pattern) {
                        format!("nxPatternMatches(__nx$fields ??= nxRunIfContent(__nx$match), {pattern_value})")
                    } else {
                        format!("nxPatternMatches(__nx$match, {pattern_value})")
                    }
                }).collect::<Vec<_>>().join(" || ");
                let types = arm.patterns.iter().filter_map(|pattern| match &pattern.kind {
                    CodegenExpressionKind::UnionCase { union_reference, case_name, is_constant: false, .. } =>
                        Some(format!("{{ readonly $type: {} }}", js_string(&format!("{}.{}", union_reference.name, case_name)))),
                    _ => None,
                }).collect::<Vec<_>>().join(" | ");
                let narrowing = match &read {
                    Some(name) if !types.is_empty() && computed_at_read =>
                        format!("const {name} = __nx$read as () => Extract<ReturnType<typeof __nx$read>, {types}>; "),
                    Some(name) if !types.is_empty() =>
                        format!("const {name} = __nx$match as Extract<typeof __nx$match, {types}>; "),
                    _ => String::new(),
                };
                code.push_str(&format!("if ({tests}) {{ {narrowing}return {}; }} ", emit_expression(current_module_id, &arm.body, context)));
            }
            // Without `else`, no arm matching gives the empty value. The site's type comes from
            // NX: `T?` for a partial match, and `T` for one that covers every case, where the
            // fallthrough is unreachable, so TypeScript is told it is `never`.
            let otherwise = else_branch.as_ref().map(|branch| emit_expression(current_module_id, branch, context))
                .unwrap_or_else(|| if context.target.is_typescript() { "(nxEmpty as never)" } else { "nxEmpty" }.to_string());
            code.push_str(&format!("return {otherwise}; }})()"));
            code
        }
        CodegenExpressionKind::NamedCall { callee, args } => {
            let params = referenced_function_params(callee, context).expect("validated declared named call");
            let input = emit_property_bag(current_module_id, args, &[], context);
            let arguments = params.iter().map(|param| {
                let key = js_string(&param.name);
                let value = format!("__nx$args[{key}]");
                let value = if admits_many(&param.resolved_ty) { format!("nxItems({value})") } else { value };
                format!("Object.prototype.hasOwnProperty.call(__nx$args, {key}) ? {value} : undefined")
            }).collect::<Vec<_>>().join(", ");
            format!("(() => {{ const __nx$callee = {}; const __nx$args = {input}; return __nx$callee({arguments}); }})()",
                emit_expression(current_module_id, callee, context))
        }
        CodegenExpressionKind::EnvRead { reference } => format!(
            "nxEnvRead({})",
            context.reference_name(current_module_id, reference)
        ),
        CodegenExpressionKind::Provide { overrides, body } => format!(
            "nxProvide({}, () => {})",
            emit_env_overrides(current_module_id, overrides, context),
            emit_expression(current_module_id, body, context)
        ),
        CodegenExpressionKind::EnvUpdate { base, overrides } => match base {
            Some(base) => format!(
                "nxEnvUpdate({}, {})",
                emit_env_overrides(current_module_id, overrides, context),
                emit_expression(current_module_id, base, context)
            ),
            None => format!(
                "nxEnvUpdate({})",
                emit_env_overrides(current_module_id, overrides, context)
            ),
        },
        CodegenExpressionKind::IntervalPattern { .. } => {
            "nxRuntimeError(\"numeric patterns are not supported by executable source codegen yet\")"
                .to_string()
        }
        CodegenExpressionKind::ConstraintCheck { operand, ty, site } => {
            let CodegenTypeRef::Constrained { base, interval } = ty else {
                return emit_expression(current_module_id, operand, context);
            };
            let float = base.starts_with("float");
            let end = |end: Option<nx_hir::ast::IntervalEnd>| match end {
                Some(end) => nx_hir::ast::spell_bound(end.value.0, float),
                None => "null".to_string(),
            };
            let flags = i64::from(interval.low.is_some_and(|end| end.exclusive))
                + 2 * i64::from(interval.high.is_some_and(|end| end.exclusive));
            format!(
                "nxCheckConstraint({}, {}, {}, {}, {})",
                emit_expression(current_module_id, operand, context),
                end(interval.low),
                end(interval.high),
                flags,
                js_string(site)
            )
        }
        CodegenExpressionKind::Let { name, value, body } => format!(
            "(() => {{ const {} = {}; return {}; }})()",
            safe_identifier(name),
            emit_expression(current_module_id, value, context),
            emit_expression(current_module_id, body, context)
        ),
        CodegenExpressionKind::Block {
            statements,
            expression,
        } => emit_block(
            current_module_id,
            statements,
            expression.as_deref(),
            context,
        ),
        CodegenExpressionKind::Array(elements) => {
            emit_sequence_items(current_module_id, elements, context)
        }
        // The key is not evaluated: JavaScript evaluates a `for` only for its value, which the key
        // does not change.
        CodegenExpressionKind::For {
            item,
            index,
            iterable,
            body,
            over_range,
            key: _,
        } => {
            let index_name = index.as_deref().unwrap_or("_index");
            // A range is not a JavaScript iterable, so counting it is a helper that takes the
            // callback rather than an array that is then mapped. Only the call around the callback
            // differs, so the body is emitted once either way.
            // A `for` concatenates what its body yields, so each iteration is spliced on the same
            // terms as an item of a braced value list: `flatMap` splices a list-valued body and
            // drops an iteration that contributed nothing, and `nxRangeMap` collects results that
            // one `flat` splices the same way.
            // `nxItems` iterates a sequence's items and an optional's one item, or nothing. A
            // `for` over a value that holds at most one item yields its body's value unchanged
            // (`nxForOne`), so an item stays an item rather than a one-element array.
            let (open, close) = if *over_range {
                ("nxRangeMap(", ", ")
            } else if iterates_at_most_one(iterable) {
                ("nxForOne(", ", ")
            } else {
                ("nxItems(", ").flatMap(")
            };
            let tail = if *over_range { ".flat()" } else { "" };
            format!(
                "{}{}{}({}, {}) => {}){tail}",
                open,
                emit_expression(current_module_id, iterable, context),
                close,
                safe_identifier(item),
                safe_identifier(index_name),
                emit_expression(current_module_id, body, context)
            )
        }
        CodegenExpressionKind::Index { base, index } => format!(
            "{}[{}]",
            emit_expression(current_module_id, base, context),
            emit_expression(current_module_id, index, context)
        ),
        CodegenExpressionKind::Member {
            base,
            member,
            reference,
        } => reference
            .as_ref()
            .map(|reference| {
                emit_value_read(
                    current_module_id,
                    reference,
                    expression.ty.as_ref(),
                    context,
                )
            })
            .unwrap_or_else(|| {
                let access = emit_member_access(current_module_id, base, member, context);
                // A record carries no key for an empty optional field, so a read of a field
                // that admits zero is the empty value where the key is absent.
                if expression.ty.as_ref().is_some_and(Type::admits_zero) {
                    format!("({access} ?? nxEmpty)")
                } else if context.target.is_typescript()
                    && reads_value_computed_at_read(base, context)
                    && context.has_optional_field(current_module_id, base.ty.as_ref(), member)
                {
                    // Something tested the field, which TypeScript forgets of a call's result.
                    format!("{access}!")
                } else {
                    access
                }
            }),
        CodegenExpressionKind::OptionalMember { base, member } => {
            let receiver = emit_expression(current_module_id, base, context);
            let receiver = if context.may_be_content(base.ty.as_ref()) {
                format!("nxRunIfContent({receiver})")
            } else {
                receiver
            };
            format!("nxStep({receiver}, {})", js_string(member))
        }
        CodegenExpressionKind::Exists { operand } => {
            // `nxExists` takes an absent key as empty, so a member needs no fallback for one, and
            // without it TypeScript narrows the later reads of the same path.
            let value = match &operand.kind {
                CodegenExpressionKind::Member {
                    base,
                    member,
                    reference: None,
                } => emit_member_access(current_module_id, base, member, context),
                _ => emit_expression(current_module_id, operand, context),
            };
            format!("nxExists({value})")
        }
        // The fallback is a thunk, so it runs only when the left operand is empty. It is the
        // value itself, as in the interpreter; a `+` or `*` site it reaches lifts it there.
        CodegenExpressionKind::Coalesce { lhs, rhs } => format!(
            "nxCoalesce({}, () => {})",
            emit_expression(current_module_id, lhs, context),
            emit_expression(current_module_id, rhs, context)
        ),
        CodegenExpressionKind::UnionCase {
            union_reference,
            case_name,
            fields,
            properties,
            content_field,
            content,
            is_constant,
            union_is_constant,
        } => {
            if *union_is_constant {
                // The union emitted a frozen value object, so the case is reached through it —
                // exactly as an enum member was.
                let union_name = context.reference_name(current_module_id, union_reference);
                format!("{}{}", union_name, member_access(case_name))
            } else if *is_constant {
                // A constant case of a mixed union has no value object to reach through, and
                // carries nothing beyond its name.
                js_string(case_name)
            } else {
                emit_union_case_object(
                    current_module_id,
                    union_reference,
                    case_name,
                    fields,
                    properties,
                    content_field.as_deref(),
                    content,
                    context,
                )
            }
        }
        CodegenExpressionKind::Record {
            name,
            reference,
            fields,
            properties,
            content_field,
            content,
            is_update,
        } => {
            if *is_update {
                // An update record keeps absent fields absent, so only what was supplied is
                // emitted, and a present empty field is `null`: the one place the canonical
                // encoding writes it, because key presence is what carries "cleared".
                emit_update_record_object(current_module_id, name, fields, properties, context)
            } else {
                emit_record_object(
                    current_module_id,
                    name,
                    reference.as_ref(),
                    fields,
                    properties,
                    content_field.as_deref(),
                    content,
                    context,
                )
            }
        }
        CodegenExpressionKind::ComponentDescriptor(descriptor) if descriptor.deferred => {
            let markup = emit_component_descriptor(current_module_id, descriptor, context);
            emit_content(current_module_id, expression, markup, context)
        }
        CodegenExpressionKind::Element(element) if element.deferred => {
            let markup = emit_element(current_module_id, element, context);
            emit_content(current_module_id, expression, markup, context)
        }
        CodegenExpressionKind::ComponentDescriptor(descriptor) => {
            emit_component_descriptor(current_module_id, descriptor, context)
        }
        CodegenExpressionKind::Element(element) => {
            emit_element(current_module_id, element, context)
        }
        CodegenExpressionKind::Unsupported(unsupported) => {
            format!("nxRuntimeError({})", js_string(&unsupported.message))
        }
        CodegenExpressionKind::ActionHandler(_) => {
            unreachable!("validate_source_codegen_program refuses handlers before emission")
        }
    }
}

fn emit_update_record_object(
    current_module_id: RuntimeModuleId,
    name: &str,
    fields: &[CodegenRecordField],
    properties: &[CodegenProperty],
    context: &EmitContext,
) -> String {
    if properties.iter().any(|property| property.spread) {
        let bag = emit_property_bag(current_module_id, properties, &[], context);
        let mut code = format!(
            "(() => {{ const __nx$patch{} = {bag}; ",
            context.bag_annotation()
        );
        for field in fields {
            let key = js_string(&field.name);
            let value = if admits_many(&field.resolved_ty) {
                format!("nxItems(__nx$patch[{key}])")
            } else {
                format!("__nx$patch[{key}]")
            };
            let value = if field.optional {
                format!("nxCleared({value})")
            } else {
                value
            };
            code.push_str(&format!("if (Object.prototype.hasOwnProperty.call(__nx$patch, {key})) __nx$patch[{key}] = {value}; "));
        }
        code.push_str(&format!(
            "return {{ {}, ...__nx$patch }}; }})()",
            context.type_tag_entry(name)
        ));
        return code;
    }
    let mut entries = vec![context.type_tag_entry(name)];
    entries.extend(properties.iter().map(|property| {
        let field = fields.iter().find(|field| field.name == property.name);
        let value = emit_expression(current_module_id, &property.value, context);
        let value = match field {
            Some(field) => lift_to_declared_occurrence(value, &property.value, &field.resolved_ty),
            None => value,
        };
        // Only a clearable field — one whose target is optional — can be written empty, and a
        // present empty field is `null` on the wire.
        if field.is_none_or(|field| field.optional) {
            format!("{}: nxCleared({})", safe_object_key(&property.name), value)
        } else {
            format!("{}: {}", safe_object_key(&property.name), value)
        }
    }));
    format!("({{ {} }})", entries.join(", "))
}

fn emit_record_object(
    current_module_id: RuntimeModuleId,
    name: &str,
    reference: Option<&CodegenReference>,
    fields: &[CodegenRecordField],
    properties: &[CodegenProperty],
    content_field: Option<&str>,
    content: &[CodegenExpression],
    context: &EmitContext,
) -> String {
    let content_binds_many = content_field
        .and_then(|content_field| fields.iter().find(|field| field.name == content_field))
        .is_some_and(|field| admits_many(&field.resolved_ty));
    let extra_properties = content_extra_properties(
        current_module_id,
        properties,
        content_field,
        content,
        content_binds_many,
        context,
    );
    emit_materialized_record_object(
        current_module_id,
        name,
        reference.and_then(|reference| context.literal_pin(current_module_id, reference, None)),
        fields,
        properties,
        extra_properties,
        context,
    )
}

fn emit_component_descriptor(
    current_module_id: RuntimeModuleId,
    descriptor: &CodegenComponentDescriptor,
    context: &EmitContext,
) -> String {
    let mut extra_properties = Vec::new();
    if let Some(content_field) = descriptor.content_field.as_deref() {
        if !descriptor.content.is_empty()
            && !descriptor
                .properties
                .iter()
                .any(|property| property.name == content_field)
        {
            let binds_many = context
                .component(&descriptor.component)
                .and_then(|component| {
                    component
                        .props
                        .iter()
                        .find(|field| field.name == content_field)
                })
                .is_some_and(|field| admits_many(&field.resolved_ty));
            extra_properties.push((
                content_field.to_string(),
                emit_content_value(current_module_id, &descriptor.content, binds_many, context),
            ));
        }
    }
    if descriptor.properties.iter().any(|property| property.spread) {
        let bag = emit_property_bag(
            current_module_id,
            &descriptor.properties,
            &extra_properties,
            context,
        );
        let callee = context.reference_name(current_module_id, &descriptor.component);
        let mut code = format!(
            "(() => {{ const __nx$props{} = {bag}; ",
            context.bag_annotation()
        );
        if let Some(component) = context.component(&descriptor.component) {
            for field in &component.props {
                if admits_many(&field.resolved_ty) {
                    let key = js_string(&field.name);
                    code.push_str(&format!("if (Object.prototype.hasOwnProperty.call(__nx$props, {key})) __nx$props[{key}] = nxItems(__nx$props[{key}]); "));
                }
            }
        }
        let props = if context.target.is_typescript() {
            format!("(__nx$props as Parameters<typeof {callee}>[0])")
        } else {
            "__nx$props".to_string()
        };
        code.push_str(&format!("return {callee}({props}); }})()"));
        return code;
    }
    let mut explicit_properties = explicit_property_values(
        current_module_id,
        &descriptor.properties,
        extra_properties,
        &|name| {
            context
                .component(&descriptor.component)
                .and_then(|component| component.props.iter().find(|field| field.name == name))
                .map(|field| field.resolved_ty.clone())
        },
        context,
    );
    explicit_properties.sort_by(|lhs, rhs| lhs.0.cmp(&rhs.0));

    let properties = explicit_properties
        .iter()
        .map(|(name, value)| format!("{}: {}", safe_object_key(name), value))
        .collect::<Vec<_>>()
        .join(", ");
    let component_name = context.reference_name(current_module_id, &descriptor.component);
    // Concrete component functions construct atomic descriptors; schemas/render helpers are the
    // explicit component-entry path that evaluates normal component bodies.
    format!("{}({{ {} }})", component_name, properties)
}

fn emit_union_case_object(
    current_module_id: RuntimeModuleId,
    union_reference: &CodegenReference,
    case_name: &str,
    fields: &[CodegenRecordField],
    properties: &[CodegenProperty],
    content_field: Option<&str>,
    content: &[CodegenExpression],
    context: &EmitContext,
) -> String {
    let content_binds_many = content_field
        .and_then(|content_field| fields.iter().find(|field| field.name == content_field))
        .is_some_and(|field| admits_many(&field.resolved_ty));
    let extra_properties = content_extra_properties(
        current_module_id,
        properties,
        content_field,
        content,
        content_binds_many,
        context,
    );
    emit_materialized_record_object(
        current_module_id,
        &format!("{}.{}", union_reference.name, case_name),
        context.literal_pin(current_module_id, union_reference, Some(case_name)),
        fields,
        properties,
        extra_properties,
        context,
    )
}

fn content_extra_properties(
    current_module_id: RuntimeModuleId,
    properties: &[CodegenProperty],
    content_field: Option<&str>,
    content: &[CodegenExpression],
    content_binds_many: bool,
    context: &EmitContext,
) -> Vec<(String, String)> {
    let mut extra_properties = Vec::new();
    if let Some(content_field) = content_field {
        if !content.is_empty()
            && !properties
                .iter()
                .any(|property| property.name == content_field)
        {
            extra_properties.push((
                content_field.to_string(),
                emit_content_value(current_module_id, content, content_binds_many, context),
            ));
        }
    }
    extra_properties
}

fn emit_materialized_record_object(
    current_module_id: RuntimeModuleId,
    type_name: &str,
    pin: Option<String>,
    fields: &[CodegenRecordField],
    properties: &[CodegenProperty],
    extra_properties: Vec<(String, String)>,
    context: &EmitContext,
) -> String {
    if properties.iter().any(|property| property.spread) {
        let bag = emit_property_bag(current_module_id, properties, &extra_properties, context);
        let mut code = format!(
            "(() => {{ const __nx$input{} = {bag}; const __nx$rest = {{ ...__nx$input }}; ",
            context.bag_annotation()
        );
        let mut entries = vec![context.type_tag_entry(type_name)];
        for (index, field) in fields.iter().enumerate() {
            let key = js_string(&field.name);
            let fallback = field
                .default
                .as_ref()
                .map(|default| {
                    let mut references = FxHashSet::default();
                    visit_expression(default, &mut |expression| {
                        if let CodegenExpressionKind::Identifier {
                            name,
                            reference: None,
                        } = &expression.kind
                        {
                            references.insert(name.clone());
                        }
                    });
                    let bindings = fields[..index]
                        .iter()
                        .enumerate()
                        .filter(|(_, field)| references.contains(&field.name))
                        .map(|(index, field)| {
                            format!(
                                "const {} = __nx$field_{index}; ",
                                safe_identifier(&field.name)
                            )
                        })
                        .collect::<String>();
                    let value = emit_expression(current_module_id, default, context);
                    let value = if bindings.is_empty() {
                        value
                    } else {
                        format!("(() => {{ {bindings}return {value}; }})()")
                    };
                    lift_to_declared_occurrence(value, default, &field.resolved_ty)
                })
                .unwrap_or_else(|| empty_value_at(&field.resolved_ty).to_string());
            let written = if admits_many(&field.resolved_ty) {
                format!("nxItems(__nx$input[{key}])")
            } else {
                format!("__nx$input[{key}]")
            };
            let temp = format!("__nx$field_{index}");
            code.push_str(&format!("const {temp} = Object.prototype.hasOwnProperty.call(__nx$input, {key}) ? {written} : {fallback}; delete __nx$rest[{key}]; "));
            if field.optional {
                entries.push(format!(
                    "...nxOptional({key}, {temp}{})",
                    optional_many_argument(&field.resolved_ty)
                ));
            } else {
                entries.push(format!("{key}: {temp}"));
            }
        }
        entries.push("...__nx$rest".into());
        code.push_str(&format!("return {{ {} }}; }})()", entries.join(", ")));
        return match pin {
            Some(pin) => format!("({code} as {pin})"),
            None => code,
        };
    }
    let explicit_properties = explicit_property_values(
        current_module_id,
        properties,
        extra_properties,
        &|name| {
            fields
                .iter()
                .find(|field| field.name == name)
                .map(|field| field.resolved_ty.clone())
        },
        context,
    );
    let needs_materialization = fields.iter().any(|field| {
        !explicit_properties
            .iter()
            .any(|(name, _)| name == &field.name)
            && field.default.is_some()
    });

    if needs_materialization {
        return emit_materialized_record_iife(
            current_module_id,
            type_name,
            fields,
            &explicit_properties,
            context,
        );
    }

    let mut emitted = FxHashSet::default();
    let mut entries = Vec::new();
    entries.push(context.type_tag_entry(type_name));

    for field in fields {
        if let Some((_, value)) = explicit_properties
            .iter()
            .find(|(name, _)| name == &field.name)
        {
            // An optional field written empty is not stored: the key is spread in only when
            // the value holds an item.
            if field.optional {
                entries.push(format!(
                    "...nxOptional({}, {}{})",
                    js_string(&field.name),
                    value,
                    optional_many_argument(&field.resolved_ty)
                ));
            } else {
                entries.push(format!("{}: {}", safe_object_key(&field.name), value));
            }
            emitted.insert(field.name.clone());
        } else if let Some(default) = field.default.as_ref() {
            entries.push(format!(
                "{}: {}",
                safe_object_key(&field.name),
                lift_to_declared_occurrence(
                    emit_expression(current_module_id, default, context),
                    default,
                    &field.resolved_ty,
                )
            ));
            emitted.insert(field.name.clone());
        } else {
            // An optional field that was not written is empty, and an empty optional field is an
            // omitted key. A required one cannot be absent in checked code.
            emitted.insert(field.name.clone());
        }
    }

    let mut remaining = explicit_properties
        .iter()
        .filter(|(name, _)| !emitted.contains(name))
        .collect::<Vec<_>>();
    remaining.sort_by(|lhs, rhs| lhs.0.cmp(&rhs.0));
    for (name, value) in remaining {
        entries.push(format!("{}: {}", safe_object_key(name), value));
    }

    // The materializing function above returns a value that is not fresh, so only a plain
    // literal needs pinning; see `EmitContext::literal_pin`.
    match pin {
        Some(pin) => format!("({{ {} }} satisfies {pin} as {pin})", entries.join(", ")),
        None => format!("({{ {} }})", entries.join(", ")),
    }
}

/// Materialize selected bindings before target defaults. Spreads omit only the bag's tag.
fn emit_property_bag(
    current_module_id: RuntimeModuleId,
    properties: &[CodegenProperty],
    extra: &[(String, String)],
    context: &EmitContext,
) -> String {
    let mut entries = properties
        .iter()
        .map(|property| {
            let value = emit_expression(current_module_id, &property.value, context);
            if property.spread {
                format!("...nxBindings({value})")
            } else {
                format!("{}: {value}", safe_object_key(&property.name))
            }
        })
        .collect::<Vec<_>>();
    entries.extend(
        extra
            .iter()
            .map(|(name, value)| format!("{}: {value}", safe_object_key(name))),
    );
    format!("{{ {} }}", entries.join(", "))
}

fn explicit_property_values(
    current_module_id: RuntimeModuleId,
    properties: &[CodegenProperty],
    extra_properties: Vec<(String, String)>,
    declared_type: &dyn Fn(&str) -> Option<CodegenTypeRef>,
    context: &EmitContext,
) -> Vec<(String, String)> {
    let mut values = properties
        .iter()
        .map(|property| {
            let value = emit_expression(current_module_id, &property.value, context);
            let value = match declared_type(&property.name) {
                Some(declared) => lift_to_declared_occurrence(value, &property.value, &declared),
                None => value,
            };
            (property.name.clone(), value)
        })
        .collect::<Vec<_>>();
    values.extend(extra_properties);
    values
}

/// The third argument of `nxOptional` for a field declared `p?:T+`, whose value stays a sequence.
fn optional_many_argument(declared: &CodegenTypeRef) -> &'static str {
    if admits_many(declared) {
        ", true"
    } else {
        ""
    }
}

fn emit_materialized_record_iife(
    current_module_id: RuntimeModuleId,
    type_name: &str,
    fields: &[CodegenRecordField],
    explicit_properties: &[(String, String)],
    context: &EmitContext,
) -> String {
    let mut out = "(() => { ".to_string();
    let mut property_temps = FxHashMap::default();
    for (index, (name, value)) in explicit_properties.iter().enumerate() {
        let temp_name = format!("__nx_prop_{}", index);
        // TypeScript gives a constant that holds only `[]` no type of its own.
        let value = if context.target.is_typescript() && value == "[]" {
            "[] as readonly never[]"
        } else {
            value.as_str()
        };
        property_temps.insert(name.clone(), temp_name.clone());
        out.push_str(&format!("const {} = {}; ", temp_name, value));
    }

    let mut emitted = FxHashSet::default();
    let mut field_temps = Vec::new();
    for field in fields {
        let field_temp_name = format!("__nx_field_{}", field_temps.len());
        let is_absent =
            field.optional && field.default.is_none() && !property_temps.contains_key(&field.name);
        let value = property_temps
            .get(&field.name)
            .cloned()
            .or_else(|| {
                field.default.as_ref().map(|default| {
                    lift_to_declared_occurrence(
                        emit_expression(current_module_id, default, context),
                        default,
                        &field.resolved_ty,
                    )
                })
            })
            // An optional field that was not written is empty; a later default may read it.
            .unwrap_or_else(|| empty_value_at(&field.resolved_ty).to_string());
        out.push_str(&format!("const {} = {}; ", field_temp_name, value));
        field_temps.push((field.name.clone(), field_temp_name, field, is_absent));
        emitted.insert(field.name.clone());
    }

    let mut entries = Vec::new();
    entries.push(context.type_tag_entry(type_name));
    for (field_name, field_temp_name, field, is_absent) in &field_temps {
        // An empty optional field is an omitted key.
        if *is_absent {
            continue;
        }
        if field.optional {
            entries.push(format!(
                "...nxOptional({}, {}{})",
                js_string(field_name),
                field_temp_name,
                optional_many_argument(&field.resolved_ty)
            ));
        } else {
            entries.push(format!(
                "{}: {}",
                safe_object_key(field_name),
                field_temp_name
            ));
        }
    }

    let mut remaining = explicit_properties
        .iter()
        .filter(|(name, _)| !emitted.contains(name))
        .collect::<Vec<_>>();
    remaining.sort_by(|lhs, rhs| lhs.0.cmp(&rhs.0));
    for (name, _) in remaining {
        if let Some(temp_name) = property_temps.get(name) {
            entries.push(format!("{}: {}", safe_object_key(name), temp_name));
        }
    }

    out.push_str(&format!("return {{ {} }}; ", entries.join(", ")));
    out.push_str("})()");
    out
}

fn emit_content_value(
    current_module_id: RuntimeModuleId,
    content: &[CodegenExpression],
    binds_many: bool,
    context: &EmitContext,
) -> String {
    // The one lone-child rule every engine shares: a content property declared `+` or `*` binds
    // a sequence however many children were supplied, one included, and a property declared
    // exactly-one or `?` binds a lone child as itself. That is the interpreter's coercion of a
    // lone child to the property's type, applied here at the source.
    if content.len() == 1 && !binds_many {
        emit_expression(current_module_id, &content[0], context)
    } else {
        emit_sequence_items(current_module_id, content, context)
    }
}

/// Emits items collected into one sequence, splicing each item's contribution.
///
/// <para>Every item is emitted as itself and the whole is flattened one level, which makes a
/// sequence-valued item contribute its elements and every other item contribute itself. That
/// covers a conditional with no `else` without an arm of its own: it emits `[]` where it is not
/// taken, and an empty array splices away to nothing. One level is the whole of it, because no
/// item's own type is a sequence of sequences.</para>
///
/// <para>The flattening is left off where no item can contribute anything but itself, which the
/// item types say. `{"admin" "editor"}` is two strings and stays `["admin", "editor"]`: a `.flat()`
/// there could never do anything, and generated code is read.</para>
fn emit_sequence_items(
    current_module_id: RuntimeModuleId,
    items: &[CodegenExpression],
    context: &EmitContext,
) -> String {
    let emitted = items
        .iter()
        .map(|item| emit_expression(current_module_id, item, context))
        .collect::<Vec<_>>()
        .join(", ");
    if items.iter().any(item_can_splice) {
        format!("[{}].flat()", emitted)
    } else {
        format!("[{}]", emitted)
    }
}

/// Whether an item can contribute anything other than exactly itself.
///
/// <para>That is an item holding a sequence, an `object` item -- opaque to the type system, and it
/// may be holding one -- an item whose type the checker left open, and a conditional that can
/// contribute nothing, which is emitted as `[]` and only flattening removes.</para>
fn item_can_splice(item: &CodegenExpression) -> bool {
    match &item.ty {
        Some(ty) => type_can_hold_a_sequence(ty),
        None => true,
    }
}

fn type_can_hold_a_sequence(ty: &Type) -> bool {
    match ty {
        // Any occurrence: a `?` item contributes its item when it holds one and nothing when it
        // is empty, and only flattening removes the empty array it is then.
        Type::Seq { .. } => true,
        Type::Named(named) => named.name.as_str() == "object",
        Type::Primitive(_)
        | Type::Union(_)
        | Type::UnionCase(_)
        | Type::Function { .. }
        | Type::AnyFunction { .. } => false,
        // A type parameter, an error, an unresolved variable: nothing here says it cannot.
        _ => true,
    }
}

fn member_access(member: &str) -> String {
    let identifier = safe_identifier(member);
    if identifier == member && !is_reserved_word(member) {
        format!(".{}", identifier)
    } else {
        format!("[{}]", js_string(member))
    }
}

fn emit_block(
    current_module_id: RuntimeModuleId,
    statements: &[CodegenStatement],
    expression: Option<&CodegenExpression>,
    context: &EmitContext,
) -> String {
    let mut out = "(() => { ".to_string();
    for statement in statements {
        match statement {
            CodegenStatement::Let { name, init, .. } => {
                out.push_str(&format!(
                    "const {} = {}; ",
                    safe_identifier(name),
                    emit_expression(current_module_id, init, context)
                ));
            }
            CodegenStatement::Expr(expr) => {
                out.push_str(&format!(
                    "{}; ",
                    emit_expression(current_module_id, expr, context)
                ));
            }
        }
    }
    match expression {
        Some(expression) => out.push_str(&format!(
            "return {}; ",
            emit_expression(current_module_id, expression, context)
        )),
        None => out.push_str("return []; "),
    }
    out.push_str("})()");
    out
}

/// A markup formula: `nxContent(() => markup, module, site, { local: value, … })`, a function of
/// no arguments closing over its locals, run where its value is placed. `site` names the markup
/// within its module, so two formulas compare by computation.
fn emit_content(
    current_module_id: RuntimeModuleId,
    expression: &CodegenExpression,
    markup: String,
    context: &EmitContext,
) -> String {
    let module = context
        .modules
        .get(&current_module_id)
        .map(crate::ir::module_identity)
        .unwrap_or_default();
    let locals = crate::formulas::free_locals(expression)
        .iter()
        .map(|name| {
            let read = CodegenExpression {
                expr_id: expression.expr_id,
                span: expression.span,
                ty: None,
                kind: CodegenExpressionKind::Identifier {
                    name: name.clone(),
                    reference: None,
                },
            };
            format!(
                "{}: {}",
                js_string(name),
                emit_expression(current_module_id, &read, context)
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "nxContent(() => {markup}, {}, {}, {{ {locals} }})",
        js_string(&module),
        expression.expr_id
    )
}

fn emit_element(
    current_module_id: RuntimeModuleId,
    element: &CodegenElement,
    context: &EmitContext,
) -> String {
    let properties = emit_property_bag(current_module_id, &element.properties, &[], context);
    let content = element
        .content
        .iter()
        .map(|expr| emit_expression(current_module_id, expr, context))
        .collect::<Vec<_>>()
        .join(", ");
    let made = format!(
        "nxElement({}, {}, [{}])",
        js_string(&element.tag),
        properties,
        content
    );
    // What a spread is evaluated into once is read by the compiler alone, at the type it wrote.
    if element.tag == "$spread" && context.target.is_typescript() {
        format!("({made} as any)")
    } else {
        made
    }
}

fn emit_index(program: &CodegenProgram, context: &EmitContext, target: CodegenTarget) -> String {
    let mut out = String::new();
    out.push_str("// <auto-generated/>\n");
    out.push_str(&format!("// nx-fingerprint: {}\n\n", program.fingerprint));
    if program_uses_environment(program) {
        // A host makes the environment a call runs in with these.
        out.push_str(&format!(
            "export {{ NxEnvironment, nxEnvironment, nxWithEnvironment }} from \"./{}\";\n",
            runtime_import_file(target)
        ));
    }
    if context.markup_types.is_some() && !program.entrypoints.is_empty() {
        out.push_str(&format!(
            "import {{ nxPlaceOutput }} from \"./{}\";\n",
            runtime_import_file(target)
        ));
    }
    for entrypoint in &program.entrypoints {
        let name = context.declaration_name(&entrypoint.reference);
        let file = import_file(context.module_file(entrypoint.reference.module_id), target);
        if context.markup_types.is_some() {
            // An entrypoint's result is placed in the environment of the call: every markup
            // formula it holds outside authored descriptors runs there.
            out.push_str(&format!(
                "import {{ {name} as {name}$unplaced }} from \"./{file}\";\n"
            ));
            if target.is_typescript() {
                out.push_str(&format!(
                    "export const {name} = ((...args: any[]) => nxPlaceOutput(({name}$unplaced as any)(...args))) as typeof {name}$unplaced;\n"
                ));
            } else {
                out.push_str(&format!(
                    "export const {name} = (...args) => nxPlaceOutput({name}$unplaced(...args));\n"
                ));
            }
            continue;
        }
        out.push_str(&format!("export {{ {name} }} from \"./{file}\";\n"));
    }
    for entrypoint in &program.component_entrypoints {
        if context
            .component(&entrypoint.reference)
            .is_some_and(|component| component.is_abstract)
        {
            continue;
        }
        let component_name = context.declaration_name(&entrypoint.reference);
        let schema_name = context
            .component_names(&entrypoint.reference)
            .name(ComponentNameRole::Schema);
        let names = context.component_names(&entrypoint.reference);
        let component = context.component(&entrypoint.reference);
        let mut value_exports = vec![component_name.to_string(), schema_name.to_string()];
        if component.is_some_and(|component| !component.state.is_empty()) {
            value_exports.push(
                names
                    .initial_state_function
                    .as_deref()
                    .expect("stateful component should have an initial-state helper")
                    .to_string(),
            );
            value_exports.push(
                names
                    .render_function
                    .as_deref()
                    .expect("stateful component should have a render helper")
                    .to_string(),
            );
        }
        out.push_str(&format!(
            "export {{ {} }} from \"./{}\";\n",
            value_exports.join(", "),
            import_file(context.module_file(entrypoint.reference.module_id), target)
        ));
        if target.is_typescript() {
            let mut type_exports = vec![names.name(ComponentNameRole::Props).to_string()];
            if component.is_some_and(|component| !component.is_abstract) {
                type_exports.push(names.name(ComponentNameRole::Element).to_string());
            }
            if component.is_some_and(|component| !component.state.is_empty()) {
                type_exports.push(names.name(ComponentNameRole::State).to_string());
            }
            out.push_str(&format!(
                "export type {{ {} }} from \"./{}\";\n",
                type_exports.join(", "),
                import_file(context.module_file(entrypoint.reference.module_id), target)
            ));
        }
    }
    out
}

fn collect_module_import_references(
    module: &CodegenModule,
    target: CodegenTarget,
    extending: &FxHashSet<ReferenceKey>,
    declared_types: &DeclaredTypes,
) -> Vec<CodegenReference> {
    let mut references = Vec::new();
    references.extend(collect_module_value_references(module));
    if target.is_typescript() {
        references.extend(collect_module_type_references(
            module,
            extending,
            declared_types,
        ));
    }
    sort_and_dedup_references(&mut references);
    references
}

fn collect_module_value_references(module: &CodegenModule) -> Vec<CodegenReference> {
    let mut references = Vec::new();
    for declaration in &module.declarations {
        collect_declaration_value_references(module, declaration, &mut references);
    }
    for provide in &module.provides {
        if let Some(target) = provide.target.as_ref() {
            if target.module_id != module.id {
                references.push(target.clone());
            }
        }
        collect_expression_value_references(module.id, &provide.value, &mut references);
    }
    sort_and_dedup_references(&mut references);
    references
}

fn collect_module_type_references(
    module: &CodegenModule,
    extending: &FxHashSet<ReferenceKey>,
    declared_types: &DeclaredTypes,
) -> Vec<CodegenReference> {
    let mut references = Vec::new();
    for declaration in &module.declarations {
        collect_declaration_type_references(module, declaration, declared_types, &mut references);
        // A declaration names its base in its `extends` clause.
        if let Some(base) = nearest_base(declaration) {
            if base.module_id != module.id {
                references.push(base.clone());
            }
        }
        // A literal of a record or union case that extends a base is pinned to its own type,
        // which names the record, or the union the case is reached through.
        visit_declaration_expressions(declaration, &mut |expression| {
            let pinned = match &expression.kind {
                CodegenExpressionKind::Record {
                    reference: Some(reference),
                    ..
                } => reference,
                CodegenExpressionKind::UnionCase {
                    union_reference, ..
                } => union_reference,
                _ => return,
            };
            if pinned.module_id != module.id && extending.contains(&ReferenceKey::new(pinned)) {
                references.push(pinned.clone());
            }
        });
    }
    sort_and_dedup_references(&mut references);
    references
}

/// The abstract base a record or union extends directly, if it extends one.
fn nearest_base(declaration: &CodegenDeclaration) -> Option<&CodegenReference> {
    match &declaration.kind {
        CodegenDeclarationKind::Record { bases, .. }
        | CodegenDeclarationKind::Union { bases, .. } => bases.first(),
        _ => None,
    }
}

fn sort_and_dedup_references(references: &mut Vec<CodegenReference>) {
    references.sort_by(|lhs, rhs| {
        lhs.module_id
            .as_u32()
            .cmp(&rhs.module_id.as_u32())
            .then_with(|| lhs.definition_id.index().cmp(&rhs.definition_id.index()))
            .then_with(|| lhs.name.cmp(&rhs.name))
    });
    references.dedup_by(|lhs, rhs| ReferenceKey::new(lhs) == ReferenceKey::new(rhs));
}

fn collect_declaration_value_references(
    module: &CodegenModule,
    declaration: &CodegenDeclaration,
    output: &mut Vec<CodegenReference>,
) {
    match &declaration.kind {
        CodegenDeclarationKind::Function { params, body, .. } => {
            for default in params.iter().filter_map(|param| param.default.as_ref()) {
                collect_expression_value_references(module.id, default, output);
            }
            collect_expression_value_references(module.id, body, output);
        }
        CodegenDeclarationKind::Value { value, .. } => {
            collect_expression_value_references(module.id, value, output);
        }
        CodegenDeclarationKind::Component(component) => {
            collect_component_value_references(module, component, output);
        }
        CodegenDeclarationKind::Environment {
            default,
            declared_ty,
            ..
        } => {
            let _ = declared_ty;
            collect_expression_value_references(module.id, default, output);
        }
        CodegenDeclarationKind::Unsupported(_) => {}
        CodegenDeclarationKind::Record { .. }
        | CodegenDeclarationKind::Union { .. }
        | CodegenDeclarationKind::TypeAlias { .. } => {}
    }
}

fn collect_declaration_type_references(
    module: &CodegenModule,
    declaration: &CodegenDeclaration,
    declared_types: &DeclaredTypes,
    output: &mut Vec<CodegenReference>,
) {
    match &declaration.kind {
        CodegenDeclarationKind::Function {
            params,
            return_type,
            ..
        } => {
            for param in params {
                collect_type_ref_references(module, &param.ty, output);
            }
            if let Some(return_type) = return_type {
                collect_type_references(module, return_type, declared_types, output);
            }
        }
        CodegenDeclarationKind::Value { ty, .. } => {
            if let Some(ty) = ty {
                collect_type_references(module, ty, declared_types, output);
            }
        }
        CodegenDeclarationKind::Record { fields, .. } => {
            for field in fields {
                collect_type_ref_references(module, &field.ty, output);
            }
        }
        CodegenDeclarationKind::Union { cases, .. } => {
            for case in cases {
                for field in &case.fields {
                    collect_type_ref_references(module, &field.ty, output);
                }
            }
        }
        CodegenDeclarationKind::Component(component) => {
            for field in &component.props {
                collect_type_ref_references(module, &field.ty, output);
            }
            for field in &component.state {
                collect_type_ref_references(module, &field.ty, output);
            }
            if let Some(body) = component.body.as_ref() {
                if let Some(ty) = body.ty.as_ref() {
                    collect_type_references(module, ty, declared_types, output);
                }
                collect_expression_render_type_references(module.id, body, output);
            }
        }
        CodegenDeclarationKind::Environment { .. } => {}
        CodegenDeclarationKind::TypeAlias { target } => {
            collect_type_ref_references(module, target, output);
        }
        CodegenDeclarationKind::Unsupported(_) => {}
    }
}

fn collect_component_value_references(
    module: &CodegenModule,
    component: &CodegenComponent,
    output: &mut Vec<CodegenReference>,
) {
    for field in &component.props {
        collect_type_ref_schema_value_references(module, &field.ty, output);
        if let Some(default) = field.default.as_ref() {
            collect_expression_value_references(module.id, default, output);
        }
    }
    for field in &component.state {
        collect_type_ref_schema_value_references(module, &field.ty, output);
        if let Some(default) = field.default.as_ref() {
            collect_expression_value_references(module.id, default, output);
        }
    }
    if let Some(body) = component.body.as_ref() {
        collect_expression_value_references(module.id, body, output);
    }
}

fn collect_type_ref_schema_value_references(
    module: &CodegenModule,
    ty: &TypeRef,
    output: &mut Vec<CodegenReference>,
) {
    match ty {
        TypeRef::Name(name) => {
            if let Some(reference) = module.imports.iter().find(|reference| {
                reference.name == name.as_str() && reference.kind == ResolvedItemKind::Component
            }) {
                output.push(reference.clone());
            }
        }
        TypeRef::Applied { name, .. } => {
            if let Some(reference) = module.imports.iter().find(|reference| {
                reference.name == name.as_str() && reference.kind == ResolvedItemKind::Component
            }) {
                output.push(reference.clone());
            }
        }
        TypeRef::Seq { inner, .. } => {
            collect_type_ref_schema_value_references(module, inner, output);
        }
        TypeRef::Function {
            params,
            return_type,
        } => {
            for param in params {
                collect_type_ref_schema_value_references(module, &param.ty, output);
            }
            collect_type_ref_schema_value_references(module, return_type, output);
        }
        TypeRef::AnyFunction { return_type } => {
            collect_type_ref_schema_value_references(module, return_type, output);
        }
        TypeRef::Constrained { base, .. } => {
            collect_type_ref_schema_value_references(module, base, output);
        }
    }
}

fn collect_type_ref_references(
    module: &CodegenModule,
    ty: &TypeRef,
    output: &mut Vec<CodegenReference>,
) {
    match ty {
        TypeRef::Name(name) => collect_named_type_reference(module, name.as_str(), output),
        TypeRef::Applied { name, args } => {
            collect_named_type_reference(module, name.as_str(), output);
            for (_, arg) in args {
                collect_type_ref_references(module, arg, output);
            }
        }
        TypeRef::Seq { inner, .. } => {
            collect_type_ref_references(module, inner, output);
        }
        TypeRef::Function {
            params,
            return_type,
        } => {
            for param in params {
                collect_type_ref_references(module, &param.ty, output);
            }
            collect_type_ref_references(module, return_type, output);
        }
        TypeRef::AnyFunction { return_type } => {
            collect_type_ref_references(module, return_type, output);
        }
        TypeRef::Constrained { base, .. } => {
            collect_type_ref_references(module, base, output);
        }
    }
}

/// Emits a function type as a TypeScript function taking one object of named arguments: NX
/// arguments bind by name, so `(args: { Item: Contact; Index: number }) => DrawnNode`.
fn emit_function_type<'a>(
    params: impl Iterator<Item = (&'a str, String)>,
    return_type: String,
) -> String {
    let params = params
        .map(|(name, ty)| format!("{name}: {ty}"))
        .collect::<Vec<_>>();
    if params.is_empty() {
        format!("() => {return_type}")
    } else {
        format!("(args: {{ {} }}) => {return_type}", params.join("; "))
    }
}

/// Emits a function reference type, `<function ... />: R`, as the TypeScript type every function
/// is assignable to and none can be called through, which is what the NX type says: a generated
/// function takes its parameters by position or as one object, in any number.
///
/// <para>The result is `unknown` whatever `R` is. NX admits a result that TypeScript's spelling of
/// `R` does not: `int` satisfies `object*`, and `string` satisfies `string*` by the one-level
/// lift, while `number` is not assignable to `readonly object[]`. The checker has already
/// related the result to `R`, and nothing in generated code calls the value.</para>
fn emit_any_function_type() -> String {
    "(...args: never[]) => unknown".to_string()
}

fn collect_type_references(
    module: &CodegenModule,
    ty: &Type,
    declared_types: &DeclaredTypes,
    output: &mut Vec<CodegenReference>,
) {
    match ty {
        Type::Seq { item, .. } => {
            collect_type_references(module, item, declared_types, output);
        }
        Type::Function { params, ret } => {
            for param in params {
                collect_type_references(module, &param.ty, declared_types, output);
            }
            collect_type_references(module, ret, declared_types, output);
        }
        Type::AnyFunction { ret } => collect_type_references(module, ret, declared_types, output),
        Type::Named(named) => {
            collect_declared_type_reference(
                module,
                named.name.as_str(),
                named.origin(),
                declared_types,
                output,
            );
            for (_, arg) in named.args() {
                collect_type_references(module, arg, declared_types, output);
            }
        }
        Type::Union(union_ty) => collect_declared_type_reference(
            module,
            union_ty.name.as_str(),
            union_ty.origin(),
            declared_types,
            output,
        ),
        Type::UnionCase(case_ty) => collect_declared_type_reference(
            module,
            case_ty.union.as_str(),
            case_ty.origin(),
            declared_types,
            output,
        ),
        Type::Primitive(_)
        | Type::Constrained { .. }
        | Type::Parameter(_)
        | Type::ContextualName(_)
        | Type::PendingUnits
        | Type::Unknown
        | Type::Error => {}
    }
}

fn collect_expression_render_type_references(
    current_module_id: RuntimeModuleId,
    expression: &CodegenExpression,
    output: &mut Vec<CodegenReference>,
) {
    match &expression.kind {
        CodegenExpressionKind::ComponentDescriptor(descriptor) => {
            if descriptor.component.module_id != current_module_id {
                output.push(descriptor.component.clone());
            }
        }
        CodegenExpressionKind::If {
            then_branch,
            else_branch: Some(else_branch),
            ..
        } => {
            collect_expression_render_type_references(current_module_id, then_branch, output);
            collect_expression_render_type_references(current_module_id, else_branch, output);
        }
        CodegenExpressionKind::Match {
            arms, else_branch, ..
        } => {
            for arm in arms {
                collect_expression_render_type_references(current_module_id, &arm.body, output);
            }
            if let Some(else_branch) = else_branch {
                collect_expression_render_type_references(current_module_id, else_branch, output);
            }
        }
        CodegenExpressionKind::Let { body, .. } => {
            collect_expression_render_type_references(current_module_id, body, output);
        }
        CodegenExpressionKind::Block {
            expression: Some(expression),
            ..
        } => {
            collect_expression_render_type_references(current_module_id, expression, output);
        }
        _ => {}
    }
}

/// The declaration a checked type names, where another module declares it. An inferred type can
/// name one that this module doesn't import, or whose name means something else here, so its
/// origin decides, and its name only where it has none.
fn collect_declared_type_reference(
    module: &CodegenModule,
    name: &str,
    origin: Option<&DeclaringOrigin>,
    declared_types: &DeclaredTypes,
    output: &mut Vec<CodegenReference>,
) {
    match origin.and_then(|origin| declared_types.get(origin)) {
        Some(reference) if reference.module_id == module.id => {}
        Some(reference) => output.push(reference.clone()),
        None => collect_named_type_reference(module, name, output),
    }
}

fn collect_named_type_reference(
    module: &CodegenModule,
    name: &str,
    output: &mut Vec<CodegenReference>,
) {
    if let Some(reference) = module
        .imports
        .iter()
        .find(|reference| reference.name == name && is_type_reference_kind(reference.kind))
    {
        output.push(reference.clone());
    }
}

fn collect_expression_value_references(
    current_module_id: RuntimeModuleId,
    expression: &CodegenExpression,
    output: &mut Vec<CodegenReference>,
) {
    match &expression.kind {
        CodegenExpressionKind::Identifier {
            reference: Some(reference),
            ..
        }
        | CodegenExpressionKind::Member {
            reference: Some(reference),
            ..
        } => {
            if reference.module_id != current_module_id
                && should_import_value_reference(reference.kind)
            {
                output.push(reference.clone());
            }
        }
        CodegenExpressionKind::UnionCase {
            union_reference,
            union_is_constant: true,
            ..
        } => {
            // Only a constant union has a value object to import; every other case is emitted
            // inline as a literal.
            if union_reference.module_id != current_module_id {
                output.push(union_reference.clone());
            }
        }
        CodegenExpressionKind::Binary { lhs, rhs, .. }
        | CodegenExpressionKind::Concat { lhs, rhs } => {
            collect_expression_value_references(current_module_id, lhs, output);
            collect_expression_value_references(current_module_id, rhs, output);
        }
        CodegenExpressionKind::Unary { expr, .. }
        | CodegenExpressionKind::ToText { expr, .. }
        | CodegenExpressionKind::ConstraintCheck { operand: expr, .. } => {
            collect_expression_value_references(current_module_id, expr, output);
        }
        CodegenExpressionKind::EnvRead { reference } => {
            if reference.module_id != current_module_id {
                output.push(reference.clone());
            }
        }
        CodegenExpressionKind::Provide { overrides, body } => {
            collect_env_override_value_references(current_module_id, overrides, output);
            collect_expression_value_references(current_module_id, body, output);
        }
        CodegenExpressionKind::EnvUpdate { base, overrides } => {
            if let Some(base) = base {
                collect_expression_value_references(current_module_id, base, output);
            }
            collect_env_override_value_references(current_module_id, overrides, output);
        }
        CodegenExpressionKind::IntervalPattern { .. } => {}
        CodegenExpressionKind::Call { callee, args } => {
            collect_expression_value_references(current_module_id, callee, output);
            for arg in args.iter().flatten() {
                collect_expression_value_references(current_module_id, arg, output);
            }
        }
        CodegenExpressionKind::NamedCall { callee, args } => {
            collect_expression_value_references(current_module_id, callee, output);
            for arg in args {
                collect_expression_value_references(current_module_id, &arg.value, output);
            }
        }
        CodegenExpressionKind::IntrinsicCall { args, .. }
        | CodegenExpressionKind::StandardColor { args, .. }
        | CodegenExpressionKind::StandardMath { args, .. } => {
            for arg in args {
                collect_expression_value_references(current_module_id, arg, output);
            }
        }
        CodegenExpressionKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            collect_expression_value_references(current_module_id, condition, output);
            collect_expression_value_references(current_module_id, then_branch, output);
            if let Some(else_branch) = else_branch {
                collect_expression_value_references(current_module_id, else_branch, output);
            }
        }
        CodegenExpressionKind::Match {
            scrutinee,
            arms,
            else_branch,
        } => {
            collect_expression_value_references(current_module_id, scrutinee, output);
            for arm in arms {
                for pattern in &arm.patterns {
                    collect_expression_value_references(current_module_id, pattern, output);
                }
                collect_expression_value_references(current_module_id, &arm.body, output);
            }
            if let Some(else_branch) = else_branch {
                collect_expression_value_references(current_module_id, else_branch, output);
            }
        }
        CodegenExpressionKind::Let { value, body, .. } => {
            collect_expression_value_references(current_module_id, value, output);
            collect_expression_value_references(current_module_id, body, output);
        }
        CodegenExpressionKind::Block {
            statements,
            expression,
        } => {
            for statement in statements {
                match statement {
                    CodegenStatement::Let { init, .. } => {
                        collect_expression_value_references(current_module_id, init, output);
                    }
                    CodegenStatement::Expr(expr) => {
                        collect_expression_value_references(current_module_id, expr, output);
                    }
                }
            }
            if let Some(expression) = expression {
                collect_expression_value_references(current_module_id, expression, output);
            }
        }
        CodegenExpressionKind::Array(elements) => {
            for element in elements {
                collect_expression_value_references(current_module_id, element, output);
            }
        }
        CodegenExpressionKind::For {
            iterable,
            body,
            key,
            ..
        } => {
            collect_expression_value_references(current_module_id, iterable, output);
            collect_expression_value_references(current_module_id, body, output);
            if let Some(key) = key {
                collect_expression_value_references(current_module_id, key, output);
            }
        }
        CodegenExpressionKind::Index { base, index } => {
            collect_expression_value_references(current_module_id, base, output);
            collect_expression_value_references(current_module_id, index, output);
        }
        CodegenExpressionKind::Member { base, .. }
        | CodegenExpressionKind::OptionalMember { base, .. } => {
            collect_expression_value_references(current_module_id, base, output);
        }
        CodegenExpressionKind::Exists { operand } => {
            collect_expression_value_references(current_module_id, operand, output);
        }
        CodegenExpressionKind::Coalesce { lhs, rhs } => {
            collect_expression_value_references(current_module_id, lhs, output);
            collect_expression_value_references(current_module_id, rhs, output);
        }
        CodegenExpressionKind::Record {
            fields,
            properties,
            content,
            ..
        } => {
            for field in fields {
                if let Some(default) = field.default.as_ref() {
                    collect_expression_value_references(current_module_id, default, output);
                }
            }
            for property in properties {
                collect_expression_value_references(current_module_id, &property.value, output);
            }
            for item in content {
                collect_expression_value_references(current_module_id, item, output);
            }
        }
        CodegenExpressionKind::ComponentDescriptor(descriptor) => {
            if descriptor.component.module_id != current_module_id {
                output.push(descriptor.component.clone());
            }
            for property in &descriptor.properties {
                collect_expression_value_references(current_module_id, &property.value, output);
            }
            for content in &descriptor.content {
                collect_expression_value_references(current_module_id, content, output);
            }
        }
        CodegenExpressionKind::UnionCase {
            fields,
            properties,
            content,
            ..
        } => {
            for field in fields {
                if let Some(default) = field.default.as_ref() {
                    collect_expression_value_references(current_module_id, default, output);
                }
            }
            for property in properties {
                collect_expression_value_references(current_module_id, &property.value, output);
            }
            for expr in content {
                collect_expression_value_references(current_module_id, expr, output);
            }
        }
        CodegenExpressionKind::Element(element) => {
            for property in &element.properties {
                collect_expression_value_references(current_module_id, &property.value, output);
            }
            for content in &element.content {
                collect_expression_value_references(current_module_id, content, output);
            }
        }
        CodegenExpressionKind::ActionHandler(handler) => {
            collect_expression_value_references(current_module_id, &handler.body, output);
        }
        CodegenExpressionKind::Literal(_)
        | CodegenExpressionKind::Identifier {
            reference: None, ..
        }
        | CodegenExpressionKind::Unsupported(_) => {}
    }
}

/// Whether a module declares a top-level value computed at each read, which is generated as a
/// thunk the helpers reuse within a call.
fn module_has_value_thunks(module: &CodegenModule, context: &EmitContext) -> bool {
    module.declarations.iter().any(|declaration| {
        matches!(declaration.kind, CodegenDeclarationKind::Value { .. })
            && context.is_computed_at_read(&declaration.reference)
    })
}

fn collect_module_runtime_helpers(
    module: &CodegenModule,
    target: CodegenTarget,
) -> Vec<&'static str> {
    let mut helpers = FxHashSet::default();
    for declaration in &module.declarations {
        collect_declaration_runtime_helpers(declaration, target, &mut helpers);
    }
    let mut output = JS_PROGRAM_MODULE_RESERVED_RUNTIME_NAMES
        .iter()
        .copied()
        .filter(|helper| target.is_typescript() || !RUNTIME_TYPES.contains(helper))
        .filter(|helper| helpers.contains(*helper))
        .collect::<Vec<_>>();
    output.sort();
    output
}

fn collect_js_program_module_runtime_helpers(program: &CodegenProgram) -> Vec<&'static str> {
    let mut helpers = FxHashSet::default();
    for module in &program.modules {
        for declaration in &module.declarations {
            collect_declaration_runtime_helpers(
                declaration,
                CodegenTarget::JavaScript,
                &mut helpers,
            );
        }
    }
    // JavaScript has no types to import.
    let mut output = helpers
        .into_iter()
        .filter(|helper| !RUNTIME_TYPES.contains(helper))
        .collect::<Vec<_>>();
    output.sort();
    output
}

fn collect_declaration_runtime_helpers(
    declaration: &CodegenDeclaration,
    _target: CodegenTarget,
    output: &mut FxHashSet<&'static str>,
) {
    match &declaration.kind {
        CodegenDeclarationKind::Function {
            body,
            params,
            return_type,
            ..
        } => {
            collect_expression_runtime_helpers(body, output);
            for param in params {
                match &param.default {
                    Some(default) => collect_expression_runtime_helpers(default, output),
                    None if param.optional && !admits_many(&param.resolved_ty) => {
                        output.insert("nxEmpty");
                    }
                    None => {}
                }
            }
            if params.iter().any(|param| type_ref_has_optional(&param.ty))
                || return_type.as_ref().is_some_and(type_has_optional)
            {
                output.insert("NxEmpty");
            }
        }
        CodegenDeclarationKind::Value { value, ty, .. } => {
            collect_expression_runtime_helpers(value, output);
            if ty.as_ref().is_some_and(type_has_optional) {
                output.insert("NxEmpty");
            }
        }
        CodegenDeclarationKind::Unsupported(_) => {
            output.insert("nxRuntimeError");
        }
        CodegenDeclarationKind::Component(component) => {
            if component
                .props
                .iter()
                .chain(&component.state)
                .any(|field| field.optional)
            {
                output.insert("nxOptional");
            }
            if component.state.iter().any(|field| field.optional) {
                output.insert("nxEmpty");
            }
            if component
                .props
                .iter()
                .chain(&component.state)
                .any(|field| type_ref_has_optional(&field.ty.read_type(field.optional)))
            {
                output.insert("NxEmpty");
            }
            if !component.is_abstract {
                if component.is_external {
                    output.insert("nxExternalComponentSchema");
                } else {
                    output.insert("nxComponentSchema");
                }
                output.insert("nxField");
                output.insert("nxRecordSchema");
                collect_component_schema_runtime_helpers(component, output);
            }
            if component.state.iter().any(|field| {
                field.default.is_none()
                    && !field.optional
                    && !component.is_external
                    && !component.is_abstract
            }) {
                output.insert("nxMissingField");
            }
            if let Some(body) = component.body.as_ref() {
                collect_expression_runtime_helpers(body, output);
            }
        }
        CodegenDeclarationKind::Record { fields, .. } => {
            if fields.iter().any(|field| type_ref_has_optional(&field.ty)) {
                output.insert("NxEmpty");
            }
        }
        CodegenDeclarationKind::Union { cases, .. } => {
            if cases
                .iter()
                .flat_map(|case| case.fields.iter())
                .any(|field| type_ref_has_optional(&field.ty))
            {
                output.insert("NxEmpty");
            }
        }
        CodegenDeclarationKind::Environment {
            default,
            declared_ty,
            ..
        } => {
            output.insert("nxEnvironmentDeclaration");
            collect_expression_runtime_helpers(default, output);
            collect_codegen_type_schema_helpers(declared_ty, output);
        }
        CodegenDeclarationKind::TypeAlias { target } => {
            if type_ref_has_optional(target) {
                output.insert("NxEmpty");
            }
        }
    }
}

/// Whether a type reference spells a `?` occurrence anywhere, which the TypeScript emitter writes
/// as `T | NxEmpty`.
fn type_ref_has_optional(ty: &TypeRef) -> bool {
    match ty {
        TypeRef::Name(_) => false,
        TypeRef::Seq { inner, occ } => !occ.may_be_many || type_ref_has_optional(inner),
        TypeRef::Applied { args, .. } => args.iter().any(|(_, arg)| type_ref_has_optional(arg)),
        TypeRef::Function {
            params,
            return_type,
        } => {
            params
                .iter()
                .any(|param| type_ref_has_optional(&param.ty.read_type(param.optional)))
                || type_ref_has_optional(return_type)
        }
        TypeRef::AnyFunction { return_type } => type_ref_has_optional(return_type),
        TypeRef::Constrained { base, .. } => type_ref_has_optional(base),
    }
}

/// The [`Type`] form of [`type_ref_has_optional`].
fn type_has_optional(ty: &Type) -> bool {
    match ty {
        Type::Seq { item, occ } => !occ.may_be_many || type_has_optional(item),
        Type::Function { params, ret } => {
            params
                .iter()
                .any(|param| type_has_optional(&param.read_type()))
                || type_has_optional(ret)
        }
        Type::AnyFunction { ret } => type_has_optional(ret),
        _ => false,
    }
}

fn collect_component_schema_runtime_helpers(
    component: &CodegenComponent,
    output: &mut FxHashSet<&'static str>,
) {
    for field in component.props.iter().chain(&component.state) {
        collect_type_ref_schema_runtime_helpers(&field.ty.read_type(field.optional), output);
        if field.optional && field.default.is_none() {
            output.insert("nxEmpty");
        }
    }
}

fn collect_type_ref_schema_runtime_helpers(ty: &TypeRef, output: &mut FxHashSet<&'static str>) {
    match ty {
        // An applied type's schema is its record's, so it needs the helpers a nominal name needs.
        TypeRef::Name(name) | TypeRef::Applied { name, .. } => match name.as_str() {
            "int" | "int32" | "int64" | "float64" => {
                output.insert("nxNumberSchema");
            }
            "float32" => {
                output.insert("nxFloat32Schema");
            }
            "string" => {
                output.insert("nxStringSchema");
            }
            "boolean" => {
                output.insert("nxBooleanSchema");
            }
            _ => {
                output.insert("nxNamedRecordSchema");
                output.insert("nxEnumSchema");
                output.insert("nxUnionSchema");
                output.insert("nxAnySchema");
                output.insert("nxArraySchema");
                output.insert("nxNonEmptyArraySchema");
                output.insert("nxBooleanSchema");
                output.insert("nxFloat32Schema");
                output.insert("nxOptionalSchema");
                output.insert("nxNumberSchema");
                output.insert("nxStringSchema");
            }
        },
        TypeRef::Seq { inner, occ } => {
            output.insert(occurrence_schema_helper(*occ));
            collect_type_ref_schema_runtime_helpers(inner, output);
        }
        TypeRef::Function { .. } | TypeRef::AnyFunction { .. } => {
            output.insert("nxAnySchema");
        }
        TypeRef::Constrained { base, .. } => collect_type_ref_schema_runtime_helpers(base, output),
    }
}

fn collect_expression_runtime_helpers(
    expression: &CodegenExpression,
    output: &mut FxHashSet<&'static str>,
) {
    let properties = match &expression.kind {
        CodegenExpressionKind::Record { properties, .. }
        | CodegenExpressionKind::UnionCase { properties, .. } => Some(properties),
        CodegenExpressionKind::ComponentDescriptor(descriptor) => Some(&descriptor.properties),
        CodegenExpressionKind::Element(element) => Some(&element.properties),
        CodegenExpressionKind::NamedCall { args, .. } => Some(args),
        _ => None,
    };
    if properties.is_some_and(|properties| properties.iter().any(|property| property.spread)) {
        output.insert("nxBindings");
        output.insert("nxItems");
        output.insert("nxOptional");
    }
    match &expression.kind {
        CodegenExpressionKind::Array(elements) => {
            for element in elements {
                collect_expression_runtime_helpers(element, output);
            }
        }
        CodegenExpressionKind::For {
            iterable,
            body,
            over_range,
            ..
        } => {
            if *over_range {
                output.insert("nxRangeMap");
            } else if iterates_at_most_one(iterable) {
                output.insert("nxForOne");
            } else {
                output.insert("nxItems");
            }
            collect_expression_runtime_helpers(iterable, output);
            collect_expression_runtime_helpers(body, output);
        }
        CodegenExpressionKind::Element(element) => {
            output.insert("nxElement");
            for property in &element.properties {
                collect_expression_runtime_helpers(&property.value, output);
            }
            for content in &element.content {
                collect_expression_runtime_helpers(content, output);
            }
        }
        CodegenExpressionKind::EnvRead { .. } => {
            output.insert("nxEnvRead");
        }
        CodegenExpressionKind::Provide { overrides, body } => {
            output.insert("nxProvide");
            for entry in overrides {
                if entry.formula {
                    output.insert("nxFormula");
                }
                collect_expression_runtime_helpers(&entry.value, output);
            }
            collect_expression_runtime_helpers(body, output);
        }
        CodegenExpressionKind::EnvUpdate { base, overrides } => {
            output.insert("nxEnvUpdate");
            if let Some(base) = base {
                collect_expression_runtime_helpers(base, output);
            }
            for entry in overrides {
                if entry.formula {
                    output.insert("nxFormula");
                }
                collect_expression_runtime_helpers(&entry.value, output);
            }
        }
        CodegenExpressionKind::Unsupported(_) | CodegenExpressionKind::IntervalPattern { .. } => {
            output.insert("nxRuntimeError");
        }
        CodegenExpressionKind::ConstraintCheck { operand, .. } => {
            output.insert("nxCheckConstraint");
            output.insert("nxRuntimeError");
            collect_expression_runtime_helpers(operand, output);
        }
        CodegenExpressionKind::ActionHandler(_) => {
            unreachable!("validate_source_codegen_program refuses handlers before emission")
        }
        CodegenExpressionKind::Literal(_) | CodegenExpressionKind::Identifier { .. } => {}
        CodegenExpressionKind::Binary { lhs, op, rhs } => {
            match op {
                BinOp::Mod => {
                    output.insert("nxMod");
                }
                BinOp::Div if is_integer_type(expression.ty.as_ref()) => {
                    output.insert("nxIntDiv");
                }
                BinOp::Div => {
                    output.insert("nxDiv");
                }
                BinOp::Eq | BinOp::Ne if !equality_is_primitive(lhs, rhs) => {
                    output.insert("nxValuesEqual");
                }
                _ => {}
            }
            collect_expression_runtime_helpers(lhs, output);
            collect_expression_runtime_helpers(rhs, output);
        }
        CodegenExpressionKind::Concat { lhs, rhs } => {
            collect_expression_runtime_helpers(lhs, output);
            collect_expression_runtime_helpers(rhs, output);
        }
        CodegenExpressionKind::Unary { expr, .. } => {
            collect_expression_runtime_helpers(expr, output);
        }
        CodegenExpressionKind::ToText { expr, ty } => {
            if matches!(ty, nx_hir::ast::PrimitiveType::Float32) {
                output.insert("nxFloat32Text");
            }
            collect_expression_runtime_helpers(expr, output);
        }
        CodegenExpressionKind::Call { callee, args } => {
            collect_expression_runtime_helpers(callee, output);
            for arg in args.iter().flatten() {
                collect_expression_runtime_helpers(arg, output);
            }
        }
        CodegenExpressionKind::NamedCall { callee, args } => {
            output.insert("nxRuntimeError");
            collect_expression_runtime_helpers(callee, output);
            for arg in args {
                collect_expression_runtime_helpers(&arg.value, output);
            }
        }
        CodegenExpressionKind::StandardColor { args, .. } => {
            output.insert("nxStandardColor");
            for arg in args {
                collect_expression_runtime_helpers(arg, output);
            }
        }
        CodegenExpressionKind::StandardMath { args, .. } => {
            output.insert("nxStandardMath");
            for arg in args {
                collect_expression_runtime_helpers(arg, output);
            }
        }
        CodegenExpressionKind::IntrinsicCall {
            intrinsic, args, ..
        } => {
            output.insert(intrinsic_runtime_helper(*intrinsic));
            for arg in args {
                collect_expression_runtime_helpers(arg, output);
            }
        }
        CodegenExpressionKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            collect_expression_runtime_helpers(condition, output);
            collect_expression_runtime_helpers(then_branch, output);
            match else_branch {
                Some(else_branch) => collect_expression_runtime_helpers(else_branch, output),
                None => {
                    output.insert("nxEmpty");
                }
            }
        }
        CodegenExpressionKind::Match {
            scrutinee,
            arms,
            else_branch,
        } => {
            output.insert("nxPatternMatches");
            if else_branch.is_none() {
                output.insert("nxEmpty");
            }
            collect_expression_runtime_helpers(scrutinee, output);
            for arm in arms {
                for pattern in &arm.patterns {
                    collect_expression_runtime_helpers(pattern, output);
                }
                collect_expression_runtime_helpers(&arm.body, output);
            }
            if let Some(else_branch) = else_branch {
                collect_expression_runtime_helpers(else_branch, output);
            }
        }
        CodegenExpressionKind::Let { value, body, .. } => {
            collect_expression_runtime_helpers(value, output);
            collect_expression_runtime_helpers(body, output);
        }
        CodegenExpressionKind::Block {
            statements,
            expression,
        } => {
            for statement in statements {
                match statement {
                    CodegenStatement::Let { init, .. } => {
                        collect_expression_runtime_helpers(init, output);
                    }
                    CodegenStatement::Expr(expr) => {
                        collect_expression_runtime_helpers(expr, output);
                    }
                }
            }
            if let Some(expression) = expression {
                collect_expression_runtime_helpers(expression, output);
            }
        }
        CodegenExpressionKind::Index { base, index } => {
            collect_expression_runtime_helpers(base, output);
            collect_expression_runtime_helpers(index, output);
        }
        CodegenExpressionKind::Member { base, .. } => {
            if expression.ty.as_ref().is_some_and(Type::admits_zero) {
                output.insert("nxEmpty");
            }
            collect_expression_runtime_helpers(base, output);
        }
        CodegenExpressionKind::OptionalMember { base, .. } => {
            output.insert("nxStep");
            collect_expression_runtime_helpers(base, output);
        }
        CodegenExpressionKind::Exists { operand } => {
            output.insert("nxExists");
            collect_expression_runtime_helpers(operand, output);
        }
        CodegenExpressionKind::Coalesce { lhs, rhs } => {
            output.insert("nxCoalesce");
            collect_expression_runtime_helpers(lhs, output);
            collect_expression_runtime_helpers(rhs, output);
        }
        CodegenExpressionKind::Record {
            fields,
            properties,
            content,
            is_update,
            ..
        } => {
            if *is_update {
                if fields.is_empty() || fields.iter().any(|field| field.optional) {
                    output.insert("nxCleared");
                }
            } else if fields.iter().any(|field| field.optional) {
                output.insert("nxOptional");
                output.insert("nxEmpty");
            }
            for field in fields {
                if let Some(default) = field.default.as_ref() {
                    collect_expression_runtime_helpers(default, output);
                }
            }
            for property in properties {
                collect_expression_runtime_helpers(&property.value, output);
            }
            for item in content {
                collect_expression_runtime_helpers(item, output);
            }
        }
        CodegenExpressionKind::UnionCase {
            fields,
            properties,
            content,
            ..
        } => {
            if fields.iter().any(|field| field.optional) {
                output.insert("nxOptional");
                output.insert("nxEmpty");
            }
            for field in fields {
                if let Some(default) = field.default.as_ref() {
                    collect_expression_runtime_helpers(default, output);
                }
            }
            for property in properties {
                collect_expression_runtime_helpers(&property.value, output);
            }
            for expr in content {
                collect_expression_runtime_helpers(expr, output);
            }
        }
        CodegenExpressionKind::ComponentDescriptor(descriptor) => {
            for property in &descriptor.properties {
                collect_expression_runtime_helpers(&property.value, output);
            }
            for content in &descriptor.content {
                collect_expression_runtime_helpers(content, output);
            }
        }
    }
}

fn should_import_value_reference(kind: ResolvedItemKind) -> bool {
    matches!(
        kind,
        ResolvedItemKind::Function
            | ResolvedItemKind::Value
            | ResolvedItemKind::Union
            | ResolvedItemKind::Component
    )
}

fn is_type_reference_kind(kind: ResolvedItemKind) -> bool {
    matches!(
        kind,
        ResolvedItemKind::Record
            | ResolvedItemKind::Union
            | ResolvedItemKind::TypeAlias
            | ResolvedItemKind::Component
    )
}

fn emit_literal(literal: &Literal) -> String {
    match literal {
        Literal::String(value) => js_string(value.as_str()),
        Literal::Int(value) => value.to_string(),
        Literal::Int32(value) => value.to_string(),
        Literal::Float(value) | Literal::Float32(value) => {
            if value.0.is_finite() {
                value.0.to_string()
            } else if value.0.is_nan() {
                "NaN".to_string()
            } else if value.0 > 0.0 {
                "Infinity".to_string()
            } else {
                "-Infinity".to_string()
            }
        }
        Literal::Boolean(value) => value.to_string(),
    }
}

fn is_integer_type(ty: Option<&Type>) -> bool {
    matches!(
        ty,
        Some(Type::Primitive(
            Primitive::Int | Primitive::Int32 | Primitive::Int64
        ))
    )
}

/// Whether both operands of an `==` or `!=` are exactly-one primitives, which JavaScript's `===`
/// compares as NX does.
fn equality_is_primitive(lhs: &CodegenExpression, rhs: &CodegenExpression) -> bool {
    matches!(lhs.ty, Some(Type::Primitive(_))) && matches!(rhs.ty, Some(Type::Primitive(_)))
}

fn binop_text(op: BinOp) -> &'static str {
    match op {
        BinOp::Add => "+",
        BinOp::Sub => "-",
        BinOp::Mul => "*",
        BinOp::Div => "/",
        BinOp::Mod => "%",
        BinOp::Eq => "===",
        BinOp::Ne => "!==",
        BinOp::Lt => "<",
        BinOp::Le => "<=",
        BinOp::Gt => ">",
        BinOp::Ge => ">=",
        BinOp::And => "&&",
        BinOp::Or => "||",
    }
}

fn unop_text(op: UnOp) -> &'static str {
    match op {
        UnOp::Neg => "-",
        UnOp::Not => "!",
    }
}

fn module_file_stem(module: &CodegenModule) -> String {
    let source_hint = match &module.provenance {
        CodegenModuleProvenance::SourceProvider { identity } => Path::new(identity)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or(identity),
        CodegenModuleProvenance::Library { module_path, .. } => module_path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("library"),
    };
    format!(
        "{}_{}",
        module_prefix(module.id),
        safe_identifier(source_hint)
    )
}

fn runtime_import_file(target: CodegenTarget) -> String {
    import_file(&format!("nx-runtime.{}", target.extension()), target)
}

fn import_file(file_name: &str, target: CodegenTarget) -> String {
    if target.is_typescript() && file_name.ends_with(".ts") {
        format!("{}.js", file_name.trim_end_matches(".ts"))
    } else {
        file_name.to_string()
    }
}

fn module_prefix(module_id: RuntimeModuleId) -> String {
    format!("m{}", module_id.as_u32())
}

fn unique_identifier(base: String, used_names: &mut FxHashSet<String>) -> String {
    if used_names.insert(base.clone()) {
        return base;
    }

    let mut disambiguator = 2;
    loop {
        let candidate = format!("{}_{}", base, disambiguator);
        if used_names.insert(candidate.clone()) {
            return candidate;
        }
        disambiguator += 1;
    }
}

fn union_case_type_name(union_name: &str, case_name: &str) -> String {
    format!(
        "{}_{}",
        safe_identifier(union_name),
        safe_identifier(case_name)
    )
}

fn safe_identifier(name: &str) -> String {
    // A name the compiler made, such as `$value`. It keeps its `$`, which JavaScript allows and no
    // author's name can hold, so the two never meet.
    if let Some(made) = name.strip_prefix('$') {
        return format!("${}", safe_identifier(made));
    }

    let mut identifier = String::new();
    for (index, ch) in name.chars().enumerate() {
        if (index == 0 && (ch.is_ascii_alphabetic() || ch == '_'))
            || (index > 0 && (ch.is_ascii_alphanumeric() || ch == '_'))
        {
            identifier.push(ch);
        } else if ch == '.' || ch == '-' || ch == '/' || ch == '\\' || ch.is_whitespace() {
            identifier.push('_');
        }
    }

    if identifier.is_empty() {
        identifier.push('_');
    }
    if identifier
        .chars()
        .next()
        .is_some_and(|ch| ch.is_ascii_digit())
    {
        identifier.insert(0, '_');
    }
    if is_reserved_word(&identifier) {
        identifier.push('_');
    }
    identifier
}

fn safe_object_key(name: &str) -> String {
    let identifier = safe_identifier(name);
    if identifier == name && !is_reserved_word(name) {
        identifier
    } else {
        js_string(name)
    }
}

fn is_reserved_word(identifier: &str) -> bool {
    matches!(
        identifier,
        "await"
            | "break"
            | "case"
            | "catch"
            | "class"
            | "const"
            | "continue"
            | "debugger"
            | "default"
            | "delete"
            | "do"
            | "else"
            | "export"
            | "extends"
            | "finally"
            | "for"
            | "function"
            | "if"
            | "import"
            | "in"
            | "instanceof"
            | "let"
            | "new"
            | "return"
            | "super"
            | "switch"
            | "this"
            | "throw"
            | "try"
            | "typeof"
            | "var"
            | "void"
            | "while"
            | "with"
            | "yield"
    )
}

/// The key an environment value is named by in `$env` and by a host: `identity::name`.
fn environment_key(module: &CodegenModule, declaration_name: &str) -> String {
    format!(
        "{}::{}",
        module_identity(module),
        declaration_name
            .strip_prefix("env.")
            .unwrap_or(declaration_name)
    )
}

/// The overrides of a provide or a bundle as the runtime helpers take them:
/// `[[declaration, [path], value], …]`, each value evaluated in order, or `[[null, [], bundle]]`
/// for a bundle. A formula's value is `nxFormula(() => value, module, { local: value, … })`: a
/// function of no arguments closing over its locals, which also holds the module and the locals
/// as data.
fn emit_env_overrides(
    current_module_id: RuntimeModuleId,
    overrides: &[CodegenEnvOverride],
    context: &EmitContext,
) -> String {
    let entries = overrides
        .iter()
        .map(|entry| {
            let target = match &entry.target {
                Some(target) => context.reference_name(current_module_id, target),
                None => "null".to_string(),
            };
            let value = emit_expression(current_module_id, &entry.value, context);
            let value = if entry.formula {
                let module = context
                    .modules
                    .get(&current_module_id)
                    .map(crate::ir::module_identity)
                    .unwrap_or_default();
                let locals = crate::formulas::free_locals(&entry.value)
                    .iter()
                    .map(|name| {
                        let read = CodegenExpression {
                            expr_id: entry.value.expr_id,
                            span: entry.value.span,
                            ty: None,
                            kind: CodegenExpressionKind::Identifier {
                                name: name.clone(),
                                reference: None,
                            },
                        };
                        format!(
                            "{}: {}",
                            js_string(name),
                            emit_expression(current_module_id, &read, context)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "nxFormula(() => {value}, {}, {{ {locals} }})",
                    js_string(&module)
                )
            } else {
                value
            };
            format!(
                "[{target}, [{}], {value}]",
                entry
                    .path
                    .iter()
                    .map(|field| js_string(field))
                    .collect::<Vec<_>>()
                    .join(", "),
            )
        })
        .collect::<Vec<_>>();
    format!("[{}]", entries.join(", "))
}

fn collect_env_override_value_references(
    current_module_id: RuntimeModuleId,
    overrides: &[CodegenEnvOverride],
    output: &mut Vec<CodegenReference>,
) {
    for entry in overrides {
        if let Some(target) = &entry.target {
            if target.module_id != current_module_id {
                output.push(target.clone());
            }
        }
        collect_expression_value_references(current_module_id, &entry.value, output);
    }
}

/// The schema helpers `emit_type_schema` writes for a type.
fn collect_codegen_type_schema_helpers(ty: &CodegenTypeRef, output: &mut FxHashSet<&'static str>) {
    match ty {
        CodegenTypeRef::Primitive { name } => match name.as_str() {
            "int" | "int32" | "int64" | "float64" => {
                output.insert("nxNumberSchema");
            }
            "float32" => {
                output.insert("nxFloat32Schema");
            }
            "string" => {
                output.insert("nxStringSchema");
            }
            "boolean" => {
                output.insert("nxBooleanSchema");
            }
            _ => {}
        },
        CodegenTypeRef::Nominal { .. } => {
            for helper in [
                "nxNamedRecordSchema",
                "nxEnumSchema",
                "nxUnionSchema",
                "nxAnySchema",
                "nxArraySchema",
                "nxNonEmptyArraySchema",
                "nxBooleanSchema",
                "nxFloat32Schema",
                "nxOptionalSchema",
                "nxNumberSchema",
                "nxStringSchema",
            ] {
                output.insert(helper);
            }
        }
        CodegenTypeRef::Seq { item, occ } => {
            output.insert(occurrence_schema_helper(*occ));
            collect_codegen_type_schema_helpers(item, output);
        }
        CodegenTypeRef::Function { .. } | CodegenTypeRef::AnyFunction { .. } => {
            output.insert("nxAnySchema");
        }
        CodegenTypeRef::Constrained { base, .. } => collect_codegen_type_schema_helpers(
            &CodegenTypeRef::Primitive { name: base.clone() },
            output,
        ),
    }
}

fn js_string(value: &str) -> String {
    format!("{:?}", value)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct ReferenceKey {
    module_id: RuntimeModuleId,
    definition_index: usize,
}

impl ReferenceKey {
    fn new(reference: &CodegenReference) -> Self {
        Self {
            module_id: reference.module_id,
            definition_index: reference.definition_id.index(),
        }
    }
}
