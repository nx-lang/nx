//! Rewrites each checked spread, and each use of `props`, into what NX has without them.
//!
//! <para>`...look` becomes one property for each field that the checker found it to set, where the
//! spread stands: `padding={look.padding}`. A field of an update record becomes a fragment that
//! holds only while the update record holds the field. Later entries already win in every engine, so
//! nothing else in the list moves. Below here nothing sees a spread.</para>
//!
//! <para>`props.name` becomes a read of that prop, by a name that no loop variable or state field
//! can hide, and `props` elsewhere a `T.Props` of all of them.</para>
//!
//! <para>An operand that is more than a name or a path is evaluated once, around the element, and
//! so is the list of an update record's changes. The `let` that does this loops over its value, so
//! what it binds is a holder: an element of no declaration, always exactly one, with the values as
//! its properties.</para>

use crate::infer::{FieldPresence, SpreadReads, SpreadSite};
use crate::{ImplicitCase, Occurrence, Type, TypeEnvironment};
use nx_diagnostics::TextSpan;
use nx_hir::{ast, prop_read_name, Element, ExprId, Name, PreparedModule, Property, PropertyEntry};
use rustc_hash::FxHashMap;

/// Makes the reads of spread fields that the checker promised ids to. Nothing may be added to the
/// module between checking and this.
pub fn make_spread_reads(
    module: &mut PreparedModule,
    reads: &SpreadReads,
    sites: &FxHashMap<ExprId, SpreadSite>,
) {
    for (promised, read) in reads.iter() {
        let is_props = sites.get(&read.operand).is_some_and(|site| site.is_props);
        let expr = if is_props {
            ast::Expr::Ident(prop_read_name(read.field.as_str()))
        } else {
            ast::Expr::Member {
                base: read.operand,
                member: read.field.clone(),
                span: read.span,
            }
        };
        let raw_module = module.raw_module_mut();
        let id = raw_module.alloc_expr(expr);
        assert_eq!(id, promised, "a spread's read has the id checking gave it");
        raw_module.set_expr_span(id, read.span);
        raw_module.mark_implied(id);
    }
}

/// Rewrites `props.name` and `props` into reads of the props themselves.
pub fn apply_props_values(
    module: &mut PreparedModule,
    reads: &FxHashMap<ExprId, Name>,
    values: &FxHashMap<ExprId, Vec<(Name, Type)>>,
    type_env: &mut TypeEnvironment,
) {
    for (expr, prop) in reads {
        let raw_module = module.raw_module_mut();
        let span = raw_module.expr_span(*expr);
        *raw_module.expr_mut(*expr) = ast::Expr::Ident(prop_read_name(prop.as_str()));
        raw_module.set_expr_span(*expr, span);
    }
    let mut values = values.iter().collect::<Vec<_>>();
    values.sort_by_key(|(expr, _)| u32::from(expr.into_raw()));
    for (expr, props) in values {
        let Some(Type::Named(record)) = type_env.get_expr_type(*expr).cloned() else {
            continue;
        };
        let raw_module = module.raw_module_mut();
        let span = raw_module.expr_span(*expr);
        let properties = props
            .iter()
            .map(|(name, ty)| {
                let value = raw_module.alloc_expr(ast::Expr::Ident(prop_read_name(name.as_str())));
                raw_module.set_expr_span(value, span);
                raw_module.mark_implied(value);
                type_env.set_expr_type(value, ty.clone());
                ast::RecordLiteralProperty {
                    name: name.clone(),
                    value,
                    span,
                }
            })
            .collect();
        *raw_module.expr_mut(*expr) = ast::Expr::RecordLiteral {
            record: record.name.clone(),
            properties,
            declared_in: record.origin().cloned(),
            span,
        };
    }
}

/// Rewrites every spread the checker recorded a site for, typing every node it creates.
pub fn apply_spreads(
    module: &mut PreparedModule,
    sites: &FxHashMap<ExprId, SpreadSite>,
    implicit_cases: &FxHashMap<ExprId, ImplicitCase>,
    type_env: &mut TypeEnvironment,
) {
    let elements = module
        .raw_module()
        .exprs()
        .filter_map(|(expr, found)| match found {
            ast::Expr::Element { element, .. } => Some((expr, *element)),
            _ => None,
        })
        .filter(|(_, element)| {
            holds_spread(module.raw_module().element(*element).property_entries())
        })
        .collect::<Vec<_>>();
    let mut rewriter = Rewriter {
        module,
        sites,
        implicit_cases,
        type_env,
        next_holder: 0,
    };
    for (expr, element) in elements {
        rewriter.rewrite(expr, element);
    }
}

