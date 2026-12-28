//! CST → HIR lowering.
//!
//! This module converts the tree-sitter Concrete Syntax Tree (CST) into
//! our typed High-level Intermediate Representation (HIR).

use crate::ast::{
    BinOp, CompareOp, EnvOverride, Expr, FunctionParam, Literal, MatchArm, NumericPattern,
    Occurrence, OrderedFloat, PatternBound, PatternTerm, RecordLiteralProperty, Stmt, TypeRef,
    UnOp, UnsupportedTerm, WithField, WithRight,
};
use crate::{
    environment_item_name, property_union_name, props_record_name, state_record_name,
    update_record_name, Component, ComponentEmit, ComponentEmitKind, Doc, Element, ExprId,
    Function, FunctionForm, Import, ImportKind, Item, KeyClause, KeyField, LoweredModule,
    LoweringDiagnostic, Name, Param, Property, PropertyConditionArm, PropertyEntry,
    PropertyMatchArm, ProvideDecl, RecordDef, RecordField, RecordKind, SelectiveImport, SourceId,
    TypeAlias, TypeParameter, UnionCaseDef, UnionCaseField, UnionDef, UnitDef, UnitsClause,
    ValueDef, Visibility, VisualizerDecl, WhitespaceRun, ENVIRONMENT_ITEM_PREFIX,
    ENVIRONMENT_UPDATE_TYPE, PROPERTY_UNION_SUFFIX, PROPS_RECORD_SUFFIX, STATE_RECORD_SUFFIX,
    UPDATE_RECORD_SUFFIX,
};
use nx_diagnostics::{TextSize, TextSpan};
use nx_syntax::{property_definition_is_type_parameter, SyntaxKind, SyntaxNode};
use rustc_hash::FxHashMap;
use smol_str::SmolStr;
use std::cell::RefCell;

/// Context for lowering operations.
///
/// Maintains the module being built and provides helper methods for
/// allocating expressions and handling errors.
/// The whitespace written between the pieces of one element body.
///
/// <para>The grammar treats whitespace in a body as layout: it is in no text run, so `{a} {b}`
/// lowers to two pieces and the run in `{count} items` starts at `items`. The pieces alone
/// therefore cannot reproduce the text as written. This reads the gap between each piece and the
/// one before it out of the body's source, so a body that binds to a `string` content property can
/// be joined faithfully. A gap that is not all whitespace is not layout and is not recorded.</para>
struct ContentGaps<'tree> {
    text: &'tree str,
    start: usize,
    last_end: Option<usize>,
    runs: Vec<WhitespaceRun>,
    text_runs: Vec<usize>,
}

impl<'tree> ContentGaps<'tree> {
    fn new(content_node: &SyntaxNode<'tree>) -> Self {
        Self {
            text: content_node.text(),
            start: content_node.start_byte(),
            last_end: None,
            runs: Vec::new(),
            text_runs: Vec::new(),
        }
    }

    /// Notes that the content piece about to take index `index` was lowered from `node`.
    fn note_piece(&mut self, node: &SyntaxNode<'_>, index: usize) {
        if let Some(last_end) = self.last_end {
            let gap = last_end
                .checked_sub(self.start)
                .zip(node.start_byte().checked_sub(self.start))
                .and_then(|(from, to)| self.text.get(from..to))
                .unwrap_or("");
            if !gap.is_empty() && gap.trim().is_empty() {
                self.runs.push(WhitespaceRun {
                    before: index,
                    text: SmolStr::new(gap),
                });
            }
        }
        self.last_end = Some(node.end_byte());
    }
}

/// One lowered property definition, before it becomes a field, a prop or a parameter.
struct LoweredProperty {
    name: Name,
    ty: TypeRef,
    default: Option<ExprId>,
    is_content: bool,
    optional: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TypeTag {
    Int,
    Int32,
    Int64,
    Float32,
    Float64,
    Boolean,
    String,
    Unknown,
}

impl TypeTag {
    fn from_type_ref(ty: &TypeRef) -> Self {
        match ty {
            TypeRef::Name(name) => match name.as_str() {
                "string" => TypeTag::String,
                "int" => TypeTag::Int,
                "int32" => TypeTag::Int32,
                "int64" => TypeTag::Int64,
                "float32" => TypeTag::Float32,
                "float64" => TypeTag::Float64,
                "boolean" => TypeTag::Boolean,
                _ => TypeTag::Unknown,
            },
            // An optional primitive still has the primitive's kind for operand purposes; a
            // sequence of them has no single kind.
            TypeRef::Seq { inner, occ } if !occ.admits_many() => TypeTag::from_type_ref(inner),
            // A constrained value is a value of its base.
            TypeRef::Constrained { base, .. } => TypeTag::from_type_ref(base),
            _ => TypeTag::Unknown,
        }
    }

    fn combine_numeric(lhs: TypeTag, rhs: TypeTag) -> TypeTag {
        match (lhs, rhs) {
            // Same-category integer promotion, by the rank order int32 < int < int64
            (TypeTag::Int64, TypeTag::Int32 | TypeTag::Int | TypeTag::Int64)
            | (TypeTag::Int32 | TypeTag::Int, TypeTag::Int64) => TypeTag::Int64,
            (TypeTag::Int, TypeTag::Int32 | TypeTag::Int) | (TypeTag::Int32, TypeTag::Int) => {
                TypeTag::Int
            }
            (TypeTag::Int32, TypeTag::Int32) => TypeTag::Int32,
            // Same-category float promotion
            (TypeTag::Float32, TypeTag::Float32) => TypeTag::Float32,
            (TypeTag::Float32, TypeTag::Float64) | (TypeTag::Float64, TypeTag::Float32) => {
                TypeTag::Float64
            }
            (TypeTag::Float64, TypeTag::Float64) => TypeTag::Float64,
            _ => TypeTag::Unknown,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum HandlerPropResolution {
    Emit(ComponentEmit),
    Collision,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PredeclaredComponent {
    name: Name,
    visibility: Visibility,
    is_abstract: bool,
    is_external: bool,
    base: Option<Name>,
    type_params: Vec<TypeParameter>,
    declared_props: Vec<RecordField>,
    declared_emits: Vec<ComponentEmit>,
    effective_props: Vec<RecordField>,
    effective_emits: Vec<ComponentEmit>,
    span: TextSpan,
    handler_props: FxHashMap<Name, HandlerPropResolution>,
    finalized: bool,
}

pub struct LoweringContext {
    module: LoweredModule,
    expr_types: FxHashMap<ExprId, TypeTag>,
    scope_stack: Vec<FxHashMap<Name, TypeTag>>,
    predeclared_components: FxHashMap<Name, PredeclaredComponent>,
    component_emit_records: FxHashMap<Name, Vec<RecordDef>>,
    /// Records element tags may name before their declaration is lowered: inline emitted actions,
    /// every derived `<Target>.Update` record, and every derived `<Component>.State` record.
    predeclared_records: FxHashMap<Name, RecordDef>,
    /// Derived update records keyed by the name of the declaration they patch.
    update_records: FxHashMap<Name, RecordDef>,
    /// Derived state records keyed by the name of their component.
    state_records: FxHashMap<Name, RecordDef>,
    /// Derived props records keyed by the name of their component or element-style function.
    props_records: FxHashMap<Name, RecordDef>,
    /// Update records to add once every declared item has been added, in declaration order.
    pending_update_items: Vec<RecordDef>,
    /// Derived property unions keyed by the name of the declaration whose fields they name.
    property_unions: FxHashMap<Name, UnionDef>,
    /// Property unions to add after the update records, in declaration order.
    pending_property_items: Vec<UnionDef>,
    /// Props records, each followed by its update record and property union, to add after every
    /// other derived item, in declaration order.
    ///
    /// <para>They come last because they were added to the language last: placing them after
    /// everything else leaves the index of every item that existed before them unchanged.</para>
    pending_props_items: Vec<Item>,
    /// The component whose declaration is being lowered, if any.
    ///
    /// <para>Inside a component a bare `State` names that component's state record, and a handler
    /// bound there is owned by it.</para>
    current_component: Option<Name>,
    /// Every type name lowered, with where it was written. Moved into the module by
    /// [`Self::finish`]; kept here because type lowering borrows the context immutably.
    type_name_spans: RefCell<Vec<(Name, TextSpan)>>,
    /// The `T:type` parameters of the function types being lowered, which validation rejects.
    rejected_type_parameters: RefCell<Vec<Name>>,
    /// The doc comments of the file, keyed by the start of the node each documents.
    docs: nx_syntax::DocComments,
    /// Closed implementations supplied only by the compiler-owned module registry.
    color_runtime: bool,
    /// Only the compiler-registered module declaring the canonical Color uses local literals.
    defines_color_type: bool,
    runtime_functions: Vec<nx_value::math::MathOp>,
    bound_runtime_functions: Vec<nx_value::math::MathOp>,
}

impl LoweringContext {
    /// Creates a new lowering context for the given source file.
    pub fn new(source_id: SourceId) -> Self {
        Self {
            module: LoweredModule::new(source_id),
            expr_types: FxHashMap::default(),
            scope_stack: vec![FxHashMap::default()],
            predeclared_components: FxHashMap::default(),
            component_emit_records: FxHashMap::default(),
            predeclared_records: FxHashMap::default(),
            update_records: FxHashMap::default(),
            state_records: FxHashMap::default(),
            props_records: FxHashMap::default(),
            pending_update_items: Vec::new(),
            property_unions: FxHashMap::default(),
            pending_property_items: Vec::new(),
            pending_props_items: Vec::new(),
            current_component: None,
            type_name_spans: RefCell::new(Vec::new()),
            rejected_type_parameters: RefCell::new(Vec::new()),
            docs: nx_syntax::DocComments::default(),
            color_runtime: false,
            defines_color_type: false,
            runtime_functions: Vec::new(),
            bound_runtime_functions: Vec::new(),
        }
    }

    /// The documentation attached to the declaration or member `node`, if any.
    fn doc_for(&self, node: SyntaxNode) -> Option<Doc> {
        self.docs.get(node.span().start()).map(Doc::from_comment)
    }

    /// Consumes the context and returns the completed module.
    pub fn finish(mut self) -> LoweredModule {
        self.module
            .set_type_name_spans(self.type_name_spans.into_inner());
        self.module
    }

    /// Allocates an expression in the module arena.
    fn alloc_expr(&mut self, expr: Expr) -> ExprId {
        let id = self.module.alloc_expr(expr);
        self.expr_types.insert(id, TypeTag::Unknown);
        id
    }

    /// Creates an error expression for malformed CST nodes.
    fn error_expr(&mut self, span: TextSpan) -> ExprId {
        self.alloc_expr(Expr::Error(span))
    }

    fn lower_qualified_name_expr(&mut self, node: SyntaxNode) -> ExprId {
        let mut parts = node
            .text()
            .split('.')
            .filter(|part| !part.is_empty())
            .map(Name::new)
            .collect::<Vec<_>>();
        self.resolve_bare_state_base(&mut parts);
        let mut parts = parts.into_iter();

        let Some(first) = parts.next() else {
            return self.error_expr(node.span());
        };

        let mut expr = self.alloc_expr(Expr::Ident(first.clone()));
        let first_span = node
            .children()
            .find(|child| child.kind() == SyntaxKind::IDENTIFIER)
            .map(|child| child.span())
            .unwrap_or_else(|| node.span());
        self.module.set_expr_span(expr, first_span);
        let ty = self.lookup_name(&first);
        self.set_expr_type(expr, ty);

        for member in parts {
            expr = self.alloc_expr(Expr::Member {
                base: expr,
                member,
                span: node.span(),
            });
        }

        expr
    }

    fn lower_pattern_expr(&mut self, node: SyntaxNode) -> ExprId {
        // The `{}` pattern has no named child: it is the empty value, which the checker already
        // knows as the empty sequence.
        if node
            .children_with_tokens()
            .any(|child| child.kind() == SyntaxKind::LBRACE)
        {
            return self.alloc_expr(Expr::Array {
                elements: Vec::new(),
                span: node.span(),
            });
        }
        let pattern_node = node.children().next().unwrap_or(node);
        if pattern_node.kind() == SyntaxKind::NUMERIC_PATTERN {
            return self.alloc_expr(Expr::NumericPattern {
                pattern: lower_numeric_pattern(pattern_node),
                span: pattern_node.span(),
            });
        }
        if pattern_node.kind() == SyntaxKind::CONTEXTUAL_CONSTRUCTION {
            // Validation has reported a construction in a pattern.
            return self.error_expr(pattern_node.span());
        }
        if pattern_node.kind() == SyntaxKind::QUALIFIED_NAME {
            // A single-segment pattern is a contextual name resolved against the scrutinee's type,
            // not a lexical identifier. Qualified patterns (`LoadState.idle`) keep their existing
            // member-access lowering.
            let text = pattern_node.text();
            if !text.contains('.') {
                let name = Name::new(text.trim());
                if !name.as_str().is_empty() {
                    return self.alloc_expr(Expr::ContextualName {
                        name,
                        occurrence: None,
                        span: pattern_node.span(),
                    });
                }
            }
            self.lower_qualified_name_expr(pattern_node)
        } else {
            let lowered = self.lower_expr(pattern_node);
            // Validation has reported a number with a unit in a pattern.
            if matches!(self.module.expr(lowered), Expr::SuffixedLiteral { .. }) {
                return self.error_expr(pattern_node.span());
            }
            lowered
        }
    }

    fn push_scope(&mut self) {
        self.scope_stack.push(FxHashMap::default());
    }

    fn pop_scope(&mut self) {
        self.scope_stack.pop();
    }

    fn add_diagnostic(&mut self, message: impl Into<String>, span: TextSpan) {
        self.module.add_diagnostic(LoweringDiagnostic {
            message: message.into(),
            span,
        });
    }

    fn define_name(&mut self, name: &Name, ty: TypeTag) {
        if let Some(scope) = self.scope_stack.last_mut() {
            scope.insert(name.clone(), ty);
        }
    }

    fn lookup_name(&self, name: &Name) -> TypeTag {
        for scope in self.scope_stack.iter().rev() {
            if let Some(ty) = scope.get(name) {
                return *ty;
            }
        }
        TypeTag::Unknown
    }

    /// Folds `-` applied directly to a numeric literal into a negative literal.
    ///
    /// Returns `None` for any other operand, so negation of a non-literal stays a unary operation.
    /// Folding everywhere — unbraced, braced, and inside a larger expression — keeps a single
    /// lowered representation for `-1.0`, `{-1.0}`, and the `-90` in `{-90 + rotation}`.
    ///
    /// <para>The operand is rewritten in place rather than replaced by a second expression. The
    /// two spell one literal, and leaving the unnegated one in the arena would leave an expression
    /// nothing references but a lookup by offset still finds — where it would shadow the folded
    /// literal, being the narrower of the two.</para>
    fn fold_negated_literal(&mut self, operand: ExprId, span: TextSpan) -> Option<ExprId> {
        let folded = match self.module.expr(operand) {
            Expr::Literal(Literal::Int(value)) => Literal::Int(value.wrapping_neg()),
            Expr::Literal(Literal::Float(value)) => Literal::Float(OrderedFloat(-value.0)),
            Expr::SuffixedLiteral { number, unit, .. } => {
                let number = match number.strip_prefix('-') {
                    Some(positive) => SmolStr::new(positive),
                    None => SmolStr::new(format!("-{number}")),
                };
                let unit = unit.clone();
                *self.module.expr_mut(operand) = Expr::SuffixedLiteral { number, unit, span };
                self.module.set_expr_span(operand, span);
                return Some(operand);
            }
            _ => return None,
        };
        *self.module.expr_mut(operand) = Expr::Literal(folded);
        // The span is the whole written form, `-` included: that is what the reader points at.
        self.module.set_expr_span(operand, span);
        Some(operand)
    }

    /// Allocates a literal with its type and the span it was written at.
    ///
    /// <para>`Expr::Literal` carries no span of its own, so a literal is located through the
    /// module's span map like an identifier is. Without an entry there a literal cannot be found
    /// by offset at all, which is what kept an editor from reporting the type of one.</para>
    fn literal_expr(&mut self, literal: Literal, ty: TypeTag, span: TextSpan) -> ExprId {
        let expr = self.alloc_expr(Expr::Literal(literal));
        self.set_expr_type(expr, ty);
        self.module.set_expr_span(expr, span);
        expr
    }

    fn set_expr_type(&mut self, expr: ExprId, ty: TypeTag) {
        self.expr_types.insert(expr, ty);
    }

    fn expr_type(&self, expr: ExprId) -> TypeTag {
        self.expr_types
            .get(&expr)
            .copied()
            .unwrap_or(TypeTag::Unknown)
    }

    fn unquote_string_literal(text: &str) -> String {
        if text.len() >= 2 && text.starts_with('"') && text.ends_with('"') {
            text[1..text.len() - 1].to_string()
        } else {
            text.to_string()
        }
    }

    fn lower_visibility(node: SyntaxNode) -> Visibility {
        match node.child_by_field("visibility").map(|child| child.text()) {
            Some("private") => Visibility::Private,
            Some("export") => Visibility::Export,
            _ => Visibility::Internal,
        }
    }

    fn find_library_path_node<'tree>(
        node: SyntaxNode<'tree>,
        preferred_field: &str,
    ) -> Option<SyntaxNode<'tree>> {
        node.child_by_field(preferred_field).or_else(|| {
            node.children().find(|child| {
                child.kind() == SyntaxKind::LIBRARY_PATH
                    || child.kind() == SyntaxKind::STRING_LITERAL
            })
        })
    }

    fn lower_library_path(node: SyntaxNode) -> Option<String> {
        match node.kind() {
            SyntaxKind::LIBRARY_PATH => {
                Self::find_library_path_node(node, "value").and_then(Self::lower_library_path)
            }
            SyntaxKind::STRING_LITERAL => Some(Self::unquote_string_literal(node.text())),
            _ => Self::find_library_path_node(node, "path").and_then(Self::lower_library_path),
        }
    }

    fn lower_selective_import(&mut self, node: SyntaxNode) -> Option<SelectiveImport> {
        if node.kind() != SyntaxKind::SELECTIVE_IMPORT {
            return None;
        }

        let name = node
            .child_by_field("name")
            .map(|n| Name::new(n.text()))
            .or_else(|| {
                node.children()
                    .find(|child| child.kind() == SyntaxKind::IDENTIFIER)
                    .map(|n| Name::new(n.text()))
            })?;

        let qualifier = node.child_by_field("alias").and_then(|alias_node| {
            let alias_text = alias_node.text();
            let mut parts = alias_text.split('.');
            let prefix = parts.next()?;
            let Some(imported_suffix) = parts.next() else {
                self.add_diagnostic(
                    format!(
                        "Selective import alias '{}' must be a qualified name of the form Prefix.{}",
                        alias_text,
                        name.as_str()
                    ),
                    alias_node.span(),
                );
                return None;
            };

            if parts.next().is_some() {
                self.add_diagnostic(
                    format!(
                        "Selective import alias '{}' must contain exactly one dot",
                        alias_text
                    ),
                    alias_node.span(),
                );
                return None;
            }

            if imported_suffix != name.as_str() {
                self.add_diagnostic(
                    format!(
                        "Selective import alias '{}' must end with '{}'",
                        alias_text,
                        name.as_str()
                    ),
                    alias_node.span(),
                );
                return None;
            }

            Some(Name::new(prefix))
        });

        Some(SelectiveImport {
            name,
            qualifier,
            span: node.span(),
        })
    }

    fn lower_import_statement(&mut self, node: SyntaxNode) -> Option<Import> {
        if node.kind() != SyntaxKind::IMPORT_STATEMENT {
            return None;
        }

        let kind_node = node.child_by_field("kind").or_else(|| {
            node.children().find(|child| {
                matches!(
                    child.kind(),
                    SyntaxKind::WILDCARD_IMPORT | SyntaxKind::SELECTIVE_IMPORT_LIST
                )
            })
        })?;

        match kind_node.kind() {
            SyntaxKind::WILDCARD_IMPORT => {
                let path = Self::find_library_path_node(kind_node, "path")
                    .and_then(Self::lower_library_path)?;

                let alias = kind_node
                    .child_by_field("alias")
                    .map(|alias_node| Name::new(alias_node.text()));

                Some(Import {
                    library_path: path,
                    kind: ImportKind::Wildcard { alias },
                    span: node.span(),
                })
            }
            SyntaxKind::SELECTIVE_IMPORT_LIST => {
                let path = Self::find_library_path_node(node, "path")
                    .and_then(Self::lower_library_path)?;

                let selective_entries = kind_node
                    .children()
                    .filter_map(|entry| self.lower_selective_import(entry))
                    .collect();

                Some(Import {
                    library_path: path,
                    kind: ImportKind::Selective {
                        entries: selective_entries,
                    },
                    span: node.span(),
                })
            }
            _ => None,
        }
    }

    fn lower_sequence_expr_from_items(&mut self, node: SyntaxNode) -> ExprId {
        let items: Vec<_> = node.children().collect();
        match items.len() {
            // `{}` is the empty list. Only the values brace admits zero items grammatically; a
            // zero-item elements or embed brace can only be the product of error recovery, and
            // stays an error expression so the recovered tree does not read as a valid empty list.
            0 if node.kind() == SyntaxKind::VALUES_BRACED_EXPRESSION => {
                self.alloc_expr(Expr::Array {
                    elements: Vec::new(),
                    span: node.span(),
                })
            }
            0 => self.error_expr(node.span()),
            1 => self.lower_expr(items[0]),
            _ => {
                let salvaged = Self::salvaged_conditional_items(&items);
                let elements = items
                    .iter()
                    .zip(salvaged)
                    .map(|(item, salvaged)| {
                        if salvaged {
                            self.error_expr(item.span())
                        } else {
                            self.lower_expr(*item)
                        }
                    })
                    .collect();
                self.alloc_expr(Expr::Array {
                    elements,
                    span: node.span(),
                })
            }
        }
    }

    /// Marks the items of a sequence that the parser salvaged from a conditional operator.
    ///
    /// <para>NX has no `c ? a : b`; a `?` after a value is the presence test. The parser keeps
    /// what it can read of the shape and fails at the `:`: `{ n > 0 ? n * 2 : -1 }` keeps
    /// `n > (0?)`, and `{ c ? 1 : 2 }` keeps the items `c?` and `1`. Validation reports the shape
    /// with the `if` form to write. The kept items are not what the author meant, so they lower to
    /// error expressions rather than bringing type errors about `0?` or `n > boolean` along with
    /// that diagnostic.</para>
    ///
    /// <para>An item is salvaged when a parse error follows it, or follows the one item after it
    /// (the consequent), and it ends in a presence test; so is that consequent. Any presence test
    /// cut off this way is treated alike, ternary or not: what followed the `?` was lost.</para>
    fn salvaged_conditional_items(items: &[SyntaxNode]) -> Vec<bool> {
        let mut salvaged = vec![false; items.len()];
        for (error, _) in items.iter().enumerate().filter(|(_, item)| item.is_error()) {
            let condition = (1..=2)
                .filter_map(|back| error.checked_sub(back))
                .find(|&index| Self::ends_in_presence_test(&items[index]));
            if let Some(condition) = condition {
                salvaged[condition..error].fill(true);
            }
        }
        salvaged
    }

    /// True when the last token of `node` is the `?` of a presence test `x?`.
    fn ends_in_presence_test(node: &SyntaxNode) -> bool {
        let mut last = *node;
        while let Some(child) = last.children_with_tokens().last() {
            last = child;
        }
        last.kind() == SyntaxKind::QUESTION
            && last
                .parent()
                .is_some_and(|parent| parent.kind() == SyntaxKind::EXISTS_EXPRESSION)
    }

    fn property_value_node<'tree>(node: SyntaxNode<'tree>) -> Option<SyntaxNode<'tree>> {
        node.child_by_field("value").or_else(|| {
            node.children().find(|n| {
                matches!(
                    n.kind(),
                    SyntaxKind::STRING_LITERAL
                        | SyntaxKind::VALUES_BRACED_EXPRESSION
                        | SyntaxKind::ELEMENT
                        | SyntaxKind::VALUE_EXPRESSION
                        | SyntaxKind::RHS_EXPRESSION
                )
            })
        })
    }

    fn lower_value_or_error<'tree>(
        &mut self,
        value_node: Option<SyntaxNode<'tree>>,
        span: TextSpan,
    ) -> ExprId {
        if let Some(value_node) = value_node {
            self.lower_expr(value_node)
        } else {
            self.error_expr(span)
        }
    }

    fn handler_prop_name(emit_name: &str) -> String {
        format!("on{}", emit_name)
    }

    fn local_emit_name(action_name: &str) -> &str {
        action_name.rsplit('.').next().unwrap_or(action_name)
    }

    fn is_handler_binding_candidate(prop_name: &str) -> bool {
        if !prop_name.starts_with("on") || prop_name.len() <= 2 {
            return false;
        }

        prop_name
            .as_bytes()
            .get(2)
            .map(|ch| ch.is_ascii_uppercase())
            .unwrap_or(false)
    }

    fn find_predeclared_component(&self, name: &str) -> Option<&PredeclaredComponent> {
        self.predeclared_components.get(&Name::new(name))
    }

    fn finalize_predeclared_component(&mut self, name: &Name, stack: &mut Vec<Name>) {
        if self
            .predeclared_components
            .get(name)
            .map(|component| component.finalized)
            .unwrap_or(false)
        {
            return;
        }

        if stack.contains(name) {
            return;
        }

        stack.push(name.clone());

        let base = self
            .predeclared_components
            .get(name)
            .and_then(|component| component.base.clone());
        if let Some(base_name) = base.clone() {
            let should_inherit = self
                .predeclared_components
                .get(&base_name)
                .map(|component| component.is_abstract)
                .unwrap_or(false);
            if should_inherit {
                self.finalize_predeclared_component(&base_name, stack);
            }
        }

        let mut effective_props = Vec::new();
        let mut effective_emits = Vec::new();

        if let Some(base_name) = base {
            if let Some(base_component) = self.predeclared_components.get(&base_name) {
                if base_component.is_abstract {
                    effective_props.extend(base_component.effective_props.clone());
                    effective_emits.extend(base_component.effective_emits.clone());
                }
            }
        }

        let (declared_props, declared_emits, component_name) = self
            .predeclared_components
            .get(name)
            .map(|component| {
                (
                    component.declared_props.clone(),
                    component.declared_emits.clone(),
                    component.name.clone(),
                )
            })
            .unwrap_or_else(|| (Vec::new(), Vec::new(), name.clone()));

        effective_props.extend(declared_props.clone());
        effective_emits.extend(declared_emits.clone());

        let mut handler_props = FxHashMap::default();
        let mut seen_handler_props: FxHashMap<Name, TextSpan> = FxHashMap::default();
        for emit in &effective_emits {
            let handler_name = Name::new(&Self::handler_prop_name(emit.name.as_str()));
            let mut has_collision = false;

            if effective_props.iter().any(|prop| prop.name == handler_name) {
                self.add_diagnostic(
                    format!(
                        "Component '{}' declares prop '{}' which collides with emitted action handler '{}'",
                        component_name.as_str(),
                        handler_name.as_str(),
                        handler_name.as_str()
                    ),
                    emit.span,
                );
                has_collision = true;
            }

            if let Some(previous_span) = seen_handler_props.insert(handler_name.clone(), emit.span)
            {
                self.add_diagnostic(
                    format!(
                        "Component '{}' emits multiple actions that map to handler '{}'",
                        component_name.as_str(),
                        handler_name.as_str()
                    ),
                    previous_span,
                );
                has_collision = true;
            }

            handler_props.insert(
                handler_name,
                if has_collision {
                    HandlerPropResolution::Collision
                } else {
                    HandlerPropResolution::Emit(emit.clone())
                },
            );
        }

        if let Some(component) = self.predeclared_components.get_mut(name) {
            component.effective_props = effective_props;
            component.effective_emits = effective_emits;
            component.handler_props = handler_props;
            component.finalized = true;
        }

        stack.pop();
    }

    fn find_predeclared_record(&self, name: &str) -> Option<&RecordDef> {
        self.predeclared_records.get(&Name::new(name))
    }

    /// Reads the name, type, and content modifier of each field declared under `node`, without
    /// lowering default expressions.
    ///
    /// <para>An update record never carries a default, and lowering one here would allocate an
    /// expression a second time for a default the declaration itself lowers.</para>
    fn lower_field_signatures(&self, node: SyntaxNode) -> Vec<RecordField> {
        node.children()
            .filter(|child| child.kind() == SyntaxKind::PROPERTY_DEFINITION)
            .filter(|prop| !property_definition_is_type_parameter(prop))
            .map(|prop| {
                let ty_node = prop.child_by_field("type").unwrap_or(prop);
                let mut field = RecordField::with_content(
                    Self::property_definition_name(prop),
                    self.lower_type(ty_node),
                    Self::property_definition_is_content(prop),
                    None,
                    prop.span(),
                );
                field.optional = Self::property_definition_is_optional(prop);
                field.doc = self.doc_for(prop);
                field
            })
            .collect()
    }

    /// The type parameters `node` declares, without diagnostics.
    ///
    /// <para>The mirror of [`Self::lower_field_signatures`]: predeclaration runs before the
    /// declaration itself is lowered, and a duplicate should be reported once, by the
    /// lowering.</para>
    fn type_parameter_signatures(&self, node: SyntaxNode) -> Vec<TypeParameter> {
        let mut params: Vec<TypeParameter> = Vec::new();
        for prop in node
            .children()
            .filter(|child| property_definition_is_type_parameter(child))
        {
            let name = Self::property_definition_name(prop);
            if params.iter().any(|param| param.name == name) {
                continue;
            }
            params.push(TypeParameter {
                name,
                span: prop.span(),
            });
        }
        params
    }

    /// Synthesizes and registers the derived update record and property union for one
    /// record-shaped declaration.
    ///
    /// <para>The record mirrors the fields `target` declares, with defaults stripped, and the union
    /// has one constant case per field. Inherited fields are added later: to the record when its
    /// effective shape is resolved, and to the union by `complete_property_unions` once the module
    /// is prepared, since a base may live in another module.</para>
    fn predeclare_update_record(
        &mut self,
        target: &Name,
        visibility: Visibility,
        type_params: &[TypeParameter],
        fields: &[RecordField],
        span: TextSpan,
    ) {
        let record = RecordDef {
            name: update_record_name(target.as_str()),
            visibility,
            kind: RecordKind::Update {
                target: target.clone(),
            },
            is_abstract: false,
            base: None,
            // The update record mirrors its target's fields, so it carries the same parameters and
            // is named the same way: `<Range.Update T=int/>`.
            type_params: type_params.to_vec(),
            properties: fields
                .iter()
                .map(|field| RecordField {
                    default: None,
                    ..field.clone()
                })
                .collect(),
            positional: false,
            key: None,
            doc: None,
            span,
        };
        self.predeclared_records
            .insert(record.name.clone(), record.clone());
        self.update_records.insert(target.clone(), record);

        let union = UnionDef {
            name: property_union_name(target.as_str()),
            visibility,
            base: None,
            cases: fields
                .iter()
                .map(|field| UnionCaseDef {
                    name: field.name.clone(),
                    implicit: None,
                    fields: Vec::new(),
                    positional: false,
                    units: None,
                    doc: field.doc.clone(),
                    span: field.span,
                })
                .collect(),
            property_target: Some(target.clone()),
            doc: None,
            span,
        };
        self.property_unions.insert(target.clone(), union);
    }

    /// Synthesizes and registers the derived `<Component>.State` record of a component with state,
    /// and the update record and property union derived from it.
    ///
    /// <para>The state record has the state fields in declaration order with their types and
    /// optional marks. Defaults are dropped: a state default may read props, and a state literal
    /// written outside the component has none to read.</para>
    fn predeclare_state_record(
        &mut self,
        component: &Name,
        visibility: Visibility,
        fields: &[RecordField],
        span: TextSpan,
    ) {
        let record = RecordDef {
            name: state_record_name(component.as_str()),
            visibility,
            kind: RecordKind::State {
                component: component.clone(),
            },
            is_abstract: false,
            base: None,
            type_params: Vec::new(),
            properties: fields
                .iter()
                .map(|field| RecordField {
                    default: None,
                    ..field.clone()
                })
                .collect(),
            positional: false,
            key: None,
            doc: None,
            span,
        };
        self.predeclared_records
            .insert(record.name.clone(), record.clone());
        let state_name = record.name.clone();
        self.state_records.insert(component.clone(), record);
        // State is never generic: abstract components cannot declare it.
        self.predeclare_update_record(&state_name, visibility, &[], fields, span);
    }

