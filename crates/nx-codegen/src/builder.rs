use crate::model::{
    expr_id_u32, CodegenActionHandler, CodegenComponent, CodegenComponentDescriptor,
    CodegenComponentEmit, CodegenComponentField, CodegenComponentTargetKind, CodegenDeclaration,
    CodegenDeclarationKind, CodegenElement, CodegenEntrypoint, CodegenEnvOverride,
    CodegenExpression, CodegenExpressionKind, CodegenFunctionParam, CodegenMatchArm, CodegenModule,
    CodegenModuleProvenance, CodegenParam, CodegenProgram, CodegenProperty, CodegenProvide,
    CodegenRecordField, CodegenReference, CodegenSourceEntry, CodegenStatement, CodegenTypeRef,
    CodegenUnionCase,
};
use crate::options::CodegenError;
use nx_diagnostics::{Diagnostic, Label, Severity, TextSpan};
use nx_hir::{
    ast, prop_read_name, EffectiveField, ExprId, Item, LocalDefinitionId, LoweredModule, Name,
    Param, PreparedBinding, PreparedBindingOrigin, PreparedBindingTarget, PreparedItemKind,
    PreparedModule, PreparedNamespace, PropertyEntry, RecordField, PROP_READ_PREFIX,
};
use nx_program::{
    LibraryArtifact, ProgramArtifact, ResolvedItemKind, ResolvedModule, ResolvedModuleSource,
    RuntimeModuleId,
};
use nx_types::{ModuleArtifact, Primitive, Type, TypeEnvironment};
use rustc_hash::{FxHashMap, FxHashSet};

/// Builds a target-neutral code generation program from a resolved program artifact.
pub fn build_codegen_program(artifact: &ProgramArtifact) -> Result<CodegenProgram, CodegenError> {
    let static_errors = artifact
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity() == Severity::Error)
        .cloned()
        .collect::<Vec<_>>();
    if !static_errors.is_empty() {
        return Err(CodegenError::new(static_errors));
    }

    let mut diagnostics = Vec::new();
    let mut modules = Vec::new();
    let mut prepared_cache = PreparedModuleCache::default();
    let referenced_updates = referenced_derived_declarations(artifact);
    for module in artifact.resolved_program.modules() {
        if let Some(module) = build_module(
            artifact,
            module,
            &mut prepared_cache,
            &referenced_updates,
            &mut diagnostics,
        ) {
            modules.push(module)
        }
    }

    let mut entrypoints = artifact
        .resolved_program
        .entry_functions
        .iter()
        .map(|(name, reference)| CodegenEntrypoint {
            name: name.clone(),
            reference: reference_from_resolved_module(
                artifact,
                reference.module_id,
                reference.definition_id,
                name,
                reference.kind,
            ),
        })
        .collect::<Vec<_>>();
    entrypoints.sort_by(|lhs, rhs| lhs.name.cmp(&rhs.name));

    let mut component_entrypoints = artifact
        .resolved_program
        .entry_components
        .iter()
        .map(|(name, reference)| CodegenEntrypoint {
            name: name.clone(),
            reference: reference_from_resolved_module(
                artifact,
                reference.module_id,
                reference.definition_id,
                name,
                reference.kind,
            ),
        })
        .collect::<Vec<_>>();
    component_entrypoints.sort_by(|lhs, rhs| lhs.name.cmp(&rhs.name));

    crate::formulas::mark_formulas(&mut modules);
    crate::formulas::mark_markup_formulas(&mut modules);
    diagnostics.extend(crate::environment_cycles::environment_cycle_diagnostics(
        &modules,
    ));
    if !diagnostics.is_empty() {
        return Err(CodegenError::new(diagnostics));
    }

    let source_entries = artifact
        .source_entries()
        .into_iter()
        .map(|entry| CodegenSourceEntry {
            identity: entry.identity.to_string(),
            source: entry.source.to_string(),
            version: entry.version.map(str::to_string),
        })
        .collect();

    Ok(CodegenProgram {
        fingerprint: artifact.fingerprint,
        entry_identity: artifact.entry_identity.clone(),
        modules,
        entrypoints,
        component_entrypoints,
        source_entries,
        boundary_subtype_modules: nx_program::program_artifact_boundary_subtype_modules(artifact),
    })
}

/// Where one derived declaration is declared: its module and definition.
type UpdateRecordKey = (u32, LocalDefinitionId);

/// The derived declarations — update records, property unions, and state records — the program
/// references anywhere, by the declaration each reference reaches.
///
/// <para>Every record and action has an update record and a property union, every component with
/// state a state record with its own two, and most programs never use any of them. Emitting only
/// the referenced ones keeps a program that never writes a patch or names a field the same program
/// it was before they existed. A reference is a construction — a record literal or an element tag —
/// a type annotation naming one, or a member access reaching a property union's case; a reference
/// from another module counts, since the declaring module is where the declaration is emitted. A
/// state record is also referenced by its update record and its property union, whose target it is,
/// and it references its update record in turn.</para>
fn referenced_derived_declarations(artifact: &ProgramArtifact) -> FxHashSet<UpdateRecordKey> {
    let mut referenced = FxHashSet::default();
    for module in artifact.resolved_program.modules() {
        let Some(lowered_module) = module_artifact_for(artifact, module)
            .and_then(|artifact| artifact.lowered_module.as_ref())
        else {
            continue;
        };
        let mut names = Vec::new();
        for (expr_id, expr) in lowered_module.exprs() {
            // A visualizer declaration is never emitted, so nothing its value names is used.
            if lowered_module.is_visualizer_expr(expr_id) {
                continue;
            }
            match expr {
                // A `with` names its update record in the module that declares it.
                ast::Expr::RecordLiteral {
                    declared_in: Some(declared_in),
                    ..
                } => {
                    if let Some(reference) = resolve_declared_record(artifact, declared_in) {
                        if is_derived_declaration(
                            artifact,
                            reference.module_id,
                            reference.definition_id,
                        ) {
                            referenced
                                .insert((reference.module_id.as_u32(), reference.definition_id));
                        }
                    }
                }
                ast::Expr::RecordLiteral { record, .. } => names.push(record.clone()),
                ast::Expr::Element { element, .. } => {
                    names.push(lowered_module.element(*element).tag.clone())
                }
                // `User.Property.name` reaches the union through its dotted name, so the access
                // and every prefix of it are candidates.
                ast::Expr::Member { .. } => {
                    if let Some(name) = flattened_expr_name(lowered_module, expr_id) {
                        let mut prefix = name.as_str();
                        while let Some((base, _)) = prefix.rsplit_once('.') {
                            names.push(Name::new(base));
                            prefix = base;
                        }
                    }
                }
                // A resolved bare case carries the declaration it reached.
                ast::Expr::ResolvedUnionCase {
                    module_identity,
                    definition_id,
                    ..
                } => {
                    if let Some(declaring) = artifact
                        .resolved_program
                        .module_by_prepared_identity(module_identity)
                    {
                        if is_derived_declaration(artifact, declaring.id, *definition_id) {
                            referenced.insert((declaring.id.as_u32(), *definition_id));
                        }
                    }
                }
                _ => {}
            }
        }
        for item in lowered_module.items() {
            for ty in nx_hir::item_type_refs(item) {
                names.extend(nx_hir::type_ref_names(ty).into_iter().cloned());
            }
        }
        // A binding with no annotation is emitted at its inferred type, which can name a derived
        // declaration the source never spells: `changed(p)` is a `Person.Property*`.
        if let Some(module_artifact) = module_artifact_for(artifact, module) {
            for item in lowered_module.items() {
                let name = match item {
                    Item::Function(function) => &function.name,
                    Item::Value(value) => &value.name,
                    _ => continue,
                };
                if let Some(ty) = module_artifact.type_env.lookup(name) {
                    type_names(ty, &mut names);
                }
            }
        }

        for name in names {
            let Some(reference) = resolve_visible_reference(artifact, module.id, name.as_str())
            else {
                continue;
            };
            if matches!(
                reference.kind,
                ResolvedItemKind::Record | ResolvedItemKind::Union
            ) && is_derived_declaration(artifact, reference.module_id, reference.definition_id)
            {
                referenced.insert((reference.module_id.as_u32(), reference.definition_id));
            }
        }
    }
    let targets = referenced
        .iter()
        .filter_map(|&(module_id, definition_id)| {
            derived_record_target(artifact, RuntimeModuleId::new(module_id), definition_id)
                .map(|target| (module_id, target))
        })
        .collect::<Vec<_>>();
    referenced.extend(targets);
    // A state patch can be computed without being spelled — `diff` of two state records in a
    // handler — and a runtime recognizes one only by its declaration, so a referenced state record
    // brings its update record along.
    let state_updates = referenced
        .iter()
        .filter_map(|&(module_id, definition_id)| {
            state_update_record(artifact, RuntimeModuleId::new(module_id), definition_id)
                .map(|update| (module_id, update))
        })
        .collect::<Vec<_>>();
    referenced.extend(state_updates);
    // A props record extends its component's base's props record, which a runtime must know to
    // read the inherited fields, so a referenced derived record brings its derived bases along.
    let mut pending = referenced.iter().copied().collect::<Vec<_>>();
    while let Some((module_id, definition_id)) = pending.pop() {
        let module_id = RuntimeModuleId::new(module_id);
        let Some(Item::Record(record)) = artifact
            .resolved_program
            .module(module_id)
            .and_then(|module| module.lowered_module.item_by_definition(definition_id))
        else {
            continue;
        };
        let Some(base) = record.base.as_ref() else {
            continue;
        };
        let Some(reference) = resolve_visible_reference(artifact, module_id, base.as_str()) else {
            continue;
        };
        let key = (reference.module_id.as_u32(), reference.definition_id);
        if is_derived_declaration(artifact, reference.module_id, reference.definition_id)
            && referenced.insert(key)
        {
            pending.push(key);
        }
    }
    referenced
}

/// The update record of the state record at the address, when it is a component's state record.
///
/// <para>The update record is declared beside it, so it is found in the same module.</para>
fn state_update_record(
    artifact: &ProgramArtifact,
    module_id: RuntimeModuleId,
    definition_id: LocalDefinitionId,
) -> Option<LocalDefinitionId> {
    let lowered_module = &artifact.resolved_program.module(module_id)?.lowered_module;
    let Item::Record(record) = lowered_module.item_by_definition(definition_id)? else {
        return None;
    };
    record.state_component()?;
    let update_name = nx_hir::update_record_name(record.name.as_str());
    match lowered_module.find_item_with_definition(update_name.as_str())? {
        (update_id, Item::Record(update)) if update.update_target().is_some() => Some(update_id),
        _ => None,
    }
}

/// The derived record that the derived declaration at the address needs: the state record that an
/// update record patches or a property union names the fields of, or the props record that an
/// update record patches.
///
/// <para>The record is declared beside both, so it is found in the same module.</para>
fn derived_record_target(
    artifact: &ProgramArtifact,
    module_id: RuntimeModuleId,
    definition_id: LocalDefinitionId,
) -> Option<LocalDefinitionId> {
    let lowered_module = &artifact.resolved_program.module(module_id)?.lowered_module;
    let (target, is_update) = match lowered_module.item_by_definition(definition_id)? {
        Item::Record(record) => (record.update_target()?, true),
        Item::Union(union_def) => (union_def.property_target()?, false),
        _ => return None,
    };
    match lowered_module.find_item_with_definition(target.as_str())? {
        (target_id, Item::Record(record)) if record.state_component().is_some() => Some(target_id),
        // A runtime reads the fields of a props patch from the props record. A property union
        // names fields and needs no record.
        (target_id, Item::Record(record)) if is_update && record.props_component().is_some() => {
            Some(target_id)
        }
        _ => None,
    }
}

/// Collects the declaration names a checker type mentions, through its occurrence and function
/// parts.
fn type_names(ty: &Type, names: &mut Vec<Name>) {
    match ty {
        Type::Named(named) => names.push(named.name.clone()),
        Type::Union(union_ty) => names.push(union_ty.name.clone()),
        Type::UnionCase(case_ty) => names.push(case_ty.union.clone()),
        Type::Seq { item, .. } => type_names(item, names),
        Type::Function { params, ret } => {
            for param in params {
                type_names(&param.ty, names);
            }
            type_names(ret, names);
        }
        Type::AnyFunction { ret } => type_names(ret, names),
        _ => {}
    }
}

/// The dotted spelling of an identifier and member-access chain, if the expression is one.
fn flattened_expr_name(lowered_module: &LoweredModule, expr_id: ExprId) -> Option<Name> {
    match lowered_module.expr(expr_id) {
        ast::Expr::Ident(name) => Some(name.clone()),
        ast::Expr::Member { base, member, .. } => {
            let base = flattened_expr_name(lowered_module, *base)?;
            Some(Name::new(&format!("{}.{}", base.as_str(), member.as_str())))
        }
        _ => None,
    }
}

/// A loop's key taken from its item type: a `member` read of the key field from the item, or an
/// array of them in clause order for several fields.
///
/// <para>The reads have no source text of their own, so each takes the span of the whole loop, the
/// one span the loop records.</para>
fn default_loop_key(
    expr_id: ExprId,
    span: TextSpan,
    item: &str,
    fields: &[Name],
) -> CodegenExpression {
    let expression = |kind| CodegenExpression {
        expr_id: expr_id.into_raw().into_u32(),
        span,
        ty: None,
        kind,
    };
    let read = |field: &Name| {
        expression(CodegenExpressionKind::Member {
            base: Box::new(expression(CodegenExpressionKind::Identifier {
                name: item.to_string(),
                reference: None,
            })),
            member: field.as_str().to_string(),
            reference: None,
        })
    };
    match fields {
        [field] => read(field),
        fields => expression(CodegenExpressionKind::Array(
            fields.iter().map(read).collect(),
        )),
    }
}

/// Returns true when the item at the address is a derived update record, state record, or property
/// union.
fn is_derived_declaration(
    artifact: &ProgramArtifact,
    module_id: RuntimeModuleId,
    definition_id: LocalDefinitionId,
) -> bool {
    artifact
        .resolved_program
        .module(module_id)
        .and_then(|module| module.lowered_module.item_by_definition(definition_id))
        .is_some_and(is_derived_item)
}

/// Returns true when `item` is a derived update record, state record, or property union.
fn is_derived_item(item: &Item) -> bool {
    match item {
        Item::Record(record) => record.is_derived(),
        Item::Union(union_def) => union_def.property_target().is_some(),
        _ => false,
    }
}

