//! Numbers with units: what `50%`, `12px` and `1.5s` mean at the place they are written.
//!
//! <para>A suffix has no meaning of its own. Inference types a suffixed literal, and every form
//! through which a site's type reaches one, as [`Type::PendingUnits`]. The binding site then walks
//! back down with the type it expects and gives each literal its value, after which each form is
//! typed as it would have been had the literals been written as those values. A name that no value
//! has is pending in the same way, and the walk gives it its case; see `bare_cases.rs`. So are values
//! in parentheses, which it gives their record or case; see `positional.rs`.</para>

use super::{ContextualResolution, InferenceContext, UnionEntry};
use crate::semantics::is_object_type;
use crate::ty::{Interval, Occurrence, Primitive, Type, UnionCaseType, UnionType};
use crate::units::{list_names, list_or, Decimal, Unit, Units};
use nx_diagnostics::TextSpan;
use nx_hir::ast::{self, BinOp, Literal, OrderedFloat};
use nx_hir::{ExprId, Item, Name, UnionCaseDef, UnitsClause};

/// What a place where a suffixed literal is written says about its suffix.
#[derive(Debug, Clone)]
pub(super) enum UnitSite {
    /// Nothing is expected, so no suffix means anything.
    Untyped,
    /// A value of this item type is expected.
    Type(Type),
    /// An operand of `*` or `/`, which a percentage scales, or a sum of numbers that is one.
    Scaling(BinOp),
    /// An operand beside a value of this type, which declares no units.
    Beside(Type),
    /// An operand of `+` beside a string.
    Text,
    /// An operand of a sum written where `union` is expected, whose implicit case holds the sum in
    /// a field of type `field_ty`, which declares no units.
    /// `None` when the union has no implicit case, so that it can't hold the sum.
    Summand {
        union: String,
        field_ty: Option<Type>,
    },
}

/// A number written without a unit where the type expected needs one.
#[derive(Debug)]
pub(super) struct UnsuffixedNumber {
    /// The number written.
    value: Decimal,
    /// The units it can be written with.
    units: Vec<OfferedUnit>,
    /// The types its value has to fit.
    types: Vec<(Primitive, Interval)>,
    /// The implicit case to write out for some of the units.
    case: Option<CaseSite>,
}

/// A unit that is accepted where a number is written.
#[derive(Debug)]
struct OfferedUnit {
    unit: Unit,
    /// Whether the suffix alone would be another case of the union expected, so that the number has
    /// to be written as the implicit one.
    is_in_case: bool,
}

/// The implicit case of a union, as a module writes it out.
enum CaseElement {
    /// The start of the element, up to the field's value.
    Start(String),
    /// The case and its union, neither of which the module has a name for.
    Unnamed { case: String, union: String },
}

/// Where an implicit case's field is, for a number written at its union.
#[derive(Debug, Clone)]
pub(super) struct CaseSite {
    /// The units that other cases of the union list, so that a number with one is that case.
    pub(super) taken: Vec<Name>,
    /// The implicit case.
    pub(super) case: ContextualResolution,
    /// The case's field.
    pub(super) field: Name,
}

impl UnsuffixedNumber {
    /// The error, or `None` when the number is itself outside the constraint and no unit helps, so
    /// that the error for its value is enough. `element` is the implicit case written out, where a
    /// unit has to be in it.
    fn message(&self, element: Option<&CaseElement>) -> Option<String> {
        let Self { value, units, .. } = self;
        let unnamed = match element {
            Some(CaseElement::Unnamed { case, union }) => Some((case, union)),
            _ => None,
        };
        let mut choices = Vec::new();
        let mut offer = |number: &Decimal, offered: &OfferedUnit, keeps_value: bool| {
            if self.accepts(&number.times(&offered.unit.factor)) {
                let note = if keeps_value { " (the same value)" } else { "" };
                let suffix = &offered.unit.name;
                match element.filter(|_| offered.is_in_case) {
                    None => choices.push(format!("`{number}{suffix}`{note}")),
                    Some(CaseElement::Start(start)) => {
                        choices.push(format!("`{start}{number}{suffix} />`{note}"));
                    }
                    Some(CaseElement::Unnamed { .. }) => {}
                }
            }
        };
        let (keeping, others): (Vec<_>, Vec<_>) = units
            .iter()
            .partition(|offered| offered.unit.factor == Decimal::one());
        let first = units.first()?;
        if keeping.is_empty() {
            if let Some(number) = value.divided_by(&first.unit.factor) {
                offer(&number, first, true);
            }
        }
        for offered in &keeping {
            offer(value, offered, true);
        }
        // `20` is likelier to be meant as `20%`, while `0.2` hardly ever is `0.2%`. Alone, without the
        // unit that would keep the value, another one would look like the right choice.
        if unnamed.is_none() && (!keeping.is_empty() || value.to_f64().abs() >= 1.0) {
            for offered in &others {
                offer(value, offered, false);
            }
        }
        if choices.is_empty() {
            let names = list_names(units.iter().map(|offered| offered.unit.name.as_str()));
            let help = match unnamed {
                Some((case, union)) => {
                    format!("`{case}` takes {names}, but this module has no name for `{union}`")
                }
                None => format!("the type takes {names}"),
            };
            // Its digits aren't known; see `unsuffixed_numbers_in`.
            let number = match value.to_f64().is_infinite() {
                true => "this number".to_string(),
                false => format!("`{value}`"),
            };
            return self
                .is_within_constraints(value)
                .then(|| format!("{number} needs a unit here; {help}"));
        }
        Some(format!(
            "`{value}` needs a unit here; write {}",
            list_or(&choices)
        ))
    }

    /// Whether every type the number has to fit holds `value`.
    fn accepts(&self, value: &Decimal) -> bool {
        self.types.iter().all(|(base, _)| holds(*base, value)) && self.is_within_constraints(value)
    }

    fn is_within_constraints(&self, value: &Decimal) -> bool {
        self.types.iter().all(|(base, interval)| {
            super::constraints::constant_satisfies(value.to_f64(), *base, interval)
        })
    }
}

/// Whether a number with a unit that comes to `value` can be a `base`.
fn holds(base: Primitive, value: &Decimal) -> bool {
    match base {
        Primitive::Int32 => value
            .to_i64()
            .is_some_and(|value| i32::try_from(value).is_ok()),
        _ if base.is_integer() => value.to_i64().is_some(),
        Primitive::Float32 => !value.is_whole() || value.equals_float(f64::from(value.to_f32())),
        _ => !value.is_whole() || value.equals_float(value.to_f64()),
    }
}

