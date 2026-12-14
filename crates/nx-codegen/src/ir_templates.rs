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
use nx_ir::construct::{
    literal_is_value, model_node_head, CaseFacts, Constructed, ConstructionSource,
    DeclarationFacts, FieldDefault, FieldFacts, ItemFacts, Literal, NodeClass, NodeHead, Resolver,
    Target as Built, TypeFacts, Unresolved,
};
use nx_ir::kinds::template::{
    ALIAS, CONDITIONAL, DEFAULT, HANDLER_FIELD, ITEMS, SCALAR, SPREAD, VALUE,
};
use nx_ir::{
    kinds, IrItem, NxIrArtifact, NxIrElementShape, NxIrHole, NxIrStaticEntry, NxIrTemplate,
    NxIrTemplateNode, NxIrTemplates, NONE,
};
use nx_program::RuntimeModuleId;
use nx_types::{DeclaringOrigin, Primitive, Type};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

#[cfg(test)]
thread_local! {
    static SKIP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `build` with extraction skipped, so a test can compare an artifact with the one this
/// change leaves alone.
#[cfg(test)]
pub(crate) fn without_templates<T>(build: impl FnOnce() -> T) -> T {
    SKIP.with(|skip| skip.set(true));
    let result = build();
    SKIP.with(|skip| skip.set(false));
    result
}

#[cfg(test)]
pub(crate) fn skipped() -> bool {
    SKIP.with(std::cell::Cell::get)
}

/// A module's identity and the resolver's answer for each of its nodes.
#[cfg(test)]
pub(crate) type Described = (String, Vec<String>);

#[cfg(test)]
thread_local! {
    /// While a test collects them: each compiled module's identity and what the resolver answers
    /// for each of its nodes over the compiler's model.
    static DESCRIBED: RefCell<Option<Vec<Described>>> = const { RefCell::new(None) };
}

/// Runs `build` and returns, with its result, what the resolver answered over the compiler's
/// model for every node of every module it compiled.
#[cfg(test)]
pub(crate) fn describing<T>(build: impl FnOnce() -> T) -> (T, Vec<Described>) {
    DESCRIBED.with(|described| *described.borrow_mut() = Some(Vec::new()));
    let result = build();
    let described = DESCRIBED.with(|described| described.borrow_mut().take());
    (result, described.unwrap_or_default())
}

/// Builds the templates section of `artifact`, whose tables are complete, and appends to its
/// string table any string only the section names.
pub(crate) fn add_templates(
    artifact: &mut NxIrArtifact,
    program: &CodegenProgram,
    module: &CodegenModule,
    module_slots: &[RuntimeModuleId],
    node_types: &[Option<Type>],
) -> Result<(), String> {
    let mut string_by_value = HashMap::with_capacity(artifact.strings.len());
    for (index, value) in artifact.strings.iter().enumerate() {
        string_by_value.entry(value.clone()).or_insert(index as u32);
    }
    let mut ir_by_name = HashMap::with_capacity(artifact.declarations.len());
    for (index, entry) in artifact.declarations.iter().enumerate() {
        ir_by_name
            .entry(int_at(entry.as_list().unwrap_or(&[]), 1))
            .or_insert(index);
    }
    let artifact_ref: &NxIrArtifact = artifact;
    let mut extractor = Extractor {
        artifact: artifact_ref,
        appended: Vec::new(),
        shapes: Vec::new(),
        shape_by_tag: HashMap::new(),
        string_by_value,
        node_types,
        bindings: HashMap::new(),
        marked: false,
        resolver: RefCell::new(Resolver::new(CodegenSource {
            artifact,
            program,
            module,
            module_slots,
            ir_by_name,
        })),
    };
    let templates = extractor.extract()?;
    #[cfg(test)]
    DESCRIBED.with(|described| {
        if let Some(described) = described.borrow_mut().as_mut() {
            described.push((
                artifact_ref
                    .modules
                    .first()
                    .map(|entry| entry.identity.clone())
                    .unwrap_or_default(),
                nx_ir::construct::describe(
                    &mut extractor.resolver.borrow_mut(),
                    artifact_ref.nodes.len() as u32,
                ),
            ));
        }
    });
    // A mark is a claim a runtime that predates it would refuse as a malformed `extra` cell, so
    // a module with one lists the feature that names it.
    let marked = extractor.marked;
    if marked {
        extractor.string_index(nx_ir::NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1);
    }
    let appended = std::mem::take(&mut extractor.appended);
    artifact.strings.extend(appended);
    if marked {
        artifact
            .required_features
            .push(nx_ir::NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1.to_string());
    }
    artifact.templates = Some(templates);
    Ok(())
}

/// The module being compiled, as the construction resolver reads it: its nodes from the finished
/// node table, and every declaration, its own and the linked ones, from the checked program.
struct CodegenSource<'a> {
    artifact: &'a NxIrArtifact,
    program: &'a CodegenProgram,
    module: &'a CodegenModule,
    module_slots: &'a [RuntimeModuleId],
    /// The module's own IR declarations by name string.
    ir_by_name: HashMap<i64, usize>,
}