/// Every type annotation one declaration writes.
fn build_module(
    artifact: &ProgramArtifact,
    module: &ResolvedModule,
    prepared_cache: &mut PreparedModuleCache,
    referenced_updates: &FxHashSet<UpdateRecordKey>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<CodegenModule> {
    let Some(module_artifact) = module_artifact_for(artifact, module) else {
        diagnostics.push(missing_semantic_data_diagnostic(
            module,
            "module artifact",
            empty_span(),
        ));
        return None;
    };
    let Some(lowered_module) = module_artifact.lowered_module.as_ref() else {
        diagnostics.push(missing_semantic_data_diagnostic(
            module,
            "lowered module",
            empty_span(),
        ));
        return None;
    };

    // A library module's image — the prelude's among them — is shared by every program built
    // against the library: a runtime prepares it once and links many entry images to it. So it
    // carries every declaration a using image could reference, derived ones included, rather than
    // only those this program reached, which is what keeps it the same image whichever program
    // emitted it.
    let is_library = matches!(&module.source, ResolvedModuleSource::Library { .. });

    let mut declarations = Vec::new();
    for (index, item) in lowered_module.items().iter().enumerate() {
        let definition_id = LocalDefinitionId::new(index as u32);
        if is_derived_item(item)
            && !is_library
            && !referenced_updates.contains(&(module.id.as_u32(), definition_id))
        {
            continue;
        }
        let reference = reference_from_item(module.id, definition_id, item);
        if let Some(declaration) = build_declaration(
            artifact,
            module,
            prepared_cache,
            lowered_module.as_ref(),
            &module_artifact.type_env,
            reference,
            item,
            diagnostics,
        ) {
            declarations.push(declaration);
        }
    }
    link_state_records(&mut declarations);

    let mut imports = artifact
        .resolved_program
        .imported_items(module.id)
        .map(|imports| {
            imports
                .iter()
                .map(|(visible_name, reference)| {
                    let mut imported = reference_from_resolved_module(
                        artifact,
                        reference.module_id,
                        reference.definition_id,
                        visible_name,
                        reference.kind,
                    );
                    // Type annotations retain authored aliases; preserve their visible spelling.
                    imported.name = visible_name.clone();
                    imported
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    imports.sort_by(|lhs, rhs| {
        lhs.module_id
            .as_u32()
            .cmp(&rhs.module_id.as_u32())
            .then_with(|| lhs.definition_id.index().cmp(&rhs.definition_id.index()))
            .then_with(|| lhs.name.cmp(&rhs.name))
    });

    let mut provides = Vec::new();
    for provide in lowered_module.provides() {
        let mut scope = LexicalScope::new();
        let built = match provide {
            nx_hir::ProvideDecl::Override(provided) => {
                let target = environment_target(
                    artifact,
                    module,
                    provided.binding.as_ref(),
                    &provided.name,
                    provided.span,
                    diagnostics,
                )?;
                CodegenProvide {
                    target: Some(target),
                    path: provided
                        .path
                        .iter()
                        .map(|field| field.as_str().to_string())
                        .collect(),
                    value: build_expression(
                        artifact,
                        module,
                        prepared_cache,
                        lowered_module.as_ref(),
                        &module_artifact.type_env,
                        provided.value,
                        &mut scope,
                        diagnostics,
                    )?,
                }
            }
            nx_hir::ProvideDecl::Bundle { value, .. } => CodegenProvide {
                target: None,
                path: Vec::new(),
                value: build_expression(
                    artifact,
                    module,
                    prepared_cache,
                    lowered_module.as_ref(),
                    &module_artifact.type_env,
                    *value,
                    &mut scope,
                    diagnostics,
                )?,
            },
        };
        provides.push(built);
    }

    Some(CodegenModule {
        id: module.id,
        provenance: provenance(&module.source),
        prepared_identity: module.prepared_module_identity(),
        declarations,
        imports,
        provides,
    })
}

/// The environment declaration an `env.` read or override bound to, or `None` with a diagnostic
/// when analysis left it unbound or the binding reaches no declaration.
fn environment_target(
    artifact: &ProgramArtifact,
    resolved_module: &ResolvedModule,
    binding: Option<&Name>,
    name: &Name,
    span: TextSpan,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<CodegenReference> {
    let reference = binding.and_then(|binding| {
        resolve_visible_reference(artifact, resolved_module.id, binding.as_str())
    });
    if reference.is_none() {
        diagnostics.push(
            Diagnostic::error("codegen-unresolved-name")
                .with_message(format!(
                    "Environment value 'env.{name}' reaches no declaration, so it cannot be \
                     emitted"
                ))
                .with_label(Label::primary(
                    resolved_module.prepared_module_identity(),
                    span,
                ))
                .build(),
        );
    }
    reference
}

/// Builds a bundle applied by `provide env with`, or added by `a with b`, as one override that
/// names no declaration.
#[allow(clippy::too_many_arguments)]
fn build_bundle_override(
    artifact: &ProgramArtifact,
    resolved_module: &ResolvedModule,
    prepared_cache: &mut PreparedModuleCache,
    lowered_module: &LoweredModule,
    type_env: &TypeEnvironment,
    bundle: ExprId,
    scope: &mut LexicalScope,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<CodegenEnvOverride> {
    let value = build_expression(
        artifact,
        resolved_module,
        prepared_cache,
        lowered_module,
        type_env,
        bundle,
        scope,
        diagnostics,
    )?;
    Some(CodegenEnvOverride {
        target: None,
        path: Vec::new(),
        value,
        formula: false,
    })
}

/// Builds the overrides of a `provide` block, element or bundle.
#[allow(clippy::too_many_arguments)]
fn build_env_overrides(
    artifact: &ProgramArtifact,
    resolved_module: &ResolvedModule,
    prepared_cache: &mut PreparedModuleCache,
    lowered_module: &LoweredModule,
    type_env: &TypeEnvironment,
    overrides: &[ast::EnvOverride],
    scope: &mut LexicalScope,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Vec<CodegenEnvOverride>> {
    let mut built = Vec::with_capacity(overrides.len());
    for provided in overrides {
        let target = environment_target(
            artifact,
            resolved_module,
            provided.binding.as_ref(),
            &provided.name,
            provided.span,
            diagnostics,
        )?;
        let value = build_expression(
            artifact,
            resolved_module,
            prepared_cache,
            lowered_module,
            type_env,
            provided.value,
            scope,
            diagnostics,
        )?;
        built.push(CodegenEnvOverride {
            target: Some(target),
            path: provided
                .path
                .iter()
                .map(|field| field.as_str().to_string())
                .collect(),
            value,
            // Decided once every declaration is built; see `crate::formulas`.
            formula: false,
        });
    }
    Some(built)
}

#[derive(Debug, Default)]
struct LexicalScope {
    scopes: Vec<FxHashSet<String>>,
}

impl LexicalScope {
    fn new() -> Self {
        Self {
            scopes: vec![FxHashSet::default()],
        }
    }

    fn push(&mut self) {
        self.scopes.push(FxHashSet::default());
    }

    fn pop(&mut self) {
        if self.scopes.len() > 1 {
            self.scopes.pop();
        }
    }

    fn insert(&mut self, name: impl Into<String>) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.into());
        }
    }

    fn contains(&self, name: &str) -> bool {
        self.scopes.iter().rev().any(|scope| scope.contains(name))
    }

    /// Declares a prop, which a scope inside this one can hide by its plain name only.
    fn insert_prop(&mut self, name: &str) {
        self.insert(name);
        self.insert(prop_read_name(name).as_str());
    }

    /// The name to read a local by. A read of a prop, `$props.opacity`, is one of its plain name
    /// where nothing hides that.
    fn local_name<'n>(&self, name: &'n str) -> &'n str {
        let Some(prop) = name.strip_prefix(PROP_READ_PREFIX) else {
            return name;
        };
        let nearest = self
            .scopes
            .iter()
            .rev()
            .find(|scope| scope.contains(prop) || scope.contains(name));
        match nearest {
            Some(scope) if scope.contains(name) => prop,
            _ => name,
        }
    }
}

#[derive(Debug, Default)]
struct PreparedModuleCache {
    modules: FxHashMap<u32, PreparedModule>,
}

impl PreparedModuleCache {
    fn get<'a>(
        &'a mut self,
        artifact: &ProgramArtifact,
        module: &ResolvedModule,
    ) -> &'a PreparedModule {
        let key = module.id.as_u32();
        self.modules
            .entry(key)
            .or_insert_with(|| build_prepared_module_for(artifact, module));

        self.modules
            .get(&key)
            .expect("prepared module should be cached")
    }
}

fn build_declaration(
    artifact: &ProgramArtifact,
    resolved_module: &ResolvedModule,
    prepared_cache: &mut PreparedModuleCache,
    lowered_module: &LoweredModule,
    type_env: &TypeEnvironment,
    reference: CodegenReference,
    item: &Item,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<CodegenDeclaration> {
    let span = item_span(item);
    let kind = match item {
        Item::Function(function) => {
            // Each default is built with only the parameters before it in scope, as it reads them.
            let mut scope = LexicalScope::new();
            let mut defaults = Vec::with_capacity(function.params.len());
            for param in &function.params {
                defaults.push(match param.default {
                    Some(default) => Some(build_expression(
                        artifact,
                        resolved_module,
                        prepared_cache,
                        lowered_module,
                        type_env,
                        default,
                        &mut scope,
                        diagnostics,
                    )?),
                    None => None,
                });
                scope.insert_prop(param.name.as_str());
            }
            let body = build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                function.body,
                &mut scope,
                diagnostics,
            )?;
            let declared_return_type = match function.return_type.as_ref() {
                Some(ty) => Some(build_type_ref(
                    artifact,
                    resolved_module,
                    prepared_cache,
                    ty,
                    diagnostics,
                )?),
                None => None,
            };
            let mut params = build_params(
                artifact,
                resolved_module,
                prepared_cache,
                &function.params,
                diagnostics,
            )?;
            for (param, default) in params.iter_mut().zip(defaults) {
                param.default = default;
            }
            CodegenDeclarationKind::Function {
                params,
                body,
                return_type: type_env
                    .lookup(&function.name)
                    .and_then(Type::function_parts)
                    .map(|(_, result)| result.clone())
                    .or_else(|| {
                        type_env
                            .get_expr_type(function.body)
                            .map(Type::without_units)
                    }),
                declared_return_type,
            }
        }
        Item::Value(value) if nx_hir::environment_value_name(value.name.as_str()).is_some() => {
            let mut scope = LexicalScope::new();
            let default = build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                value.value,
                &mut scope,
                diagnostics,
            )?;
            let declared_ty = build_type_ref(
                artifact,
                resolved_module,
                prepared_cache,
                value.ty.as_ref()?,
                diagnostics,
            )?;
            CodegenDeclarationKind::Environment {
                default,
                ty: type_env.lookup(&value.name).map(Type::without_units),
                declared_ty,
            }
        }
        Item::Value(value) => {
            let mut scope = LexicalScope::new();
            let expr = build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                value.value,
                &mut scope,
                diagnostics,
            )?;
            let declared_ty = match value.ty.as_ref() {
                Some(ty) => Some(build_type_ref(
                    artifact,
                    resolved_module,
                    prepared_cache,
                    ty,
                    diagnostics,
                )?),
                None => None,
            };
            CodegenDeclarationKind::Value {
                value: expr,
                ty: type_env
                    .lookup(&value.name)
                    .cloned()
                    .or_else(|| type_env.get_expr_type(value.value).map(Type::without_units)),
                declared_ty,
            }
        }
        Item::Record(record) => {
            let shape = effective_record_shape_of(
                artifact,
                resolved_module,
                prepared_cache,
                record,
                diagnostics,
            )?;
            let erased_params = erased_record_type_params(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                record,
            );
            let mut fields = build_effective_record_fields(
                artifact,
                resolved_module,
                prepared_cache,
                &erase_effective_field_type_parameters(&shape.fields, &erased_params),
                diagnostics,
            )?;
            // A plain generic record is emitted as a real generic, so each field keeps the type
            // reference as written; only `resolved_ty`, which IR reads, is erased.
            let own_params: Vec<String> = if !record.is_derived() {
                for (field, source) in fields.iter_mut().zip(&shape.fields) {
                    field.ty = source.ty.clone();
                }
                record
                    .type_params
                    .iter()
                    .map(|param| param.name.as_str().to_string())
                    .collect()
            } else {
                Vec::new()
            };
            CodegenDeclarationKind::Record {
                fields,
                type_params: own_params,
                bases: record_ancestor_references(
                    artifact,
                    resolved_module,
                    &shape.ancestors,
                    record.span,
                    diagnostics,
                )?,
                is_abstract: record.is_abstract,
                // The target is declared beside its update record, so it resolves here.
                update_target: record.update_target().and_then(|target| {
                    resolve_visible_reference(artifact, resolved_module.id, target.as_str())
                }),
                key_fields: match &shape.key {
                    Some(key) if !record.is_derived() => key
                        .fields
                        .iter()
                        .map(|field| field.as_str().to_string())
                        .collect(),
                    _ => Vec::new(),
                },
            }
        }
        Item::Union(union_def) => {
            let mut cases = Vec::with_capacity(union_def.cases.len());
            for case in &union_def.cases {
                let fields = effective_union_case_fields(
                    artifact,
                    resolved_module,
                    prepared_cache,
                    union_def,
                    case,
                    diagnostics,
                )?;
                cases.push(CodegenUnionCase {
                    name: case.name.as_str().to_string(),
                    fields: build_effective_record_fields(
                        artifact,
                        resolved_module,
                        prepared_cache,
                        &fields,
                        diagnostics,
                    )?,
                    is_constant: union_def.is_constant_case(case),
                    span: case.span,
                });
            }
            CodegenDeclarationKind::Union {
                cases,
                // The target is declared beside its property union, so it resolves here.
                property_target: union_def.property_target().and_then(|target| {
                    resolve_visible_reference(artifact, resolved_module.id, target.as_str())
                }),
                bases: union_base_references(
                    artifact,
                    resolved_module,
                    prepared_cache,
                    union_def,
                    diagnostics,
                )?,
            }
        }
        Item::TypeAlias(alias) => CodegenDeclarationKind::TypeAlias {
            target: alias.ty.clone(),
        },
        Item::Component(component) => CodegenDeclarationKind::Component(build_component(
            artifact,
            resolved_module,
            prepared_cache,
            lowered_module,
            type_env,
            component,
            diagnostics,
        )?),
    };

    Some(CodegenDeclaration {
        reference,
        span,
        kind,
    })
}

