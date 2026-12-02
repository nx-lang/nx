//! Template extraction: the `templates` section of an NX IR artifact, built from its finished
//! node table.
//!
//! <para>A template is a tree of construction nodes joined by property values and content items.
//! Each property entry and content item of a template node becomes a child template node, a
//! static entry (a literal that is already the field's value), or a hole (any other node). Each
//! field the construction leaves out that has a default becomes a static entry, for a local literal
//! default, or a default hole. Fields are addressed by index: into the declaration's flattened
//! field or prop list, its emit list for a handler, or the module's element shape for a tag. The
//! format crate's reader checks the result; `docs/nx-ir-format.md` documents the rules.</para>

use crate::model::{
    CodegenComponentField, CodegenDeclaration, CodegenDeclarationKind, CodegenModule,
    CodegenProgram, CodegenRecordField, CodegenTypeRef,
};
use nx_ir::kinds::template::{CONDITIONAL, DEFAULT, HANDLER_FIELD, ITEMS, SPREAD, VALUE};
use nx_ir::{
    kinds, IrItem, NxIrArtifact, NxIrElementShape, NxIrHole, NxIrStaticEntry, NxIrTemplate,
    NxIrTemplateNode, NxIrTemplates, NONE,
};
use nx_program::RuntimeModuleId;
use std::collections::{HashMap, HashSet};

/// Builds the templates section of `artifact`, whose tables are complete, and appends to its
/// string table any string only the section names.
pub(crate) fn add_templates(
    artifact: &mut NxIrArtifact,
    program: &CodegenProgram,
    module: &CodegenModule,
    module_slots: &[RuntimeModuleId],
) -> Result<(), String> {
    let mut extractor = Extractor {
        artifact,
        program,
        module,
        module_slots,
        appended: Vec::new(),
        shapes: Vec::new(),
        shape_by_tag: HashMap::new(),
    };
    let templates = extractor.extract()?;
    let appended = std::mem::take(&mut extractor.appended);
    artifact.strings.extend(appended);
    artifact.templates = Some(templates);
    Ok(())
}

/// A literal node, as a static entry's eligibility needs it.
#[derive(Debug, Clone, Copy)]
enum Literal {
    Bool,
    Str,
    Int(i64),
    BigInt,
    Float(f64),
    EmptyArray,
    Case,
}

/// A field's type, as far as a literal's eligibility needs it.
#[derive(Debug, Clone)]
struct Ty {
    many: bool,
    empty: bool,
    item: Item,
}

#[derive(Debug, Clone)]
enum Item {
    Primitive(String),
    Union,
    Other,
}

/// Where a left-out field's default comes from.
#[derive(Debug, Clone, Copy)]
enum Default {
    /// A local declaration's default node.
    Local(u32),
    /// A linked declaration's, which a runtime resolves in the declaring module.
    Linked,
}

#[derive(Debug, Clone)]
struct Field {
    name: String,
    ty: Ty,
    default: Option<Default>,
    is_content: bool,
}

/// What a construction node builds.
enum Target {
    /// An element: its shape.
    Element(usize),
    /// A record or union case: its fields, and whether it is an update record.
    Fields { fields: Vec<Field>, update: bool },
    /// A component: its props and emit names.
    Component {
        props: Vec<Field>,
        emits: Vec<String>,
    },
}

/// A template node under construction: the node, where it hangs, and its entries.
struct Pending {
    node: u32,
    parent: u32,
    field: u32,
    position: u32,
}

struct Extractor<'a> {
    artifact: &'a NxIrArtifact,
    program: &'a CodegenProgram,
    module: &'a CodegenModule,
    module_slots: &'a [RuntimeModuleId],
    /// Strings the section names that the other sections do not, appended in first-use order.
    appended: Vec<String>,
    shapes: Vec<NxIrElementShape>,
    shape_by_tag: HashMap<String, usize>,
}