    /// Synthesizes and registers the derived `<Component>.Props` record of a component, and the
    /// update record and property union derived from it.
    ///
    /// <para>The props record has the props the component declares, with their types, optional
    /// marks and content modifiers, and the component's type parameters. Defaults are dropped for
    /// the reason the state record drops them. A component with a base reaches the inherited
    /// props through the record's base, the base's props record, so they come first once the
    /// record's effective shape is resolved, wherever the base is declared.</para>
    fn predeclare_props_record(
        &mut self,
        component: &Name,
        visibility: Visibility,
        base: Option<&Name>,
        type_params: &[TypeParameter],
        props: &[RecordField],
        span: TextSpan,
    ) {
        let fields: Vec<RecordField> = props
            .iter()
            .map(|field| RecordField {
                default: None,
                ..field.clone()
            })
            .collect();
        let record = RecordDef {
            name: props_record_name(component.as_str()),
            visibility,
            kind: RecordKind::Props {
                component: component.clone(),
            },
            is_abstract: false,
            base: base.map(|base| props_record_name(base.as_str())),
            type_params: type_params.to_vec(),
            properties: fields.clone(),
            positional: false,
            key: None,
            doc: None,
            span,
        };
        self.predeclared_records
            .insert(record.name.clone(), record.clone());
        let props_name = record.name.clone();
        self.props_records.insert(component.clone(), record);
        self.predeclare_update_record(&props_name, visibility, type_params, &fields, span);
    }

    /// Queues the props record of `component`, with its update record and property union.
    fn add_props_items(&mut self, component: &Name) {
        let Some(record) = self.props_records.get(component).cloned() else {
            return;
        };
        let props_name = record.name.clone();
        self.pending_props_items.push(Item::Record(record));
        if let Some(update) = self.update_records.get(&props_name).cloned() {
            self.pending_props_items.push(Item::Record(update));
        }
        if let Some(union) = self.property_unions.get(&props_name).cloned() {
            self.pending_props_items.push(Item::Union(union));
        }
    }

    /// Predeclares the update record of every top-level `type` record and `action`.
    fn predeclare_record_update_records(&mut self, root: SyntaxNode) {
        for child in root.children() {
            if !matches!(
                child.kind(),
                SyntaxKind::RECORD_DEFINITION | SyntaxKind::ACTION_DEFINITION
            ) {
                continue;
            }
            let Some(name) = child.child_by_field("name").map(|n| Name::new(n.text())) else {
                continue;
            };
            let type_params = if child.kind() == SyntaxKind::RECORD_DEFINITION {
                self.type_parameter_signatures(child)
            } else {
                Vec::new()
            };
            let fields = self.lower_field_signatures(child);
            self.predeclare_update_record(
                &name,
                Self::lower_visibility(child),
                &type_params,
                &fields,
                child.span(),
            );
        }
    }

    /// Queues the update record and property union derived from `target`, if they were
    /// predeclared.
    ///
    /// <para>Derived items are added after every declared item, so they never shift the index —
    /// and so the definition identity — of anything the author wrote. Every update record precedes
    /// every property union for the same reason: adding the unions did not move the records.</para>
    fn add_derived_items(&mut self, target: &Name) {
        if let Some(record) = self.update_records.get(target).cloned() {
            self.pending_update_items.push(record);
        }
        if let Some(union) = self.property_unions.get(target).cloned() {
            self.pending_property_items.push(union);
        }
    }

    fn property_definition_name(prop: SyntaxNode) -> Name {
        prop.child_by_field("name")
            .map(|node| Name::new(node.text()))
            .unwrap_or_else(|| Name::new("_"))
    }

    fn property_definition_is_content(prop: SyntaxNode) -> bool {
        prop.child_by_field("modifier")
            .map(|node| node.text() == "content")
            .unwrap_or(false)
    }

    /// True when the definition carries the `?` mark after its name (`subtitle?:string`).
    fn property_definition_is_optional(prop: SyntaxNode) -> bool {
        prop.child_by_field("optional").is_some()
    }

    fn lower_property_definition(&mut self, prop: SyntaxNode) -> LoweredProperty {
        let name = Self::property_definition_name(prop);
        let ty_node = prop.child_by_field("type").unwrap_or(prop);
        let ty = self.lower_type(ty_node);
        let default = prop
            .child_by_field("default")
            .map(|default_node| self.lower_expr(default_node));
        let is_content = Self::property_definition_is_content(prop);
        let optional = Self::property_definition_is_optional(prop);

        if let Some(modifier) = prop.child_by_field("modifier") {
            if modifier.text() != "content" {
                self.add_diagnostic(
                    format!(
                        "Unsupported property modifier '{}'; only 'content' is allowed here",
                        modifier.text()
                    ),
                    modifier.span(),
                );
            }
        }

        LoweredProperty {
            name,
            ty,
            default,
            is_content,
            optional,
        }
    }

    /// Reads the type parameters of a component signature: the `Name:type` definitions that
    /// syntax validation has already required to lead the property list.
    ///
    /// <para>A name declared twice is reported here, on the second declaration, because the
    /// effective-contract walk only sees names across an inheritance chain.</para>
    fn lower_type_parameters(&mut self, signature: SyntaxNode) -> Vec<TypeParameter> {
        let mut params: Vec<TypeParameter> = Vec::new();
        for prop in signature
            .children()
            .filter(|child| property_definition_is_type_parameter(child))
        {
            let name = Self::property_definition_name(prop);
            if params.iter().any(|param| param.name == name) {
                self.add_diagnostic(
                    format!(
                        "Type parameter '{}' is declared more than once",
                        name.as_str()
                    ),
                    prop.span(),
                );
                continue;
            }
            params.push(TypeParameter {
                name,
                span: prop.span(),
            });
        }
        params
    }

    fn lower_record_fields_from_node(
        &mut self,
        node: SyntaxNode,
        define_names: bool,
    ) -> Vec<RecordField> {
        let mut properties = Vec::new();
        let mut content_field_name: Option<Name> = None;
        for prop in node
            .children()
            .filter(|child| child.kind() == SyntaxKind::PROPERTY_DEFINITION)
            .filter(|prop| !property_definition_is_type_parameter(prop))
        {
            let LoweredProperty {
                name: field_name,
                ty,
                default,
                is_content,
                optional,
            } = self.lower_property_definition(prop);

            if is_content {
                if let Some(existing_name) = content_field_name.as_ref() {
                    self.add_diagnostic(
                        format!(
                            "Only one content property is allowed in this declaration; '{}' conflicts with '{}'",
                            field_name.as_str(),
                            existing_name.as_str()
                        ),
                        prop.span(),
                    );
                } else {
                    content_field_name = Some(field_name.clone());
                }
            }

            if define_names {
                self.define_name(&field_name, TypeTag::from_type_ref(&ty));
            }

            let mut field =
                RecordField::with_content(field_name, ty, is_content, default, prop.span());
            field.optional = optional;
            field.doc = self.doc_for(prop);
            properties.push(field);
        }

        properties
    }

    fn predeclare_component(&mut self, node: SyntaxNode) {
        let Some(signature) = node.child_by_field("signature") else {
            return;
        };

        let name = signature
            .child_by_field("name")
            .map(|n| Name::new(n.text()))
            .unwrap_or_else(|| Name::new("unknown"));
        let visibility = Self::lower_visibility(node);
        let is_abstract = node.child_by_field("abstract").is_some();
        let is_external = node.child_by_field("external").is_some();
        let base = signature
            .child_by_field("base")
            .map(|base| Name::new(base.text()));

        // State is lowered with the component body; only the state record and the records
        // derived from it are needed now, so element tags and type references in any body can
        // name them. A bare `State` means the component's own only inside the body, which the
        // state fields belong to and the signature's props and emits do not.
        let enclosing_component = self.current_component.replace(name.clone());
        let state_fields = node
            .child_by_field("body")
            .and_then(|body| body.child_by_field("state"))
            .map(|state| self.lower_field_signatures(state))
            .unwrap_or_default();
        self.current_component = enclosing_component;
        for field in &state_fields {
            if field.name.as_str() == STATE_RECORD_SUFFIX {
                self.add_diagnostic(
                    format!(
                        "Component '{}' cannot declare a state field named 'State': inside its body the bare name 'State' denotes '{}.State'",
                        name.as_str(),
                        name.as_str()
                    ),
                    field.span,
                );
            }
        }
        if !state_fields.is_empty() {
            self.predeclare_state_record(&name, visibility, &state_fields, node.span());
        }

        let type_params = self.lower_type_parameters(signature);
        let props = self.lower_record_fields_from_node(signature, false);
        // A prop named `State` would be shadowed by the state record inside a body. A concrete
        // external component without a body has no body and cannot be extended into one, so it
        // keeps a host control's property of that name.
        let state_shadows_props =
            !(is_external && !is_abstract && node.child_by_field("body").is_none());
        for prop in &props {
            if type_params.iter().any(|param| param.name == prop.name) {
                self.add_diagnostic(
                    format!(
                        "Prop '{}' has the same name as a type parameter of component '{}'",
                        prop.name.as_str(),
                        name.as_str()
                    ),
                    prop.span,
                );
            }
            if state_shadows_props && prop.name.as_str() == STATE_RECORD_SUFFIX {
                self.add_diagnostic(
                    format!(
                        "Component '{}' cannot declare a prop named 'State': inside its body the bare name 'State' denotes '{}.State'",
                        name.as_str(),
                        name.as_str()
                    ),
                    prop.span,
                );
            }
        }
        // A component is not a record, so it has no update record or property union of its own;
        // its state and props records have both.
        self.predeclare_props_record(
            &name,
            visibility,
            base.as_ref(),
            &type_params,
            &props,
            node.span(),
        );

        let mut emits = Vec::new();
        let mut inline_records = Vec::new();
        if let Some(emits_group) = signature.child_by_field("emits") {
            for emit_node in emits_group.children() {
                match emit_node.kind() {
                    SyntaxKind::EMIT_DEFINITION => {
                        let emit_name = emit_node
                            .child_by_field("name")
                            .map(|n| Name::new(n.text()))
                            .unwrap_or_else(|| Name::new("unknown"));
                        if emit_name.as_str() == UPDATE_RECORD_SUFFIX {
                            self.add_diagnostic(
                                format!(
                                    "Component '{}' cannot declare an emitted action named 'Update': '{}.Update' is reserved for derived update records",
                                    name.as_str(),
                                    name.as_str()
                                ),
                                emit_node.span(),
                            );
                            continue;
                        }
                        if emit_name.as_str() == PROPERTY_UNION_SUFFIX {
                            self.add_diagnostic(
                                format!(
                                    "Component '{}' cannot declare an emitted action named 'Property': '{}.Property' is reserved for derived property unions",
                                    name.as_str(),
                                    name.as_str()
                                ),
                                emit_node.span(),
                            );
                            continue;
                        }
                        if emit_name.as_str() == STATE_RECORD_SUFFIX {
                            self.add_diagnostic(
                                format!(
                                    "Component '{}' cannot declare an emitted action named 'State': '{}.State' is reserved for the component's derived state record",
                                    name.as_str(),
                                    name.as_str()
                                ),
                                emit_node.span(),
                            );
                            continue;
                        }
                        if emit_name.as_str() == PROPS_RECORD_SUFFIX {
                            self.add_diagnostic(
                                format!(
                                    "Component '{}' cannot declare an emitted action named 'Props': '{}.Props' is reserved for the component's derived props record",
                                    name.as_str(),
                                    name.as_str()
                                ),
                                emit_node.span(),
                            );
                            continue;
                        }
                        let action_name =
                            Name::new(&format!("{}.{}", name.as_str(), emit_name.as_str()));
                        let record = RecordDef {
                            name: action_name.clone(),
                            visibility,
                            kind: RecordKind::Action,
                            is_abstract: false,
                            base: emit_node
                                .child_by_field("base")
                                .map(|base| Name::new(base.text())),
                            type_params: Vec::new(),
                            properties: self.lower_record_fields_from_node(emit_node, false),
                            positional: false,
                            key: None,
                            doc: self.doc_for(emit_node),
                            span: emit_node.span(),
                        };
                        self.predeclared_records
                            .insert(action_name.clone(), record.clone());
                        self.predeclare_update_record(
                            &action_name,
                            visibility,
                            &record.type_params,
                            &record.properties,
                            record.span,
                        );
                        inline_records.push(record);
                        emits.push(ComponentEmit {
                            name: emit_name,
                            action_name,
                            kind: ComponentEmitKind::Inline,
                            doc: self.doc_for(emit_node),
                            span: emit_node.span(),
                        });
                    }
                    SyntaxKind::EMIT_REFERENCE => {
                        let action_name = emit_node
                            .child_by_field("name")
                            .map(|n| Name::new(n.text()))
                            .unwrap_or_else(|| Name::new("unknown"));
                        let local_name = Name::new(Self::local_emit_name(action_name.as_str()));
                        if local_name.as_str() == UPDATE_RECORD_SUFFIX {
                            self.add_diagnostic(
                                format!(
                                    "Component '{}' cannot emit '{}': the handler 'onUpdate' and the name '{}.Update' are reserved for derived update records",
                                    name.as_str(),
                                    action_name.as_str(),
                                    name.as_str()
                                ),
                                emit_node.span(),
                            );
                            continue;
                        }
                        if local_name.as_str() == PROPERTY_UNION_SUFFIX {
                            self.add_diagnostic(
                                format!(
                                    "Component '{}' cannot emit '{}': the name '{}.Property' is reserved for derived property unions",
                                    name.as_str(),
                                    action_name.as_str(),
                                    name.as_str()
                                ),
                                emit_node.span(),
                            );
                            continue;
                        }
                        if local_name.as_str() == STATE_RECORD_SUFFIX {
                            self.add_diagnostic(
                                format!(
                                    "Component '{}' cannot emit '{}': the name '{}.State' would collide with the component's derived state record",
                                    name.as_str(),
                                    action_name.as_str(),
                                    name.as_str()
                                ),
                                emit_node.span(),
                            );
                            continue;
                        }
                        if local_name.as_str() == PROPS_RECORD_SUFFIX {
                            self.add_diagnostic(
                                format!(
                                    "Component '{}' cannot emit '{}': the name '{}.Props' would collide with the component's derived props record",
                                    name.as_str(),
                                    action_name.as_str(),
                                    name.as_str()
                                ),
                                emit_node.span(),
                            );
                            continue;
                        }
                        emits.push(ComponentEmit {
                            name: local_name,
                            action_name,
                            kind: ComponentEmitKind::Shared,
                            doc: self.doc_for(emit_node),
                            span: emit_node.span(),
                        });
                    }
                    _ => {}
                }
            }
        }

        self.component_emit_records
            .insert(name.clone(), inline_records);
        self.predeclared_components.insert(
            name.clone(),
            PredeclaredComponent {
                name,
                visibility,
                is_abstract,
                is_external,
                base,
                type_params,
                declared_props: props.clone(),
                declared_emits: emits.clone(),
                effective_props: props,
                effective_emits: emits,
                span: node.span(),
                handler_props: FxHashMap::default(),
                finalized: false,
            },
        );
    }

    /// Predeclares the derived `<F>.Props` record of every element-style function
    /// (`let <F … />`), so a visualizer can name the function's properties through
    /// `F.Props.Property` as it names a component's props.
    fn predeclare_function_props_records(&mut self, root: SyntaxNode) {
        for child in root.children() {
            if child.kind() != SyntaxKind::FUNCTION_DEFINITION {
                continue;
            }
            let Some(name_node) = child.child_by_field("name") else {
                continue;
            };
            if name_node.kind() == SyntaxKind::IDENTIFIER {
                continue;
            }
            let name = Name::new(name_node.text());
            if self.props_records.contains_key(&name) {
                continue;
            }
            let fields = self.lower_field_signatures(child);
            self.predeclare_props_record(
                &name,
                Self::lower_visibility(child),
                None,
                &[],
                &fields,
                child.span(),
            );
        }
    }

    fn predeclare_components(&mut self, root: SyntaxNode) {
        for child in root.children() {
            if child.kind() == SyntaxKind::COMPONENT_DEFINITION {
                self.predeclare_component(child);
            }
        }

        let component_names = self
            .predeclared_components
            .keys()
            .cloned()
            .collect::<Vec<_>>();
        let mut stack = Vec::new();
        for name in component_names {
            self.finalize_predeclared_component(&name, &mut stack);
        }
    }

    fn lower_component_definition(&mut self, node: SyntaxNode) -> Component {
        let name = node
            .child_by_field("signature")
            .and_then(|signature| signature.child_by_field("name"))
            .map(|n| Name::new(n.text()))
            .unwrap_or_else(|| Name::new("unknown"));

        let body_node = node.child_by_field("body");
        let predeclared = self.predeclared_components.get(&name).cloned();
        let (visibility, is_abstract, is_external, base, type_params, props, emits, span) =
            predeclared
                .map(|component| {
                    (
                        component.visibility,
                        component.is_abstract,
                        component.is_external,
                        component.base,
                        component.type_params,
                        component.declared_props,
                        component.declared_emits,
                        component.span,
                    )
                })
                .unwrap_or_else(|| {
                    (
                        Self::lower_visibility(node),
                        node.child_by_field("abstract").is_some(),
                        node.child_by_field("external").is_some(),
                        node.child_by_field("signature")
                            .and_then(|signature| signature.child_by_field("base"))
                            .map(|base| Name::new(base.text())),
                        Vec::new(),
                        Vec::new(),
                        Vec::new(),
                        node.span(),
                    )
                });

        self.push_scope();
        for prop in &props {
            self.define_name(&prop.name, TypeTag::from_type_ref(&prop.ty));
        }

        let enclosing_component = self.current_component.replace(name.clone());
        let state = body_node
            .and_then(|body| body.child_by_field("state"))
            .map(|state_node| self.lower_record_fields_from_node(state_node, true))
            .unwrap_or_default();
        let body = body_node
            .and_then(|body| body.child_by_field("body"))
            .map(|body_expr| self.lower_expr(body_expr));
        self.current_component = enclosing_component;
        self.pop_scope();

        Component {
            name,
            visibility,
            is_abstract,
            is_external,
            base,
            base_span: node
                .child_by_field("signature")
                .and_then(|signature| signature.child_by_field("base"))
                .map(|base| base.span()),
            type_params,
            props,
            emits,
            state,
            body,
            doc: self.doc_for(node),
            span,
        }
    }
    /// Lowers a SyntaxNode to an expression.
    pub fn lower_expr(&mut self, node: SyntaxNode) -> ExprId {
        if node.is_error() {
            return self.error_expr(node.span());
        }

        match node.kind() {
            // Literals
            SyntaxKind::STRING_LITERAL | SyntaxKind::STRING_EXPRESSION => {
                let s = Self::unquote_string_literal(node.text());
                self.literal_expr(
                    Literal::String(SmolStr::new(s)),
                    TypeTag::String,
                    node.span(),
                )
            }

            SyntaxKind::INT_LITERAL => {
                let text = node.text();
                match text.parse::<i64>() {
                    Ok(value) => self.literal_expr(Literal::Int(value), TypeTag::Int, node.span()),
                    Err(_) => self.error_expr(node.span()),
                }
            }

            SyntaxKind::COLOR_LITERAL => {
                let text = node.text();
                let digits = &text[1..];
                if !matches!(digits.len(), 3 | 4 | 6 | 8)
                    || !digits.bytes().all(|c| c.is_ascii_hexdigit())
                {
                    self.add_diagnostic(
                        "color-literal: expected #RGB, #RGBA, #RRGGBB, or #RRGGBBAA",
                        node.span(),
                    );
                    return self.error_expr(node.span());
                }
                let expanded = if digits.len() <= 4 {
                    digits.chars().flat_map(|c| [c, c]).collect::<String>()
                } else {
                    digits.to_string()
                };
                // The unspellable qualifier prevents authored names from shadowing literal types.
                if !self.defines_color_type
                    && !self.module.imports.iter().any(|i| matches!(&i.kind,
                        crate::ImportKind::Wildcard { alias: Some(alias) } if alias.as_str() == "$nxColor"))
                {
                    self.module.imports.push(crate::Import {
                        library_path: "@nx/color".to_string(),
                        kind: crate::ImportKind::Wildcard { alias: Some(Name::new("$nxColor")) },
                        span: TextSpan::empty(node.span().start()),
                    });
                }
                let mut properties = Vec::new();
                for (index, name) in ["r", "g", "b", "alpha"].iter().enumerate() {
                    let byte = if index * 2 < expanded.len() {
                        u8::from_str_radix(&expanded[index * 2..index * 2 + 2], 16).unwrap()
                    } else {
                        255
                    };
                    // A channel is not written on its own, so it takes no span of the literal's:
                    // sharing it would make the channel, typed `float32`, the expression that
                    // editors and the source tree find at the literal.
                    let value = self.literal_expr(
                        Literal::Float32(OrderedFloat((byte as f64 / 255.0) as f32 as f64)),
                        TypeTag::Float32,
                        TextSpan::empty(node.span().start()),
                    );
                    properties.push(Property {
                        key: Name::new(name),
                        value,
                        span: node.span(),
                    });
                }
                // A hex literal is the sRGB case of the canonical Color union.
                let element = self.module.alloc_element(Element {
                    tag: Name::new(if self.defines_color_type {
                        "Color.srgb"
                    } else {
                        "$nxColor.Color.srgb"
                    }),
                    tag_span: TextSpan::empty(node.span().start()),
                    tag_value: None,
                    property_entries: properties
                        .iter()
                        .cloned()
                        .map(PropertyEntry::Value)
                        .collect(),
                    properties,
                    content: Vec::new(),
                    whitespace_runs: Vec::new(),
                    text_runs: Vec::new(),
                    text_type: None,
                    close_name: None,
                    span: node.span(),
                });
                self.alloc_expr(Expr::Element {
                    element,
                    span: node.span(),
                })
            }

            SyntaxKind::HEX_LITERAL => {
                let text = node.text();
                let digits = text.trim_start_matches("0x").trim_start_matches("0X");
                match i64::from_str_radix(digits, 16) {
                    Ok(value) => self.literal_expr(Literal::Int(value), TypeTag::Int, node.span()),
                    Err(_) => self.error_expr(node.span()),
                }
            }

            // Only the binding site's type says what the number means, so it keeps its text.
            SyntaxKind::SUFFIXED_LITERAL => {
                match nx_syntax::split_suffixed_literal(node.text()) {
                    Some((number, unit)) if nx_syntax::is_unit_name(unit) => {
                        let expr = self.alloc_expr(Expr::SuffixedLiteral {
                            number: SmolStr::new(number),
                            unit: Name::new(unit),
                            span: node.span(),
                        });
                        self.module.set_expr_span(expr, node.span());
                        expr
                    }
                    // Validation has reported the suffix.
                    _ => self.error_expr(node.span()),
                }
            }

            SyntaxKind::NUMBER_LITERAL
            | SyntaxKind::NUMBER_EXPRESSION
            | SyntaxKind::REAL_LITERAL => {
                let text = node.text();
                if let Ok(value) = text.parse::<i64>() {
                    self.literal_expr(Literal::Int(value), TypeTag::Int, node.span())
                } else if let Ok(value) = text.parse::<f64>() {
                    self.literal_expr(
                        Literal::Float(OrderedFloat(value)),
                        TypeTag::Float64,
                        node.span(),
                    )
                } else {
                    self.error_expr(node.span())
                }
            }

            SyntaxKind::BOOLEAN_LITERAL
            | SyntaxKind::BOOL_LITERAL
            | SyntaxKind::BOOLEAN_EXPRESSION => {
                let text = node.text();
                let value = text == "true";
                self.literal_expr(Literal::Boolean(value), TypeTag::Boolean, node.span())
            }

            // Identifier
            SyntaxKind::QUALIFIED_NAME => self.lower_qualified_name_expr(node),

            SyntaxKind::IDENTIFIER | SyntaxKind::IDENTIFIER_EXPRESSION => {
                // For identifier expressions, get the actual identifier child
                if let Some(id_node) = node
                    .child_by_field("name")
                    .or_else(|| node.children().find(|n| n.kind() == SyntaxKind::IDENTIFIER))
                {
                    let name = Name::new(id_node.text());
                    let expr = self.alloc_expr(Expr::Ident(name.clone()));
                    self.module.set_expr_span(expr, id_node.span());
                    let ty = self.lookup_name(&name);
                    self.set_expr_type(expr, ty);
                    expr
                } else {
                    let name = Name::new(node.text());
                    let expr = self.alloc_expr(Expr::Ident(name.clone()));
                    self.module.set_expr_span(expr, node.span());
                    let ty = self.lookup_name(&name);
                    self.set_expr_type(expr, ty);
                    expr
                }
            }

            // Binary operations
            SyntaxKind::BINARY_EXPRESSION => {
                let lhs = node
                    .child_by_field("left")
                    .map(|n| self.lower_expr(n))
                    .unwrap_or_else(|| self.error_expr(node.span()));

                let rhs = node
                    .child_by_field("right")
                    .map(|n| self.lower_expr(n))
                    .unwrap_or_else(|| self.error_expr(node.span()));

                // A range operator lowers to its own node rather than a `BinOp`: every consumer
                // of a binary operation assumes a primitive result, and a range is a record.
                let inclusive = node.children_with_tokens().find_map(|n| match n.kind() {
                    SyntaxKind::DOT_DOT => Some(false),
                    SyntaxKind::DOT_DOT_EQ => Some(true),
                    _ => None,
                });
                if let Some(inclusive) = inclusive {
                    return self.alloc_expr(Expr::Range {
                        start: lhs,
                        end: rhs,
                        inclusive,
                        span: node.span(),
                    });
                }

                // `??` lowers to its own node: it is not a primitive operation but a choice
                // between its operands, and only the right one is evaluated on demand.
                if node
                    .children_with_tokens()
                    .any(|n| n.kind() == SyntaxKind::QUESTION_QUESTION)
                {
                    return self.alloc_expr(Expr::Coalesce {
                        left: lhs,
                        right: rhs,
                        span: node.span(),
                    });
                }

                // Find operator
                let op = node.children_with_tokens().find_map(|n| match n.kind() {
                    SyntaxKind::PLUS => Some(BinOp::Add),
                    SyntaxKind::MINUS => Some(BinOp::Sub),
                    SyntaxKind::STAR => Some(BinOp::Mul),
                    SyntaxKind::SLASH => Some(BinOp::Div),
                    SyntaxKind::PERCENT => Some(BinOp::Mod),
                    SyntaxKind::EQ_EQ => Some(BinOp::Eq),
                    SyntaxKind::BANG_EQ => Some(BinOp::Ne),
                    SyntaxKind::LT => Some(BinOp::Lt),
                    SyntaxKind::GT => Some(BinOp::Gt),
                    SyntaxKind::LT_EQ => Some(BinOp::Le),
                    SyntaxKind::GT_EQ => Some(BinOp::Ge),
                    SyntaxKind::AMP_AMP => Some(BinOp::And),
                    SyntaxKind::PIPE_PIPE => Some(BinOp::Or),
                    _ => None,
                });

                if let Some(op) = op {
                    // Every `+` lowers as `Add`. Whether it concatenates is decided by the type
                    // checker, which knows every operand's type; the tags here know only literals
                    // and annotated names.
                    let result_ty = match op {
                        BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod => {
                            TypeTag::combine_numeric(self.expr_type(lhs), self.expr_type(rhs))
                        }
                        BinOp::Eq
                        | BinOp::Ne
                        | BinOp::Lt
                        | BinOp::Gt
                        | BinOp::Le
                        | BinOp::Ge
                        | BinOp::And
                        | BinOp::Or => TypeTag::Boolean,
                    };

                    let expr = self.alloc_expr(Expr::BinaryOp {
                        lhs,
                        op,
                        rhs,
                        span: node.span(),
                    });
                    self.set_expr_type(expr, result_ty);
                    expr
                } else {
                    self.error_expr(node.span())
                }
            }

            // Unary operations
            SyntaxKind::UNARY_EXPRESSION | SyntaxKind::PREFIX_UNARY_EXPRESSION => {
                let expr_node = node
                    .child_by_field("operand")
                    .or_else(|| node.children().last())
                    .unwrap();
                let expr = self.lower_expr(expr_node);

                let op = node
                    .child_by_field("operator")
                    .map(|n| match n.kind() {
                        SyntaxKind::BANG => UnOp::Not,
                        SyntaxKind::MINUS => UnOp::Neg,
                        _ => {
                            if n.text() == "!" {
                                UnOp::Not
                            } else {
                                UnOp::Neg
                            }
                        }
                    })
                    .or_else(|| {
                        node.children_with_tokens().find_map(|n| match n.kind() {
                            SyntaxKind::BANG => Some(UnOp::Not),
                            SyntaxKind::MINUS => Some(UnOp::Neg),
                            _ => None,
                        })
                    })
                    .unwrap_or_else(|| {
                        let text = node.text().trim_start();
                        if text.starts_with('!') {
                            UnOp::Not
                        } else {
                            UnOp::Neg
                        }
                    });

                if op == UnOp::Neg {
                    if let Some(folded) = self.fold_negated_literal(expr, node.span()) {
                        return folded;
                    }
                }

                let expr_id = self.alloc_expr(Expr::UnaryOp {
                    op,
                    expr,
                    span: node.span(),
                });

                let operand_ty = self.expr_type(expr);
                let result_ty = match op {
                    UnOp::Not => TypeTag::Boolean,
                    UnOp::Neg => match operand_ty {
                        TypeTag::Int
                        | TypeTag::Int32
                        | TypeTag::Int64
                        | TypeTag::Float32
                        | TypeTag::Float64 => operand_ty,
                        _ => TypeTag::Unknown,
                    },
                };

                self.set_expr_type(expr_id, result_ty);
                expr_id
            }

            // Call expression
            SyntaxKind::CALL_EXPRESSION => {
                let func = node
                    .child_by_field("function")
                    .or_else(|| node.children().next())
                    .map(|n| self.lower_expr(n))
                    .unwrap_or_else(|| self.error_expr(node.span()));

                let args = node
                    .children()
                    .skip(1)
                    .filter(|n| {
                        !matches!(
                            n.kind(),
                            SyntaxKind::LPAREN | SyntaxKind::RPAREN | SyntaxKind::COMMA
                        )
                    })
                    .map(|n| self.lower_expr(n))
                    .collect();

                self.alloc_expr(Expr::Call {
                    func,
                    args,
                    span: node.span(),
                })
            }

            // Member access
            SyntaxKind::MEMBER_EXPRESSION | SyntaxKind::MEMBER_ACCESS_EXPRESSION => {
                let object = node
                    .child_by_field("object")
                    .or_else(|| node.children().next());
                // `env.name` reads an environment value. `env` is reserved, so the head of a
                // member chain spelled `env` is never a local.
                if let Some(object) = object.filter(|object| Self::is_env_head(*object)) {
                    let _ = object;
                    let member = node
                        .child_by_field("property")
                        .or_else(|| node.children().nth(1))
                        .map(|n| Name::new(n.text()))
                        .unwrap_or_else(|| Name::new(""));
                    let expr = self.alloc_expr(Expr::EnvRead {
                        name: member,
                        binding: None,
                        span: node.span(),
                    });
                    self.module.set_expr_span(expr, node.span());
                    return expr;
                }
                let base = match object {
                    Some(object) if self.is_bare_state_base(object) => {
                        self.lower_bare_state_base(object)
                    }
                    Some(object) => self.lower_expr(object),
                    None => self.error_expr(node.span()),
                };

                let member = node
                    .child_by_field("property")
                    .or_else(|| node.children().nth(1))
                    .map(|n| Name::new(n.text()))
                    .unwrap_or_else(|| Name::new(""));

                self.alloc_expr(Expr::Member {
                    base,
                    member,
                    span: node.span(),
                })
            }

            SyntaxKind::OPTIONAL_MEMBER_EXPRESSION => {
                let base = node
                    .child_by_field("target")
                    .map(|target| self.lower_expr(target))
                    .unwrap_or_else(|| self.error_expr(node.span()));
                let member = node
                    .child_by_field("member")
                    .map(|n| Name::new(n.text()))
                    .unwrap_or_else(|| Name::new(""));
                self.alloc_expr(Expr::OptionalMember {
                    base,
                    member,
                    span: node.span(),
                })
            }

            SyntaxKind::WITH_EXPRESSION => {
                let left = node
                    .child_by_field("left")
                    .map(|left| self.lower_expr(left))
                    .unwrap_or_else(|| self.error_expr(node.span()));
                let right = match node.child_by_field("right") {
                    Some(right) if right.kind() == SyntaxKind::WITH_FIELD_LIST => {
                        WithRight::Fields(self.lower_with_fields(right))
                    }
                    Some(right) => WithRight::Value(self.lower_expr(right)),
                    None => WithRight::Value(self.error_expr(node.span())),
                };
                let expr = self.alloc_expr(Expr::With {
                    left,
                    right,
                    span: node.span(),
                });
                self.module.set_expr_span(expr, node.span());
                expr
            }

            SyntaxKind::EXISTS_EXPRESSION => {
                let operand = node
                    .child_by_field("operand")
                    .map(|operand| self.lower_expr(operand))
                    .unwrap_or_else(|| self.error_expr(node.span()));
                self.alloc_expr(Expr::Exists {
                    operand,
                    span: node.span(),
                })
            }

            SyntaxKind::ELEMENT | SyntaxKind::TEXT_CHILD_ELEMENT => {
                let span = node.span();
                let element = self.lower_element(node);
                if element.tag.as_str() == ENVIRONMENT_UPDATE_TYPE {
                    return self.environment_update_expr(element, span);
                }
                let (element, overrides) = self.take_env_overrides(element);
                let expr = self.element_or_record_expr(element, span);
                self.wrap_in_provide(expr, overrides, span)
            }

            SyntaxKind::PROVIDE_EXPRESSION => {
                // A block that mixes a bundle with attribute overrides was reported by validation;
                // the first bundle is kept so that the rest of the block is still checked.
                let mut bundle = None;
                let mut overrides = Vec::new();
                for child in node.children().collect::<Vec<_>>() {
                    match child.kind() {
                        SyntaxKind::PROPERTY_VALUE => {
                            let property = self.lower_property_value(child, None);
                            overrides.extend(self.env_override_from_property(property));
                        }
                        SyntaxKind::PROVIDE_BUNDLE if bundle.is_none() => {
                            bundle = Some(self.lower_provide_bundle(child));
                        }
                        _ => {}
                    }
                }
                if bundle.is_some() {
                    overrides.clear();
                }
                let body = node
                    .child_by_field("body")
                    .map(|body| self.lower_expr(body))
                    .unwrap_or_else(|| self.error_expr(node.span()));
                let expr = self.alloc_expr(Expr::Provide {
                    overrides,
                    bundle,
                    body,
                    span: node.span(),
                });
                self.module.set_expr_span(expr, node.span());
                expr
            }

            // Sequence (array) expression
            SyntaxKind::SEQUENCE_EXPRESSION => {
                let elements = node
                    .children()
                    .filter(|n| {
                        !matches!(
                            n.kind(),
                            SyntaxKind::LBRACKET | SyntaxKind::RBRACKET | SyntaxKind::COMMA
                        )
                    })
                    .map(|n| self.lower_expr(n))
                    .collect();

                self.alloc_expr(Expr::Array {
                    elements,
                    span: node.span(),
                })
            }

            // Parenthesized expression - unwrap
            SyntaxKind::PARENTHESIZED_EXPRESSION => node
                .children()
                .find(|n| !matches!(n.kind(), SyntaxKind::LPAREN | SyntaxKind::RPAREN))
                .map(|n| self.lower_expr(n))
                .unwrap_or_else(|| self.error_expr(node.span())),

            // Value expression wrappers - unwrap
            SyntaxKind::LITERAL => node
                // Tree-sitter wraps actual literal nodes (string/int/etc.) in a
                // `literal` parent. Unwrap so downstream code keeps seeing the
                // concrete literal expression.
                .children()
                .next()
                .map(|n| self.lower_expr(n))
                .unwrap_or_else(|| self.error_expr(node.span())),

            // A bare name written where a literal is required. Deliberately not `Expr::Ident`:
            // it resolves against the expected type at its binding site, not against lexical scope.
            SyntaxKind::CONTEXTUAL_NAME => {
                let name = node
                    .children()
                    .find(|child| child.kind() == SyntaxKind::IDENTIFIER)
                    .map(|identifier| Name::new(identifier.text().trim()))
                    .unwrap_or_else(|| Name::new(node.text().trim()));
                // Only a property value can be a type argument, so only there is a suffix the
                // checker's to judge; post-parse validation reports one anywhere else.
                let in_property_value = node
                    .parent()
                    .and_then(|rhs| rhs.parent())
                    .is_some_and(|parent| parent.kind() == SyntaxKind::PROPERTY_VALUE);
                let occurrence = node
                    .children_with_tokens()
                    .filter(|_| in_property_value)
                    .find_map(|child| match child.kind() {
                        SyntaxKind::QUESTION => Some(Occurrence::OPTIONAL),
                        SyntaxKind::PLUS => Some(Occurrence::ONE_OR_MORE),
                        SyntaxKind::STAR => Some(Occurrence::ZERO_OR_MORE),
                        _ => None,
                    });
                self.alloc_expr(Expr::ContextualName {
                    name,
                    occurrence,
                    span: node.span(),
                })
            }

            // Values in parentheses that construct what their site expects, `(10, 20)`, and without
            // braces a union's case, `rotate(45)`.
            SyntaxKind::CONTEXTUAL_CONSTRUCTION | SyntaxKind::CONSTRUCTION_EXPRESSION => {
                // What the parser skipped was a value or a part of one, so the others don't say
                // which fields they fill.
                if node.children().any(|c| c.kind() == SyntaxKind::ERROR) {
                    return self.error_expr(node.span());
                }
                let name_node = node.child_by_field("name");
                let name = name_node.map(|name| Name::new(name.text()));
                let args: Vec<ExprId> = node
                    .children()
                    .filter(|child| {
                        !child.kind().is_comment()
                            && name_node.is_none_or(|name| name.span() != child.span())
                    })
                    .map(|value| self.lower_expr(value))
                    .collect();
                // Validation has reported parentheses around one value, which stays that value.
                if let (None, [only]) = (&name, args.as_slice()) {
                    return *only;
                }
                self.alloc_expr(Expr::Construct {
                    name,
                    args,
                    span: node.span(),
                })
            }

            // `-` directly before a numeric literal, folded to a negative literal.
            SyntaxKind::SIGNED_NUMERIC_LITERAL => node
                .children()
                .find(|n| !matches!(n.kind(), SyntaxKind::MINUS))
                .map(|n| {
                    let operand = self.lower_expr(n);
                    self.fold_negated_literal(operand, node.span())
                        .unwrap_or_else(|| self.error_expr(node.span()))
                })
                .unwrap_or_else(|| self.error_expr(node.span())),

            SyntaxKind::VALUE_EXPRESSION | SyntaxKind::VALUE_EXPR | SyntaxKind::RHS_EXPRESSION => {
                node.children()
                    .next()
                    .map(|n| self.lower_expr(n))
                    .unwrap_or_else(|| self.error_expr(node.span()))
            }

            SyntaxKind::VALUES_BRACED_EXPRESSION | SyntaxKind::EMBED_BRACED_EXPRESSION => {
                self.lower_sequence_expr_from_items(node)
            }
            SyntaxKind::ELEMENTS_BRACED_EXPRESSION => node
                .children()
                .next()
                .map(|child| self.lower_sequence_expr_from_items(child))
                .unwrap_or_else(|| self.error_expr(node.span())),

            SyntaxKind::VALUE_LIST_ITEM_EXPRESSION => node
                .children()
                .next()
                .map(|n| self.lower_expr(n))
                .unwrap_or_else(|| self.error_expr(node.span())),

            // For loop expression
            SyntaxKind::VALUE_FOR_EXPRESSION | SyntaxKind::ELEMENTS_FOR_EXPRESSION => {
                // Get item identifier
                let item = node
                    .child_by_field("item")
                    .map(|n| Name::new(n.text()))
                    .unwrap_or_else(|| Name::new("_"));

                // Get optional index identifier
                let index = node.child_by_field("index").map(|n| Name::new(n.text()));

                // Get iterable expression
                let iterable = node
                    .child_by_field("iterable")
                    .map(|n| self.lower_expr(n))
                    .unwrap_or_else(|| self.error_expr(node.span()));

                // Get body expression
                let body = node
                    .child_by_field("body")
                    .map(|n| self.lower_expr(n))
                    .unwrap_or_else(|| self.error_expr(node.span()));

                // The key is lowered after the body, so its expressions follow the body's, as its
                // IR nodes do.
                let key = node.child_by_field("key").map(|n| self.lower_expr(n));

                self.alloc_expr(Expr::For {
                    item,
                    index,
                    iterable,
                    key,
                    body,
                    span: node.span(),
                })
            }

            // Value if expression wrapper
            SyntaxKind::VALUE_IF_EXPRESSION | SyntaxKind::ELEMENTS_IF_EXPRESSION => node
                .children()
                .next()
                .map(|n| self.lower_expr(n))
                .unwrap_or_else(|| self.error_expr(node.span())),

            // If-else expression: if condition { then } else { else }
            SyntaxKind::VALUE_IF_SIMPLE_EXPRESSION | SyntaxKind::ELEMENTS_IF_SIMPLE_EXPRESSION => {
                let condition = node
                    .child_by_field("condition")
                    .map(|n| self.lower_expr(n))
                    .unwrap_or_else(|| self.error_expr(node.span()));

                let then_branch = node
                    .child_by_field("then")
                    .map(|n| self.lower_expr(n))
                    .unwrap_or_else(|| self.error_expr(node.span()));

                let else_branch = node.child_by_field("else").map(|n| self.lower_expr(n));

                self.alloc_expr(Expr::If {
                    condition,
                    then_branch,
                    else_branch,
                    span: node.span(),
                })
            }

            // Condition list expression: if { cond1 => expr1, cond2 => expr2, else => default }
            // We lower this to nested if-else expressions
            SyntaxKind::VALUE_IF_CONDITION_LIST_EXPRESSION
            | SyntaxKind::ELEMENTS_IF_CONDITION_LIST_EXPRESSION => {
                // Collect all condition arms
                let mut arms: Vec<(ExprId, ExprId)> = Vec::new();
                let mut else_expr: Option<ExprId> = None;

                for child in node.children() {
                    match child.kind() {
                        SyntaxKind::VALUE_IF_CONDITION_ARM
                        | SyntaxKind::ELEMENTS_IF_CONDITION_ARM => {
                            let condition = child
                                .child_by_field("condition")
                                .map(|n| self.lower_expr(n))
                                .unwrap_or_else(|| self.error_expr(child.span()));
                            let body = child
                                .child_by_field("body")
                                .map(|n| self.lower_expr(n))
                                .unwrap_or_else(|| self.error_expr(child.span()));
                            arms.push((condition, body));
                        }
                        _ => {
                            // Check for else branch by looking for the field
                            if let Some(else_node) = node.child_by_field("else") {
                                else_expr = Some(self.lower_expr(else_node));
                            }
                        }
                    }
                }

                // Build nested if-else from the arms (in reverse order) if { a => x, b => y, else
                // => z } becomes: if a { x } else { if b { y } else { z } }
                let mut result = else_expr;
                for (condition, body) in arms.into_iter().rev() {
                    result = Some(self.alloc_expr(Expr::If {
                        condition,
                        then_branch: body,
                        else_branch: result,
                        span: node.span(),
                    }));
                }

                result.unwrap_or_else(|| self.error_expr(node.span()))
            }

            // Match expression: if scrutinee is { pattern => expr, ... }
            SyntaxKind::VALUE_IF_MATCH_EXPRESSION | SyntaxKind::ELEMENTS_IF_MATCH_EXPRESSION => {
                let scrutinee_expr = node
                    .child_by_field("scrutinee")
                    .map(|n| self.lower_expr(n))
                    .unwrap_or_else(|| self.error_expr(node.span()));

                let mut arms: Vec<MatchArm> = Vec::new();

                for child in node.children() {
                    if matches!(
                        child.kind(),
                        SyntaxKind::VALUE_IF_MATCH_ARM | SyntaxKind::ELEMENTS_IF_MATCH_ARM
                    ) {
                        // Each arm can have multiple patterns (comma-separated)
                        let mut patterns: Vec<ExprId> = Vec::new();

                        for arm_child in child.children() {
                            if arm_child.kind() == SyntaxKind::PATTERN {
                                patterns.push(self.lower_pattern_expr(arm_child));
                            }
                        }

                        if !patterns.is_empty() {
                            arms.push(MatchArm {
                                patterns,
                                body: child
                                    .child_by_field("body")
                                    .map(|n| self.lower_expr(n))
                                    .unwrap_or_else(|| self.error_expr(child.span())),
                            });
                        }
                    }
                }

                let else_branch = node.child_by_field("else").map(|n| self.lower_expr(n));

                self.alloc_expr(Expr::Match {
                    scrutinee: scrutinee_expr,
                    arms,
                    else_branch,
                    span: node.span(),
                })
            }

            // Default: create error
            _ => self.error_expr(node.span()),
        }
    }

