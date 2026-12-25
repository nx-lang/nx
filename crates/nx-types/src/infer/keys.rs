//! Keys: a record's key clause, a `for` loop's written key, and the default key a loop takes from
//! its item type.
//!
//! <para>A key clause names the fields that form a type's default key. Each must be a field of
//! the record, declared or inherited, that is required, single-valued and of a *key type*: a
//! string, an integer, a boolean, a constant union, or a concrete, non-generic, non-recursive
//! record with at least one field whose every field is again one of these. A loop's written key
//! follows the same rule, or is a braced list of such values.</para>

use super::InferenceContext;
use crate::ty::{NamedType, Primitive, Type};
use nx_hir::{ast, ExprId, Item, Name};
use rustc_hash::FxHashSet;

/// What a key type is, said at the end of a diagnostic that refuses one.
const KEY_TYPES: &str = "a string, an integer, a boolean, an enum or a record of these";

/// The key a `for` loop has: the one it writes, or the one it takes from its item type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoopKey {
    /// The loop writes `key <expr>`; the expression is the loop's `key` in the HIR.
    Written(ExprId),
    /// The loop takes its item type's key: these fields, in clause order. One field's value is
    /// the key value; several fields' values form a list.
    Fields(Vec<Name>),
}

/// Why a value's type is not a key type.
enum KeyTypeProblem {
    /// The type itself is not one: a float, a type parameter, a function, `object`, ...
    NotKeyType(&'static str),
    /// The type is a record and something inside it fails; the text says what and where.
    Record(String),
}

impl InferenceContext<'_> {
    /// Checks the key clause of every local record: the fields exist, are named once, and are
    /// single values of key types, and no base above the record declares a key already.
    pub(super) fn validate_local_record_keys(&mut self) {
        let local_items = self.module.raw_module().items().to_vec();
        for item in local_items {
            let Item::Record(record_def) = item else {
                continue;
            };
            let Some(key) = record_def.key.as_ref() else {
                continue;
            };
            // A record whose shape does not resolve is reported where its base is.
            let Ok(Some(shape)) = self.effective_record_shape(&record_def.name) else {
                continue;
            };
            if let Some(effective) = shape.key.as_ref().filter(|key| key.inherited) {
                self.error(
                    "redeclared-key",
                    format!(
                        "'{}' can't declare a key: it inherits the key {} from '{}', and a key is \
                         declared once in an inheritance chain",
                        record_def.name,
                        written_key(&effective.fields),
                        effective.declared_by
                    ),
                    key.span,
                );
                continue;
            }

            let owner = self.record_origins.get(&record_def.name).cloned();
            let type_param_names: Vec<Name> = record_def
                .type_params
                .iter()
                .map(|param| param.name.clone())
                .collect();
            let scope = Self::rigid_type_parameter_scope(&type_param_names, owner);
            let previous_scope = std::mem::replace(&mut self.type_parameter_scope, scope);

            let mut seen = FxHashSet::default();
            for key_field in &key.fields {
                if !seen.insert(key_field.name.clone()) {
                    self.error(
                        "duplicate-key-field",
                        format!(
                            "'{}' is named twice in the key of '{}'",
                            key_field.name, record_def.name
                        ),
                        key_field.span,
                    );
                    continue;
                }
                let Some(field) = shape
                    .fields
                    .iter()
                    .find(|field| field.name == key_field.name)
                else {
                    let known = shape
                        .fields
                        .iter()
                        .map(|field| field.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ");
                    let listed = if known.is_empty() {
                        String::new()
                    } else {
                        format!("; it has: {known}")
                    };
                    self.error(
                        "unknown-key-field",
                        format!(
                            "'{}' can't be a key field: record '{}' has no field '{}'{}",
                            key_field.name, record_def.name, key_field.name, listed
                        ),
                        key_field.span,
                    );
                    continue;
                };
                let declaring_module = field.module_identity.clone();
                let field_ty = field.ty.clone();
                let optional = field.optional;
                let ty = self.type_from_type_ref_in_quietly(Some(&declaring_module), &field_ty);
                if let Some(reason) = self.key_field_problem(&key_field.name, &ty, optional) {
                    self.error(
                        "invalid-key-field-type",
                        format!("'{}' can't be a key field: {reason}", key_field.name),
                        key_field.span,
                    );
                }
            }

            self.type_parameter_scope = previous_scope;
        }
    }

    /// Why a field of type `ty` can't be a key field, if it can't.
    fn key_field_problem(&mut self, name: &Name, ty: &Type, optional: bool) -> Option<String> {
        if optional {
            return Some(format!(
                "it is optional (`{name}?: {ty}`), and a key field must always have a value"
            ));
        }
        if let Type::Seq { .. } = ty {
            return Some(format!(
                "its type `{ty}` is a sequence, and a key field must be one value"
            ));
        }
        match self.key_type_problem(ty, name.as_str())? {
            KeyTypeProblem::NotKeyType(what) => Some(format!(
                "its type `{ty}` is {what}; a key field must be {KEY_TYPES}"
            )),
            KeyTypeProblem::Record(reason) => Some(reason),
        }
    }

    /// Types a loop's written key, with the loop's item and index in scope, and reports one that
    /// is not one key-typed value or a non-empty braced list of them.
    pub(super) fn check_for_key(&mut self, key: ExprId) {
        let key_ty = self.infer_expr(key);
        let span = self.module.raw_module().expr_span(key);
        let values = match self.module.raw_module().expr(key) {
            ast::Expr::Array { elements, .. } => {
                if elements.is_empty() {
                    self.error(
                        "invalid-for-key",
                        "A for key can't be empty: write one key value, or a braced list of them"
                            .to_string(),
                        span,
                    );
                    return;
                }
                elements
                    .iter()
                    .map(|element| {
                        let ty = self
                            .env
                            .get_expr_type(*element)
                            .cloned()
                            .unwrap_or(Type::Error);
                        (*element, ty)
                    })
                    .collect::<Vec<_>>()
            }
            _ => vec![(key, key_ty)],
        };

        for (value, ty) in values {
            let span = self.module.raw_module().expr_span(value);
            let root = self
                .expr_path(value)
                .map(|path| path.iter().map(Name::as_str).collect::<Vec<_>>().join("."))
                .unwrap_or_else(|| "key".to_string());
            let detail = match &ty {
                Type::Seq { occ, .. } if !occ.admits_many() => {
                    Some(", which may be absent".to_string())
                }
                Type::Seq { .. } => Some(", a sequence".to_string()),
                _ => match self.key_type_problem(&ty, &root) {
                    None => None,
                    Some(KeyTypeProblem::NotKeyType(what)) => Some(format!(", which is {what}")),
                    Some(KeyTypeProblem::Record(reason)) => Some(format!(": {reason}")),
                },
            };
            if let Some(detail) = detail {
                self.error(
                    "invalid-for-key",
                    format!(
                        "A for key must be one value of a key type ({KEY_TYPES}), or a braced \
                         list of them; found `{ty}`{detail}"
                    ),
                    span,
                );
            }
        }
    }

    /// The key a loop over items of `item_ty` takes when it writes none: the effective key of
    /// the record, or of the abstract record a union extends. Type arguments are ignored.
    pub(super) fn default_loop_key(&self, item_ty: &Type) -> Option<Vec<Name>> {
        match item_ty {
            Type::Named(named) => self
                .record_shape_of(named)
                .ok()
                .flatten()?
                .key
                .map(|key| key.fields),
            Type::Union(union_ty) => self.union_key(&union_ty.name, union_ty.origin()),
            Type::UnionCase(case_ty) => self.union_key(&case_ty.union, case_ty.origin()),
            _ => None,
        }
    }

    /// The effective key of the abstract record a union extends, if it has one.
    fn union_key(
        &self,
        union_name: &Name,
        union_origin: Option<&nx_hir::DeclaringOrigin>,
    ) -> Option<Vec<Name>> {
        let entry = self.union_entry_for(union_name, union_origin)?;
        let base_name = entry.def.base.clone()?;
        let base_origin = entry
            .origin
            .as_ref()
            .and_then(|origin| self.record_origin_in(origin.module_identity(), &base_name));
        let shape = match base_origin.as_ref() {
            Some(origin) => nx_hir::effective_record_shape_at(self.module, origin),
            None => nx_hir::effective_record_shape_for_name(self.module, &base_name),
        }
        .ok()
        .flatten()?;
        shape.key.map(|key| key.fields)
    }

    /// Why one value of type `ty` is not of a key type, if it is not. `root` names the value, so
    /// a failure inside a record can say where it is.
    fn key_type_problem(&mut self, ty: &Type, root: &str) -> Option<KeyTypeProblem> {
        if let Type::Named(named) = ty {
            if self.record_shape_of(named).ok().flatten().is_some() {
                let mut path = Vec::new();
                let mut stack = Vec::new();
                return self
                    .record_key_problem(named, root, &mut path, &mut stack)
                    .map(KeyTypeProblem::Record);
            }
        }
        self.scalar_key_problem(ty).map(KeyTypeProblem::NotKeyType)
    }

    /// Why a type that is not a record is not a key type, if it is not.
    fn scalar_key_problem(&self, ty: &Type) -> Option<&'static str> {
        match ty {
            Type::Primitive(primitive) => match primitive {
                Primitive::String | Primitive::Boolean => None,
                primitive if primitive.is_integer() => None,
                primitive if primitive.is_float() => Some("a float"),
                _ => Some("not a key type"),
            },
            Type::Constrained { base, .. } if base.is_integer() => None,
            Type::Constrained { .. } => Some("a float"),
            Type::Union(union_ty) => self
                .union_has_fields(&union_ty.name, union_ty.origin())
                .then_some("a union whose cases have fields"),
            Type::UnionCase(case_ty) => self
                .union_has_fields(&case_ty.union, case_ty.origin())
                .then_some("a union case with fields"),
            Type::Parameter(_) => Some("a type parameter"),
            Type::Function { .. } | Type::AnyFunction { .. } => Some("a function type"),
            Type::Named(_) => Some("not a key type"),
            Type::Seq { .. } => Some("a sequence"),
            Type::Variable(_)
            | Type::ContextualName(_)
            | Type::PendingUnits
            | Type::Unknown
            | Type::Error => None,
        }
    }