fn build_component(
    artifact: &ProgramArtifact,
    resolved_module: &ResolvedModule,
    prepared_cache: &mut PreparedModuleCache,
    lowered_module: &LoweredModule,
    type_env: &TypeEnvironment,
    component: &nx_hir::Component,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<CodegenComponent> {
    let prepared = prepared_cache.get(artifact, resolved_module);
    let contract = match nx_hir::effective_component_contract(prepared, component) {
        Ok(contract) => contract,
        Err(error) => {
            diagnostics.push(component_resolution_diagnostic(resolved_module, &error));
            return None;
        }
    };

    // A type parameter is a type only inside the declaring component, and the resolved IR type of
    // a prop or state field is what a host reads to normalize a value. There is nothing to bind
    // the parameter to there, so the resolved type carries the top type in its place; the declared
    // type is kept as written for the emitters that can carry the parameter.
    let type_params: Vec<Name> = contract
        .type_params
        .iter()
        .map(|param| param.name.clone())
        .collect();

    let mut prop_scope = LexicalScope::new();
    let props = build_effective_component_fields(
        artifact,
        resolved_module,
        prepared_cache,
        &contract.props,
        &type_params,
        &mut prop_scope,
        diagnostics,
    )?;

    let mut state_scope = LexicalScope::new();
    for prop in &props {
        state_scope.insert_prop(prop.name.as_str());
    }
    state_scope.push();
    let state = build_declared_component_fields(
        artifact,
        resolved_module,
        prepared_cache,
        lowered_module,
        type_env,
        &component.state,
        &type_params,
        &mut state_scope,
        diagnostics,
    )?;

    let body = match component.body {
        Some(body) => {
            let mut body_scope = LexicalScope::new();
            for prop in &props {
                body_scope.insert_prop(prop.name.as_str());
            }
            body_scope.push();
            for field in &state {
                body_scope.insert(field.name.as_str());
            }
            Some(build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                body,
                &mut body_scope,
                diagnostics,
            )?)
        }
        None => None,
    };

    let emits = contract
        .emits
        .iter()
        .map(|emit| {
            Some(CodegenComponentEmit {
                name: emit.emit.name.as_str().to_string(),
                action: resolve_reference_in_module_identity(
                    artifact,
                    resolved_module,
                    &emit.module_identity,
                    emit.emit.action_name.as_str(),
                    emit.emit.span,
                    diagnostics,
                )?,
            })
        })
        .collect::<Option<Vec<_>>>()?;

    Some(CodegenComponent {
        is_abstract: component.is_abstract,
        is_external: component.is_external,
        type_params: type_params
            .iter()
            .map(|name| name.as_str().to_string())
            .collect(),
        props,
        state,
        emits,
        body,
        // Set by `link_state_records` once the module's declarations are known.
        state_record: None,
    })
}

/// Points each component at its state record, when the module emits one.
///
/// <para>The state record is emitted only when something references it, its update record, or
/// its property union, so a component whose state is never patched or named has none, and its
/// layout is what it was before state records existed.</para>
fn link_state_records(declarations: &mut [CodegenDeclaration]) {
    let state_records = declarations
        .iter()
        .filter(|declaration| matches!(declaration.kind, CodegenDeclarationKind::Record { .. }))
        .filter_map(|declaration| {
            let component = declaration.reference.name.strip_suffix(".State")?;
            Some((component.to_string(), declaration.reference.clone()))
        })
        .collect::<FxHashMap<_, _>>();
    for declaration in declarations.iter_mut() {
        if let CodegenDeclarationKind::Component(component) = &mut declaration.kind {
            component.state_record = state_records.get(&declaration.reference.name).cloned();
        }
    }
}