fn int_at(items: &[IrItem], index: usize) -> i64 {
    items.get(index).and_then(IrItem::as_int).unwrap_or(-1)
}

fn list_at(items: &[IrItem], index: usize) -> &[IrItem] {
    items.get(index).and_then(IrItem::as_list).unwrap_or(&[])
}

/// Every node a node names, in its layout's order.
fn children(entry: &[IrItem]) -> Vec<i64> {
    use kinds::node::*;
    let ints = |items: &[IrItem]| items.iter().filter_map(IrItem::as_int).collect::<Vec<_>>();
    let properties = |items: &[IrItem]| {
        items
            .iter()
            .filter_map(IrItem::as_list)
            .map(|entry| int_at(entry, 1))
            .collect::<Vec<_>>()
    };
    let overrides = |items: &[IrItem]| {
        items
            .iter()
            .filter_map(IrItem::as_list)
            .map(|entry| int_at(entry, 2))
            .collect::<Vec<_>>()
    };
    let mut found = match int_at(entry, 0) {
        BINARY => vec![int_at(entry, 2), int_at(entry, 3)],
        UNARY => vec![int_at(entry, 2)],
        TEXT | MEMBER | OPTIONAL_MEMBER | EXISTS | CHECK => vec![int_at(entry, 1)],
        COALESCE => vec![int_at(entry, 1), int_at(entry, 2)],
        CALL => {
            let mut found = vec![int_at(entry, 1)];
            found.extend(ints(list_at(entry, 2)));
            found
        }
        NAMED_CALL => {
            let mut found = vec![int_at(entry, 1)];
            found.extend(properties(list_at(entry, 2)));
            found
        }
        STANDARD_COLOR | STANDARD_MATH | INTRINSIC => ints(list_at(entry, 2)),
        IF => vec![int_at(entry, 1), int_at(entry, 2), int_at(entry, 3)],
        IF_IS => {
            let mut found = vec![int_at(entry, 1)];
            for arm in list_at(entry, 2).iter().filter_map(IrItem::as_list) {
                found.extend(ints(list_at(arm, 0)));
                found.push(int_at(arm, 1));
            }
            found.push(int_at(entry, 3));
            found
        }
        ARRAY => ints(list_at(entry, 1)),
        FOR | FOR_RANGE => vec![int_at(entry, 5), int_at(entry, 6)],
        RECORD | COMPONENT | ELEMENT => {
            let mut found = properties(list_at(entry, 3));
            found.extend(ints(list_at(entry, 4)));
            found
        }
        UNION_CASE => {
            let mut found = properties(list_at(entry, 4));
            found.extend(ints(list_at(entry, 5)));
            found
        }
        ACTION_HANDLER => vec![int_at(entry, 8)],
        ENV_PROVIDE => {
            let mut found = overrides(list_at(entry, 1));
            found.push(int_at(entry, 2));
            found
        }
        ENV_UPDATE => {
            let mut found = overrides(list_at(entry, 1));
            found.push(int_at(entry, 2));
            found
        }
        _ => Vec::new(),
    };
    found.retain(|node| *node >= 0);
    found
}

/// The literal's value at `ty` is the literal itself, so a consumer can use it unnormalized.
fn is_static_at(literal: Literal, ty: &Ty) -> bool {
    if ty.many {
        return false;
    }
    let primitive = |names: &[&str]| matches!(&ty.item, Item::Primitive(name) if names.contains(&name.as_str()));
    match literal {
        // `{}` at an optional field is omitted by normalization.
        Literal::EmptyArray => !ty.empty && primitive(&["object"]),
        Literal::Bool => primitive(&["boolean", "object"]),
        Literal::Str => primitive(&["string", "object"]),
        Literal::Int(value) => {
            primitive(&["int", "int64", "float64", "object"])
                || (primitive(&["int32"]) && i32::try_from(value).is_ok())
                || (primitive(&["float32"]) && f64::from(value as f32) == value as f64)
        }
        Literal::BigInt => false,
        Literal::Float(value) => {
            primitive(&["float64", "object"])
                || (primitive(&["float32"]) && f64::from(value as f32) == value)
        }
        Literal::Case => matches!(ty.item, Item::Union) || primitive(&["string", "object"]),
    }
}

