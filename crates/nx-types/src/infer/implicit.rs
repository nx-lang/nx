//! Plain values at a union with an implicit case: `120` where a `Length` is expected.
//!
//! <para>A union marks at most one case `implicit`, and a value that is not one of the union's is
//! then read as if it were written at that case's one required field. The site's type reaches into
//! the branches and items of an expression, and each value it reaches is kept, read as the case, or
//! reported on its own. What was read as the case is recorded for the rewrite after checking.</para>

use super::units::{CaseElement, CaseSite};
use super::{
    occurrence_operand_hint, ConstraintCheckSite, ContextualResolution, InferenceContext,
    UnionEntry, UnitSite,
};
use crate::ty::{read_type, Type};
use crate::units::Decimal;
use nx_diagnostics::TextSpan;
use nx_hir::ast::{self, Literal};
use nx_hir::{ElementId, ExprId, Item, Name, UnionCaseDef};

/// A value that is read as the implicit case of the union expected where it is written.
#[derive(Debug, Clone, PartialEq)]
pub struct ImplicitCase {
    /// The case the value becomes.
    pub case: ContextualResolution,
    /// The type of a value of that case.
    pub case_ty: Type,
    /// The case's field that holds the value.
    pub field: Name,
    /// The type of the value itself, before it became the case.
    pub value_ty: Type,
    /// Whether the value may be empty or several, so that each of its items becomes the case.
    pub each: bool,
    /// The check each item needs when it runs. A value that is exactly one has its check in
    /// [`InferenceContext::constraint_checks`], as at any other site.
    pub item_check: Option<ConstraintCheckSite>,
}

/// A union with an implicit case, as a site that expects it sees it.
#[derive(Debug, Clone)]
pub(super) struct ImplicitSite {
    /// The union.
    union: Type,
    /// The union's name in messages.
    union_name: String,
    /// The implicit case.
    case: ContextualResolution,
    /// The type of a value of that case.
    case_ty: Type,
    /// The case's field a plain value is read at.
    field: Name,
    /// That field's type, which has no occurrence.
    field_ty: Type,
}

impl ImplicitSite {
    /// The case as source names it: `Length.px`.
    pub(super) fn case_name(&self) -> String {
        format!("{}.{}", self.union_name, self.case.member)
    }

    /// The case's own name.
    pub(super) fn case_member(&self) -> &Name {
        &self.case.member
    }

    /// The case's field that a plain value is read at.
    pub(super) fn field(&self) -> &Name {
        &self.field
    }

    /// The type of that field.
    pub(super) fn field_ty(&self) -> &Type {
        &self.field_ty
    }
}

/// How the binding of a value at a site is reported.
#[derive(Clone, Copy)]
pub(super) struct BindingReport<'r> {
    pub span: TextSpan,
    pub code: &'r str,
    pub context: &'r str,
    /// The property whose whole value it is, if it is one.
    pub property: Option<&'r str>,
}

impl BindingReport<'_> {
    /// The same report of a value written at `span`, inside the one the site holds.
    fn at(self, span: TextSpan) -> Self {
        Self {
            span,
            property: None,
            ..self
        }
    }
}

/// One field of a union case, inherited ones included.
pub(super) struct CaseField {
    pub name: Name,
    pub ty: Type,
    pub optional: bool,
    pub has_default: bool,
}