    /// Whether a union is not a constant union: a case has fields, or it extends a record.
    fn union_has_fields(
        &self,
        union_name: &Name,
        union_origin: Option<&nx_hir::DeclaringOrigin>,
    ) -> bool {
        self.union_entry_for(union_name, union_origin)
            .is_some_and(|entry| {
                entry.def.base.is_some()
                    || entry.def.cases.iter().any(|case| !case.fields.is_empty())
            })
    }

    /// Why a record is not a key type, walking its effective fields at every depth.
    fn record_key_problem(
        &mut self,
        named: &NamedType,
        root: &str,
        path: &mut Vec<Name>,
        stack: &mut Vec<NamedType>,
    ) -> Option<String> {
        let at = at_path(root, path);
        let shape = match self.record_shape_of(named) {
            Ok(Some(shape)) => shape,
            // A record whose shape does not resolve is reported where it is declared.
            _ => return None,
        };
        let record = &shape.record;
        if record.is_abstract {
            return Some(format!(
                "`{}` is an abstract record, whose shape a key can't see{at}",
                named.name
            ));
        }
        if !record.type_params.is_empty() || !named.args().is_empty() {
            return Some(format!(
                "`{}` is a generic record, whose shape a key can't see{at}",
                named.name
            ));
        }
        if shape.fields.is_empty() {
            return Some(format!(
                "`{}` has no fields, so every value of it is the same{at}",
                named.name
            ));
        }

        stack.push(named.clone());
        let mut problem = None;
        for field in &shape.fields {
            path.push(field.name.clone());
            let declaring_module = field.module_identity.clone();
            let field_ty = field.ty.clone();
            let ty = self.type_from_type_ref_in_quietly(Some(&declaring_module), &field_ty);
            problem = self.record_field_key_problem(
                named,
                &field.name,
                &ty,
                field.optional,
                root,
                path,
                stack,
            );
            path.pop();
            if problem.is_some() {
                break;
            }
        }
        stack.pop();
        problem
    }