impl<'a> CodegenSource<'a> {
    fn module_at(&self, slot: u32) -> Option<&'a CodegenModule> {
        if slot == 0 {
            return Some(self.module);
        }
        let id = *self.module_slots.get(slot as usize)?;
        if id == self.module.id {
            Some(self.module)
        } else {
            self.program.module(id)
        }
    }

    fn declared_in(&self, id: RuntimeModuleId, name: &str) -> Option<&'a CodegenDeclaration> {
        let module = if id == self.module.id {
            Some(self.module)
        } else {
            self.program.module(id)
        };
        module?
            .declarations
            .iter()
            .find(|declaration| declaration.reference.name == name)
    }

    /// The IR declaration entry of the module's own declaration `name`.
    fn ir_declaration(&self, name: &str) -> Option<&'a [IrItem]> {
        let index = self.artifact.strings.iter().position(|s| s == name)?;
        self.artifact
            .declarations
            .get(*self.ir_by_name.get(&(index as i64))?)
            .and_then(IrItem::as_list)
    }

    fn ty(&self, ty: &'a CodegenTypeRef) -> TypeFacts<'a> {
        let item = |ty: &'a CodegenTypeRef| match ty {
            CodegenTypeRef::Primitive { name } => ItemFacts::Primitive(name.as_bytes()),
            // A literal bound to a constrained site is checked when the program compiles.
            CodegenTypeRef::Constrained { base, .. } => ItemFacts::Primitive(base.as_bytes()),
            CodegenTypeRef::Nominal { reference, .. } => ItemFacts::Nominal {
                union: self
                    .declared_in(reference.module_id, &reference.name)
                    .is_some_and(|declaration| {
                        matches!(declaration.kind, CodegenDeclarationKind::Union { .. })
                    }),
            },
            _ => ItemFacts::Other,
        };
        match ty {
            CodegenTypeRef::Seq { item: inner, occ } => TypeFacts {
                many: occ.may_be_many,
                empty: occ.may_be_empty,
                item: item(inner),
            },
            other => TypeFacts {
                many: false,
                empty: false,
                item: item(other),
            },
        }
    }

    /// Fields from codegen fields, with the default nodes of `ir_fields` when the declaration is
    /// the module's own.
    fn fields(
        &self,
        fields: impl Iterator<Item = (&'a str, &'a CodegenTypeRef, bool, bool)>,
        ir_fields: Option<&[IrItem]>,
    ) -> Vec<FieldFacts<'a>> {
        fields
            .enumerate()
            .map(|(index, (name, ty, has_default, content))| FieldFacts {
                name: name.as_bytes(),
                ty: self.ty(ty),
                default: if !has_default {
                    FieldDefault::None
                } else {
                    match ir_fields {
                        Some(ir_fields) => match int_at(list_at(ir_fields, index), 2) {
                            node if node >= 0 => FieldDefault::Local(node as u32),
                            _ => FieldDefault::None,
                        },
                        None => FieldDefault::Linked,
                    }
                },
                content,
            })
            .collect()
    }

    fn record_fields(
        &self,
        fields: &'a [CodegenRecordField],
        ir: Option<&[IrItem]>,
    ) -> Vec<FieldFacts<'a>> {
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
    ) -> Vec<FieldFacts<'a>> {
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
}