impl InferenceContext<'_> {
    /// The fields of `case`, those of the union's base first.
    pub(super) fn case_fields(
        &mut self,
        entry: &UnionEntry,
        case: &UnionCaseDef,
    ) -> Vec<CaseField> {
        let declaring_module = entry
            .origin
            .as_ref()
            .map(|origin| origin.module_identity().to_string());
        let mut fields = Vec::new();
        if let Some(base) = entry.def.base.as_ref() {
            for field in self.union_base_fields(declaring_module.as_deref(), base) {
                let ty =
                    self.type_from_type_ref_in_quietly(Some(&field.module_identity), &field.ty);
                fields.push(CaseField {
                    name: field.name,
                    ty,
                    optional: field.optional,
                    has_default: field.default.is_some(),
                });
            }
        }
        for field in &case.fields {
            let ty = self.type_from_type_ref_in_quietly(declaring_module.as_deref(), &field.ty);
            fields.push(CaseField {
                name: field.name.clone(),
                ty,
                optional: field.optional,
                has_default: field.default.is_some(),
            });
        }
        fields
    }

    /// The implicit case of the union that `expected` holds, if it holds one that has such a case.
    pub(super) fn implicit_site(&mut self, expected: &Type) -> Option<ImplicitSite> {
        let Type::Union(union_ty) = expected.item() else {
            return None;
        };
        let union_ty = union_ty.clone();
        let entry = self
            .union_entry_for(&union_ty.name, union_ty.origin())
            .filter(|entry| entry.def.cases.iter().any(|case| case.implicit.is_some()))?
            .clone();
        let case = entry
            .def
            .cases
            .iter()
            .find(|case| case.implicit.is_some())?;
        // A case that cannot hold one plain value is reported where the union is declared.
        let field = self.implicit_field(&entry, case).ok()?;
        Some(ImplicitSite {
            union_name: self.display_union_name(&union_ty),
            case: ContextualResolution {
                type_name: union_ty.name.clone(),
                member: case.name.clone(),
                origin: entry.origin.clone(),
            },
            case_ty: entry.case_type(case.name.clone()),
            union: Type::Union(union_ty),
            field: field.name,
            field_ty: field.ty,
        })
    }

    /// The field of an implicit case that a plain value is read at, or what is wrong with the case.
    fn implicit_field(
        &mut self,
        entry: &UnionEntry,
        case: &UnionCaseDef,
    ) -> Result<CaseField, String> {
        let mut required: Vec<CaseField> = self
            .case_fields(entry, case)
            .into_iter()
            .filter(|field| !field.optional && !field.has_default)
            .collect();
        let field = match (required.pop(), required.len()) {
            (Some(field), 0) => field,
            (None, _) => return Err("has none".to_string()),
            (Some(_), others) => return Err(format!("has {}", others + 1)),
        };
        if !field.ty.is_error() && !field.ty.occurrence().is_one() {
            return Err(format!("has `{}`, a `{}`", field.name, field.ty));
        }
        Ok(field)
    }

    /// The implicit case of `site` as this module writes it out. The union may be known here only
    /// under another name, or not at all.
    fn case_element(&mut self, site: &ImplicitSite) -> CaseElement {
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

    /// Reports each implicit case of this module that no plain value could be read as.
    pub(super) fn validate_implicit_cases(&mut self) {
        for item in self.module.raw_module().items().to_vec() {
            let Item::Union(union_def) = item else {
                continue;
            };
            let Some(entry) = self.union_defs.get(&union_def.name).cloned() else {
                continue;
            };
            let mut first: Option<&Name> = None;
            for case in &union_def.cases {
                let Some(span) = case.implicit else {
                    continue;
                };
                if let Some(first) = first {
                    self.error(
                        "invalid-implicit-case",
                        format!(
                            "Case '{first}' of '{}' is already implicit; a plain value can become \
                             only one case",
                            union_def.name
                        ),
                        span,
                    );
                    continue;
                }
                first = Some(&case.name);
                match self.implicit_field(&entry, case) {
                    Err(problem) => self.error(
                        "invalid-implicit-case",
                        format!(
                            "An implicit case has one required field, the one a plain value fills, \
                             and holds one value in it; '{}' {problem}",
                            case.name
                        ),
                        span,
                    ),
                    Ok(field) => {
                        let union = Type::Union(entry.shape());
                        if !field.ty.is_error() && self.type_satisfies_expected(&union, &field.ty) {
                            self.error(
                                "invalid-implicit-case",
                                format!(
                                    "'{}' cannot be implicit: its field `{}`, of type `{}`, also \
                                     takes '{}' itself, so nothing would tell a plain value from \
                                     one of the union's",
                                    case.name, field.name, field.ty, union_def.name
                                ),
                                span,
                            );
                        }
                    }
                }
            }
        }
    }

    /// Checks `expr`, whose type inference recorded, at a site that expects `expected`, which holds
    /// the union of `site`.
    pub(super) fn bind_at_union(
        &mut self,
        expr: ExprId,
        expected: &Type,
        site: &ImplicitSite,
        report: BindingReport<'_>,
    ) -> bool {
        let written = self.recorded_type(expr);
        if !self.read_at_union(expr, site, report) {
            return false;
        }
        let ty = self.recorded_type(expr);
        self.check_union_occurrence(&ty, &written, expected, report)
    }

    /// Checks several content expressions at a content property that expects `expected`, which holds
    /// the union of `site`.
    pub(super) fn bind_content_at_union(
        &mut self,
        element: ElementId,
        content: &[ExprId],
        expected: &Type,
        site: &ImplicitSite,
        report: BindingReport<'_>,
    ) -> bool {
        let text_runs = self.module.raw_module().element(element).text_runs.clone();
        let mut accepted = true;
        for item in content {
            self.infer_for_site(*item);
        }
        let written = match content {
            [only] => self.recorded_type(*only),
            _ => self.normalized_sequence_type(content, report.span),
        };
        for (index, item) in content.iter().enumerate() {
            let actual = self.recorded_type(*item);
            // Runs of text have rules of their own for joining, so they are not plain values.
            if text_runs.contains(&index) {
                let text = match self.expr(*item) {
                    ast::Expr::Literal(Literal::String(text))
                        if self.type_satisfies_expected(&actual, &site.field_ty) =>
                    {
                        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                        format!(
                            "; text is not read as `{}`, so write it as a string in braces, \
                             `{{\"{text}\"}}`",
                            site.case_name()
                        )
                    }
                    _ => String::new(),
                };
                self.error(
                    report.code,
                    format!("{} expects {expected}, found text{text}", report.context),
                    report.span,
                );
                accepted = false;
                continue;
            }
            let report = match content {
                [_] => report,
                _ => report.at(self.expr_span(*item)),
            };
            accepted &= self.read_at_union(*item, site, report);
        }
        if !accepted {
            return false;
        }
        let ty = match content {
            [only] => self.recorded_type(*only),
            _ => self.normalized_sequence_type(content, report.span),
        };
        self.check_union_occurrence(&ty, &written, expected, report)
    }

    /// Checks that a value of type `ty`, every item of which is the union's, is as many values as
    /// `expected` takes. `written` is its type as the author wrote it.
    fn check_union_occurrence(
        &mut self,
        ty: &Type,
        written: &Type,
        expected: &Type,
        report: BindingReport<'_>,
    ) -> bool {
        if ty.item().is_error() || self.type_satisfies_expected(ty, expected) {
            return true;
        }
        let shown = if *written == Type::PendingUnits {
            ty
        } else {
            written
        };
        let (expected_shown, shown) = crate::display_type_pair(expected, shown);
        let which = if ty.admits_many() && !expected.admits_many() {
            "may be several values"
        } else {
            "may be empty"
        };
        let hint = occurrence_operand_hint(ty);
        self.error(
            report.code,
            format!(
                "{} expects {expected_shown}, found {shown}, which {which}; {hint}",
                report.context
            ),
            report.span,
        );
        false
    }

    /// Reads each value the site reaches in `expr` as one of the union's or as its implicit case,
    /// and types `expr` as it would be had the cases been written. False once a value that is
    /// neither has been reported.
    fn read_at_union(
        &mut self,
        expr: ExprId,
        site: &ImplicitSite,
        report: BindingReport<'_>,
    ) -> bool {
        let recorded = self.recorded_type(expr);
        if self.is_union_value(&recorded, site) {
            return true;
        }
        let read_all = |this: &mut Self, exprs: &[ExprId]| {
            exprs.iter().fold(true, |accepted, expr| {
                let report = report.at(this.expr_span(*expr));
                this.read_at_union(*expr, site, report) && accepted
            })
        };
        let (accepted, ty) = match self.expr(expr).clone() {
            ast::Expr::If {
                then_branch,
                else_branch,
                ..
            } => {
                let branches: Vec<_> = std::iter::once(then_branch).chain(else_branch).collect();
                let accepted = read_all(self, &branches);
                (accepted, self.type_if(then_branch, else_branch))
            }
            ast::Expr::Match {
                arms, else_branch, ..
            } => {
                let bodies: Vec<_> = arms.iter().map(|arm| arm.body).chain(else_branch).collect();
                let accepted = read_all(self, &bodies);
                let uncovered = self.uncovered_matches.contains(&expr);
                (accepted, self.type_match(&bodies, uncovered))
            }
            ast::Expr::Array { elements, span } if !elements.is_empty() => {
                let accepted = read_all(self, &elements);
                (accepted, self.type_array(&elements, span))
            }
            ast::Expr::Coalesce { left, right, .. } => {
                let accepted = read_all(self, &[left, right]);
                (accepted, self.join_coalesce(left, right))
            }
            ast::Expr::For { iterable, body, .. } => {
                let accepted = read_all(self, &[body]);
                (
                    accepted,
                    self.type_for(self.iterated_occurrence(iterable), body),
                )
            }
            ast::Expr::Provide { body, .. } | ast::Expr::Let { body, .. } => {
                (read_all(self, &[body]), self.recorded_type(body))
            }
            ast::Expr::Block {
                expr: Some(result), ..
            } => (read_all(self, &[result]), self.recorded_type(result)),
            _ => return self.read_value_at_union(expr, site, report),
        };
        self.env.set_expr_type(expr, ty);
        accepted
    }

    /// Whether a value of type `ty` holds nothing but the union's own values.
    fn is_union_value(&self, ty: &Type, site: &ImplicitSite) -> bool {
        *ty != Type::PendingUnits
            && !ty.item().is_error()
            && self.type_satisfies_expected(ty.item(), &site.union)
    }

    /// Reads `expr`, which the site reaches no further into, as the union's implicit case.
    fn read_value_at_union(
        &mut self,
        expr: ExprId,
        site: &ImplicitSite,
        report: BindingReport<'_>,
    ) -> bool {
        if self.recorded_type(expr) == Type::PendingUnits {
            let at = self.implicit_unit_site(expr, site);
            self.resolve_units(expr, &at);
        }
        let written = self.recorded_type(expr);
        if self.is_union_value(&written, site) {
            return true;
        }
        // Either reported already, or a value whose type nothing states. Which one is known once
        // the module is checked: `unknown_implicit_values`.
        if written.item().is_error() {
            self.unknown_implicit_values
                .insert(expr, site.union_name.clone());
            return true;
        }
        self.unknown_implicit_values.remove(&expr);
        let percent = self.percent_at_union(site);
        if let Some((meaning, case)) = percent {
            if self.report_scaling(expr, &meaning, case.as_deref()) {
                return false;
            }
        }
        let case = CaseSite {
            taken: self.units_of_other_cases(site),
            element: self.case_element(site),
        };
        self.note_missing_unit(expr, &site.field_ty, Some(&case));

        let (item, occurrence) = written.split();
        let mut item_check = None;
        let read = if occurrence.is_one() {
            self.bind_value(
                expr,
                &written,
                &site.field_ty,
                report.span,
                report.context,
                site.field.as_str(),
            )
        } else if self.type_satisfies_expected(item, &site.field_ty) {
            Some(true)
        } else {
            let fits =
                self.type_satisfies_expected(&item.unconstrained(), &site.field_ty.unconstrained());
            item_check = site
                .field_ty
                .constraint()
                .filter(|_| fits)
                .map(|(base, interval)| ConstraintCheckSite {
                    base,
                    interval,
                    site: site.field.clone(),
                });
            item_check.is_some().then_some(true)
        };
        match read {
            Some(true) => {}
            Some(false) => return false,
            None => {
                self.report_union_mismatch(expr, &written, site, report);
                return false;
            }
        }

        self.implicit_cases.insert(
            expr,
            ImplicitCase {
                case: site.case.clone(),
                case_ty: site.case_ty.clone(),
                field: site.field.clone(),
                value_ty: self.recorded_type(expr),
                each: !occurrence.is_one(),
                item_check,
            },
        );
        let ty = Type::seq(site.case_ty.clone(), occurrence);
        self.env.set_expr_type(expr, ty);
        true
    }

    /// Reports a value that is neither the union's nor what its implicit case takes.
    fn report_union_mismatch(
        &mut self,
        expr: ExprId,
        written: &Type,
        site: &ImplicitSite,
        report: BindingReport<'_>,
    ) {
        let (union, shown) = crate::display_type_pair(&site.union, written.item());
        let hidden_case = self.hidden_case_hint(expr, &site.union, report.property);
        let hint = if !hidden_case.is_empty() {
            hidden_case
        } else if *written.item() == Type::string() {
            let bare = self.fieldless_cases(&site.union);
            if bare.is_empty() {
                String::new()
            } else {
                format!("; a case is written without quotes: {}", bare.join(", "))
            }
        } else {
            String::new()
        };
        let field_ty = site.field_ty.to_string();
        let article = if field_ty.starts_with(['a', 'e', 'i', 'o', 'u']) {
            "an"
        } else {
            "a"
        };
        self.error(
            report.code,
            format!(
                "{} expects {union}, or {article} {field_ty} for `{}`, found {shown}{hint}",
                report.context,
                site.case_name()
            ),
            report.span,
        );
    }

    /// The cases of `union` that a bare name writes, those with no field of their own.
    fn fieldless_cases(&self, union: &Type) -> Vec<String> {
        let Type::Union(union) = union else {
            return Vec::new();
        };
        self.union_entry_for(&union.name, union.origin())
            .map(|entry| {
                let cases = entry.def.cases.iter().filter(|case| case.is_fieldless());
                cases.map(|case| case.name.to_string()).collect()
            })
            .unwrap_or_default()
    }

    /// What `expr`, which is or adds numbers with units, reads their suffixes by at a union.
    ///
    /// <para>A number on its own is the case that lists its suffix. When none does, the implicit
    /// case's field may take it. A sum can only be the implicit case, so its numbers are read by
    /// the field's units.</para>
    fn implicit_unit_site(&mut self, expr: ExprId, site: &ImplicitSite) -> UnitSite {
        match self.expr(expr).clone() {
            ast::Expr::SuffixedLiteral { unit, .. } => {
                let listed = self.listed_units(&site.union);
                if !listed.contains(&unit) && self.listed_units(&site.field_ty).contains(&unit) {
                    UnitSite::Type(site.field_ty.clone())
                } else {
                    UnitSite::Type(site.union.clone())
                }
            }
            // Values in parentheses are the record in the field, when the field holds one.
            ast::Expr::Construct { name: None, .. } if self.positional_site(&site.field_ty) => {
                UnitSite::Type(site.field_ty.clone())
            }
            // A name, alone or with values, is one of the union's cases.
            ast::Expr::Ident(_) | ast::Expr::Construct { .. } | ast::Expr::Call { .. } => {
                UnitSite::Type(site.union.clone())
            }
            _ if site.field_ty.numeric_item().is_some() && site.field_ty.units().is_empty() => {
                UnitSite::Summand {
                    union: site.union_name.clone(),
                    field_ty: Some(site.field_ty.clone()),
                }
            }
            _ => UnitSite::Type(site.field_ty.clone()),
        }
    }

    /// What `%` means at the union of `site`, when a case of it lists `%` or its implicit case's
    /// field has a percentage of its own, and how to write a computed one as a case. `None` where
    /// it is hundredths of the implicit case, as it is of a number.
    fn percent_at_union(&mut self, site: &ImplicitSite) -> Option<(String, Option<String>)> {
        let Type::Union(union) = &site.union else {
            return None;
        };
        let entry = self.union_entry_for(&union.name, union.origin()).cloned()?;
        let Some(case) = entry.def.cases.iter().find(|case| case.lists_unit("%")) else {
            return Some((Self::own_percent(&site.field_ty)?, None));
        };
        if case.name == site.case.member
            && Self::percent_of_case(case).as_ref() == Some(&Decimal::percent())
        {
            return None;
        }
        let name = format!("{}.{}", site.union_name, case.name);
        let fields = self.case_fields(&entry, case);
        let field = fields.first().map(|field| &field.name)?;
        Some((
            format!("`%` is a `{name}`"),
            Some(format!("<{name} {field}={{…}} />")),
        ))
    }

    /// The suffixes that make a number written at the union of `site` a case other than its implicit
    /// one.
    fn units_of_other_cases(&self, site: &ImplicitSite) -> Vec<Name> {
        let Type::Union(union) = &site.union else {
            return Vec::new();
        };
        let Some(entry) = self.union_entry_for(&union.name, union.origin()) else {
            return Vec::new();
        };
        let others = entry
            .def
            .cases
            .iter()
            .filter(|case| case.name != site.case.member);
        others
            .filter_map(|case| case.units.as_ref())
            .flat_map(|clause| clause.units.iter().map(|unit| unit.name.clone()))
            .collect()
    }

    /// The suffixes a number written at `ty` takes from its own declaration: a numeric type's
    /// units, or those a union's cases list.
    pub(super) fn listed_units(&self, ty: &Type) -> Vec<Name> {
        match ty {
            Type::Union(union) => self
                .union_entry_for(&union.name, union.origin())
                .map(|entry| {
                    let clauses = entry
                        .def
                        .cases
                        .iter()
                        .filter_map(|case| case.units.as_ref());
                    clauses
                        .flat_map(|clause| clause.units.iter().map(|unit| unit.name.clone()))
                        .collect()
                })
                .unwrap_or_default(),
            _ => {
                let units = ty.units();
                units.iter().map(|unit| unit.name.clone()).collect()
            }
        }
    }

    /// The suffixes a number written at `union` takes: those its cases list, then those only its
    /// implicit case's field takes.
    pub(super) fn units_at_union(&mut self, union: &Type) -> Vec<Name> {
        let mut units = self.listed_units(union);
        if let Some(site) = self.implicit_site(union) {
            for unit in self.listed_units(&site.field_ty) {
                if !units.contains(&unit) {
                    units.push(unit);
                }
            }
        }
        units
    }

    /// What to write when a value of type `other` is compared with one of type `union`, whose
    /// implicit case would take it.
    pub(super) fn implicit_comparison_hint(
        &mut self,
        union: &Type,
        other: &Type,
    ) -> Option<String> {
        let union = match union.item() {
            Type::UnionCase(case) => {
                let entry = self.union_entry_for(&case.union, case.origin())?;
                Type::Union(entry.shape())
            }
            item => item.clone(),
        };
        let site = self.implicit_site(&union)?;
        let field = site.field_ty.unconstrained();
        let takes = |this: &Self, ty: &Type| {
            this.type_satisfies_expected(&ty.item().unconstrained(), &field)
        };
        takes(self, other).then(|| {
            format!(
                "; an operator does not read a plain value as `{0}`, so write \
                 `<{0} {1}=… />`",
                site.case_name(),
                site.field
            )
        })
    }

    /// Binds the fields a default may read, each at the type the default sees.
    pub(super) fn bind_sibling_fields<'f>(
        &mut self,
        fields: impl IntoIterator<Item = (&'f Name, Option<&'f str>, &'f ast::TypeRef, bool)>,
    ) {
        for (name, module, ty, optional) in fields {
            let ty = self.type_from_type_ref_in_quietly(module, ty);
            self.env.bind(name.clone(), read_type(&ty, optional));
        }
    }
}