    /// Lowers a SyntaxNode to a statement.
    pub fn lower_stmt(&mut self, _node: SyntaxNode) -> Stmt {
        // TODO: Implement statement lowering
        // For now, return a placeholder
        Stmt::Expr(
            self.error_expr(TextSpan::new(TextSize::from(0), TextSize::from(0))),
            TextSpan::new(TextSize::from(0), TextSize::from(0)),
        )
    }

    /// Lowers a type reference.
    ///
    /// <para>What cannot be lowered — an error node, a missing type, a construct validation has
    /// already rejected — becomes [`TypeRef::recovery`], which the checker resolves to an error
    /// without a report of its own. Each type name lowered is recorded with its span, so a
    /// diagnostic about the name can underline it rather than the declaration that wrote it.</para>
    pub fn lower_type(&self, node: SyntaxNode) -> TypeRef {
        if node.is_error() {
            return TypeRef::recovery();
        }

        match node.kind() {
            SyntaxKind::TYPE => {
                let mut children = node.children_with_tokens();
                let Some(base_node) = children.next() else {
                    return TypeRef::recovery();
                };

                let mut ty = self.lower_type(base_node);
                for child in children {
                    let occ = match child.kind() {
                        SyntaxKind::QUESTION => Occurrence::OPTIONAL,
                        SyntaxKind::PLUS => Occurrence::ONE_OR_MORE,
                        // Validation has already rejected `[]`, naming `*` and `+`; lowering it
                        // as `*` keeps the reference usable so nothing cascades from it.
                        SyntaxKind::STAR | SyntaxKind::LBRACKET => Occurrence::ZERO_OR_MORE,
                        _ => continue,
                    };
                    // Validation has also rejected a second suffix; the first one stands.
                    if ty.occurrence().is_one() {
                        ty = TypeRef::seq(ty, occ);
                    }
                }

                // The clause follows the whole base, suffix included.
                if let Some(pattern) = node
                    .child_by_field("constraint")
                    .and_then(|clause| clause.child_by_field("pattern"))
                {
                    ty = TypeRef::Constrained {
                        base: Box::new(ty),
                        pattern: lower_numeric_pattern(pattern),
                    };
                }

                ty
            }
            SyntaxKind::PRIMITIVE_TYPE => self.lower_type_name(node, TypeRef::name(node.text())),
            // Parentheses group; they add no layer of their own.
            SyntaxKind::PARENTHESIZED_TYPE => node
                .child_by_field("type")
                .map(|inner| self.lower_type(inner))
                .unwrap_or_else(TypeRef::recovery),
            SyntaxKind::FUNCTION_TYPE => {
                // Validation has already rejected a default, a `type` parameter and a second
                // `content` parameter, so each parameter is a name, a type and the modifier.
                //
                // A rejected `T:type` parameter declares nothing, so a use of `T` in the same
                // function type is a stand-in too: the validation error is the one report.
                let enclosing = self.rejected_type_parameters.borrow().len();
                self.rejected_type_parameters.borrow_mut().extend(
                    node.children()
                        .filter(property_definition_is_type_parameter)
                        .map(Self::property_definition_name),
                );
                let params = node
                    .children()
                    .filter(|child| child.kind() == SyntaxKind::PROPERTY_DEFINITION)
                    .map(|param| {
                        let ty_node = param.child_by_field("type").unwrap_or(param);
                        FunctionParam {
                            name: Self::property_definition_name(param),
                            ty: self.lower_type(ty_node),
                            is_content: Self::property_definition_is_content(param),
                            optional: Self::property_definition_is_optional(param),
                        }
                    })
                    .collect();
                let return_type = node
                    .child_by_field("result")
                    .map(|result| self.lower_type(result))
                    .unwrap_or_else(TypeRef::recovery);
                self.rejected_type_parameters
                    .borrow_mut()
                    .truncate(enclosing);
                // `...` leaves the parameters unspecified. Beside parameters it is a validation
                // error, and the type stays the function reference type so that the one report
                // is not followed by a parameter mismatch.
                if node.child_by_field("ellipsis").is_some() {
                    TypeRef::any_function(return_type)
                } else {
                    TypeRef::function(params, return_type)
                }
            }
            SyntaxKind::APPLIED_TYPE => {
                // The tag goes through the same bare-name resolution a written type name does,
                // which inside a component rewrites a bare `State` to that component's state
                // record.
                let name = match node.child_by_field("name").map(|name| {
                    self.lower_type_name(name, self.resolve_bare_state_type(name.text()))
                }) {
                    Some(TypeRef::Name(name)) => name,
                    _ => Name::new(""),
                };
                let args = node
                    .children()
                    .filter(|child| child.kind() == SyntaxKind::TYPE_ARGUMENT)
                    .map(|argument| {
                        let arg_name = argument
                            .child_by_field("name")
                            .map(|name| Name::new(name.text()))
                            .unwrap_or_else(|| Name::new("unknown"));
                        let ty = argument
                            .child_by_field("type")
                            .map(|ty| self.lower_type(ty))
                            .unwrap_or_else(TypeRef::recovery);
                        (arg_name, ty)
                    })
                    .collect();
                TypeRef::Applied { name, args }
            }
            SyntaxKind::IDENTIFIER | SyntaxKind::QUALIFIED_NAME => {
                self.lower_type_name(node, self.resolve_bare_state_type(node.text()))
            }
            SyntaxKind::USER_DEFINED_TYPE => node
                .children()
                .next()
                .map(|child| self.lower_type(child))
                .unwrap_or_else(|| {
                    self.lower_type_name(node, self.resolve_bare_state_type(node.text()))
                }),
            _ => TypeRef::recovery(),
        }
    }

    /// Records where the type name `ty` was written, and returns it.
    ///
    /// <para>A name a rejected function-type `T:type` parameter would have declared lowers to
    /// [`TypeRef::recovery`] inside that function type.</para>
    fn lower_type_name(&self, node: SyntaxNode, ty: TypeRef) -> TypeRef {
        if let TypeRef::Name(name) = &ty {
            if self.rejected_type_parameters.borrow().contains(name) {
                return TypeRef::recovery();
            }
            if !TypeRef::is_recovery_name(name) {
                self.type_name_spans
                    .borrow_mut()
                    .push((name.clone(), node.span()));
            }
        }
        ty
    }

    /// Lowers a type alias definition node.
    pub fn lower_type_alias(&self, node: SyntaxNode) -> TypeAlias {
        let name = node
            .child_by_field("name")
            .map(|n| Name::new(n.text()))
            .unwrap_or_else(|| Name::new("unknown"));
        let type_node = node.child_by_field("type").unwrap_or(node);
        let ty = self.lower_type(type_node);

        TypeAlias {
            name,
            visibility: Self::lower_visibility(node),
            ty,
            units: lower_units(node),
            doc: self.doc_for(node),
            span: node.span(),
        }
    }

    /// Lowers a top-level value definition.
    pub fn lower_value_definition(&mut self, node: SyntaxNode) -> ValueDef {
        let name = node
            .child_by_field("name")
            .map(|n| Name::new(n.text()))
            .unwrap_or_else(|| Name::new("unknown"));
        let ty = node.child_by_field("type").map(|type_node| {
            self.module
                .set_annotation_span(node.span(), type_node.span());
            self.lower_type(type_node)
        });
        let value = match node.child_by_field("value") {
            // `let c: Color = env.color.accent` parses `env` as the value and leaves `.color.accent`
            // as a syntax error, which already says to brace the value. The partial value is not
            // checked, so it adds no second error that contradicts that hint.
            Some(value_node) if Self::value_tail_is_syntax_error(node) => {
                self.error_expr(value_node.span())
            }
            Some(value_node) => self.lower_expr(value_node),
            None => self.error_expr(node.span()),
        };
        let visibility = Self::lower_visibility(node);

        let value_ty = ty
            .as_ref()
            .map(TypeTag::from_type_ref)
            .unwrap_or_else(|| self.expr_type(value));
        self.define_name(&name, value_ty);

        ValueDef {
            name,
            visibility,
            ty,
            value,
            doc: self.doc_for(node),
            span: node.span(),
        }
    }

    /// Whether a syntax error starting with a `.` follows a `let` or `environment` declaration on
    /// its own line, with at most spaces or tabs between, so the value it holds is only the first
    /// part of a dotted name.
    fn value_tail_is_syntax_error(node: SyntaxNode) -> bool {
        let Some(next) = node.next_sibling() else {
            return false;
        };
        let Some(parent) = node.parent() else {
            return false;
        };
        let base = parent.start_byte();
        let gap = node.end_byte() - base..next.start_byte() - base;
        next.is_error()
            && next.text().trim_start_matches([' ', '\t']).starts_with('.')
            && parent
                .text()
                .get(gap)
                .is_some_and(|between| between.chars().all(|c| c == ' ' || c == '\t'))
    }

    /// Lowers an `environment name: Type = default` declaration to the value item it is kept as,
    /// named `env.name` (see [`ENVIRONMENT_ITEM_PREFIX`]).
    fn lower_environment_definition(&mut self, node: SyntaxNode) -> ValueDef {
        let name_node = node.child_by_field("name");
        let plain = name_node
            .map(|n| n.text().to_string())
            .unwrap_or_else(|| "unknown".to_string());
        if plain == "Update" {
            self.add_diagnostic(
                "reserved-name: an environment value can't be named 'Update', since `env.Update` \
                 names the bundle type"
                    .to_string(),
                name_node.map(|n| n.span()).unwrap_or_else(|| node.span()),
            );
        }
        let ty = match node.child_by_field("type") {
            Some(type_node) => {
                self.module
                    .set_annotation_span(node.span(), type_node.span());
                Some(self.lower_type(type_node))
            }
            None => {
                self.add_diagnostic(
                    format!(
                        "environment-type-required: environment value '{plain}' needs a type, \
                         as in `environment {plain}: Type = default`"
                    ),
                    name_node.map(|n| n.span()).unwrap_or_else(|| node.span()),
                );
                None
            }
        };
        let value = match node.child_by_field("value") {
            // As at a `let`: `env.color.accent` unbraced leaves `.color.accent` as a syntax error.
            Some(value_node) if Self::value_tail_is_syntax_error(node) => {
                self.error_expr(value_node.span())
            }
            Some(value_node) => self.lower_expr(value_node),
            None => {
                self.add_diagnostic(
                    format!(
                        "environment-default-required: environment value '{plain}' needs a \
                         default, as in `environment {plain}: Type = default`, so every read has \
                         a value"
                    ),
                    name_node.map(|n| n.span()).unwrap_or_else(|| node.span()),
                );
                self.error_expr(node.span())
            }
        };
        ValueDef {
            name: environment_item_name(&plain),
            visibility: Self::lower_visibility(node),
            ty,
            value,
            doc: self.doc_for(node),
            span: node.span(),
        }
    }

    /// Lowers a top-level `provide` declaration.
    fn lower_provide_definition(&mut self, node: SyntaxNode) -> Option<ProvideDecl> {
        if let Some(target) = node.child_by_field("target") {
            let value = node
                .child_by_field("value")
                .map(|value_node| self.lower_expr(value_node))
                .unwrap_or_else(|| self.error_expr(node.span()));
            let property = Property {
                key: Name::new(target.text()),
                value,
                span: node.span(),
            };
            return self
                .env_override_from_property(property)
                .map(ProvideDecl::Override);
        }
        // `provide brand.theme`, the removed form, was reported by validation; it is still
        // lowered as the bundle it names so that the rest of the module is checked.
        let value = if let Some(bundle) = node
            .children()
            .find(|child| child.kind() == SyntaxKind::PROVIDE_BUNDLE)
        {
            self.lower_provide_bundle(bundle)
        } else {
            let bundle = node.child_by_field("legacy_bundle")?;
            self.lower_bundle_operand(bundle)
        };
        Some(ProvideDecl::Bundle {
            value,
            span: node.span(),
        })
    }

    /// Lowers a `visualizer Target = Value` declaration.
    ///
    /// <para>A visibility modifier is reported here: a visualizer declaration applies wherever its
    /// module is loaded, so there is nothing for `export` or `private` to change.</para>
    fn lower_visualizer_definition(&mut self, node: SyntaxNode) -> Option<VisualizerDecl> {
        if let Some(visibility) = node.child_by_field("visibility") {
            self.add_diagnostic(
                format!(
                    "A visualizer declaration takes no visibility modifier; remove '{}': a visualizer applies wherever its module is loaded",
                    visibility.text()
                ),
                visibility.span(),
            );
        }
        let target = node.child_by_field("target")?;
        if let Some(value_node) = node.child_by_field("value") {
            self.check_visualizer_value_is_written_out(value_node);
        }
        let first_expr = self.module.exprs().len();
        let value = node
            .child_by_field("value")
            .map(|value_node| self.lower_expr(value_node))
            .unwrap_or_else(|| self.error_expr(node.span()));
        Some(VisualizerDecl {
            target: Name::new(target.text()),
            target_span: target.span(),
            value,
            exprs: first_expr..self.module.exprs().len(),
            span: node.span(),
        })
    }

    /// Reports every part of a visualizer declaration's value that is not written out.
    ///
    /// <para>A visualizer's value is built only from element constructions, string, boolean and
    /// number literals, and bare names, which name properties or cases. Anything computed — a
    /// braced expression, a conditional, a loop, text or an embed in an element's body — is
    /// reported, so every visualizer declaration can be read without evaluating it. The rule is
    /// checked on the syntax, because a braced literal and a bare one lower alike.</para>
    fn check_visualizer_value_is_written_out(&mut self, node: SyntaxNode) {
        match node.kind() {
            SyntaxKind::RHS_EXPRESSION | SyntaxKind::PROPERTY_LIST | SyntaxKind::MIXED_CONTENT => {
                for child in node.children() {
                    self.check_visualizer_value_is_written_out(child);
                }
            }
            SyntaxKind::ELEMENT => {
                for child in node.children() {
                    if child.kind() != SyntaxKind::ELEMENT_NAME {
                        self.check_visualizer_value_is_written_out(child);
                    }
                }
            }
            SyntaxKind::PROPERTY_VALUE => {
                if let Some(value) = node.child_by_field("value") {
                    self.check_visualizer_value_is_written_out(value);
                }
            }
            SyntaxKind::LITERAL => {
                let written_out = node.children().all(|child| {
                    matches!(
                        child.kind(),
                        SyntaxKind::STRING_LITERAL
                            | SyntaxKind::BOOL_LITERAL
                            | SyntaxKind::INT_LITERAL
                            | SyntaxKind::REAL_LITERAL
                            | SyntaxKind::HEX_LITERAL
                            | SyntaxKind::SUFFIXED_LITERAL
                    )
                });
                if !written_out {
                    self.report_visualizer_value_not_written_out(node);
                }
            }
            SyntaxKind::SIGNED_NUMERIC_LITERAL | SyntaxKind::CONTEXTUAL_NAME => {}
            kind if kind.is_comment() => {}
            _ => self.report_visualizer_value_not_written_out(node),
        }
    }

    fn report_visualizer_value_not_written_out(&mut self, node: SyntaxNode) {
        self.add_diagnostic(
            format!(
                "A visualizer's values must be written out: use a visualizer record, a string, boolean or number literal, or a bare property or case name, not '{}'",
                node.text().trim()
            ),
            node.span(),
        );
    }

    /// Lowers a record definition node.
    pub fn lower_record_definition(&mut self, node: SyntaxNode) -> RecordDef {
        self.lower_record_like_definition(node, RecordKind::Plain)
    }

    /// Lowers an action definition node into a record-compatible definition.
    fn lower_action_definition(&mut self, node: SyntaxNode) -> RecordDef {
        self.lower_record_like_definition(node, RecordKind::Action)
    }

    fn lower_record_like_definition(&mut self, node: SyntaxNode, kind: RecordKind) -> RecordDef {
        let is_plain = kind == RecordKind::Plain;
        let name = node
            .child_by_field("name")
            .map(|n| Name::new(n.text()))
            .unwrap_or_else(|| Name::new("unknown"));

        // Only a `type` record takes type parameters; validation has already rejected a
        // `Name:type` definition in an `action`, so lowering leaves one out of both lists.
        let type_params = if is_plain {
            self.lower_type_parameters(node)
        } else {
            Vec::new()
        };
        let properties = self.lower_record_fields_from_node(node, false);
        let key = self.lower_key_clauses(node, is_plain);
        for field in &properties {
            if let Some(param) = type_params.iter().find(|param| param.name == field.name) {
                self.add_diagnostic(
                    format!(
                        "Field '{}' has the same name as type parameter '{}' of record '{}'",
                        field.name.as_str(),
                        param.name.as_str(),
                        name.as_str()
                    ),
                    field.span,
                );
            }
        }

        RecordDef {
            name,
            visibility: Self::lower_visibility(node),
            kind,
            is_abstract: node.child_by_field("abstract").is_some(),
            base: node
                .child_by_field("base")
                .map(|base| Name::new(base.text())),
            type_params,
            properties,
            // Validation has reported an action with parentheses.
            positional: is_plain && node.child_by_field("positional").is_some(),
            key,
            doc: self.doc_for(node),
            span: node.span(),
        }
    }

    /// Lowers the key clauses of a record, action or union case body.
    ///
    /// <para>The grammar accepts a key clause as any entry of the body, so that a misplaced one is
    /// reported here by name rather than as a bare parse error. Only a `type` record's first entry
    /// may be a key clause; it is returned, and every other clause is reported as
    /// `misplaced-key-clause` and dropped.</para>
    fn lower_key_clauses(&mut self, node: SyntaxNode, keyable: bool) -> Option<KeyClause> {
        let mut key = None;
        let entries = node.children().filter(|child| {
            matches!(
                child.kind(),
                SyntaxKind::PROPERTY_DEFINITION | SyntaxKind::KEY_CLAUSE
            )
        });
        for (position, entry) in entries.enumerate() {
            if entry.kind() != SyntaxKind::KEY_CLAUSE {
                continue;
            }
            if !keyable {
                self.add_diagnostic(
                    "misplaced-key-clause: only a `type` record may declare a key",
                    entry.span(),
                );
            } else if node.child_by_field("positional").is_some() {
                // Validation has reported it: a type with a key is declared with braces.
                continue;
            } else if position != 0 || key.is_some() {
                self.add_diagnostic(
                    "misplaced-key-clause: the key clause must be the first line of the record body",
                    entry.span(),
                );
            } else if node.has_error() {
                // The parser reported the body already, and a clause it recovered (a name it
                // invented, a field it read as the key's) would only add a key error that is not
                // the author's. The record has no key until the body parses.
                continue;
            } else {
                key = Some(KeyClause {
                    fields: entry
                        .children()
                        .filter(|child| child.kind() == SyntaxKind::MARKUP_IDENTIFIER)
                        .filter(|child| !child.text().trim().is_empty())
                        .map(|field| KeyField {
                            name: Name::new(field.text()),
                            span: field.span(),
                        })
                        .collect(),
                    span: entry.span(),
                });
            }
        }
        key
    }

    /// Lowers a discriminated union definition node.
    pub fn lower_union_definition(&mut self, node: SyntaxNode) -> UnionDef {
        let name = node
            .child_by_field("name")
            .map(|n| Name::new(n.text()))
            .unwrap_or_else(|| Name::new("unknown"));
        let cases = node
            .child_by_field("cases")
            .map(|cases| {
                cases
                    .children()
                    .filter(|child| child.kind() == SyntaxKind::UNION_CASE)
                    .map(|case| self.lower_union_case(case))
                    .collect()
            })
            .unwrap_or_default();

        UnionDef {
            name,
            visibility: Self::lower_visibility(node),
            base: node
                .child_by_field("base")
                .map(|base| Name::new(base.text())),
            cases,
            property_target: None,
            doc: self.doc_for(node),
            span: node.span(),
        }
    }

    fn lower_union_case(&mut self, node: SyntaxNode) -> UnionCaseDef {
        let name = node
            .child_by_field("name")
            .map(|name| Name::new(name.text()))
            .unwrap_or_else(|| Name::new("unknown"));
        let fields = self
            .lower_record_fields_from_node(node, false)
            .into_iter()
            .map(UnionCaseField::from_record_field)
            .collect();
        self.lower_key_clauses(node, false);

        UnionCaseDef {
            name,
            implicit: node
                .child_by_field("implicit")
                .map(|modifier| modifier.span()),
            fields,
            positional: node.child_by_field("positional").is_some(),
            units: lower_units(node),
            doc: self.doc_for(node),
            span: node.span(),
        }
    }