impl<'a> Extractor<'a> {
    fn string(&self, index: i64) -> &str {
        usize::try_from(index)
            .ok()
            .and_then(|index| self.artifact.strings.get(index))
            .map(String::as_str)
            .unwrap_or("")
    }

    /// The index of `value` in the string table, appending it when no section names it.
    fn string_index(&mut self, value: &str) -> u32 {
        if let Some(index) = self.artifact.strings.iter().position(|s| s == value) {
            return index as u32;
        }
        let index = match self.appended.iter().position(|s| s == value) {
            Some(index) => index,
            None => {
                self.appended.push(value.to_string());
                self.appended.len() - 1
            }
        };
        (self.artifact.strings.len() + index) as u32
    }

    fn node(&self, index: u32) -> &'a [IrItem] {
        self.artifact
            .nodes
            .get(index as usize)
            .and_then(IrItem::as_list)
            .unwrap_or(&[])
    }

    fn kind(&self, index: u32) -> i64 {
        int_at(self.node(index), 0)
    }

    fn is_bag(&self, index: u32) -> bool {
        let node = self.node(index);
        int_at(node, 0) == kinds::node::ELEMENT && self.string(int_at(node, 2)) == "$bindings"
    }

    /// The codegen declaration a reference names: the module's own for slot `0`.
    fn declaration(&self, slot: i64, name: i64) -> Option<&'a CodegenDeclaration> {
        let module = if slot == 0 {
            self.module
        } else {
            let id = *self.module_slots.get(usize::try_from(slot).ok()?)?;
            self.program.module(id)?
        };
        let name = self.string(name);
        module
            .declarations
            .iter()
            .find(|declaration| declaration.reference.name == name)
    }

    /// The IR declaration entry of the module's own declaration named by string `name`.
    fn ir_declaration(&self, name: i64) -> Option<&'a [IrItem]> {
        let name = self.string(name).to_string();
        self.artifact
            .declarations
            .iter()
            .filter_map(IrItem::as_list)
            .find(|entry| self.string(int_at(entry, 1)) == name)
    }

    /// Whether a `unionCase` node names a constant case, decided from the declaration the
    /// program was checked against, linked or not.
    fn is_constant_case(&self, index: u32) -> bool {
        let node = self.node(index);
        let case = self.string(int_at(node, 3));
        match self
            .declaration(int_at(node, 1), int_at(node, 2))
            .map(|d| &d.kind)
        {
            Some(CodegenDeclarationKind::Union { cases, .. }) => cases
                .iter()
                .any(|candidate| candidate.name == case && candidate.is_constant),
            _ => false,
        }
    }

    fn is_construction(&self, index: u32) -> bool {
        match self.kind(index) {
            kinds::node::RECORD | kinds::node::COMPONENT => true,
            kinds::node::ELEMENT => !self.is_bag(index),
            kinds::node::UNION_CASE => !self.is_constant_case(index),
            _ => false,
        }
    }

    fn literal(&self, index: u32) -> Option<Literal> {
        let node = self.node(index);
        Some(match int_at(node, 0) {
            kinds::node::BOOL => Literal::Bool,
            kinds::node::STRING => Literal::Str,
            kinds::node::NUMBER => {
                let constant = self
                    .artifact
                    .constants
                    .get(usize::try_from(int_at(node, 1)).ok()?)?
                    .as_list()?;
                match (int_at(constant, 0), constant.get(1)?) {
                    (kinds::constant::INT, IrItem::Int(value)) => Literal::Int(*value),
                    (kinds::constant::FLOAT, IrItem::Float(value)) => Literal::Float(*value),
                    _ => Literal::BigInt,
                }
            }
            kinds::node::ARRAY if list_at(node, 1).is_empty() => Literal::EmptyArray,
            kinds::node::UNION_CASE if self.is_constant_case(index) => Literal::Case,
            _ => return None,
        })
    }

    fn ty(&self, ty: &CodegenTypeRef) -> Ty {
        let item = |ty: &CodegenTypeRef| match ty {
            CodegenTypeRef::Primitive { name } => Item::Primitive(name.clone()),
            CodegenTypeRef::Nominal { reference, .. } => {
                let union = self
                    .program
                    .module(reference.module_id)
                    .and_then(|module| {
                        module
                            .declarations
                            .iter()
                            .find(|declaration| declaration.reference.name == reference.name)
                    })
                    .is_some_and(|declaration| {
                        matches!(declaration.kind, CodegenDeclarationKind::Union { .. })
                    });
                if union {
                    Item::Union
                } else {
                    Item::Other
                }
            }
            _ => Item::Other,
        };
        match ty {
            CodegenTypeRef::Seq { item: inner, occ } => Ty {
                many: occ.may_be_many,
                empty: occ.may_be_empty,
                item: item(inner),
            },
            other => Ty {
                many: false,
                empty: false,
                item: item(other),
            },
        }
    }

    /// Fields from codegen fields, with the default nodes of `ir_fields` when the declaration is
    /// the module's own.
    fn fields<'f>(
        &self,
        fields: impl Iterator<Item = (&'f str, &'f CodegenTypeRef, bool, bool)>,
        ir_fields: Option<&[IrItem]>,
    ) -> Vec<Field> {
        fields
            .enumerate()
            .map(|(index, (name, ty, has_default, is_content))| Field {
                name: name.to_string(),
                ty: self.ty(ty),
                default: if !has_default {
                    None
                } else {
                    match ir_fields {
                        Some(ir_fields) => {
                            let node = int_at(list_at(ir_fields, index), 2);
                            (node >= 0).then_some(Default::Local(node as u32))
                        }
                        None => Some(Default::Linked),
                    }
                },
                is_content,
            })
            .collect()
    }

    fn record_fields(&self, fields: &'a [CodegenRecordField], ir: Option<&[IrItem]>) -> Vec<Field> {
        self.fields(
            fields.iter().map(|field| {
                (
                    field.name.as_str(),
                    &field.resolved_ty,
                    field.default.is_some(),
                    field.is_content,
                )
            }),
            ir,
        )
    }

    fn component_fields(
        &self,
        fields: &'a [CodegenComponentField],
        ir: Option<&[IrItem]>,
    ) -> Vec<Field> {
        self.fields(
            fields.iter().map(|field| {
                (
                    field.name.as_str(),
                    &field.resolved_ty,
                    field.default.is_some(),
                    field.is_content,
                )
            }),
            ir,
        )
    }

    fn target(&self, index: u32) -> Result<Target, String> {
        let node = self.node(index);
        let kind = int_at(node, 0);
        if kind == kinds::node::ELEMENT {
            let tag = self.string(int_at(node, 2));
            let shape = *self
                .shape_by_tag
                .get(tag)
                .ok_or_else(|| format!("node {index}: the element's tag has no shape"))?;
            return Ok(Target::Element(shape));
        }
        let (slot, name) = (int_at(node, 1), int_at(node, 2));
        let declaration = self.declaration(slot, name).ok_or_else(|| {
            format!(
                "node {index} constructs '{}', which no module of the program declares",
                self.string(name)
            )
        })?;
        let ir = if slot == 0 {
            self.ir_declaration(name)
        } else {
            None
        };
        match (kind, &declaration.kind) {
            (
                kinds::node::RECORD,
                CodegenDeclarationKind::Record {
                    fields,
                    update_target,
                    ..
                },
            ) => Ok(Target::Fields {
                fields: self.record_fields(fields, ir.map(|ir| list_at(ir, 2))),
                update: update_target.is_some(),
            }),
            (kinds::node::UNION_CASE, CodegenDeclarationKind::Union { cases, .. }) => {
                let case_name = self.string(int_at(node, 3));
                let (position, case) = cases
                    .iter()
                    .enumerate()
                    .find(|(_, case)| case.name == case_name)
                    .ok_or_else(|| {
                        format!("node {index} names a case its union does not declare")
                    })?;
                let ir_fields = ir.map(|ir| list_at(list_at(list_at(ir, 2), position), 1));
                Ok(Target::Fields {
                    fields: self.record_fields(&case.fields, ir_fields),
                    update: false,
                })
            }
            (kinds::node::COMPONENT, CodegenDeclarationKind::Component(component)) => {
                Ok(Target::Component {
                    props: self.component_fields(&component.props, ir.map(|ir| list_at(ir, 2))),
                    emits: component
                        .emits
                        .iter()
                        .map(|emit| emit.name.clone())
                        .collect(),
                })
            }
            _ => Err(format!(
                "node {index} constructs '{}' as the kind of declaration it is not",
                self.string(name)
            )),
        }
    }

    /// The property names the bags a `$spread` value can apply set, nested spreads included, in
    /// branch order.
    fn bag_names(&self, index: u32, names: &mut Vec<String>) {
        let node = self.node(index);
        match int_at(node, 0) {
            kinds::node::IF => {
                for at in [2, 3] {
                    let branch = int_at(node, at);
                    if branch >= 0 {
                        self.bag_names(branch as u32, names);
                    }
                }
            }
            kinds::node::IF_IS => {
                for arm in list_at(node, 2).iter().filter_map(IrItem::as_list) {
                    let body = int_at(arm, 1);
                    if body >= 0 {
                        self.bag_names(body as u32, names);
                    }
                }
                let otherwise = int_at(node, 3);
                if otherwise >= 0 {
                    self.bag_names(otherwise as u32, names);
                }
            }
            kinds::node::ELEMENT if self.is_bag(index) => {
                let properties = list_at(node, 3);
                for property in properties.iter().filter_map(IrItem::as_list) {
                    let name = self.string(int_at(property, 0));
                    if name != "$spread" {
                        names.push(name.to_string());
                    }
                }
                for property in properties.iter().filter_map(IrItem::as_list) {
                    if self.string(int_at(property, 0)) == "$spread" {
                        self.bag_names(int_at(property, 1) as u32, names);
                    }
                }
            }
            _ => {}
        }
    }

    /// One shape per tag, in the order tags are first used, each listing names in the order they
    /// are first used: by node index, each node's properties, then its bags', then `content`.
    fn build_shapes(&mut self) {
        for index in 0..self.artifact.nodes.len() as u32 {
            if self.kind(index) != kinds::node::ELEMENT || self.is_bag(index) {
                continue;
            }
            let node = self.node(index);
            let tag = self.string(int_at(node, 2)).to_string();
            let mut names = Vec::new();
            let properties = list_at(node, 3);
            for property in properties.iter().filter_map(IrItem::as_list) {
                let name = self.string(int_at(property, 0));
                if name != "$spread" {
                    names.push(name.to_string());
                }
            }
            for property in properties.iter().filter_map(IrItem::as_list) {
                if self.string(int_at(property, 0)) == "$spread" {
                    self.bag_names(int_at(property, 1) as u32, &mut names);
                }
            }
            if !list_at(node, 4).is_empty() {
                names.push("content".to_string());
            }
            let shape = match self.shape_by_tag.get(&tag) {
                Some(shape) => *shape,
                None => {
                    let tag_index = self.string_index(&tag);
                    self.shapes.push(NxIrElementShape {
                        tag: tag_index,
                        names: Vec::new(),
                    });
                    self.shape_by_tag.insert(tag, self.shapes.len() - 1);
                    self.shapes.len() - 1
                }
            };
            for name in names {
                let name = self.string_index(&name);
                if !self.shapes[shape].names.contains(&name) {
                    self.shapes[shape].names.push(name);
                }
            }
        }
    }

    /// The field a property name addresses on `target`.
    fn resolve(&self, target: &Target, name: &str) -> Option<u32> {
        match target {
            Target::Element(shape) => self.shapes[*shape]
                .names
                .iter()
                .position(|n| self.name_of(*n) == name)
                .map(|index| index as u32),
            Target::Fields { fields, .. } => fields
                .iter()
                .position(|field| field.name == name)
                .map(|index| index as u32),
            Target::Component { props, emits } => {
                // The runtime's rule: `on<Emit>` for an emit the component declares is a handler.
                if let Some(emit) = name
                    .strip_prefix("on")
                    .and_then(|emit| emits.iter().position(|candidate| candidate == emit))
                {
                    return Some(HANDLER_FIELD | emit as u32);
                }
                props
                    .iter()
                    .position(|field| field.name == name)
                    .map(|index| index as u32)
            }
        }
    }

    fn name_of(&self, index: u32) -> &str {
        let index = index as usize;
        match self.artifact.strings.get(index) {
            Some(name) => name,
            None => self
                .appended
                .get(index - self.artifact.strings.len())
                .map(String::as_str)
                .unwrap_or(""),
        }
    }

    /// Frames: the declaration, union case and innermost handler each node is written in.
    fn frames(&self) -> Vec<Option<(u32, u32, u32)>> {
        let mut frames = vec![None; self.artifact.nodes.len()];
        for (index, declaration) in self.artifact.declarations.iter().enumerate() {
            let declaration = declaration.as_list().unwrap_or(&[]);
            let mut roots: Vec<(i64, u32)> = Vec::new();
            let defaults = |fields: &[IrItem]| {
                fields
                    .iter()
                    .filter_map(IrItem::as_list)
                    .map(|field| int_at(field, 2))
                    .collect::<Vec<_>>()
            };
            match int_at(declaration, 0) {
                kinds::declaration::FUNCTION => {
                    roots.extend(
                        defaults(list_at(declaration, 2))
                            .into_iter()
                            .map(|n| (n, NONE)),
                    );
                    roots.push((int_at(declaration, 3), NONE));
                }
                kinds::declaration::VALUE | kinds::declaration::ENVIRONMENT => {
                    roots.push((int_at(declaration, 2), NONE));
                }
                kinds::declaration::RECORD => {
                    roots.extend(
                        defaults(list_at(declaration, 2))
                            .into_iter()
                            .map(|n| (n, NONE)),
                    );
                }
                kinds::declaration::COMPONENT => {
                    roots.extend(
                        defaults(list_at(declaration, 2))
                            .into_iter()
                            .map(|n| (n, NONE)),
                    );
                    roots.extend(
                        defaults(list_at(declaration, 3))
                            .into_iter()
                            .map(|n| (n, NONE)),
                    );
                    roots.push((int_at(declaration, 4), NONE));
                }
                kinds::declaration::UNION => {
                    for (case, entry) in list_at(declaration, 2).iter().enumerate() {
                        let fields = list_at(entry.as_list().unwrap_or(&[]), 1);
                        roots.extend(defaults(fields).into_iter().map(|n| (n, case as u32)));
                    }
                }
                kinds::declaration::PROVIDES => {
                    for provide in list_at(declaration, 2).iter().filter_map(IrItem::as_list) {
                        roots.push((int_at(provide, 2), NONE));
                    }
                }
                _ => {}
            }
            for (root, case) in roots {
                if root < 0 {
                    continue;
                }
                let mut stack = vec![(root as u32, NONE)];
                while let Some((node, handler)) = stack.pop() {
                    let Some(slot) = frames.get_mut(node as usize) else {
                        continue;
                    };
                    if slot.is_some() {
                        continue;
                    }
                    *slot = Some((index as u32, case, handler));
                    let entry = self.node(node);
                    let inner = if int_at(entry, 0) == kinds::node::ACTION_HANDLER {
                        node
                    } else {
                        handler
                    };
                    for child in children(entry) {
                        stack.push((child as u32, inner));
                    }
                }
            }
        }
        frames
    }

    fn extract(&mut self) -> Result<NxIrTemplates, String> {
        self.build_shapes();
        let count = self.artifact.nodes.len() as u32;
        let mut is_child = vec![false; count as usize];
        for index in 0..count {
            if !self.is_construction(index) {
                continue;
            }
            for child in children(self.node(index)) {
                if self.is_construction(child as u32) {
                    is_child[child as usize] = true;
                }
            }
        }
        let frames = self.frames();
        let mut templates = Vec::new();
        for root in 0..count {
            if is_child[root as usize] || !self.is_construction(root) {
                continue;
            }
            let (declaration, case, handler) = frames[root as usize]
                .ok_or_else(|| format!("construction node {root} is written in no declaration"))?;
            let mut template = NxIrTemplate {
                declaration,
                case,
                handler,
                root,
                nodes: Vec::new(),
                statics: Vec::new(),
                holes: Vec::new(),
                spread_fields: Vec::new(),
            };
            self.template_node(
                &mut template,
                Pending {
                    node: root,
                    parent: NONE,
                    field: NONE,
                    position: NONE,
                },
            )?;
            templates.push(template);
        }
        Ok(NxIrTemplates {
            shapes: std::mem::take(&mut self.shapes),
            templates,
        })
    }

    /// Adds template node `pending` and, in pre-order, the template nodes under it.
    fn template_node(
        &mut self,
        template: &mut NxIrTemplate,
        pending: Pending,
    ) -> Result<(), String> {
        let index = pending.node;
        let target = self.target(index)?;
        let node = self.node(index);
        let (properties, content) = if int_at(node, 0) == kinds::node::UNION_CASE {
            (list_at(node, 4), list_at(node, 5))
        } else {
            (list_at(node, 3), list_at(node, 4))
        };
        let k = template.nodes.len() as u32;
        let shape = match target {
            Target::Element(shape) => shape as u32,
            _ => NONE,
        };
        let (fields, update) = match &target {
            Target::Element(_) => (None, false),
            Target::Fields { fields, update } => (Some(fields), *update),
            Target::Component { props, .. } => (Some(props), false),
        };
        let field_ty = |field: u32| -> Option<&Ty> {
            fields
                .and_then(|fields| fields.get(field as usize))
                .map(|field| &field.ty)
        };
        let static_at = |literal: Literal, field: u32| -> bool {
            match &target {
                Target::Element(_) => true,
                _ if update => false,
                _ => field_ty(field).is_some_and(|ty| is_static_at(literal, ty)),
            }
        };
        let mut statics = Vec::new();
        let mut holes = Vec::new();
        let mut children = Vec::new();
        let mut plain = HashSet::new();
        let mut spread_set = HashSet::new();
        let unknown = |name: &str| format!("node {index}: property '{name}' addresses no field");
        for (position, property) in properties.iter().filter_map(IrItem::as_list).enumerate() {
            let name = self.string(int_at(property, 0)).to_string();
            let value = int_at(property, 1) as u32;
            if name == "$spread" {
                let mut names = Vec::new();
                self.bag_names(value, &mut names);
                let mut list = Vec::new();
                for name in names {
                    let field = self.resolve(&target, &name).ok_or_else(|| unknown(&name))?;
                    if !list.contains(&field) {
                        list.push(field);
                    }
                }
                spread_set.extend(list.iter().copied());
                holes.push(NxIrHole {
                    kind: SPREAD,
                    tnode: k,
                    field: NONE,
                    position: position as u32,
                    node: value,
                    extra: template.spread_fields.len() as u32,
                });
                template.spread_fields.push(list);
                continue;
            }
            let field = self.resolve(&target, &name).ok_or_else(|| unknown(&name))?;
            plain.insert(field);
            if self.is_construction(value) {
                children.push((value, field, NONE));
            } else if self
                .literal(value)
                .is_some_and(|literal| static_at(literal, field))
            {
                statics.push(NxIrStaticEntry {
                    field,
                    position: NONE,
                    node: value,
                });
            } else {
                holes.push(NxIrHole {
                    kind: VALUE,
                    tnode: k,
                    field,
                    position: NONE,
                    node: value,
                    extra: 0,
                });
            }
        }
        if !content.is_empty() {
            let (field, many) = match &target {
                Target::Element(shape) => {
                    let content = self.string_index("content");
                    let field = self.shapes[*shape]
                        .names
                        .iter()
                        .position(|name| *name == content)
                        .ok_or_else(|| format!("node {index}: the shape has no content"))?;
                    (field as u32, true)
                }
                _ => {
                    let fields = fields.expect("a declaration's fields");
                    let field = fields
                        .iter()
                        .position(|field| field.is_content)
                        .ok_or_else(|| format!("node {index}: content without a content field"))?;
                    (field as u32, fields[field].ty.many)
                }
            };
            plain.insert(field);
            // A content list is positioned; a single-valued field's one item is its whole body.
            let positioned = many || content.len() > 1;
            for (position, item) in content.iter().filter_map(IrItem::as_int).enumerate() {
                let item = item as u32;
                let position = if positioned { position as u32 } else { NONE };
                if self.is_construction(item) {
                    children.push((item, field, position));
                } else if self
                    .literal(item)
                    .is_some_and(|literal| positioned || static_at(literal, field))
                {
                    statics.push(NxIrStaticEntry {
                        field,
                        position,
                        node: item,
                    });
                } else {
                    holes.push(NxIrHole {
                        kind: if positioned { ITEMS } else { VALUE },
                        tnode: k,
                        field,
                        position,
                        node: item,
                        extra: 0,
                    });
                }
            }
        }
        if let (Some(fields), false) = (fields, update) {
            for (field_index, field) in fields.iter().enumerate() {
                let field_ref = field_index as u32;
                let Some(default) = field.default else {
                    continue;
                };
                if plain.contains(&field_ref) {
                    continue;
                }
                let conditional = spread_set.contains(&field_ref);
                match default {
                    Default::Local(node)
                        if !conditional
                            && self
                                .literal(node)
                                .is_some_and(|literal| is_static_at(literal, &field.ty)) =>
                    {
                        statics.push(NxIrStaticEntry {
                            field: field_ref,
                            position: NONE,
                            node,
                        });
                    }
                    default => holes.push(NxIrHole {
                        kind: DEFAULT,
                        tnode: k,
                        field: field_ref,
                        position: NONE,
                        node: match default {
                            Default::Local(node) => node,
                            Default::Linked => NONE,
                        },
                        extra: if conditional { CONDITIONAL } else { 0 },
                    }),
                }
            }
        }
        statics.sort_by_key(|entry| (entry.field, entry.position));
        template.nodes.push(NxIrTemplateNode {
            node: index,
            shape,
            parent: pending.parent,
            field: pending.field,
            position: pending.position,
            static_start: template.statics.len() as u32,
            static_count: statics.len() as u32,
            hole_start: template.holes.len() as u32,
            hole_count: holes.len() as u32,
        });
        template.statics.extend(statics);
        template.holes.extend(holes);
        for (node, field, position) in children {
            self.template_node(
                template,
                Pending {
                    node,
                    parent: k,
                    field,
                    position,
                },
            )?;
        }
        Ok(())
    }
}