/// Resolves `name` as the module with `module_identity` sees it: how an emit's action record is
/// reached, since the emit names it in the module that wrote the `emits` clause.
fn resolve_reference_in_module_identity(
    artifact: &ProgramArtifact,
    resolved_module: &ResolvedModule,
    module_identity: &str,
    name: &str,
    span: TextSpan,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<CodegenReference> {
    let Some(declaring) = artifact
        .resolved_program
        .module_by_prepared_identity(module_identity)
    else {
        diagnostics.push(missing_semantic_data_diagnostic(
            resolved_module,
            &format!("declaring module '{module_identity}' of '{name}'"),
            span,
        ));
        return None;
    };
    let Some(reference) = resolve_visible_reference(artifact, declaring.id, name) else {
        diagnostics.push(missing_semantic_data_diagnostic(
            declaring,
            &format!("declaration '{name}'"),
            span,
        ));
        return None;
    };
    Some(reference)
}

fn build_params(
    artifact: &ProgramArtifact,
    resolved_module: &ResolvedModule,
    prepared_cache: &mut PreparedModuleCache,
    params: &[Param],
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Vec<CodegenParam>> {
    params
        .iter()
        .map(|param| {
            // A parameter declared `p?:T` is typed by its read type, `T?`.
            let ty = param.ty.read_type(param.optional);
            Some(CodegenParam {
                name: param.name.as_str().to_string(),
                resolved_ty: build_type_ref(
                    artifact,
                    resolved_module,
                    prepared_cache,
                    &ty,
                    diagnostics,
                )?,
                ty,
                is_content: param.is_content,
                optional: param.optional,
                default: None,
                span: param.span,
            })
        })
        .collect()
}

fn build_effective_component_fields(
    artifact: &ProgramArtifact,
    resolved_module: &ResolvedModule,
    prepared_cache: &mut PreparedModuleCache,
    fields: &[EffectiveField],
    type_params: &[Name],
    scope: &mut LexicalScope,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Vec<CodegenComponentField>> {
    let mut mapped = Vec::with_capacity(fields.len());
    for field in fields {
        let Some(owner_module) = artifact
            .resolved_program
            .module_by_prepared_identity(&field.module_identity)
        else {
            diagnostics.push(missing_semantic_data_diagnostic(
                resolved_module,
                &format!("component field owner module '{}'", field.module_identity),
                field.span,
            ));
            return None;
        };
        let default = match field.default.as_ref() {
            Some(default) => Some(build_expression_for_module_identity(
                artifact,
                resolved_module,
                prepared_cache,
                &default.module_identity,
                default.expr_id,
                scope,
                diagnostics,
            )?),
            None => None,
        };
        mapped.push(CodegenComponentField {
            name: field.name.as_str().to_string(),
            ty: field.ty.clone(),
            resolved_ty: build_type_ref(
                artifact,
                owner_module,
                prepared_cache,
                &nx_hir::erase_type_parameters(&field.ty, type_params).read_type(field.optional),
                diagnostics,
            )?,
            is_content: field.is_content,
            optional: field.optional,
            is_required: field.is_required,
            default,
            owner_module_id: owner_module.id,
            span: field.span,
        });
        scope.insert(field.name.as_str());
    }
    Some(mapped)
}

fn build_declared_component_fields(
    artifact: &ProgramArtifact,
    resolved_module: &ResolvedModule,
    prepared_cache: &mut PreparedModuleCache,
    lowered_module: &LoweredModule,
    type_env: &TypeEnvironment,
    fields: &[RecordField],
    type_params: &[Name],
    scope: &mut LexicalScope,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Vec<CodegenComponentField>> {
    let mut mapped = Vec::with_capacity(fields.len());
    for field in fields {
        let default = match field.default {
            Some(default) => Some(build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                default,
                scope,
                diagnostics,
            )?),
            None => None,
        };
        mapped.push(CodegenComponentField {
            name: field.name.as_str().to_string(),
            ty: field.ty.clone(),
            resolved_ty: build_type_ref(
                artifact,
                resolved_module,
                prepared_cache,
                &nx_hir::erase_type_parameters(&field.ty, type_params).read_type(field.optional),
                diagnostics,
            )?,
            is_content: field.is_content,
            optional: field.optional,
            is_required: field.default.is_none() && !field.optional,
            default,
            owner_module_id: resolved_module.id,
            span: field.span,
        });
        scope.insert(field.name.as_str());
    }
    Some(mapped)
}

fn build_expression_for_module_identity(
    artifact: &ProgramArtifact,
    diagnostic_module: &ResolvedModule,
    prepared_cache: &mut PreparedModuleCache,
    module_identity: &str,
    expr_id: ExprId,
    scope: &mut LexicalScope,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<CodegenExpression> {
    let Some(owner_module) = artifact
        .resolved_program
        .module_by_prepared_identity(module_identity)
    else {
        diagnostics.push(missing_semantic_data_diagnostic(
            diagnostic_module,
            &format!("expression owner module '{}'", module_identity),
            empty_span(),
        ));
        return None;
    };
    let Some(module_artifact) = module_artifact_for(artifact, owner_module) else {
        diagnostics.push(missing_semantic_data_diagnostic(
            owner_module,
            "module artifact",
            empty_span(),
        ));
        return None;
    };
    let Some(lowered_module) = module_artifact.lowered_module.as_ref() else {
        diagnostics.push(missing_semantic_data_diagnostic(
            owner_module,
            "lowered module",
            empty_span(),
        ));
        return None;
    };
    build_expression(
        artifact,
        owner_module,
        prepared_cache,
        lowered_module.as_ref(),
        &module_artifact.type_env,
        expr_id,
        scope,
        diagnostics,
    )
}

/// The declared field order of the update record `expression` is statically typed as.
fn update_field_order(
    artifact: &ProgramArtifact,
    resolved_module: &ResolvedModule,
    prepared_cache: &mut PreparedModuleCache,
    expression: &CodegenExpression,
) -> Option<Vec<String>> {
    let Some(Type::Named(named)) = expression.ty.as_ref() else {
        return None;
    };
    let prepared = prepared_cache.get(artifact, resolved_module);
    let shape = nx_hir::effective_record_shape_at(prepared, named.origin()?).ok()??;
    Some(
        shape
            .fields
            .iter()
            .map(|field| field.name.as_str().to_string())
            .collect(),
    )
}

/// The fields a record carries, its base's included.
///
/// <para>An inherited field is a field of the record: the interpreter materializes it, and a value
/// constructed from this declaration carries it. Emitting only the declared ones is what left the
/// IR runtime rejecting `name` on a `User` that extends a base declaring it.</para>
fn effective_record_shape_of(
    artifact: &ProgramArtifact,
    resolved_module: &ResolvedModule,
    prepared_cache: &mut PreparedModuleCache,
    record: &nx_hir::RecordDef,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<nx_hir::EffectiveRecordShape> {
    let prepared = prepared_cache.get(artifact, resolved_module);
    match nx_hir::effective_record_shape(prepared, record) {
        Ok(shape) => Some(shape),
        Err(error) => {
            diagnostics.push(record_resolution_diagnostic(resolved_module, &error));
            None
        }
    }
}

/// Maps a record's inheritance chain onto references a runtime can compare.
///
/// Fields are flattened before they reach the IR, so this chain answers only the question
/// flattening cannot: whether a value stamped with one record's name is acceptable where another
/// record is expected. Without it a runtime cannot tell a subtype from a foreign type, and has to
/// reject both.
fn record_ancestor_references(
    artifact: &ProgramArtifact,
    resolved_module: &ResolvedModule,
    ancestors: &[nx_hir::RecordAncestor],
    span: TextSpan,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Vec<CodegenReference>> {
    let mut mapped = Vec::with_capacity(ancestors.len());
    for ancestor in ancestors {
        // A base whose spelling reached no declaration is analysis's diagnostic to report, not
        // this pass's. Leaving it out keeps the chain to the bases a runtime can actually name.
        let Some(origin) = ancestor.origin.as_ref() else {
            continue;
        };
        let Some(base_module) = artifact
            .resolved_program
            .module_by_prepared_identity(origin.module_identity())
        else {
            diagnostics.push(missing_semantic_data_diagnostic(
                resolved_module,
                &format!("record base module '{}'", origin.module_identity()),
                span,
            ));
            return None;
        };
        mapped.push(CodegenReference {
            module_id: base_module.id,
            definition_id: origin.definition_id(),
            name: ancestor.name.as_str().to_string(),
            kind: ResolvedItemKind::Record,
        });
    }
    Some(mapped)
}

/// The fields one union case carries: its union's abstract base's first, then its own.
///
/// This is the order the interpreter materializes them in, and a base field a case overrides must
/// therefore come first here too.
fn effective_union_case_fields(
    artifact: &ProgramArtifact,
    resolved_module: &ResolvedModule,
    prepared_cache: &mut PreparedModuleCache,
    union_def: &nx_hir::UnionDef,
    case: &nx_hir::UnionCaseDef,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Vec<EffectiveField>> {
    let module_identity = resolved_module.prepared_module_identity();
    let mut fields = Vec::new();

    if let Some(base) = union_def.base.as_ref() {
        let prepared = prepared_cache.get(artifact, resolved_module);
        match nx_hir::effective_record_shape_for_name(prepared, base) {
            Ok(Some(shape)) => fields.extend(shape.fields),
            // A base that names nothing resolvable is analysis's diagnostic to report, not this
            // pass's; the case still emits the fields it declares itself.
            Ok(None) => {}
            Err(error) => {
                diagnostics.push(record_resolution_diagnostic(resolved_module, &error));
                return None;
            }
        }
    }

    fields.extend(case.fields.iter().map(|field| {
        EffectiveField::from_record_field(
            nx_hir::RecordField {
                name: field.name.clone(),
                ty: field.ty.clone(),
                is_content: field.is_content,
                optional: field.optional,
                default: field.default,
                doc: None,
                span: field.span,
            },
            module_identity.clone(),
        )
    }));

    Some(fields)
}

/// The bases every case of a union inherits, nearest first.
///
/// A union extends at most one abstract record, so the chain is that base followed by the base's
/// own. Cases carry no separate chain: a case is acceptable wherever the union's base is.
fn union_base_references(
    artifact: &ProgramArtifact,
    resolved_module: &ResolvedModule,
    prepared_cache: &mut PreparedModuleCache,
    union_def: &nx_hir::UnionDef,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Vec<CodegenReference>> {
    let Some(base) = union_def.base.as_ref() else {
        return Some(Vec::new());
    };

    let prepared = prepared_cache.get(artifact, resolved_module);
    let shape = match nx_hir::effective_record_shape_for_name(prepared, base) {
        Ok(Some(shape)) => shape,
        // A base that names nothing resolvable is analysis's diagnostic to report, the same way
        // `effective_union_case_fields` leaves it alone.
        Ok(None) => return Some(Vec::new()),
        Err(error) => {
            diagnostics.push(record_resolution_diagnostic(resolved_module, &error));
            return None;
        }
    };

    let mut ancestors = vec![nx_hir::RecordAncestor {
        name: base.clone(),
        origin: shape.origin.clone(),
    }];
    ancestors.extend(shape.ancestors.iter().cloned());
    record_ancestor_references(
        artifact,
        resolved_module,
        &ancestors,
        union_def.span,
        diagnostics,
    )
}

/// Builds IR fields from a record's effective ones, each default built in the module that wrote it.
///
/// A default may name a field declared before it, so the scope grows as the fields are walked —
/// the same order the interpreter materializes them in.
fn build_effective_record_fields(
    artifact: &ProgramArtifact,
    resolved_module: &ResolvedModule,
    prepared_cache: &mut PreparedModuleCache,
    fields: &[EffectiveField],
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Vec<CodegenRecordField>> {
    let mut scope = LexicalScope::new();
    let mut mapped = Vec::with_capacity(fields.len());
    for field in fields {
        let Some(owner_module) = artifact
            .resolved_program
            .module_by_prepared_identity(&field.module_identity)
        else {
            diagnostics.push(missing_semantic_data_diagnostic(
                resolved_module,
                &format!("record field owner module '{}'", field.module_identity),
                field.span,
            ));
            return None;
        };
        let default = match field.default.as_ref() {
            Some(default) => Some(build_expression_for_module_identity(
                artifact,
                resolved_module,
                prepared_cache,
                &default.module_identity,
                default.expr_id,
                &mut scope,
                diagnostics,
            )?),
            None => None,
        };
        mapped.push(CodegenRecordField {
            name: field.name.as_str().to_string(),
            ty: field.ty.clone(),
            resolved_ty: build_type_ref(
                artifact,
                owner_module,
                prepared_cache,
                &field.ty.read_type(field.optional),
                diagnostics,
            )?,
            is_content: field.is_content,
            optional: field.optional,
            is_required: field.is_required,
            default,
            owner_module_id: owner_module.id,
            span: field.span,
        });
        scope.insert(field.name.as_str());
    }
    Some(mapped)
}

fn build_expression(
    artifact: &ProgramArtifact,
    resolved_module: &ResolvedModule,
    prepared_cache: &mut PreparedModuleCache,
    lowered_module: &LoweredModule,
    type_env: &TypeEnvironment,
    expr_id: ExprId,
    scope: &mut LexicalScope,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<CodegenExpression> {
    let expr = lowered_module.expr(expr_id);
    // Literals and identifiers carry no span of their own; theirs live in the module's span map,
    // which `expr_span` consults before falling back to the node.
    let span = lowered_module.expr_span(expr_id);
    let ty = type_env.get_expr_type(expr_id).map(Type::without_units);
    let kind = match expr {
        ast::Expr::Literal(literal) => CodegenExpressionKind::Literal(literal.clone()),
        ast::Expr::StandardColor { op, args, .. } => CodegenExpressionKind::StandardColor {
            op: *op,
            args: args
                .iter()
                .map(|arg| {
                    build_expression(
                        artifact,
                        resolved_module,
                        prepared_cache,
                        lowered_module,
                        type_env,
                        *arg,
                        scope,
                        diagnostics,
                    )
                })
                .collect::<Option<Vec<_>>>()?,
        },
        ast::Expr::StandardMath { op, args } => CodegenExpressionKind::StandardMath {
            op: *op,
            args: args
                .iter()
                .map(|arg| {
                    build_expression(
                        artifact,
                        resolved_module,
                        prepared_cache,
                        lowered_module,
                        type_env,
                        *arg,
                        scope,
                        diagnostics,
                    )
                })
                .collect::<Option<Vec<_>>>()?,
        },
        // A case already resolved during analysis. The declaration is reached by the origin the
        // node carries, not by looking its union's name back up in the module using it — that name
        // need not be visible here at all.
        ast::Expr::ResolvedUnionCase {
            union,
            case,
            module_identity,
            definition_id,
            properties,
            ..
        } => {
            let mut built = Vec::with_capacity(properties.len());
            for property in properties {
                built.push(CodegenProperty {
                    spread: false,
                    name: property.name.as_str().to_string(),
                    value: build_expression(
                        artifact,
                        resolved_module,
                        prepared_cache,
                        lowered_module,
                        type_env,
                        property.value,
                        scope,
                        diagnostics,
                    )?,
                    span: property.span,
                });
            }
            match build_union_case_from_origin(
                artifact,
                prepared_cache,
                module_identity,
                *definition_id,
                union.as_str(),
                case.as_str(),
                diagnostics,
            ) {
                UnionCaseLookup::Found {
                    union_reference,
                    case,
                    union_is_constant,
                } => CodegenExpressionKind::UnionCase {
                    union_reference,
                    case_name: case.name,
                    is_constant: case.is_constant,
                    union_is_constant,
                    fields: case.fields,
                    properties: built,
                    content_field: None,
                    content: Vec::new(),
                },
                UnionCaseLookup::Failed | UnionCaseLookup::Missing => {
                    diagnostics.push(
                        Diagnostic::error("unresolved-union-case-origin")
                            .with_message(format!(
                                "Union case '{}.{}' resolved during analysis but its declaration \
                                 in '{}' could not be reached during code generation",
                                union, case, module_identity
                            ))
                            .with_label(Label::primary(
                                resolved_module.prepared_module_identity(),
                                span,
                            ))
                            .build(),
                    );
                    return None;
                }
            }
        }
        ast::Expr::EnvRead { name, binding, .. } => CodegenExpressionKind::EnvRead {
            reference: environment_target(
                artifact,
                resolved_module,
                binding.as_ref(),
                name,
                span,
                diagnostics,
            )?,
        },
        ast::Expr::Provide {
            overrides,
            bundle,
            body,
            ..
        } => {
            let overrides = match bundle {
                Some(bundle) => vec![build_bundle_override(
                    artifact,
                    resolved_module,
                    prepared_cache,
                    lowered_module,
                    type_env,
                    *bundle,
                    scope,
                    diagnostics,
                )?],
                None => build_env_overrides(
                    artifact,
                    resolved_module,
                    prepared_cache,
                    lowered_module,
                    type_env,
                    overrides,
                    scope,
                    diagnostics,
                )?,
            };
            let body = build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                *body,
                scope,
                diagnostics,
            )?;
            CodegenExpressionKind::Provide {
                overrides,
                body: Box::new(body),
            }
        }
        ast::Expr::EnvUpdate {
            bases, overrides, ..
        } => {
            let base = match bases.first() {
                Some(base) => Some(Box::new(build_expression(
                    artifact,
                    resolved_module,
                    prepared_cache,
                    lowered_module,
                    type_env,
                    *base,
                    scope,
                    diagnostics,
                )?)),
                None => None,
            };
            // `a with b` on bundles: `b` is one bundle override after `a`'s entries.
            let mut built = Vec::new();
            for extra in bases.iter().skip(1) {
                built.push(build_bundle_override(
                    artifact,
                    resolved_module,
                    prepared_cache,
                    lowered_module,
                    type_env,
                    *extra,
                    scope,
                    diagnostics,
                )?);
            }
            built.extend(build_env_overrides(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                overrides,
                scope,
                diagnostics,
            )?);
            CodegenExpressionKind::EnvUpdate {
                base,
                overrides: built,
            }
        }
        // The checker rewrites every `with` it typed; one left here was not typed.
        ast::Expr::With { span, .. } => {
            diagnostics.push(unsupported_diagnostic(
                resolved_module,
                *span,
                "a `with` the type checker did not resolve cannot be emitted",
            ));
            return None;
        }
        ast::Expr::Ident(name) => {
            let name = scope.local_name(name.as_str());
            let in_scope = scope.contains(name);
            let reference = if in_scope {
                None
            } else {
                resolve_visible_reference(artifact, resolved_module.id, name)
            };
            if !in_scope && reference.is_none() {
                // A name that is neither a local nor a declaration used to emit a slot spelled
                // `unresolved:<name>`, which no runtime can bind — the program built, and failed
                // when it ran. Analysis reports such a name, so reaching here means analysis missed
                // it, and saying so beats emitting IR that cannot run.
                diagnostics.push(
                    Diagnostic::error("codegen-unresolved-name")
                        .with_message(format!(
                            "Name '{}' reaches no binding and no declaration, so it cannot be \
                             emitted",
                            name
                        ))
                        .with_label(Label::primary(
                            resolved_module.prepared_module_identity(),
                            span,
                        ))
                        .build(),
                );
                return None;
            }
            CodegenExpressionKind::Identifier {
                name: name.to_string(),
                reference,
            }
        }
        ast::Expr::BinaryOp { lhs, op, rhs, .. } => {
            let lhs = build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                *lhs,
                scope,
                diagnostics,
            )?;
            let rhs = build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                *rhs,
                scope,
                diagnostics,
            )?;
            CodegenExpressionKind::Binary {
                lhs: Box::new(lhs),
                op: *op,
                rhs: Box::new(rhs),
            }
        }
        ast::Expr::UnaryOp { op, expr, .. } => {
            let expr = build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                *expr,
                scope,
                diagnostics,
            )?;
            CodegenExpressionKind::Unary {
                op: *op,
                expr: Box::new(expr),
            }
        }
        ast::Expr::Concat { lhs, rhs, .. } => {
            let lhs = build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                *lhs,
                scope,
                diagnostics,
            )?;
            let rhs = build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                *rhs,
                scope,
                diagnostics,
            )?;
            CodegenExpressionKind::Concat {
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            }
        }
        // A generated runtime carries every number the same way, so a widening emits nothing. The
        // branch keeps its own type, which is what picks its operators: `n / 2` in a branch
        // widened to `float64` is still integer division.
        ast::Expr::Widen { expr, .. } => {
            return build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                *expr,
                scope,
                diagnostics,
            );
        }
        ast::Expr::ToText { expr, ty, .. } => {
            let expr = build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                *expr,
                scope,
                diagnostics,
            )?;
            CodegenExpressionKind::ToText {
                expr: Box::new(expr),
                ty: *ty,
            }
        }
        ast::Expr::Call { func, args, .. } => {
            // An intrinsic has no callee declaration to build: the checker resolved the name
            // before any binding, and a runtime supplies the operation.
            let intrinsic = match lowered_module.expr(*func) {
                ast::Expr::Ident(name) => nx_hir::UpdateIntrinsic::from_name(name.as_str()),
                _ => None,
            };
            if let Some(intrinsic) = intrinsic {
                let mut mapped_args = Vec::with_capacity(args.len());
                for arg in args {
                    mapped_args.push(build_expression(
                        artifact,
                        resolved_module,
                        prepared_cache,
                        lowered_module,
                        type_env,
                        *arg,
                        scope,
                        diagnostics,
                    )?);
                }
                // `changed` sorts by declaration order, which no runtime can recover from the
                // value once updates have been merged, so the order travels with the call.
                let field_order = if intrinsic == nx_hir::UpdateIntrinsic::Changed {
                    let Some(order) = mapped_args.first().and_then(|arg| {
                        update_field_order(artifact, resolved_module, prepared_cache, arg)
                    }) else {
                        diagnostics.push(missing_semantic_data_diagnostic(
                            resolved_module,
                            "update record declaration of the 'changed' argument",
                            span,
                        ));
                        return None;
                    };
                    Some(order)
                } else {
                    None
                };
                return Some(CodegenExpression {
                    expr_id: expr_id_u32(expr_id),
                    span,
                    ty,
                    kind: CodegenExpressionKind::IntrinsicCall {
                        intrinsic,
                        args: mapped_args,
                        field_order,
                    },
                });
            }
            let callee = build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                *func,
                scope,
                diagnostics,
            )?;
            let mut mapped_args = Vec::with_capacity(args.len());
            for arg in args {
                mapped_args.push(Some(build_expression(
                    artifact,
                    resolved_module,
                    prepared_cache,
                    lowered_module,
                    type_env,
                    *arg,
                    scope,
                    diagnostics,
                )?));
            }
            CodegenExpressionKind::Call {
                callee: Box::new(callee),
                args: mapped_args,
            }
        }
        ast::Expr::If {
            condition,
            then_branch,
            else_branch,
            ..
        } => {
            let condition = build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                *condition,
                scope,
                diagnostics,
            )?;
            let then_branch = build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                *then_branch,
                scope,
                diagnostics,
            )?;
            let else_branch = match else_branch {
                Some(expr) => Some(Box::new(build_expression(
                    artifact,
                    resolved_module,
                    prepared_cache,
                    lowered_module,
                    type_env,
                    *expr,
                    scope,
                    diagnostics,
                )?)),
                None => None,
            };
            CodegenExpressionKind::If {
                condition: Box::new(condition),
                then_branch: Box::new(then_branch),
                else_branch,
            }
        }
        ast::Expr::Match {
            scrutinee,
            arms,
            else_branch,
            ..
        } => {
            let scrutinee = build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                *scrutinee,
                scope,
                diagnostics,
            )?;
            let mut mapped_arms = Vec::with_capacity(arms.len());
            for arm in arms {
                let mut patterns = Vec::with_capacity(arm.patterns.len());
                for pattern in &arm.patterns {
                    patterns.push(build_expression(
                        artifact,
                        resolved_module,
                        prepared_cache,
                        lowered_module,
                        type_env,
                        *pattern,
                        scope,
                        diagnostics,
                    )?);
                }
                let body = build_expression(
                    artifact,
                    resolved_module,
                    prepared_cache,
                    lowered_module,
                    type_env,
                    arm.body,
                    scope,
                    diagnostics,
                )?;
                mapped_arms.push(CodegenMatchArm { patterns, body });
            }
            let else_branch = match else_branch {
                Some(expr) => Some(Box::new(build_expression(
                    artifact,
                    resolved_module,
                    prepared_cache,
                    lowered_module,
                    type_env,
                    *expr,
                    scope,
                    diagnostics,
                )?)),
                None => None,
            };
            CodegenExpressionKind::Match {
                scrutinee: Box::new(scrutinee),
                arms: mapped_arms,
                else_branch,
            }
        }
        ast::Expr::Let {
            name, value, body, ..
        } => {
            let value = build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                *value,
                scope,
                diagnostics,
            )?;
            scope.push();
            scope.insert(name.as_str());
            let body = build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                *body,
                scope,
                diagnostics,
            );
            scope.pop();
            let body = body?;
            CodegenExpressionKind::Let {
                name: name.as_str().to_string(),
                value: Box::new(value),
                body: Box::new(body),
            }
        }
        ast::Expr::Block { stmts, expr, .. } => {
            let mut statements = Vec::with_capacity(stmts.len());
            scope.push();
            for stmt in stmts {
                statements.push(match stmt {
                    ast::Stmt::Let {
                        name, init, span, ..
                    } => {
                        let init = build_expression(
                            artifact,
                            resolved_module,
                            prepared_cache,
                            lowered_module,
                            type_env,
                            *init,
                            scope,
                            diagnostics,
                        )?;
                        scope.insert(name.as_str());
                        CodegenStatement::Let {
                            name: name.as_str().to_string(),
                            init,
                            span: *span,
                        }
                    }
                    ast::Stmt::Expr(expr, _) => CodegenStatement::Expr(build_expression(
                        artifact,
                        resolved_module,
                        prepared_cache,
                        lowered_module,
                        type_env,
                        *expr,
                        scope,
                        diagnostics,
                    )?),
                });
            }
            let expression = match expr {
                Some(expr) => Some(Box::new(build_expression(
                    artifact,
                    resolved_module,
                    prepared_cache,
                    lowered_module,
                    type_env,
                    *expr,
                    scope,
                    diagnostics,
                )?)),
                None => None,
            };
            scope.pop();
            CodegenExpressionKind::Block {
                statements,
                expression,
            }
        }
        ast::Expr::Array { elements, .. } => {
            let mut mapped_elements = Vec::with_capacity(elements.len());
            for element in elements {
                mapped_elements.push(build_expression(
                    artifact,
                    resolved_module,
                    prepared_cache,
                    lowered_module,
                    type_env,
                    *element,
                    scope,
                    diagnostics,
                )?);
            }
            CodegenExpressionKind::Array(mapped_elements)
        }
        ast::Expr::For {
            item,
            index,
            iterable,
            key: written_key,
            body,
            ..
        } => {
            let iterable = build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                *iterable,
                scope,
                diagnostics,
            )?;
            scope.push();
            scope.insert(item.as_str());
            if let Some(index) = index {
                scope.insert(index.as_str());
            }
            let body = build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                *body,
                scope,
                diagnostics,
            );
            // The key the checker recorded: the one the loop writes, built with the item and
            // index in scope like the body, or the item type's key as member reads of the item.
            let loop_key = module_artifact_for(artifact, resolved_module)
                .and_then(|module| module.loop_keys.get(&expr_id).cloned());
            let key = match (loop_key, written_key) {
                (Some(nx_types::LoopKey::Written(_)), Some(written_key)) => Some(build_expression(
                    artifact,
                    resolved_module,
                    prepared_cache,
                    lowered_module,
                    type_env,
                    *written_key,
                    scope,
                    diagnostics,
                )),
                (Some(nx_types::LoopKey::Fields(fields)), None) => Some(Some(default_loop_key(
                    expr_id,
                    span,
                    item.as_str(),
                    &fields,
                ))),
                _ => None,
            };
            scope.pop();
            let body = body?;
            let key = match key {
                Some(key) => Some(Box::new(key?)),
                None => None,
            };
            // Whether this loop counts over a range is the checker's answer, carried in the
            // module's analysis: below the checker the iterable is a record construction like any
            // other.
            let over_range = module_artifact_for(artifact, resolved_module)
                .is_some_and(|module| module.range_for_expressions.contains(&expr_id));
            CodegenExpressionKind::For {
                item: item.as_str().to_string(),
                index: index.as_ref().map(|name| name.as_str().to_string()),
                iterable: Box::new(iterable),
                body: Box::new(body),
                key,
                over_range,
            }
        }
        ast::Expr::Index { base, index, .. } => {
            let base = build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                *base,
                scope,
                diagnostics,
            )?;
            let index = build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                *index,
                scope,
                diagnostics,
            )?;
            CodegenExpressionKind::Index {
                base: Box::new(base),
                index: Box::new(index),
            }
        }
        ast::Expr::Member { base, member, .. } => {
            let combined_reference = qualified_member_reference(
                artifact,
                resolved_module.id,
                lowered_module,
                *base,
                member.as_str(),
                scope,
            );
            match build_union_case_for_member(
                artifact,
                resolved_module.id,
                prepared_cache,
                lowered_module,
                *base,
                member.as_str(),
                scope,
                diagnostics,
            ) {
                UnionCaseLookup::Found {
                    union_reference,
                    case,
                    union_is_constant,
                } => {
                    return Some(CodegenExpression {
                        expr_id: expr_id_u32(expr_id),
                        span,
                        ty,
                        kind: CodegenExpressionKind::UnionCase {
                            union_reference,
                            case_name: case.name,
                            is_constant: case.is_constant,
                            union_is_constant,
                            fields: case.fields,
                            properties: Vec::new(),
                            content_field: None,
                            content: Vec::new(),
                        },
                    });
                }
                UnionCaseLookup::Failed => {
                    return None;
                }
                UnionCaseLookup::Missing => {}
            }
            let mut base_diagnostics = Vec::new();
            let built = build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                *base,
                scope,
                &mut base_diagnostics,
            );
            let base = match built {
                Some(base) => {
                    diagnostics.append(&mut base_diagnostics);
                    base
                }
                // An import alias binds one visible name, dots and all: `value as One.value` binds
                // `One.value`, and there is no `One` to take a member of. The whole name resolved
                // above, so the base here is a spelling rather than a value, and it is emitted as
                // the name it is.
                None if combined_reference.is_some() => {
                    match unbound_name_expression(lowered_module, *base) {
                        Some(base) => base,
                        None => {
                            diagnostics.append(&mut base_diagnostics);
                            return None;
                        }
                    }
                }
                None => {
                    diagnostics.append(&mut base_diagnostics);
                    return None;
                }
            };
            CodegenExpressionKind::Member {
                base: Box::new(base),
                member: member.as_str().to_string(),
                reference: combined_reference,
            }
        }
        ast::Expr::OptionalMember { base, member, .. } => CodegenExpressionKind::OptionalMember {
            base: Box::new(build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                *base,
                scope,
                diagnostics,
            )?),
            member: member.as_str().to_string(),
        },
        ast::Expr::Exists { operand, .. } => CodegenExpressionKind::Exists {
            operand: Box::new(build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                *operand,
                scope,
                diagnostics,
            )?),
        },
        ast::Expr::Coalesce { left, right, .. } => CodegenExpressionKind::Coalesce {
            lhs: Box::new(build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                *left,
                scope,
                diagnostics,
            )?),
            rhs: Box::new(build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                *right,
                scope,
                diagnostics,
            )?),
        },
        ast::Expr::RecordLiteral {
            record,
            properties,
            declared_in,
            ..
        } => {
            let mut mapped_properties = Vec::with_capacity(properties.len());
            for property in properties {
                mapped_properties.push(CodegenProperty {
                    spread: false,
                    name: property.name.as_str().to_string(),
                    value: build_expression(
                        artifact,
                        resolved_module,
                        prepared_cache,
                        lowered_module,
                        type_env,
                        property.value,
                        scope,
                        diagnostics,
                    )?,
                    span: property.span,
                });
            }
            let (declaring_module, record_name) = match declared_in
                .as_ref()
                .and_then(|origin| declared_record_name(artifact, origin))
            {
                Some((module_id, name)) => (module_id, name),
                None => (resolved_module.id, record.as_str().to_string()),
            };
            let shape = record_literal_shape(
                artifact,
                declaring_module,
                prepared_cache,
                &record_name,
                diagnostics,
            )?;
            CodegenExpressionKind::Record {
                name: shape.name,
                reference: shape.reference,
                fields: shape.fields,
                properties: mapped_properties,
                content_field: None,
                content: Vec::new(),
                is_update: shape.is_update,
            }
        }
        ast::Expr::Element { element, .. } => build_element_expression(
            artifact,
            resolved_module,
            lowered_module,
            type_env,
            *element,
            prepared_cache,
            scope,
            diagnostics,
        )?,
        // A handler is always the value of an element property, which `build_element_expression`
        // builds with the element's own component reference.
        ast::Expr::ActionHandler { span, .. } => {
            diagnostics.push(unsupported_diagnostic(
                resolved_module,
                *span,
                "an action handler outside an element property cannot be emitted",
            ));
            return None;
        }
        ast::Expr::Error(span) => {
            diagnostics.push(unsupported_diagnostic(
                resolved_module,
                *span,
                "malformed expressions cannot be emitted",
            ));
            return None;
        }
        // Type analysis resolves every contextual name before codegen runs, so one reaching here
        // means analysis was skipped rather than that the source is ambiguous.
        ast::Expr::ContextualName { span, .. } => {
            diagnostics.push(unsupported_diagnostic(
                resolved_module,
                *span,
                "unresolved contextual name cannot be emitted",
            ));
            return None;
        }
        // Type analysis gives every number with a unit a value or reports it.
        ast::Expr::SuffixedLiteral { span, .. } => {
            diagnostics.push(unsupported_diagnostic(
                resolved_module,
                *span,
                "an unresolved number with a unit cannot be emitted",
            ));
            return None;
        }
        // Type analysis gives values in parentheses a record or a case, or reports them.
        ast::Expr::Construct { span, .. } => {
            diagnostics.push(unsupported_diagnostic(
                resolved_module,
                *span,
                "unresolved values in parentheses cannot be emitted",
            ));
            return None;
        }
        // The check the checker placed where a value enters a constrained site.
        ast::Expr::ConstraintCheck {
            expr,
            base,
            interval,
            site,
            ..
        } => {
            let operand = build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                *expr,
                scope,
                diagnostics,
            )?;
            CodegenExpressionKind::ConstraintCheck {
                operand: Box::new(operand),
                ty: CodegenTypeRef::Constrained {
                    base: base.as_str().to_string(),
                    interval: *interval,
                },
                site: site.as_str().to_string(),
            }
        }
        // A numeric pattern reads its interval from the type the checker gave it, which is at the
        // scrutinee's base with integer ends normalized.
        ast::Expr::NumericPattern { span, .. } => match ty.as_ref().and_then(Type::constraint) {
            Some((base, interval)) => CodegenExpressionKind::IntervalPattern {
                ty: CodegenTypeRef::Constrained {
                    base: base.as_str().to_string(),
                    interval,
                },
            },
            None => {
                diagnostics.push(unsupported_diagnostic(
                    resolved_module,
                    *span,
                    "a numeric pattern without a checked interval cannot be emitted",
                ));
                return None;
            }
        },
        // A range expression is rewritten into a record construction after checking, so one
        // reaching here means analysis was skipped.
        ast::Expr::Range { span, .. } => {
            diagnostics.push(unsupported_diagnostic(
                resolved_module,
                *span,
                "a range expression must be rewritten into a record construction before emission",
            ));
            return None;
        }
    };

    Some(CodegenExpression {
        expr_id: expr_id_u32(expr_id),
        span,
        ty,
        kind,
    })
}