    /// Lowers a function definition.
    ///
    /// Supports both element-style (`let <Name props... />`) and paren-style (`let name(params)`)
    /// declarations with an optional `: Type` return annotation.
    pub fn lower_function(&mut self, node: SyntaxNode) -> Function {
        let span = node.span();

        // Extract function name (`element_name` for markup functions, `identifier` for paren forms)
        let name = node
            .child_by_field("name")
            .map(|n| Name::new(n.text()))
            .unwrap_or_else(|| Name::new("anonymous"));

        // Parameters get a scope that opens before the first one, and each is defined as soon as
        // it is lowered, so a default sees the parameters declared before it and expression
        // lowering can infer operand kinds from their types.
        self.push_scope();
        let mut params = Vec::new();
        let mut content_param_name: Option<Name> = None;
        for child in node.children() {
            if child.kind() == SyntaxKind::PROPERTY_DEFINITION {
                let LoweredProperty {
                    name: param_name,
                    ty: param_type,
                    default,
                    is_content,
                    optional,
                } = self.lower_property_definition(child);
                let param_span = child.span();

                if is_content {
                    if let Some(existing_name) = content_param_name.as_ref() {
                        self.add_diagnostic(
                            format!(
                                "Only one content property is allowed in this declaration; '{}' conflicts with '{}'",
                                param_name.as_str(),
                                existing_name.as_str()
                            ),
                            param_span,
                        );
                    } else {
                        content_param_name = Some(param_name.clone());
                    }
                }

                let mut param = Param::with_content(param_name, param_type, is_content, param_span);
                param.optional = optional;
                param.default = default;
                param.doc = self.doc_for(child);
                self.define_name(&param.name, TypeTag::from_type_ref(&param.ty));
                params.push(param);
            }
        }

        // Lower the optional return type annotation if present
        let return_type = node.child_by_field("return_type").map(|n| {
            self.module.set_annotation_span(span, n.span());
            self.lower_type(n)
        });

        let form = if node
            .child_by_field("name")
            .is_some_and(|name| name.kind() == SyntaxKind::IDENTIFIER)
        {
            FunctionForm::Paren
        } else {
            FunctionForm::Element
        };

        let body = if node.child_by_field("external").is_some() {
            self.lower_external_function_body(
                &name,
                &params,
                return_type.as_ref(),
                form,
                Self::lower_visibility(node),
                span,
            )
        } else {
            node.child_by_field("body")
                .map(|n| self.lower_expr(n))
                .unwrap_or_else(|| self.error_expr(span))
        };
        self.pop_scope();

        Function {
            name,
            visibility: Self::lower_visibility(node),
            form,
            is_external: node.child_by_field("external").is_some(),
            params,
            return_type,
            body,
            doc: self.doc_for(node),
            span,
        }
    }

    fn lower_external_function_body(
        &mut self,
        name: &Name,
        params: &[Param],
        return_type: Option<&TypeRef>,
        form: FunctionForm,
        visibility: Visibility,
        span: TextSpan,
    ) -> ExprId {
        if self.color_runtime {
            if let Some(op) = nx_value::color::NAMES
                .iter()
                .position(|n| *n == name.as_str())
            {
                let args = params
                    .iter()
                    .map(|p| {
                        let id = self.alloc_expr(Expr::Ident(p.name.clone()));
                        self.module.set_expr_span(id, TextSpan::default());
                        id
                    })
                    .collect();
                return self.alloc_expr(Expr::StandardColor {
                    op: op as u32,
                    args,
                    result: return_type.unwrap().clone(),
                });
            }
        }
        let Some(op) = self
            .runtime_functions
            .iter()
            .copied()
            .find(|op| op.name() == name.as_str())
        else {
            self.add_diagnostic(
                format!(
                    "No runtime implementation is registered for external function '{}'",
                    name
                ),
                span,
            );
            return self.error_expr(span);
        };
        let float64 = TypeRef::Name(Name::new("float64"));
        let mismatch = if form != FunctionForm::Paren {
            Some(("calling form must use parentheses".to_string(), span))
        } else if visibility != Visibility::Export {
            Some(("visibility must be export".to_string(), span))
        } else if return_type != Some(&float64) {
            Some((
                "result type must be float64".to_string(),
                self.module.annotation_span(span).unwrap_or(span),
            ))
        } else if params.len() != op.arity() {
            Some((
                format!("expected {} parameters, found {}", op.arity(), params.len()),
                span,
            ))
        } else {
            params
                .iter()
                .zip(op.params())
                .enumerate()
                .find_map(|(index, (param, expected))| {
                    let reason = if param.name.as_str() != *expected {
                        format!("parameter {} must be named '{}'", index + 1, expected)
                    } else if !self.is_float64(&param.ty) {
                        format!("parameter '{}' must have type float64", expected)
                    } else if param.optional {
                        format!("parameter '{}' must be required", expected)
                    } else if param.default.is_some() {
                        format!("parameter '{}' cannot have a default", expected)
                    } else if param.is_content {
                        format!("parameter '{}' cannot be marked content", expected)
                    } else {
                        return None;
                    };
                    Some((reason, param.span))
                })
        };
        if let Some((reason, location)) = mismatch {
            let expected = format!(
                "export external {}({}):float64",
                op.name(),
                op.params()
                    .iter()
                    .map(|name| format!("{name}:float64"))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            self.add_diagnostic(
                format!(
                    "External function '{}': {reason}; expected `{expected}`",
                    name
                ),
                location,
            );
            return self.error_expr(span);
        }
        if self.bound_runtime_functions.contains(&op) {
            self.add_diagnostic(
                format!(
                    "External function '{}' has duplicate runtime declarations",
                    name
                ),
                span,
            );
            return self.error_expr(span);
        }
        self.bound_runtime_functions.push(op);
        let args = params
            .iter()
            .map(|param| {
                let id = self.alloc_expr(Expr::Ident(param.name.clone()));
                self.module.set_expr_span(id, TextSpan::default());
                id
            })
            .collect();
        self.alloc_expr(Expr::StandardMath { op, args })
    }

    /// Whether `ty` is `float64`, or an alias of it that this module declares above, which may give
    /// the parameter units.
    fn is_float64(&self, ty: &TypeRef) -> bool {
        let TypeRef::Name(name) = ty else {
            return false;
        };
        name.as_str() == "float64"
            || self.module.items().iter().any(|item| {
                matches!(item, Item::TypeAlias(alias)
                    if alias.name == *name && alias.ty == TypeRef::Name(Name::new("float64")))
            })
    }

    /// Recursively extracts element body-content expressions from parsed content nodes.
    ///
    /// Content can be wrapped in element/text containers. This preserves expression-producing
    /// body content instead of only literal nested elements.
    fn lower_element_content(
        &mut self,
        node: SyntaxNode,
        content: &mut Vec<ExprId>,
        gaps: &mut ContentGaps<'_>,
    ) {
        match node.kind() {
            SyntaxKind::ELEMENT
            | SyntaxKind::TEXT_CHILD_ELEMENT
            | SyntaxKind::VALUES_BRACED_EXPRESSION
            | SyntaxKind::ELEMENTS_BRACED_EXPRESSION
            | SyntaxKind::EMBED_BRACED_EXPRESSION
            | SyntaxKind::VALUE_IF_EXPRESSION
            | SyntaxKind::VALUE_IF_SIMPLE_EXPRESSION
            | SyntaxKind::VALUE_IF_MATCH_EXPRESSION
            | SyntaxKind::VALUE_IF_CONDITION_LIST_EXPRESSION
            | SyntaxKind::VALUE_FOR_EXPRESSION
            | SyntaxKind::ELEMENTS_IF_EXPRESSION
            | SyntaxKind::ELEMENTS_IF_SIMPLE_EXPRESSION
            | SyntaxKind::ELEMENTS_IF_MATCH_EXPRESSION
            | SyntaxKind::ELEMENTS_IF_CONDITION_LIST_EXPRESSION
            | SyntaxKind::ELEMENTS_FOR_EXPRESSION
            | SyntaxKind::PROVIDE_EXPRESSION => {
                gaps.note_piece(&node, content.len());
                content.push(self.lower_expr(node));
            }
            // These containers just group body content, so recurse into their syntax children.
            SyntaxKind::MIXED_CONTENT
            | SyntaxKind::ELEMENTS_EXPRESSION
            | SyntaxKind::CONTENT
            | SyntaxKind::TEXT_CONTENT
            | SyntaxKind::EMBED_TEXT_CONTENT => {
                for child in node.children() {
                    self.lower_element_content(child, content, gaps);
                }
            }
            // A typed text body (`<Note:markdown>`) is text too; only `@{}` interpolates in it.
            SyntaxKind::TEXT_RUN | SyntaxKind::EMBED_TEXT_RUN | SyntaxKind::RAW_TEXT_RUN => {
                // Text in a body is a string literal like any other, so it is allocated the same
                // way — one place records a literal's span, and a literal cannot arrive without
                // one. Nothing reads this span yet: an offset in element content resolves to no
                // expression today (`specs/future.md`, unchecked element content). The type is
                // lowering-local and inert here, since a text run is never an operand.
                let text = Self::text_run_value(node);
                if !text.trim().is_empty() {
                    gaps.note_piece(&node, content.len());
                    // Raw text is kept exactly as written, like a braced string, so only a plain
                    // or typed run is recorded as layout-bearing text.
                    if node.kind() != SyntaxKind::RAW_TEXT_RUN {
                        gaps.text_runs.push(content.len());
                    }
                    content.push(self.literal_expr(
                        Literal::String(SmolStr::new(&text)),
                        TypeTag::String,
                        node.span(),
                    ));
                }
            }
            _ => {}
        }
    }

    /// The text a run stands for: its source with each `\{`, `\}` and `\@` escape replaced by
    /// the character it escapes. Entities are kept as written.
    fn text_run_value(node: SyntaxNode) -> String {
        let source = node.text();
        let start = usize::from(node.span().start());
        let mut text = String::with_capacity(source.len());
        let mut copied = 0;
        for child in node.children() {
            let escaped = match child.kind() {
                SyntaxKind::ESCAPED_LBRACE => '{',
                SyntaxKind::ESCAPED_RBRACE => '}',
                SyntaxKind::ESCAPED_AT => '@',
                _ => continue,
            };
            let span = child.span();
            text.push_str(&source[copied..usize::from(span.start()) - start]);
            text.push(escaped);
            copied = usize::from(span.end()) - start;
        }
        text.push_str(&source[copied..]);
        text
    }

    fn lower_property_value(
        &mut self,
        child: SyntaxNode,
        component: Option<&PredeclaredComponent>,
    ) -> Property {
        let key = child
            .child_by_field("name")
            .map(|n| Name::new(n.text()))
            .unwrap_or_else(|| Name::new("_"));

        let value_node = Self::property_value_node(child);
        let value = if let Some(component) = component {
            let prop_name = key.as_str();
            let is_declared_prop = component
                .effective_props
                .iter()
                .any(|prop| prop.name == key);

            if !is_declared_prop && Self::is_handler_binding_candidate(prop_name) {
                if let Some(HandlerPropResolution::Emit(emit)) = component.handler_props.get(&key) {
                    let body = if let Some(value_node) = value_node {
                        self.push_scope();
                        let action_name = Name::new("action");
                        self.define_name(&action_name, TypeTag::Unknown);
                        let body = self.lower_expr(value_node);
                        self.pop_scope();
                        body
                    } else {
                        self.error_expr(child.span())
                    };

                    self.alloc_expr(Expr::ActionHandler {
                        component: component.name.clone(),
                        emit: emit.name.clone(),
                        action_name: emit.action_name.clone(),
                        // A binding lowered from source reaches a component declared in this same
                        // module, so the emit it names is declared here too.
                        action_module_identity: None,
                        owner: self.current_component.clone(),
                        body,
                        span: child.span(),
                    })
                } else if matches!(
                    component.handler_props.get(&key),
                    Some(HandlerPropResolution::Collision)
                ) {
                    self.add_diagnostic(
                        format!(
                            "Component '{}' cannot use '{}' because it collides with a declared prop or duplicate emitted action",
                            component.name.as_str(),
                            prop_name
                        ),
                        child.span(),
                    );
                    self.lower_value_or_error(value_node, child.span())
                } else {
                    self.add_diagnostic(
                        format!(
                            "Component '{}' does not emit '{}' required by handler '{}'",
                            component.name.as_str(),
                            &prop_name[2..],
                            prop_name
                        ),
                        child.span(),
                    );
                    self.lower_value_or_error(value_node, child.span())
                }
            } else {
                self.lower_value_or_error(value_node, child.span())
            }
        } else {
            self.lower_value_or_error(value_node, child.span())
        };

        Property {
            key,
            value,
            span: child.span(),
        }
    }

    fn lower_property_entries(
        &mut self,
        node: SyntaxNode,
        component: Option<&PredeclaredComponent>,
    ) -> Vec<PropertyEntry> {
        node.children()
            .filter_map(|child| self.lower_property_entry(child, component))
            .collect()
    }

    fn lower_property_entry(
        &mut self,
        child: SyntaxNode,
        component: Option<&PredeclaredComponent>,
    ) -> Option<PropertyEntry> {
        match child.kind() {
            SyntaxKind::PROPERTY_VALUE => Some(PropertyEntry::Value(
                self.lower_property_value(child, component),
            )),
            SyntaxKind::PROPERTY_SPREAD => {
                let operand = child.child_by_field("operand");
                Some(PropertyEntry::Spread {
                    operand: match operand {
                        Some(operand) => self.lower_expr(operand),
                        None => self.error_expr(child.span()),
                    },
                    braced: operand
                        .is_some_and(|node| node.kind() == SyntaxKind::VALUES_BRACED_EXPRESSION),
                    span: child.span(),
                })
            }
            SyntaxKind::PROPERTY_LIST_IF_EXPRESSION => child
                .children()
                .find_map(|nested| self.lower_property_entry(nested, component)),
            SyntaxKind::PROPERTY_LIST_IF_SIMPLE_EXPRESSION => {
                let condition = child
                    .child_by_field("condition")
                    .map(|n| self.lower_expr(n))
                    .unwrap_or_else(|| self.error_expr(child.span()));
                let then_entries = child
                    .child_by_field("then")
                    .map(|n| self.lower_property_entries(n, component))
                    .unwrap_or_default();
                let else_entries = child
                    .child_by_field("else")
                    .map(|n| self.lower_property_entries(n, component))
                    .unwrap_or_default();

                Some(PropertyEntry::If {
                    condition,
                    then_entries,
                    else_entries,
                    span: child.span(),
                })
            }
            SyntaxKind::PROPERTY_LIST_IF_CONDITION_LIST_EXPRESSION => {
                let mut arms = Vec::new();
                for arm_node in child.children() {
                    if arm_node.kind() != SyntaxKind::PROPERTY_LIST_IF_CONDITION_ARM {
                        continue;
                    }

                    let condition = arm_node
                        .child_by_field("condition")
                        .map(|n| self.lower_expr(n))
                        .unwrap_or_else(|| self.error_expr(arm_node.span()));
                    let entries = arm_node
                        .child_by_field("body")
                        .map(|n| self.lower_property_entries(n, component))
                        .unwrap_or_default();
                    arms.push(PropertyConditionArm {
                        condition,
                        entries,
                        span: arm_node.span(),
                    });
                }

                let else_entries = child
                    .child_by_field("else")
                    .map(|n| self.lower_property_entries(n, component))
                    .unwrap_or_default();

                Some(PropertyEntry::ConditionList {
                    arms,
                    else_entries,
                    span: child.span(),
                })
            }
            SyntaxKind::PROPERTY_LIST_IF_MATCH_EXPRESSION => {
                let scrutinee = child
                    .child_by_field("scrutinee")
                    .map(|n| self.lower_expr(n))
                    .unwrap_or_else(|| self.error_expr(child.span()));
                let mut arms = Vec::new();

                for arm_node in child.children() {
                    if arm_node.kind() != SyntaxKind::PROPERTY_LIST_IF_MATCH_ARM {
                        continue;
                    }

                    let mut patterns = Vec::new();
                    for pattern_node in arm_node.children() {
                        if pattern_node.kind() == SyntaxKind::PATTERN {
                            patterns.push(self.lower_pattern_expr(pattern_node));
                        }
                    }

                    let entries = arm_node
                        .children()
                        .find(|n| n.kind() == SyntaxKind::PROPERTY_LIST)
                        .map(|n| self.lower_property_entries(n, component))
                        .unwrap_or_default();

                    if !patterns.is_empty() {
                        arms.push(PropertyMatchArm {
                            patterns,
                            entries,
                            span: arm_node.span(),
                        });
                    }
                }

                let else_entries = child
                    .child_by_field("else")
                    .map(|n| self.lower_property_entries(n, component))
                    .unwrap_or_default();

                Some(PropertyEntry::Match {
                    scrutinee,
                    arms,
                    else_entries,
                    span: child.span(),
                })
            }
            _ => None,
        }
    }

    /// Lowers an element.
    ///
    /// Parses: `<tag prop1=val1 prop2={expr}>...body content...</tag>`
    /// Or self-closing: `<tag prop1=val1 />`
    pub fn lower_element(&mut self, node: SyntaxNode) -> Element {
        let span = node.span();

        // Extract tag name
        let name = node.child_by_field("name");
        let tag = name.map_or_else(|| Name::new("unknown"), |n| Name::new(n.text()));
        let tag_span = name.map_or(span, |n| n.span());
        let tag = self.resolve_bare_state_tag(tag);
        let component = self.find_predeclared_component(tag.as_str()).cloned();

        // Parse properties from property_list.
        let mut property_entries = Vec::new();
        if let Some(prop_list) = node.child_by_field("properties") {
            property_entries = self.lower_property_entries(prop_list, component.as_ref());
        }
        let properties = property_entries
            .iter()
            .filter_map(|entry| match entry {
                PropertyEntry::Value(property) => Some(property.clone()),
                _ => None,
            })
            .collect();

        // Parse body content expressions.
        let mut content = Vec::new();
        let mut whitespace_runs = Vec::new();
        let mut text_runs = Vec::new();
        if let Some(content_node) = node.child_by_field("content") {
            let mut gaps = ContentGaps::new(&content_node);
            self.lower_element_content(content_node, &mut content, &mut gaps);
            whitespace_runs = gaps.runs;
            text_runs = gaps.text_runs;
        }

        let text_type = node
            .child_by_field("text_type")
            .map(|n| Name::new(n.text()));

        // Extract closing tag name for validation
        let close_name = node
            .child_by_field("close_name")
            .map(|n| Name::new(n.text()));

        Element {
            tag,
            tag_span,
            tag_value: None,
            properties,
            property_entries,
            content,
            whitespace_runs,
            text_runs,
            text_type,
            close_name,
            span,
        }
    }

    /// The expression an element lowers to without its `env.` attributes: a record literal when
    /// it constructs a record with direct properties and no content, and an element otherwise.
    fn element_or_record_expr(&mut self, element: Element, span: TextSpan) -> ExprId {
        // A record written with a property-list condition or match stays an element, which
        // binds its entries as written; a record literal holds only direct properties.
        let conditional = element
            .property_entries
            .iter()
            .any(|entry| !matches!(entry, PropertyEntry::Value(_)));
        if element.content.is_empty() && !conditional {
            if let Some(record_def) = self
                .module
                .find_item(element.tag.as_str())
                .and_then(|item| match item {
                    Item::Record(record_def) => Some(record_def),
                    _ => None,
                })
                .or_else(|| self.find_predeclared_record(element.tag.as_str()))
            {
                let props = element
                    .properties
                    .iter()
                    .map(|p| RecordLiteralProperty {
                        name: p.key.clone(),
                        value: p.value,
                        span: p.span,
                    })
                    .collect();
                return self.alloc_expr(Expr::RecordLiteral {
                    record: record_def.name.clone(),
                    properties: props,
                    declared_in: None,
                    span,
                });
            }
        }

        let element_id = self.module.alloc_element(element);
        self.alloc_expr(Expr::Element {
            element: element_id,
            span,
        })
    }

    /// Whether `node` is the identifier `env` at the head of a member chain.
    fn is_env_head(node: SyntaxNode) -> bool {
        let mut node = node;
        while matches!(
            node.kind(),
            SyntaxKind::VALUE_EXPRESSION | SyntaxKind::VALUE_LIST_ITEM_EXPRESSION
        ) {
            let mut children = node.children();
            match (children.next(), children.next()) {
                (Some(only), None) => node = only,
                _ => return false,
            }
        }
        matches!(
            node.kind(),
            SyntaxKind::IDENTIFIER | SyntaxKind::IDENTIFIER_EXPRESSION
        ) && node.text() == "env"
    }

    /// Splits an element's `env.` attributes from its properties. They are not properties: the
    /// element means what a `provide` of them around the element without them means.
    fn take_env_overrides(&mut self, mut element: Element) -> (Element, Vec<EnvOverride>) {
        let is_env = |key: &Name| key.as_str().starts_with(ENVIRONMENT_ITEM_PREFIX);
        self.reject_conditional_env_overrides(&element.property_entries);
        if !element.property_entries.iter().any(|entry| match entry {
            PropertyEntry::Value(property) => is_env(&property.key),
            _ => false,
        }) {
            return (element, Vec::new());
        }
        let mut overrides = Vec::new();
        element.property_entries.retain(|entry| match entry {
            PropertyEntry::Value(property) if is_env(&property.key) => {
                overrides.push(property.clone());
                false
            }
            _ => true,
        });
        element.properties.retain(|property| !is_env(&property.key));
        let overrides = overrides
            .into_iter()
            .filter_map(|property| self.env_override_from_property(property))
            .collect();
        (element, overrides)
    }

    /// Reports an `env.` attribute inside a conditional or match property fragment: an override
    /// applies to the whole element, so it is written directly on it.
    fn reject_conditional_env_overrides(&mut self, entries: &[PropertyEntry]) {
        for entry in entries {
            match entry {
                PropertyEntry::Value(_) | PropertyEntry::Spread { .. } => {}
                PropertyEntry::If {
                    then_entries,
                    else_entries,
                    ..
                } => {
                    self.reject_env_entries(then_entries);
                    self.reject_env_entries(else_entries);
                }
                PropertyEntry::ConditionList { arms, .. } => {
                    for arm in arms {
                        self.reject_env_entries(&arm.entries);
                    }
                }
                PropertyEntry::Match { arms, .. } => {
                    for arm in arms {
                        self.reject_env_entries(&arm.entries);
                    }
                }
            }
        }
    }

    fn reject_env_entries(&mut self, entries: &[PropertyEntry]) {
        for entry in entries {
            if let PropertyEntry::Value(property) = entry {
                if property.key.as_str().starts_with(ENVIRONMENT_ITEM_PREFIX) {
                    self.add_diagnostic(
                        format!(
                            "environment-path: '{}' can't be set conditionally; an environment \
                             override applies to the whole element, so write it on the element \
                             or use a `provide` block",
                            property.key
                        ),
                        property.span,
                    );
                }
            }
        }
        self.reject_conditional_env_overrides(
            &entries
                .iter()
                .filter(|entry| !matches!(entry, PropertyEntry::Value(_)))
                .cloned()
                .collect::<Vec<_>>(),
        );
    }

    /// The override an `env.name.path=value` attribute or block entry means, or `None` with a
    /// diagnostic when the name does not start with `env.`.
    fn env_override_from_property(&mut self, property: Property) -> Option<EnvOverride> {
        let Some(rest) = property.key.as_str().strip_prefix(ENVIRONMENT_ITEM_PREFIX) else {
            self.add_diagnostic(
                format!(
                    "environment-path: a `provide` override names an environment value as \
                     `env.name=value`; '{}' does not start with `env.`",
                    property.key
                ),
                property.span,
            );
            return None;
        };
        let mut parts = rest.split('.').map(Name::new);
        let name = parts.next().unwrap_or_else(|| Name::new(""));
        Some(EnvOverride {
            name,
            path: parts.collect(),
            value: property.value,
            binding: None,
            span: property.span,
        })
    }

    /// The bundle `<env.Update a=1 b.c=2 />` constructs: each attribute names an environment value
    /// without `env.`, and a dotted one a field path in it. Content and conditional attributes are
    /// rejected, since a bundle is a flat list of overrides.
    fn environment_update_expr(&mut self, element: Element, span: TextSpan) -> ExprId {
        if !element.content.is_empty() {
            self.add_diagnostic(
                "environment-path: `<env.Update>` takes no content; set each value as an attribute"
                    .to_string(),
                span,
            );
        }
        let mut overrides = Vec::new();
        for entry in &element.property_entries {
            match entry {
                PropertyEntry::Value(property) => {
                    let key = property
                        .key
                        .as_str()
                        .strip_prefix(ENVIRONMENT_ITEM_PREFIX)
                        .unwrap_or(property.key.as_str());
                    let mut parts = key.split('.').map(Name::new);
                    let name = parts.next().unwrap_or_else(|| Name::new(""));
                    overrides.push(EnvOverride {
                        name,
                        path: parts.collect(),
                        value: property.value,
                        binding: None,
                        span: property.span,
                    });
                }
                PropertyEntry::Spread { span, .. } => self.add_diagnostic(
                    "environment-path: an `<env.Update>` takes no spread; add a bundle's values \
                     with `with`"
                        .to_string(),
                    *span,
                ),
                _ => self.add_diagnostic(
                    "environment-path: an `<env.Update>` attribute can't be set conditionally"
                        .to_string(),
                    span,
                ),
            }
        }
        let expr = self.alloc_expr(Expr::EnvUpdate {
            bases: Vec::new(),
            overrides,
            span,
        });
        self.module.set_expr_span(expr, span);
        expr
    }

    /// The entries of a `with` field list: each name split into the field it sets and the path
    /// inside it.
    fn lower_with_fields(&mut self, node: SyntaxNode) -> Vec<WithField> {
        node.children()
            .filter(|child| child.kind() == SyntaxKind::PROPERTY_VALUE)
            .collect::<Vec<_>>()
            .into_iter()
            .map(|child| {
                let property = self.lower_property_value(child, None);
                WithField {
                    path: property.key.as_str().split('.').map(Name::new).collect(),
                    value: property.value,
                    span: property.span,
                }
            })
            .collect()
    }

    /// The bundle `env with operand with step …` applies, in a `provide` block or at the top of
    /// the main module. A field list right after `env with` is an inline bundle, as
    /// `<env.Update …/>` is, and each `with` step after it is a `with` on the bundle so far.
    fn lower_provide_bundle(&mut self, node: SyntaxNode) -> ExprId {
        let mut children = node.children().collect::<Vec<_>>().into_iter();
        // A head other than `env`, `provide brand with { … }`, is a syntax error validation reports.
        children.next();
        let mut operands = children;
        let Some(first) = operands.next() else {
            return self.error_expr(node.span());
        };
        let mut bundle = self.lower_bundle_operand(first);
        for step in operands {
            let span = TextSpan::new(node.span().start(), step.span().end());
            let right = if step.kind() == SyntaxKind::WITH_FIELD_LIST {
                WithRight::Fields(self.lower_with_fields(step))
            } else {
                WithRight::Value(self.lower_bundle_operand(step))
            };
            bundle = self.alloc_expr(Expr::With {
                left: bundle,
                right,
                span,
            });
            self.module.set_expr_span(bundle, span);
        }
        bundle
    }

    /// One operand of a `provide env with` chain: a field list is an inline bundle.
    fn lower_bundle_operand(&mut self, node: SyntaxNode) -> ExprId {
        match node.kind() {
            SyntaxKind::WITH_FIELD_LIST => {
                let span = node.span();
                let overrides = self
                    .lower_with_fields(node)
                    .into_iter()
                    .map(|field| {
                        let mut parts = field.path.into_iter();
                        let first = parts.next().unwrap_or_else(|| Name::new(""));
                        let name = if first.as_str() == "env" {
                            parts.next().unwrap_or_else(|| Name::new(""))
                        } else {
                            first
                        };
                        EnvOverride {
                            name,
                            path: parts.collect(),
                            value: field.value,
                            binding: None,
                            span: field.span,
                        }
                    })
                    .collect();
                let expr = self.alloc_expr(Expr::EnvUpdate {
                    bases: Vec::new(),
                    overrides,
                    span,
                });
                self.module.set_expr_span(expr, span);
                expr
            }
            SyntaxKind::QUALIFIED_NAME => self.lower_qualified_name_expr(node),
            _ => self.lower_expr(node),
        }
    }

    /// `expr` with `overrides` in effect, or `expr` itself when there are none.
    fn wrap_in_provide(
        &mut self,
        expr: ExprId,
        overrides: Vec<EnvOverride>,
        span: TextSpan,
    ) -> ExprId {
        if overrides.is_empty() {
            return expr;
        }
        let provided = self.alloc_expr(Expr::Provide {
            overrides,
            bundle: None,
            body: expr,
            span,
        });
        self.module.set_expr_span(provided, span);
        provided
    }

    /// Rewrites a bare `State` at the head of a dotted name to the enclosing component's
    /// `<Component>.State`, so `State.Property.name` lowers exactly as
    /// `Counter.State.Property.name` does.
    ///
    /// <para>Outside a component the name is left as written, so `State` is an ordinary name there.
    /// A bare `State` that is not the head of a dotted name is left alone: a record's name is not a
    /// value.</para>
    fn resolve_bare_state_base(&self, parts: &mut Vec<Name>) {
        if parts.len() < 2 || parts[0].as_str() != STATE_RECORD_SUFFIX {
            return;
        }
        if let Some(component) = &self.current_component {
            parts.insert(0, component.clone());
        }
    }

    /// Returns true when `node` is the identifier `State` inside a component, which as the object
    /// of a member access names the component's state record.
    fn is_bare_state_base(&self, node: SyntaxNode) -> bool {
        self.current_component.is_some()
            && Self::bare_identifier_text(node).as_deref() == Some(STATE_RECORD_SUFFIX)
    }

    /// The identifier a value expression is, when it is nothing more than one.
    ///
    /// <para>The parser wraps an identifier written as a value in expression nodes; this looks
    /// through those wrappers and returns `None` for anything with structure of its own.</para>
    fn bare_identifier_text(node: SyntaxNode) -> Option<String> {
        match node.kind() {
            SyntaxKind::IDENTIFIER => Some(node.text().trim().to_string()),
            SyntaxKind::VALUE_EXPRESSION
            | SyntaxKind::VALUE_LIST_ITEM_EXPRESSION
            | SyntaxKind::IDENTIFIER_EXPRESSION => {
                let mut children = node.children();
                let child = children.next()?;
                if children.next().is_some() {
                    return None;
                }
                Self::bare_identifier_text(child)
            }
            _ => None,
        }
    }

    /// Lowers the bare `State` object of a member access to `<Component>.State`, as the qualified
    /// spelling lowers.
    fn lower_bare_state_base(&mut self, object: SyntaxNode) -> ExprId {
        let component = self
            .current_component
            .clone()
            .expect("a bare State base is only recognized inside a component");
        let base = self.alloc_expr(Expr::Ident(component.clone()));
        self.module.set_expr_span(base, object.span());
        let ty = self.lookup_name(&component);
        self.set_expr_type(base, ty);
        self.alloc_expr(Expr::Member {
            base,
            member: Name::new(STATE_RECORD_SUFFIX),
            span: object.span(),
        })
    }

    /// Resolves a name written as `State` or `State.<rest>` inside a component to the enclosing
    /// component's `<Component>.State` or `<Component>.State.<rest>`.
    ///
    /// <para>Inside a component the bare name always means that component's state record, even
    /// when the module declares something else called `State`: a handler's meaning should not
    /// depend on what else happens to be declared. Resolving it here makes the bare form
    /// indistinguishable from the qualified one in every later phase. A component without state
    /// has no state record, so the qualified name resolves to nothing and type checking reports
    /// that the component declares no state. Outside a component the name is left as
    /// written.</para>
    fn resolve_bare_state_name(&self, text: &str) -> Option<Name> {
        let component = self.current_component.as_ref()?;
        let rest = text.strip_prefix(STATE_RECORD_SUFFIX)?;
        if !(rest.is_empty() || rest.starts_with('.')) {
            return None;
        }
        Some(Name::new(&format!(
            "{}.{}{}",
            component.as_str(),
            STATE_RECORD_SUFFIX,
            rest
        )))
    }

    /// Resolves a type name, rewriting a bare `State` inside a component.
    fn resolve_bare_state_type(&self, text: &str) -> TypeRef {
        match self.resolve_bare_state_name(text) {
            Some(name) => TypeRef::name(name),
            None => TypeRef::name(text),
        }
    }

    /// Resolves an element tag, rewriting a bare `State` inside a component.
    fn resolve_bare_state_tag(&self, tag: Name) -> Name {
        self.resolve_bare_state_name(tag.as_str()).unwrap_or(tag)
    }

    /// Lowers a module (source file).
    pub fn lower_module(&mut self, root: SyntaxNode) {
        self.predeclare_record_update_records(root);
        self.predeclare_components(root);
        self.predeclare_function_props_records(root);

        // Process all top-level items
        for child in root.children() {
            match child.kind() {
                SyntaxKind::IMPORT_STATEMENT => {
                    if let Some(import) = self.lower_import_statement(child) {
                        self.module.imports.push(import);
                    }
                }
                SyntaxKind::FUNCTION_DEFINITION => {
                    // Recovery may fold the next declaration into an unfinished external one.
                    // Syntax diagnostics describe those nodes; do not invent runtime bindings
                    // or zero-parameter functions for rejected external value shapes.
                    if child.child_by_field("external").is_some()
                        && (child.has_error()
                            || !child
                                .children_with_tokens()
                                .any(|token| matches!(token.text(), "(" | "<")))
                    {
                        continue;
                    }
                    let func = self.lower_function(child);
                    let func_name = func.name.clone();
                    self.module.add_item(Item::Function(func));
                    self.add_props_items(&func_name);
                }
                SyntaxKind::VALUE_DEFINITION => {
                    let value = self.lower_value_definition(child);
                    self.module.add_item(Item::Value(value));
                }
                SyntaxKind::COMPONENT_DEFINITION => {
                    let component = self.lower_component_definition(child);
                    let inline_emit_records = self
                        .component_emit_records
                        .get(&component.name)
                        .cloned()
                        .unwrap_or_default();
                    let component_name = component.name.clone();
                    self.module.add_item(Item::Component(component));
                    for record in inline_emit_records {
                        let action_name = record.name.clone();
                        self.module.add_item(Item::Record(record));
                        self.add_derived_items(&action_name);
                    }
                    if let Some(state) = self.state_records.get(&component_name).cloned() {
                        let state_name = state.name.clone();
                        self.pending_update_items.push(state);
                        self.add_derived_items(&state_name);
                    }
                    self.add_props_items(&component_name);
                }
                SyntaxKind::TYPE_DEFINITION => {
                    let alias = self.lower_type_alias(child);
                    self.module.add_item(Item::TypeAlias(alias));
                }
                SyntaxKind::RECORD_DEFINITION => {
                    let record = self.lower_record_definition(child);
                    let name = record.name.clone();
                    self.module.add_item(Item::Record(record));
                    self.add_derived_items(&name);
                }
                SyntaxKind::ACTION_DEFINITION => {
                    let action = self.lower_action_definition(child);
                    let name = action.name.clone();
                    self.module.add_item(Item::Record(action));
                    self.add_derived_items(&name);
                }
                SyntaxKind::UNION_DEFINITION => {
                    let union_def = self.lower_union_definition(child);
                    self.module.add_item(Item::Union(union_def));
                }
                SyntaxKind::VISUALIZER_DEFINITION => {
                    if let Some(visualizer) = self.lower_visualizer_definition(child) {
                        self.module.add_visualizer(visualizer);
                    }
                }
                SyntaxKind::ENVIRONMENT_DEFINITION => {
                    let value = self.lower_environment_definition(child);
                    self.module.add_item(Item::Value(value));
                }
                SyntaxKind::PROVIDE_DEFINITION => {
                    if let Some(provide) = self.lower_provide_definition(child) {
                        self.module.add_provide(provide);
                    }
                }
                SyntaxKind::ELEMENT => {
                    // Top-level element becomes an implicit 'root' function
                    let span = child.span();
                    let element = self.lower_element(child);
                    let (element, overrides) = self.take_env_overrides(element);
                    let element_id = self.module.alloc_element(element);

                    // Create an Expr::Element that references the element
                    let body = self.alloc_expr(Expr::Element {
                        element: element_id,
                        span,
                    });
                    let body = self.wrap_in_provide(body, overrides, span);

                    // Create the implicit 'root' function. This entry point must remain
                    // discoverable by the runtime even though omitted source visibility
                    // now lowers to internal visibility.
                    let root_func = Function {
                        name: Name::new("root"),
                        visibility: Visibility::Export,
                        form: FunctionForm::Paren,
                        is_external: false,
                        params: vec![],
                        return_type: None,
                        body,
                        doc: None,
                        span,
                    };

                    self.module.add_item(Item::Function(root_func));
                }
                _ => {
                    // Skip other node types for now
                }
            }
        }

        for record in std::mem::take(&mut self.pending_update_items) {
            self.module.add_item(Item::Record(record));
        }
        for union in std::mem::take(&mut self.pending_property_items) {
            self.module.add_item(Item::Union(union));
        }
        for item in std::mem::take(&mut self.pending_props_items) {
            self.module.add_item(item);
        }
    }
}

/// Lower a CST root node to a HIR LoweredModule.
pub fn lower(root: SyntaxNode, source_id: SourceId) -> LoweredModule {
    lower_with_runtime_functions(root, source_id, &[])
}

/// Lowers compiler-owned source with closed runtime implementations from its module registry.
/// Every registered operation must have exactly one matching external source declaration.
pub fn lower_with_runtime_functions(
    root: SyntaxNode,
    source_id: SourceId,
    runtime_functions: &[nx_value::math::MathOp],
) -> LoweredModule {
    let mut ctx = LoweringContext::new(source_id);
    ctx.runtime_functions = runtime_functions.to_vec();
    ctx.docs = nx_syntax::doc_comments(&root);
    ctx.lower_module(root);
    for op in runtime_functions {
        if !ctx.bound_runtime_functions.contains(op) {
            ctx.add_diagnostic(
                format!(
                    "Registered runtime function '{}' requires a matching external declaration",
                    op.name()
                ),
                ctx.module
                    .items()
                    .iter()
                    .find_map(|item| match item {
                        Item::Function(function) if function.name.as_str() == op.name() => {
                            Some(function.span)
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| TextSpan::empty(root.span().start())),
            );
        }
    }
    ctx.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        effective_record_shape, validate_record_definitions, validate_union_definitions,
        PreparedItemKind, PreparedModule, PreparedNamespace,
    };
    use nx_syntax::parse_str;
    mod tree_helpers {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../nx-syntax/tests/tree_helpers.rs"
        ));
    }
    use tree_helpers::{collect_kinds, find_first_kind};