    /// Why one field of a record that is used as a key type is not a key type, if it is not.
    #[allow(clippy::too_many_arguments)]
    fn record_field_key_problem(
        &mut self,
        record: &NamedType,
        name: &Name,
        ty: &Type,
        optional: bool,
        root: &str,
        path: &mut Vec<Name>,
        stack: &mut Vec<NamedType>,
    ) -> Option<String> {
        let at = at_path(root, path);
        if optional {
            return Some(format!(
                "`{}` has the optional field `{name}?: {ty}`{at}",
                record.name
            ));
        }
        if let Type::Seq { .. } = ty {
            return Some(format!(
                "`{}` has the field `{name}: {ty}`{at}, and every field of a key record must be \
                 one value",
                record.name
            ));
        }
        if let Type::Named(nested) = ty {
            if self.record_shape_of(nested).ok().flatten().is_some() {
                if let Some(position) = stack.iter().position(|seen| same_record(seen, nested)) {
                    // The path from the record that recurs to the field that reaches it again.
                    let depth = path.len() - (stack.len() - position);
                    let through = path[depth..]
                        .iter()
                        .map(Name::as_str)
                        .collect::<Vec<_>>()
                        .join(".");
                    return Some(format!(
                        "`{}` contains itself through `{through}`{at}",
                        nested.name
                    ));
                }
                return self.record_key_problem(nested, root, path, stack);
            }
        }
        self.scalar_key_problem(ty).map(|_| {
            format!(
                "`{}` has the field `{name}: {ty}`{at}, and every field of a key record must be \
                 {KEY_TYPES}",
                record.name
            )
        })
    }

    /// Notes the key of a `for` loop: written, or taken from its item type.
    pub(super) fn record_loop_key(&mut self, expr_id: ExprId, key: Option<LoopKey>) {
        if let Some(key) = key {
            self.loop_keys.insert(expr_id, key);
        }
    }
}

/// ` (at `ref.score`)` for a failure below the value, and nothing for the value itself.
fn at_path(root: &str, path: &[Name]) -> String {
    if path.is_empty() {
        return String::new();
    }
    let path = path.iter().map(Name::as_str).collect::<Vec<_>>().join(".");
    format!(" (at `{root}.{path}`)")
}

/// A key as a clause writes it: `email` or `{ workspace email }`.
fn written_key(fields: &[Name]) -> String {
    match fields {
        [field] => format!("'{field}'"),
        fields => format!(
            "'{{ {} }}'",
            fields
                .iter()
                .map(Name::as_str)
                .collect::<Vec<_>>()
                .join(" ")
        ),
    }
}

/// Whether two record types are the same declaration, whatever their type arguments.
fn same_record(lhs: &NamedType, rhs: &NamedType) -> bool {
    nx_hir::same_declaration(lhs.origin(), &lhs.name, rhs.origin(), &rhs.name)
}