impl<'a> ConstructionSource<'a> for CodegenSource<'a> {
    fn node_head(&self, node: u32) -> Option<NodeHead<'a>> {
        model_node_head(self.artifact, node)
    }

    fn sees(&self, slot: u32) -> bool {
        self.module_at(slot).is_some()
    }

    fn declaration(&self, slot: u32, name: &'a [u8]) -> Option<DeclarationFacts<'a>> {
        let name = std::str::from_utf8(name).ok()?;
        let declaration = self
            .module_at(slot)?
            .declarations
            .iter()
            .find(|declaration| declaration.reference.name == name)?;
        // Only the module's own declarations have default nodes in this node table.
        let ir = if slot == 0 {
            self.ir_declaration(name)
        } else {
            None
        };
        Some(match &declaration.kind {
            CodegenDeclarationKind::Record {
                fields,
                update_target,
                ..
            } => DeclarationFacts::Record {
                fields: self.record_fields(fields, ir.map(|ir| list_at(ir, 2))),
                update: update_target.is_some(),
            },
            CodegenDeclarationKind::Union { cases, .. } => DeclarationFacts::Union {
                cases: cases
                    .iter()
                    .enumerate()
                    .map(|(position, case)| CaseFacts {
                        name: case.name.as_bytes(),
                        constant: case.is_constant,
                        fields: self.record_fields(
                            &case.fields,
                            ir.map(|ir| list_at(list_at(list_at(ir, 2), position), 1)),
                        ),
                    })
                    .collect(),
            },
            CodegenDeclarationKind::Component(component) => DeclarationFacts::Component {
                props: self.component_fields(&component.props, ir.map(|ir| list_at(ir, 2))),
                emits: component
                    .emits
                    .iter()
                    .map(|emit| emit.name.as_bytes())
                    .collect(),
            },
            _ => DeclarationFacts::Other,
        })
    }
}

/// What a construction node builds.
enum Target<'a> {
    /// An element: its shape.
    Element(usize),
    /// A record, a union case or a component: its fields or props, and its emits.
    Declared(Rc<Constructed<'a>>),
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
    /// Strings the section names that the other sections do not, appended in first-use order.
    appended: Vec<String>,
    shapes: Vec<NxIrElementShape>,
    shape_by_tag: HashMap<String, usize>,
    /// The string table's indices by value, first occurrence.
    string_by_value: HashMap<String, u32>,
    /// The checker's static type of each node, where it typed one.
    node_types: &'a [Option<Type>],
    /// The `for` node binding each slot of each declaration's frame, and whether the slot is the
    /// loop's index: `(declaration, slot)` to `(node, index)`.
    bindings: HashMap<(u32, u32), (u32, bool)>,
    /// Whether some hole carries a mark.
    marked: bool,
    /// What each construction builds: the one resolver, over the compiler's model.
    resolver: RefCell<Resolver<'a, CodegenSource<'a>>>,
}

fn int_at(items: &[IrItem], index: usize) -> i64 {
    items.get(index).and_then(IrItem::as_int).unwrap_or(-1)
}

fn list_at(items: &[IrItem], index: usize) -> &[IrItem] {
    items.get(index).and_then(IrItem::as_list).unwrap_or(&[])
}