    fn prepared_record_validation_messages(module: &LoweredModule) -> Vec<String> {
        let prepared = PreparedModule::standalone("record-validation.nx", module.clone());
        validate_record_definitions(&prepared)
            .into_iter()
            .map(|error| error.message())
            .collect()
    }

    fn prepared_union_validation_messages(module: &LoweredModule) -> Vec<String> {
        let prepared = PreparedModule::standalone("union-validation.nx", module.clone());
        validate_union_definitions(&prepared)
            .into_iter()
            .map(|error| error.message())
            .collect()
    }

    #[test]
    fn test_lowering_context_creation() {
        let ctx = LoweringContext::new(SourceId::new(0));
        let module = ctx.finish();
        assert_eq!(module.items().len(), 0);
        assert!(module.imports.is_empty());
    }

    /// A literal is located by the span map like every other expression. Without an entry there
    /// it cannot be found by offset at all, which is what kept an editor from reporting its type.
    #[test]
    fn literals_record_the_span_they_were_written_at() {
        let source = "let s = \"hi\"\nlet i = 42\nlet f = 1.5\nlet b = true\nlet m = -42\n";
        let tree = parse_str(source, "literals.nx")
            .tree
            .expect("Should parse literals");
        let module = lower(tree.root(), SourceId::new(0));

        let located = module
            .exprs()
            .filter(|(_, expr)| matches!(expr, Expr::Literal(_)))
            .map(|(id, expr)| (expr.clone(), module.expr_span(id)))
            .collect::<Vec<_>>();

        assert_eq!(located.len(), 5, "got: {located:?}");
        for (expr, span) in &located {
            assert!(
                !span.is_empty(),
                "{expr:?} carries no span, so no offset can reach it"
            );
            assert_eq!(
                &source[usize::from(span.start())..usize::from(span.end())],
                match expr {
                    Expr::Literal(Literal::String(value)) => format!("\"{value}\""),
                    Expr::Literal(Literal::Int(value)) => value.to_string(),
                    Expr::Literal(Literal::Float(value)) => format!("{}", value.0),
                    Expr::Literal(Literal::Boolean(value)) => value.to_string(),
                    other => panic!("unexpected literal {other:?}"),
                },
                "the span does not cover what was written"
            );
        }
    }

    /// Folding `-` into the literal rewrites the operand rather than leaving it behind. A discarded
    /// operand would still be findable by offset, and being the narrower of the two it would shadow
    /// the folded literal — which is the one the checker typed.
    #[test]
    fn a_folded_negative_literal_leaves_no_unnegated_expression_behind() {
        let source = "let m = -42\n";
        let tree = parse_str(source, "negative.nx")
            .tree
            .expect("Should parse a negative literal");
        let module = lower(tree.root(), SourceId::new(0));

        let literals = module
            .exprs()
            .filter(|(_, expr)| matches!(expr, Expr::Literal(_)))
            .map(|(id, expr)| (expr.clone(), module.expr_span(id)))
            .collect::<Vec<_>>();

        assert_eq!(literals.len(), 1, "got: {literals:?}");
        assert!(matches!(literals[0].0, Expr::Literal(Literal::Int(-42))));
        assert_eq!(&source[8..11], "-42");
        assert_eq!(literals[0].1, TextSpan::new(8.into(), 11.into()));
    }

    #[test]
    fn test_lower_wildcard_imports() {
        let source = r#"import "./ui"
import "./controls" as UI
<UI.Root />"#;
        let parse_result = parse_str(source, "imports.nx");

        let tree = parse_result.tree.expect("Should parse wildcard imports");
        let root = tree.root();
        let module = lower(root, SourceId::new(0));

        assert_eq!(module.imports.len(), 2);

        let first = &module.imports[0];
        assert_eq!(first.library_path, "./ui");
        match &first.kind {
            ImportKind::Wildcard { alias } => {
                assert!(alias.is_none());
            }
            other => panic!("Expected wildcard import, got {:?}", other),
        }

        let second = &module.imports[1];
        assert_eq!(second.library_path, "./controls");
        match &second.kind {
            ImportKind::Wildcard { alias } => {
                assert_eq!(
                    alias.as_ref().map(Name::as_str),
                    Some("UI"),
                    "Namespace alias should lower from wildcard import"
                );
            }
            other => panic!("Expected wildcard import, got {:?}", other),
        }
    }

    #[test]
    fn test_lower_selective_imports() {
        let source = r#"import { Button, Stack as Layout.Stack } from "https://example.com/ui.zip"
<Button />"#;
        let parse_result = parse_str(source, "selective-imports.nx");

        let tree = parse_result.tree.expect("Should parse selective imports");
        let root = tree.root();
        let module = lower(root, SourceId::new(0));

        assert_eq!(module.imports.len(), 1);
        let import = &module.imports[0];
        assert_eq!(import.library_path, "https://example.com/ui.zip");
        match &import.kind {
            ImportKind::Selective { entries } => {
                assert_eq!(entries.len(), 2);
                assert_eq!(entries[0].name.as_str(), "Button");
                assert!(entries[0].qualifier.is_none());
                assert_eq!(entries[1].name.as_str(), "Stack");
                assert_eq!(
                    entries[1].qualifier.as_ref().map(Name::as_str),
                    Some("Layout")
                );
            }
            other => panic!("Expected selective import, got {:?}", other),
        }
    }

    #[test]
    fn test_lower_invalid_selective_import_alias_reports_diagnostic() {
        let source = r#"import { Stack as Layout.Panel } from "../layout"
<Stack />"#;
        let parse_result = parse_str(source, "invalid-selective-import.nx");

        let tree = parse_result
            .tree
            .expect("Invalid selective alias should still parse");
        let root = tree.root();
        let module = lower(root, SourceId::new(0));

        assert_eq!(module.imports.len(), 1);
        let import = &module.imports[0];
        match &import.kind {
            ImportKind::Selective { entries } => {
                assert_eq!(entries.len(), 1);
                assert_eq!(entries[0].name.as_str(), "Stack");
                assert!(entries[0].qualifier.is_none());
            }
            other => panic!("Expected selective import, got {:?}", other),
        }

        assert!(
            module
                .diagnostics()
                .iter()
                .any(|diag| diag.message.contains("must end with 'Stack'")),
            "Expected invalid selective alias diagnostic, got {:?}",
            module.diagnostics()
        );
    }

    #[test]
    fn test_lower_visibility_modifiers() {
        let source = r#"private let footerText: string = "Built with NX"
private action SaveRequested = {}
export component <SearchBox /> = { <input /> }
type Theme = string
private let <Render /> = <div />
type Mode = light | dark"#;
        let parse_result = parse_str(source, "visibility.nx");

        let tree = parse_result.tree.expect("Visibility source should parse");
        let root = tree.root();
        let module = lower(root, SourceId::new(0));

        let save_requested = module
            .find_item("SaveRequested")
            .expect("Expected lowered action record");
        assert_eq!(save_requested.visibility(), Visibility::Private);

        let footer_text = module
            .find_item("footerText")
            .expect("Expected lowered top-level value");
        assert_eq!(footer_text.visibility(), Visibility::Private);

        let search_box = module
            .find_item("SearchBox")
            .expect("Expected lowered component");
        assert_eq!(search_box.visibility(), Visibility::Export);

        let theme = module
            .find_item("Theme")
            .expect("Expected lowered type alias");
        assert_eq!(theme.visibility(), Visibility::Internal);

        let render = module
            .find_item("Render")
            .expect("Expected lowered function");
        assert_eq!(render.visibility(), Visibility::Private);

        let mode = module.find_item("Mode").expect("Expected lowered enum");
        assert_eq!(mode.visibility(), Visibility::Internal);
    }

