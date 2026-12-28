//! Bare names of cases inside braces: `{end}` where an `Align` is expected.
//!
//! <para>A name in braces is the value that has it. Where no visible value does, it is a case of the
//! union expected there, which only its place knows. So such a name is left pending like a number
//! with a unit, and the walk that gives those their meaning, in `units.rs`, gives this one its case.
//! What the name became is recorded for the rewrite that unbraced names already have. A name that no
//! place took is reported once checking is done.</para>

use super::{ContextualResolution, InferenceContext, UnionEntry, UnitSite};
use crate::ty::{DeclaringOrigin, Type};
use nx_hir::ast;
use nx_hir::{ExprId, Name, PreparedNamespace, ValuelessName, ValuelessNameKind};
use rustc_hash::FxHashMap;

/// A name that no visible value has, and what its place made of it.
#[derive(Debug, Clone)]
pub(super) struct BareName {
    name: ValuelessName,
    /// The case it is, or why it isn't one of the union that its place expects.
    read: Option<Result<Type, String>>,
}

impl InferenceContext<'_> {
    /// Takes the names that no visible value has, which checking either reads as cases or reports.
    pub(crate) fn set_valueless_names(&mut self, names: &FxHashMap<ExprId, ValuelessName>) {
        self.bare_names = names
            .iter()
            .map(|(expr, name)| {
                let name = name.clone();
                (*expr, BareName { name, read: None })
            })
            .collect();
    }

    /// The type of the name `expr` when no visible value has it and it may be a case: the case it
    /// was read as, or pending.
    pub(super) fn infer_bare_name(&self, expr: ExprId) -> Option<Type> {
        let bare = self.bare_names.get(&expr)?;
        if bare.name.kind == ValuelessNameKind::NeverACase {
            return None;
        }
        match &bare.read {
            Some(Ok(case)) => Some(case.clone()),
            _ => Some(Type::PendingUnits),
        }
    }

    /// Reads the pending name `expr` at `site`: as a case, when a union is expected there.
    pub(super) fn resolve_bare_name(&mut self, expr: ExprId, site: &UnitSite) -> Type {
        let Some(bare) = self.bare_names.get(&expr) else {
            return Type::Error;
        };
        let name = bare.name.name.clone();
        if let Some(message) = self.type_is_no_function(&name, site) {
            if let Some(bare) = self.bare_names.get_mut(&expr) {
                bare.read = Some(Err(message));
            }
            return Type::Error;
        }
        let entry = match site {
            UnitSite::Type(Type::Union(union)) => self.union_entry_for(&union.name, union.origin()),
            UnitSite::Type(Type::UnionCase(case)) => {
                self.union_entry_for(&case.union, case.origin())
            }
            _ => None,
        };
        let Some(entry) = entry.cloned() else {
            return Type::Error;
        };

        let read = self.case_named(&entry, &name);
        if read.is_ok() {
            self.resolved_contextual_names.insert(
                expr,
                ContextualResolution {
                    type_name: entry.def.name.clone(),
                    member: name,
                    origin: entry.origin.clone(),
                },
            );
        }
        if read.is_err() {
            self.names_that_are_no_case.insert(expr, entry.shape());
        }
        let ty = read.clone().unwrap_or(Type::Error);
        if let Some(bare) = self.bare_names.get_mut(&expr) {
            bare.read = Some(read);
        }
        ty
    }

    /// The case `name` of the union `entry`, or why the name alone doesn't write one.
    fn case_named(&self, entry: &UnionEntry, name: &Name) -> Result<Type, String> {
        let shape = entry.shape();
        let union = self.display_union_name(&shape);
        match entry.def.cases.iter().find(|case| case.name == *name) {
            Some(case) if case.fields.is_empty() => Ok(entry.case_type(name.clone())),
            Some(case) => Err(format!(
                "Undefined identifier '{name}'; the case '{union}.{name}' has fields, so write \
                 `{}`",
                self.case_constructor(entry, case)
            )),
            None => {
                let suggestion = Self::closest_candidate(name, &shape.cases)
                    .map(|case| format!("; did you mean `{case}`?"))
                    .unwrap_or_else(|| ".".to_string());
                Err(format!(
                    "Undefined identifier '{name}': no value has that name, and it is not a case \
                     of '{union}'{suggestion} Cases: {}",
                    Self::candidate_list(&shape.cases)
                ))
            }
        }
    }

    /// Notes that the name `func`, which is called where the union `entry` is expected, is neither a
    /// function nor a case, for the report once checking is done. `message` is what to say, where it
    /// is known.
    pub(super) fn report_called_name_is_no_case(
        &mut self,
        func: ExprId,
        entry: &UnionEntry,
        name: &Name,
        message: Option<String>,
    ) {
        let shape = entry.shape();
        let message = match message {
            Some(message) => message,
            None => match self.case_named(entry, name) {
                Err(message) => message,
                Ok(_) => return,
            },
        };
        self.names_that_are_no_case.insert(func, shape);
        if let Some(bare) = self.bare_names.get_mut(&func) {
            bare.read = Some(Err(message));
        }
    }

    /// Reports each name that is neither a value nor a case.
    pub(super) fn report_bare_names(&mut self) {
        for (expr, bare) in std::mem::take(&mut self.bare_names) {
            let ValuelessName { name, span, kind } = bare.name;
            let message = match (bare.read, kind) {
                (Some(Ok(_)), _) => continue,
                (Some(Err(message)), _) => message,
                (None, ValuelessNameKind::NotAValue)
                    if self.names_positional_record(&name)
                        && !self.consumed_type_arguments.contains(&expr) =>
                {
                    format!(
                        "'{name}' is a type, not a value; write its values after it, as in \
                         `{name}(...)`"
                    )
                }
                // Reported when the IR is built, by what it does name.
                (None, ValuelessNameKind::NotAValue) => continue,
                (None, _) => format!("Undefined identifier '{name}'"),
            };
            self.error("undefined-identifier", message, span);
        }
    }

    /// What to add to a type error at a place that expects `expected` when a value in `expr` has the
    /// name of one of the union's cases and so hides it. `property` is the property that `expr` is
    /// the whole value of, if it is one.
    pub(super) fn hidden_case_hint(
        &self,
        expr: ExprId,
        expected: &Type,
        property: Option<&str>,
    ) -> String {
        let Type::Union(union) = expected.item() else {
            return String::new();
        };
        let Some(entry) = self.union_entry_for(&union.name, union.origin()) else {
            return String::new();
        };
        let Some(at) = self.hidden_case(expr, expected, entry) else {
            return String::new();
        };
        let property = property.filter(|_| at == expr);
        if let Some(hint) = self.hidden_positional_case(at, entry, property) {
            return hint;
        }
        let ast::Expr::Ident(name) = self.expr(at) else {
            return String::new();
        };
        let found = self.recorded_type(at);
        let shown = self.display_union_name(union);
        let fix = match property {
            Some(property) => format!("for the case, write `{property}={name}`"),
            None => match self.visible_union_name(union.origin()) {
                Some(visible) => format!("for the case, write `{visible}.{name}`"),
                None => format!(
                    "'{shown}' has a case '{name}' too, which this file can name after importing \
                     '{shown}'"
                ),
            },
        };
        format!("; `{name}` here is a value of type {found}; {fix}")
    }

    /// The first name, or call of a name, in `expr` that a site's type reaches, whose value isn't one
    /// of `entry`'s, where the name is also one of its cases.
    fn hidden_case(&self, expr: ExprId, expected: &Type, entry: &UnionEntry) -> Option<ExprId> {
        if self.spread_read(expr).is_some() {
            return None;
        }
        let is_case = match self.expr(expr) {
            ast::Expr::Ident(name) => {
                let mut cases = entry.def.cases.iter();
                !self.bare_names.contains_key(&expr)
                    && cases.any(|case| case.name == *name && case.fields.is_empty())
            }
            ast::Expr::Call { .. } => self.hidden_positional_case(expr, entry, None).is_some(),
            _ => false,
        };
        if is_case {
            let ty = self.recorded_type(expr);
            let hides =
                !ty.item().is_error() && !self.type_satisfies_expected(ty.item(), expected.item());
            return hides.then_some(expr);
        }
        self.reached_values(expr)
            .into_iter()
            .find_map(|value| self.hidden_case(value, expected, entry))
    }

    /// The expressions that a site's type reaches directly in `expr`, for the forms that pass it on.
    pub(super) fn reached_values(&self, expr: ExprId) -> Vec<ExprId> {
        match self.expr(expr) {
            ast::Expr::If {
                then_branch,
                else_branch,
                ..
            } => std::iter::once(*then_branch).chain(*else_branch).collect(),
            ast::Expr::Match {
                arms, else_branch, ..
            } => arms
                .iter()
                .map(|arm| arm.body)
                .chain(*else_branch)
                .collect(),
            ast::Expr::Array { elements, .. } => elements.clone(),
            ast::Expr::Coalesce { left, right, .. } => vec![*left, *right],
            ast::Expr::For { body, .. }
            | ast::Expr::Provide { body, .. }
            | ast::Expr::Let { body, .. } => vec![*body],
            ast::Expr::Block {
                expr: Some(result), ..
            } => vec![*result],
            _ => Vec::new(),
        }
    }

    /// The shortest name that this file has for the union declared at `origin`, aliases aside.
    pub(super) fn visible_union_name(&self, origin: Option<&DeclaringOrigin>) -> Option<Name> {
        let origin = origin?;
        self.module
            .bindings(PreparedNamespace::Type)
            .filter(|binding| {
                self.module
                    .resolve_prepared_item(binding)
                    .is_some_and(|resolved| {
                        resolved.module_identity() == origin.module_identity()
                            && resolved.definition_id() == origin.definition_id()
                    })
            })
            .map(|binding| binding.visible_name.clone())
            .min_by_key(|name| (name.as_str().len(), name.to_string()))
    }
}
