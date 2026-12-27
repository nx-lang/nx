//! Spreads, `<Box ...look padding=24 />`, and `props`, the value of a declaration's props.
//!
//! <para>A spread sets one property for each field its operand's type has, so what it means takes
//! that type. It stays one entry of its element's property paths while they are checked, and each
//! field it sets is checked as a property written there would be. What the rewrite after checking
//! needs is recorded: the fields, and an expression for each, which does not exist yet and is
//! promised its id here so that everything the checker records about a value works for it.</para>

use super::{ElementBindingSpec, InferenceContext, PathEntry, PropertyPath};
use crate::ty::{read_type, NamedType, Type};
use la_arena::RawIdx;
use nx_diagnostics::TextSpan;
use nx_hir::{ast, ExprId, Name, RecordKind, PROPS_VALUE_NAME};
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::LazyLock;

/// What stands for an expression that is made after checking. Nothing a source can write.
static MADE_EXPR: LazyLock<ast::Expr> =
    LazyLock::new(|| ast::Expr::Ident(Name::new("$spread-field")));

/// The value of one field of a spread, `look.padding`, which is made after checking.
#[derive(Debug, Clone)]
pub struct SpreadRead {
    /// The spread's operand.
    pub operand: ExprId,
    /// The field that is read from it.
    pub field: Name,
    /// The spread.
    pub span: TextSpan,
}

/// The expressions checking promised ids to, the first of them right after the module's own.
#[derive(Debug, Clone, Default)]
pub struct SpreadReads {
    reads: Vec<SpreadRead>,
    ids: FxHashMap<(ExprId, Name), ExprId>,
}

impl SpreadReads {
    /// Every promised expression with its id, in the order the module has to make them.
    pub fn iter(&self) -> impl Iterator<Item = (ExprId, &SpreadRead)> {
        self.reads
            .iter()
            .map(|read| (self.ids[&(read.operand, read.field.clone())], read))
    }
}

/// What one spread sets, for the rewrite after checking and for an editor.
#[derive(Debug, Clone)]
pub struct SpreadSite {
    /// The whole spread, from its dots.
    pub span: TextSpan,
    /// Whether the operand is the bare `props`, whose fields are read as the props themselves.
    pub is_props: bool,
    /// Whether the operand may be empty, and then sets nothing.
    pub optional: bool,
    /// The operand's type without its occurrence.
    pub ty: Type,
    /// For an update record, its property union, whose cases `changed` gives.
    pub property_union: Option<Type>,
    /// The fields that set a property, those that something later always replaces left out.
    pub fields: Vec<SpreadField>,
    /// The fields left out of `fields`, since something later always sets their properties.
    pub replaced: Vec<OperandField>,
    /// The fields that no property of the element takes.
    pub not_set: Vec<Name>,
}

/// One field that a spread sets a property from.
#[derive(Debug, Clone)]
pub struct SpreadField {
    pub name: Name,
    /// The type of the field, which is not always the property's.
    pub ty: Type,
    /// The value, one of [`SpreadReads`].
    pub value: ExprId,
    /// When the field counts.
    pub presence: FieldPresence,
}

/// When a field of a spread sets its property.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldPresence {
    /// Always, unless the whole operand is empty.
    Always,
    /// When an update record holds a value for it.
    Held,
    /// When an update record holds it, with a value or cleared.
    Changed,
}

/// A spread as the checker sees it before it knows the element's properties.
#[derive(Clone)]
pub(super) struct SpreadOperand {
    /// `...look`, for messages.
    label: String,
    span: TextSpan,
    is_props: bool,
    optional: bool,
    ty: Type,
    property_union: Option<Type>,
    /// `None` when the operand has no fields to spread, which is reported.
    fields: Option<Vec<OperandField>>,
}

/// A field of a spread's operand.
#[derive(Debug, Clone)]
pub struct OperandField {
    pub name: Name,
    pub ty: Type,
    /// When it has a value to set.
    pub presence: FieldPresence,
}