    #[test]
    fn test_lower_top_level_value_definition() {
        let source = r#"let title: string = "NX""#;
        let parse_result = parse_str(source, "value.nx");
        let tree = parse_result.tree.expect("Value source should parse");
        let module = lower(tree.root(), SourceId::new(0));

        let value = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Value(value) => Some(value),
                _ => None,
            })
            .expect("Expected lowered top-level value");

        assert_eq!(value.name.as_str(), "title");
        assert_eq!(value.visibility, Visibility::Internal);
        assert!(
            matches!(value.ty.as_ref(), Some(TypeRef::Name(name)) if name.as_str() == "string")
        );
    }

    #[test]
    fn test_lower_exported_top_level_value_definition() {
        let source = r#"export let title: string = "NX""#;
        let parse_result = parse_str(source, "value.nx");
        let tree = parse_result
            .tree
            .expect("Exported value source should parse");
        let module = lower(tree.root(), SourceId::new(0));

        let value = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Value(value) => Some(value),
                _ => None,
            })
            .expect("Expected lowered exported top-level value");

        assert_eq!(value.name.as_str(), "title");
        assert_eq!(value.visibility, Visibility::Export);
    }

    /// The items the source declares, leaving out the derived records and unions lowering adds,
    /// such as an element function's `F.Props`.
    fn authored_item_count(module: &LoweredModule) -> usize {
        module
            .items()
            .iter()
            .filter(|item| match item {
                Item::Record(record) => !record.is_derived(),
                Item::Union(union_def) => union_def.property_target().is_none(),
                _ => true,
            })
            .count()
    }

    #[test]
    fn test_lower_simple_function() {
        // Parse a simple function definition
        let source = "let <Button text:string /> = <button>{text}</button>";
        let parse_result = parse_str(source, "test.nx");

        assert!(parse_result.tree.is_some());
        let tree = parse_result.tree.unwrap();
        let root = tree.root();

        // Lower to HIR
        let module = lower(root, SourceId::new(0));

        // Should have one function item
        assert_eq!(authored_item_count(&module), 1);

        match &module.items()[0] {
            Item::Function(func) => {
                assert_eq!(func.name.as_str(), "Button");
                assert_eq!(func.params.len(), 1);
                assert_eq!(func.params[0].name.as_str(), "text");
            }
            _ => panic!("Expected Function item"),
        }
    }

    #[test]
    fn test_lower_function_with_multiple_params() {
        let source = "let <Button text:string disabled:boolean /> = <button />";
        let parse_result = parse_str(source, "test.nx");

        let tree = parse_result.tree.unwrap();
        let root = tree.root();
        let module = lower(root, SourceId::new(0));

        assert_eq!(authored_item_count(&module), 1);

        match &module.items()[0] {
            Item::Function(func) => {
                assert_eq!(func.name.as_str(), "Button");
                assert_eq!(func.params.len(), 2);
                assert_eq!(func.params[0].name.as_str(), "text");
                assert_eq!(func.params[1].name.as_str(), "disabled");
            }
            _ => panic!("Expected Function item"),
        }
    }

    #[test]
    fn test_lower_paren_function_with_return_type() {
        let source = "let add(a:int, b:int): int = { a + b }";
        let parse_result = parse_str(source, "test.nx");

        let tree = parse_result.tree.unwrap();
        let root = tree.root();
        let module = lower(root, SourceId::new(0));

        assert_eq!(module.items().len(), 1);

        match &module.items()[0] {
            Item::Function(func) => {
                assert_eq!(func.name.as_str(), "add");
                assert_eq!(func.params.len(), 2);
                assert_eq!(func.params[0].name.as_str(), "a");
                assert_eq!(func.params[1].name.as_str(), "b");

                let ret = func
                    .return_type
                    .as_ref()
                    .expect("Function should capture return type annotation");
                match ret {
                    TypeRef::Name(name) => assert_eq!(name.as_str(), "int"),
                    _ => panic!("Expected simple return type"),
                }
            }
            _ => panic!("Expected Function item"),
        }
    }

    #[test]
    fn test_lower_element_function_with_return_type() {
        let source = r#"let <Button text:string />: Element = <button>{text}</button>"#;
        let parse_result = parse_str(source, "test.nx");

        let tree = parse_result.tree.unwrap();
        let root = tree.root();
        let module = lower(root, SourceId::new(0));

        assert_eq!(authored_item_count(&module), 1);

        match &module.items()[0] {
            Item::Function(func) => {
                assert_eq!(func.name.as_str(), "Button");
                assert_eq!(func.params.len(), 1);

                let ret = func
                    .return_type
                    .as_ref()
                    .expect("Element-style function should retain return type");
                match ret {
                    TypeRef::Name(name) => assert_eq!(name.as_str(), "Element"),
                    _ => panic!("Expected simple return type"),
                }
            }
            _ => panic!("Expected Function item"),
        }
    }

    #[test]
    fn test_lower_content_metadata_across_function_record_and_component_surfaces() {
        let source = r#"
            type Note = { title:string content body:string }
            let Wrap(title:string, content body:Element) = <section>{body}</section>
            component <Panel title:string content body:Element emits { Submitted { content payload:string } } /> = {
                state { content current:Element }
                <section>{body}</section>
            }
        "#;
        let parse_result = parse_str(source, "content-metadata.nx");
        let tree = parse_result
            .tree
            .expect("Should parse content metadata source");
        let module = lower(tree.root(), SourceId::new(0));

        let record = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Record(record) if record.name.as_str() == "Note" => Some(record),
                _ => None,
            })
            .expect("Expected record definition");
        assert_eq!(
            record.content_property().map(|field| field.name.as_str()),
            Some("body")
        );

        let function = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Function(function) if function.name.as_str() == "Wrap" => Some(function),
                _ => None,
            })
            .expect("Expected function definition");
        assert_eq!(
            function.content_param().map(|param| param.name.as_str()),
            Some("body")
        );

        let component = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Component(component) if component.name.as_str() == "Panel" => Some(component),
                _ => None,
            })
            .expect("Expected component definition");
        assert_eq!(
            component.content_prop().map(|field| field.name.as_str()),
            Some("body")
        );
        assert_eq!(
            component
                .state
                .iter()
                .find(|field| field.is_content)
                .map(|field| field.name.as_str()),
            Some("current")
        );

        let emitted_action = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Record(record) if record.name.as_str() == "Panel.Submitted" => Some(record),
                _ => None,
            })
            .expect("Expected inline emitted action record");
        assert_eq!(
            emitted_action
                .content_property()
                .map(|field| field.name.as_str()),
            Some("payload")
        );
    }

    #[test]
    fn test_lower_duplicate_content_property_in_single_record_diagnostic() {
        let source = r#"
            type Foo = {
              content title:string
              content body:string
            }
        "#;
        let parse_result = parse_str(source, "duplicate-record-content.nx");
        let tree = parse_result
            .tree
            .expect("Should parse duplicate record content source");
        let module = lower(tree.root(), SourceId::new(0));

        let messages: Vec<_> = module
            .diagnostics()
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect();

        assert!(
            messages
                .iter()
                .any(|message| message.contains("Only one content property is allowed")),
            "Expected duplicate content property diagnostic, got {:?}",
            messages
        );
    }

    #[test]
    fn test_lower_type_alias_and_union() {
        let source = r#"
            type UserId = string
            type Direction = north | south | east | west
        "#;
        let parse_result = parse_str(source, "types.nx");
        let tree = parse_result.tree.expect("Should parse enum/type defs");
        let root = tree.root();
        let module = lower(root, SourceId::new(0));

        assert_eq!(module.items().len(), 2);

        match &module.items()[0] {
            Item::TypeAlias(alias) => {
                assert_eq!(alias.name.as_str(), "UserId");
            }
            other => panic!("Expected type alias, got {:?}", other),
        }

        match &module.items()[1] {
            Item::Union(union_def) => {
                assert_eq!(union_def.name.as_str(), "Direction");
                assert!(
                    union_def.is_constant_union(),
                    "an enum lowers to a constant union"
                );
                let names: Vec<_> = union_def
                    .cases
                    .iter()
                    .map(|case| case.name.as_str())
                    .collect();
                assert!(names.contains(&"north"));
                assert!(names.contains(&"west"));
            }
            other => panic!("Expected union definition, got {:?}", other),
        }
    }

    #[test]
    fn test_lower_function_reference_type() {
        let source = r#"
            type Any = <function ... />: object*
            type Maybe = <function ... />: string?
            type Many = (<function ... />: string)+
            type Higher = <function Fn:<function ... />: Args />: <function ... />: string
            type Mixed = <function Item:string ... />: string
        "#;
        let parse_result = parse_str(source, "types.nx");
        let tree = parse_result.tree.expect("Should parse");
        let module = lower(tree.root(), SourceId::new(0));
        let alias = |name: &str| {
            module
                .items()
                .iter()
                .find_map(|item| match item {
                    Item::TypeAlias(alias) if alias.name.as_str() == name => Some(alias.ty.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("alias {name} should lower"))
        };

        assert_eq!(
            alias("Any"),
            TypeRef::any_function(TypeRef::zero_or_more(TypeRef::name("object")))
        );
        assert_eq!(
            alias("Maybe"),
            TypeRef::any_function(TypeRef::optional(TypeRef::name("string")))
        );
        assert_eq!(
            alias("Many"),
            TypeRef::one_or_more(TypeRef::any_function(TypeRef::name("string")))
        );
        assert_eq!(
            alias("Higher"),
            TypeRef::function(
                vec![FunctionParam::new(
                    "Fn",
                    TypeRef::any_function(TypeRef::name("Args"))
                )],
                TypeRef::any_function(TypeRef::name("string")),
            )
        );
        // Validation reports the mix; lowering keeps the type a function reference type.
        assert_eq!(
            alias("Mixed"),
            TypeRef::any_function(TypeRef::name("string"))
        );
        for (name, spelled) in [
            ("Any", "<function ... />: object*"),
            ("Maybe", "<function ... />: string?"),
            ("Many", "(<function ... />: string)+"),
            (
                "Higher",
                "<function Fn:<function ... />: Args />: <function ... />: string",
            ),
        ] {
            assert_eq!(crate::ast::spell_type_ref(&alias(name)), spelled);
        }
    }

    #[test]
    fn test_lower_function_type_alias_under_a_suffix() {
        let source = r#"
            type Contact = { name:string }
            type T = (<function Item:Contact Index:int />: DrawnNode)?
            type Wrap = <function content Children:object+ />: string?
            type Names = (string)+
        "#;
        let parse_result = parse_str(source, "types.nx");
        assert!(parse_result.is_ok(), "{:?}", parse_result.errors);
        let tree = parse_result
            .tree
            .expect("Should parse function type aliases");
        let module = lower(tree.root(), SourceId::new(0));

        let alias = |name: &str| {
            module
                .items()
                .iter()
                .find_map(|item| match item {
                    Item::TypeAlias(alias) if alias.name.as_str() == name => Some(alias.ty.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("alias {name} should lower"))
        };

        assert_eq!(
            alias("T"),
            TypeRef::optional(TypeRef::function(
                vec![
                    FunctionParam::new("Item", TypeRef::name("Contact")),
                    FunctionParam::new("Index", TypeRef::name("int")),
                ],
                TypeRef::name("DrawnNode"),
            )),
            "the suffix after `)` wraps the function type"
        );
        assert_eq!(
            alias("Wrap"),
            TypeRef::function(
                vec![FunctionParam::content(
                    "Children",
                    TypeRef::one_or_more(TypeRef::name("object")),
                )],
                TypeRef::optional(TypeRef::name("string")),
            ),
            "the suffix after the result binds to the result"
        );
        assert_eq!(
            alias("Names"),
            TypeRef::one_or_more(TypeRef::name("string"))
        );
    }

    #[test]
    fn test_lower_union_definition() {
        let source = r#"
            abstract type EventBase = { source:string = "ui" }
            export type UiEvent extends EventBase =
              | clicked {
                  x:int
                  y:int
                  retryable:boolean = true
                }
              | closed
        "#;
        let parse_result = parse_str(source, "union-hir.nx");
        assert!(
            parse_result.is_ok(),
            "Union source should parse: {:?}",
            parse_result.errors
        );
        let tree = parse_result.tree.expect("Should parse union source");
        let module = lower(tree.root(), SourceId::new(0));

        let union = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Union(union) => Some(union),
                _ => None,
            })
            .expect("Expected union item");

        assert_eq!(union.name.as_str(), "UiEvent");
        assert_eq!(union.visibility, Visibility::Export);
        assert_eq!(
            union.base.as_ref().map(|name| name.as_str()),
            Some("EventBase")
        );
        assert_eq!(union.cases.len(), 2);
        assert_eq!(union.cases[0].name.as_str(), "clicked");
        assert_eq!(union.cases[0].fields.len(), 3);
        assert_eq!(union.cases[0].fields[0].name.as_str(), "x");
        assert!(
            union.cases[0].fields[2].default.is_some(),
            "Case field default should be preserved"
        );
        assert_eq!(union.cases[1].name.as_str(), "closed");
        assert!(union.cases[1].is_fieldless());
    }

    #[test]
    fn test_prepared_union_binds_only_union_name_in_type_namespace() {
        let source = "export type LoadState = idle | failed { message:string }";
        let parse_result = parse_str(source, "union-binding.nx");
        assert!(parse_result.is_ok(), "Union source should parse");
        let tree = parse_result.tree.expect("Should parse union source");
        let module = lower(tree.root(), SourceId::new(0));
        let prepared = PreparedModule::standalone("union-binding.nx", module);
        let union_name = Name::new("LoadState");
        let case_name = Name::new("LoadState.idle");

        let binding = prepared
            .resolve_binding(PreparedNamespace::Type, &union_name)
            .expect("Union name should bind in type namespace");
        assert_eq!(binding.kind, PreparedItemKind::Union);
        assert!(
            prepared
                .resolve_binding(PreparedNamespace::Element, &union_name)
                .is_none(),
            "Union name should not bind as an element constructor"
        );
        assert!(
            prepared
                .resolve_binding(PreparedNamespace::Type, &case_name)
                .is_none(),
            "Cases should not be exposed as top-level type bindings"
        );
        assert!(
            prepared
                .resolve_binding(PreparedNamespace::Element, &case_name)
                .is_none(),
            "Cases should not be exposed as top-level element bindings"
        );
    }

    #[test]
    fn test_validate_union_base_must_be_abstract_record() {
        let source = r#"
            type Concrete = { source:string }
            type BadUnion extends Concrete = | failed { message:string }
        "#;
        let parse_result = parse_str(source, "bad-union-base.nx");
        assert!(parse_result.is_ok(), "Union source should parse");
        let tree = parse_result.tree.expect("Should parse union source");
        let module = lower(tree.root(), SourceId::new(0));
        let messages = prepared_union_validation_messages(&module);

        assert!(
            messages
                .iter()
                .any(|message| message.contains("only abstract records may be extended")),
            "Expected invalid union base diagnostic, got {:?}",
            messages
        );
    }

    #[test]
    fn test_validate_union_base_cannot_be_union() {
        let source = r#"
            type LoadState = | idle
            type MoreLoadState extends LoadState = | failed { message:string }
        "#;
        let parse_result = parse_str(source, "union-extends-union.nx");
        assert!(parse_result.is_ok(), "Union source should parse");
        let tree = parse_result.tree.expect("Should parse union source");
        let module = lower(tree.root(), SourceId::new(0));
        let messages = prepared_union_validation_messages(&module);

        assert!(
            messages
                .iter()
                .any(|message| message.contains("does not resolve to an abstract record")),
            "Expected union-base diagnostic, got {:?}",
            messages
        );
    }

    #[test]
    fn test_validate_union_rejects_inherited_case_field_collision() {
        let source = r#"
            abstract type EventBase = { source:string }
            type UiEvent extends EventBase = | clicked { source:string x:int }
        "#;
        let parse_result = parse_str(source, "union-inherited-collision.nx");
        assert!(parse_result.is_ok(), "Union source should parse");
        let tree = parse_result.tree.expect("Should parse union source");
        let module = lower(tree.root(), SourceId::new(0));
        let messages = prepared_union_validation_messages(&module);

        assert!(
            messages
                .iter()
                .any(|message| message.contains("redeclares inherited field 'source'")),
            "Expected inherited-field collision diagnostic, got {:?}",
            messages
        );
    }

    #[test]
    fn test_validate_union_inherited_content_field_collision_reports_once() {
        let source = r#"
            abstract type EventBase = { content body:string }
            type UiEvent extends EventBase = | clicked { content body:string }
        "#;
        let parse_result = parse_str(source, "union-inherited-content-collision.nx");
        assert!(parse_result.is_ok(), "Union source should parse");
        let tree = parse_result.tree.expect("Should parse union source");
        let module = lower(tree.root(), SourceId::new(0));
        let messages = prepared_union_validation_messages(&module);

        let inherited_field_count = messages
            .iter()
            .filter(|message| message.contains("redeclares inherited field 'body'"))
            .count();
        let content_property_count = messages
            .iter()
            .filter(|message| message.contains("already the content property"))
            .count();

        assert_eq!(
            inherited_field_count, 1,
            "Expected one inherited-field diagnostic, got {:?}",
            messages
        );
        assert_eq!(
            content_property_count, 0,
            "Inherited content field collision should not also report a content-property diagnostic, got {:?}",
            messages
        );
    }

    #[test]
    fn test_validate_union_rejects_duplicate_case_content_fields() {
        let source = r#"
            type LoadState = | failed {
              content message:string
              content details:string
            }
        "#;
        let parse_result = parse_str(source, "union-content-collision.nx");
        assert!(parse_result.is_ok(), "Union source should parse");
        let tree = parse_result.tree.expect("Should parse union source");
        let module = lower(tree.root(), SourceId::new(0));
        let messages = prepared_union_validation_messages(&module);

        assert!(
            messages
                .iter()
                .any(|message| message.contains("already the content property")),
            "Expected content-field collision diagnostic, got {:?}",
            messages
        );
    }

    #[test]
    fn test_lower_record_definition() {
        let source = r#"
            type User = {
              name: string
              age: int = 0
            }
        "#;
        let parse_result = parse_str(source, "record.nx");
        let tree = parse_result.tree.expect("Should parse record");
        let root = tree.root();
        let module = lower(root, SourceId::new(0));

        let record = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Record(def) => Some(def),
                _ => None,
            })
            .expect("Should lower record definition");

        assert_eq!(record.name.as_str(), "User");
        assert_eq!(record.kind, RecordKind::Plain);
        assert_eq!(record.properties.len(), 2);
        let defaults = record
            .properties
            .iter()
            .filter(|f| f.default.is_some())
            .count();
        assert_eq!(defaults, 1, "One field should carry a default value");
    }

    #[test]
    fn test_lower_record_inheritance_metadata() {
        let source = r#"
            abstract type Entity = {
              id: int
            }

            abstract type UserBase extends Entity = {
              name: string
            }

            type User extends UserBase = {
              email: string?
            }
        "#;
        let parse_result = parse_str(source, "record-inheritance.nx");
        let tree = parse_result.tree.expect("Should parse record inheritance");
        let module = lower(tree.root(), SourceId::new(0));

        let records: Vec<_> = module
            .items()
            .iter()
            .filter_map(|item| match item {
                Item::Record(def) if def.update_target().is_none() => Some(def),
                _ => None,
            })
            .collect();

        assert_eq!(records.len(), 3);
        assert_eq!(records[0].name.as_str(), "Entity");
        assert!(records[0].is_abstract);
        assert!(records[0].base.is_none());

        assert_eq!(records[1].name.as_str(), "UserBase");
        assert!(records[1].is_abstract);
        assert_eq!(
            records[1].base.as_ref().map(|name| name.as_str()),
            Some("Entity")
        );

        assert_eq!(records[2].name.as_str(), "User");
        assert!(!records[2].is_abstract);
        assert_eq!(
            records[2].base.as_ref().map(|name| name.as_str()),
            Some("UserBase")
        );
    }

    #[test]
    fn test_lower_action_inheritance_metadata() {
        let source = r#"
            abstract action InputAction = {
              source: string
            }

            abstract action SearchAction extends InputAction = {
              query: string
            }

            action SearchSubmitted extends SearchAction = {
              submittedAt: string
            }
        "#;
        let parse_result = parse_str(source, "action-inheritance.nx");
        let tree = parse_result.tree.expect("Should parse action inheritance");
        let module = lower(tree.root(), SourceId::new(0));

        let actions: Vec<_> = module
            .items()
            .iter()
            .filter_map(|item| match item {
                Item::Record(def) if def.kind == RecordKind::Action => Some(def),
                _ => None,
            })
            .collect();

        assert_eq!(actions.len(), 3);
        assert_eq!(actions[0].name.as_str(), "InputAction");
        assert!(actions[0].is_abstract);
        assert!(actions[0].base.is_none());

        assert_eq!(actions[1].name.as_str(), "SearchAction");
        assert!(actions[1].is_abstract);
        assert_eq!(
            actions[1].base.as_ref().map(|name| name.as_str()),
            Some("InputAction")
        );

        assert_eq!(actions[2].name.as_str(), "SearchSubmitted");
        assert!(!actions[2].is_abstract);
        assert_eq!(
            actions[2].base.as_ref().map(|name| name.as_str()),
            Some("SearchAction")
        );
    }

    #[test]
    fn test_lower_action_inheritance_ancestry() {
        let source = r#"
            abstract action InputAction = {
              source: string
            }

            type InputActionBase = InputAction

            abstract action SearchAction extends InputActionBase = {
              query: string
            }

            action SearchSubmitted extends SearchAction = {
              submittedAt: string
            }
        "#;
        let parse_result = parse_str(source, "action-ancestry.nx");
        let tree = parse_result.tree.expect("Should parse action inheritance");
        let module = lower(tree.root(), SourceId::new(0));
        let prepared = PreparedModule::standalone("action-ancestry.nx", module.clone());

        let action = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Record(def) if def.name.as_str() == "SearchSubmitted" => Some(def),
                _ => None,
            })
            .expect("Should lower SearchSubmitted action");

        let shape = effective_record_shape(&prepared, action).expect("Action shape should resolve");
        let ancestors: Vec<_> = shape
            .ancestors
            .iter()
            .map(|ancestor| ancestor.name.as_str())
            .collect();
        assert_eq!(ancestors, vec!["SearchAction", "InputAction"]);
    }

    #[test]
    fn test_lower_record_inheritance_validation_diagnostics() {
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

            abstract type DuplicateBase = {
              name: string
            }

            type DuplicateUser extends DuplicateBase = {
              name: string
            }
        "#;
        let parse_result = parse_str(source, "record-inheritance-errors.nx");
        let tree = parse_result
            .tree
            .expect("Should parse record inheritance error source");
        let module = lower(tree.root(), SourceId::new(0));

        assert!(
            module.diagnostics().is_empty(),
            "Raw lowering should defer record-inheritance diagnostics to prepared validation"
        );
        let messages = prepared_record_validation_messages(&module);

        assert!(
            messages
                .iter()
                .any(|message| message.contains("only abstract records may be extended")),
            "Expected concrete-base diagnostic, got {:?}",
            messages
        );
        assert!(
            messages
                .iter()
                .any(|message| message.contains("redeclares inherited field 'name'")),
            "Expected duplicate inherited field diagnostic, got {:?}",
            messages
        );
    }

    #[test]
    fn test_lower_action_inheritance_validation_diagnostics() {
        let source = r#"
            abstract action InputAction = {
              source: string
            }

            action DuplicateAction extends InputAction = {
              source: string
            }

            action ConcreteBase = {
              query: string
            }

            action DerivedAction extends ConcreteBase = {
              submittedAt: string
            }
        "#;
        let parse_result = parse_str(source, "action-inheritance-errors.nx");
        let tree = parse_result
            .tree
            .expect("Should parse action inheritance error source");
        let module = lower(tree.root(), SourceId::new(0));

        assert!(
            module.diagnostics().is_empty(),
            "Raw lowering should defer action-inheritance diagnostics to prepared validation"
        );
        let messages = prepared_record_validation_messages(&module);

        assert!(
            messages
                .iter()
                .any(|message| message.contains("only abstract actions may be extended")),
            "Expected concrete-base diagnostic, got {:?}",
            messages
        );
        assert!(
            messages
                .iter()
                .any(|message| message.contains("redeclares inherited field 'source'")),
            "Expected duplicate inherited field diagnostic, got {:?}",
            messages
        );
    }

    #[test]
    fn test_lower_action_inheritance_rejects_mixed_kinds() {
        let source = r#"
            abstract type EventBase = {
              source: string
            }

            abstract action ActionBase = {
              query: string
            }

            action ActionDerived extends EventBase = {
              value: string
            }

            type RecordDerived extends ActionBase = {
              extra: string
            }
        "#;
        let parse_result = parse_str(source, "action-kind-mismatch.nx");
        let tree = parse_result
            .tree
            .expect("Should parse action inheritance kind mismatch");
        let module = lower(tree.root(), SourceId::new(0));

        assert!(
            module.diagnostics().is_empty(),
            "Raw lowering should defer action kind mismatch diagnostics to prepared validation"
        );
        let messages = prepared_record_validation_messages(&module);

        assert!(
            messages
                .iter()
                .any(|message| message.contains("actions cannot be used as base records")),
            "Expected record/action mismatch diagnostic, got {:?}",
            messages
        );
        assert!(
            messages
                .iter()
                .any(|message| message.contains("records cannot be used as base actions")),
            "Expected action/record mismatch diagnostic, got {:?}",
            messages
        );
    }

    #[test]
    fn test_lower_record_inheritance_duplicate_content_property_diagnostic() {
        let source = r#"
            abstract type Base = {
              content body:string
            }

            type Card extends Base = {
              content footer:string
            }
        "#;
        let parse_result = parse_str(source, "record-content-conflict.nx");
        let tree = parse_result
            .tree
            .expect("Should parse content inheritance conflict");
        let module = lower(tree.root(), SourceId::new(0));

        assert!(
            module.diagnostics().is_empty(),
            "Raw lowering should defer record-inheritance diagnostics to prepared validation"
        );
        let messages = prepared_record_validation_messages(&module);

        assert!(
            messages
                .iter()
                .any(|message| message.contains("already inherits content property")),
            "Expected duplicate content property diagnostic, got {:?}",
            messages
        );
    }

    #[test]
    fn test_lower_record_inheritance_cycle_diagnostic() {
        let source = r#"
            abstract type Entity extends UserBase = {
              id: int
            }

            abstract type UserBase extends Entity = {
              name: string
            }
        "#;
        let parse_result = parse_str(source, "record-cycle.nx");
        let tree = parse_result
            .tree
            .expect("Should parse record inheritance cycle");
        let module = lower(tree.root(), SourceId::new(0));

        assert!(
            module.diagnostics().is_empty(),
            "Raw lowering should defer record-inheritance diagnostics to prepared validation"
        );
        let messages = prepared_record_validation_messages(&module);

        assert!(
            messages
                .iter()
                .any(|message| message.contains("Record inheritance cycle detected")),
            "Expected inheritance cycle diagnostic, got {:?}",
            messages
        );
    }

    #[test]
    fn test_lower_action_inheritance_cycle_diagnostic() {
        let source = r#"
            abstract action InputAction extends SearchAction = {
              source: string
            }

            abstract action SearchAction extends InputAction = {
              query: string
            }
        "#;
        let parse_result = parse_str(source, "action-cycle.nx");
        let tree = parse_result
            .tree
            .expect("Should parse action inheritance cycle");
        let module = lower(tree.root(), SourceId::new(0));

        assert!(
            module.diagnostics().is_empty(),
            "Raw lowering should defer action cycle diagnostics to prepared validation"
        );
        let messages = prepared_record_validation_messages(&module);

        assert!(
            messages
                .iter()
                .any(|message| message.contains("inheritance cycle detected")),
            "Expected inheritance cycle diagnostic, got {:?}",
            messages
        );
    }

    #[test]
    fn test_lower_record_inheritance_reports_invalid_mid_chain_base_once() {
        let source = r#"
            abstract type BrokenBase extends MissingBase = {
              id: int
            }

            type User extends BrokenBase = {
              name: string
            }

            type Admin extends BrokenBase = {
              level: int
            }
        "#;
        let parse_result = parse_str(source, "record-mid-chain-invalid-base.nx");
        let tree = parse_result
            .tree
            .expect("Should parse record inheritance error source");
        let module = lower(tree.root(), SourceId::new(0));

        assert!(
            module.diagnostics().is_empty(),
            "Raw lowering should defer record-inheritance diagnostics to prepared validation"
        );
        let messages = prepared_record_validation_messages(&module);
        let missing_base_messages = messages
            .iter()
            .filter(|message| message.contains("BrokenBase") && message.contains("MissingBase"))
            .count();

        assert_eq!(
            missing_base_messages, 1,
            "Expected invalid mid-chain base to be reported once, got {:?}",
            messages
        );
    }

    #[test]
    fn test_lower_action_definition_as_action_record() {
        let source = r#"
            action SaveRequested = {
              value: string
            }
        "#;
        let parse_result = parse_str(source, "action.nx");
        let tree = parse_result.tree.expect("Should parse action");
        let root = tree.root();
        let module = lower(root, SourceId::new(0));

        let action = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Record(def) => Some(def),
                _ => None,
            })
            .expect("Should lower action definition");

        assert_eq!(action.name.as_str(), "SaveRequested");
        assert_eq!(action.kind, RecordKind::Action);
        assert!(action.is_action());
        assert_eq!(action.properties.len(), 1);
    }

    #[test]
    fn test_lower_record_field_occurrence_types() {
        let source = r#"
            type User = {
              tags: string+
              age: int?
              aliases: string*
              nick?: string
              phones?: string+
            }
        "#;
        let parse_result = parse_str(source, "record-types.nx");
        let tree = parse_result.tree.expect("Should parse record");
        let root = tree.root();

        let module = lower(root, SourceId::new(0));
        let record = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Record(def) => Some(def),
                _ => None,
            })
            .expect("Should lower record definition");

        let field = |name: &str| {
            record
                .properties
                .iter()
                .find(|field| field.name.as_str() == name)
                .unwrap_or_else(|| panic!("Expected {name} field"))
        };
        assert_eq!(
            field("tags").ty,
            TypeRef::one_or_more(TypeRef::name("string"))
        );
        assert!(!field("tags").optional);
        assert_eq!(field("age").ty, TypeRef::optional(TypeRef::name("int")));
        assert_eq!(
            field("aliases").ty,
            TypeRef::zero_or_more(TypeRef::name("string"))
        );
        // The `?` on the name is the field's mark, not part of its type.
        assert_eq!(field("nick").ty, TypeRef::name("string"));
        assert!(field("nick").optional);
        assert_eq!(
            field("phones").ty,
            TypeRef::one_or_more(TypeRef::name("string"))
        );
        assert!(field("phones").optional);
    }

    #[test]
    fn test_lower_optional_mark_on_every_declaration_site() {
        let module = lower_source(
            r#"
            component <Card title:string subtitle?:string /> = { state { note?:string } <Label text={title} /> }
            let <Row gap:float64 = 0.0 content child?:Element /> = { child }
            let f(a:int, b?:int) = { a }
            type Render = <function Item:Person Index?:int />: string
            type Shape = circle { r:int } | tagged { label?:string }
            "#,
            "optional.nx",
        );
        let component = match module.find_item("Card") {
            Some(Item::Component(component)) => component,
            other => panic!("Expected component, got {:?}", other),
        };
        assert_eq!(
            component
                .props
                .iter()
                .map(|p| p.optional)
                .collect::<Vec<_>>(),
            vec![false, true]
        );
        assert!(component.state[0].optional);
        let row = match module.find_item("Row") {
            Some(Item::Function(function)) => function,
            other => panic!("Expected function, got {:?}", other),
        };
        assert!(!row.params[0].optional);
        assert!(row.params[1].optional && row.params[1].is_content);
        let f = match module.find_item("f") {
            Some(Item::Function(function)) => function,
            other => panic!("Expected function, got {:?}", other),
        };
        assert_eq!(
            f.params.iter().map(|p| p.optional).collect::<Vec<_>>(),
            vec![false, true]
        );
        let render = match module.find_item("Render") {
            Some(Item::TypeAlias(alias)) => alias,
            other => panic!("Expected alias, got {:?}", other),
        };
        match &render.ty {
            TypeRef::Function { params, .. } => {
                assert!(!params[0].optional);
                assert!(params[1].optional);
            }
            other => panic!("Expected function type, got {:?}", other),
        }
        let shape = match module.find_item("Shape") {
            Some(Item::Union(union)) => union,
            other => panic!("Expected union, got {:?}", other),
        };
        assert!(!shape.cases[0].fields[0].optional);
        assert!(shape.cases[1].fields[0].optional);
    }

    #[test]
    fn test_lower_presence_operators() {
        let module = lower_source(
            r#"
            let name(b:Book) = { b.author?.name }
            let has(b:Book) = { b.author? }
            let sub(b:Book) = { b.subtitle ?? "none" }
            let tag(s:State) = { if s is { {} => "none" else => "some" } }
            "#,
            "presence.nx",
        );
        let body = |name: &str| match module.find_item(name) {
            Some(Item::Function(function)) => module.expr(function.body).clone(),
            other => panic!("Expected function, got {:?}", other),
        };
        match body("name") {
            Expr::OptionalMember { base, member, .. } => {
                assert_eq!(member.as_str(), "name");
                assert!(matches!(module.expr(base), Expr::Member { .. }));
            }
            other => panic!("Expected OptionalMember, got {:?}", other),
        }
        match body("has") {
            Expr::Exists { operand, .. } => {
                assert!(matches!(module.expr(operand), Expr::Member { .. }));
            }
            other => panic!("Expected Exists, got {:?}", other),
        }
        match body("sub") {
            Expr::Coalesce { left, right, .. } => {
                assert!(matches!(module.expr(left), Expr::Member { .. }));
                assert!(matches!(
                    module.expr(right),
                    Expr::Literal(Literal::String(_))
                ));
            }
            other => panic!("Expected Coalesce, got {:?}", other),
        }
        match body("tag") {
            Expr::Match { arms, .. } => match module.expr(arms[0].patterns[0]) {
                Expr::Array { elements, .. } => assert!(elements.is_empty()),
                other => panic!("Expected the empty value as the pattern, got {:?}", other),
            },
            other => panic!("Expected Match, got {:?}", other),
        }
    }

    #[test]
    fn test_lower_action_literal_expression() {
        let source = r#"
            action SaveRequested = { value: string = "ready" }
            let build(): SaveRequested = { <SaveRequested /> }
        "#;
        let parse_result = parse_str(source, "action-literal.nx");
        let tree = parse_result.tree.expect("Should parse action literal");
        let root = tree.root();
        let module = lower(root, SourceId::new(0));

        let action = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Record(def) if def.name.as_str() == "SaveRequested" => Some(def),
                _ => None,
            })
            .expect("Should lower action definition");
        assert_eq!(action.kind, RecordKind::Action);

        let build = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Function(func) if func.name.as_str() == "build" => Some(func),
                _ => None,
            })
            .expect("Should lower build function");

        let Expr::RecordLiteral { record, .. } = module.expr(build.body) else {
            panic!("Expected action constructor to lower as record literal");
        };
        assert_eq!(record.as_str(), "SaveRequested");
    }

    #[test]
    fn test_lower_inline_emit_action_inheritance_metadata() {
        let source = r#"
            abstract action InputAction = {
              source: string
            }

            type InputActionBase = InputAction

            component <SearchBox emits { ValueChanged extends InputActionBase { value: string } } /> = {
              <TextInput />
            }
        "#;
        let parse_result = parse_str(source, "inline-action-inheritance.nx");
        let tree = parse_result
            .tree
            .expect("Inline emitted action inheritance should parse");
        let module = lower(tree.root(), SourceId::new(0));

        let inline_action = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Record(record) if record.name.as_str() == "SearchBox.ValueChanged" => {
                    Some(record)
                }
                _ => None,
            })
            .expect("Expected synthesized inline emitted action record");

        assert_eq!(inline_action.kind, RecordKind::Action);
        assert!(!inline_action.is_abstract);
        assert_eq!(
            inline_action.base.as_ref().map(|name| name.as_str()),
            Some("InputActionBase")
        );

        let messages = prepared_record_validation_messages(&module);
        assert!(
            messages.is_empty(),
            "Inline emitted action inheritance should validate, got {:?}",
            messages
        );
    }

    #[test]
    fn test_lower_record_literal_expression() {
        let source = r#"
            type User = { name: string age: int = 30 }
            let make(): User = { <User name="Bob" /> }
        "#;

        let parse_result = parse_str(source, "record-literal.nx");
        let tree = parse_result.tree.expect("Should parse record literal");
        let root = tree.root();
        let module = lower(root, SourceId::new(0));

        let func = match module.find_item("make") {
            Some(Item::Function(f)) => f,
            _ => panic!("expected function item"),
        };

        match module.expr(func.body) {
            Expr::RecordLiteral {
                record, properties, ..
            } => {
                assert_eq!(record.as_str(), "User");
                assert_eq!(properties.len(), 1);
                assert_eq!(properties[0].name.as_str(), "name");
            }
            other => panic!("expected record literal expr, got {:?}", other),
        }
    }

    #[test]
    fn test_lower_union_with_leading_pipe() {
        let source = r#"
            type Orientation = horizontal | vertical
        "#;
        let parse_result = parse_str(source, "enum-lead.nx");
        let tree = parse_result.tree.expect("Should parse enum");
        let root = tree.root();
        let module = lower(root, SourceId::new(0));

        let unions: Vec<_> = module
            .items()
            .iter()
            .filter_map(|item| match item {
                Item::Union(def) => Some(def),
                _ => None,
            })
            .collect();
        assert_eq!(unions.len(), 1);
        let union_def = unions[0];
        assert_eq!(union_def.name.as_str(), "Orientation");
        assert!(union_def.is_constant_union());
        assert_eq!(union_def.cases.len(), 2);
        assert_eq!(union_def.cases[0].name.as_str(), "horizontal");
        assert_eq!(union_def.cases[1].name.as_str(), "vertical");
    }

    #[test]
    fn test_lower_simple_element() {
        let source = "<button />";
        let parse_result = parse_str(source, "test.nx");

        let tree = parse_result.tree.unwrap();
        let root = tree.root();
        let module = lower(root, SourceId::new(0));

        // Should have one function item named 'root' (implicit from top-level element)
        assert_eq!(module.items().len(), 1);

        match &module.items()[0] {
            Item::Function(func) => {
                assert_eq!(func.name.as_str(), "root");
                assert!(func.params.is_empty());

                // The body should be an Element expression
                let body_expr = module.expr(func.body);
                match body_expr {
                    Expr::Element { element, .. } => {
                        let elem = module.element(*element);
                        assert_eq!(elem.tag.as_str(), "button");
                        assert_eq!(elem.properties.len(), 0);
                        assert_eq!(elem.content.len(), 0);
                    }
                    _ => panic!("Expected Element expression as body"),
                }
            }
            _ => panic!("Expected Function item for implicit root"),
        }
    }

    #[test]
    fn test_lower_embed_interpolation_inside_text_element() {
        let source = r#"
            <Root>
              <markdown:text>@{user}</markdown:text>
            </Root>
        "#;
        let parse_result = parse_str(source, "text.nx");
        let tree = parse_result.tree.expect("Should parse typed text element");
        let root = tree.root();

        let embed_interp = find_first_kind(&root, SyntaxKind::EMBED_BRACED_EXPRESSION)
            .expect("expected embed brace node");

        let mut ctx = LoweringContext::new(SourceId::new(0));
        let expr_id = ctx.lower_expr(embed_interp);
        let expr = ctx.module.expr(expr_id);

        match expr {
            Expr::Ident(name) => assert_eq!(name.as_str(), "user"),
            other => panic!("Expected identifier from embed brace, got {:?}", other),
        }
    }

    #[test]
    fn test_lower_multi_item_embed_braced_expression_to_array() {
        let source = r#"
            <Root>
              <markdown:text>@{user title}</markdown:text>
            </Root>
        "#;
        let parse_result = parse_str(source, "text-list.nx");
        let tree = parse_result.tree.expect("Should parse typed text element");
        let root = tree.root();

        let embed_braced = find_first_kind(&root, SyntaxKind::EMBED_BRACED_EXPRESSION)
            .expect("expected embed brace node");

        let mut ctx = LoweringContext::new(SourceId::new(0));
        let expr_id = ctx.lower_expr(embed_braced);
        let expr = ctx.module.expr(expr_id);

        match expr {
            Expr::Array { elements, .. } => assert_eq!(elements.len(), 2),
            other => panic!(
                "Expected array from multi-item embed brace, got {:?}",
                other
            ),
        }
    }

    #[test]
    fn test_lower_multi_item_embed_braced_expression_with_elements_to_array() {
        let source = r#"
            <Root>
              <markdown:text>@{<A/> <B/>}</markdown>
            </Root>
        "#;
        let parse_result = parse_str(source, "text-elements.nx");
        assert!(
            parse_result.errors.is_empty(),
            "Expected element-valued embed brace to parse, got {:?}",
            parse_result.errors
        );
        let tree = parse_result.tree.expect("Should parse typed text element");
        let root = tree.root();

        let embed_braced = find_first_kind(&root, SyntaxKind::EMBED_BRACED_EXPRESSION)
            .expect("expected embed brace node");

        let mut ctx = LoweringContext::new(SourceId::new(0));
        let expr_id = ctx.lower_expr(embed_braced);
        let expr = ctx.module.expr(expr_id);

        match expr {
            Expr::Array { elements, .. } => {
                assert_eq!(elements.len(), 2);
                for element in elements {
                    assert!(
                        matches!(ctx.module.expr(*element), Expr::Element { .. }),
                        "Expected embed brace element item, got {:?}",
                        ctx.module.expr(*element)
                    );
                }
            }
            other => panic!(
                "Expected array from element-valued embed brace, got {:?}",
                other
            ),
        }
    }

    #[test]
    fn test_lower_values_braced_expression_preserves_source_arity() {
        let source = r#"
            let single = {item}
            let many = {first second}
        "#;
        let parse_result = parse_str(source, "values-braces.nx");
        let tree = parse_result.tree.expect("Should parse braced values");
        let root = tree.root();

        let mut braced_nodes = Vec::new();
        collect_kinds(
            &root,
            SyntaxKind::VALUES_BRACED_EXPRESSION,
            &mut braced_nodes,
        );
        assert_eq!(
            braced_nodes.len(),
            2,
            "Expected singleton and multi-item brace nodes"
        );

        let mut ctx = LoweringContext::new(SourceId::new(0));
        let single_expr = ctx.lower_expr(braced_nodes[0]);
        let many_expr = ctx.lower_expr(braced_nodes[1]);

        match ctx.module.expr(single_expr) {
            Expr::Ident(name) => assert_eq!(name.as_str(), "item"),
            other => panic!(
                "Expected singleton brace to lower to inner expression, got {:?}",
                other
            ),
        }

        match ctx.module.expr(many_expr) {
            Expr::Array { elements, .. } => assert_eq!(elements.len(), 2),
            other => panic!(
                "Expected multi-item brace to lower to array, got {:?}",
                other
            ),
        }
    }

    #[test]
    fn test_lower_element_with_properties() {
        let source = r#"<button class="btn" disabled="true" />"#;
        let parse_result = parse_str(source, "test.nx");

        let tree = parse_result.tree.unwrap();
        let root = tree.root();
        let module = lower(root, SourceId::new(0));

        assert_eq!(module.items().len(), 1);

        match &module.items()[0] {
            Item::Function(func) => {
                assert_eq!(func.name.as_str(), "root");

                // The body should be an Element expression
                let body_expr = module.expr(func.body);
                match body_expr {
                    Expr::Element { element, .. } => {
                        let elem = module.element(*element);
                        assert_eq!(elem.tag.as_str(), "button");
                        assert_eq!(elem.properties.len(), 2);
                        assert_eq!(elem.properties[0].key.as_str(), "class");
                        assert_eq!(elem.properties[1].key.as_str(), "disabled");
                    }
                    _ => panic!("Expected Element expression as body"),
                }
            }
            _ => panic!("Expected Function item for implicit root"),
        }
    }

    #[test]
    fn test_lower_element_with_simple_property_fragment() {
        let source = r#"<Button if showLabel { label="Save" } />"#;
        let parse_result = parse_str(source, "property-fragment-simple.nx");

        let tree = parse_result.tree.unwrap();
        let root = tree.root();
        let module = lower(root, SourceId::new(0));
        let Item::Function(func) = &module.items()[0] else {
            panic!("Expected Function item for implicit root");
        };
        let Expr::Element { element, .. } = module.expr(func.body) else {
            panic!("Expected Element expression as body");
        };
        let elem = module.element(*element);

        assert_eq!(elem.properties.len(), 0);
        assert_eq!(elem.property_entries.len(), 1);
        let PropertyEntry::If {
            then_entries,
            else_entries,
            ..
        } = &elem.property_entries[0]
        else {
            panic!("Expected simple property-list if fragment");
        };

        assert_eq!(then_entries.len(), 1);
        assert_eq!(else_entries.len(), 0);
        let PropertyEntry::Value(property) = &then_entries[0] else {
            panic!("Expected direct property in then branch");
        };
        assert_eq!(property.key.as_str(), "label");
    }

    #[test]
    fn test_lower_element_with_condition_list_property_fragment() {
        let source = r#"<Badge if { isError => tone="danger" isWarning => tone="warning" else => tone="neutral" } />"#;
        let parse_result = parse_str(source, "property-fragment-condition-list.nx");

        let tree = parse_result.tree.unwrap();
        let root = tree.root();
        let module = lower(root, SourceId::new(0));
        let Item::Function(func) = &module.items()[0] else {
            panic!("Expected Function item for implicit root");
        };
        let Expr::Element { element, .. } = module.expr(func.body) else {
            panic!("Expected Element expression as body");
        };
        let elem = module.element(*element);

        assert_eq!(elem.property_entries.len(), 1);
        let PropertyEntry::ConditionList {
            arms, else_entries, ..
        } = &elem.property_entries[0]
        else {
            panic!("Expected condition-list property fragment");
        };

        assert_eq!(arms.len(), 2);
        assert_eq!(arms[0].entries.len(), 1);
        assert_eq!(arms[1].entries.len(), 1);
        assert_eq!(else_entries.len(), 1);
    }

    #[test]
    fn test_lower_element_with_match_property_fragment() {
        let source = r#"<View if state is { LoadState.failed => message={state.message} else => message="" } />"#;
        let parse_result = parse_str(source, "property-fragment-match.nx");

        let tree = parse_result.tree.unwrap();
        let root = tree.root();
        let module = lower(root, SourceId::new(0));
        let Item::Function(func) = &module.items()[0] else {
            panic!("Expected Function item for implicit root");
        };
        let Expr::Element { element, .. } = module.expr(func.body) else {
            panic!("Expected Element expression as body");
        };
        let elem = module.element(*element);

        assert_eq!(elem.property_entries.len(), 1);
        let PropertyEntry::Match {
            arms, else_entries, ..
        } = &elem.property_entries[0]
        else {
            panic!("Expected match property fragment");
        };

        assert_eq!(arms.len(), 1);
        assert_eq!(arms[0].patterns.len(), 1);
        assert_eq!(arms[0].entries.len(), 1);
        assert_eq!(else_entries.len(), 1);
    }

    #[test]
    fn test_lower_nested_elements() {
        let source = "<div><button /></div>";
        let parse_result = parse_str(source, "test.nx");

        let tree = parse_result.tree.unwrap();
        let root = tree.root();
        let module = lower(root, SourceId::new(0));

        assert_eq!(module.items().len(), 1);

        match &module.items()[0] {
            Item::Function(func) => {
                assert_eq!(func.name.as_str(), "root");

                // The body should be an Element expression
                let body_expr = module.expr(func.body);
                match body_expr {
                    Expr::Element { element, .. } => {
                        let elem = module.element(*element);
                        assert_eq!(elem.tag.as_str(), "div");
                        assert_eq!(elem.content.len(), 1);

                        // Check nested button element
                        match module.expr(elem.content[0]) {
                            Expr::Element { element, .. } => {
                                let child = module.element(*element);
                                assert_eq!(child.tag.as_str(), "button");
                            }
                            other => {
                                panic!("Expected nested element child expression, got {:?}", other)
                            }
                        }
                    }
                    _ => panic!("Expected Element expression as body"),
                }
            }
            _ => panic!("Expected Function item for implicit root"),
        }
    }

    #[test]
    fn test_lower_dynamic_element_content_is_preserved() {
        let source = r#"
            let <Panel flag:boolean items:object /> = <div>
              {<A /> <B />}
              if flag { <Shown /> } else { <Hidden /> }
              for item in items { <Row /> }
            </div>
        "#;
        let parse_result = parse_str(source, "dynamic-content.nx");
        let tree = parse_result.tree.expect("Should parse dynamic content");
        let root = tree.root();
        let module = lower(root, SourceId::new(0));

        let func = match &module.items()[0] {
            Item::Function(func) => func,
            other => panic!("Expected function item, got {:?}", other),
        };

        let body_expr = module.expr(func.body);
        let Expr::Element { element, .. } = body_expr else {
            panic!("Expected element body, got {:?}", body_expr);
        };

        let element = module.element(*element);
        assert_eq!(element.content.len(), 3);

        match module.expr(element.content[0]) {
            Expr::Array { elements, .. } => {
                assert_eq!(elements.len(), 2);
                for child in elements {
                    assert!(
                        matches!(module.expr(*child), Expr::Element { .. }),
                        "Expected element in braced content list, got {:?}",
                        module.expr(*child)
                    );
                }
            }
            other => panic!(
                "Expected braced content list to lower to array, got {:?}",
                other
            ),
        }

        match module.expr(element.content[1]) {
            Expr::If {
                then_branch,
                else_branch,
                ..
            } => {
                assert!(matches!(module.expr(*then_branch), Expr::Element { .. }));
                let else_branch = else_branch.as_ref().expect("Expected else branch");
                assert!(matches!(module.expr(*else_branch), Expr::Element { .. }));
            }
            other => panic!("Expected conditional content expression, got {:?}", other),
        }

        match module.expr(element.content[2]) {
            Expr::For { body, .. } => {
                assert!(matches!(module.expr(*body), Expr::Element { .. }));
            }
            other => panic!("Expected for content expression, got {:?}", other),
        }
    }

    #[test]
    fn test_lower_scalar_braced_content_expression_is_preserved() {
        let source = r#"
            let <Panel count:int /> = <div>{count}</div>
        "#;
        let parse_result = parse_str(source, "scalar-content.nx");
        let tree = parse_result.tree.expect("Should parse scalar content");
        let root = tree.root();
        let module = lower(root, SourceId::new(0));

        let func = match &module.items()[0] {
            Item::Function(func) => func,
            other => panic!("Expected function item, got {:?}", other),
        };

        let body_expr = module.expr(func.body);
        let Expr::Element { element, .. } = body_expr else {
            panic!("Expected element body, got {:?}", body_expr);
        };

        let element = module.element(*element);
        assert_eq!(element.content.len(), 1);

        match module.expr(element.content[0]) {
            Expr::Ident(name) => assert_eq!(name.as_str(), "count"),
            other => panic!(
                "Expected scalar content expression to be preserved, got {:?}",
                other
            ),
        }
    }

    #[test]
    fn test_lower_plain_text_element_content_is_preserved() {
        let source = r#"
            let root() = <Panel>label text<Badge /></Panel>
        "#;
        let parse_result = parse_str(source, "text-content.nx");
        let tree = parse_result
            .tree
            .expect("Should parse regular element text content");
        let module = lower(tree.root(), SourceId::new(0));

        let func = match &module.items()[0] {
            Item::Function(func) => func,
            other => panic!("Expected function item, got {:?}", other),
        };

        let body_expr = module.expr(func.body);
        let Expr::Element { element, .. } = body_expr else {
            panic!("Expected element body, got {:?}", body_expr);
        };

        let element = module.element(*element);
        assert_eq!(element.content.len(), 2);

        match module.expr(element.content[0]) {
            Expr::Literal(Literal::String(value)) => {
                assert_eq!(value.as_str(), "label text");
            }
            other => panic!(
                "Expected text content to lower to string literal, got {:?}",
                other
            ),
        }

        assert!(
            matches!(module.expr(element.content[1]), Expr::Element { .. }),
            "Expected nested element content item, got {:?}",
            module.expr(element.content[1])
        );
    }

    #[test]
    fn test_lower_function_body_element_expression() {
        use crate::ast::Expr;

        let source = "let <Button text:string /> = <button />";
        let parse_result = parse_str(source, "test.nx");

        let tree = parse_result.tree.unwrap();
        let root = tree.root();
        let module = lower(root, SourceId::new(0));

        match &module.items()[0] {
            Item::Function(func) => {
                let body_expr = module.expr(func.body);
                match body_expr {
                    Expr::Element { element, .. } => {
                        let element_ref = module.element(*element);
                        assert_eq!(element_ref.tag.as_str(), "button");
                    }
                    _ => panic!("Expected element expression in function body"),
                }
            }
            _ => panic!("Expected Function item"),
        }
    }

    #[test]
    fn test_string_addition_lowers_to_add() {
        // Whether a `+` concatenates is the type checker's decision, not lowering's: every `+` is
        // `Add` here, string operands or not.
        let source = r#"let <concat a:string b:string /> = { a + b }"#;
        let parse_result = parse_str(source, "test.nx");
        assert!(
            parse_result.errors.is_empty(),
            "parse errors: {:?}",
            parse_result.errors
        );
        let tree = parse_result.tree.unwrap();
        let root = tree.root();
        let module = lower(root, SourceId::new(0));

        assert_eq!(authored_item_count(&module), 1);
        let func = match &module.items()[0] {
            Item::Function(f) => f,
            _ => panic!("expected function item"),
        };

        let assert_add = |expr_id: ExprId| match module.expr(expr_id) {
            Expr::BinaryOp { op, .. } => assert_eq!(*op, BinOp::Add),
            Expr::Block {
                expr: Some(final_expr),
                ..
            } => match module.expr(*final_expr) {
                Expr::BinaryOp { op, .. } => assert_eq!(*op, BinOp::Add),
                other => panic!("expected binary op in block, found {:?}", other),
            },
            other => panic!("expected binary op, found {:?}", other),
        };

        assert_add(func.body);
    }

    #[test]
    fn test_lower_for_loop_simple() {
        let source = "let <ForSimple items:object /> = {for item in items { item * 2 }}";
        let parse_result = parse_str(source, "test.nx");

        assert!(
            parse_result.errors.is_empty(),
            "parse errors: {:?}",
            parse_result.errors
        );

        let tree = parse_result.tree.unwrap();
        let root = tree.root();
        let module = lower(root, SourceId::new(0));

        // Should have one function item
        assert_eq!(authored_item_count(&module), 1);

        match &module.items()[0] {
            Item::Function(func) => {
                assert_eq!(func.name.as_str(), "ForSimple");

                // Function body should be a block containing a for loop
                let body_expr = module.expr(func.body);

                // Navigate through potential block wrapper
                let for_expr = match body_expr {
                    Expr::For { .. } => body_expr,
                    Expr::Block { expr: Some(e), .. } => module.expr(*e),
                    other => panic!("Expected For or Block expression, got {:?}", other),
                };

                // Verify it's a for loop
                match for_expr {
                    Expr::For {
                        item,
                        index,
                        iterable,
                        body,
                        ..
                    } => {
                        assert_eq!(item.as_str(), "item");
                        assert!(index.is_none());

                        // Verify iterable is an identifier
                        match module.expr(*iterable) {
                            Expr::Ident(name) => assert_eq!(name.as_str(), "items"),
                            other => panic!("Expected Ident for iterable, got {:?}", other),
                        }

                        // Verify body is a binary operation
                        match module.expr(*body) {
                            Expr::BinaryOp { op, .. } => assert_eq!(*op, BinOp::Mul),
                            other => panic!("Expected BinaryOp for body, got {:?}", other),
                        }
                    }
                    other => panic!("Expected For expression, got {:?}", other),
                }
            }
            _ => panic!("Expected Function item"),
        }
    }

    #[test]
    fn test_lower_for_loop_with_index() {
        let source =
            "let <ForWithIndex items:object /> = {for item, index in items { item + index }}";
        let parse_result = parse_str(source, "test.nx");

        assert!(
            parse_result.errors.is_empty(),
            "parse errors: {:?}",
            parse_result.errors
        );

        let tree = parse_result.tree.unwrap();
        let root = tree.root();
        let module = lower(root, SourceId::new(0));

        assert_eq!(authored_item_count(&module), 1);

        match &module.items()[0] {
            Item::Function(func) => {
                let body_expr = module.expr(func.body);

                let for_expr = match body_expr {
                    Expr::For { .. } => body_expr,
                    Expr::Block { expr: Some(e), .. } => module.expr(*e),
                    other => panic!("Expected For or Block expression, got {:?}", other),
                };

                match for_expr {
                    Expr::For { item, index, .. } => {
                        assert_eq!(item.as_str(), "item");
                        assert!(index.is_some());
                        assert_eq!(index.as_ref().unwrap().as_str(), "index");
                    }
                    other => panic!("Expected For expression, got {:?}", other),
                }
            }
            _ => panic!("Expected Function item"),
        }
    }

    #[test]
    fn test_lower_if_else_expression() {
        // If-else: if condition { then } else { else }
        let source = "let max(a:int, b:int): int = { if a > b { a } else { b } }";
        let parse_result = parse_str(source, "test.nx");

        assert!(
            parse_result.errors.is_empty(),
            "parse errors: {:?}",
            parse_result.errors
        );

        let tree = parse_result.tree.unwrap();
        let root = tree.root();
        let module = lower(root, SourceId::new(0));

        assert_eq!(module.items().len(), 1);

        match &module.items()[0] {
            Item::Function(func) => {
                assert_eq!(func.name.as_str(), "max");

                // Navigate through potential block wrapper
                let if_expr = match module.expr(func.body) {
                    Expr::If { .. } => module.expr(func.body),
                    Expr::Block { expr: Some(e), .. } => module.expr(*e),
                    other => panic!("Expected If or Block expression, got {:?}", other),
                };

                match if_expr {
                    Expr::If {
                        condition,
                        then_branch,
                        else_branch,
                        ..
                    } => {
                        // Verify condition is a > b
                        match module.expr(*condition) {
                            Expr::BinaryOp { op, .. } => assert_eq!(*op, BinOp::Gt),
                            other => panic!("Expected BinaryOp for condition, got {:?}", other),
                        }

                        // Verify then branch is identifier 'a'
                        match module.expr(*then_branch) {
                            Expr::Ident(name) => assert_eq!(name.as_str(), "a"),
                            other => panic!("Expected Ident for then_branch, got {:?}", other),
                        }

                        // Verify else branch is identifier 'b'
                        assert!(else_branch.is_some());
                        match module.expr(else_branch.unwrap()) {
                            Expr::Ident(name) => assert_eq!(name.as_str(), "b"),
                            other => panic!("Expected Ident for else_branch, got {:?}", other),
                        }
                    }
                    other => panic!("Expected If expression, got {:?}", other),
                }
            }
            _ => panic!("Expected Function item"),
        }
    }

    #[test]
    fn test_lower_if_without_else() {
        // If without else: if condition { then }
        let source = "let maybe(x:int): int = { if x > 0 { x } }";
        let parse_result = parse_str(source, "test.nx");

        assert!(
            parse_result.errors.is_empty(),
            "parse errors: {:?}",
            parse_result.errors
        );

        let tree = parse_result.tree.unwrap();
        let root = tree.root();
        let module = lower(root, SourceId::new(0));

        assert_eq!(module.items().len(), 1);

        match &module.items()[0] {
            Item::Function(func) => {
                assert_eq!(func.name.as_str(), "maybe");

                // Navigate through potential block wrapper
                let if_expr = match module.expr(func.body) {
                    Expr::If { .. } => module.expr(func.body),
                    Expr::Block { expr: Some(e), .. } => module.expr(*e),
                    other => panic!("Expected If or Block expression, got {:?}", other),
                };

                match if_expr {
                    Expr::If { else_branch, .. } => {
                        // Verify no else branch
                        assert!(else_branch.is_none(), "Expected no else branch");
                    }
                    other => panic!("Expected If expression, got {:?}", other),
                }
            }
            _ => panic!("Expected Function item"),
        }
    }

    #[test]
    fn test_lower_match_expression_preserves_arms() {
        let source = r#"
            let describe(x:int): string = {
                if x is {
                    0 => "zero"
                    1, 2 => "small"
                    else => "many"
                }
            }
        "#;
        let parse_result = parse_str(source, "test.nx");

        assert!(
            parse_result.errors.is_empty(),
            "parse errors: {:?}",
            parse_result.errors
        );

        let tree = parse_result.tree.unwrap();
        let root = tree.root();
        let module = lower(root, SourceId::new(0));

        assert_eq!(module.items().len(), 1);

        match &module.items()[0] {
            Item::Function(func) => {
                let match_expr = match module.expr(func.body) {
                    Expr::Match { .. } => module.expr(func.body),
                    Expr::Block { expr: Some(e), .. } => module.expr(*e),
                    other => panic!("Expected Match or Block expression, got {:?}", other),
                };

                match match_expr {
                    Expr::Match {
                        scrutinee,
                        arms,
                        else_branch,
                        ..
                    } => {
                        assert!(
                            matches!(module.expr(*scrutinee), Expr::Ident(name) if name.as_str() == "x")
                        );
                        assert_eq!(arms.len(), 2);
                        assert_eq!(arms[0].patterns.len(), 1);
                        assert_eq!(arms[1].patterns.len(), 2);
                        assert!(else_branch.is_some());
                    }
                    other => panic!("Expected Match expression, got {:?}", other),
                }
            }
            _ => panic!("Expected Function item"),
        }
    }

    #[test]
    fn test_lower_component_inline_emit_public_name_and_handler_forward_references() {
        let source = r#"
            action TrackSearch = { value: string }

            let makeChange(value:string): SearchBox.ValueChanged = { <SearchBox.ValueChanged value={value} /> }
            let render() = <SearchBox onValueChanged=<TrackSearch value={action.value} /> />

            component <SearchBox emits { ValueChanged { value:string } } /> = {
              <TextInput />
            }
        "#;

        let parse_result = parse_str(source, "component-actions.nx");
        let tree = parse_result
            .tree
            .expect("Component action handler source should parse");
        let module = lower(tree.root(), SourceId::new(0));

        let component = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Component(component) => Some(component),
                _ => None,
            })
            .expect("Expected lowered component item");
        assert_eq!(component.name.as_str(), "SearchBox");
        assert_eq!(component.emits.len(), 1);
        assert_eq!(component.emits[0].name.as_str(), "ValueChanged");
        assert_eq!(
            component.emits[0].action_name.as_str(),
            "SearchBox.ValueChanged"
        );
        assert_eq!(component.emits[0].kind, ComponentEmitKind::Inline);

        let inline_action = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Record(record) if record.name.as_str() == "SearchBox.ValueChanged" => {
                    Some(record)
                }
                _ => None,
            })
            .expect("Expected synthesized inline emitted action record");
        assert_eq!(inline_action.kind, RecordKind::Action);

        let make_change = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Function(function) if function.name.as_str() == "makeChange" => {
                    Some(function)
                }
                _ => None,
            })
            .expect("Expected makeChange function");

        match make_change
            .return_type
            .as_ref()
            .expect("Expected explicit return type")
        {
            TypeRef::Name(name) => assert_eq!(name.as_str(), "SearchBox.ValueChanged"),
            other => panic!("Expected named return type, got {:?}", other),
        }

        match module.expr(make_change.body) {
            Expr::RecordLiteral { record, .. } => {
                assert_eq!(record.as_str(), "SearchBox.ValueChanged");
            }
            other => panic!("Expected record literal in makeChange, got {:?}", other),
        }

        let render = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Function(function) if function.name.as_str() == "render" => Some(function),
                _ => None,
            })
            .expect("Expected render function");

        let render_element = match module.expr(render.body) {
            Expr::Element { element, .. } => *element,
            other => panic!("Expected component invocation element, got {:?}", other),
        };
        let property = &module.element(render_element).properties[0];
        match module.expr(property.value) {
            Expr::ActionHandler {
                component,
                emit,
                action_name,
                ..
            } => {
                assert_eq!(component.as_str(), "SearchBox");
                assert_eq!(emit.as_str(), "ValueChanged");
                assert_eq!(action_name.as_str(), "SearchBox.ValueChanged");
            }
            other => panic!(
                "Expected lowered action handler expression, got {:?}",
                other
            ),
        }
    }

    #[test]
    fn test_lower_inherited_component_emit_handler_uses_ancestor_action_name() {
        let source = r#"
            action TrackSearch = { value: string }

            abstract component <SearchBase emits { ValueChanged { value:string } } />
            component <SearchBox extends SearchBase /> = {
              <TextInput />
            }

            let render() = <SearchBox onValueChanged=<TrackSearch value={action.value} /> />
        "#;

        let parse_result = parse_str(source, "component-inherited-actions.nx");
        let tree = parse_result
            .tree
            .expect("Inherited component action handler source should parse");
        let module = lower(tree.root(), SourceId::new(0));

        let render = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Function(function) if function.name.as_str() == "render" => Some(function),
                _ => None,
            })
            .expect("Expected render function");

        let render_element = match module.expr(render.body) {
            Expr::Element { element, .. } => *element,
            other => panic!("Expected component invocation element, got {:?}", other),
        };
        let property = &module.element(render_element).properties[0];
        match module.expr(property.value) {
            Expr::ActionHandler {
                component,
                emit,
                action_name,
                ..
            } => {
                assert_eq!(component.as_str(), "SearchBox");
                assert_eq!(emit.as_str(), "ValueChanged");
                assert_eq!(action_name.as_str(), "SearchBase.ValueChanged");
            }
            other => panic!(
                "Expected lowered inherited action handler expression, got {:?}",
                other
            ),
        }
    }

    #[test]
    fn test_lower_component_preserves_prop_defaults_state_and_body() {
        let source = r#"
            component <SearchBox placeholder:string = "Find docs" /> = {
              state {
                query:string = {placeholder}
              }
              <TextInput value={query} placeholder={placeholder} />
            }
        "#;

        let parse_result = parse_str(source, "component-runtime.nx");
        let tree = parse_result
            .tree
            .expect("Component runtime source should parse");
        let module = lower(tree.root(), SourceId::new(0));

        let component = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Component(component) if component.name.as_str() == "SearchBox" => {
                    Some(component)
                }
                _ => None,
            })
            .expect("Expected lowered component item");

        assert_eq!(component.props.len(), 1);
        assert_eq!(component.props[0].name.as_str(), "placeholder");
        assert!(
            component.props[0].default.is_some(),
            "Expected component prop default expression"
        );

        assert_eq!(component.state.len(), 1);
        assert_eq!(component.state[0].name.as_str(), "query");
        assert!(
            component.state.iter().all(|field| field.default.is_some()),
            "Expected state defaults to be preserved"
        );
        assert!(!component.is_abstract);
        assert!(!component.is_external);
        assert!(component.base.is_none());

        let Expr::Element { element, .. } = module.expr(
            component
                .body
                .expect("Expected lowered component body expression"),
        ) else {
            panic!("Expected lowered component body expression");
        };
        let element = module.element(*element);
        assert_eq!(element.tag.as_str(), "TextInput");
        assert_eq!(element.properties.len(), 2);
    }

    #[test]
    fn test_lower_component_preserves_modifier_base_and_optional_body_metadata() {
        let source = r#"
            abstract component <SearchBase placeholder:string emits { ValueChanged { value:string } } />
            external component <SearchBox extends SearchBase showSearchIcon:boolean = true />
            abstract external component <RemoteSearchBase />
        "#;

        let parse_result = parse_str(source, "component-metadata.nx");
        let tree = parse_result
            .tree
            .expect("Component metadata source should parse");
        let module = lower(tree.root(), SourceId::new(0));

        let search_base = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Component(component) if component.name.as_str() == "SearchBase" => {
                    Some(component)
                }
                _ => None,
            })
            .expect("Expected abstract base component");
        assert!(search_base.is_abstract);
        assert!(!search_base.is_external);
        assert!(search_base.base.is_none());
        assert!(search_base.body.is_none());
        assert_eq!(
            search_base.emits[0].action_name.as_str(),
            "SearchBase.ValueChanged"
        );

        let search_box = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Component(component) if component.name.as_str() == "SearchBox" => {
                    Some(component)
                }
                _ => None,
            })
            .expect("Expected external derived component");
        assert!(!search_box.is_abstract);
        assert!(search_box.is_external);
        assert_eq!(
            search_box.base.as_ref().map(|name| name.as_str()),
            Some("SearchBase")
        );
        assert!(search_box.body.is_none());
        assert_eq!(search_box.props.len(), 1);
        assert_eq!(search_box.props[0].name.as_str(), "showSearchIcon");

        let remote_base = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Component(component) if component.name.as_str() == "RemoteSearchBase" => {
                    Some(component)
                }
                _ => None,
            })
            .expect("Expected abstract external component");
        assert!(remote_base.is_abstract);
        assert!(remote_base.is_external);
        assert!(remote_base.base.is_none());
        assert!(remote_base.body.is_none());
    }

    #[test]
    fn test_lower_external_component_state_only_body_preserves_state_without_body() {
        let source = r#"
            external component <SearchBox placeholder:string /> = {
              state {
                query:string
              }
            }
        "#;

        let parse_result = parse_str(source, "component-external-state.nx");
        let tree = parse_result
            .tree
            .expect("External component state source should parse");
        let module = lower(tree.root(), SourceId::new(0));

        let component = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Component(component) if component.name.as_str() == "SearchBox" => {
                    Some(component)
                }
                _ => None,
            })
            .expect("Expected lowered external component item");

        assert!(component.is_external);
        assert!(!component.is_abstract);
        assert_eq!(component.props.len(), 1);
        assert_eq!(component.props[0].name.as_str(), "placeholder");
        assert_eq!(component.state.len(), 1);
        assert_eq!(component.state[0].name.as_str(), "query");
        assert!(component.body.is_none());
    }

    #[test]
    fn test_lower_component_handler_diagnostics_for_collision_and_unknown_emit() {
        let source = r#"
            component <SearchBox onSearchSubmitted:string emits { SearchSubmitted } /> = {
              <TextInput />
            }

            let render() = <SearchBox onSearchRequested=<DoSearch search={action.searchString} /> />
        "#;

        let parse_result = parse_str(source, "component-handler-errors.nx");
        let tree = parse_result
            .tree
            .expect("Component handler error source should parse");
        let module = lower(tree.root(), SourceId::new(0));

        let messages: Vec<_> = module
            .diagnostics()
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect();
        assert!(
            messages
                .iter()
                .any(|message| message.contains("collides with emitted action handler")),
            "Expected prop collision diagnostic, got {:?}",
            messages
        );
        assert!(
            messages
                .iter()
                .any(|message| message.contains("does not emit 'SearchRequested'")),
            "Expected unknown emitted action diagnostic, got {:?}",
            messages
        );
    }

    #[test]
    fn test_lower_component_shared_emit_preserves_shared_action_name() {
        let source = r#"
            action SearchSubmitted = { searchString:string }

            component <SearchBox emits { SearchSubmitted } /> = {
              <TextInput />
            }
        "#;

        let parse_result = parse_str(source, "component-shared-emit.nx");
        let tree = parse_result.tree.expect("Shared emit source should parse");
        let module = lower(tree.root(), SourceId::new(0));

        let component = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Component(component) if component.name.as_str() == "SearchBox" => {
                    Some(component)
                }
                _ => None,
            })
            .expect("Expected component item");

        assert_eq!(component.emits.len(), 1);
        assert_eq!(component.emits[0].kind, ComponentEmitKind::Shared);
        assert_eq!(component.emits[0].action_name.as_str(), "SearchSubmitted");
    }

    #[test]
    fn test_lower_component_duplicate_emit_handler_name_diagnostic() {
        let source = r#"
            action SearchSubmitted = { searchString:string }

            component <SearchBox emits { SearchSubmitted SearchSubmitted } /> = {
              <TextInput />
            }
        "#;

        let parse_result = parse_str(source, "component-duplicate-handler-prop.nx");
        let tree = parse_result
            .tree
            .expect("Duplicate emit source should parse");
        let module = lower(tree.root(), SourceId::new(0));

        let messages: Vec<_> = module
            .diagnostics()
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect();
        assert!(
            messages.iter().any(|message| {
                message.contains("emits multiple actions that map to handler 'onSearchSubmitted'")
            }),
            "Expected duplicate handler mapping diagnostic, got {:?}",
            messages
        );
    }

    #[test]
    fn test_lower_non_matching_on_property_as_regular_component_prop() {
        let source = r#"
            component <SearchBox onClick:string /> = {
              <button />
            }

            let render() = <SearchBox onClick="primary" />
        "#;

        let parse_result = parse_str(source, "component-on-prop.nx");
        let tree = parse_result
            .tree
            .expect("Regular on-prop source should parse");
        let module = lower(tree.root(), SourceId::new(0));

        assert!(
            module.diagnostics().is_empty(),
            "Expected no lowering diagnostics, got {:?}",
            module.diagnostics()
        );

        let render = module
            .items()
            .iter()
            .find_map(|item| match item {
                Item::Function(function) if function.name.as_str() == "render" => Some(function),
                _ => None,
            })
            .expect("Expected render function");

        let render_element = match module.expr(render.body) {
            Expr::Element { element, .. } => *element,
            other => panic!("Expected component invocation element, got {:?}", other),
        };
        let property = &module.element(render_element).properties[0];
        assert_eq!(property.key.as_str(), "onClick");
        assert!(
            !matches!(module.expr(property.value), Expr::ActionHandler { .. }),
            "Expected onClick to remain a normal prop"
        );
    }

    /// Both range operators lower to `Expr::Range`, which is the one node the checker types and
    /// then rewrites away.
    #[test]
    fn range_operators_lower_to_a_range_expression() {
        for (source, expected_inclusive) in [("let r = {1..5}", false), ("let r = {1..=5}", true)] {
            let module = lower_source(source, "ranges.nx");
            assert!(
                module.diagnostics().is_empty(),
                "{source}: {:?}",
                module.diagnostics()
            );

            let range = module
                .exprs()
                .find_map(|(_, expr)| match expr {
                    Expr::Range {
                        start,
                        end,
                        inclusive,
                        ..
                    } => Some((*start, *end, *inclusive)),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{source} lowers to a range expression"));

            assert_eq!(range.2, expected_inclusive, "{source}");
            assert!(
                matches!(module.expr(range.0), Expr::Literal(Literal::Int(1))),
                "{source}: start is the literal 1, got {:?}",
                module.expr(range.0)
            );
            assert!(
                matches!(module.expr(range.1), Expr::Literal(Literal::Int(5))),
                "{source}: end is the literal 5, got {:?}",
                module.expr(range.1)
            );
        }
    }

    fn lower_source(source: &str, file_name: &str) -> LoweredModule {
        let parse_result = parse_str(source, file_name);
        let tree = parse_result.tree.expect("Source should parse");
        lower(tree.root(), SourceId::new(0))
    }

    fn find_record<'a>(module: &'a LoweredModule, name: &str) -> &'a RecordDef {
        match module.find_item(name) {
            Some(Item::Record(record)) => record,
            other => panic!("Expected record '{}', got {:?}", name, other),
        }
    }

    fn field_names(fields: &[RecordField]) -> Vec<&str> {
        fields.iter().map(|field| field.name.as_str()).collect()
    }

    fn key_field_names(record: &RecordDef) -> Option<Vec<&str>> {
        record
            .key
            .as_ref()
            .map(|key| key.field_names().map(Name::as_str).collect())
    }

    #[test]
    fn key_clauses_lower_with_their_fields_in_clause_order() {
        let module = lower_source(
            r#"
            type Member = { key { workspace email } email: string workspace: string }
            type Single = { key { email } email: string }
            type Entry = { key id TItem: type id: string item: TItem }
            type Pair = { key key key: string value: int }
            type Plain = { key: string value: int }
            "#,
            "keys.nx",
        );
        assert!(
            module.diagnostics().is_empty(),
            "{:?}",
            module.diagnostics()
        );
        assert_eq!(
            key_field_names(find_record(&module, "Member")),
            Some(vec!["workspace", "email"])
        );
        assert_eq!(
            key_field_names(find_record(&module, "Single")),
            Some(vec!["email"])
        );
        let entry = find_record(&module, "Entry");
        assert_eq!(key_field_names(entry), Some(vec!["id"]));
        assert_eq!(entry.type_params.len(), 1);
        assert_eq!(
            key_field_names(find_record(&module, "Pair")),
            Some(vec!["key"])
        );
        assert_eq!(
            field_names(&find_record(&module, "Pair").properties),
            vec!["key", "value"]
        );
        assert_eq!(key_field_names(find_record(&module, "Plain")), None);
        assert_eq!(
            field_names(&find_record(&module, "Plain").properties),
            vec!["key", "value"]
        );
    }

    #[test]
    fn a_keyed_record_adds_no_derived_declaration() {
        let keyed = lower_source("type Member = { key email email: string }", "keyed.nx");
        let plain = lower_source("type Member = { email: string }", "plain.nx");
        let names = |module: &LoweredModule| {
            module
                .items()
                .iter()
                .map(|item| item.name().as_str().to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&keyed), names(&plain));
    }

    #[test]
    fn misplaced_key_clauses_are_reported() {
        for (source, message) in [
            (
                "type Member = { name: string key email email: string }",
                "the key clause must be the first line of the record body",
            ),
            (
                "type Member = { key id key email id: string email: string }",
                "the key clause must be the first line of the record body",
            ),
            (
                "action Joined = { key id id: string }",
                "only a `type` record may declare a key",
            ),
            (
                "type Event = a { n: int } | b { key id id: string }",
                "only a `type` record may declare a key",
            ),
        ] {
            let module = lower_source(source, "misplaced.nx");
            let diagnostics = module.diagnostics();
            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
            assert_eq!(diagnostics[0].code(), "misplaced-key-clause", "{source}");
            assert!(
                diagnostics[0].message.contains(message),
                "{source}: {diagnostics:?}"
            );
            let clause_start = source.rfind("key ").expect("clause");
            assert_eq!(
                u32::from(diagnostics[0].span.start()) as usize,
                clause_start,
                "{source}"
            );
        }

        let module = lower_source("action Joined = { key id id: string }", "action.nx");
        let joined = find_record(&module, "Joined");
        assert!(joined.key.is_none());
        assert_eq!(field_names(&joined.properties), vec!["id"]);
    }

    #[test]
    fn a_loop_key_lowers_after_its_body() {
        let module = lower_source(
            "let f(ms: object*) = { for m in ms key { m.a m.b } { m } }",
            "loop-key.nx",
        );
        let Some(Item::Function(function)) = module.find_item("f") else {
            panic!("expected f");
        };
        let mut expr = module.expr(function.body);
        if let Expr::Block {
            expr: Some(inner), ..
        } = expr
        {
            expr = module.expr(*inner);
        }
        let Expr::For { key, body, .. } = expr else {
            panic!("expected a for loop, got {expr:?}");
        };
        let key = key.expect("loop key");
        assert!(key.into_raw() > body.into_raw());
        assert!(matches!(module.expr(key), Expr::Array { elements, .. } if elements.len() == 2));
    }

    #[test]
    fn update_records_are_synthesized_for_records_actions_emits_and_component_state() {
        let module = lower_source(
            r#"
            type User = { name:string = "anon" email:string? }
            action Saved = { id:int }
            component <Counter step:int = 1 emits { Reset { to:int } } /> = {
              state { count:int = 0 label:string = "x" }
              <Label />
            }
            component <Plain /> = { <Label /> }
            "#,
            "update-records.nx",
        );
        assert!(
            module.diagnostics().is_empty(),
            "Expected no lowering diagnostics, got {:?}",
            module.diagnostics()
        );

        let user_update = find_record(&module, "User.Update");
        assert_eq!(
            user_update.kind,
            RecordKind::Update {
                target: Name::new("User")
            }
        );
        assert!(!user_update.is_action());
        assert!(!user_update.is_abstract);
        assert_eq!(field_names(&user_update.properties), vec!["name", "email"]);
        assert!(
            user_update
                .properties
                .iter()
                .all(|field| field.default.is_none()),
            "Update record fields must not carry defaults"
        );

        let saved_update = find_record(&module, "Saved.Update");
        assert_eq!(
            saved_update.update_target().map(Name::as_str),
            Some("Saved")
        );
        assert!(!saved_update.is_action());

        assert!(
            module.find_item("Counter.Update").is_none()
                && module.find_item("Counter.Property").is_none(),
            "A component is not a record, so it has no update record or property union"
        );

        let counter_state = find_record(&module, "Counter.State");
        assert_eq!(
            counter_state.kind,
            RecordKind::State {
                component: Name::new("Counter")
            }
        );
        assert_eq!(
            field_names(&counter_state.properties),
            vec!["count", "label"]
        );
        assert!(
            counter_state
                .properties
                .iter()
                .all(|field| field.default.is_none()),
            "State record fields must not carry defaults"
        );
        let state_update = find_record(&module, "Counter.State.Update");
        assert_eq!(
            state_update.update_target().map(Name::as_str),
            Some("Counter.State")
        );
        assert_eq!(
            field_names(&state_update.properties),
            vec!["count", "label"]
        );

        let reset_update = find_record(&module, "Counter.Reset.Update");
        assert_eq!(field_names(&reset_update.properties), vec!["to"]);

        assert!(
            module.find_item("Plain.Update").is_none(),
            "A component without state has no update record at all"
        );
        assert!(
            module.find_item("Plain.State").is_none(),
            "A component without state has no state record"
        );
        assert!(
            module.find_item("User.State").is_none(),
            "Only a component has a state record"
        );
        assert!(
            module.find_item("User.Update.Update").is_none(),
            "Update records have no update record of their own"
        );
    }

    #[test]
    fn update_record_fields_are_optional_and_include_inherited_fields() {
        let module = lower_source(
            r#"
            abstract type Named = { name:string }
            type User extends Named = { email:string = "none" }
            "#,
            "update-inherited.nx",
        );
        let prepared = PreparedModule::standalone("update-inherited.nx", module.clone());
        let user_update = find_record(&module, "User.Update");
        let shape = effective_record_shape(&prepared, user_update).expect("Shape should resolve");

        let names = shape
            .fields
            .iter()
            .map(|field| field.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(names, vec!["name", "email"]);
        assert!(shape
            .fields
            .iter()
            .all(|field| !field.is_required && field.default.is_none()));
        assert!(prepared_record_validation_messages(&module).is_empty());
    }

    #[test]
    fn extending_an_update_record_is_rejected() {
        let module = lower_source(
            r#"
            type User = { name:string }
            action Rename extends User.Update = { }
            "#,
            "update-extends.nx",
        );
        let messages = prepared_record_validation_messages(&module);
        assert!(
            messages
                .iter()
                .any(|message| message.contains("'User.Update' is a derived update record")),
            "Expected the update-record base diagnostic, got {:?}",
            messages
        );
    }

    #[test]
    fn inline_emit_named_update_is_reserved() {
        let module = lower_source(
            r#"
            component <Form emits { Update { value:string } } /> = { <Panel /> }
            "#,
            "update-reserved-inline.nx",
        );
        let messages = module
            .diagnostics()
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect::<Vec<_>>();
        assert!(
            messages
                .iter()
                .any(|message| message
                    .contains("'Form.Update' is reserved for derived update records")),
            "Expected the reservation diagnostic, got {:?}",
            messages
        );
    }

    #[test]
    fn shared_action_named_update_cannot_be_emitted() {
        let module = lower_source(
            r#"
            action Update = { value:string }
            component <Form emits { Update } /> = { <Panel /> }
            "#,
            "update-reserved-shared.nx",
        );
        let messages = module
            .diagnostics()
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect::<Vec<_>>();
        assert!(
            messages
                .iter()
                .any(|message| message.contains("cannot emit 'Update'")
                    && message.contains("'onUpdate'")),
            "Expected the reservation diagnostic, got {:?}",
            messages
        );
    }

    fn handler_owner_on(module: &LoweredModule, element: crate::ElementId) -> Option<Name> {
        let property = &module.element(element).properties[0];
        match module.expr(property.value) {
            Expr::ActionHandler { owner, .. } => owner.clone(),
            other => panic!("Expected action handler, got {:?}", other),
        }
    }

    #[test]
    fn handlers_record_the_component_they_are_bound_in() {
        let module = lower_source(
            r#"
            external component <Button emits { Tapped } />
            component <Counter /> = {
              state { count:int = 0 }
              <Button onTapped=<State.Update count={count + 1} /> />
            }
            let render() = <Button onTapped=<Counter.State.Update count=1 /> />
            "#,
            "handler-owner.nx",
        );
        assert!(
            module.diagnostics().is_empty(),
            "Expected no lowering diagnostics, got {:?}",
            module.diagnostics()
        );

        let Some(Item::Component(counter)) = module.find_item("Counter") else {
            panic!("Expected Counter component");
        };
        let Expr::Element { element, .. } = module.expr(counter.body.expect("Counter body")) else {
            panic!("Expected Counter body element");
        };
        assert_eq!(
            handler_owner_on(&module, *element)
                .as_ref()
                .map(Name::as_str),
            Some("Counter")
        );

        // The bare `State` inside the handler is the component's own state record.
        let property = &module.element(*element).properties[0];
        let Expr::ActionHandler { body, .. } = module.expr(property.value) else {
            panic!("Expected action handler");
        };
        match module.expr(*body) {
            Expr::RecordLiteral { record, .. } => {
                assert_eq!(record.as_str(), "Counter.State.Update")
            }
            other => panic!(
                "Expected Counter.State.Update record literal, got {:?}",
                other
            ),
        }

        let Some(Item::Function(render)) = module.find_item("render") else {
            panic!("Expected render function");
        };
        let Expr::Element { element, .. } = module.expr(render.body) else {
            panic!("Expected render element");
        };
        assert_eq!(handler_owner_on(&module, *element), None);
    }

    #[test]
    fn bare_state_takes_precedence_over_a_same_named_declaration_inside_a_component() {
        let module = lower_source(
            r#"
            type State = { note:string }
            let note() = <State note="kept" />
            component <Editor /> = {
              state { draft:string = "" saved?:State pending:Editor.State.Update = <State.Update /> }
              <Panel />
            }
            "#,
            "state-precedence.nx",
        );
        assert!(
            module.diagnostics().is_empty(),
            "{:?}",
            module.diagnostics()
        );

        let Some(Item::Component(editor)) = module.find_item("Editor") else {
            panic!("Expected Editor component");
        };
        assert_eq!(editor.state[1].ty, TypeRef::name("Editor.State"));
        let default = editor.state[2].default.expect("state default");
        match module.expr(default) {
            Expr::RecordLiteral { record, .. } => {
                assert_eq!(record.as_str(), "Editor.State.Update")
            }
            other => panic!(
                "Expected Editor.State.Update record literal, got {:?}",
                other
            ),
        }

        // Outside a component the bare name keeps meaning the declaration named `State`.
        let Some(Item::Function(note)) = module.find_item("note") else {
            panic!("Expected note function");
        };
        match module.expr(note.body) {
            Expr::RecordLiteral { record, .. } => assert_eq!(record.as_str(), "State"),
            other => panic!("Expected State record literal, got {:?}", other),
        }
    }

    #[test]
    fn bare_update_and_property_are_ordinary_names_inside_a_component() {
        let module = lower_source(
            r#"
            type Update = { note:string }
            component <Notes /> = {
              state { last?:Update key?:Property }
              <Panel />
            }
            "#,
            "ordinary-update.nx",
        );
        let Some(Item::Component(notes)) = module.find_item("Notes") else {
            panic!("Expected Notes component");
        };
        assert_eq!(notes.state[0].ty, TypeRef::name("Update"));
        assert_eq!(notes.state[1].ty, TypeRef::name("Property"));
    }

    #[test]
    fn state_is_reserved_as_an_emit_prop_and_state_field_name() {
        for (source, expected) in [
            (
                "component <Form emits { State { value:string } } /> = { <Panel /> }",
                "'Form.State' is reserved for the component's derived state record",
            ),
            (
                "action State = { value:string } component <Form emits { State } /> = { <Panel /> }",
                "the name 'Form.State' would collide with the component's derived state record",
            ),
            (
                "component <Form State:string /> = { <Panel /> }",
                "cannot declare a prop named 'State'",
            ),
            (
                r#"component <Form /> = { state { State:string = "" } <Panel /> }"#,
                "cannot declare a state field named 'State'",
            ),
        ] {
            let module = lower_source(source, "state-reserved.nx");
            let messages = module
                .diagnostics()
                .iter()
                .map(|diagnostic| diagnostic.message.as_str())
                .collect::<Vec<_>>();
            assert!(
                messages.iter().any(|message| message.contains(expected)),
                "Expected '{}' for {}, got {:?}",
                expected,
                source,
                messages
            );
        }
    }

    #[test]
    fn a_bodyless_external_component_keeps_a_prop_named_state() {
        let module = lower_source(
            "external component <Sprites State?:float /> abstract external component <Base State?:float /> external component <Search State?:float /> = { state { query:string } }",
            "state-external.nx",
        );
        let flagged = module
            .diagnostics()
            .iter()
            .filter(|diagnostic| {
                diagnostic
                    .message
                    .contains("cannot declare a prop named 'State'")
            })
            .map(|diagnostic| diagnostic.message.as_str())
            .collect::<Vec<_>>();
        assert_eq!(flagged.len(), 2, "{:?}", flagged);
        assert!(
            flagged.iter().all(|message| !message.contains("'Sprites'")),
            "{:?}",
            flagged
        );
    }

    fn find_union<'a>(module: &'a LoweredModule, name: &str) -> &'a UnionDef {
        match module.find_item(name) {
            Some(Item::Union(union)) => union,
            other => panic!("Expected union '{}', got {:?}", name, other),
        }
    }

    fn case_names(union: &UnionDef) -> Vec<&str> {
        union.cases.iter().map(|case| case.name.as_str()).collect()
    }

    /// Flattens an identifier and member-access chain back to its dotted spelling.
    fn dotted_name(module: &LoweredModule, expr: ExprId) -> String {
        match module.expr(expr) {
            Expr::Ident(name) => name.as_str().to_string(),
            Expr::Member { base, member, .. } => {
                format!("{}.{}", dotted_name(module, *base), member.as_str())
            }
            other => panic!("Expected a dotted name, got {:?}", other),
        }
    }

    #[test]
    fn property_union_of_a_record_lists_its_fields() {
        let module = lower_source(
            r#"
            type User = { name:string email:string? }
            "#,
            "property-record.nx",
        );
        let union = find_union(&module, "User.Property");
        assert_eq!(union.property_target().map(Name::as_str), Some("User"));
        assert_eq!(case_names(union), vec!["name", "email"]);
        assert!(union.is_constant_union());
        assert_eq!(union.visibility, Visibility::Internal);
    }

    #[test]
    fn a_components_state_has_a_property_union_and_the_component_has_none() {
        let module = lower_source(
            r#"
            component <Counter step:int = 1 /> = { state { count:int = 0 } <Label /> }
            component <Form title:string /> = { <Panel /> }
            "#,
            "property-component.nx",
        );
        let state_union = find_union(&module, "Counter.State.Property");
        assert_eq!(
            state_union.property_target().map(Name::as_str),
            Some("Counter.State")
        );
        assert_eq!(case_names(state_union), vec!["count"]);
        assert!(module.find_item("Counter.Property").is_none());
        assert!(module.find_item("Form.Property").is_none());
        assert!(
            module.find_item("Form.State.Property").is_none(),
            "A component without state has no state property union"
        );
    }

    #[test]
    fn property_union_of_an_action_and_an_inline_emit_is_synthesized() {
        let module = lower_source(
            r#"
            action Rename = { name:string }
            component <Form emits { Submit { value:string } } /> = { <Panel /> }
            "#,
            "property-action.nx",
        );
        assert_eq!(
            case_names(find_union(&module, "Rename.Property")),
            vec!["name"]
        );
        assert_eq!(
            case_names(find_union(&module, "Form.Submit.Property")),
            vec!["value"]
        );
    }

    #[test]
    fn property_union_includes_inherited_fields_first_once_completed() {
        let module = lower_source(
            r#"
            abstract type Named = { name:string }
            type User extends Named = { email:string }
            "#,
            "property-inherited.nx",
        );
        // Lowering sees only the declared fields; the base chain is resolved once the module is
        // prepared, exactly as the update record's effective shape is.
        assert_eq!(
            case_names(find_union(&module, "User.Property")),
            vec!["email"]
        );

        let mut prepared = PreparedModule::standalone("property-inherited.nx", module);
        crate::complete_property_unions(&mut prepared);
        let union = find_union(prepared.raw_module(), "User.Property");
        assert_eq!(case_names(union), vec!["name", "email"]);
        assert_eq!(
            case_names(find_union(prepared.raw_module(), "Named.Property")),
            vec!["name"]
        );
    }

    #[test]
    fn derived_items_follow_every_authored_item_with_update_records_first_and_props_records_last() {
        let module = lower_source(
            r#"
            type User = { name:string }
            component <Counter /> = { state { count:int = 0 } <Label /> }
            let value = 1
            "#,
            "property-order.nx",
        );
        let names = module
            .items()
            .iter()
            .map(|item| item.name().as_str().to_string())
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            vec![
                "User",
                "Counter",
                "value",
                "User.Update",
                "Counter.State",
                "Counter.State.Update",
                "User.Property",
                "Counter.State.Property",
                "Counter.Props",
                "Counter.Props.Update",
                "Counter.Props.Property",
            ]
        );
    }

    #[test]
    fn inline_emit_named_property_is_reserved() {
        let module = lower_source(
            r#"
            component <Form emits { Property { name:string } } /> = { <Panel /> }
            "#,
            "property-reserved-inline.nx",
        );
        let messages = module
            .diagnostics()
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect::<Vec<_>>();
        assert!(
            messages.iter().any(|message| message
                .contains("'Form.Property' is reserved for derived property unions")),
            "Expected the reservation diagnostic, got {:?}",
            messages
        );
    }

    #[test]
    fn shared_action_named_property_cannot_be_emitted() {
        let module = lower_source(
            r#"
            action Property = { name:string }
            component <Form emits { Property } /> = { <Panel /> }
            "#,
            "property-reserved-shared.nx",
        );
        let messages = module
            .diagnostics()
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect::<Vec<_>>();
        assert!(
            messages
                .iter()
                .any(|message| message.contains("cannot emit 'Property'")
                    && message.contains("'Form.Property'")),
            "Expected the reservation diagnostic, got {:?}",
            messages
        );
    }

    #[test]
    fn property_union_cannot_be_extended() {
        let module = lower_source(
            r#"
            type User = { name:string }
            type Extra extends User.Property = | more
            type Wide extends User.Property = { more:string }
            "#,
            "property-extends.nx",
        );
        let union_messages = prepared_union_validation_messages(&module);
        assert!(
            union_messages.iter().any(|message| message
                .contains("'User.Property' is a derived property union and cannot be extended")),
            "Expected the property-union base diagnostic, got {:?}",
            union_messages
        );
        let record_messages = prepared_record_validation_messages(&module);
        assert!(
            record_messages.iter().any(|message| message
                .contains("'User.Property' is a derived property union and cannot be extended")),
            "Expected the property-union base diagnostic, got {:?}",
            record_messages
        );
    }

    #[test]
    fn bare_state_property_in_a_state_default_and_type_resolves_to_the_component() {
        let module = lower_source(
            r#"
            component <Counter /> = {
              state { count:int = 0 key:State.Property = {State.Property.count} }
              <Label />
            }
            "#,
            "property-state.nx",
        );
        assert!(
            module.diagnostics().is_empty(),
            "{:?}",
            module.diagnostics()
        );
        let Some(Item::Component(counter)) = module.find_item("Counter") else {
            panic!("Expected Counter component");
        };
        assert_eq!(counter.state[1].ty, TypeRef::name("Counter.State.Property"));
        let default = counter.state[1].default.expect("state default");
        assert_eq!(
            dotted_name(&module, default),
            "Counter.State.Property.count"
        );

        // The rewrite reached the state record's field type too.
        let state = find_record(&module, "Counter.State");
        assert_eq!(
            state.properties[1].ty,
            TypeRef::name("Counter.State.Property")
        );
    }

    #[test]
    fn bare_state_in_a_handler_body_resolves_to_the_component() {
        let module = lower_source(
            r#"
            external component <Grid emits { Sorted { by:string } } />
            component <People /> = {
              state { sortBy:People.State.Property = {State.Property.name} name:string = "" }
              <Grid onSorted=<State.Update sortBy={State.Property.name} /> />
            }
            "#,
            "property-handler.nx",
        );
        assert!(
            module.diagnostics().is_empty(),
            "{:?}",
            module.diagnostics()
        );
        let Some(Item::Component(people)) = module.find_item("People") else {
            panic!("Expected People component");
        };
        let Expr::Element { element, .. } = module.expr(people.body.expect("People body")) else {
            panic!("Expected People body element");
        };
        let property = &module.element(*element).properties[0];
        let Expr::ActionHandler { body, .. } = module.expr(property.value) else {
            panic!("Expected action handler");
        };
        let Expr::RecordLiteral {
            record, properties, ..
        } = module.expr(*body)
        else {
            panic!("Expected update record literal");
        };
        assert_eq!(record.as_str(), "People.State.Update");
        assert_eq!(
            dotted_name(&module, properties[0].value),
            "People.State.Property.name"
        );
    }

    #[test]
    fn bare_state_outside_a_component_is_left_as_written() {
        let module = lower_source(
            r#"
            type User = { name:string }
            let key = {State.Property.name}
            "#,
            "property-root.nx",
        );
        let Some(Item::Value(key)) = module.find_item("key") else {
            panic!("Expected key value");
        };
        assert_eq!(dotted_name(&module, key.value), "State.Property.name");
    }

    #[test]
    fn test_lower_component_type_parameters_are_separate_from_props() {
        let module = lower_source(
            "external component <SkiaLayout TItem:type itemsSource?:TItem+ />",
            "type-params.nx",
        );
        assert!(
            module.diagnostics.is_empty(),
            "Expected no lowering diagnostics, got {:?}",
            module.diagnostics
        );
        let component = match module.find_item("SkiaLayout") {
            Some(Item::Component(component)) => component,
            other => panic!("Expected component, got {:?}", other),
        };
        assert_eq!(
            component
                .type_params
                .iter()
                .map(|param| param.name.as_str())
                .collect::<Vec<_>>(),
            vec!["TItem"]
        );
        assert_eq!(field_names(&component.props), vec!["itemsSource"]);
        assert_eq!(
            component.props[0].ty,
            TypeRef::one_or_more(TypeRef::name("TItem"))
        );
        assert!(component.props[0].optional);
    }

    #[test]
    fn test_lower_applied_type_round_trips_through_spelling() {
        for source in [
            "type Slider = { range:<Range T=int/> }",
            "type Slider = { range:<Range T=int/>* }",
            "type Slider = { range:<Box T=<Range T=int/>/> }",
            "type Slider = { range:<Range.Update T=int/> }",
            "type Slider = { range:<Pair TKey=string TValue=int/> }",
        ] {
            let module = lower_source(source, "applied.nx");
            let record = match module.find_item("Slider") {
                Some(Item::Record(record)) => record,
                other => panic!("Expected record, got {:?}", other),
            };
            let spelled = crate::ast::spell_type_ref(&record.properties[0].ty);
            let expected = source
                .trim_start_matches("type Slider = { range:")
                .trim_end_matches(" }");
            assert_eq!(spelled, expected, "for source: {source}");
        }
    }

    #[test]
    fn test_lower_record_type_parameters_are_separate_from_fields() {
        let module = lower_source(
            "type Range = { T:type start:T end:T endInclusive:boolean }",
            "generic-record.nx",
        );
        assert!(
            module.diagnostics.is_empty(),
            "Expected no lowering diagnostics, got {:?}",
            module.diagnostics
        );
        let record = find_record(&module, "Range");
        assert_eq!(
            record
                .type_params
                .iter()
                .map(|param| param.name.as_str())
                .collect::<Vec<_>>(),
            vec!["T"]
        );
        assert_eq!(
            field_names(&record.properties),
            vec!["start", "end", "endInclusive"]
        );

        let pair = lower_source(
            "type Pair = { TKey:type TValue:type key:TKey value:TValue }",
            "generic-record.nx",
        );
        assert_eq!(
            find_record(&pair, "Pair")
                .type_params
                .iter()
                .map(|param| param.name.as_str())
                .collect::<Vec<_>>(),
            vec!["TKey", "TValue"]
        );
    }

    #[test]
    fn test_lower_record_rejects_a_field_named_after_a_type_parameter() {
        let module = lower_source("type A = { T:type T:string }", "generic-record.nx");
        assert_eq!(
            module
                .diagnostics
                .iter()
                .map(|diagnostic| diagnostic.message.as_str())
                .collect::<Vec<_>>(),
            vec!["Field 'T' has the same name as type parameter 'T' of record 'A'"]
        );

        let module = lower_source("type A = { T:type T:type }", "generic-record.nx");
        assert_eq!(
            module
                .diagnostics
                .iter()
                .map(|diagnostic| diagnostic.message.as_str())
                .collect::<Vec<_>>(),
            vec!["Type parameter 'T' is declared more than once"]
        );
    }

    #[test]
    fn test_lower_generic_record_companions_follow_its_type_parameters() {
        let module = lower_source("type Range = { T:type start:T end:T }", "companions.nx");
        let update = find_record(&module, "Range.Update");
        assert_eq!(
            update
                .type_params
                .iter()
                .map(|param| param.name.as_str())
                .collect::<Vec<_>>(),
            vec!["T"]
        );
        assert_eq!(field_names(&update.properties), vec!["start", "end"]);

        let union = match module.find_item("Range.Property") {
            Some(Item::Union(union)) => union,
            other => panic!("Expected union, got {:?}", other),
        };
        assert_eq!(
            union
                .cases
                .iter()
                .map(|case| case.name.as_str())
                .collect::<Vec<_>>(),
            vec!["start", "end"]
        );
    }

    #[test]
    fn test_lower_component_rejects_duplicate_type_parameter_names() {
        let module = lower_source(
            "component <Bad TItem:type TItem:type /> = { <Label /> }",
            "type-params-duplicate.nx",
        );
        assert!(
            module
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message
                    == "Type parameter 'TItem' is declared more than once"),
            "Expected duplicate type parameter diagnostic, got {:?}",
            module.diagnostics
        );

        let module = lower_source(
            "component <Worse TItem:type TItem:string /> = { <Label /> }",
            "type-params-prop-collision.nx",
        );
        assert!(
            module
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message
                    == "Prop 'TItem' has the same name as a type parameter of component 'Worse'"),
            "Expected prop/type parameter collision diagnostic, got {:?}",
            module.diagnostics
        );
    }

    fn lower_documented(source: &str) -> LoweredModule {
        let parse_result = parse_str(source, "documented.nx");
        assert!(parse_result.errors.is_empty(), "{:?}", parse_result.errors);
        lower(parse_result.tree.expect("parse").root(), SourceId::new(0))
    }

    fn doc_text(doc: &Option<Doc>) -> Option<&str> {
        doc.as_ref().map(|doc| &*doc.text)
    }

    #[test]
    fn test_lower_attaches_docs_to_every_documentable_kind() {
        let module = lower_documented(
            r#"/// An alias.
type Size = int

/// A record.
type Contact = {
  /// A field.
  name:string
}

/// An action.
action Saved = {
  id:int   /// The saved id.
}

/// A union.
type LoadState =
  /// Nothing yet.
  | idle
  /// Failed.
  | failed {
    /// Why.
    message:string
  }

/// A value.
let answer = 42

/// A function.
let add(
  /// The count.
  count:int
): int = {count + 1}

/// An element function.
let <Badge
  label:string   /// The label.
/> = <span>{label}</span>

/// A component.
component <Search
  /// The query hint.
  placeholder:string
  emits {
    /// Fired on change.
    Changed { value:string }
    Saved   /// A shared action.
  }
/> = {
  state {
    query:string   /// The current query.
  }
  <span />
}
"#,
        );

        let Some(Item::TypeAlias(alias)) = module.find_item("Size") else {
            panic!("Size");
        };
        assert_eq!(doc_text(&alias.doc), Some("An alias."));

        let Some(Item::Record(contact)) = module.find_item("Contact") else {
            panic!("Contact");
        };
        assert_eq!(doc_text(&contact.doc), Some("A record."));
        assert_eq!(doc_text(&contact.properties[0].doc), Some("A field."));

        let Some(Item::Record(saved)) = module.find_item("Saved") else {
            panic!("Saved");
        };
        assert_eq!(doc_text(&saved.doc), Some("An action."));
        assert_eq!(doc_text(&saved.properties[0].doc), Some("The saved id."));

        let Some(Item::Union(load_state)) = module.find_item("LoadState") else {
            panic!("LoadState");
        };
        assert_eq!(doc_text(&load_state.doc), Some("A union."));
        assert_eq!(doc_text(&load_state.cases[0].doc), Some("Nothing yet."));
        assert_eq!(doc_text(&load_state.cases[1].doc), Some("Failed."));
        assert_eq!(doc_text(&load_state.cases[1].fields[0].doc), Some("Why."));

        let Some(Item::Value(answer)) = module.find_item("answer") else {
            panic!("answer");
        };
        assert_eq!(doc_text(&answer.doc), Some("A value."));

        let Some(Item::Function(add)) = module.find_item("add") else {
            panic!("add");
        };
        assert_eq!(doc_text(&add.doc), Some("A function."));
        assert_eq!(doc_text(&add.params[0].doc), Some("The count."));

        let Some(Item::Function(badge)) = module.find_item("Badge") else {
            panic!("Badge");
        };
        assert_eq!(doc_text(&badge.doc), Some("An element function."));
        assert_eq!(doc_text(&badge.params[0].doc), Some("The label."));

        let Some(Item::Component(search)) = module.find_item("Search") else {
            panic!("Search");
        };
        assert_eq!(doc_text(&search.doc), Some("A component."));
        assert_eq!(doc_text(&search.props[0].doc), Some("The query hint."));
        assert_eq!(doc_text(&search.emits[0].doc), Some("Fired on change."));
        assert_eq!(doc_text(&search.emits[1].doc), Some("A shared action."));
        assert_eq!(doc_text(&search.state[0].doc), Some("The current query."));
    }

    #[test]
    fn test_lower_carries_docs_onto_synthesized_members() {
        let module = lower_documented(
            r#"type Contact = {
  /// The display name.
  name:string
}

component <Search
  emits {
    /// Fired on change.
    Changed {
      value:string   /// The new text.
    }
  }
/> = {
  state {
    query:string   /// The current query.
  }
  <span />
}
"#,
        );

        // The inline action record of an `emits` entry takes the entry's doc.
        let Some(Item::Record(changed)) = module.find_item("Search.Changed") else {
            panic!("Search.Changed");
        };
        assert_eq!(doc_text(&changed.doc), Some("Fired on change."));
        assert_eq!(doc_text(&changed.properties[0].doc), Some("The new text."));

        // An update record's fields take the docs of the fields they mirror.
        let Some(Item::Record(update)) = module.find_item("Contact.Update") else {
            panic!("Contact.Update");
        };
        assert_eq!(doc_text(&update.doc), None);
        assert_eq!(
            doc_text(&update.properties[0].doc),
            Some("The display name.")
        );

        // So do the cases of a derived property union.
        let Some(Item::Union(property)) = module.find_item("Contact.Property") else {
            panic!("Contact.Property");
        };
        assert_eq!(doc_text(&property.cases[0].doc), Some("The display name."));
    }

    #[test]
    fn test_lower_leaves_undocumented_items_without_docs() {
        let module = lower_documented("// A note.\ntype Size = int\n");
        let Some(Item::TypeAlias(alias)) = module.find_item("Size") else {
            panic!("Size");
        };
        assert_eq!(alias.doc, None);
    }
}