/// What a suffixed literal resolved to, for the rewrite after checking and for editors.
#[derive(Debug, Clone, PartialEq)]
pub struct UnitLiteral {
    /// How many of the stored number one of the unit is: 0.01 for a percentage that scales.
    pub factor: Decimal,
    /// The number the literal stands for: what was written times the factor.
    pub value: Decimal,
    /// The type the literal was read at: its site's, or a union case.
    pub ty: Type,
    /// The value it is rewritten to.
    pub meaning: UnitMeaning,
}

/// The value a suffixed literal is rewritten to.
#[derive(Debug, Clone, PartialEq)]
pub enum UnitMeaning {
    /// A plain number, at the type such a literal has on its own.
    Number(Literal),
    /// A union case with the number, at the field's own width, in its one field.
    Case {
        /// The union case that lists the unit.
        case: ContextualResolution,
        /// The case's one field.
        field: Name,
        /// The field's value.
        value: Literal,
    },
}

impl InferenceContext<'_> {
    /// Gives every pending literal and name in `expr` its meaning at `site`, and returns the type `expr`
    /// then has. An expression with nothing pending keeps its type.
    pub(super) fn resolve_units(&mut self, expr: ExprId, site: &UnitSite) -> Type {
        let recorded = self.recorded_type(expr);
        if recorded != Type::PendingUnits {
            return recorded;
        }
        let ty = match self.expr(expr).clone() {
            ast::Expr::SuffixedLiteral { number, unit, span } => {
                self.resolve_suffixed_literal(expr, &number, &unit, span, site)
            }
            ast::Expr::Ident(_) => self.resolve_bare_name(expr, site),
            ast::Expr::Construct { name, args, span } => match name {
                Some(name) => self.resolve_named_values(expr, &name, &args, span, site),
                None => self.resolve_values(expr, &args, span, site),
            },
            ast::Expr::Call { func, args, span } => {
                self.resolve_named_call(expr, func, &args, span, site)
            }
            ast::Expr::If {
                then_branch,
                else_branch,
                ..
            } => {
                self.resolve_units(then_branch, site);
                if let Some(else_branch) = else_branch {
                    self.resolve_units(else_branch, site);
                }
                self.type_if(then_branch, else_branch)
            }
            ast::Expr::Match {
                arms, else_branch, ..
            } => {
                let bodies: Vec<ExprId> =
                    arms.iter().map(|arm| arm.body).chain(else_branch).collect();
                for body in &bodies {
                    self.resolve_units(*body, site);
                }
                let uncovered = self.uncovered_matches.contains(&expr);
                self.type_match(&bodies, uncovered)
            }
            ast::Expr::Array { elements, span } => {
                for element in &elements {
                    self.resolve_units(*element, site);
                }
                self.type_array(&elements, span)
            }
            ast::Expr::Coalesce { left, right, span } => {
                self.resolve_units(left, site);
                self.resolve_units(right, site);
                self.type_coalesce(left, right, span)
            }
            ast::Expr::For { iterable, body, .. } => {
                self.resolve_units(body, site);
                self.type_for(self.iterated_occurrence(iterable), body)
            }
            ast::Expr::Range {
                start,
                end,
                inclusive,
                span,
            } => {
                let bounds = match site {
                    UnitSite::Type(ty) => match self.prelude_range_argument(ty.item()) {
                        Some(argument) => UnitSite::Type(argument),
                        None if ty.is_error() => UnitSite::Type(Type::Error),
                        None => UnitSite::Untyped,
                    },
                    _ => UnitSite::Untyped,
                };
                self.resolve_units(start, &bounds);
                self.resolve_units(end, &bounds);
                self.type_range(start, end, inclusive, span)
            }
            ast::Expr::Provide { body, .. } | ast::Expr::Let { body, .. } => {
                self.resolve_units(body, site)
            }
            ast::Expr::Block {
                expr: Some(result), ..
            } => self.resolve_units(result, site),
            ast::Expr::BinaryOp { .. } => {
                let site = self.chain_site(expr, site);
                self.resolve_additive(expr, &site)
            }
            ast::Expr::UnaryOp {
                op,
                expr: operand,
                span,
            } => {
                // Only a number can be negated, so no other type reaches the operand.
                let site = match site {
                    UnitSite::Type(ty) if !ty.is_error() && ty.numeric_item().is_none() => {
                        &UnitSite::Untyped
                    }
                    _ => site,
                };
                let operand_ty = self.resolve_units(operand, site).unconstrained();
                self.infer_unop(op, &operand_ty, span)
            }
            // No other form is left pending.
            _ => Type::Error,
        };
        self.env.set_expr_type(expr, ty.clone());
        ty
    }

    /// What a site expecting `expected` says to a suffixed literal written there.
    pub(super) fn unit_site(expected: &Type) -> UnitSite {
        match expected.item() {
            Type::Unknown => UnitSite::Untyped,
            item if is_object_type(item) => UnitSite::Untyped,
            item => UnitSite::Type(item.clone()),
        }
    }

    /// `ty`, the type inference gave `expr`, or what `expr` is at a site expecting `expected` when
    /// it was still pending.
    pub(super) fn settled_at(&mut self, expr: ExprId, ty: Type, expected: &Type) -> Type {
        let case_percent = self.percent_case_values.get(&expr).cloned();
        let ty = if ty == Type::PendingUnits {
            let outer = std::mem::replace(&mut self.case_percent, case_percent.clone());
            let ty = self.resolve_units(expr, &Self::unit_site(expected));
            self.case_percent = outer;
            ty
        } else {
            ty
        };
        self.note_missing_unit(expr, expected, None);
        let percent = match case_percent {
            Some(factor) => (factor != Decimal::percent())
                .then(|| "the value is itself a percentage".to_string()),
            None => {
                let item = expected.item().clone();
                let number = self.prelude_range_argument(&item).unwrap_or(item);
                Self::own_percent(&number)
            }
        };
        match percent {
            Some(meaning) if self.report_scaling(expr, &meaning, None) => Type::Error,
            _ => ty,
        }
    }

    /// Notes each number other than 0 that `expr` writes without a unit where `expected` needs one,
    /// for [`Self::report_missing_units`], and that `expr` is where units are taken. `case` is given
    /// where `expected` is the type of the implicit case's field, and the number is written at the
    /// union.
    ///
    /// <para>`duration=250` doesn't say whether that is milliseconds or seconds. Only a number that
    /// is itself the value is noted: one in arithmetic may be a count, as in `used / 40`.</para>
    pub(super) fn note_missing_unit(
        &mut self,
        expr: ExprId,
        expected: &Type,
        case: Option<&CaseSite>,
    ) {
        let item = expected.item();
        let bounds = self.prelude_range_argument(item);
        let number_ty = bounds.as_ref().unwrap_or(item);
        let Some(base) = number_ty.numeric_item() else {
            return;
        };
        if case.is_none() && bounds.is_none() && !number_ty.units().is_empty() {
            self.unit_sites.insert(expr, item.clone());
        }
        if number_ty.units().is_required() {
            let units: Vec<Unit> = number_ty.units().iter().cloned().collect();
            let interval = number_ty
                .constraint()
                .map_or(Interval::ALL, |(_, interval)| interval);
            self.note_unsuffixed_numbers(expr, &units, (base, interval), case);
        }
    }

    /// Like [`Self::note_missing_unit`], for the numbers in `operand` that stand in for a value
    /// which needs a unit. It is written in a calculation or a comparison and reads its suffixes at
    /// `site`: the 20 of `price * (1 - (discount ?? 20))` stands in for a percentage.
    ///
    /// <para>Elsewhere the type expected of the value decides what `20%` would be.</para>
    fn note_missing_units_in_stand_ins(&mut self, operand: ExprId, site: &UnitSite) {
        let UnitSite::Type(ty) = site else {
            return;
        };
        if ty.units().is_empty() {
            return;
        }
        if let Some((op, lhs, rhs, _)) = self.additive_parts(operand) {
            for (part, other) in [(lhs, rhs), (rhs, lhs)] {
                // A `+` beside a string makes text, where no suffix has a meaning. A sum in it is
                // a number first.
                let makes_text = op == BinOp::Add && self.recorded_type(other) == Type::string();
                if !makes_text || self.additive_parts(part).is_some() {
                    self.note_missing_units_in_stand_ins(part, site);
                }
            }
            return;
        }
        if matches!(
            self.expr(operand),
            ast::Expr::BinaryOp { .. } | ast::Expr::Range { .. }
        ) {
            return;
        }
        if matches!(
            self.expr(operand),
            ast::Expr::Coalesce { .. } | ast::Expr::If { .. } | ast::Expr::Match { .. }
        ) {
            if let Some(value) = self.value_needing_unit(operand) {
                // A suffix is read by the units of the site, so it says the same only where both
                // give it the same factor.
                let read = ty.units();
                let units: Vec<Unit> = value
                    .units()
                    .iter()
                    .filter(|unit| read.get(unit.name.as_str()) == Some(*unit))
                    .cloned()
                    .collect();
                if let Some(base) = ty.numeric_item().filter(|_| !units.is_empty()) {
                    // The constraint of the value beside it is not the number's.
                    self.note_unsuffixed_numbers(operand, &units, (base, Interval::ALL), None);
                }
            }
        }
        for part in self.valued_parts(operand) {
            self.note_missing_units_in_stand_ins(part, site);
        }
    }

    /// The type of the first value that `expr` can have which needs a unit, as that of `delay` in
    /// `delay ?? 250`. A calculated value needs none.
    fn value_needing_unit(&self, expr: ExprId) -> Option<Type> {
        let ty = self.env.get_expr_type(expr)?;
        if ty.units().is_required() {
            return Some(ty.item().clone());
        }
        match self.expr(expr) {
            ast::Expr::BinaryOp { .. }
            | ast::Expr::UnaryOp { .. }
            | ast::Expr::Range { .. }
            | ast::Expr::Array { .. } => None,
            _ => self
                .valued_parts(expr)
                .into_iter()
                .find_map(|part| self.value_needing_unit(part)),
        }
    }

    fn note_unsuffixed_numbers(
        &mut self,
        expr: ExprId,
        units: &[Unit],
        ty: (Primitive, Interval),
        case: Option<&CaseSite>,
    ) {
        let mut numbers = Vec::new();
        self.unsuffixed_numbers_in(expr, ty.0, true, &mut numbers);
        for (number, value, is_direct) in numbers {
            let offered = units.iter().filter_map(|unit| {
                let taken_by = case.filter(|case| case.taken.contains(&unit.name));
                // Below a minus, `%` could mean the other case; see `report_scaling`.
                if taken_by.is_some() && !is_direct && unit.name.as_str() == "%" {
                    return None;
                }
                Some(OfferedUnit {
                    unit: unit.clone(),
                    is_in_case: taken_by.is_some() && is_direct,
                })
            });
            let units: Vec<_> = offered.collect();
            if units.is_empty() {
                continue;
            }
            let noted = self
                .unsuffixed_numbers
                .entry(number)
                .or_insert_with(|| UnsuffixedNumber {
                    value,
                    units: Vec::new(),
                    types: Vec::new(),
                    case: None,
                });
            noted.units = units;
            noted.case = case.cloned();
            noted.types.push(ty);
        }
    }

    /// Reports the numbers [`Self::note_missing_unit`] found, once every type expected of each is
    /// known.
    pub(super) fn report_missing_units(&mut self) {
        for (number, noted) in std::mem::take(&mut self.unsuffixed_numbers) {
            let site = (noted.case.as_ref())
                .filter(|_| noted.units.iter().any(|offered| offered.is_in_case));
            let element = site.map(|site| self.case_element(site));
            if let Some(message) = noted.message(element.as_ref()) {
                let span = self.expr_span(number);
                self.error("missing-unit", message, span);
            }
        }
    }

    /// The implicit case of `site` as this module writes it out. The union may be known here only
    /// under another name, or not at all.
    fn case_element(&mut self, site: &CaseSite) -> CaseElement {
        let ContextualResolution {
            type_name,
            member,
            origin,
        } = &site.case;
        let name = match origin {
            Some(origin) => self
                .visible_union_name(Some(origin))
                .or_else(|| self.visible_union_alias(origin)),
            None => Some(type_name.clone()),
        };
        match name {
            Some(name) => CaseElement::Start(format!("<{name}.{member} {}=", site.field)),
            None => CaseElement::Unnamed {
                case: format!("{type_name}.{member}"),
                union: type_name.to_string(),
            },
        }
    }

    /// The plain numbers other than 0 that `expr` can have as its value, negated ones included, and
    /// that a `base` holds. Each comes with whether the site's type reaches it as it is, and not
    /// through the minus of `-(p ?? 0.2)` or a range.
    fn unsuffixed_numbers_in(
        &self,
        expr: ExprId,
        base: Primitive,
        is_direct: bool,
        found: &mut Vec<(ExprId, Decimal, bool)>,
    ) {
        // One the type can't hold is an error of its own.
        let written = |expr, sign: &str| match self.expr(expr) {
            ast::Expr::Literal(Literal::Int(value)) => Some((
                format!("{sign}{value}"),
                if base.is_float() {
                    base.represents_integer_exactly(*value)
                } else {
                    base != Primitive::Int32 || i32::try_from(*value).is_ok()
                },
            )),
            // A number that large is infinite by now, and any other that is stands for it. A minus
            // before a literal is part of it.
            ast::Expr::Literal(Literal::Float(value)) if value.0.is_infinite() => {
                let sign = if value.0 < 0.0 { "-" } else { sign };
                Some((format!("{sign}1e400"), base.is_float()))
            }
            ast::Expr::Literal(Literal::Float(value)) => {
                Some((format!("{sign}{}", value.0), base.is_float()))
            }
            _ => None,
        };
        let number = match self.expr(expr) {
            ast::Expr::UnaryOp {
                op: ast::UnOp::Neg,
                expr: operand,
                ..
            } => written(*operand, "-"),
            _ => written(expr, ""),
        };
        if let Some((number, is_held)) = number {
            let value = Decimal::parse(&number).filter(|value| is_held && value.to_f64() != 0.0);
            found.extend(value.map(|value| (expr, value, is_direct)));
            return;
        }
        let is_direct = match self.expr(expr) {
            ast::Expr::BinaryOp { .. } => return,
            ast::Expr::UnaryOp { .. } | ast::Expr::Range { .. } => false,
            _ => is_direct,
        };
        for part in self.valued_parts(expr) {
            self.unsuffixed_numbers_in(part, base, is_direct, found);
        }
    }

    /// Whether `Percentage` in this module is the prelude's.
    fn has_prelude_percentage(&self) -> bool {
        self.type_aliases
            .get(&Name::new(nx_hir::PRELUDE_PERCENTAGE_NAME))
            .is_some_and(|alias| alias.origin.module_identity() == nx_hir::PRELUDE_MODULE_IDENTITY)
    }

    /// What `%` means at the numeric type `ty`, when it lists one that is not a hundredth.
    pub(super) fn own_percent(ty: &Type) -> Option<String> {
        let factor = ty.units().get("%")?.factor.clone();
        let whole = Decimal::parse("100")?.times(&factor);
        (factor != Decimal::percent()).then(|| format!("100% is {whole}"))
    }

    /// What one `%` is of the number that `case` stores, when it lists `%`.
    pub(super) fn percent_of_case(case: &UnionCaseDef) -> Option<Decimal> {
        let units = Units::from_clause(case.units.as_ref()?);
        units.get("%").map(|unit| unit.factor.clone())
    }

    /// Reports each percentage read as hundredths in `expr`, which is written where `%` has another
    /// meaning, since `meaning`. `case` is how to write a computed percentage there. False when
    /// there is none.
    ///
    /// <para>The walk goes through arithmetic and the forms a site's type reaches through. An
    /// argument, a condition and a value read by name have sites of their own.</para>
    pub(super) fn report_scaling(
        &mut self,
        expr: ExprId,
        meaning: &str,
        case: Option<&str>,
    ) -> bool {
        // For the same reason, a number in it is not one to write with a `%` of hundredths.
        self.reject_percents(expr);
        let mut literals = Vec::new();
        self.fraction_percentages_in(expr, &mut literals);
        for literal in &literals {
            let Some(UnitLiteral { value, .. }) = self.unit_literals.remove(literal) else {
                continue;
            };
            self.fraction_percentages.remove(literal);
            self.rejected_unit_literals.insert(*literal);
            let written = self.suffixed_text(*literal);
            let span = self.expr_span(*literal);
            let case = case.map_or_else(String::new, |case| {
                format!("; for a percentage, write the case, as in `{case}`")
            });
            self.error(
                "unit-literal-type-mismatch",
                format!(
                    "`{written}` would be the number {value} here, and since {meaning}, it could be \
                     meant as either; for the number, write `{value}`{case}"
                ),
                span,
            );
        }
        !literals.is_empty()
    }

    /// Leaves `%` out of what a number noted in `expr` can be written with, where it would be read as
    /// hundredths.
    fn reject_percents(&mut self, expr: ExprId) {
        if let Some(noted) = self.unsuffixed_numbers.get_mut(&expr) {
            noted.units.retain(|OfferedUnit { unit, .. }| {
                unit.name.as_str() != "%" || unit.factor != Decimal::percent()
            });
            if noted.units.is_empty() {
                self.unsuffixed_numbers.remove(&expr);
            }
        }
        for part in self.valued_parts(expr) {
            self.reject_percents(part);
        }
    }

    fn suffixed_text(&self, expr: ExprId) -> String {
        match self.expr(expr) {
            ast::Expr::SuffixedLiteral { number, unit, .. } => format!("{number}{unit}"),
            _ => String::new(),
        }
    }

    fn fraction_percentages_in(&self, expr: ExprId, found: &mut Vec<ExprId>) {
        if self.fraction_percentages.contains(&expr) {
            found.push(expr);
            return;
        }
        for part in self.valued_parts(expr) {
            self.fraction_percentages_in(part, found);
        }
    }

    /// The parts that make up the value of `expr`: the operands of arithmetic, and what a site's
    /// type reaches in a form. Empty for any other expression.
    fn valued_parts(&self, expr: ExprId) -> Vec<ExprId> {
        match self.expr(expr) {
            ast::Expr::BinaryOp {
                lhs,
                op: BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod,
                rhs,
                ..
            } => vec![*lhs, *rhs],
            ast::Expr::UnaryOp {
                op: ast::UnOp::Neg,
                expr,
                ..
            } => vec![*expr],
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
            ast::Expr::Range { start, end, .. } => vec![*start, *end],
            ast::Expr::For { body, .. }
            | ast::Expr::Provide { body, .. }
            | ast::Expr::Let { body, .. } => vec![*body],
            ast::Expr::Block {
                expr: Some(result), ..
            } => vec![*result],
            _ => Vec::new(),
        }
    }

    /// Whether `expr` is made of written numbers alone, as `1 - 20%` is.
    fn is_written_number(&self, expr: ExprId) -> bool {
        match self.expr(expr) {
            ast::Expr::Literal(Literal::Int(_) | Literal::Float(_))
            | ast::Expr::SuffixedLiteral { .. } => true,
            _ => {
                let parts = self.valued_parts(expr);
                !parts.is_empty() && parts.iter().all(|part| self.is_written_number(*part))
            }
        }
    }

    pub(super) fn recorded_type(&self, expr: ExprId) -> Type {
        self.env.get_expr_type(expr).cloned().unwrap_or(Type::Error)
    }

    /// How many times a `for` over `iterable` runs its body.
    pub(super) fn iterated_occurrence(&self, iterable: ExprId) -> Occurrence {
        match self.recorded_type(iterable) {
            Type::Seq { occ, .. } => occ,
            // A range iterates zero or more times.
            _ => Occurrence::ZERO_OR_MORE,
        }
    }

    pub(super) fn any_pending(&self, exprs: &[ExprId]) -> bool {
        exprs
            .iter()
            .any(|expr| self.env.get_expr_type(*expr) == Some(&Type::PendingUnits))
    }

    /// The plain literal `expr` is, or that a suffixed literal resolved to.
    pub(super) fn numeric_literal(&self, expr: ExprId) -> Option<Literal> {
        match self.expr(expr) {
            ast::Expr::Literal(literal) => Some(literal.clone()),
            ast::Expr::SuffixedLiteral { .. } => match &self.unit_literals.get(&expr)?.meaning {
                UnitMeaning::Number(literal) => Some(literal.clone()),
                UnitMeaning::Case { .. } => None,
            },
            _ => None,
        }
    }

    /// Rounds a resolved literal to `float32` from its exact value, so that taking the narrower
    /// type at its site does not round it a second time.
    pub(super) fn narrow_unit_literal(&mut self, expr: ExprId) {
        if let Some(UnitLiteral {
            value,
            meaning: UnitMeaning::Number(literal @ Literal::Float(_)),
            ..
        }) = self.unit_literals.get_mut(&expr)
        {
            *literal = Literal::Float(OrderedFloat(f64::from(value.to_f32())));
        }
    }

    /// The type of a suffixed literal inference reaches: the one it resolved to, when an earlier
    /// visit did.
    pub(super) fn infer_suffixed_literal(&mut self, expr: ExprId) -> Type {
        if self.rejected_unit_literals.contains(&expr) {
            return Type::Error;
        }
        match self.unit_literals.get(&expr) {
            Some(literal) => match &literal.meaning {
                UnitMeaning::Number(Literal::Int(_)) => Type::int(),
                UnitMeaning::Number(_) => Type::float64(),
                UnitMeaning::Case { .. } => literal.ty.clone(),
            },
            None => Type::PendingUnits,
        }
    }

    // ---- Operators ----

    /// Types `+` and `-` with every operand, nested ones included, left pending when any is.
    fn infer_additive(&mut self, expr: ExprId) -> Type {
        let Some((op, lhs, rhs, span)) = self.additive_parts(expr) else {
            return self.infer_for_site(expr);
        };
        let lhs_ty = self.infer_additive(lhs);
        let rhs_ty = self.infer_additive(rhs);
        let ty = if self.any_pending(&[lhs, rhs]) {
            Type::PendingUnits
        } else {
            self.type_binop(expr, op, (lhs, lhs_ty), (rhs, rhs_ty), span)
        };
        self.env.set_expr_type(expr, ty.clone());
        ty
    }

    /// Infers an operator, resolving each suffixed operand by the operand beside it.
    ///
    /// <para>A chain of `+` and `-` whose operands declare no units stays pending: the type the
    /// whole chain's site expects may declare some.</para>
    pub(super) fn infer_binop(
        &mut self,
        expr: ExprId,
        op: BinOp,
        lhs: ExprId,
        rhs: ExprId,
        span: TextSpan,
    ) -> Type {
        if matches!(op, BinOp::Add | BinOp::Sub) {
            let ty = self.infer_additive(expr);
            let Some(units) = self.chain_units(expr) else {
                return ty;
            };
            let site = UnitSite::Type(units);
            self.note_missing_units_in_stand_ins(expr, &site);
            return if ty == Type::PendingUnits {
                self.resolve_additive(expr, &site)
            } else {
                ty
            };
        }

        let mut lhs_ty = self.infer_for_site(lhs);
        let mut rhs_ty = self.infer_for_site(rhs);
        // A record constructed by its name has a type, so it gives the other side one.
        if lhs_ty == Type::PendingUnits && rhs_ty == Type::PendingUnits {
            if self.has_own_type(lhs) {
                lhs_ty = self.resolve_units(lhs, &UnitSite::Untyped);
            } else if self.has_own_type(rhs) {
                rhs_ty = self.resolve_units(rhs, &UnitSite::Untyped);
            }
        }
        if matches!(op, BinOp::Eq | BinOp::Ne) {
            self.hint_at_hidden_cases(lhs, &rhs_ty, None);
            self.hint_at_hidden_cases(rhs, &lhs_ty, None);
        }
        let lhs_site = self.operand_site(op, lhs, rhs);
        let rhs_site = self.operand_site(op, rhs, lhs);
        self.note_missing_units_in_stand_ins(lhs, &lhs_site);
        self.note_missing_units_in_stand_ins(rhs, &rhs_site);
        let lhs_ty = self.resolve_units_of(lhs, lhs_ty, &lhs_site);
        let rhs_ty = self.resolve_units_of(rhs, rhs_ty, &rhs_site);
        self.type_binop(expr, op, (lhs, lhs_ty), (rhs, rhs_ty), span)
    }

    fn resolve_units_of(&mut self, expr: ExprId, ty: Type, site: &UnitSite) -> Type {
        if ty == Type::PendingUnits {
            self.resolve_units(expr, site)
        } else {
            ty
        }
    }

    /// What `operand` of `op`, beside `other`, reads its suffixes by. Both have been inferred, and
    /// neither resolved.
    ///
    /// <para>A form with a value whose type declares units, as `discount ?? 20%`, reads them by
    /// that type. In a comparison only a number does: beside a union or a range, the other operand
    /// decides.</para>
    fn operand_site(&self, op: BinOp, operand: ExprId, other: ExprId) -> UnitSite {
        let other_ty = self.recorded_type(other);
        let item = other_ty.item();
        let pending = other_ty == Type::PendingUnits;
        let is_number = pending || item.numeric_item().is_some();
        let scales = matches!(op, BinOp::Mul | BinOp::Div);

        if scales || is_number {
            if let Some(units) = self.chain_units(operand) {
                return UnitSite::Type(units);
            }
        }
        if scales {
            return UnitSite::Scaling(op);
        }
        if matches!(op, BinOp::And | BinOp::Or) {
            return UnitSite::Untyped;
        }
        let is_equality = matches!(op, BinOp::Eq | BinOp::Ne);
        if !is_number {
            return match item {
                Type::Error => UnitSite::Type(Type::Error),
                _ if is_equality => Self::unit_site(item),
                _ => UnitSite::Beside(item.clone()),
            };
        }
        if let Some(units) = self.chain_units(other) {
            return UnitSite::Type(units);
        }
        if pending && is_equality {
            let has_cases_or_bounds = |_, ty: &Type| {
                matches!(ty, Type::Union(_) | Type::UnionCase(_))
                    || self.positional_site(ty)
                    || self.prelude_range_argument(ty).is_some()
            };
            let value = self
                .first_operand(operand, &has_cases_or_bounds)
                .or_else(|| self.first_operand(other, &has_cases_or_bounds));
            if let Some(ty) = value {
                return Self::unit_site(&ty);
            }
        }
        if self.has_unknown_operand(operand) || self.has_unknown_operand(other) {
            UnitSite::Type(Type::Error)
        } else if pending {
            UnitSite::Untyped
        } else {
            UnitSite::Beside(item.clone())
        }
    }

    fn additive_parts(&self, expr: ExprId) -> Option<(BinOp, ExprId, ExprId, TextSpan)> {
        match self.expr(expr) {
            ast::Expr::BinaryOp {
                lhs,
                op: op @ (BinOp::Add | BinOp::Sub),
                rhs,
                span,
            } => Some((*op, *lhs, *rhs, *span)),
            _ => None,
        }
    }

    /// The type of the first operand of a `+` and `-` chain, from the left, that `wanted` accepts.
    ///
    /// <para>A form counts by the values in it when its own type isn't accepted: the units of
    /// `discount` are lost in the type of `discount ?? 0`. A product has none, and the bounds of a
    /// range have a type of their own.</para>
    fn first_operand(&self, expr: ExprId, wanted: &dyn Fn(ExprId, &Type) -> bool) -> Option<Type> {
        let ty = self.env.get_expr_type(expr)?;
        let is_sum = self.additive_parts(expr).is_some();
        if !is_sum && wanted(expr, ty.item()) {
            return Some(ty.item().clone());
        }
        let parts = match self.expr(expr) {
            ast::Expr::Range { .. } => Vec::new(),
            ast::Expr::BinaryOp { .. } if !is_sum => Vec::new(),
            _ => self.valued_parts(expr),
        };
        parts
            .into_iter()
            .find_map(|part| self.first_operand(part, wanted))
    }

    /// Whether `expr` holds an operand of unknown type, which may declare units: one already
    /// reported, or a name that no value or function has.
    fn has_unknown_operand(&self, expr: ExprId) -> bool {
        let is_unknown = |operand, ty: &Type| {
            ty.is_error()
                || (*ty == Type::PendingUnits
                    && matches!(
                        self.expr(operand),
                        ast::Expr::Ident(_) | ast::Expr::Call { .. }
                    ))
        };
        self.first_operand(expr, &is_unknown).is_some()
    }

    fn chain_units(&self, expr: ExprId) -> Option<Type> {
        self.first_operand(expr, &|_, ty| !ty.units().is_empty())
    }

    /// What the literals of a chain whose operands declare no units read their suffixes by, when
    /// the chain is written at `site`.
    fn chain_site(&self, expr: ExprId, site: &UnitSite) -> UnitSite {
        match site {
            UnitSite::Type(ty) if ty.is_error() || !ty.units().is_empty() => site.clone(),
            // An operand of unknown type may declare units, so its chain is not said to have none.
            _ if self.has_unknown_operand(expr) => UnitSite::Type(Type::Error),
            UnitSite::Type(ty) if ty.numeric_item().is_some() => UnitSite::Beside(ty.clone()),
            // In a product, `1 - 20%` is a fraction. Beside a value, `price + 10%` is not.
            UnitSite::Scaling(_) if self.is_written_number(expr) => site.clone(),
            UnitSite::Beside(_) | UnitSite::Summand { .. } => site.clone(),
            _ => {
                // The type of a written number is not one its author wrote.
                let beside = self.first_operand(expr, &|operand, ty| {
                    ty.numeric_item().is_some() && !self.is_written_number(operand)
                });
                match (beside, site) {
                    (Some(ty), _) => UnitSite::Beside(ty),
                    (None, UnitSite::Type(union @ (Type::Union(_) | Type::UnionCase(_))))
                        if !matches!(union, Type::Union(_))
                            || !self.listed_units(union).is_empty() =>
                    {
                        UnitSite::Summand {
                            union: union.to_string(),
                            field_ty: None,
                        }
                    }
                    (None, UnitSite::Type(_)) if self.is_written_number(expr) => site.clone(),
                    _ => UnitSite::Untyped,
                }
            }
        }
    }

    /// Resolves the pending operands of a `+` and `-` chain, all at `site`, and types the chain.
    fn resolve_additive(&mut self, expr: ExprId, site: &UnitSite) -> Type {
        let recorded = self.recorded_type(expr);
        let Some((op, lhs, rhs, span)) = self.additive_parts(expr) else {
            return self.resolve_units(expr, site);
        };
        if recorded != Type::PendingUnits {
            return recorded;
        }
        // A nested sum is typed first, so that a literal beside one that makes a string is seen
        // to be beside a string.
        for operand in [lhs, rhs] {
            if self.additive_parts(operand).is_some() {
                self.resolve_additive(operand, site);
            }
        }
        for (operand, other) in [(lhs, rhs), (rhs, lhs)] {
            if op == BinOp::Add && self.recorded_type(other) == Type::string() {
                self.resolve_units(operand, &UnitSite::Text);
            } else {
                self.resolve_units(operand, site);
            }
        }
        let (lhs_ty, rhs_ty) = (self.recorded_type(lhs), self.recorded_type(rhs));
        let ty = self.type_binop(expr, op, (lhs, lhs_ty), (rhs, rhs_ty), span);
        self.env.set_expr_type(expr, ty.clone());
        ty
    }

    // ---- One literal ----

    fn resolve_suffixed_literal(
        &mut self,
        expr: ExprId,
        number: &str,
        unit: &Name,
        span: TextSpan,
        site: &UnitSite,
    ) -> Type {
        let written = format!("{number}{unit}");
        let resolved = Decimal::parse(number)
            .and_then(|number| self.read_suffix(&number, unit, &written, span, site));
        match resolved {
            Some(literal) => {
                if unit.as_str() == "%"
                    && literal.factor == Decimal::percent()
                    && matches!(literal.meaning, UnitMeaning::Number(_))
                {
                    self.fraction_percentages.insert(expr);
                }
                self.unit_literals.insert(expr, literal);
            }
            None => {
                self.rejected_unit_literals.insert(expr);
            }
        }
        self.infer_suffixed_literal(expr)
    }

    /// The meaning of `written`, which is `number` with the suffix `unit`, at `site`; `None` once
    /// it is reported to have none.
    fn read_suffix(
        &mut self,
        number: &Decimal,
        unit: &Name,
        written: &str,
        span: TextSpan,
        site: &UnitSite,
    ) -> Option<UnitLiteral> {
        let is_percent = unit.as_str() == "%";
        let fraction = number.times(&Decimal::percent());
        let ty = match site {
            UnitSite::Type(ty) => ty,
            UnitSite::Scaling(_) if is_percent => {
                let factor = Decimal::percent();
                return self.number_at(number, factor, &Type::float64(), written, span);
            }
            UnitSite::Untyped => {
                let such_as = if is_percent && self.has_prelude_percentage() {
                    format!(", such as `{}`", nx_hir::PRELUDE_PERCENTAGE_NAME)
                } else {
                    String::new()
                };
                let plain = if is_percent {
                    format!(", or write `{fraction}`")
                } else {
                    String::new()
                };
                self.error(
                    "unit-literal-without-type",
                    format!(
                        "Nothing here says what `{unit}` means in `{written}`; add a type \
                         annotation, naming a type that declares `{unit}` in its `units`{such_as}{plain}"
                    ),
                    span,
                );
                return None;
            }
            UnitSite::Scaling(op) => {
                self.error(
                    "unit-literal-type-mismatch",
                    format!(
                        "`{written}` cannot scale a value: beside `{}`, a number takes no suffix \
                         but `%`",
                        super::binop_spelling(*op)
                    ),
                    span,
                );
                return None;
            }
            UnitSite::Beside(other) if is_percent && other.numeric_item().is_some() => {
                let plain = if let Some(factor) = &self.case_percent {
                    percentage_without_suffix(&number.times(factor))
                } else if other.numeric_item().is_some_and(|base| base.is_float()) {
                    format!("; for the number {fraction}, write `{fraction}`")
                } else {
                    String::new()
                };
                self.error(
                    "unknown-unit",
                    format!(
                        "`{written}` takes the units of the value beside it, and `{other}` lists \
                         no `%`{plain}"
                    ),
                    span,
                );
                return None;
            }
            UnitSite::Beside(other) => {
                self.error(
                    "unknown-unit",
                    format!(
                        "`{written}` takes the units of the value beside it, and `{other}` \
                         declares no units"
                    ),
                    span,
                );
                return None;
            }
            UnitSite::Summand { union, field_ty } => {
                let result = field_ty.as_ref().map_or_else(String::new, |ty| {
                    format!(", and the result is a `{ty}`, which declares no units")
                });
                self.error(
                    "unknown-unit",
                    format!(
                        "`{written}` cannot be part of a calculation here: only on its own can a \
                         number with a unit be a `{union}`{result}"
                    ),
                    span,
                );
                return None;
            }
            UnitSite::Text => {
                self.error(
                    "unit-literal-type-mismatch",
                    format!(
                        "`{written}` is a number with a unit, not text; to join it to a string, \
                         write it in the text, as in `\"… {written}\"`"
                    ),
                    span,
                );
                return None;
            }
        };

        match ty {
            // Reported where the type was written, or by the check for literals left without a value.
            Type::Error => return None,
            Type::Union(union_ty) => {
                let union_ty = union_ty.clone();
                return self.case_at(number, unit, &union_ty, None, written, span);
            }
            Type::UnionCase(case_ty) => {
                let UnionCaseType { union, case, .. } = case_ty;
                let entry = self.union_entry_for(union, case_ty.origin())?;
                let (shape, case) = (entry.shape(), case.clone());
                return self.case_at(number, unit, &shape, Some(&case), written, span);
            }
            _ => {}
        }

        let Some(base) = ty.numeric_item() else {
            let hint = if *ty == Type::string() {
                format!("; for text, write `\"{written}\"`")
            } else {
                String::new()
            };
            self.error(
                "unit-literal-type-mismatch",
                format!("`{written}` is a number with a unit, and a `{ty}` is expected here{hint}"),
                span,
            );
            return None;
        };

        let units = ty.units();
        if let Some(unit) = units.get(unit.as_str()) {
            return self.number_at(number, unit.factor.clone(), ty, written, span);
        }
        let case_percent = self.case_percent.as_ref().filter(|_| is_percent);
        let accepted = if let Some(factor) = case_percent {
            percentage_without_suffix(&number.times(factor))
        } else if !units.is_empty() {
            format!("; its units are {}", units.listed())
        } else if is_percent && base == Primitive::Float64 && self.has_prelude_percentage() {
            format!(
                "; for the number {fraction}, write `{fraction}`; if its values are percentages, \
                 use the type `{}`",
                nx_hir::PRELUDE_PERCENTAGE_NAME
            )
        } else if is_percent && base.is_float() {
            format!(
                "; for the number {fraction}, write `{fraction}`; if its values are fractions, \
                 name a type that says so, as in `type Fraction = {base} units {{ %=0.01 }}`"
            )
        } else {
            "; it declares no units".into()
        };
        self.error(
            "unknown-unit",
            format!("`{ty}` has no unit `{unit}`, so it does not take `{written}`{accepted}"),
            span,
        );
        None
    }

    /// The number `written` stands for at the numeric type `ty`.
    fn number_at(
        &mut self,
        number: &Decimal,
        factor: Decimal,
        ty: &Type,
        written: &str,
        span: TextSpan,
    ) -> Option<UnitLiteral> {
        let value = number.times(&factor);
        let base = ty.numeric_item()?;
        let literal = self.unit_number(&value, base, written, span)?;
        Some(UnitLiteral {
            factor,
            value,
            ty: ty.clone(),
            meaning: UnitMeaning::Number(literal),
        })
    }

    /// `value` as a literal of `base`: an integer literal, or a real one rounded once. A whole
    /// number follows the rules of an integer literal, since that is how it would be written.
    fn unit_number(
        &mut self,
        value: &Decimal,
        base: Primitive,
        written: &str,
        span: TextSpan,
    ) -> Option<Literal> {
        if base.is_integer() {
            if !value.is_whole() {
                self.error(
                    "unit-literal-not-whole",
                    format!("`{written}` is {value}, and `{base}` holds whole numbers only"),
                    span,
                );
                return None;
            }
            let fits = value
                .to_i64()
                .filter(|value| base != Primitive::Int32 || i32::try_from(*value).is_ok());
            if fits.is_none() {
                self.error(
                    "integer-literal-out-of-range",
                    format!("`{written}` is {value}, which is out of range for `{base}`"),
                    span,
                );
            }
            return fits.map(Literal::Int);
        }

        let rounded = if base == Primitive::Float32 {
            f64::from(value.to_f32())
        } else {
            value.to_f64()
        };
        if value.is_whole() && !value.equals_float(rounded) {
            self.error(
                "float-literal-not-exact",
                format!("`{written}` is {value}, which is not exactly representable as `{base}`"),
                span,
            );
            return None;
        }
        Some(Literal::Float(OrderedFloat(rounded)))
    }

    /// The case of `union_ty` that lists `unit`, holding the number `written` stands for. With
    /// `only`, the site takes that case alone.
    fn case_at(
        &mut self,
        number: &Decimal,
        unit: &Name,
        union_ty: &UnionType,
        only: Option<&Name>,
        written: &str,
        span: TextSpan,
    ) -> Option<UnitLiteral> {
        let entry = self
            .union_entry_for(&union_ty.name, union_ty.origin())
            .cloned()?;
        let cases: Vec<(&UnionCaseDef, Units)> = entry
            .def
            .cases
            .iter()
            .filter(|case| only.is_none_or(|only| case.name == *only))
            .filter_map(|case| Some((case, Units::from_clause(case.units.as_ref()?))))
            .collect();
        let found = cases
            .iter()
            .find_map(|(case, units)| Some((*case, units.get(unit.as_str())?)));
        let Some((case, listed)) = found else {
            let mut name = self.display_union_name(union_ty);
            if let Some(only) = only {
                name = format!("{name}.{only}");
            }
            let units: Vec<Name> = match only {
                Some(_) => cases
                    .iter()
                    .flat_map(|(_, units)| units.iter().map(|unit| unit.name.clone()))
                    .collect(),
                None => self.units_at_union(&Type::Union(union_ty.clone())),
            };
            let accepted = if units.is_empty() {
                "it takes no units".to_string()
            } else {
                format!(
                    "its units are {}",
                    list_names(units.iter().map(|unit| unit.as_str()))
                )
            };
            self.error(
                "unknown-unit",
                format!(
                    "`{name}` has no unit `{unit}`, so it does not take `{written}`; {accepted}"
                ),
                span,
            );
            return None;
        };

        // A case that cannot hold one number is reported where the union is declared.
        let (field, field_ty) = self.unit_field(&entry, case).ok()?;
        let base = field_ty.numeric_item()?;
        let value = number.times(&listed.factor);
        let literal = self.unit_number(&value, base, written, span)?;
        let literal = match (literal, base) {
            (Literal::Int(value), Primitive::Int32) => Literal::Int32(i32::try_from(value).ok()?),
            (Literal::Float(value), Primitive::Float32) => Literal::Float32(value),
            (literal, _) => literal,
        };
        if let Some((_, interval)) = field_ty.constraint() {
            let stored = match &literal {
                Literal::Int(value) => *value as f64,
                Literal::Int32(value) => f64::from(*value),
                Literal::Float(value) | Literal::Float32(value) => value.0,
                _ => return None,
            };
            if !super::constraints::constant_satisfies(stored, base, &interval) {
                self.error(
                    "constraint-violation",
                    format!(
                        "`{written}` is {value}, which is outside the constraint for `{field}`: \
                         `{field_ty}`"
                    ),
                    span,
                );
                return None;
            }
        }
        Some(UnitLiteral {
            factor: listed.factor.clone(),
            value,
            ty: entry.case_type(case.name.clone()),
            meaning: UnitMeaning::Case {
                case: ContextualResolution {
                    type_name: union_ty.name.clone(),
                    member: case.name.clone(),
                    origin: entry.origin.clone(),
                },
                field,
                value: literal,
            },
        })
    }

    // ---- `units` clauses ----

    /// The one numeric field a case with a `units` clause stores its number in, or what is wrong
    /// with the case.
    fn unit_field(
        &mut self,
        entry: &UnionEntry,
        case: &UnionCaseDef,
    ) -> Result<(Name, Type), String> {
        let mut fields = self.case_fields(entry, case);
        match (fields.pop(), fields.len()) {
            (None, _) => Err("has no field".to_string()),
            (Some(field), 0) if field.optional => {
                Err(format!("may leave out its field `{}`", field.name))
            }
            (Some(field), 0) if field.ty.is_error() || is_one_number(&field.ty) => {
                Ok((field.name, field.ty))
            }
            (Some(field), 0) => Err(format!("has the field `{}`, a `{}`", field.name, field.ty)),
            (Some(_), others) => Err(format!("has {} fields", others + 1)),
        }
    }

    /// Reports each `units` clause of this module on something that cannot store its number.
    pub(super) fn validate_units_clauses(&mut self) {
        for item in self.module.raw_module().items().to_vec() {
            match item {
                Item::TypeAlias(alias) => {
                    let Some(clause) = alias.units.as_ref() else {
                        continue;
                    };
                    let ty = self
                        .resolved_type_aliases
                        .get(&alias.name)
                        .cloned()
                        .unwrap_or(Type::Error);
                    if !ty.is_error() && !is_one_number(&ty) {
                        self.error(
                            "invalid-units",
                            format!(
                                "Units apply to one number, and '{}' is a `{ty}`",
                                alias.name
                            ),
                            clause.span,
                        );
                    }
                }
                Item::Union(union_def) => {
                    let Some(entry) = self.union_defs.get(&union_def.name).cloned() else {
                        continue;
                    };
                    let mut claimed: Vec<(Name, Name)> = Vec::new();
                    for case in &union_def.cases {
                        let Some(clause) = case.units.as_ref() else {
                            continue;
                        };
                        let field_ty = match self.unit_field(&entry, case) {
                            Ok((_, ty)) => ty,
                            Err(problem) => {
                                self.error(
                                    "invalid-units",
                                    format!(
                                        "Case '{}' {problem}; a case with units has exactly one \
                                         field, a number",
                                        case.name
                                    ),
                                    clause.span,
                                );
                                Type::Error
                            }
                        };
                        let case_units = Units::from_clause(clause);
                        let field_units = field_ty.units();
                        for unit in &clause.units {
                            let first = claimed.iter().find(|(name, _)| *name == unit.name);
                            if let Some((_, first)) = first {
                                self.error(
                                    "invalid-units",
                                    format!(
                                        "Case '{first}' of '{}' already takes `{}`; one suffix \
                                         names one case",
                                        union_def.name, unit.name
                                    ),
                                    unit.span,
                                );
                            } else {
                                claimed.push((unit.name.clone(), case.name.clone()));
                            }
                            let name = unit.name.as_str();
                            let of_case = case_units.get(name).map(|unit| &unit.factor);
                            let of_field = field_units.get(name).map(|unit| &unit.factor);
                            if let (Some(of_case), Some(of_field)) = (of_case, of_field) {
                                if of_case != of_field {
                                    self.error(
                                        "invalid-units",
                                        format!(
                                            "`{name}` is {of_case} in case '{}', and {of_field} in \
                                             the type of its field, `{field_ty}`; give both the \
                                             same factor, as in `{name}={of_field}`",
                                            case.name
                                        ),
                                        unit.span,
                                    );
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// `ty`, the target of an alias of `declaring_module`, with the units the alias declares. Units
    /// on anything but one number are reported where the alias is declared, and are dropped here.
    pub(super) fn with_declared_units(ty: Type, clause: Option<&UnitsClause>) -> Type {
        match clause {
            Some(clause) if is_one_number(&ty) => ty.with_units(Units::from_clause(clause)),
            _ => ty,
        }
    }
}

fn percentage_without_suffix(number: &Decimal) -> String {
    format!("; the number of a percentage is written without its suffix, as `{number}`")
}

fn is_one_number(ty: &Type) -> bool {
    ty.numeric_item().is_some() && ty.occurrence().is_one()
}