/// Every node a node names, in its layout's order: the format's own walk of the layouts.
fn children(entry: &[IrItem]) -> Vec<u32> {
    nx_ir::node_operands(entry)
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
        if let Some(index) = self.string_by_value.get(value) {
            return *index;
        }
        let index = (self.artifact.strings.len() + self.appended.len()) as u32;
        self.appended.push(value.to_string());
        self.string_by_value.insert(value.to_string(), index);
        index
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

    fn is_constant_case(&self, index: u32) -> bool {
        self.resolver.borrow_mut().is_constant_case(index)
    }

    fn is_construction(&self, index: u32) -> bool {
        self.resolver.borrow_mut().classify(index) == NodeClass::Construction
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

    fn target(&self, index: u32) -> Result<Target<'a>, String> {
        let name = || {
            let node = self.node(index);
            self.string(int_at(node, 2)).to_string()
        };
        match self.resolver.borrow_mut().target(index) {
            Ok(Built::Element(tag)) => {
                let tag = std::str::from_utf8(tag).unwrap_or("");
                self.shape_by_tag
                    .get(tag)
                    .map(|shape| Target::Element(*shape))
                    .ok_or_else(|| format!("node {index}: the element's tag has no shape"))
            }
            Ok(Built::Declared(declared)) => Ok(Target::Declared(declared)),
            Ok(Built::Unseen) | Err(Unresolved::Undeclared) => Err(format!(
                "node {index} constructs '{}', which no module of the program declares",
                name()
            )),
            Err(Unresolved::NotConstruction) => Err(format!("node {index} is not a construction")),
            Err(Unresolved::WrongKind) => Err(format!(
                "node {index} constructs '{}' as the kind of declaration it is not",
                name()
            )),
        }
    }

    /// The property names the bags a `$spread` value can apply set, nested spreads included, in
    /// branch order.
    fn bag_names(&self, index: u32, names: &mut Vec<String>) {
        nx_ir::for_each_binding_bag(
            &self.artifact.nodes,
            &self.artifact.strings,
            index,
            &mut |bag| {
                for property in list_at(bag, 3).iter().filter_map(IrItem::as_list) {
                    let name = self.string(int_at(property, 0));
                    if name != "$spread" {
                        names.push(name.to_string());
                    }
                }
            },
        );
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
    fn resolve(&self, target: &Target<'_>, name: &str) -> Option<u32> {
        match target {
            Target::Element(shape) => self.shapes[*shape]
                .names
                .iter()
                .position(|n| self.name_of(*n) == name)
                .map(|index| index as u32),
            Target::Declared(declared) => declared.reference(name.as_bytes()),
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
    #[allow(clippy::type_complexity)]
    fn frames(
        &self,
    ) -> (
        Vec<Option<(u32, u32, u32)>>,
        HashMap<(u32, u32), (u32, bool)>,
    ) {
        let mut frames = vec![None; self.artifact.nodes.len()];
        let mut bindings = HashMap::new();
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
                    if int_at(entry, 0) == kinds::node::FOR {
                        bindings
                            .entry((index as u32, int_at(entry, 1) as u32))
                            .or_insert((node, false));
                        if int_at(entry, 3) >= 0 {
                            bindings
                                .entry((index as u32, int_at(entry, 3) as u32))
                                .or_insert((node, true));
                        }
                    }
                    let inner = if int_at(entry, 0) == kinds::node::ACTION_HANDLER {
                        node
                    } else {
                        handler
                    };
                    for child in children(entry) {
                        stack.push((child, inner));
                    }
                }
            }
        }
        (frames, bindings)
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
                if self.is_construction(child) {
                    if let Some(is_child) = is_child.get_mut(child as usize) {
                        *is_child = true;
                    }
                }
            }
        }
        let (frames, bindings) = self.frames();
        self.bindings = bindings;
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

    /// The marks of value or items hole `hole` of node `node`, which builds `target`, whose field no spread
    /// sets, in the frame of IR declaration `declaration` (`ir-templates`, "The compiler marks
    /// scalar holes and alias props"). A mark is set only where the static types say it holds.
    fn marks(&self, target: &Target<'_>, declaration: u32, node: u32, hole: &NxIrHole) -> u32 {
        match target {
            Target::Element(_) => {
                let Some(Some(ty)) = self.node_types.get(hole.node as usize) else {
                    return 0;
                };
                let scalar = if hole.kind == VALUE {
                    match ty {
                        Type::Seq { item, occ } if occ.may_be_empty && !occ.may_be_many => {
                            self.is_scalar_item(item)
                        }
                        ty => self.is_scalar_item(ty),
                    }
                } else {
                    !matches!(
                        self.kind(hole.node),
                        kinds::node::IF
                            | kinds::node::IF_IS
                            | kinds::node::FOR
                            | kinds::node::FOR_RANGE
                            | kinds::node::ARRAY
                            | kinds::node::ENV_PROVIDE
                    ) && self.is_scalar_item(ty)
                };
                if scalar {
                    SCALAR
                } else {
                    0
                }
            }
            Target::Declared(_)
                if hole.kind == VALUE
                    && hole.field & HANDLER_FIELD == 0
                    && self.is_alias(declaration, node, hole) =>
            {
                ALIAS
            }
            Target::Declared(_) => 0,
        }
    }

    /// Whether a value of static type `ty`, exactly one, is one scalar: a primitive, a constrained
    /// primitive, or a case of a union whose cases are all constant.
    fn is_scalar_item(&self, ty: &Type) -> bool {
        match ty {
            Type::Primitive(primitive) => *primitive != Primitive::Never,
            Type::Constrained { .. } => true,
            Type::UnionCase(case) => case.origin().is_some_and(|origin| {
                self.union_cases(origin).is_some_and(|cases| {
                    cases
                        .iter()
                        .any(|known| known.name == case.case.as_str() && known.is_constant)
                })
            }),
            Type::Union(union) => union
                .origin()
                .is_some_and(|origin| self.all_constant(origin)),
            Type::Named(named) => named
                .origin()
                .is_some_and(|origin| self.all_constant(origin)),
            _ => false,
        }
    }

    fn all_constant(&self, origin: &DeclaringOrigin) -> bool {
        self.union_cases(origin)
            .is_some_and(|cases| cases.iter().all(|case| case.is_constant))
    }

    /// The cases of the union `origin` names, when it names one the program declares.
    fn union_cases(
        &self,
        origin: &DeclaringOrigin,
    ) -> Option<&'a [crate::model::CodegenUnionCase]> {
        let resolver = self.resolver.borrow();
        let source = resolver.source();
        let module = source
            .program
            .modules
            .iter()
            .find(|module| crate::ir::module_identity(module) == origin.module_identity())?;
        match &module
            .declarations
            .iter()
            .find(|declaration| declaration.reference.definition_id == origin.definition_id())?
            .kind
        {
            CodegenDeclarationKind::Union { cases, .. } => Some(cases.as_slice()),
            _ => None,
        }
    }

    /// Whether value hole `hole` of a component node can alias its prop: the component is
    /// authored, the hole's node is a bare read of a parameter, prop or state field of the frame,
    /// or of the item or index of a `for` whose iterable is a read of one or a member path from
    /// one, and that source's declared type is the prop's declared type.
    fn is_alias(&self, declaration: u32, component: u32, hole: &NxIrHole) -> bool {
        let resolver = self.resolver.borrow();
        let source = resolver.source();
        let read = self.node(hole.node);
        if int_at(read, 0) != kinds::node::SLOT {
            return false;
        }
        let Some(prop) = self.prop_type(source, component, hole) else {
            return false;
        };
        let Some(frame) = self.frame_declaration(source, declaration) else {
            return false;
        };
        let slot = int_at(read, 1) as u32;
        let source_type = match leading_type(frame, slot) {
            Some(ty) => ty,
            None => match self.bindings.get(&(declaration, slot)) {
                Some((_, true)) => {
                    return matches!(prop, CodegenTypeRef::Primitive { name } if name == "int");
                }
                Some((node, false)) => {
                    let iterable = int_at(self.node(*node), 5) as u32;
                    let Some(ty) = self.path_type(source, frame, iterable) else {
                        return false;
                    };
                    match ty {
                        CodegenTypeRef::Seq { item, .. } => item,
                        ty => ty,
                    }
                }
                None => return false,
            },
        };
        same_type(source_type, prop)
    }

    /// The declared type of the prop the hole sets, when its component is authored.
    fn prop_type(
        &self,
        source: &CodegenSource<'a>,
        component: u32,
        hole: &NxIrHole,
    ) -> Option<&'a CodegenTypeRef> {
        let node = self.node(component);
        let module = source.module_at(u32::try_from(int_at(node, 1)).ok()?)?;
        let name = self.string(int_at(node, 2));
        let declaration = module
            .declarations
            .iter()
            .find(|declaration| declaration.reference.name == name)?;
        match &declaration.kind {
            CodegenDeclarationKind::Component(component) if !component.is_external => component
                .props
                .get(hole.field as usize)
                .map(|prop| &prop.resolved_ty),
            _ => None,
        }
    }

    /// The module's own declaration that IR declaration `index` is.
    fn frame_declaration(
        &self,
        source: &CodegenSource<'a>,
        index: u32,
    ) -> Option<&'a CodegenDeclaration> {
        let entry = self.artifact.declarations.get(index as usize)?.as_list()?;
        let name = self.string(int_at(entry, 1));
        source
            .module
            .declarations
            .iter()
            .find(|declaration| declaration.reference.name == name)
    }

    /// The declared type of a read of a parameter, prop or state field of `frame`, or of a member
    /// path from one through records, each step's base exactly one record.
    fn path_type(
        &self,
        source: &CodegenSource<'a>,
        frame: &'a CodegenDeclaration,
        node: u32,
    ) -> Option<&'a CodegenTypeRef> {
        let mut members = Vec::new();
        let mut at = node;
        let base = loop {
            let entry = self.node(at);
            match int_at(entry, 0) {
                kinds::node::SLOT => break leading_type(frame, int_at(entry, 1) as u32)?,
                kinds::node::MEMBER => {
                    members.push(self.string(int_at(entry, 2)));
                    at = u32::try_from(int_at(entry, 1)).ok()?;
                }
                _ => return None,
            }
        };
        let mut ty = base;
        for member in members.into_iter().rev() {
            let CodegenTypeRef::Nominal { reference, .. } = ty else {
                return None;
            };
            let declaration = source.declared_in(reference.module_id, &reference.name)?;
            let CodegenDeclarationKind::Record { fields, .. } = &declaration.kind else {
                return None;
            };
            ty = &fields
                .iter()
                .find(|field| field.name == member)?
                .resolved_ty;
        }
        Some(ty)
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
            Target::Declared(declared) => (Some(&declared.fields), declared.update),
        };
        let field_ty = |field: u32| -> Option<&TypeFacts<'_>> {
            fields
                .and_then(|fields| fields.get(field as usize))
                .map(|field| &field.ty)
        };
        let static_at = |literal: Literal, field: u32| -> bool {
            match &target {
                Target::Element(_) => true,
                _ if update => false,
                _ => field_ty(field).is_some_and(|ty| literal_is_value(literal, ty)),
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
                Target::Declared(declared) => declared
                    .content
                    .ok_or_else(|| format!("node {index}: content without a content field"))?,
            };
            plain.insert(field);
            // A content list is positioned; a single-valued field's one item is its whole body.
            let positioned = many || content.len() > 1;
            for (position, item) in content.iter().filter_map(IrItem::as_int).enumerate() {
                let item = item as u32;
                let position = if positioned { position as u32 } else { NONE };
                // A positioned literal is one item, except `{}`, which yields none: placing an
                // item splices an empty sequence away, so `{}` is an items hole there.
                let is_static = |literal: Literal| {
                    if positioned {
                        !matches!(literal, Literal::EmptyArray)
                    } else {
                        static_at(literal, field)
                    }
                };
                if self.is_construction(item) {
                    children.push((item, field, position));
                } else if self.literal(item).is_some_and(is_static) {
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
                let default = field.default;
                if default == FieldDefault::None {
                    continue;
                }
                if plain.contains(&field_ref) {
                    continue;
                }
                let conditional = spread_set.contains(&field_ref);
                match default {
                    FieldDefault::Local(node)
                        if !conditional
                            && self
                                .literal(node)
                                .is_some_and(|literal| literal_is_value(literal, &field.ty)) =>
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
                            FieldDefault::Local(node) => node,
                            _ => NONE,
                        },
                        extra: if conditional { CONDITIONAL } else { 0 },
                    }),
                }
            }
        }
        for hole in holes.iter_mut() {
            if !matches!(hole.kind, VALUE | ITEMS) || spread_set.contains(&hole.field) {
                continue;
            }
            hole.extra = self.marks(&target, template.declaration, index, hole);
            self.marked |= hole.extra != 0;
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

/// The declared type of leading slot `slot` of a function or component frame: a parameter, or a
/// prop or state field.
fn leading_type(frame: &CodegenDeclaration, slot: u32) -> Option<&CodegenTypeRef> {
    let slot = slot as usize;
    match &frame.kind {
        CodegenDeclarationKind::Function { params, .. } => {
            params.get(slot).map(|param| &param.resolved_ty)
        }
        CodegenDeclarationKind::Component(component) => component
            .props
            .iter()
            .chain(&component.state)
            .nth(slot)
            .map(|field| &field.resolved_ty),
        _ => None,
    }
}

/// Whether two resolved types are one type, as the IR writes them: nominals compared by declaring
/// module and name, everything else by its operands.
fn same_type(a: &CodegenTypeRef, b: &CodegenTypeRef) -> bool {
    match (a, b) {
        (CodegenTypeRef::Primitive { name: a }, CodegenTypeRef::Primitive { name: b }) => a == b,
        (
            CodegenTypeRef::Nominal { reference: a, .. },
            CodegenTypeRef::Nominal { reference: b, .. },
        ) => a.module_id == b.module_id && a.name == b.name,
        (CodegenTypeRef::Seq { item: a, occ: p }, CodegenTypeRef::Seq { item: b, occ: q }) => {
            p == q && same_type(a, b)
        }
        (
            CodegenTypeRef::Function {
                params: p,
                return_type: a,
            },
            CodegenTypeRef::Function {
                params: q,
                return_type: b,
            },
        ) => {
            same_type(a, b)
                && p.len() == q.len()
                && p.iter().zip(q).all(|(p, q)| {
                    p.name == q.name
                        && p.is_content == q.is_content
                        && p.optional == q.optional
                        && same_type(&p.ty, &q.ty)
                })
        }
        (
            CodegenTypeRef::AnyFunction { return_type: a },
            CodegenTypeRef::AnyFunction { return_type: b },
        ) => same_type(a, b),
        (
            CodegenTypeRef::Constrained {
                base: a,
                interval: p,
            },
            CodegenTypeRef::Constrained {
                base: b,
                interval: q,
            },
        ) => a == b && p == q,
        _ => false,
    }
}