#[cfg(test)]
mod color_literal_tests {
    use super::*;

    #[test]
    fn only_the_trusted_canonical_color_module_resolves_literals_locally() {
        let source = "type Color = { r: float32 g: float32 b: float32 a: float32 }\n\
                      let gray = #dcdcdc\nlet transparent = #00000000";
        let parsed = nx_syntax::parse_str(source, "color.nx");
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        let tree = parsed.tree.unwrap();
        for (trusted, defines_color_type) in [(false, false), (true, false), (true, true)] {
            let module = if trusted {
                lower_with_color_runtime(tree.root(), SourceId::new(0), defines_color_type)
            } else {
                lower(tree.root(), SourceId::new(0))
            };
            assert!(module.diagnostics().is_empty());
            assert_eq!(module.imports.len(), usize::from(!defines_color_type));
            for name in ["gray", "transparent"] {
                let Some(Item::Value(binding)) = module.find_item(name) else {
                    panic!("{name}");
                };
                let Expr::Element { element, .. } = module.expr(binding.value) else {
                    panic!("color element");
                };
                assert_eq!(
                    module.element(*element).tag.as_str(),
                    if defines_color_type {
                        "Color.srgb"
                    } else {
                        "$nxColor.Color.srgb"
                    }
                );
            }
        }
    }