/// Which properties the spreads of an element set.
#[derive(Default)]
pub(super) struct ResolvedSpreads {
    /// Each spread's operand, and the fields that set a property of the element.
    spreads: FxHashMap<ExprId, ResolvedSpread>,
}

struct ResolvedSpread {
    /// False when the operand's type is not known, so anything may be set.
    known: bool,
    optional: bool,
    fields: Vec<OperandField>,
}

impl ResolvedSpreads {
    /// Whether the spread of `operand` sets `name` whatever its value.
    fn always_sets(&self, operand: ExprId, name: &Name) -> bool {
        self.spreads.get(&operand).is_some_and(|spread| {
            !spread.optional
                && spread
                    .fields
                    .iter()
                    .any(|field| field.name == *name && field.presence == FieldPresence::Always)
        })
    }

    /// Whether `path` is known to set `name`, or holds a spread of which nothing is known.
    pub(super) fn supplies(&self, path: &PropertyPath, name: &Name) -> bool {
        path.entries.iter().any(|entry| match entry {
            PathEntry::Written(property) => property.key == *name,
            PathEntry::Spread(operand) => {
                self.always_sets(*operand, name)
                    || self
                        .spreads
                        .get(operand)
                        .is_some_and(|spread| !spread.known)
            }
        })
    }

    /// Whether an entry after `index` in `path` always sets `name`, and the first spread that does
    /// when no written property does.
    fn replaced_after(&self, path: &PropertyPath, index: usize, name: &Name) -> Replaced {
        let mut spread = None;
        for entry in &path.entries[index + 1..] {
            match entry {
                PathEntry::Written(property) if property.key == *name => return Replaced::Written,
                PathEntry::Spread(operand) if self.always_sets(*operand, name) => {
                    spread = spread.or(Some(*operand));
                }
                _ => {}
            }
        }
        spread.map_or(Replaced::No, Replaced::BySpread)
    }
}

enum Replaced {
    No,
    Written,
    BySpread(ExprId),
}

/// The component or element function whose `props` is in scope.
pub(super) struct PropsScope {
    /// Its name.
    name: Name,
    /// The depth of the scope its props are bound in.
    depth: usize,
    /// The inherited props, in order.
    inherited: Vec<Name>,
    /// The inherited props that something reads or passes on.
    used: FxHashSet<Name>,
    /// The props whose plain name a state field took.
    hidden: FxHashSet<Name>,
    /// The props that a `...props` passes to an element whose body content replaces them, with that
    /// element.
    replaced_by_content: FxHashMap<Name, Name>,
}

