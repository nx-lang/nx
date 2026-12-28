//! Values in parentheses: `(10, 20)` where a `Point` is expected, `Point(10, 20)` anywhere, and
//! `rotate(45)` where a `Transform` is.
//!
//! <para>Only a type declared with parentheses is constructed so. Values without a name, and a name
//! that no visible function has, say nothing by themselves of what they are. They are left pending
//! like a number with a unit, and the walk that gives those their meaning, in `units.rs`, gives
//! these the record or the case that their place expects. Each value is then checked at its field,
//! where the same walk may go on. What was constructed is recorded for the rewrite after
//! checking, which leaves the element that names the fields.</para>

use super::{CaseField, ContextualResolution, InferenceContext, UnionEntry, UnitSite};
use crate::ty::{read_type, NamedType, Type, UnionType};
use nx_diagnostics::{Diagnostic, Label, TextSpan};
use nx_hir::ast;
use nx_hir::{ExprId, Item, Name, PreparedNamespace, RecordDef, UnionCaseDef};

/// A record or a union's case that was written by position.
#[derive(Debug, Clone, PartialEq)]
pub struct Construction {
    /// What it constructs.
    pub target: ConstructionTarget,
    /// The type of the value.
    pub ty: Type,
    /// The field that each value fills, in written order.
    pub fields: Vec<Name>,
    /// Whether the record's or the case's name is written, as in `Point(10, 20)`.
    pub named: bool,
}

/// The declaration that a [`Construction`] is of.
#[derive(Debug, Clone, PartialEq)]
pub enum ConstructionTarget {
    /// A record, by its type.
    Record(NamedType),
    /// A union's case.
    Case(ContextualResolution),
}

/// What became of an expression that may be a construction.
#[derive(Debug, Clone)]
pub(super) enum ConstructionState {
    Built(Construction),
    /// Reported, with the type that the value would have had.
    Rejected(Type),
}

/// The binding being checked, for a message about the value that is written there.
#[derive(Debug, Clone)]
pub(super) struct BindingPlace {
    /// The whole value.
    expr: ExprId,
    /// What a message calls the place, such as `Property 'at' on 'Dot'`.
    context: String,
    /// The property that the value is written at.
    property: Option<String>,
    /// The type expected there.
    expected: Type,
}

/// The first error that a call by position reported about itself, by which a hint finds it again.
type CallError = (String, String, TextSpan);

/// The errors of calls whose function has the name of a case, and what to add to them.
#[derive(Debug, Default)]
pub(super) struct CallErrors {
    first: rustc_hash::FxHashMap<ExprId, CallError>,
    hints: rustc_hash::FxHashMap<CallError, String>,
}

/// A record or case declared with parentheses, as a construction sees it.
struct Positional {
    target: ConstructionTarget,
    ty: Type,
    /// The name in messages: `Point` or `Transform.rotate`.
    shown: String,
    fields: Vec<CaseField>,
}