    #[test]
    fn color_literals_lower_to_float32_srgb_elements_and_import_once() {
        let parsed = nx_syntax::parse_str("let a = #f008\nlet b = #FF000088", "colors.nx");
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        let tree = parsed.tree.unwrap();
        let module = lower(tree.root(), SourceId::new(0));
        assert!(module.diagnostics().is_empty());
        assert_eq!(module.imports.len(), 1);
        assert_eq!(module.imports[0].library_path, "@nx/color");
        let values: Vec<_> = module
            .items()
            .iter()
            .filter_map(|item| {
                if let Item::Value(binding) = item {
                    Some(binding.value)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(values.len(), 2);
        for value in values {
            let Expr::Element { element, .. } = module.expr(value) else {
                panic!("color element")
            };
            let element = module.element(*element);
            assert_eq!(element.tag.as_str(), "$nxColor.Color.srgb");
            let names: Vec<_> = element.properties.iter().map(|p| p.key.as_str()).collect();
            assert_eq!(names, ["r", "g", "b", "alpha"]);
            assert!(
                matches!(module.expr(element.properties[3].value), Expr::Literal(Literal::Float32(x)) if x.0 == (136.0_f64 / 255.0) as f32 as f64)
            );
        }
    }

    #[test]
    fn malformed_colors_recover_at_the_following_declaration() {
        for bad in ["#12", "#gg0000", "#ff0000oops"] {
            let source = format!("let bad = {bad}\nlet good = #fff");
            let parsed = nx_syntax::parse_str(&source, "colors.nx");
            assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
            let tree = parsed.tree.unwrap();
            let module = lower(tree.root(), SourceId::new(0));
            assert_eq!(module.diagnostics().len(), 1);
            assert!(module.diagnostics()[0]
                .message
                .starts_with("color-literal:"));
            assert_eq!(module.items().len(), 2);
        }
    }
}

/// Lowers trusted color-library functions. The canonical type module resolves literals locally
/// to avoid importing the library while it is being built; sibling modules use normal imports.
pub fn lower_with_color_runtime(
    root: SyntaxNode,
    source_id: SourceId,
    defines_color_type: bool,
) -> LoweredModule {
    let mut ctx = LoweringContext::new(source_id);
    ctx.color_runtime = true;
    ctx.defines_color_type = defines_color_type;
    ctx.docs = nx_syntax::doc_comments(&root);
    ctx.lower_module(root);
    ctx.finish()
}

/// Lowers a numeric value pattern, or the expression a `where` clause holds in its place, into its
/// terms.
///
/// <para>Nothing is reported here: `||`, `!=` and an expression become
/// [`PatternTerm::Unsupported`], which the checker names with `invalid-constraint`, so a mistake
/// in a constraint is one diagnostic that says what a constraint may use.</para>
pub(crate) fn lower_numeric_pattern(node: SyntaxNode) -> NumericPattern {
    let mut terms = Vec::new();
    if node.kind() == SyntaxKind::NUMERIC_PATTERN {
        for child in node.children_with_tokens() {
            match child.kind() {
                SyntaxKind::FINITE_PATTERN => {
                    if child.text() == "finite" {
                        terms.push(PatternTerm::Finite);
                    } else {
                        terms.push(PatternTerm::Unsupported {
                            kind: UnsupportedTerm::Expression { suggestion: None },
                            span: child.span(),
                            text: SmolStr::new(child.text()),
                        });
                    }
                }
                SyntaxKind::RANGE_PATTERN => terms.push(lower_range_term(child)),
                SyntaxKind::COMPARISON_PATTERN => terms.push(lower_comparison_term(child)),
                _ if child.text() == "||" => {
                    // The term after `||` is kept too, so the pattern's spelling stays whole.
                    terms.push(PatternTerm::Unsupported {
                        kind: UnsupportedTerm::Or,
                        span: child.span(),
                        text: SmolStr::new("||"),
                    });
                }
                _ => {}
            }
        }
    } else {
        terms.push(PatternTerm::Unsupported {
            kind: UnsupportedTerm::Expression {
                suggestion: leading_operand_suggestion(node).map(SmolStr::from),
            },
            span: node.span(),
            text: SmolStr::new(node.text().split_whitespace().collect::<Vec<_>>().join(" ")),
        });
    }
    NumericPattern {
        terms,
        span: node.span(),
    }
}

fn lower_range_term(node: SyntaxNode) -> PatternTerm {
    let start = node.child_by_field("start").map(lower_pattern_bound);
    let end = node.child_by_field("end").map(lower_pattern_bound);
    let inclusive = node
        .child_by_field("operator")
        .is_some_and(|op| op.text() == "..=");
    match (start, end) {
        (Some(start), Some(end)) => PatternTerm::Range {
            start,
            end,
            inclusive,
        },
        _ => unsupported_term(node),
    }
}

fn lower_comparison_term(node: SyntaxNode) -> PatternTerm {
    let op = node.child_by_field("operator").map(|op| op.text());
    let Some(bound) = node.child_by_field("bound").map(lower_pattern_bound) else {
        return unsupported_term(node);
    };
    let op = match op {
        Some("<") => CompareOp::Lt,
        Some("<=") => CompareOp::Le,
        Some(">") => CompareOp::Gt,
        Some(">=") => CompareOp::Ge,
        Some("!=") => {
            return PatternTerm::Unsupported {
                kind: UnsupportedTerm::NotEqual,
                span: node.span(),
                text: SmolStr::new(format!("!= {}", bound.text)),
            }
        }
        _ => return unsupported_term(node),
    };
    PatternTerm::Compare { op, bound }
}

fn unsupported_term(node: SyntaxNode) -> PatternTerm {
    PatternTerm::Unsupported {
        kind: UnsupportedTerm::Expression { suggestion: None },
        span: node.span(),
        text: SmolStr::new(node.text()),
    }
}

/// Reads the `units` clause of a type alias or a union case.
///
/// <para>Validation has reported a name that cannot be a unit, a repeated one, a factor that is not a
/// positive number, and `optional` on a union case; those are left out.</para>
fn lower_units(node: SyntaxNode) -> Option<UnitsClause> {
    let clause = node.child_by_field("units")?;
    let mut units: Vec<UnitDef> = Vec::new();
    for unit in clause.children() {
        let Some(name) = unit.child_by_field("name").map(|name| name.text()) else {
            continue;
        };
        let factor = match unit.child_by_field("factor") {
            None => Some(SmolStr::new("1")),
            Some(factor) => match factor.kind() {
                SyntaxKind::HEX_LITERAL => i64::from_str_radix(&factor.text()[2..], 16)
                    .ok()
                    .map(|value| SmolStr::new(value.to_string())),
                SyntaxKind::INT_LITERAL | SyntaxKind::REAL_LITERAL => {
                    Some(SmolStr::new(factor.text()))
                }
                _ => None,
            },
        };
        let repeated = units.iter().any(|earlier| earlier.name.as_str() == name);
        if let (Some(factor), true, false) = (factor, nx_syntax::is_unit_name(name), repeated) {
            units.push(UnitDef {
                name: Name::new(name),
                factor,
                span: unit.span(),
            });
        }
    }
    let on_alias = node.kind() == SyntaxKind::TYPE_DEFINITION;
    Some(UnitsClause {
        optional: on_alias && clause.child_by_field("optional").is_some(),
        units,
        span: clause.span(),
    })
}

/// Reads a bound: an integer, real or hex literal, possibly preceded by `-`.
fn lower_pattern_bound(node: SyntaxNode) -> PatternBound {
    let (negative, literal) = if node.kind() == SyntaxKind::SIGNED_NUMERIC_LITERAL {
        (
            true,
            node.children()
                .find(|child| child.kind() != SyntaxKind::MINUS)
                .unwrap_or(node),
        )
    } else {
        (false, node)
    };
    // Validation has reported a bound with a unit, so its number is enough.
    let text = nx_syntax::split_suffixed_literal(literal.text())
        .map_or(literal.text(), |(number, _)| number);
    let value = match literal.kind() {
        SyntaxKind::HEX_LITERAL => {
            let digits = text.trim_start_matches("0x").trim_start_matches("0X");
            i64::from_str_radix(digits, 16).ok().map(Literal::Int)
        }
        _ => text.parse::<i64>().ok().map(Literal::Int).or_else(|| {
            text.parse::<f64>()
                .ok()
                .map(|v| Literal::Float(OrderedFloat(v)))
        }),
    };
    let value = value.map(|value| match value {
        Literal::Int(v) if negative => Literal::Int(v.wrapping_neg()),
        Literal::Float(v) if negative => Literal::Float(OrderedFloat(-v.0)),
        other => other,
    });
    PatternBound {
        value,
        text: SmolStr::new(if negative {
            format!("-{text}")
        } else {
            text.to_string()
        }),
        span: node.span(),
    }
}

/// The pattern a `where` clause meant when it wrote an operand: `value >= 1` is `>= 1`, and
/// `value > 0 && value < 1` is `> 0 && < 1`. `None` for anything else.
fn leading_operand_suggestion(node: SyntaxNode) -> Option<String> {
    let node = if matches!(node.kind(), SyntaxKind::VALUE_EXPRESSION) {
        node.children().next()?
    } else {
        node
    };
    if node.kind() != SyntaxKind::BINARY_EXPRESSION {
        return None;
    }
    let op = node.child_by_field("operator")?.text();
    let left = node.child_by_field("left")?;
    let right = node.child_by_field("right")?;
    match op {
        "&&" => Some(format!(
            "{} && {}",
            leading_operand_suggestion(left)?,
            leading_operand_suggestion(right)?
        )),
        "<" | "<=" | ">" | ">=" => {
            let operand = left.text().trim();
            if !operand.chars().all(|c| c.is_alphanumeric() || c == '_') {
                return None;
            }
            let bound = right.text().trim();
            let numeric = bound
                .trim_start_matches('-')
                .chars()
                .all(|c| c.is_ascii_hexdigit() || matches!(c, '.' | 'x' | 'X' | 'e' | 'E' | '+'));
            numeric.then(|| format!("{op} {bound}"))
        }
        _ => None,
    }
}