/// Builds a handler bound as a property of an element whose tag resolves to `component`: the
/// descriptor's own reference, so the handler names the component the descriptor does however the
/// binding module spells it.
#[allow(clippy::too_many_arguments)]
fn build_action_handler(
    artifact: &ProgramArtifact,
    resolved_module: &ResolvedModule,
    prepared_cache: &mut PreparedModuleCache,
    lowered_module: &LoweredModule,
    type_env: &TypeEnvironment,
    expr_id: ExprId,
    component: CodegenReference,
    scope: &mut LexicalScope,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<CodegenExpression> {
    let ast::Expr::ActionHandler {
        emit,
        action_name,
        action_module_identity,
        owner,
        body,
        span: handler_span,
        ..
    } = lowered_module.expr(expr_id)
    else {
        unreachable!("build_action_handler is called for handler expressions only");
    };
    // The action record is declared where the emit was written, which need not be the module
    // binding the handler; `None` means the binding's own module.
    let action_module_identity = action_module_identity
        .clone()
        .unwrap_or_else(|| resolved_module.prepared_module_identity());
    let action = resolve_reference_in_module_identity(
        artifact,
        resolved_module,
        &action_module_identity,
        action_name.as_str(),
        *handler_span,
        diagnostics,
    )?;
    let owner_reference = match owner {
        Some(owner) => {
            let Some(reference) =
                resolve_visible_reference(artifact, resolved_module.id, owner.as_str())
            else {
                diagnostics.push(missing_semantic_data_diagnostic(
                    resolved_module,
                    &format!("handler owner component '{}'", owner.as_str()),
                    *handler_span,
                ));
                return None;
            };
            Some(reference)
        }
        None => None,
    };
    scope.push();
    scope.insert("action");
    let body = build_expression(
        artifact,
        resolved_module,
        prepared_cache,
        lowered_module,
        type_env,
        *body,
        scope,
        diagnostics,
    );
    scope.pop();
    Some(CodegenExpression {
        expr_id: expr_id_u32(expr_id),
        span: lowered_module.expr_span(expr_id),
        ty: type_env.get_expr_type(expr_id).map(Type::without_units),
        kind: CodegenExpressionKind::ActionHandler(CodegenActionHandler {
            component,
            emit: emit.as_str().to_string(),
            action,
            owner: owner_reference,
            body: Box::new(body?),
            reads_environment: false,
        }),
    })
}

/// Build each conditional as a lazy expression returning an intrinsic binding bag. The outer
/// property list spreads that bag at the fragment's authored position.
#[allow(clippy::too_many_arguments)]
fn build_property_entries(
    artifact: &ProgramArtifact,
    resolved_module: &ResolvedModule,
    lowered_module: &LoweredModule,
    type_env: &TypeEnvironment,
    entries: &[PropertyEntry],
    element: &nx_hir::Element,
    prepared_cache: &mut PreparedModuleCache,
    scope: &mut LexicalScope,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Vec<CodegenProperty>> {
    let mut properties = Vec::new();
    for entry in entries {
        if let PropertyEntry::Value(property) = entry {
            let value = if matches!(
                lowered_module.expr(property.value),
                ast::Expr::ActionHandler { .. }
            ) {
                let Some(component) =
                    resolve_visible_reference(artifact, resolved_module.id, element.tag.as_str())
                        .filter(|reference| reference.kind == ResolvedItemKind::Component)
                else {
                    diagnostics.push(missing_semantic_data_diagnostic(
                        resolved_module,
                        &format!("handler component '{}'", element.tag.as_str()),
                        property.span,
                    ));
                    return None;
                };
                build_action_handler(
                    artifact,
                    resolved_module,
                    prepared_cache,
                    lowered_module,
                    type_env,
                    property.value,
                    component,
                    scope,
                    diagnostics,
                )?
            } else {
                build_expression(
                    artifact,
                    resolved_module,
                    prepared_cache,
                    lowered_module,
                    type_env,
                    property.value,
                    scope,
                    diagnostics,
                )?
            };
            properties.push(CodegenProperty {
                spread: false,
                name: property.key.as_str().to_string(),
                value,
                span: property.span,
            });

            continue;
        }
        let span = entry.span();
        let mut expression = |expr| {
            build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                expr,
                scope,
                diagnostics,
            )
        };
        // Build guards before recursively building their bodies; the model still evaluates them
        // lazily at runtime. Source analysis has already checked every branch and its narrowing.
        let kind = match entry {
            PropertyEntry::If {
                condition,
                then_entries,
                else_entries,
                ..
            } => {
                let condition = expression(*condition)?;
                let then_branch = build_binding_bag(
                    artifact,
                    resolved_module,
                    lowered_module,
                    type_env,
                    then_entries,
                    element,
                    prepared_cache,
                    scope,
                    diagnostics,
                    span,
                )?;
                let else_branch = build_binding_bag(
                    artifact,
                    resolved_module,
                    lowered_module,
                    type_env,
                    else_entries,
                    element,
                    prepared_cache,
                    scope,
                    diagnostics,
                    span,
                )?;
                CodegenExpressionKind::If {
                    condition: Box::new(condition),
                    then_branch: Box::new(then_branch),
                    else_branch: Some(Box::new(else_branch)),
                }
            }
            PropertyEntry::ConditionList {
                arms, else_entries, ..
            } => {
                let mut tail = build_binding_bag(
                    artifact,
                    resolved_module,
                    lowered_module,
                    type_env,
                    else_entries,
                    element,
                    prepared_cache,
                    scope,
                    diagnostics,
                    span,
                )?;
                for arm in arms.iter().rev() {
                    let condition = build_expression(
                        artifact,
                        resolved_module,
                        prepared_cache,
                        lowered_module,
                        type_env,
                        arm.condition,
                        scope,
                        diagnostics,
                    )?;
                    let body = build_binding_bag(
                        artifact,
                        resolved_module,
                        lowered_module,
                        type_env,
                        &arm.entries,
                        element,
                        prepared_cache,
                        scope,
                        diagnostics,
                        arm.span,
                    )?;
                    tail = CodegenExpression {
                        expr_id: 0,
                        span,
                        ty: None,
                        kind: CodegenExpressionKind::If {
                            condition: Box::new(condition),
                            then_branch: Box::new(body),
                            else_branch: Some(Box::new(tail)),
                        },
                    };
                }
                tail.kind
            }
            PropertyEntry::Match {
                scrutinee,
                arms,
                else_entries,
                ..
            } => {
                let scrutinee = expression(*scrutinee)?;
                let mut mapped_arms = Vec::new();
                for arm in arms {
                    let mut patterns = Vec::new();
                    for pattern in &arm.patterns {
                        patterns.push(build_expression(
                            artifact,
                            resolved_module,
                            prepared_cache,
                            lowered_module,
                            type_env,
                            *pattern,
                            scope,
                            diagnostics,
                        )?);
                    }
                    let body = build_binding_bag(
                        artifact,
                        resolved_module,
                        lowered_module,
                        type_env,
                        &arm.entries,
                        element,
                        prepared_cache,
                        scope,
                        diagnostics,
                        arm.span,
                    )?;
                    mapped_arms.push(CodegenMatchArm { patterns, body });
                }
                let otherwise = build_binding_bag(
                    artifact,
                    resolved_module,
                    lowered_module,
                    type_env,
                    else_entries,
                    element,
                    prepared_cache,
                    scope,
                    diagnostics,
                    span,
                )?;
                CodegenExpressionKind::Match {
                    scrutinee: Box::new(scrutinee),
                    arms: mapped_arms,
                    else_branch: Some(Box::new(otherwise)),
                }
            }
            // Checking replaced each spread by the entries it means.
            PropertyEntry::Value(_) | PropertyEntry::Spread { .. } => unreachable!(),
        };
        properties.push(CodegenProperty {
            spread: true,
            name: String::new(),
            span,
            value: CodegenExpression {
                expr_id: 0,
                span,
                ty: None,
                kind,
            },
        });
    }
    Some(properties)
}

#[allow(clippy::too_many_arguments)]
fn build_binding_bag(
    artifact: &ProgramArtifact,
    resolved_module: &ResolvedModule,
    lowered_module: &LoweredModule,
    type_env: &TypeEnvironment,
    entries: &[PropertyEntry],
    element: &nx_hir::Element,
    prepared_cache: &mut PreparedModuleCache,
    scope: &mut LexicalScope,
    diagnostics: &mut Vec<Diagnostic>,
    span: TextSpan,
) -> Option<CodegenExpression> {
    let properties = build_property_entries(
        artifact,
        resolved_module,
        lowered_module,
        type_env,
        entries,
        element,
        prepared_cache,
        scope,
        diagnostics,
    )?;
    Some(CodegenExpression {
        expr_id: 0,
        span,
        ty: None,
        kind: CodegenExpressionKind::Element(CodegenElement {
            element_id: 0,
            tag: "$bindings".into(),
            properties,
            content: Vec::new(),
            deferred: false,
        }),
    })
}

fn build_element_expression(
    artifact: &ProgramArtifact,
    resolved_module: &ResolvedModule,
    lowered_module: &LoweredModule,
    type_env: &TypeEnvironment,
    element_id: nx_hir::ElementId,
    prepared_cache: &mut PreparedModuleCache,
    scope: &mut LexicalScope,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<CodegenExpressionKind> {
    let element = lowered_module.element(element_id);
    let mut mapped = CodegenElement::from_id(element_id, &element.tag);
    mapped.properties = build_property_entries(
        artifact,
        resolved_module,
        lowered_module,
        type_env,
        element.property_entries(),
        element,
        prepared_cache,
        scope,
        diagnostics,
    )?;
    for content in &element.content {
        mapped.content.push(build_expression(
            artifact,
            resolved_module,
            prepared_cache,
            lowered_module,
            type_env,
            *content,
            scope,
            diagnostics,
        )?);
    }
    // A tag that analysis resolved to a function-typed value in scope is a call of that value by
    // name, ahead of any declaration the name might also reach. Body content binds under the
    // callee type's content parameter, which analysis recorded with the call.
    if let Some(call) = module_artifact_for(artifact, resolved_module)
        .and_then(|module_artifact| module_artifact.function_value_calls.get(&element_id))
    {
        // The callee is a lexical binding when the call sits inside the function or component that
        // binds it, and a declaration reference when it names a top-level `let` of function type,
        // exactly as a bare identifier in expression position resolves.
        // A dotted tag is the expression it spells.
        let callee = if let Some(value) = element.tag_value {
            build_expression(
                artifact,
                resolved_module,
                prepared_cache,
                lowered_module,
                type_env,
                value,
                scope,
                diagnostics,
            )?
        } else {
            let in_scope = scope.contains(element.tag.as_str());
            let reference = if in_scope {
                None
            } else {
                resolve_visible_reference(artifact, resolved_module.id, element.tag.as_str())
            };
            if !in_scope && reference.is_none() {
                diagnostics.push(missing_semantic_data_diagnostic(
                    resolved_module,
                    &format!("function-typed binding '{}'", element.tag.as_str()),
                    element.span,
                ));
                return None;
            }
            CodegenExpression {
                expr_id: 0,
                span: element.span,
                ty: None,
                kind: CodegenExpressionKind::Identifier {
                    name: element.tag.as_str().to_string(),
                    reference,
                },
            }
        };
        let mut args = mapped.properties;
        if !mapped.content.is_empty() {
            let Some(content_param) = &call.content else {
                diagnostics.push(missing_semantic_data_diagnostic(
                    resolved_module,
                    &format!("content parameter of '{}'", element.tag.as_str()),
                    element.span,
                ));
                return None;
            };
            args.push(CodegenProperty {
                spread: false,
                name: content_param.as_str().to_string(),
                value: content_expression(mapped.content, element.span),
                span: element.span,
            });
        }
        return Some(CodegenExpressionKind::NamedCall {
            callee: Box::new(callee),
            args,
        });
    }

    match build_union_case_for_tag(
        artifact,
        resolved_module.id,
        prepared_cache,
        element.tag.as_str(),
        diagnostics,
    ) {
        UnionCaseLookup::Found {
            union_reference,
            case,
            union_is_constant,
        } => {
            let content_field = case
                .fields
                .iter()
                .find(|field| field.is_content)
                .map(|field| field.name.clone());
            Some(CodegenExpressionKind::UnionCase {
                union_reference,
                case_name: case.name,
                is_constant: case.is_constant,
                union_is_constant,
                fields: case.fields,
                properties: mapped.properties,
                content_field,
                content: mapped.content,
            })
        }
        UnionCaseLookup::Failed => None,
        UnionCaseLookup::Missing => {
            let Some(reference) =
                resolve_visible_reference(artifact, resolved_module.id, element.tag.as_str())
            else {
                return Some(CodegenExpressionKind::Element(mapped));
            };

            let reference = if reference.kind == ResolvedItemKind::TypeAlias {
                match build_type_ref(
                    artifact,
                    resolved_module,
                    prepared_cache,
                    &ast::TypeRef::Name(element.tag.clone()),
                    diagnostics,
                )? {
                    CodegenTypeRef::Nominal { reference, .. } => reference,
                    _ => return Some(CodegenExpressionKind::Element(mapped)),
                }
            } else {
                reference
            };
            match reference.kind {
                ResolvedItemKind::Function => build_function_element_call(
                    artifact,
                    resolved_module,
                    element.span,
                    reference,
                    mapped.properties,
                    mapped.content,
                    diagnostics,
                ),
                ResolvedItemKind::Component => build_component_descriptor_expression(
                    artifact,
                    resolved_module,
                    prepared_cache,
                    reference,
                    mapped.properties,
                    mapped.content,
                    diagnostics,
                ),
                ResolvedItemKind::Record => {
                    let shape = record_literal_shape(
                        artifact,
                        resolved_module.id,
                        prepared_cache,
                        element.tag.as_str(),
                        diagnostics,
                    )?;
                    let content_field = shape
                        .fields
                        .iter()
                        .find(|field| field.is_content)
                        .map(|field| field.name.clone());
                    Some(CodegenExpressionKind::Record {
                        name: shape.name,
                        reference: shape.reference,
                        fields: shape.fields,
                        properties: mapped.properties,
                        content_field,
                        content: mapped.content,
                        is_update: shape.is_update,
                    })
                }
                _ => Some(CodegenExpressionKind::Element(mapped)),
            }
        }
    }
}

fn build_function_element_call(
    artifact: &ProgramArtifact,
    resolved_module: &ResolvedModule,
    element_span: TextSpan,
    function_reference: CodegenReference,
    properties: Vec<CodegenProperty>,
    content: Vec<CodegenExpression>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<CodegenExpressionKind> {
    if properties.iter().any(|property| property.spread) {
        let params = function_params_from_reference(
            artifact,
            resolved_module,
            &function_reference,
            diagnostics,
        )?;
        let mut args = properties;
        if !content.is_empty() {
            let (name, _, _) = params.iter().find(|(_, content, _)| *content)?;
            args.push(CodegenProperty {
                spread: false,
                name: name.clone(),
                span: element_span,
                value: content_expression(content, element_span),
            });
        }
        return Some(CodegenExpressionKind::NamedCall {
            callee: Box::new(CodegenExpression {
                expr_id: 0,
                span: element_span,
                ty: None,
                kind: CodegenExpressionKind::Identifier {
                    name: function_reference.name.clone(),
                    reference: Some(function_reference),
                },
            }),
            args,
        });
    }
    let params = function_params_from_reference(
        artifact,
        resolved_module,
        &function_reference,
        diagnostics,
    )?;

    // Arguments bind by name and travel by position. A parameter left out travels as `None`,
    // and the function fills it — with its default, or with empty — so the default a caller
    // gets is the one the function declares.
    let mut consumed = FxHashSet::default();
    let mut args = Vec::with_capacity(params.len());
    for (name, is_content, omissible) in &params {
        if let Some(property) = properties.iter().find(|property| &property.name == name) {
            consumed.insert(property.name.clone());
            args.push(Some(property.value.clone()));
        } else if *is_content && !content.is_empty() {
            args.push(Some(content_expression(content.clone(), element_span)));
        } else if *omissible {
            args.push(None);
        } else {
            diagnostics.push(unsupported_diagnostic(
                resolved_module,
                element_span,
                format!(
                    "function element call '{}' is missing argument '{}'",
                    function_reference.name, name
                ),
            ));
            return None;
        }
    }
    while matches!(args.last(), Some(None)) {
        args.pop();
    }

    if let Some(property) = properties
        .iter()
        .find(|property| !consumed.contains(&property.name))
    {
        diagnostics.push(unsupported_diagnostic(
            resolved_module,
            property.span,
            format!(
                "function element call '{}' has no parameter '{}'",
                function_reference.name, property.name
            ),
        ));
        return None;
    }

    Some(CodegenExpressionKind::Call {
        callee: Box::new(CodegenExpression {
            expr_id: 0,
            span: element_span,
            ty: None,
            kind: CodegenExpressionKind::Identifier {
                name: function_reference.name.clone(),
                reference: Some(function_reference),
            },
        }),
        args,
    })
}

fn build_component_descriptor_expression(
    artifact: &ProgramArtifact,
    resolved_module: &ResolvedModule,
    prepared_cache: &mut PreparedModuleCache,
    component_reference: CodegenReference,
    properties: Vec<CodegenProperty>,
    content: Vec<CodegenExpression>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<CodegenExpressionKind> {
    let Some(target_module) = artifact
        .resolved_program
        .module(component_reference.module_id)
    else {
        diagnostics.push(missing_semantic_data_diagnostic(
            resolved_module,
            "component target module",
            empty_span(),
        ));
        return None;
    };
    let Some(Item::Component(component)) = target_module
        .lowered_module
        .item_by_definition(component_reference.definition_id)
    else {
        diagnostics.push(missing_semantic_data_diagnostic(
            target_module,
            "component declaration",
            empty_span(),
        ));
        return None;
    };
    if component.is_abstract {
        diagnostics.push(unsupported_diagnostic(
            target_module,
            component.span,
            format!(
                "abstract component '{}' cannot be constructed by executable codegen",
                component_reference.name
            ),
        ));
        return None;
    }

    let prepared = prepared_cache.get(artifact, target_module);
    let contract = match nx_hir::effective_component_contract(prepared, component) {
        Ok(contract) => contract,
        Err(error) => {
            diagnostics.push(component_resolution_diagnostic(target_module, &error));
            return None;
        }
    };
    let content_field = contract
        .content_prop()
        .map(|field| field.name.as_str().to_string());

    Some(CodegenExpressionKind::ComponentDescriptor(
        CodegenComponentDescriptor {
            component: component_reference,
            target_kind: if component.is_external {
                CodegenComponentTargetKind::External
            } else {
                CodegenComponentTargetKind::Normal
            },
            properties,
            content_field,
            content,
            deferred: false,
        },
    ))
}

/// The parameters of the function declaration `reference` names, each as its name, whether it
/// receives body content, and whether a call may leave it out.
fn function_params_from_reference(
    artifact: &ProgramArtifact,
    resolved_module: &ResolvedModule,
    reference: &CodegenReference,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Vec<(String, bool, bool)>> {
    let Some(target_module) = artifact.resolved_program.module(reference.module_id) else {
        diagnostics.push(missing_semantic_data_diagnostic(
            resolved_module,
            "function target module",
            empty_span(),
        ));
        return None;
    };
    let Some(Item::Function(function)) = target_module
        .lowered_module
        .item_by_definition(reference.definition_id)
    else {
        diagnostics.push(missing_semantic_data_diagnostic(
            target_module,
            "function declaration",
            empty_span(),
        ));
        return None;
    };

    Some(
        function
            .params
            .iter()
            .map(|param| {
                (
                    param.name.as_str().to_string(),
                    param.is_content,
                    param.is_omissible(),
                )
            })
            .collect(),
    )
}

fn content_expression(content: Vec<CodegenExpression>, span: TextSpan) -> CodegenExpression {
    if content.len() == 1 {
        return content
            .into_iter()
            .next()
            .expect("content has one expression");
    }

    CodegenExpression {
        expr_id: 0,
        span,
        ty: None,
        kind: CodegenExpressionKind::Array(content),
    }
}

enum UnionCaseLookup {
    Missing,
    Failed,
    Found {
        union_reference: CodegenReference,
        case: CodegenUnionCase,
        /// Whether every case of the declaring union is constant.
        union_is_constant: bool,
    },
}

fn build_union_case_for_member(
    artifact: &ProgramArtifact,
    module_id: RuntimeModuleId,
    prepared_cache: &mut PreparedModuleCache,
    lowered_module: &LoweredModule,
    base: ExprId,
    member: &str,
    scope: &LexicalScope,
    diagnostics: &mut Vec<Diagnostic>,
) -> UnionCaseLookup {
    let Some(base_name) = flattened_visible_name(lowered_module, base, scope) else {
        return UnionCaseLookup::Missing;
    };
    let Some(reference) = resolve_visible_union(artifact, module_id, &base_name) else {
        return UnionCaseLookup::Missing;
    };
    build_union_case_from_reference(artifact, prepared_cache, reference, member, diagnostics)
}

/// Builds the name segments of a member chain as an expression, without resolving them.
///
/// This is for a base that is part of a name rather than a value of its own — the `One` of a
/// `One.value` import alias. Only plain names are spelled this way; anything else is a real
/// expression and is built as one.
fn unbound_name_expression(
    lowered_module: &LoweredModule,
    expr: ExprId,
) -> Option<CodegenExpression> {
    match lowered_module.expr(expr) {
        ast::Expr::Ident(name) => Some(CodegenExpression {
            expr_id: expr_id_u32(expr),
            span: lowered_module.expr(expr).span(),
            ty: None,
            kind: CodegenExpressionKind::Identifier {
                name: name.as_str().to_string(),
                reference: None,
            },
        }),
        ast::Expr::Member { base, member, .. } => Some(CodegenExpression {
            expr_id: expr_id_u32(expr),
            span: lowered_module.expr(expr).span(),
            ty: None,
            kind: CodegenExpressionKind::Member {
                base: Box::new(unbound_name_expression(lowered_module, *base)?),
                member: member.as_str().to_string(),
                reference: None,
            },
        }),
        _ => None,
    }
}

/// The whole name a member chain spells, when every segment is a plain name.
///
/// <para>An import alias binds one visible name, dots and all: `Fit as ui.Fit` binds `ui.Fit`, and
/// there is no `ui` to take a member of. Reading only a single-segment base leaves `ui.Fit.cover`
/// lowered as a member access on a name that reaches nothing, which is what put an `unresolved:`
/// slot and a null case reference into otherwise clean output.</para>
fn flattened_visible_name(
    lowered_module: &LoweredModule,
    expr: ExprId,
    scope: &LexicalScope,
) -> Option<String> {
    match lowered_module.expr(expr) {
        ast::Expr::Ident(name) => {
            if scope.contains(name.as_str()) {
                return None;
            }
            Some(name.as_str().to_string())
        }
        ast::Expr::Member { base, member, .. } => {
            let base = flattened_visible_name(lowered_module, *base, scope)?;
            Some(format!("{}.{}", base, member.as_str()))
        }
        _ => None,
    }
}

fn build_union_case_for_tag(
    artifact: &ProgramArtifact,
    module_id: RuntimeModuleId,
    prepared_cache: &mut PreparedModuleCache,
    tag: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> UnionCaseLookup {
    let Some((union_name, case_name)) = tag.rsplit_once('.') else {
        return UnionCaseLookup::Missing;
    };
    let Some(reference) = resolve_visible_union(artifact, module_id, union_name) else {
        return UnionCaseLookup::Missing;
    };
    build_union_case_from_reference(artifact, prepared_cache, reference, case_name, diagnostics)
}

/// The union a visible name reaches, directly or through type aliases, as `g.Color` in
/// `g.Color.srgb` where `@nx/graphics` aliases `@nx/color`'s `Color`.
fn resolve_visible_union(
    artifact: &ProgramArtifact,
    module_id: RuntimeModuleId,
    visible_name: &str,
) -> Option<CodegenReference> {
    let mut reference = resolve_visible_reference(artifact, module_id, visible_name)?;
    // An alias chain is finite in a checked program; the bound only guards a malformed one.
    for _ in 0..32 {
        match reference.kind {
            nx_program::ResolvedItemKind::Union => return Some(reference),
            nx_program::ResolvedItemKind::TypeAlias => {
                let module = artifact.resolved_program.module(reference.module_id)?;
                let ast::TypeRef::Name(target) =
                    type_alias_target(artifact, module, reference.definition_id)?
                else {
                    return None;
                };
                reference = resolve_visible_reference(artifact, module.id, target.as_str())?;
            }
            _ => return None,
        }
    }
    None
}

/// Builds a union case from the declaring origin an analysis-resolved reference carries.
fn build_union_case_from_origin(
    artifact: &ProgramArtifact,
    prepared_cache: &mut PreparedModuleCache,
    module_identity: &str,
    definition_id: LocalDefinitionId,
    union_name: &str,
    case_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> UnionCaseLookup {
    let Some(target_module) = artifact
        .resolved_program
        .module_by_prepared_identity(module_identity)
    else {
        return UnionCaseLookup::Missing;
    };
    let reference = reference_from_resolved_module(
        artifact,
        target_module.id,
        definition_id,
        union_name,
        nx_program::ResolvedItemKind::Union,
    );
    build_union_case_from_reference(artifact, prepared_cache, reference, case_name, diagnostics)
}

fn build_union_case_from_reference(
    artifact: &ProgramArtifact,
    prepared_cache: &mut PreparedModuleCache,
    union_reference: CodegenReference,
    case_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> UnionCaseLookup {
    let Some(target_module) = artifact.resolved_program.module(union_reference.module_id) else {
        return UnionCaseLookup::Missing;
    };
    let Some(module_artifact) = module_artifact_for(artifact, target_module) else {
        diagnostics.push(missing_semantic_data_diagnostic(
            target_module,
            "module artifact",
            empty_span(),
        ));
        return UnionCaseLookup::Failed;
    };
    let Some(lowered_module) = module_artifact.lowered_module.as_ref() else {
        diagnostics.push(missing_semantic_data_diagnostic(
            target_module,
            "lowered module",
            empty_span(),
        ));
        return UnionCaseLookup::Failed;
    };
    let Some(Item::Union(union_def)) =
        lowered_module.item_by_definition(union_reference.definition_id)
    else {
        return UnionCaseLookup::Missing;
    };
    let Some(case_def) = union_def
        .cases
        .iter()
        .find(|case| case.name.as_str() == case_name)
    else {
        return UnionCaseLookup::Missing;
    };
    let Some(effective) = effective_union_case_fields(
        artifact,
        target_module,
        prepared_cache,
        union_def,
        case_def,
        diagnostics,
    ) else {
        return UnionCaseLookup::Failed;
    };
    let Some(fields) = build_effective_record_fields(
        artifact,
        target_module,
        prepared_cache,
        &effective,
        diagnostics,
    ) else {
        return UnionCaseLookup::Failed;
    };
    UnionCaseLookup::Found {
        union_reference,
        case: CodegenUnionCase {
            name: case_def.name.as_str().to_string(),
            fields,
            is_constant: union_def.is_constant_case(case_def),
            span: case_def.span,
        },
        union_is_constant: union_def.is_constant_union(),
    }
}

/// What a record construction site needs to know about the record it constructs.
struct RecordLiteralShape {
    name: String,
    reference: Option<CodegenReference>,
    fields: Vec<CodegenRecordField>,
    is_update: bool,
}

impl RecordLiteralShape {
    fn unresolved(name: &str) -> Self {
        Self {
            name: name.to_string(),
            reference: None,
            fields: Vec::new(),
            is_update: false,
        }
    }
}

fn record_literal_shape(
    artifact: &ProgramArtifact,
    module_id: RuntimeModuleId,
    prepared_cache: &mut PreparedModuleCache,
    record_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<RecordLiteralShape> {
    let Some(reference) = resolve_visible_reference(artifact, module_id, record_name) else {
        return Some(RecordLiteralShape::unresolved(record_name));
    };
    let reference = if reference.kind == ResolvedItemKind::TypeAlias {
        let module = artifact.resolved_program.module(module_id)?;
        match build_type_ref(
            artifact,
            module,
            prepared_cache,
            &ast::TypeRef::Name(Name::new(record_name)),
            diagnostics,
        )? {
            CodegenTypeRef::Nominal { reference, .. } => reference,
            _ => return Some(RecordLiteralShape::unresolved(record_name)),
        }
    } else {
        reference
    };
    if reference.kind != nx_program::ResolvedItemKind::Record {
        return Some(RecordLiteralShape::unresolved(record_name));
    }

    let Some(target_module) = artifact.resolved_program.module(reference.module_id) else {
        return Some(RecordLiteralShape::unresolved(record_name));
    };
    let Some(module_artifact) = module_artifact_for(artifact, target_module) else {
        diagnostics.push(missing_semantic_data_diagnostic(
            target_module,
            "module artifact",
            empty_span(),
        ));
        return None;
    };
    let Some(lowered_module) = module_artifact.lowered_module.as_ref() else {
        diagnostics.push(missing_semantic_data_diagnostic(
            target_module,
            "lowered module",
            empty_span(),
        ));
        return None;
    };
    let Some(Item::Record(record_def)) = lowered_module.item_by_definition(reference.definition_id)
    else {
        return Some(RecordLiteralShape::unresolved(record_name));
    };
    let shape = effective_record_shape_of(
        artifact,
        target_module,
        prepared_cache,
        record_def,
        diagnostics,
    )?;
    let type_params = erased_record_type_params(
        artifact,
        target_module,
        prepared_cache,
        lowered_module,
        record_def,
    );
    let fields = build_effective_record_fields(
        artifact,
        target_module,
        prepared_cache,
        &erase_effective_field_type_parameters(&shape.fields, &type_params),
        diagnostics,
    )?;
    Some(RecordLiteralShape {
        name: record_def.name.as_str().to_string(),
        is_update: record_def.update_target().is_some(),
        reference: Some(reference),
        fields,
    })
}

/// The type parameters of the component `record` derives from, when it is the derived state record
/// of a generic component or that state record's update record; the record's own parameters when
/// it is a generic record; empty for every other record.
///
/// <para>A derived record copies its component's state annotations, and such a field may be typed
/// by a type parameter. Outside the component that parameter is not a type, and no host names the
/// instantiation of an update — it was fixed at an NX use site — so the record's fields erase it
/// the way the component's own state schema does.</para>
fn erased_record_type_params(
    artifact: &ProgramArtifact,
    resolved_module: &ResolvedModule,
    prepared_cache: &mut PreparedModuleCache,
    lowered_module: &LoweredModule,
    record: &nx_hir::RecordDef,
) -> Vec<Name> {
    // A generic record's own parameters are erased in the IR field schema, and so are its update
    // companion's, which declares the same ones.
    if !record.type_params.is_empty() {
        return record
            .type_params
            .iter()
            .map(|param| param.name.clone())
            .collect();
    }
    // A state record copies its component's state annotations, and so does its update record;
    // each erases the component's parameters.
    let component_name = match (record.state_component(), record.update_target()) {
        (Some(component), _) => component.clone(),
        (None, Some(target)) => match lowered_module.find_item(target.as_str()) {
            Some(Item::Record(state)) => match state.state_component() {
                Some(component) => component.clone(),
                None => return Vec::new(),
            },
            _ => return Vec::new(),
        },
        (None, None) => return Vec::new(),
    };
    let Some(Item::Component(component)) = lowered_module.find_item(component_name.as_str()) else {
        return Vec::new();
    };
    if component.type_params.is_empty() && component.base.is_none() {
        return Vec::new();
    }
    let prepared = prepared_cache.get(artifact, resolved_module);
    // A contract that fails to resolve is reported where the component itself is built.
    nx_hir::effective_component_contract(prepared, component)
        .map(|contract| {
            contract
                .type_params
                .into_iter()
                .map(|param| param.name)
                .collect()
        })
        .unwrap_or_default()
}

/// `fields` with every reference to one of `type_params` erased to the top type, or a copy of
/// `fields` when there is nothing to erase.
fn erase_effective_field_type_parameters(
    fields: &[EffectiveField],
    type_params: &[Name],
) -> Vec<EffectiveField> {
    fields
        .iter()
        .map(|field| EffectiveField {
            ty: nx_hir::erase_type_parameters(&field.ty, type_params),
            ..field.clone()
        })
        .collect()
}

fn build_type_ref(
    artifact: &ProgramArtifact,
    resolved_module: &ResolvedModule,
    prepared_cache: &mut PreparedModuleCache,
    ty: &ast::TypeRef,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<CodegenTypeRef> {
    let mut aliases = Vec::new();
    build_type_ref_resolving_aliases(
        artifact,
        resolved_module,
        prepared_cache,
        ty,
        &mut aliases,
        diagnostics,
    )
}

/// Builds one IR type reference, resolving any type alias it names down to what the alias stands
/// for.
///
/// <para>A type alias is transparent in NX — `type Ints = int[]` *is* a list — and the runtime that
/// reads this IR decides how to normalize a value from the shape of its type. An alias emitted as a
/// nominal reference hides that shape, so `xs:Ints` given one value stayed one value where
/// `xs:int[]` became a list of one. Resolving here keeps the two spellings the same program.</para>
///
/// <para>`aliases` carries the aliases already being resolved on this path, so a cyclic alias stops
/// at the repeat rather than recursing forever. The cycle itself is a diagnostic analysis already
/// reports; this only declines to follow it.</para>
fn build_type_ref_resolving_aliases(
    artifact: &ProgramArtifact,
    resolved_module: &ResolvedModule,
    prepared_cache: &mut PreparedModuleCache,
    ty: &ast::TypeRef,
    aliases: &mut Vec<(String, LocalDefinitionId)>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<CodegenTypeRef> {
    match ty {
        // A bundle is checked where it is built; at a runtime boundary it is any value.
        ast::TypeRef::Name(name) if name.as_str() == nx_hir::ENVIRONMENT_UPDATE_TYPE => {
            Some(CodegenTypeRef::Primitive {
                name: "object".to_string(),
            })
        }
        ast::TypeRef::Name(name) => {
            if is_builtin_type_name(name.as_str()) {
                return Some(CodegenTypeRef::Primitive {
                    name: name.as_str().to_string(),
                });
            }

            let current_module_identity = resolved_module.prepared_module_identity();
            let resolved = {
                let prepared = prepared_cache.get(artifact, resolved_module);
                let binding = prepared
                    .resolve_binding(PreparedNamespace::Type, name)
                    .or_else(|| prepared.resolve_binding(PreparedNamespace::Element, name));
                binding.map(|binding| {
                    (
                        binding
                            .module_identity(&current_module_identity)
                            .to_string(),
                        binding.definition_id(),
                        binding.kind,
                    )
                })
            };
            let Some((target_module_identity, definition_id, kind)) = resolved else {
                if name.as_str() == "Element" {
                    return Some(CodegenTypeRef::Primitive {
                        name: "object".to_string(),
                    });
                }

                diagnostics.push(missing_semantic_data_diagnostic(
                    resolved_module,
                    &format!("type binding '{}'", name.as_str()),
                    empty_span(),
                ));
                return None;
            };
            let Some(target_module) = artifact
                .resolved_program
                .module_by_prepared_identity(&target_module_identity)
            else {
                diagnostics.push(missing_semantic_data_diagnostic(
                    resolved_module,
                    &format!("type module '{}'", target_module_identity),
                    empty_span(),
                ));
                return None;
            };

            if kind == PreparedItemKind::TypeAlias {
                let alias = (target_module_identity.clone(), definition_id);
                if !aliases.contains(&alias) {
                    // An alias is resolved to its target, read from the declaring module's lowered
                    // form even when the build reads that module as an interface alone. One with no
                    // target to read stays a nominal reference.
                    if let Some(target) = type_alias_target(artifact, target_module, definition_id)
                    {
                        aliases.push(alias);
                        let resolved = build_type_ref_resolving_aliases(
                            artifact,
                            target_module,
                            prepared_cache,
                            &target,
                            aliases,
                            diagnostics,
                        );
                        aliases.pop();
                        return resolved;
                    }
                }
            }

            let reference = reference_from_resolved_module(
                artifact,
                target_module.id,
                definition_id,
                name.as_str(),
                resolved_item_kind_from_prepared(kind),
            );

            Some(CodegenTypeRef::Nominal {
                reference,
                display: name.as_str().to_string(),
            })
        }
        // IR carries no type arguments: an applied type is the nominal reference to its record,
        // and a field typed by one of that record's parameters is `object`. Reading the tag alone
        // is the whole of it, so the type table keeps the kinds it had and the schema is unchanged.
        ast::TypeRef::Applied { name, .. } => build_type_ref_resolving_aliases(
            artifact,
            resolved_module,
            prepared_cache,
            &ast::TypeRef::Name(name.clone()),
            aliases,
            diagnostics,
        ),
        ast::TypeRef::Seq { inner, occ } => {
            let item = build_type_ref_resolving_aliases(
                artifact,
                resolved_module,
                prepared_cache,
                inner,
                aliases,
                diagnostics,
            )?;
            // An alias is transparent, so `type Ints = int+` used as `Ints?` would nest; the
            // checker has rejected that already, and the occurrences are multiplied here so the
            // IR never carries a `seq` whose item is a `seq`.
            Some(match item {
                CodegenTypeRef::Seq {
                    item,
                    occ: inner_occ,
                } => CodegenTypeRef::Seq {
                    item,
                    occ: inner_occ.product(*occ),
                },
                item => CodegenTypeRef::Seq {
                    item: Box::new(item),
                    occ: *occ,
                },
            })
        }
        ast::TypeRef::Function {
            params,
            return_type,
        } => Some(CodegenTypeRef::Function {
            params: {
                let mut mapped = Vec::with_capacity(params.len());
                for param in params {
                    mapped.push(CodegenFunctionParam {
                        name: param.name.as_str().to_string(),
                        ty: build_type_ref_resolving_aliases(
                            artifact,
                            resolved_module,
                            prepared_cache,
                            &param.ty.read_type(param.optional),
                            aliases,
                            diagnostics,
                        )?,
                        is_content: param.is_content,
                        optional: param.optional,
                    });
                }
                mapped
            },
            return_type: Box::new(build_type_ref_resolving_aliases(
                artifact,
                resolved_module,
                prepared_cache,
                return_type,
                aliases,
                diagnostics,
            )?),
        }),
        ast::TypeRef::AnyFunction { return_type } => Some(CodegenTypeRef::AnyFunction {
            return_type: Box::new(build_type_ref_resolving_aliases(
                artifact,
                resolved_module,
                prepared_cache,
                return_type,
                aliases,
                diagnostics,
            )?),
        }),
        // The base resolves first, so a constrained alias's own interval is intersected with the
        // clause's; anything other than a numeric primitive was reported by the checker and is
        // emitted as its base.
        ast::TypeRef::Constrained { base, pattern, .. } => {
            let base = build_type_ref_resolving_aliases(
                artifact,
                resolved_module,
                prepared_cache,
                base,
                aliases,
                diagnostics,
            )?;
            let (name, outer) = match &base {
                CodegenTypeRef::Primitive { name } => (name.clone(), ast::Interval::ALL),
                CodegenTypeRef::Constrained { base, interval } => (base.clone(), *interval),
                _ => return Some(base),
            };
            let Some(primitive) = Primitive::from_name(&name).filter(Primitive::is_numeric) else {
                return Some(base);
            };
            let Some(interval) = nx_types::pattern_interval_at(primitive, pattern) else {
                return Some(base);
            };
            Some(
                match Type::constrained(primitive, interval.intersect(&outer)) {
                    Type::Constrained { interval, .. } => CodegenTypeRef::Constrained {
                        base: name,
                        interval,
                    },
                    _ => base,
                },
            )
        }
    }
}

/// Returns what a type alias declaration stands for, where the declaring module was compiled from
/// source rather than reached as an interface.
fn type_alias_target(
    artifact: &ProgramArtifact,
    module: &ResolvedModule,
    definition_id: LocalDefinitionId,
) -> Option<ast::TypeRef> {
    let lowered_module: &nx_hir::LoweredModule = module_artifact_for(artifact, module)
        .and_then(|module_artifact| module_artifact.lowered_module.as_ref())
        .map_or(module.lowered_module.as_ref(), |lowered| lowered);
    match lowered_module.item_by_definition(definition_id) {
        Some(Item::TypeAlias(alias)) => Some(alias.ty.clone()),
        _ => None,
    }
}

fn is_builtin_type_name(name: &str) -> bool {
    matches!(
        name,
        "int"
            | "int32"
            | "int64"
            | "float32"
            | "float64"
            | "string"
            | "boolean"
            | "void"
            | "object"
    )
}

fn resolved_item_kind_from_prepared(kind: PreparedItemKind) -> ResolvedItemKind {
    match kind {
        PreparedItemKind::Function => ResolvedItemKind::Function,
        PreparedItemKind::Value => ResolvedItemKind::Value,
        PreparedItemKind::Component => ResolvedItemKind::Component,
        PreparedItemKind::TypeAlias => ResolvedItemKind::TypeAlias,
        PreparedItemKind::Union => ResolvedItemKind::Union,
        PreparedItemKind::Record => ResolvedItemKind::Record,
    }
}

fn module_artifact_for<'a>(
    artifact: &'a ProgramArtifact,
    module: &ResolvedModule,
) -> Option<&'a ModuleArtifact> {
    match &module.source {
        ResolvedModuleSource::SourceProvider { identity } => artifact
            .root_modules
            .iter()
            .find(|candidate| candidate.file_name == *identity),
        ResolvedModuleSource::Library { module_path, .. } => artifact
            .libraries
            .iter()
            .find_map(|library| library_module_artifact(library, module_path)),
    }
}

fn library_module_artifact<'a>(
    library: &'a LibraryArtifact,
    module_path: &std::path::Path,
) -> Option<&'a ModuleArtifact> {
    library.modules.iter().find(|candidate| {
        candidate.file_name == module_path.display().to_string()
            || std::path::Path::new(&candidate.file_name) == module_path
    })
}

fn build_prepared_module_for(
    artifact: &ProgramArtifact,
    module: &ResolvedModule,
) -> PreparedModule {
    let mut prepared = PreparedModule::standalone(
        module.prepared_module_identity(),
        module.lowered_module.as_ref().clone(),
    );

    for peer_module in artifact.resolved_program.modules() {
        if peer_module.id == module.id {
            continue;
        }

        prepared.add_peer_module(
            peer_module.prepared_module_identity(),
            peer_module.lowered_module.clone(),
        );
    }

    if let Some(visible_items) = artifact.resolved_program.imported_items(module.id) {
        for (visible_name, item_ref) in visible_items {
            let Some(target_module) = artifact.resolved_program.module(item_ref.module_id) else {
                continue;
            };
            let kind = prepared_item_kind(item_ref.kind);
            let target_module_identity = target_module.prepared_module_identity();
            prepared.add_peer_module(
                target_module_identity.clone(),
                target_module.lowered_module.clone(),
            );

            for namespace in kind.namespaces() {
                prepared.insert_binding(PreparedBinding {
                    visible_name: Name::new(visible_name),
                    namespace: *namespace,
                    kind,
                    origin: PreparedBindingOrigin::Peer {
                        module_identity: target_module_identity.clone(),
                    },
                    target: PreparedBindingTarget::Peer {
                        module_identity: target_module_identity.clone(),
                        definition_id: item_ref.definition_id,
                    },
                });
            }
        }
    }

    if let Some(module_artifact) = module_artifact_for(artifact, module) {
        for binding in &module_artifact.prepared_bindings {
            prepared.insert_binding(binding.clone());
        }
    }

    prepared
}

fn prepared_item_kind(kind: ResolvedItemKind) -> PreparedItemKind {
    match kind {
        ResolvedItemKind::Function => PreparedItemKind::Function,
        ResolvedItemKind::Value => PreparedItemKind::Value,
        ResolvedItemKind::Component => PreparedItemKind::Component,
        ResolvedItemKind::TypeAlias => PreparedItemKind::TypeAlias,
        ResolvedItemKind::Union => PreparedItemKind::Union,
        ResolvedItemKind::Record => PreparedItemKind::Record,
    }
}

fn provenance(source: &ResolvedModuleSource) -> CodegenModuleProvenance {
    match source {
        ResolvedModuleSource::SourceProvider { identity } => {
            CodegenModuleProvenance::SourceProvider {
                identity: identity.clone(),
            }
        }
        ResolvedModuleSource::Library {
            root_path,
            module_path,
        } => CodegenModuleProvenance::Library {
            root_path: root_path.clone(),
            module_path: module_path.clone(),
        },
    }
}

fn resolve_visible_reference(
    artifact: &ProgramArtifact,
    module_id: RuntimeModuleId,
    visible_name: &str,
) -> Option<CodegenReference> {
    artifact
        .resolved_program
        .local_item(module_id, visible_name)
        .or_else(|| {
            artifact
                .resolved_program
                .imported_item(module_id, visible_name)
        })
        .map(|reference| {
            reference_from_resolved_module(
                artifact,
                reference.module_id,
                reference.definition_id,
                visible_name,
                reference.kind,
            )
        })
}

/// The module that declares the record `origin` addresses, and the record's name there.
fn declared_record_name(
    artifact: &ProgramArtifact,
    origin: &nx_hir::DeclaringOrigin,
) -> Option<(RuntimeModuleId, String)> {
    let module = artifact
        .resolved_program
        .module_by_prepared_identity(origin.module_identity())?;
    let lowered_module = module_artifact_for(artifact, module)?
        .lowered_module
        .as_ref()?;
    match lowered_module.item_by_definition(origin.definition_id())? {
        Item::Record(record) => Some((module.id, record.name.as_str().to_string())),
        _ => None,
    }
}

/// The record `origin` addresses, as a reference.
fn resolve_declared_record(
    artifact: &ProgramArtifact,
    origin: &nx_hir::DeclaringOrigin,
) -> Option<CodegenReference> {
    let (module_id, name) = declared_record_name(artifact, origin)?;
    resolve_visible_reference(artifact, module_id, &name)
}

fn qualified_member_reference(
    artifact: &ProgramArtifact,
    module_id: RuntimeModuleId,
    lowered_module: &LoweredModule,
    base: ExprId,
    member: &str,
    scope: &LexicalScope,
) -> Option<CodegenReference> {
    let base_name = flattened_visible_name(lowered_module, base, scope)?;
    let visible_name = format!("{}.{}", base_name, member);
    resolve_visible_reference(artifact, module_id, &visible_name)
}

fn reference_from_item(
    module_id: RuntimeModuleId,
    definition_id: LocalDefinitionId,
    item: &Item,
) -> CodegenReference {
    CodegenReference {
        module_id,
        definition_id,
        name: item.name().as_str().to_string(),
        kind: resolved_item_kind(item),
    }
}

fn reference_from_resolved_module(
    artifact: &ProgramArtifact,
    module_id: RuntimeModuleId,
    definition_id: LocalDefinitionId,
    fallback_name: &str,
    kind: nx_program::ResolvedItemKind,
) -> CodegenReference {
    let name = artifact
        .resolved_program
        .module(module_id)
        .and_then(|module| module.lowered_module.item_by_definition(definition_id))
        .map(|item| item.name().as_str().to_string())
        .unwrap_or_else(|| fallback_name.to_string());
    CodegenReference {
        module_id,
        definition_id,
        name,
        kind,
    }
}

fn item_span(item: &Item) -> TextSpan {
    match item {
        Item::Function(item) => item.span,
        Item::Value(item) => item.span,
        Item::Component(item) => item.span,
        Item::TypeAlias(item) => item.span,
        Item::Union(item) => item.span,
        Item::Record(item) => item.span,
    }
}

fn empty_span() -> TextSpan {
    TextSpan::new(0.into(), 0.into())
}

fn unsupported_diagnostic(
    module: &ResolvedModule,
    span: TextSpan,
    message: impl Into<String>,
) -> Diagnostic {
    Diagnostic::error("codegen-unsupported-construct")
        .with_message(message)
        .with_label(Label::primary(module.prepared_module_identity(), span))
        .build()
}

fn missing_semantic_data_diagnostic(
    module: &ResolvedModule,
    missing: &str,
    span: TextSpan,
) -> Diagnostic {
    Diagnostic::error("codegen-missing-semantic-data")
        .with_message(format!(
            "Cannot build codegen program for '{}' because {} is unavailable",
            module.prepared_module_identity(),
            missing
        ))
        .with_label(Label::primary(module.prepared_module_identity(), span))
        .build()
}

fn record_resolution_diagnostic(
    module: &ResolvedModule,
    error: &nx_hir::RecordResolutionError,
) -> Diagnostic {
    Diagnostic::error("codegen-missing-semantic-data")
        .with_message(format!(
            "Cannot build record codegen metadata: {}",
            error.message()
        ))
        .with_label(Label::primary(
            module.prepared_module_identity(),
            error.span(),
        ))
        .build()
}

fn component_resolution_diagnostic(
    module: &ResolvedModule,
    error: &nx_hir::ComponentResolutionError,
) -> Diagnostic {
    Diagnostic::error("codegen-missing-semantic-data")
        .with_message(format!(
            "Cannot build component codegen metadata: {}",
            error.message()
        ))
        .with_label(Label::primary(
            module.prepared_module_identity(),
            error.span(),
        ))
        .build()
}

fn resolved_item_kind(item: &Item) -> nx_program::ResolvedItemKind {
    match item {
        Item::Function(_) => nx_program::ResolvedItemKind::Function,
        Item::Value(_) => nx_program::ResolvedItemKind::Value,
        Item::Component(_) => nx_program::ResolvedItemKind::Component,
        Item::TypeAlias(_) => nx_program::ResolvedItemKind::TypeAlias,
        Item::Union(_) => nx_program::ResolvedItemKind::Union,
        Item::Record(_) => nx_program::ResolvedItemKind::Record,
    }
}