impl InferenceContext<'_> {
    // ---- What inference reaches ----

    /// The type of the values in parentheses `expr`: what an earlier visit made of them, or pending.
    pub(super) fn infer_construct(&mut self, expr: ExprId, args: &[ExprId]) -> Type {
        self.constructed_type(expr).unwrap_or_else(|| {
            for arg in args {
                self.infer_for_site(*arg);
            }
            Type::PendingUnits
        })
    }

    fn constructed_type(&self, expr: ExprId) -> Option<Type> {
        Some(match self.constructions.get(&expr)? {
            ConstructionState::Built(construction) => construction.ty.clone(),
            ConstructionState::Rejected(ty) => ty.clone(),
        })
    }

    /// The type of the call `expr` when it constructs something, or may do so where a union is
    /// expected. `None` for a call of a function.
    pub(super) fn infer_construction_call(
        &mut self,
        expr: ExprId,
        func: ExprId,
        args: &[ExprId],
        span: TextSpan,
    ) -> Option<Type> {
        if let Some(ty) = self.constructed_type(expr) {
            return Some(ty);
        }
        let name = self.flattened_expr_name(func)?;
        let Some((root, _)) = name.as_str().split_once('.') else {
            let is_callable = self.env.lookup(&name).is_some_and(|ty| {
                let item = ty.item();
                item.is_error() || item.is_any_function() || item.function_parts().is_some()
            });
            if is_callable {
                return None;
            }
            return Some(self.infer_construct(expr, args));
        };

        if self.env.lookup(&Name::new(root)).is_some() {
            return None;
        }
        if self.resolve_record_definition(&name).is_some() {
            self.infer_construct(expr, args);
            return Some(self.construct_record_named(expr, &name, args, span));
        }
        self.resolve_union_case_alias(&name);
        let (entry, case) = self.union_case_from_qualified_name(&name)?;
        let (entry, case) = (entry.clone(), case.clone());
        self.infer_construct(expr, args);
        let form = match case.fields.is_empty() {
            true => name.to_string(),
            false => format!("<{name} ... />"),
        };
        Some(self.construct_case(expr, &entry, &case, &form, args, span))
    }

    // ---- What a place makes of it ----

    /// Constructs what `site` expects from the values `args`, or reports that it can't be.
    pub(super) fn resolve_values(
        &mut self,
        expr: ExprId,
        args: &[ExprId],
        span: TextSpan,
        site: &UnitSite,
    ) -> Type {
        let written = self.written_values(args);
        let ty = match site {
            UnitSite::Type(Type::Error) => return self.abandon_construction(expr, args),
            UnitSite::Type(Type::Parameter(_)) => None,
            UnitSite::Type(ty) => Some(ty.clone()),
            _ => None,
        };
        let Some(ty) = ty else {
            let fix = match self.positional_record_for(args) {
                Some(example) => format!(
                    "add a type annotation, as in `let p: {example} = {written}`, or the type's \
                     name, as in `{example}{written}`"
                ),
                None => "add a type annotation, or the type's name before the parentheses".into(),
            };
            self.error(
                "construction-without-type",
                format!("Nothing here says what the values in `{written}` are; {fix}"),
                span,
            );
            return self.abandon_construction(expr, args);
        };

        if let Type::Named(named) = &ty {
            if let Some(record) = self.record_definition_for(named) {
                if record.positional {
                    return match self.positional_record(named.clone(), &record, None) {
                        Some(positional) => self.construct(expr, positional, args, span, false),
                        None => self.abandon_construction(expr, args),
                    };
                }
                let message = if record.is_abstract {
                    format!(
                        "'{ty}' is abstract, so `{written}` needs the name of a type that extends \
                         it"
                    )
                } else {
                    format!(
                        "'{ty}' is not declared with `( )`, so its values need the names of their \
                         fields; write `<{} ... />`",
                        named.name
                    )
                };
                self.error("construction-type-mismatch", message, span);
                return self.abandon_construction(expr, args);
            }
        }

        let message = match &ty {
            Type::Union(union) => {
                let union = union.clone();
                self.unnamed_case_message(&union, None, &written)
            }
            Type::UnionCase(case) => {
                let only = case.case.clone();
                self.union_entry_for(&case.union, case.origin())
                    .map(UnionEntry::shape)
                    .map(|union| self.unnamed_case_message(&union, Some(&only), &written))
                    .unwrap_or_default()
            }
            _ => {
                let place = self.binding_place.as_ref();
                let expects = match place {
                    Some(place) => format!("{} expects {}", place.context, place.expected),
                    None => format!("A value of type {ty} is expected here"),
                };
                if place.is_some_and(|place| place.expected.admits_many()) {
                    let items: Vec<_> = args.iter().map(|arg| self.written(*arg)).collect();
                    format!(
                        "{expects}; several values are written in braces, without commas: \
                         `{{{}}}`",
                        items.join(" ")
                    )
                } else {
                    format!("{expects}, and `{written}` is {} values", args.len())
                }
            }
        };
        self.error("construction-type-mismatch", message, span);
        self.abandon_construction(expr, args)
    }

    /// Why `written`, values without a name, is no case of `union`, or not the one case `only`.
    fn unnamed_case_message(
        &mut self,
        union: &UnionType,
        only: Option<&Name>,
        written: &str,
    ) -> String {
        let shown = self.display_union_name(union);
        let Some(entry) = self.union_entry_for(&union.name, union.origin()).cloned() else {
            return format!("`{written}` is not a '{shown}'");
        };
        // At a binding the values were read at the implicit case's field already.
        if let Some(site) = self.implicit_site(&Type::Union(union.clone())) {
            if self.positional_site(site.field_ty()) && only.is_none() {
                let form = self.implicit_case_form(&entry, &site, written);
                return format!(
                    "An operator does not read `{written}` as `{}`; write `{form}`",
                    site.case_name()
                );
            }
        }
        let cases = entry.def.cases.iter();
        let cases: Vec<&UnionCaseDef> = cases
            .filter(|case| only.is_none_or(|only| case.name == *only))
            .collect();
        let positional: Vec<String> = cases
            .iter()
            .filter(|case| case.positional)
            .map(|case| format!("`{}(…)`", case.name))
            .collect();
        let forms = if positional.is_empty() {
            let forms = cases.iter().map(|case| match case.fields.is_empty() {
                true => format!("`{}`", case.name),
                false => format!("`<{shown}.{} ... />`", case.name),
            });
            forms.collect()
        } else {
            positional
        };
        format!(
            "A case of '{shown}' needs its name, so `{written}` is none; write {}",
            crate::units::list_or(&forms)
        )
    }

    /// Constructs the case `name` of the union that `site` expects from `rotate(45)` written without
    /// braces, or says what to write instead.
    pub(super) fn resolve_named_values(
        &mut self,
        expr: ExprId,
        name: &Name,
        args: &[ExprId],
        span: TextSpan,
        site: &UnitSite,
    ) -> Type {
        let entry = self.union_at(site);
        if let Some(entry) = &entry {
            if let Some(case) = entry.def.cases.iter().find(|case| case.name == *name) {
                let form = match case.fields.is_empty() {
                    true => name.to_string(),
                    false => format!("<{}.{name} ... />", self.display_union_name(&entry.shape())),
                };
                return self.construct_case(expr, entry, case, &form, args, span);
            }
        }
        if let UnitSite::Type(Type::Error) = site {
            return self.abandon_construction(expr, args);
        }

        let property = self.written_property(expr);
        let values = self.written_values(args);
        let braced = format!("{property}{{{name}{values}}}");
        let is_value = self.env.lookup(name).is_some();
        let is_function = self
            .env
            .lookup(name)
            .is_some_and(|ty| ty.item().function_parts().is_some());
        let record = (!is_value)
            .then(|| self.resolve_record_definition(name))
            .flatten()
            .filter(|record| record.positional);
        let expected = match site {
            UnitSite::Type(ty) => Some(ty.clone()),
            _ => None,
        };
        let record_ty = record.as_ref().map(|_| self.named_type_quietly(name));
        let implicit = entry
            .as_ref()
            .and_then(|entry| self.implicit_site(&Type::Union(entry.shape())));

        let message = if is_function {
            format!("A function is called in braces; write `{braced}`")
        } else if let Some(record_ty) = record_ty {
            let fits = |ty: &Type| self.type_satisfies_expected(&record_ty, ty);
            if expected.as_ref() == Some(&record_ty)
                || implicit.as_ref().is_some_and(|site| fits(site.field_ty()))
            {
                // Fewer than two values need the name, which needs braces.
                match args.len() {
                    0 | 1 => format!("A record's name is written in braces; write `{braced}`"),
                    _ => format!(
                        "The type is known here, so '{name}' is left out: write \
                         `{property}{values}`"
                    ),
                }
            } else {
                format!(
                    "Without braces, `{name}(…)` is a case of the union expected here; write \
                     `{braced}`"
                )
            }
        } else if let Some(entry) = &entry {
            let shape = entry.shape();
            let shown = self.display_union_name(&shape);
            let value = format!("{name}{values}");
            match self.case_of_implicit_field(entry, name, &property, &value) {
                Some(message) => message,
                None => {
                    let suggestion = Self::closest_candidate(name, &shape.cases)
                        .map(|case| format!("; did you mean `{case}`?"))
                        .unwrap_or_default();
                    format!(
                        "'{name}' is not a case of union '{shown}'{suggestion} Cases: {}",
                        Self::candidate_list(&shape.cases)
                    )
                }
            }
        } else {
            let expects = match (&self.binding_place, &expected) {
                (Some(place), _) => format!("{} expects {}", place.context, place.expected),
                (None, Some(expected)) => format!("A value of type {expected} is expected here"),
                (None, None) => "nothing here says of which".to_string(),
            };
            format!("Without braces, `{name}{values}` is a case of a union, and {expects}")
        };
        self.error("unresolved-contextual-name", message, span);
        self.abandon_construction(expr, args)
    }

    /// Constructs what the call `expr` of a name that no visible function has makes at `site`: a
    /// positional case of the union expected there, or else a record.
    pub(super) fn resolve_named_call(
        &mut self,
        expr: ExprId,
        func: ExprId,
        args: &[ExprId],
        span: TextSpan,
        site: &UnitSite,
    ) -> Type {
        let ast::Expr::Ident(name) = self.expr(func).clone() else {
            return Type::Error;
        };
        let entry = self.union_at(site);
        let case = entry.as_ref().and_then(|entry| {
            let mut cases = entry.def.cases.iter();
            cases.find(|case| case.name == name).cloned()
        });
        let is_value = self.env.lookup(&name).is_some();
        let is_record = !is_value && self.resolve_record_definition(&name).is_some();
        if let (Some(entry), Some(case)) = (&entry, &case) {
            if case.positional || !(is_value || is_record) {
                self.bare_names.remove(&func);
                let qualified = self.case_reference(entry, case);
                let form = match case.fields.is_empty() {
                    true => qualified,
                    false => format!("<{qualified} ... />"),
                };
                return self.construct_case(expr, entry, case, &form, args, span);
            }
        }
        if is_record {
            self.bare_names.remove(&func);
            return self.construct_record_named(expr, &name, args, span);
        }

        // Neither: an undefined name, or a value that is no function.
        if let Some(entry) = entry.as_ref().filter(|_| !is_value) {
            let property = self.written_property(expr);
            let value = format!("{name}{}", self.written_values(args));
            let implicit = self.case_of_implicit_field(entry, &name, &property, &value);
            self.report_called_name_is_no_case(func, entry, &name, implicit);
            return self.abandon_construction(expr, args);
        }
        let ty = self.infer_function_call(expr, func, args, span);
        self.constructions
            .insert(expr, ConstructionState::Rejected(ty.clone()));
        ty
    }

    /// The union whose cases have their names at `site`.
    fn union_at(&self, site: &UnitSite) -> Option<UnionEntry> {
        match site {
            UnitSite::Type(Type::Union(union)) => self.union_entry_for(&union.name, union.origin()),
            UnitSite::Type(Type::UnionCase(case)) => {
                self.union_entry_for(&case.union, case.origin())
            }
            _ => None,
        }
        .cloned()
    }

    /// What to write when `name`, no case of `entry`, is one of the union in its implicit case's
    /// field. `value` is the name with its values.
    fn case_of_implicit_field(
        &mut self,
        entry: &UnionEntry,
        name: &Name,
        property: &str,
        value: &str,
    ) -> Option<String> {
        let shape = entry.shape();
        let shown = self.display_union_name(&shape);
        let site = self.implicit_site(&Type::Union(shape))?;
        let Type::Union(inner) = site.field_ty() else {
            return None;
        };
        if !inner.cases.contains(name) {
            return None;
        }
        let form = self.implicit_case_form(entry, &site, value);
        Some(format!(
            "'{name}' is not a case of '{shown}' but of the '{}' in its case '{}'; write \
             `{property}{form}`",
            site.field_ty(),
            site.case_name()
        ))
    }

    /// How this file names `case`: qualified where it can name the union.
    pub(super) fn case_reference(&self, entry: &UnionEntry, case: &UnionCaseDef) -> String {
        let shape = entry.shape();
        let union = match self.visible_union_name(shape.origin()) {
            Some(visible) => visible.to_string(),
            None => self.display_union_name(&shape),
        };
        format!("{union}.{}", case.name)
    }

    /// How a case with fields is written where its union is expected: `rotate(...)`, or
    /// `translate()` when every field may be left out, and the element for one declared in braces.
    pub(super) fn case_constructor(&self, entry: &UnionEntry, case: &UnionCaseDef) -> String {
        if !case.positional {
            let union = self.display_union_name(&entry.shape());
            return format!("<{union}.{} ... />", case.name);
        }
        let values = match case.fields.iter().any(|field| field.is_required()) {
            true => "...",
            false => "",
        };
        format!("{}({values})", case.name)
    }

    /// How `value` is written as the implicit case of `site`, by the case's name.
    fn implicit_case_form(
        &self,
        entry: &UnionEntry,
        site: &super::ImplicitSite,
        value: &str,
    ) -> String {
        let is_first = entry.def.cases.iter().any(|case| {
            case.name == *site.case_member()
                && case.positional
                && case
                    .fields
                    .first()
                    .is_some_and(|field| field.name == *site.field())
        });
        if is_first {
            format!("{}({value})", site.case_member())
        } else {
            format!("<{} {}={value} />", site.case_name(), site.field())
        }
    }

    /// Whether values without a name construct a record at `ty`.
    pub(super) fn positional_site(&self, ty: &Type) -> bool {
        match ty {
            Type::Named(named) => self
                .record_definition_for(named)
                .is_some_and(|record| record.positional),
            _ => false,
        }
    }

    // ---- Construction ----

    fn named_type_quietly(&mut self, name: &Name) -> Type {
        self.type_from_type_ref_in_quietly(None, &ast::TypeRef::name(name.as_str()))
    }

    /// Constructs the record that this file names `name`.
    fn construct_record_named(
        &mut self,
        expr: ExprId,
        name: &Name,
        args: &[ExprId],
        span: TextSpan,
    ) -> Type {
        let Some(record) = self.resolve_record_definition(name) else {
            return self.abandon_construction(expr, args);
        };
        if !record.positional {
            self.error(
                "record-construction-requires-element",
                format!(
                    "Records declared with `{{ }}` require element syntax with named properties, \
                     such as `<{name} ... />`."
                ),
                span,
            );
            for arg in args {
                self.settle_untyped(*arg);
            }
            self.constructions
                .insert(expr, ConstructionState::Rejected(Type::Error));
            return Type::Error;
        }
        let positional = match self.named_type_quietly(name) {
            Type::Named(named) => self.positional_record(named, &record, Some(name)),
            _ => None,
        };
        match positional {
            Some(positional) => self.construct(expr, positional, args, span, true),
            None => self.abandon_construction(expr, args),
        }
    }

    /// `record`, whose type is `ty`, as a construction sees it. `None` when it has type parameters,
    /// which its declaration is reported for.
    fn positional_record(
        &mut self,
        ty: NamedType,
        record: &RecordDef,
        name: Option<&Name>,
    ) -> Option<Positional> {
        if !record.type_params.is_empty() {
            return None;
        }
        let module = ty
            .origin()
            .map(|origin| origin.module_identity().to_string());
        let fields = record
            .properties
            .iter()
            .map(|field| CaseField {
                name: field.name.clone(),
                ty: self.type_from_type_ref_in_quietly(module.as_deref(), &field.ty),
                optional: field.optional,
                has_default: field.default.is_some(),
            })
            .collect();
        Some(Positional {
            shown: name.unwrap_or(&record.name).to_string(),
            ty: Type::Named(ty.clone()),
            target: ConstructionTarget::Record(ty),
            fields,
        })
    }

    /// Constructs `case` of the union `entry`, or reports `form` as what to write when the case is
    /// not declared with parentheses.
    fn construct_case(
        &mut self,
        expr: ExprId,
        entry: &UnionEntry,
        case: &UnionCaseDef,
        form: &str,
        args: &[ExprId],
        span: TextSpan,
    ) -> Type {
        let shown = format!("{}.{}", self.display_union_name(&entry.shape()), case.name);
        let ty = entry.case_type(case.name.clone());
        if !case.positional {
            let (code, problem) = if case.fields.is_empty() {
                ("union-case-takes-no-values", "has no fields")
            } else {
                (
                    "payload-union-case-requires-constructor",
                    "is not declared with `( )`",
                )
            };
            self.error(
                code,
                format!("Union case '{shown}' {problem}; write `{form}`"),
                span,
            );
            self.abandon_construction(expr, args);
            self.constructions
                .insert(expr, ConstructionState::Rejected(ty.clone()));
            return ty;
        }
        let inherited = self
            .case_fields(entry, case)
            .len()
            .saturating_sub(case.fields.len());
        let fields = self
            .case_fields(entry, case)
            .into_iter()
            .skip(inherited)
            .collect();
        let positional = Positional {
            target: ConstructionTarget::Case(ContextualResolution {
                type_name: entry.def.name.clone(),
                member: case.name.clone(),
                origin: entry.origin.clone(),
            }),
            ty,
            shown,
            fields,
        };
        if let Some(percent) = Self::percent_of_case(case) {
            for arg in args {
                self.percent_case_values.insert(*arg, percent.clone());
            }
        }
        self.construct(expr, positional, args, span, true)
    }

    /// Checks `args` against the fields of `positional` in order, and records the construction.
    fn construct(
        &mut self,
        expr: ExprId,
        positional: Positional,
        args: &[ExprId],
        span: TextSpan,
        named: bool,
    ) -> Type {
        let Positional {
            target,
            ty,
            shown,
            fields,
        } = positional;
        let omissible = |field: &CaseField| {
            field.optional || field.has_default || (field.ty.admits_zero() && !field.ty.is_error())
        };
        let required = fields
            .iter()
            .rposition(|field| !omissible(field))
            .map_or(0, |last| last + 1);
        let names: Vec<&str> = fields.iter().map(|field| field.name.as_str()).collect();
        if let Some(problem) = count_problem("value", &names, required, args.len()) {
            self.error("arg-count-mismatch", format!("'{shown}' {problem}"), span);
            // With values missing at the end, those that are written still have their fields.
            if args.len() > fields.len() {
                for arg in args {
                    self.abandon(*arg);
                }
                self.constructions
                    .insert(expr, ConstructionState::Rejected(ty.clone()));
                return ty;
            }
        }

        for (arg, field) in args.iter().zip(&fields) {
            let actual = self.recorded_type(*arg);
            let expected = read_type(&field.ty, field.optional);
            let at = self.expr_span(*arg);
            self.check_typed_binding_for(
                Some(*arg),
                &actual,
                &expected,
                at,
                "positional-value-type-mismatch",
                format!("Field '{}' of '{shown}'", field.name),
                field.name.as_str(),
            );
        }

        let fields = fields.into_iter().take(args.len());
        let state = ConstructionState::Built(Construction {
            target,
            ty: ty.clone(),
            fields: fields.map(|field| field.name).collect(),
            named,
        });
        self.constructions.insert(expr, state);
        ty
    }

    /// Gives a value that nothing expects a type of the meaning it has by itself.
    pub(super) fn settle_untyped(&mut self, expr: ExprId) {
        if self.recorded_type(expr) == Type::PendingUnits {
            self.resolve_units(expr, &UnitSite::Untyped);
        }
    }

    /// Marks `expr` as reported, along with the values that waited for their fields in it.
    fn abandon_construction(&mut self, expr: ExprId, args: &[ExprId]) -> Type {
        for arg in args {
            self.abandon(*arg);
        }
        self.constructions
            .insert(expr, ConstructionState::Rejected(Type::Error));
        Type::Error
    }

    /// Gives up on what is pending in `expr`: it is not reported, since what it waited for is.
    pub(super) fn abandon(&mut self, expr: ExprId) {
        if self.recorded_type(expr) != Type::PendingUnits {
            return;
        }
        match self.expr(expr).clone() {
            ast::Expr::Ident(_) => {
                self.bare_names.remove(&expr);
            }
            ast::Expr::SuffixedLiteral { .. } => {
                self.rejected_unit_literals.insert(expr);
            }
            ast::Expr::Construct { args, .. } => {
                self.abandon_construction(expr, &args);
            }
            ast::Expr::Call { func, args, .. } => {
                self.bare_names.remove(&func);
                self.abandon_construction(expr, &args);
            }
            ast::Expr::BinaryOp { lhs, rhs, .. } => {
                self.abandon(lhs);
                self.abandon(rhs);
            }
            ast::Expr::Range { start, end, .. } => {
                self.abandon(start);
                self.abandon(end);
            }
            _ => {
                for value in self.reached_values(expr) {
                    self.abandon(value);
                }
            }
        }
        self.env.set_expr_type(expr, Type::Error);
    }

    /// Whether `expr` is pending only because a case may have its name, and is a record without one.
    pub(super) fn has_own_type(&self, expr: ExprId) -> bool {
        match self.expr(expr) {
            ast::Expr::Call { func, .. } => match self.expr(*func) {
                ast::Expr::Ident(name) => {
                    self.env.lookup(name).is_none()
                        && self.resolve_record_definition(name).is_some()
                }
                _ => false,
            },
            _ => {
                let reached = self.reached_values(expr);
                reached.iter().any(|value| self.has_own_type(*value))
            }
        }
    }

    // ---- What was written ----

    /// Sets the place that messages about a value name, and returns the one before it.
    pub(super) fn enter_binding(
        &mut self,
        expr: ExprId,
        context: &str,
        property: Option<&str>,
        expected: &Type,
    ) -> Option<BindingPlace> {
        self.binding_place.replace(BindingPlace {
            expr,
            context: context.to_string(),
            property: property.map(str::to_string),
            expected: expected.clone(),
        })
    }

    /// `at=` when `expr` is the whole value of the property `at`.
    fn written_property(&self, expr: ExprId) -> String {
        self.binding_place
            .as_ref()
            .filter(|place| place.expr == expr)
            .and_then(|place| place.property.as_ref())
            .map(|property| format!("{property}="))
            .unwrap_or_default()
    }

    fn written_values(&self, args: &[ExprId]) -> String {
        let args: Vec<_> = args.iter().map(|arg| self.written(*arg)).collect();
        format!("({})", args.join(", "))
    }

    /// `expr` as it is written, or `…` when it is more than a literal, a name or a construction.
    fn written(&self, expr: ExprId) -> String {
        let elided = || "…".to_string();
        match self.expr(expr) {
            ast::Expr::Literal(literal) => match literal {
                ast::Literal::Int(value) => value.to_string(),
                ast::Literal::Int32(value) => value.to_string(),
                ast::Literal::Float(value) => format!("{:?}", value.0),
                ast::Literal::Float32(value) => format!("{:?}", value.0 as f32),
                ast::Literal::Boolean(value) => value.to_string(),
                ast::Literal::String(text)
                    if text.len() <= 20 && !text.contains(['"', '\\', '\n', '{']) =>
                {
                    format!("\"{text}\"")
                }
                _ => elided(),
            },
            ast::Expr::SuffixedLiteral { number, unit, .. } => format!("{number}{unit}"),
            ast::Expr::Ident(name) | ast::Expr::ContextualName { name, .. } => name.to_string(),
            ast::Expr::Construct { name, args, .. } => {
                let name = name.as_ref().map(Name::to_string).unwrap_or_default();
                format!("{name}{}", self.written_values(args))
            }
            ast::Expr::Call { func, args, .. } => match self.flattened_expr_name(*func) {
                Some(name) => format!("{name}{}", self.written_values(args)),
                None => elided(),
            },
            _ => elided(),
        }
    }

    /// A visible record that `args` may construct, for an example in a message.
    fn positional_record_for(&mut self, args: &[ExprId]) -> Option<Name> {
        let mut names: Vec<Name> = self
            .module
            .bindings(PreparedNamespace::Type)
            .map(|binding| binding.visible_name.clone())
            .filter(|name| {
                self.resolve_record_definition(name).is_some_and(|record| {
                    record.positional && record.properties.len() == args.len()
                })
            })
            .collect();
        names.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        names.into_iter().find(|name| {
            let Type::Named(ty) = self.named_type_quietly(name) else {
                return false;
            };
            let Some(record) = self.record_definition_for(&ty) else {
                return false;
            };
            let positional = self.positional_record(ty, &record, None);
            positional.is_some_and(|record| {
                let fields = record.fields.iter();
                (fields.zip(args)).all(|(field, arg)| self.literal_may_fill(*arg, &field.ty))
            })
        })
    }

    /// Whether `expr` may fill a field of type `ty`, which is certain only for a literal.
    fn literal_may_fill(&self, expr: ExprId, ty: &Type) -> bool {
        let ast::Expr::Literal(literal) = self.expr(expr) else {
            return true;
        };
        let base = ty.item().unconstrained();
        let number = |value: f64, is_whole: bool| {
            let holds = matches!(base, Type::Primitive(base)
                if base.is_float() || (is_whole && base.is_numeric()));
            holds && (ty.constraint()).is_none_or(|(_, interval)| interval.contains(value))
        };
        match literal {
            ast::Literal::Int(value) => number(*value as f64, true),
            ast::Literal::Int32(value) => number(*value as f64, true),
            ast::Literal::Float(value) => number(value.0, false),
            ast::Literal::Float32(value) => number(value.0, false),
            ast::Literal::Boolean(_) => base == Type::boolean(),
            ast::Literal::String(_) => base == Type::string(),
        }
    }

    // ---- Functions that hide a case ----

    /// Remembers the first error reported since `before`, which the call `expr` has by itself.
    pub(super) fn record_call_error(&mut self, expr: ExprId, before: usize) {
        if let Some(error) = self.diagnostics.get(before).and_then(call_error) {
            self.call_errors.first.insert(expr, error);
        }
    }

    /// Adds to the errors of calls in `expr` that `expected` has a case of the function's name.
    pub(super) fn hint_at_hidden_cases(
        &mut self,
        expr: ExprId,
        expected: &Type,
        property: Option<&str>,
    ) {
        if self.call_errors.first.is_empty() {
            return;
        }
        let Some(entry) = self.union_at(&UnitSite::Type(expected.item().clone())) else {
            return;
        };
        let mut pending = vec![(expr, property)];
        while let Some((expr, property)) = pending.pop() {
            pending.extend(
                self.reached_values(expr)
                    .into_iter()
                    .map(|value| (value, None)),
            );
            let Some(error) = self.call_errors.first.get(&expr).cloned() else {
                continue;
            };
            if let Some(hint) = self.hidden_positional_case(expr, &entry, property) {
                self.call_errors.hints.insert(error, hint);
            }
        }
    }

    /// What to add to an error of the call `expr` when a positional case of `entry` has the name of
    /// the function that it calls.
    pub(super) fn hidden_positional_case(
        &self,
        expr: ExprId,
        entry: &UnionEntry,
        property: Option<&str>,
    ) -> Option<String> {
        let ast::Expr::Call { func, args, .. } = self.expr(expr) else {
            return None;
        };
        let ast::Expr::Ident(name) = self.expr(*func) else {
            return None;
        };
        if self.constructions.contains_key(&expr) {
            return None;
        }
        let case = entry
            .def
            .cases
            .iter()
            .find(|case| case.name == *name && case.positional)?;
        let values = self.written_values(args);
        let fix = match property {
            Some(property) => format!("for the case, write `{property}={name}{values}`"),
            None => {
                let shape = entry.shape();
                match self.visible_union_name(shape.origin()) {
                    Some(_) => format!(
                        "for the case, write `{}{values}`",
                        self.case_reference(entry, case)
                    ),
                    None => {
                        let shown = self.display_union_name(&shape);
                        format!(
                            "'{shown}' has a case '{name}' too, which this file can name after \
                             importing '{shown}'"
                        )
                    }
                }
            }
        };
        Some(format!("; `{name}` here is a function; {fix}"))
    }

    /// Adds the hints to the errors they are about.
    pub(super) fn apply_call_hints(&mut self) {
        let hints = std::mem::take(&mut self.call_errors.hints);
        if hints.is_empty() {
            return;
        }
        for diagnostic in &mut self.diagnostics {
            let Some(error) = call_error(diagnostic) else {
                continue;
            };
            let Some(hint) = hints.get(&error) else {
                continue;
            };
            let (code, message, span) = error;
            let mut builder = Diagnostic::error(code)
                .with_message(format!("{}{hint}", message.trim_end_matches('.')))
                .with_label(Label::primary(self.file_name.clone(), span));
            if let Some(help) = diagnostic.help() {
                builder = builder.with_help(help);
            }
            *diagnostic = builder.build();
        }
    }

    // ---- Declarations and spelling ----

    /// Reports each positional type of this module whose base has a field that a construction by
    /// position couldn't give a value.
    pub(super) fn validate_positional_bases(&mut self) {
        for item in self.module.raw_module().items().to_vec() {
            let (name, base, span) = match &item {
                Item::Record(record) if record.positional => {
                    (&record.name, record.base.as_ref(), record.span)
                }
                Item::Union(union) if union.cases.iter().any(|case| case.positional) => {
                    (&union.name, union.base.as_ref(), union.span)
                }
                _ => continue,
            };
            let Some(base) = base else {
                continue;
            };
            let module = self.module.module_identity().to_string();
            let fields = self.union_base_fields(Some(&module), base);
            let Some(field) = fields.iter().find(|field| field.is_required) else {
                continue;
            };
            self.error(
                "positional-base-requires-field",
                format!(
                    "'{name}' is constructed by position, which can't give '{}' of its base \
                     '{base}' a value; declare '{name}' with `{{ }}`, or make '{}' optional or \
                     give it a default",
                    field.name, field.name
                ),
                span,
            );
        }
    }

    /// Reports a type's name with a space before its values, `{Point (10, 20)}`, which is a list of
    /// two items.
    pub(super) fn report_separated_values(&mut self, elements: &[ExprId]) {
        for pair in elements.windows(2) {
            let (
                ast::Expr::Ident(name),
                ast::Expr::Construct {
                    name: None, args, ..
                },
            ) = (self.expr(pair[0]), self.expr(pair[1]))
            else {
                continue;
            };
            if self.env.lookup(name).is_some() || !self.names_positional_record(name) {
                continue;
            }
            let (name, values) = (name.clone(), self.written_values(args));
            let span = self.expr_span(pair[0]).cover(self.expr_span(pair[1]));
            self.bare_names.remove(&pair[0]);
            self.error(
                "separated-construction",
                format!(
                    "`{name} {values}` is a list of two items; write `{name}{values}`, without \
                     the space, for a '{name}'"
                ),
                span,
            );
        }
    }

    /// Whether this file names a positional record `name`.
    pub(super) fn names_positional_record(&self, name: &Name) -> bool {
        self.resolve_record_definition(name)
            .is_some_and(|record| record.positional)
    }

    /// Why the name of a positional record is no value where a function is expected.
    pub(super) fn type_is_no_function(&self, name: &Name, site: &UnitSite) -> Option<String> {
        let UnitSite::Type(expected) = site else {
            return None;
        };
        expected.function_parts()?;
        let record = self
            .resolve_record_definition(name)
            .filter(|record| record.positional)?;
        let params: Vec<String> = record
            .properties
            .iter()
            .map(|field| format!("{}: {}", field.name, ast::spell_type_ref(&field.ty)))
            .collect();
        let args: Vec<&str> = record
            .properties
            .iter()
            .map(|field| field.name.as_str())
            .collect();
        Some(format!(
            "'{name}' is a type, not a function; write a function that constructs it, as in \
             `let make({}): {name} = {{ {name}({}) }}`",
            params.join(", "),
            args.join(", ")
        ))
    }
}