fn holds_spread(entries: &[PropertyEntry]) -> bool {
    entries.iter().any(|entry| {
        matches!(entry, PropertyEntry::Spread { .. }) || nested_lists(entry).any(holds_spread)
    })
}

/// The property lists of a fragment.
fn nested_lists(entry: &PropertyEntry) -> impl Iterator<Item = &[PropertyEntry]> {
    let lists: Vec<&[PropertyEntry]> = match entry {
        PropertyEntry::Value(_) | PropertyEntry::Spread { .. } => Vec::new(),
        PropertyEntry::If {
            then_entries,
            else_entries,
            ..
        } => vec![then_entries, else_entries],
        PropertyEntry::ConditionList {
            arms, else_entries, ..
        } => arms
            .iter()
            .map(|arm| arm.entries.as_slice())
            .chain([else_entries.as_slice()])
            .collect(),
        PropertyEntry::Match {
            arms, else_entries, ..
        } => arms
            .iter()
            .map(|arm| arm.entries.as_slice())
            .chain([else_entries.as_slice()])
            .collect(),
    };
    lists.into_iter()
}

fn may_set(entries: &[PropertyEntry], name: &Name) -> bool {
    entries.iter().any(|entry| match entry {
        PropertyEntry::Value(property) => property.key == *name,
        entry => nested_lists(entry).any(|entries| may_set(entries, name)),
    })
}

/// A test that a fragment's entries are under.
#[derive(Clone)]
enum Test {
    /// A condition, which holds or, in an `else`, doesn't.
    If { condition: ExprId, holds: bool },
    /// One arm of a match, by its place; the `else` is the one after the last.
    Match {
        scrutinee: ExprId,
        patterns: Vec<Vec<ExprId>>,
        arm: usize,
    },
}

/// A spread whose operand, or whose list of changes, is evaluated around the element.
struct Held {
    tests: Vec<Test>,
    operand: ExprId,
    span: TextSpan,
}

struct Rewriter<'a> {
    module: &'a mut PreparedModule,
    sites: &'a FxHashMap<ExprId, SpreadSite>,
    implicit_cases: &'a FxHashMap<ExprId, ImplicitCase>,
    type_env: &'a mut TypeEnvironment,
    next_holder: usize,
}