impl<'a> InferenceContext<'a> {
    /// An expression of the module, or what stands for one that is made after checking.
    pub(super) fn expr(&self, id: ExprId) -> &'a ast::Expr {
        if self.spread_read(id).is_some() {
            &MADE_EXPR
        } else {
            self.module.raw_module().expr(id)
        }
    }

    /// Where an expression is written; for one that is made after checking, where its spread is.
    pub(super) fn expr_span(&self, id: ExprId) -> TextSpan {
        match self.spread_read(id) {
            Some(read) => read.span,
            None => self.module.raw_module().expr_span(id),
        }
    }

    /// The promised expression `id` is, if it is one.
    pub(super) fn spread_read(&self, id: ExprId) -> Option<&SpreadRead> {
        let index = u32::from(id.into_raw()) as usize;
        let made = index.checked_sub(self.module.raw_module().exprs().len())?;
        self.spread_reads.reads.get(made)
    }

    /// The id promised to the read of `field` from the spread of `operand`.
    fn promise_read(&mut self, operand: ExprId, field: &Name, span: TextSpan) -> ExprId {
        let key = (operand, field.clone());
        if let Some(id) = self.spread_reads.ids.get(&key) {
            return *id;
        }
        let index = self.module.raw_module().exprs().len() + self.spread_reads.reads.len();
        let id = ExprId::from_raw(RawIdx::from(index as u32));
        self.spread_reads.reads.push(SpreadRead {
            operand,
            field: field.clone(),
            span,
        });
        self.spread_reads.ids.insert(key, id);
        id
    }

    /// Starts a declaration that has `props`, whose props are bound in the current scope.
    pub(super) fn enter_props_scope(
        &mut self,
        name: &Name,
        inherited: Vec<Name>,
    ) -> Option<PropsScope> {
        self.props_scope.replace(PropsScope {
            name: name.clone(),
            depth: self.env.scope_depth(),
            inherited,
            used: FxHashSet::default(),
            hidden: FxHashSet::default(),
            replaced_by_content: FxHashMap::default(),
        })
    }

    /// Binds `props`, once every prop has its value.
    pub(super) fn bind_props_value(&mut self, type_params: &[Name]) {
        let Some(scope) = self.props_scope.as_ref() else {
            return;
        };
        let record = nx_hir::props_record_name(scope.name.as_str());
        let ty = match self.resolve_named_type(&record, &mut FxHashSet::default()) {
            Type::Named(named) if !type_params.is_empty() => {
                let args = type_params
                    .iter()
                    .filter_map(|param| {
                        let ty = self.type_parameter_scope.get(param)?;
                        Some((param.clone(), ty.clone()))
                    })
                    .collect();
                Type::Named(named.with_args(args))
            }
            ty => ty,
        };
        self.env.bind(Name::new(PROPS_VALUE_NAME), ty);
    }

    /// Records that a state field took a name, so that the name no longer reads the prop.
    pub(super) fn hide_prop(&mut self, name: &Name) {
        if let Some(scope) = self.props_scope.as_mut() {
            scope.hidden.insert(name.clone());
        }
    }

    /// Leaves the declaration, and reports the inherited props that went nowhere at `base_span`.
    pub(super) fn leave_props_scope(
        &mut self,
        previous: Option<PropsScope>,
        base: Option<(&Name, TextSpan)>,
    ) {
        let Some(scope) = std::mem::replace(&mut self.props_scope, previous) else {
            return;
        };
        let Some((base, base_span)) = base else {
            return;
        };
        let unused = scope
            .inherited
            .iter()
            .filter(|name| !scope.used.contains(*name))
            .collect::<Vec<_>>();
        if unused.is_empty() {
            return;
        }
        if let [content] = unused.as_slice() {
            if let Some(element) = scope.replaced_by_content.get(*content) {
                self.warn(
                    "unused-inherited-prop",
                    format!(
                        "'{}' accepts `{content}` from '{base}', but the value goes nowhere: the \
                         content of `<{element}>` replaces it; put `{{{content}}}` in that content",
                        scope.name,
                    ),
                    base_span,
                );
                return;
            }
        }
        let by_content = unused
            .iter()
            .filter_map(|name| Some((name, scope.replaced_by_content.get(*name)?)))
            .map(|(name, element)| format!("; the content of `<{element}>` replaces `{name}`"))
            .collect::<String>();
        let unused = unused
            .into_iter()
            .map(|name| format!("`{name}`"))
            .collect::<Vec<_>>();
        let (verb, them) = if unused.len() == 1 {
            ("goes", "it")
        } else {
            ("go", "them")
        };
        self.warn(
            "unused-inherited-prop",
            format!(
                "'{}' accepts {} from '{base}', but {} {verb} nowhere: pass {them} on with \
                 `...props` on an element that takes {them}, or read {them}{by_content}",
                scope.name,
                spelled_list(&unused),
                if unused.len() == 1 {
                    "the value"
                } else {
                    "the values"
                },
            ),
            base_span,
        );
    }

    /// Whether `expr` is `props`, the value of the props of the declaration being checked.
    pub(super) fn is_props_value(&self, expr: ExprId) -> bool {
        matches!(self.expr(expr), ast::Expr::Ident(name) if name.as_str() == PROPS_VALUE_NAME)
            && self.props_scope.as_ref().is_some_and(|scope| {
                self.env.binding_depth(&Name::new(PROPS_VALUE_NAME)) == Some(scope.depth)
            })
    }

    /// Whether the plain `name` reads the prop of that name here.
    fn reads_prop(&self, name: &Name) -> bool {
        self.props_scope.as_ref().is_some_and(|scope| {
            !scope.hidden.contains(name) && self.env.binding_depth(name) == Some(scope.depth)
        })
    }

    /// Records a read of `name`, which uses the prop when it is one.
    pub(super) fn record_prop_name_use(&mut self, name: &Name) {
        if self.reads_prop(name) {
            self.use_prop(name);
        }
    }

    fn use_prop(&mut self, name: &Name) {
        if let Some(scope) = self.props_scope.as_mut() {
            if scope.inherited.contains(name) {
                scope.used.insert(name.clone());
            }
        }
    }

    /// Records `props` used as a value of its own, which uses every prop.
    pub(super) fn record_props_value_use(&mut self, expr: ExprId, ty: &Type) {
        if let Some(scope) = self.props_scope.as_mut() {
            scope.used.extend(scope.inherited.iter().cloned());
        }
        let Type::Named(named) = ty else {
            return;
        };
        let named = named.clone();
        let fields = self
            .fields_of(&named)
            .unwrap_or_default()
            .into_iter()
            .map(|field| (field.name, field.ty))
            .collect();
        self.props_values.insert(expr, fields);
    }

    /// Types `props.name`, a read of that prop alone, or gives `None` for any other member access.
    pub(super) fn infer_props_member(
        &mut self,
        expr: ExprId,
        base: ExprId,
        member: &Name,
        span: TextSpan,
    ) -> Option<Type> {
        if !self.is_props_value(base) {
            return None;
        }
        let props = self.env.lookup(&Name::new(PROPS_VALUE_NAME))?.clone();
        self.env.set_expr_type(base, props.clone());
        let ty = self.infer_member_access(base, &props, member, span);
        if !ty.is_error() {
            self.use_prop(member);
            self.props_reads.insert(expr, member.clone());
        }
        Some(ty)
    }

    /// Infers the operand of a spread, and gives the entry it is in its element's paths.
    pub(super) fn infer_spread(
        &mut self,
        operand: ExprId,
        braced: bool,
        span: TextSpan,
    ) -> PathEntry {
        let is_props_value = self.is_props_value(operand);
        let is_props = is_props_value && !braced;
        let ty = if is_props {
            let props = self.env.lookup(&Name::new(PROPS_VALUE_NAME)).cloned();
            let props = props.unwrap_or(Type::Error);
            self.env.set_expr_type(operand, props.clone());
            props
        } else {
            self.infer_expr(operand)
        };
        let label = match self.spread_path(operand) {
            Some(path) if braced => format!("`...{{{path}}}`"),
            Some(path) => format!("`...{path}`"),
            None => "`...{…}`".to_string(),
        };
        let unknown = ty.item().is_error();
        if unknown {
            self.note_unknown_spread(operand, &label);
        }
        let mut property_union = None;
        let fields = if is_props_value && braced {
            self.error(
                "braced-props-spread",
                "Write `...props`, without the braces: it passes on the props that the element has"
                    .to_string(),
                span,
            );
            None
        } else {
            match ty.item() {
                _ if unknown => None,
                Type::Named(named) if !ty.admits_many() => {
                    let named = named.clone();
                    let fields = self.fields_of(&named);
                    if fields.is_some() {
                        property_union = self.update_property_union(&named);
                    }
                    fields
                }
                _ => None,
            }
        };
        if fields.is_none() && !unknown && !(is_props_value && braced) {
            let found = if *ty.item() == Type::never() {
                "is always empty".to_string()
            } else {
                format!("is `{ty}`")
            };
            self.error(
                "spread-needs-a-record",
                format!(
                    "A spread needs a record, whose fields it sets as properties; the value of \
                     {label} {found}"
                ),
                span,
            );
        }
        let fields = fields.map(|fields| {
            fields
                .into_iter()
                .map(|mut field| {
                    if let Some(ty) = self.narrowed_field(operand, is_props, &field.name) {
                        field.ty = ty;
                    }
                    field
                })
                .collect()
        });
        let occurrence = ty.occurrence();
        self.spread_operands.insert(
            operand,
            SpreadOperand {
                label,
                span,
                is_props,
                optional: occurrence.admits_zero(),
                ty: ty.item().clone(),
                property_union,
                fields,
            },
        );
        PathEntry::Spread(operand)
    }

    /// Keeps what to report for a spread whose operand has no known type, unless something else is
    /// reported: which properties it sets is not known, so the rewrite can't write them.
    fn note_unknown_spread(&mut self, operand: ExprId, label: &str) {
        let message = if let Some(name) = self.type_named_by(operand) {
            format!("A spread needs a value, and `{name}` is a type")
        } else {
            let fix = match self.expr(operand) {
                ast::Expr::Call { .. } => "add a result type to the function",
                _ => "add a type annotation where it is declared",
            };
            format!(
                "Nothing says which properties {label} sets: the type of its value is not known \
                 here; {fix}"
            )
        };
        self.unknown_spreads.insert(operand, message);
    }

    /// The type that a path names or starts with: `Look`, `ui.Look`, `Look.Update`, and the state type for
    /// `State.look`.
    fn type_named_by(&self, path: ExprId) -> Option<Name> {
        let name = self.flattened_expr_name(path)?;
        let declared = name.as_str();
        let declared = declared.strip_suffix(".Update").unwrap_or(declared);
        let declared = declared.strip_suffix(".Props").unwrap_or(declared);
        if self.visible_type_names().contains(&Name::new(declared)) {
            return Some(name);
        }
        match self.expr(path) {
            ast::Expr::Member { base, .. } => self.type_named_by(*base),
            _ => None,
        }
    }

    /// The type a presence test narrowed a field of a spread's operand to: `note` inside
    /// `if look.note? { … }`, and inside `if note? { … }` for the prop of that name.
    fn narrowed_field(&self, operand: ExprId, is_props: bool, field: &Name) -> Option<Type> {
        let mut path = self.expr_path(operand)?;
        path.push(field.clone());
        self.narrowed_type(&path).or_else(|| {
            (is_props && self.reads_prop(field))
                .then(|| self.narrowed_type(std::slice::from_ref(field)))
                .flatten()
        })
    }

    /// How a spread's operand is written, when it is a name or a dotted path.
    fn spread_path(&self, operand: ExprId) -> Option<String> {
        match self.expr(operand) {
            ast::Expr::Ident(name) => Some(name.to_string()),
            ast::Expr::EnvRead { name, .. } => Some(format!("env.{name}")),
            ast::Expr::Member { base, member, .. } => {
                Some(format!("{}.{member}", self.spread_path(*base)?))
            }
            _ => None,
        }
    }

    /// The fields of a record, in order, each at the type a read of it has.
    fn fields_of(&mut self, named: &NamedType) -> Option<Vec<OperandField>> {
        let shape = self.record_shape_of(named).ok().flatten()?;
        let is_update = matches!(shape.record.kind, RecordKind::Update { .. });
        let base = Type::Named(named.clone());
        let span = shape.record.span;
        Some(
            shape
                .fields
                .iter()
                .map(|field| {
                    let ty = self.infer_item_member_access(&base, &field.name, span);
                    // A field that an update record holds but can't clear always has a value.
                    let (ty, presence) = match (is_update, field.optional) {
                        (false, _) => (ty, FieldPresence::Always),
                        (true, true) => (read_type(&ty, true), FieldPresence::Changed),
                        (true, false) => {
                            let held = ty.with_occurrence(ty.occurrence().without_zero());
                            (held, FieldPresence::Held)
                        }
                    };
                    OperandField {
                        name: field.name.clone(),
                        ty,
                        presence,
                    }
                })
                .collect(),
        )
    }

    fn update_property_union(&mut self, named: &NamedType) -> Option<Type> {
        let target = self
            .record_definition_for(named)
            .and_then(|record| record.update_target().cloned())?;
        Some(self.property_union_of_update(named, &target))
    }

    /// Decides which properties of the element each of its spreads sets, and records them for the
    /// rewrite.
    ///
    /// <para>`spec` is `None` for an element that nothing declares, where any name is a property.
    /// `body` is the property that the element's body content supplies, which a spread's field of
    /// that name gives way to.</para>
    pub(super) fn resolve_spreads(
        &mut self,
        paths: &[PropertyPath],
        spec: Option<&ElementBindingSpec>,
        element: &Name,
        body: Option<&Name>,
    ) -> ResolvedSpreads {
        let mut order = Vec::new();
        let mut resolved = ResolvedSpreads::default();
        for operand in paths.iter().flat_map(PropertyPath::spreads) {
            if resolved.spreads.contains_key(&operand) {
                continue;
            }
            let Some(spread) = self.spread_operands.get(&operand).cloned() else {
                continue;
            };
            let known = spread.fields.is_some();
            let fields = self.properties_set(&spread, spec, element);
            order.push((operand, spread.clone()));
            resolved.spreads.insert(
                operand,
                ResolvedSpread {
                    known,
                    optional: spread.optional,
                    fields,
                },
            );
        }
        if order.is_empty() {
            return resolved;
        }

        for (operand, spread) in order {
            let fields = resolved.spreads[&operand].fields.clone();
            let not_set = spread
                .fields
                .iter()
                .flatten()
                .filter(|field| !fields.iter().any(|set| set.name == field.name))
                .map(|field| field.name.clone())
                .collect();
            let mut set = Vec::new();
            let mut replaced = Vec::new();
            for field in fields {
                let is_replaced = paths.iter().all(|path| {
                    path.position_of_spread(operand).is_none_or(|index| {
                        !matches!(
                            resolved.replaced_after(path, index, &field.name),
                            Replaced::No
                        )
                    })
                });
                let is_body = body == Some(&field.name);
                // A prop that the element sets itself is one its author thought of. Body content
                // isn't: it says nothing about the content that the component inherits.
                if spread.is_props {
                    if !is_body {
                        self.use_prop(&field.name);
                    } else if let Some(scope) = self.props_scope.as_mut() {
                        let replaced = &mut scope.replaced_by_content;
                        replaced.insert(field.name.clone(), element.clone());
                    }
                }
                if is_replaced || is_body {
                    replaced.push(field);
                    continue;
                }
                let value = self.promise_read(operand, &field.name, spread.span);
                self.env.set_expr_type(value, field.ty.clone());
                if let Some(spec) = spec {
                    self.check_spread_field(&spread, &field, value, spec, element);
                }
                set.push(SpreadField {
                    name: field.name,
                    ty: field.ty,
                    value,
                    presence: field.presence,
                });
            }
            self.spread_sites.insert(
                operand,
                SpreadSite {
                    span: spread.span,
                    is_props: spread.is_props,
                    optional: spread.optional,
                    ty: spread.ty,
                    property_union: spread.property_union,
                    fields: set,
                    replaced,
                    not_set,
                },
            );
        }
        self.report_replaced_properties(paths, &resolved, element);
        resolved
    }

    /// The fields of a spread that are properties of the element. Those that aren't are reported,
    /// unless the spread is `...props`, which passes on what fits.
    fn properties_set(
        &mut self,
        spread: &SpreadOperand,
        spec: Option<&ElementBindingSpec>,
        element: &Name,
    ) -> Vec<OperandField> {
        let fields = spread.fields.clone().unwrap_or_default();
        let Some(spec) = spec else {
            return fields;
        };
        let (set, other): (Vec<_>, Vec<_>) = fields.into_iter().partition(|field| {
            spec.properties.contains_key(&field.name)
                && !spec.handler_properties.contains(&field.name)
                && !spec.type_parameters.contains(&field.name)
        });
        if spread.is_props {
            if set.is_empty() && spread.fields.is_some() {
                self.error(
                    "spread-passes-nothing",
                    format!(
                        "`...props` passes nothing to '{element}', which has no property with the \
                         name of a prop of '{}'",
                        self.props_scope
                            .as_ref()
                            .map_or("this declaration", |scope| scope.name.as_str())
                    ),
                    spread.span,
                );
            }
            return set;
        }
        if !other.is_empty() {
            let names = other
                .iter()
                .map(|field| format!("`{}`", field.name))
                .collect::<Vec<_>>();
            let handlers = other
                .iter()
                .filter(|field| spec.handler_properties.contains(&field.name))
                .map(|field| format!("`{}`", field.name))
                .collect::<Vec<_>>();
            let hint = match handlers.len() {
                0 => String::new(),
                1 => format!("; {} is a handler, which a spread can't set", handlers[0]),
                _ => format!(
                    "; {} are handlers, which a spread can't set",
                    spelled_list(&handlers)
                ),
            };
            self.error(
                "unknown-spread-field",
                format!(
                    "{} holds {}, but '{element}' has no such {}{hint}",
                    spread.label,
                    spelled_list(&names),
                    if names.len() == 1 {
                        "property"
                    } else {
                        "properties"
                    },
                ),
                spread.span,
            );
        }
        set
    }

    /// Checks one field of a spread as the property it sets.
    fn check_spread_field(
        &mut self,
        spread: &SpreadOperand,
        field: &OperandField,
        value: ExprId,
        spec: &ElementBindingSpec,
        element: &Name,
    ) {
        let Some(expected) = spec.properties.get(&field.name) else {
            return;
        };
        let context = format!(
            "Property '{}' on '{element}', which {} sets,",
            field.name, spread.label
        );
        if let Some(param) = expected.unspecified_parameter.as_ref() {
            if !self.type_satisfies_expected(&field.ty, &expected.ty) {
                self.error(
                    "type-parameter-not-specified",
                    format!(
                        "{context} is typed by '{param}', which was not specified; add \
                         {param}=<type>"
                    ),
                    spread.span,
                );
                return;
            }
        }
        if field.presence == FieldPresence::Changed
            && !field.ty.is_error()
            && !expected.ty.is_error()
            && !expected.ty.admits_zero()
        {
            self.error(
                "property-type-mismatch",
                format!(
                    "{context} may be empty, since the update record can clear it, and it expects \
                     {}",
                    expected.ty
                ),
                spread.span,
            );
            return;
        }
        self.check_typed_binding_for(
            Some(value),
            &field.ty,
            &expected.ty,
            spread.span,
            "property-type-mismatch",
            context,
            field.name.as_str(),
        );
    }

    /// Reports each written property that a later spread replaces on every path, so that it can
    /// never count.
    fn report_replaced_properties(
        &mut self,
        paths: &[PropertyPath],
        resolved: &ResolvedSpreads,
        element: &Name,
    ) {
        // By the value, which one entry of the list has: whether any path lets it stand, and
        // otherwise the spread that replaces it.
        let mut stands: FxHashMap<ExprId, Option<ExprId>> = FxHashMap::default();
        let mut written = Vec::new();
        for path in paths {
            for (index, entry) in path.entries.iter().enumerate() {
                let PathEntry::Written(property) = entry else {
                    continue;
                };
                let by = match resolved.replaced_after(path, index, &property.key) {
                    Replaced::BySpread(operand) => Some(operand),
                    // Written twice is an error of its own.
                    Replaced::No | Replaced::Written => None,
                };
                stands
                    .entry(property.value)
                    .and_modify(|known| *known = known.and(by))
                    .or_insert_with(|| {
                        written.push(property.clone());
                        by
                    });
            }
        }
        for property in written {
            let Some(operand) = stands[&property.value] else {
                continue;
            };
            let label = self.spread_operands[&operand].label.clone();
            self.error(
                "replaced-property",
                format!(
                    "Property '{}' on '{element}' never counts, since {label} comes later and \
                     always sets it; write the property after the spread to change it",
                    property.key
                ),
                property.span,
            );
        }
    }
}

/// `a`, `a and b`, or `a, b and c`.
fn spelled_list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [only] => only.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}