/// What is wrong with giving `given` arguments or values, as `noun` says, to a list of `names` whose
/// first `required` ones a caller must give. `None` when that many fit.
pub(super) fn count_problem(
    noun: &str,
    names: &[&str],
    required: usize,
    given: usize,
) -> Option<String> {
    use crate::units::list_names;
    if (required..=names.len()).contains(&given) {
        return None;
    }
    if given < required {
        let article = if noun == "argument" { "an" } else { "a" };
        let missing = list_names(names[given..required].iter().copied());
        return Some(format!("needs {article} {noun} for {missing}"));
    }
    let given = match given {
        1 => "1 is given".to_string(),
        count => format!("{count} are given"),
    };
    let takes = match (required, names.len()) {
        (_, 0) => return Some(format!("takes no {noun}s, and {given}")),
        (1, 1) => format!("1 {noun}"),
        (from, to) if from == to => format!("{to} {noun}s"),
        (from, to) => format!("{from} to {to} {noun}s"),
    };
    let names = list_names(names.iter().copied());
    Some(format!("takes {takes}, {names}, and {given}"))
}

/// `diagnostic` as [`CallErrors`] knows it, when it is an error.
fn call_error(diagnostic: &Diagnostic) -> Option<CallError> {
    let label = diagnostic.labels().iter().find(|label| label.primary)?;
    let is_error = diagnostic.severity() == nx_diagnostics::Severity::Error;
    is_error.then(|| {
        (
            diagnostic.code().unwrap_or_default().to_string(),
            diagnostic.message().to_string(),
            label.range,
        )
    })
}