impl Rewriter<'_> {
    fn rewrite(&mut self, expr: ExprId, element_id: nx_hir::ElementId) {
        let entries = self
            .module
            .raw_module()
            .element(element_id)
            .property_entries()
            .to_vec();
        let mut spreads = Vec::new();
        self.spreads_of(&entries, &mut Vec::new(), &mut spreads);

        // The operands that are evaluated once come first: a list of changes reads them.
        let mut operands = FxHashMap::default();
        let held = spreads
            .iter()
            .filter(|spread| !self.is_path(spread.operand))
            .map(|spread| {
                let ty = self.recorded(spread.operand);
                (spread, spread.operand, ty)
            })
            .collect::<Vec<_>>();
        let values = self.hold(held, &mut operands);

        let mut changes = FxHashMap::default();
        let mut held = Vec::new();
        for spread in &spreads {
            let site = &self.sites[&spread.operand];
            let Some(keys) = site.property_union.clone() else {
                continue;
            };
            if !site
                .fields
                .iter()
                .any(|field| field.presence == FieldPresence::Changed)
            {
                continue;
            }
            let (value, ty) = self.changes(spread, keys, &operands);
            held.push((spread, value, ty));
        }
        let changed = self.hold(held, &mut changes);

        let rewritten = self.entries(&entries, &operands, &changes);
        let rewritten = self.sheltered(rewritten);
        self.module
            .raw_module_mut()
            .element_mut(element_id)
            .property_entries = rewritten;

        for holder in [changed, values].into_iter().flatten() {
            self.wrap(expr, holder);
        }
    }

    /// The spreads of a property list, each with the tests it is under.
    fn spreads_of(&self, entries: &[PropertyEntry], tests: &mut Vec<Test>, found: &mut Vec<Held>) {
        for entry in entries {
            match entry {
                PropertyEntry::Value(_) => {}
                PropertyEntry::Spread { operand, span, .. } => {
                    // A spread without a site was reported, and one that sets nothing is dropped.
                    if self
                        .sites
                        .get(operand)
                        .is_some_and(|site| !site.fields.is_empty())
                    {
                        found.push(Held {
                            tests: tests.clone(),
                            operand: *operand,
                            span: *span,
                        });
                    }
                }
                PropertyEntry::If {
                    condition,
                    then_entries,
                    else_entries,
                    ..
                } => {
                    for (entries, holds) in [(then_entries, true), (else_entries, false)] {
                        tests.push(Test::If {
                            condition: *condition,
                            holds,
                        });
                        self.spreads_of(entries, tests, found);
                        tests.pop();
                    }
                }
                PropertyEntry::ConditionList {
                    arms, else_entries, ..
                } => {
                    let depth = tests.len();
                    for arm in arms {
                        tests.push(Test::If {
                            condition: arm.condition,
                            holds: true,
                        });
                        self.spreads_of(&arm.entries, tests, found);
                        tests.pop();
                        tests.push(Test::If {
                            condition: arm.condition,
                            holds: false,
                        });
                    }
                    self.spreads_of(else_entries, tests, found);
                    tests.truncate(depth);
                }
                PropertyEntry::Match {
                    scrutinee,
                    arms,
                    else_entries,
                    ..
                } => {
                    let patterns = arms
                        .iter()
                        .map(|arm| arm.patterns.clone())
                        .collect::<Vec<_>>();
                    let lists = arms
                        .iter()
                        .map(|arm| &arm.entries)
                        .chain(std::iter::once(else_entries));
                    for (arm, entries) in lists.enumerate() {
                        tests.push(Test::Match {
                            scrutinee: *scrutinee,
                            patterns: patterns.clone(),
                            arm,
                        });
                        self.spreads_of(entries, tests, found);
                        tests.pop();
                    }
                }
            }
        }
    }

    /// Whether an operand is a name or a dotted path, which costs nothing to read again. A read of
    /// the environment is evaluated once like any longer expression.
    fn is_path(&self, operand: ExprId) -> bool {
        match self.module.raw_module().expr(operand) {
            ast::Expr::Ident(_) => true,
            ast::Expr::Member { base, .. } => self.is_path(*base),
            _ => false,
        }
    }

    /// Gives a holder a property for each value, and `reads` how to read each, by the spread's
    /// operand. A value is empty where its spread doesn't apply.
    fn hold(
        &mut self,
        values: Vec<(&Held, ExprId, Type)>,
        reads: &mut FxHashMap<ExprId, (Name, Name)>,
    ) -> Option<(Name, ExprId)> {
        let first = values.first()?.0.span;
        let holder = Name::new(&format!("$spread{}", self.next_holder));
        self.next_holder += 1;
        let mut properties = Vec::with_capacity(values.len());
        for (index, (spread, value, ty)) in values.into_iter().enumerate() {
            let key = Name::new(&format!("value{index}"));
            let value = self.under(&spread.tests, value, ty, spread.span);
            reads.insert(spread.operand, (holder.clone(), key.clone()));
            properties.push(Property {
                key,
                value,
                span: spread.span,
            });
        }
        let element = self.module.raw_module_mut().alloc_element(Element {
            tag: Name::new("$spread"),
            tag_span: TextSpan::empty(first.start()),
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
            span: first,
        });
        let value = self.alloc(
            ast::Expr::Element {
                element,
                span: first,
            },
            Self::holder_type(),
            first,
        );
        Some((holder, value))
    }

    fn holder_type() -> Type {
        Type::named("$spread")
    }

    /// `value`, or the empty value where one of `tests` doesn't hold.
    fn under(&mut self, tests: &[Test], value: ExprId, ty: Type, span: TextSpan) -> ExprId {
        let mut value = value;
        let mut ty = ty;
        for test in tests.iter().rev() {
            ty = ty.with_occurrence(ty.occurrence().join(Occurrence::OPTIONAL));
            let expr = match test {
                Test::If {
                    condition,
                    holds: true,
                } => ast::Expr::If {
                    condition: *condition,
                    then_branch: value,
                    else_branch: None,
                    span,
                },
                Test::If {
                    condition,
                    holds: false,
                } => ast::Expr::If {
                    condition: *condition,
                    then_branch: self.empty(span),
                    else_branch: Some(value),
                    span,
                },
                Test::Match {
                    scrutinee,
                    patterns,
                    arm,
                } => {
                    let arms = patterns
                        .iter()
                        .enumerate()
                        .map(|(index, patterns)| ast::MatchArm {
                            patterns: patterns.clone(),
                            body: if index == *arm {
                                value
                            } else {
                                self.empty(span)
                            },
                        })
                        .collect();
                    ast::Expr::Match {
                        scrutinee: *scrutinee,
                        arms,
                        else_branch: Some(if *arm == patterns.len() {
                            value
                        } else {
                            self.empty(span)
                        }),
                        span,
                    }
                }
            };
            value = self.alloc(expr, ty.clone(), span);
        }
        value
    }

    fn empty(&mut self, span: TextSpan) -> ExprId {
        self.alloc(
            ast::Expr::Array {
                elements: Vec::new(),
                span,
            },
            Type::empty(),
            span,
        )
    }

    /// `changed(X)`, the properties that an update record holds, and its type. Empty when the
    /// operand is.
    fn changes(
        &mut self,
        spread: &Held,
        keys: Type,
        operands: &FxHashMap<ExprId, (Name, Name)>,
    ) -> (ExprId, Type) {
        let span = spread.span;
        let ty = keys.with_occurrence(Occurrence::ZERO_OR_MORE);
        let operand = self.operand(spread.operand, operands, span);
        let callee = self
            .module
            .raw_module_mut()
            .alloc_expr(ast::Expr::Ident(Name::new(
                nx_hir::UpdateIntrinsic::Changed.name(),
            )));
        self.module.raw_module_mut().set_expr_span(callee, span);
        let mut changed = self.alloc(
            ast::Expr::Call {
                func: callee,
                args: vec![operand],
                span,
            },
            ty.clone(),
            span,
        );
        if self.sites[&spread.operand].optional {
            let condition = self.exists_operand(spread.operand, operands, span);
            changed = self.alloc(
                ast::Expr::If {
                    condition,
                    then_branch: changed,
                    else_branch: None,
                    span,
                },
                ty.clone(),
                span,
            );
        }
        (changed, ty)
    }

    /// A read of a spread's operand, typed as the record it holds.
    fn operand(
        &mut self,
        operand: ExprId,
        operands: &FxHashMap<ExprId, (Name, Name)>,
        span: TextSpan,
    ) -> ExprId {
        let ty = self.sites[&operand].ty.clone();
        self.read_operand(operand, operands, ty, span)
    }

    fn read_operand(
        &mut self,
        operand: ExprId,
        operands: &FxHashMap<ExprId, (Name, Name)>,
        ty: Type,
        span: TextSpan,
    ) -> ExprId {
        match operands.get(&operand).cloned() {
            Some(held) => self.read_held(&held, ty, span),
            None => {
                let path = self.module.raw_module().expr(operand).clone();
                self.alloc(path, ty, span)
            }
        }
    }

    fn read_held(&mut self, (holder, key): &(Name, Name), ty: Type, span: TextSpan) -> ExprId {
        let base = self.alloc(ast::Expr::Ident(holder.clone()), Self::holder_type(), span);
        self.alloc(
            ast::Expr::Member {
                base,
                member: key.clone(),
                span,
            },
            ty,
            span,
        )
    }

    fn exists_operand(
        &mut self,
        operand: ExprId,
        operands: &FxHashMap<ExprId, (Name, Name)>,
        span: TextSpan,
    ) -> ExprId {
        let ty = self.sites[&operand].ty.clone();
        let ty = ty.with_occurrence(Occurrence::OPTIONAL);
        let read = self.read_operand(operand, operands, ty, span);
        self.exists(read, span)
    }

    fn exists(&mut self, operand: ExprId, span: TextSpan) -> ExprId {
        self.alloc(ast::Expr::Exists { operand, span }, Type::boolean(), span)
    }

    /// The entries of a list with each spread replaced by what it sets.
    fn entries(
        &mut self,
        entries: &[PropertyEntry],
        operands: &FxHashMap<ExprId, (Name, Name)>,
        changes: &FxHashMap<ExprId, (Name, Name)>,
    ) -> Vec<PropertyEntry> {
        let mut rewritten = Vec::with_capacity(entries.len());
        for entry in entries {
            match entry {
                PropertyEntry::Value(_) => rewritten.push(entry.clone()),
                PropertyEntry::Spread { operand, span, .. } => {
                    let set = self.spread(*operand, *span, operands, changes);
                    rewritten.extend(set);
                }
                PropertyEntry::If {
                    condition,
                    then_entries,
                    else_entries,
                    span,
                } => rewritten.push(PropertyEntry::If {
                    condition: *condition,
                    then_entries: self.entries(then_entries, operands, changes),
                    else_entries: self.entries(else_entries, operands, changes),
                    span: *span,
                }),
                PropertyEntry::ConditionList {
                    arms,
                    else_entries,
                    span,
                } => {
                    let mut arms = arms.clone();
                    for arm in &mut arms {
                        arm.entries = self.entries(&arm.entries, operands, changes);
                    }
                    rewritten.push(PropertyEntry::ConditionList {
                        arms,
                        else_entries: self.entries(else_entries, operands, changes),
                        span: *span,
                    });
                }
                PropertyEntry::Match {
                    scrutinee,
                    arms,
                    else_entries,
                    span,
                } => {
                    let mut arms = arms.clone();
                    for arm in &mut arms {
                        arm.entries = self.entries(&arm.entries, operands, changes);
                    }
                    rewritten.push(PropertyEntry::Match {
                        scrutinee: *scrutinee,
                        arms,
                        else_entries: self.entries(else_entries, operands, changes),
                        span: *span,
                    });
                }
            }
        }
        rewritten
    }

    /// The entries one spread means.
    fn spread(
        &mut self,
        operand: ExprId,
        span: TextSpan,
        operands: &FxHashMap<ExprId, (Name, Name)>,
        changes: &FxHashMap<ExprId, (Name, Name)>,
    ) -> Vec<PropertyEntry> {
        let Some(site) = self.sites.get(&operand).cloned() else {
            return Vec::new();
        };
        let mut set = Vec::with_capacity(site.fields.len());
        for field in &site.fields {
            let is_held = operands.contains_key(&operand);
            // Where the operand may be empty, the read is of the record that the test below found.
            if site.optional || is_held {
                let written = self.module.raw_module().expr_span(operand);
                let held = self.operand(operand, operands, if is_held { span } else { written });
                if let ast::Expr::Member { base, .. } =
                    self.module.raw_module_mut().expr_mut(field.value)
                {
                    *base = held;
                }
            }
            let entry = PropertyEntry::Value(Property {
                key: field.name.clone(),
                value: field.value,
                span,
            });
            let condition = match field.presence {
                FieldPresence::Always => {
                    set.push(entry);
                    continue;
                }
                FieldPresence::Held => {
                    let base = self.operand(operand, operands, span);
                    let ty = self.recorded(field.value);
                    let ty = ty.with_occurrence(ty.occurrence().join(Occurrence::OPTIONAL));
                    let read = self.alloc(
                        ast::Expr::Member {
                            base,
                            member: field.name.clone(),
                            span,
                        },
                        ty,
                        span,
                    );
                    self.exists(read, span)
                }
                FieldPresence::Changed => {
                    let Some(union) = site.property_union.as_ref() else {
                        continue;
                    };
                    let Some(held) = changes.get(&operand).cloned() else {
                        continue;
                    };
                    self.is_changed(&held, union, &field.name, span)
                }
            };
            set.push(PropertyEntry::If {
                condition,
                then_entries: vec![entry],
                else_entries: Vec::new(),
                span,
            });
        }
        if site.optional && !set.is_empty() {
            let condition = self.exists_operand(operand, operands, span);
            set = vec![PropertyEntry::If {
                condition,
                then_entries: set,
                else_entries: Vec::new(),
                span,
            }];
        }
        set
    }

    /// Whether the changes that `held` reads name the property `field`: the loop
    /// `for key in changes { if key == T.Property.field { true } }` gives a value.
    fn is_changed(
        &mut self,
        held: &(Name, Name),
        union: &Type,
        field: &Name,
        span: TextSpan,
    ) -> ExprId {
        let keys = union.with_occurrence(Occurrence::ZERO_OR_MORE);
        let iterable = self.read_held(held, keys, span);
        let item = Name::new("$key");
        let key = self.alloc(ast::Expr::Ident(item.clone()), union.clone(), span);
        let (name, origin) = match union {
            Type::Union(union) => (union.name.clone(), union.origin().cloned()),
            _ => (Name::new("?"), None),
        };
        let case = match origin {
            Some(origin) => ast::Expr::ResolvedUnionCase {
                union: name.clone(),
                case: field.clone(),
                module_identity: origin.module_identity().to_string(),
                definition_id: origin.definition_id(),
                properties: Vec::new(),
                span,
            },
            None => ast::Expr::Error(span),
        };
        let case = self.alloc(case, union.clone(), span);
        let condition = self.alloc(
            ast::Expr::BinaryOp {
                lhs: key,
                op: ast::BinOp::Eq,
                rhs: case,
                span,
            },
            Type::boolean(),
            span,
        );
        let found = self.literal_true(span);
        let maybe = Type::boolean().with_occurrence(Occurrence::OPTIONAL);
        let body = self.alloc(
            ast::Expr::If {
                condition,
                then_branch: found,
                else_branch: None,
                span,
            },
            maybe,
            span,
        );
        let found = self.alloc(
            ast::Expr::For {
                item,
                index: None,
                iterable,
                key: None,
                body,
                span,
            },
            Type::boolean().with_occurrence(Occurrence::ZERO_OR_MORE),
            span,
        );
        self.exists(found, span)
    }

    fn literal_true(&mut self, span: TextSpan) -> ExprId {
        self.alloc(
            ast::Expr::Literal(ast::Literal::Boolean(true)),
            Type::boolean(),
            span,
        )
    }

    /// Puts each value that is made where it is written, and that a later fragment may replace, in
    /// a fragment of its own: a session makes such a value in place unless it is in one.
    fn sheltered(&mut self, entries: Vec<PropertyEntry>) -> Vec<PropertyEntry> {
        let mut sheltered = Vec::with_capacity(entries.len());
        let mut rest = entries
            .into_iter()
            .collect::<std::collections::VecDeque<_>>();
        while let Some(entry) = rest.pop_front() {
            let replaced = match &entry {
                PropertyEntry::Value(property) => {
                    self.is_made(property.value) && may_set(rest.make_contiguous(), &property.key)
                }
                _ => false,
            };
            if !replaced {
                sheltered.push(entry);
                continue;
            }
            let span = entry.span();
            let condition = self.literal_true(span);
            sheltered.push(PropertyEntry::If {
                condition,
                then_entries: vec![entry],
                else_entries: Vec::new(),
                span,
            });
        }
        sheltered
    }

    /// Whether a value may make an element or a record, rather than read one.
    fn is_made(&self, value: ExprId) -> bool {
        self.implicit_cases.contains_key(&value)
            || !matches!(
                self.module.raw_module().expr(value),
                ast::Expr::Literal(_)
                    | ast::Expr::Ident(_)
                    | ast::Expr::Member { .. }
                    | ast::Expr::OptionalMember { .. }
                    | ast::Expr::BinaryOp { .. }
                    | ast::Expr::UnaryOp { .. }
                    | ast::Expr::Exists { .. }
            )
    }

    /// Binds a holder around `expr`, in place, so whatever refers to `expr` gets both.
    fn wrap(&mut self, expr: ExprId, (name, value): (Name, ExprId)) {
        let raw_module = self.module.raw_module();
        let inner = raw_module.expr(expr).clone();
        let span = raw_module.expr_span(expr);
        let ty = self.recorded(expr);
        let body = self.alloc(inner, ty, span);
        *self.module.raw_module_mut().expr_mut(expr) = ast::Expr::Let {
            name,
            value,
            body,
            span,
        };
    }

    fn recorded(&self, expr: ExprId) -> Type {
        self.type_env
            .get_expr_type(expr)
            .cloned()
            .unwrap_or(Type::Error)
    }

    fn alloc(&mut self, expr: ast::Expr, ty: Type, span: TextSpan) -> ExprId {
        let raw_module = self.module.raw_module_mut();
        let id = raw_module.alloc_expr(expr);
        raw_module.set_expr_span(id, span);
        raw_module.mark_implied(id);
        self.type_env.set_expr_type(id, ty);
        id
    }
}
