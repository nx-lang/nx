//! The template expander, for tests only: proof that the templates section loses nothing.
//!
//! <para>While a test runs with the expander on, every construction that is the root of a
//! template is built from its template instead of from its node: child template nodes, and value,
//! items and spread holes evaluated by the ordinary evaluator in the same frame; content bound by
//! the ordinary rules; defaults through the ordinary default path, a conditional one only when no
//! spread set the field. A static entry is used exactly as it is stored, as the field's final
//! value: it is evaluated as a literal and is not normalized, and a positioned one is exactly one
//! item of its content list. So a static that normalization would have changed, wrapped, dropped
//! or spliced makes the expanded value differ. Each root is also evaluated the ordinary way, with
//! the expander off, and the two values must be the same, field order included. The expander
//! resolves every field reference against the declaration the program links, so it also checks
//! references into linked modules and the constness of linked union cases, which the reader
//! cannot, and it checks each template's frame: its declaration against the running one, and its
//! union case and handler against the ones the runtime's own walk of the module finds.</para>
//!
//! <para>Every disagreement is recorded rather than raised, and the corpus test fails on any.</para>

use super::*;
use crate::module::DeclarationKind;
use nx_ir::construct::{Constructed, ImageModule, ImageSource, Resolver, Target};
use nx_ir::kinds::template::{DEFAULT, ITEMS, SPREAD, VALUE};
use nx_ir::{NxIrTemplate, NxIrTemplates, NONE};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    /// Keyed by the module's address; each entry holds the module, so no other takes its address.
    static TEMPLATES: RefCell<HashMap<usize, Rc<ModuleTemplates>>> = RefCell::new(HashMap::new());
    static MISMATCHES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// How many template roots were expanded, so a test can see that the expander ran.
    static EXPANDED: Cell<usize> = const { Cell::new(0) };
    /// The templates expanded, by module identity and root, so a test can see which were not.
    static REACHED: RefCell<HashSet<(String, u32)>> = RefCell::new(HashSet::new());
    /// Whether a static entry at a `float32` field is rounded to the nearest `float32`, as a
    /// consumer must read it. A seeded-fault test turns it off.
    static ROUNDS: Cell<bool> = const { Cell::new(true) };
}

/// A module's templates, decoded once.
struct ModuleTemplates {
    _module: Arc<crate::module::ModuleData>,
    templates: NxIrTemplates,
    strings: Vec<String>,
    identity: String,
    by_root: HashMap<u32, usize>,
    in_tnode: HashMap<u32, usize>,
    /// Each node's union case and innermost action handler, `NONE` for none, found by walking the
    /// module's declarations and handler bodies.
    frames: Vec<(u32, u32)>,
}

/// For each positioned static entry of a content list, its position and the index of its item.
type StaticItems = Vec<(u32, usize)>;

/// What a run with the expander on found.
pub(crate) struct Expanded {
    pub mismatches: Vec<String>,
    /// How many roots were expanded, counting each expansion.
    pub roots: usize,
    /// The distinct templates expanded, by module identity and root.
    pub reached: HashSet<(String, u32)>,
}

pub(crate) fn active() -> bool {
    ACTIVE.with(Cell::get)
}

/// Runs `run` with the expander on, and returns its result and what the expander found.
pub(crate) fn expanding<T>(run: impl FnOnce() -> T) -> (T, Expanded) {
    ACTIVE.with(|active| active.set(true));
    EXPANDED.with(|expanded| expanded.set(0));
    let result = run();
    ACTIVE.with(|active| active.set(false));
    let mismatches = MISMATCHES.with(|mismatches| std::mem::take(&mut *mismatches.borrow_mut()));
    let reached = REACHED.with(|reached| std::mem::take(&mut *reached.borrow_mut()));
    (
        result,
        Expanded {
            mismatches,
            roots: EXPANDED.with(Cell::get),
            reached,
        },
    )
}

/// Each node's union case and innermost handler, by the runtime's own decoding of the module.
fn frames(data: &crate::module::ModuleData) -> Vec<(u32, u32)> {
    let count = data.node_count();
    let mut frames = vec![(NONE, NONE); count];
    let walk = |root: u32, frames: &mut Vec<(u32, u32)>, set: &dyn Fn(&mut (u32, u32))| {
        let mut stack = vec![root];
        let mut seen = HashSet::new();
        while let Some(index) = stack.pop() {
            if !seen.insert(index) {
                continue;
            }
            let Some(frame) = frames.get_mut(index as usize) else {
                continue;
            };
            set(frame);
            if let Ok(node) = data.node(index) {
                node.children(&mut |child| stack.push(child));
            }
        }
    };
    for declaration in &data.declarations {
        if let DeclarationKind::Union(union) = &declaration.kind {
            for (case, entry) in union.cases.iter().enumerate() {
                for field in entry.fields.iter() {
                    if let Some(default) = field.default {
                        walk(default, &mut frames, &|frame| frame.0 = case as u32);
                    }
                }
            }
        }
    }
    // Children come before their parents, so an inner handler has a lower index than the one
    // around it: walking from the highest index down leaves each node its innermost handler.
    for index in (0..count as u32).rev() {
        if let Ok(Node::ActionHandler(handler)) = data.node(index) {
            walk(handler.body, &mut frames, &|frame| frame.1 = index);
        }
    }
    frames
}

fn inactive<T>(run: impl FnOnce() -> T) -> T {
    let was = ACTIVE.with(|active| active.replace(false));
    let result = run();
    ACTIVE.with(|active| active.set(was));
    result
}

fn mismatch(message: String) {
    MISMATCHES.with(|mismatches| mismatches.borrow_mut().push(message));
}

fn module_templates(machine: &Machine<'_>, module: u32) -> Option<Rc<ModuleTemplates>> {
    let data = &machine.program.linked(module)?.module;
    let key = Arc::as_ptr(data) as usize;
    TEMPLATES.with(|cache| {
        if let Some(found) = cache.borrow().get(&key) {
            return Some(Rc::clone(found));
        }
        let image = data.image();
        let templates = image.templates()?;
        let strings = (0..image.string_count())
            .map(|index| image.string(index as u32).unwrap_or("").to_string())
            .collect();
        let mut by_root = HashMap::new();
        let mut in_tnode = HashMap::new();
        for (index, template) in templates.templates.iter().enumerate() {
            by_root.insert(template.root, index);
            for tnode in &template.nodes {
                in_tnode.insert(tnode.node, index);
            }
        }
        let found = Rc::new(ModuleTemplates {
            _module: Arc::clone(data),
            templates,
            strings,
            identity: data.identity.to_string(),
            by_root,
            in_tnode,
            frames: frames(data),
        });
        cache.borrow_mut().insert(key, Rc::clone(&found));
        Some(found)
    })
}

/// The outcome of an evaluation, as two runs of it are compared: the value with its field order,
/// or the code of its failure.
fn outcome(result: &Result<Value>) -> String {
    match result {
        Ok(value) => format!("{value:?}"),
        Err(error) => format!(
            "error {}",
            error
                .diagnostics
                .first()
                .map(|diagnostic| diagnostic.code.to_string())
                .unwrap_or_default()
        ),
    }
}

/// Builds node `index` from its template when it is a template's root, after evaluating it the
/// ordinary way to compare. `None` for any other node, which evaluates as usual.
pub(crate) fn expand_root(
    machine: &Machine<'_>,
    cx: Cx,
    frame: &mut Frame,
    index: u32,
) -> Option<Result<Value>> {
    let templates = module_templates(machine, cx.module)?;
    let Some(&at) = templates.by_root.get(&index) else {
        if templates.in_tnode.contains_key(&index) {
            mismatch(format!(
                "{}: node {index}, a child template node, was evaluated apart from its template",
                templates.identity
            ));
        }
        return None;
    };
    let template = &templates.templates.templates[at];
    if template.declaration != cx.declaration {
        mismatch(format!(
            "{}: template @{index} names declaration {} but runs in declaration {}",
            templates.identity, template.declaration, cx.declaration
        ));
    }
    let (case, handler) = templates
        .frames
        .get(index as usize)
        .copied()
        .unwrap_or((NONE, NONE));
    if (template.case, template.handler) != (case, handler) {
        mismatch(format!(
            "{}: template @{index} names case {:#x} and handler {:#x}, but is written in case \
             {case:#x} and handler {handler:#x}",
            templates.identity, template.case, template.handler
        ));
    }
    EXPANDED.with(|expanded| expanded.set(expanded.get() + 1));
    REACHED.with(|reached| {
        reached
            .borrow_mut()
            .insert((templates.identity.clone(), index))
    });
    let ordinary = inactive(|| machine.eval_node(cx, frame, index));
    // The one resolver, over the images the program links.
    let images: Vec<ImageModule<'_>> = machine
        .program
        .modules
        .iter()
        .map(|linked| ImageModule::new(linked.module.image()))
        .collect();
    let own = images.get(cx.module as usize)?;
    let expanded = Expansion {
        machine,
        cx,
        templates: &templates,
        template,
        resolver: RefCell::new(Resolver::new(ImageSource::with_linked(
            own,
            &|from, slot| {
                let from = images.iter().position(|image| std::ptr::eq(image, from))?;
                let slots = &machine.program.linked(from as u32)?.slots;
                images.get(*slots.get(slot as usize)? as usize)
            },
        ))),
        replaced: RefCell::new(HashSet::new()),
    }
    .tnode(frame, 0);
    let (left, right) = (outcome(&ordinary), outcome(&expanded));
    if left != right {
        mismatch(format!(
            "{}: template @{index} expands to\n  {right}\nbut evaluates to\n  {left}",
            templates.identity
        ));
    }
    Some(expanded)
}

struct Expansion<'e, 'p> {
    machine: &'e Machine<'p>,
    cx: Cx,
    templates: &'e ModuleTemplates,
    template: &'e NxIrTemplate,
    resolver: RefCell<Resolver<'e, ImageSource<'e, 'e>>>,
    /// The fields, by template node, whose last written value came from a spread's bag, which a
    /// static entry before it does not undo.
    replaced: RefCell<HashSet<(usize, u32)>>,
}

/// One entry of a template node.
enum Entry {
    Static(u32),
    Child(usize),
    Hole(u32),
}

impl Expansion<'_, '_> {
    fn note(&self, message: String) {
        mismatch(format!(
            "{}: template @{}: {message}",
            self.templates.identity, self.template.root
        ));
    }

    fn string(&self, index: u32) -> &str {
        self.templates
            .strings
            .get(index as usize)
            .map(String::as_str)
            .unwrap_or("")
    }

    /// The entry of template node `k` at `(field, position)` that holds node `expected`: a
    /// static entry, a child template node, or a value or items hole.
    fn entry(&self, k: usize, field: u32, position: u32, expected: u32) -> Option<Entry> {
        let tnode = self.template.nodes[k];
        let mut found = Vec::new();
        for entry in &self.template.statics
            [tnode.static_start as usize..(tnode.static_start + tnode.static_count) as usize]
        {
            if entry.field == field && entry.position == position && entry.node == expected {
                found.push(Entry::Static(entry.node));
            }
        }
        for (child, candidate) in self.template.nodes.iter().enumerate() {
            if candidate.parent as usize == k
                && candidate.field == field
                && candidate.position == position
            {
                if candidate.node != expected {
                    self.note(format!(
                        "child at {field:#x} is node {}, not {expected}",
                        candidate.node
                    ));
                }
                found.push(Entry::Child(child));
            }
        }
        for hole in &self.template.holes
            [tnode.hole_start as usize..(tnode.hole_start + tnode.hole_count) as usize]
        {
            if (hole.kind == VALUE || hole.kind == ITEMS)
                && hole.field == field
                && hole.position == position
            {
                if hole.node != expected {
                    self.note(format!(
                        "hole at {field:#x} is node {}, not {expected}",
                        hole.node
                    ));
                }
                found.push(Entry::Hole(hole.node));
            }
        }
        if found.len() != 1 {
            self.note(format!(
                "node {} has {} entries at field {field:#x}, position {position:#x}",
                tnode.node,
                found.len()
            ));
        }
        found.into_iter().next()
    }

    /// The value of the entry holding node `expected`, or the node's own value when the template
    /// has no such entry, which has been noted; and whether the entry is a hole, whose value a
    /// content list places as a sequence node places an item, where a static entry or a child is
    /// exactly one item.
    fn value(
        &self,
        frame: &mut Frame,
        k: usize,
        field: Option<u32>,
        position: u32,
        expected: u32,
    ) -> Result<(Value, bool)> {
        let Some(field) = field else {
            self.note(format!("node {expected}'s field could not be resolved"));
            return Ok((self.machine.eval(self.cx, frame, expected)?, true));
        };
        match self.entry(k, field, position, expected) {
            Some(Entry::Static(node)) => {
                self.check_static(node);
                Ok((self.machine.eval(self.cx, frame, node)?, false))
            }
            Some(Entry::Child(child)) => Ok((self.tnode(frame, child)?, false)),
            Some(Entry::Hole(node)) => Ok((self.machine.eval(self.cx, frame, node)?, true)),
            None => Ok((self.machine.eval(self.cx, frame, expected)?, true)),
        }
    }

    /// Puts each static entry of template node `k` into `fields`, the normalized fields of its
    /// record, as the field's final value: the stored literal, not normalized, except that a number
    /// at a `float32` field is rounded to the nearest `float32`, as a consumer reads it. A
    /// positioned static replaces the item it is in the content list, at the index `items`
    /// recorded for it. An integer stands for a float of the same value, as the spec allows a
    /// consumer to compare by number; any other difference is left in the record for the
    /// comparison to report. A static that a later spread's bag replaced is left out.
    fn finalize(
        &self,
        frame: &mut Frame,
        k: usize,
        fields: &mut Fields,
        declared: &[Field],
        items: &[(u32, usize)],
    ) -> Result<()> {
        let tnode = self.template.nodes[k];
        for entry in &self.template.statics
            [tnode.static_start as usize..(tnode.static_start + tnode.static_count) as usize]
        {
            let replaced = self.replaced.borrow().contains(&(k, entry.field));
            if entry.position == NONE && replaced {
                continue;
            }
            let Some(field) = declared.get(entry.field as usize) else {
                self.note(format!(
                    "static at {:#x} is outside the fields",
                    entry.field
                ));
                continue;
            };
            let stored = at_field_type(self.machine.eval(self.cx, frame, entry.node)?, &field.ty);
            let slot = fields
                .iter_mut()
                .find(|(name, _)| *name == field.name)
                .map(|(_, value)| value);
            if entry.position == NONE {
                match slot {
                    Some(value) if same_by_number(&stored, value) => {}
                    Some(value) => *value = stored,
                    // Normalization dropped the field; the stored value puts it back.
                    None => fields.push((Arc::clone(&field.name), stored)),
                }
                continue;
            }
            let at = items
                .iter()
                .find(|(position, _)| *position == entry.position)
                .map(|(_, at)| *at);
            match (slot, at) {
                (Some(Value::Seq(list)), Some(at)) if at < list.len() => {
                    if !same_by_number(&stored, &list[at]) {
                        let mut list = list.to_vec();
                        list[at] = stored;
                        *slot_value(fields, &field.name) = Value::seq(list);
                    }
                }
                _ => self.note(format!(
                    "static at '{}', position {}, is not one item of the content list",
                    field.name, entry.position
                )),
            }
        }
        Ok(())
    }

    /// A static `unionCase` must be a constant case, even of a linked union.
    fn check_static(&self, node: u32) {
        if matches!(self.machine.node(self.cx, node), Ok(Node::UnionCase(_)))
            && !self.resolver.borrow_mut().is_constant_case(node)
        {
            self.note(format!(
                "static node {node} is a union case that is not constant"
            ));
        }
    }

    /// What the resolver says construction `node` builds, over the linked declaration.
    fn constructed(&self, node: u32) -> Option<Rc<Constructed<'_>>> {
        match self.resolver.borrow_mut().target(node) {
            Ok(Target::Declared(found)) => Some(found),
            _ => {
                self.note(format!("node {node} does not resolve to a declaration"));
                None
            }
        }
    }

    /// The fields set by the node's properties, in written order, a spread's bag applied where it
    /// is written. Also returns the fields the plain properties set.
    fn properties(
        &self,
        frame: &mut Frame,
        k: usize,
        properties: &crate::module::Properties,
        resolve: &dyn Fn(&str) -> Option<u32>,
    ) -> Result<(Fields, Vec<u32>)> {
        let tnode = self.template.nodes[k];
        let mut fields = Vec::with_capacity(properties.len());
        let mut plain = Vec::new();
        for (position, (name, node)) in properties.iter().enumerate() {
            match name {
                Some(name) => {
                    let field = resolve(name);
                    plain.extend(field);
                    if let Some(field) = field {
                        self.replaced.borrow_mut().remove(&(k, field));
                    }
                    let (value, _) = self.value(frame, k, field, NONE, *node)?;
                    set_field(&mut fields, Arc::clone(name), value);
                }
                None => {
                    let spread = self.template.holes
                        [tnode.hole_start as usize..(tnode.hole_start + tnode.hole_count) as usize]
                        .iter()
                        .find(|hole| hole.kind == SPREAD && hole.position as usize == position);
                    let target = match spread {
                        Some(hole) if hole.node == *node => hole.node,
                        _ => {
                            self.note(format!(
                                "property {position} of node {} has no spread hole",
                                tnode.node
                            ));
                            *node
                        }
                    };
                    match self.machine.eval(self.cx, frame, target)? {
                        Value::Record(bag) => {
                            for (name, value) in &bag.fields {
                                if let Some(field) = resolve(name) {
                                    self.replaced.borrow_mut().insert((k, field));
                                }
                                if let Some(hole) = spread {
                                    let listed = resolve(name).is_some_and(|field| {
                                        self.template
                                            .spread_fields
                                            .get(hole.extra as usize)
                                            .is_some_and(|list| list.contains(&field))
                                    });
                                    if !listed {
                                        self.note(format!(
                                            "a bag sets '{name}', which its spread hole does not list"
                                        ));
                                    }
                                }
                                set_field(&mut fields, Arc::clone(name), value.clone());
                            }
                        }
                        _ => {
                            return self.machine.fail(
                                self.cx,
                                *node,
                                "nx-ir-type",
                                "Expected a property binding bag.",
                            )
                        }
                    }
                }
            }
        }
        Ok((fields, plain))
    }

    /// The content items: a hole's value placed as a sequence node places an item, a static
    /// entry's or a child's value as exactly one item. Also returns, for each positioned static,
    /// its position and the index of its item.
    fn content(
        &self,
        frame: &mut Frame,
        k: usize,
        content: &[u32],
        field: Option<u32>,
        positioned: bool,
    ) -> Result<(Vec<Value>, StaticItems)> {
        let node = self.template.nodes[k].node;
        let mut items = Vec::with_capacity(content.len());
        let mut statics = Vec::new();
        for (position, item) in content.iter().enumerate() {
            let position = if positioned { position as u32 } else { NONE };
            match self.value(frame, k, field, position, *item)? {
                (value, true) => self.machine.place(self.cx, node, &mut items, value)?,
                (value, false) => {
                    if position != NONE
                        && self
                            .template
                            .statics
                            .iter()
                            .any(|entry| entry.node == *item)
                    {
                        statics.push((position, items.len()));
                    }
                    items.push(value);
                }
            }
        }
        Ok((items, statics))
    }

    fn tnode(&self, frame: &mut Frame, k: usize) -> Result<Value> {
        let tnode = self.template.nodes[k];
        let index = tnode.node;
        let machine = self.machine;
        let cx = self.cx;
        match machine.node(cx, index)? {
            Node::Element(element) => {
                let Some(shape) = self.templates.templates.shapes.get(tnode.shape as usize) else {
                    self.note(format!("element {index} has no shape"));
                    return machine.eval_element(cx, frame, index, element);
                };
                let resolve = |name: &str| {
                    shape
                        .names
                        .iter()
                        .position(|candidate| self.string(*candidate) == name)
                        .map(|position| position as u32)
                };
                let (mut fields, _) = self.properties(frame, k, &element.properties, &resolve)?;
                let (mut content, _) =
                    self.content(frame, k, &element.content, resolve("content"), true)?;
                if content.len() == 1 {
                    if let Some(only) = content.pop() {
                        set_field(&mut fields, Arc::from("content"), only);
                    }
                } else if content.len() > 1 {
                    set_field(&mut fields, Arc::from("content"), Value::seq(content));
                }
                Ok(Value::record_from(
                    Some(Arc::clone(&element.tag)),
                    fields,
                    machine.origin(cx, index),
                ))
            }
            Node::Record(construct) => {
                let name = &construct.target.name;
                let (module, declaration_index, declaration) =
                    machine.resolve(cx, index, &construct.target)?;
                let DeclarationKind::Record(record) = &declaration.kind else {
                    return machine.eval_record(cx, frame, index, construct);
                };
                let (mut input, items) = self.written(
                    frame,
                    k,
                    &construct.properties,
                    &construct.content,
                    &record.fields,
                    index,
                    name,
                )?;
                let declared = Cx {
                    module,
                    declaration: declaration_index,
                    depth: cx.depth,
                };
                let mut fields = if record.update_target.is_some() {
                    machine.normalize_patch_fields(
                        declared,
                        &record.fields,
                        &input.0,
                        &Path::Root(name),
                    )?
                } else {
                    self.defaults(frame, k, &mut input, &record.fields, module)?;
                    machine.normalize_fields(
                        declared,
                        &record.fields,
                        &input.0,
                        &mut Vec::new(),
                        &Path::Root(name),
                        false,
                    )?
                };
                self.finalize(frame, k, &mut fields, &record.fields, &items)?;
                Ok(Value::record_from(
                    Some(Arc::clone(name)),
                    fields,
                    machine.origin(cx, index),
                ))
            }
            Node::UnionCase(construct) => {
                let (module, declaration_index, declaration) =
                    machine.resolve(cx, index, &construct.union)?;
                let DeclarationKind::Union(union) = &declaration.kind else {
                    return machine.eval_union_case(cx, frame, index, construct);
                };
                let Some(case) = union.cases.iter().find(|case| case.name == construct.case) else {
                    return machine.eval_union_case(cx, frame, index, construct);
                };
                if case.is_constant {
                    self.note(format!("template node {index} is a constant union case"));
                    return machine.eval_union_case(cx, frame, index, construct);
                }
                let path: Arc<str> =
                    Arc::from(format!("{}.{}", construct.union.name, construct.case));
                let (mut input, items) = self.written(
                    frame,
                    k,
                    &construct.properties,
                    &construct.content,
                    &case.fields,
                    index,
                    &path,
                )?;
                self.defaults(frame, k, &mut input, &case.fields, module)?;
                let declared = Cx {
                    module,
                    declaration: declaration_index,
                    depth: cx.depth,
                };
                let mut fields = machine.normalize_fields(
                    declared,
                    &case.fields,
                    &input.0,
                    &mut Vec::new(),
                    &Path::Root(&path),
                    false,
                )?;
                self.finalize(frame, k, &mut fields, &case.fields, &items)?;
                Ok(Value::record_from(
                    Some(path),
                    fields,
                    machine.origin(cx, index),
                ))
            }
            Node::Component(construct) => {
                let name = &construct.target.name;
                let (module, declaration_index, declaration) =
                    machine.resolve(cx, index, &construct.target)?;
                let DeclarationKind::Component(component) = &declaration.kind else {
                    return machine.eval_component(cx, frame, index, construct);
                };
                let constructed = self.constructed(index);
                let resolve = |name: &str| {
                    constructed
                        .as_ref()
                        .and_then(|found| found.reference(name.as_bytes()))
                };
                let (properties, plain) =
                    self.properties(frame, k, &construct.properties, &resolve)?;
                let content_field = component.props.iter().position(|field| field.is_content);
                let positioned = content_field
                    .is_some_and(|field| component.props[field].ty.admits_many())
                    || construct.content.len() > 1;
                let (content, items) = self.content(
                    frame,
                    k,
                    &construct.content,
                    content_field.map(|field| field as u32),
                    positioned,
                )?;
                let path = Labeled(name, " props");
                let (mut props, handlers) = machine.split_handler_properties(
                    module,
                    declaration_index,
                    properties,
                    &path,
                )?;
                bind_content(
                    &mut props,
                    &component.props,
                    content,
                    name,
                    !construct.content.is_empty(),
                )?;
                let mut plain = plain;
                if !construct.content.is_empty() {
                    plain.extend(content_field.map(|field| field as u32));
                }
                let mut input = (props, plain);
                self.defaults(frame, k, &mut input, &component.props, module)?;
                let declared = Cx {
                    module,
                    declaration: declaration_index,
                    depth: cx.depth,
                };
                let mut fields = machine.normalize_fields(
                    declared,
                    &component.props,
                    &input.0,
                    &mut Vec::new(),
                    &Path::Root(&path),
                    false,
                )?;
                self.finalize(frame, k, &mut fields, &component.props, &items)?;
                for (name, handler) in handlers {
                    set_field(&mut fields, name, Value::Handler(handler));
                }
                Ok(Value::record_from(
                    Some(Arc::clone(name)),
                    fields,
                    machine.origin(cx, index),
                ))
            }
            _ => {
                self.note(format!("template node {index} is not a construction"));
                inactive(|| machine.eval_node(cx, frame, index))
            }
        }
    }

    /// The input of a record or union case: its properties and its content, bound to the content
    /// field. Returns the fields the properties and the content set as well, and where each
    /// positioned static is in the content list.
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn written(
        &self,
        frame: &mut Frame,
        k: usize,
        properties: &crate::module::Properties,
        content: &[u32],
        fields: &[Field],
        node: u32,
        path: &dyn fmt::Display,
    ) -> Result<((Fields, Vec<u32>), StaticItems)> {
        let constructed = self.constructed(node);
        let resolve = |name: &str| {
            constructed
                .as_ref()
                .and_then(|found| found.reference(name.as_bytes()))
        };
        let (mut input, mut plain) = self.properties(frame, k, properties, &resolve)?;
        let content_field = fields.iter().position(|field| field.is_content);
        let positioned =
            content_field.is_some_and(|field| fields[field].ty.admits_many()) || content.len() > 1;
        let (items, statics) = self.content(
            frame,
            k,
            content,
            content_field.map(|field| field as u32),
            positioned,
        )?;
        bind_content(&mut input, fields, items, path, !content.is_empty())?;
        if !content.is_empty() {
            plain.extend(content_field.map(|field| field as u32));
        }
        Ok(((input, plain), statics))
    }

    /// Applies the template node's default entries to `input`: a static one as the field's
    /// value, a default hole by leaving the field to the ordinary default path, a conditional one
    /// only when no spread set the field. Checks each against the declaration the program links.
    fn defaults(
        &self,
        frame: &mut Frame,
        k: usize,
        input: &mut (Fields, Vec<u32>),
        fields: &[Field],
        module: u32,
    ) -> Result<()> {
        let tnode = self.template.nodes[k];
        let local = module == self.cx.module;
        let node = self.machine.node(self.cx, tnode.node)?;
        let written: Vec<u32> = {
            let mut written = Vec::new();
            node.children(&mut |child| written.push(child));
            written
        };
        let mut covered = Vec::new();
        for entry in &self.template.statics
            [tnode.static_start as usize..(tnode.static_start + tnode.static_count) as usize]
        {
            if written.contains(&entry.node) {
                continue;
            }
            let Some(field) = fields.get(entry.field as usize) else {
                self.note(format!(
                    "default static at {:#x} is outside the fields",
                    entry.field
                ));
                continue;
            };
            covered.push(entry.field);
            if !local || field.default != Some(entry.node) {
                self.note(format!(
                    "static default of '{}' is not its declared default",
                    field.name
                ));
            }
            let value = self.machine.eval(self.cx, frame, entry.node)?;
            input.0.push((Arc::clone(&field.name), value));
        }
        for hole in &self.template.holes
            [tnode.hole_start as usize..(tnode.hole_start + tnode.hole_count) as usize]
        {
            if hole.kind != DEFAULT {
                continue;
            }
            let Some(field) = fields.get(hole.field as usize) else {
                self.note(format!(
                    "default hole at {:#x} is outside the fields",
                    hole.field
                ));
                continue;
            };
            covered.push(hole.field);
            let expected = if local { field.default } else { None };
            let node = (hole.node != NONE).then_some(hole.node);
            if node != expected || field.default.is_none() {
                self.note(format!(
                    "default hole of '{}' names node {:?}, where the declaration in {} gives {:?}",
                    field.name,
                    node,
                    if local {
                        "this module"
                    } else {
                        "a linked module"
                    },
                    field.default
                ));
            }
            // The ordinary default path fills the field in normalization; a spread that set the
            // field wins.
        }
        for (index, field) in fields.iter().enumerate() {
            let index = index as u32;
            if field.default.is_some() && !input.1.contains(&index) && !covered.contains(&index) {
                self.note(format!(
                    "defaulted field '{}' is left out with no default entry",
                    field.name
                ));
            }
        }
        Ok(())
    }
}

/// A static entry's value read at its field's type: a number at a `float32` field, constrained or
/// not, or at a field whose items are `float32`, rounded to the nearest `float32`, ties to even.
/// Anything else is the literal itself.
fn at_field_type(stored: Value, ty: &crate::module::Type) -> Value {
    use crate::module::{Primitive, Type};
    let item = match ty {
        Type::Seq { item, .. } => item.as_ref(),
        other => other,
    };
    let float32 = matches!(
        item,
        Type::Primitive(Primitive::Float32)
            | Type::Constrained {
                base: Primitive::Float32,
                ..
            }
    );
    if !float32 || !ROUNDS.with(Cell::get) {
        return stored;
    }
    match stored {
        Value::Float(value) => Value::Float(f64::from(value as f32)),
        Value::Int(value) => Value::Float(f64::from(value as f32)),
        other => other,
    }
}

/// Whether a stored static and a normalized value are the same, an integer standing for a float
/// of the same value.
fn same_by_number(stored: &Value, normalized: &Value) -> bool {
    match (stored, normalized) {
        (Value::Int(stored), Value::Float(normalized)) => *stored as f64 == *normalized,
        _ => false,
    }
}

/// The value of field `name`, which the caller has found.
fn slot_value<'f>(fields: &'f mut Fields, name: &str) -> &'f mut Value {
    fields
        .iter_mut()
        .find(|(candidate, _)| **candidate == *name)
        .map(|(_, value)| value)
        .expect("a field found before")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ComponentInit, Environment, LinkOptions, PreparedModule, Program};
    use nx_ir::{write_nx_ir_image, IrItem, NxIrArtifact, NxIrImage, NxIrStaticEntry};
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    fn value(json: &serde_json::Value) -> NxValue {
        NxValue::from_json_str(&json.to_string()).expect("a canonical value")
    }

    fn corpus_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../specs/ir-conformance")
    }

    /// A corpus program's manifest and its images with their debug sections, by identity.
    fn corpus(name: &str) -> (serde_json::Value, BTreeMap<String, Vec<u8>>) {
        let dir = corpus_root().join(name);
        let manifest: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(dir.join("program.json")).expect("program.json"),
        )
        .expect("program.json");
        let images = manifest["emit"]
            .as_array()
            .expect("emit")
            .iter()
            .map(|identity| {
                let identity = identity.as_str().expect("identity").to_string();
                let path = dir
                    .join("expected")
                    .join(format!("{}.nxir", identity.replace('/', "__")));
                (identity, std::fs::read(&path).expect("an image"))
            })
            .collect();
        (manifest, images)
    }

    fn prepare(images: &BTreeMap<String, Vec<u8>>) -> BTreeMap<String, PreparedModule> {
        images
            .iter()
            .map(|(identity, bytes)| {
                let module =
                    PreparedModule::prepare(bytes.clone()).expect("the reader accepts the image");
                assert!(module.image().has_templates(), "{identity}: no templates");
                (identity.clone(), module)
            })
            .collect()
    }

    fn link(modules: &BTreeMap<String, PreparedModule>, entry: &str) -> Program {
        Program::link(
            &modules[entry],
            |identity| modules.get(identity).cloned(),
            &LinkOptions::default(),
        )
        .expect("the program links")
    }

    /// Runs function `function` of `entry` with the expander on: the value as JSON, and what the
    /// expander found.
    fn expand_function(
        images: &BTreeMap<String, Vec<u8>>,
        entry: &str,
        function: &str,
        arguments: &[NxValue],
    ) -> (String, Expanded) {
        let modules = prepare(images);
        let program = link(&modules, entry);
        let (result, expanded) = expanding(|| {
            program.evaluate_function(function, arguments, &RuntimeOptions::default())
        });
        let json = result
            .expect("the function evaluates")
            .to_json_string()
            .expect("json");
        (json, expanded)
    }

    /// Every corpus entrypoint and lifecycle, run the ordinary way and with the expander on: the
    /// results must be the same, and no template root may disagree with its node.
    #[test]
    fn the_corpus_expands_to_the_values_ordinary_evaluation_produces() {
        // Expansion nests a native frame or two more per construction than evaluation does.
        std::thread::Builder::new()
            .stack_size(512 << 20)
            .spawn(expand_the_corpus)
            .expect("a thread")
            .join()
            .expect("the corpus expands");
    }

    fn expand_the_corpus() {
        let mut names: Vec<_> = std::fs::read_dir(corpus_root())
            .expect("the corpus")
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.path().is_dir())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        let (mut runs, mut roots, mut failures) = (0, 0, Vec::new());
        let (mut present, mut reached_total) = (0, 0);
        let mut unreached: BTreeMap<String, usize> = BTreeMap::new();
        for name in names {
            let (manifest, images) = corpus(&name);
            let modules = prepare(&images);
            let mut reached: HashSet<(String, u32)> = HashSet::new();
            let mut compare = |label: String, run: &dyn Fn() -> String| {
                let ordinary = run();
                let (expanded, found) = expanding(run);
                runs += 1;
                roots += found.roots;
                reached.extend(found.reached);
                if ordinary != expanded {
                    failures.push(format!(
                        "{name} {label}: expanded\n  {expanded}\nordinary\n  {ordinary}"
                    ));
                }
                failures.extend(
                    found
                        .mismatches
                        .into_iter()
                        .map(|m| format!("{name} {label}: {m}")),
                );
            };
            for entrypoint in manifest["entrypoints"].as_array().into_iter().flatten() {
                let module = entrypoint["module"].as_str().expect("module");
                let function = entrypoint["function"]
                    .as_str()
                    .expect("function")
                    .to_string();
                let arguments: Vec<NxValue> = entrypoint
                    .get("arguments")
                    .and_then(|arguments| arguments.as_array())
                    .map(|arguments| arguments.iter().map(value).collect())
                    .unwrap_or_default();
                let environment = Environment::root(
                    entrypoint
                        .get("environment")
                        .and_then(|environment| environment.as_object())
                        .into_iter()
                        .flatten()
                        .map(|(name, entry)| (name.clone(), value(entry))),
                );
                let program = link(&modules, module);
                let options = RuntimeOptions {
                    environment,
                    ..RuntimeOptions::default()
                };
                compare(format!("{module}::{function}"), &|| {
                    format!(
                        "{:?}",
                        program.evaluate_function(&function, &arguments, &options)
                    )
                });
            }
            for lifecycle in manifest["lifecycles"].as_array().into_iter().flatten() {
                let module = lifecycle["module"].as_str().expect("module");
                let component = lifecycle["component"]
                    .as_str()
                    .expect("component")
                    .to_string();
                let props: BTreeMap<String, NxValue> = lifecycle
                    .get("props")
                    .and_then(|props| props.as_object())
                    .into_iter()
                    .flatten()
                    .map(|(key, item)| (key.clone(), value(item)))
                    .collect();
                let batches: Vec<Vec<NxValue>> = lifecycle["batches"]
                    .as_array()
                    .expect("batches")
                    .iter()
                    .map(|batch| {
                        batch
                            .as_array()
                            .expect("a batch")
                            .iter()
                            .map(value)
                            .collect()
                    })
                    .collect();
                let program = link(&modules, module);
                compare(format!("{module} <{component}>"), &|| {
                    run_lifecycle(&program, &component, &props, &batches)
                });
            }
            // Which templates the runs reached: a template no run reaches is compared by none.
            for (identity, module) in &modules {
                let image = module.image();
                for index in 0..image.template_count() {
                    present += 1;
                    let root = image
                        .template(index)
                        .and_then(|cells| cells.get(3))
                        .expect("a root");
                    if reached.contains(&(identity.clone(), root)) {
                        reached_total += 1;
                    } else {
                        *unreached.entry(format!("{name}/{identity}")).or_default() += 1;
                    }
                }
            }
        }
        assert!(runs > 0 && roots > 0, "{runs} runs expanded {roots} roots");
        assert!(
            failures.is_empty(),
            "{} disagreements:\n{}",
            failures.len(),
            failures.join("\n")
        );
        println!(
            "{runs} corpus runs expanded {roots} template roots with no disagreement; they reached \
             {reached_total} of the corpus's {present} templates"
        );
        // Most are the library modules' constructions no entrypoint calls (`@nx/color`, for one).
        println!("templates no run reaches, by module:");
        for (module, count) in &unreached {
            println!("  {module}: {count}");
        }
    }

    fn run_lifecycle(
        program: &Program,
        component: &str,
        props: &BTreeMap<String, NxValue>,
        batches: &[Vec<NxValue>],
    ) -> String {
        let options = RuntimeOptions::default();
        let mut log = Vec::new();
        match program.initialize_component(component, props, &ComponentInit::default(), &options) {
            Ok(initialized) => {
                log.push(format!(
                    "{:?} {:?}",
                    initialized.rendered, initialized.state
                ));
                let mut instance = initialized.instance;
                for batch in batches {
                    match program.dispatch_component_actions(&instance, batch, &options) {
                        Ok(dispatched) => {
                            log.push(format!(
                                "{:?} {:?} {:?}",
                                dispatched.rendered, dispatched.effects, dispatched.state
                            ));
                            instance = dispatched.instance;
                        }
                        Err(error) => log.push(format!("{error:?}")),
                    }
                }
            }
            Err(error) => log.push(format!("{error:?}")),
        }
        log.join("\n")
    }

    // --------------------------------------------------------------------------------------------
    // The expander's own scenarios
    // --------------------------------------------------------------------------------------------

    #[test]
    fn one_element_content_item_is_bound_as_itself() {
        let (_, images) = corpus("templates");
        let (json, expanded) = expand_function(&images, "main.nx", "heading", &[]);
        assert!(expanded.mismatches.is_empty(), "{:?}", expanded.mismatches);
        assert_eq!(expanded.roots, 1);
        assert_eq!(json, r#"{"$type":"h1","content":"NX rows"}"#);
    }

    #[test]
    fn one_item_on_a_many_valued_content_field_is_a_list() {
        let (_, images) = corpus("templates");
        let (json, expanded) = expand_function(&images, "main.nx", "one", &[]);
        assert!(expanded.mismatches.is_empty(), "{:?}", expanded.mismatches);
        assert_eq!(expanded.roots, 1);
        assert_eq!(json, r#"{"$type":"Panel","kids":[2]}"#);
    }

    #[test]
    fn empty_content_items_yield_no_item() {
        let (_, images) = corpus("templates");
        let label = [NxValue::from_json_str(r#""t""#).expect("a string")];
        for (function, arguments, expected) in [
            (
                "spliced",
                &label[..],
                r#"{"$type":"i","content":[true,3],"title":"t"}"#,
            ),
            (
                "single",
                &label[..],
                r#"{"$type":"div","content":"x","title":"t"}"#,
            ),
            ("nothing", &label[..], r#"{"$type":"div","title":"t"}"#),
            ("panelSpliced", &[][..], r#"{"$type":"Panel","kids":[1]}"#),
        ] {
            let (json, expanded) = expand_function(&images, "main.nx", function, arguments);
            assert!(
                expanded.mismatches.is_empty(),
                "{function}: {:?}",
                expanded.mismatches
            );
            assert_eq!(json, expected, "{function}");
        }
    }

    #[test]
    fn a_two_module_default_comes_from_the_declaring_module() {
        let (_, images) = corpus("two-module");
        let artifact = artifact(&images["app/main.nx"]);
        let template = template_of(&artifact, "root");
        assert!(
            artifact.templates.as_ref().expect("templates").templates[template]
                .holes
                .iter()
                .any(|hole| hole.kind == DEFAULT && hole.node == NONE),
            "root's Card has a linked default hole"
        );
        let (json, expanded) = expand_function(&images, "app/main.nx", "root", &[]);
        assert!(expanded.mismatches.is_empty(), "{:?}", expanded.mismatches);
        assert!(expanded.roots > 0);
        assert!(json.contains(r#""Theme":"light""#), "{json}");
    }

    // --------------------------------------------------------------------------------------------
    // Seeded faults: sections the reader accepts that do not describe the node table
    // --------------------------------------------------------------------------------------------

    fn artifact(bytes: &[u8]) -> NxIrArtifact {
        NxIrImage::open(bytes).expect("an image").to_artifact()
    }

    /// The index of the template whose holes run in the declaration named `name`.
    fn template_of(artifact: &NxIrArtifact, name: &str) -> usize {
        let declaration = artifact
            .declarations
            .iter()
            .position(|declaration| {
                let name_index = declaration.as_list().and_then(|entry| entry[1].as_int());
                name_index.map(|index| artifact.strings[index as usize].as_str()) == Some(name)
            })
            .expect("the declaration");
        artifact
            .templates
            .as_ref()
            .expect("templates")
            .templates
            .iter()
            .position(|template| template.declaration as usize == declaration)
            .expect("its template")
    }

    /// `images` with `fault` applied to the section of module `identity`. The reader must accept
    /// the result: the fault is one only the expander can find.
    fn seeded(
        images: &BTreeMap<String, Vec<u8>>,
        identity: &str,
        fault: impl FnOnce(&mut NxIrArtifact),
    ) -> BTreeMap<String, Vec<u8>> {
        let mut images = images.clone();
        let mut artifact = artifact(&images[identity]);
        fault(&mut artifact);
        let bytes = write_nx_ir_image(&artifact).expect("an image");
        NxIrImage::open(&bytes).expect("the reader accepts the seeded fault");
        images.insert(identity.to_string(), bytes);
        images
    }

    /// Turns hole `hole` of template `template` into a static entry holding the hole's node.
    fn hole_to_static(artifact: &mut NxIrArtifact, template: usize, hole: usize) {
        let template = &mut artifact.templates.as_mut().expect("templates").templates[template];
        let removed = template.holes.remove(hole);
        let k = removed.tnode as usize;
        let tnode = template.nodes[k];
        let run = tnode.static_start as usize..(tnode.static_start + tnode.static_count) as usize;
        let at = run
            .clone()
            .find(|index| {
                let entry = template.statics[*index];
                (entry.field, entry.position) > (removed.field, removed.position)
            })
            .unwrap_or(run.end);
        template.statics.insert(
            at,
            NxIrStaticEntry {
                field: removed.field,
                position: removed.position,
                node: removed.node,
            },
        );
        template.nodes[k].static_count += 1;
        template.nodes[k].hole_count -= 1;
        let (mut statics, mut holes) = (0, 0);
        for tnode in &mut template.nodes {
            tnode.static_start = statics;
            tnode.hole_start = holes;
            statics += tnode.static_count;
            holes += tnode.hole_count;
        }
    }

    /// Linking `entry` is refused with `nx-ir-templates-link`, naming `entry`, a template and
    /// `declaration`: a fault in what a template assumes of a linked declaration never reaches
    /// the expander.
    fn assert_link_refused(images: &BTreeMap<String, Vec<u8>>, entry: &str, declaration: &str) {
        let modules = prepare(images);
        let error = Program::link(
            &modules[entry],
            |identity| modules.get(identity).cloned(),
            &LinkOptions::default(),
        )
        .expect_err("linking is refused");
        let found = error.diagnostics.iter().any(|diagnostic| {
            diagnostic.code == "nx-ir-templates-link"
                && diagnostic.message.contains(&format!("'{entry}'"))
                && diagnostic.message.contains(&format!("'{declaration}'"))
                && diagnostic.message.contains("template ")
        });
        assert!(found, "{:?}", error.diagnostics);
    }

    fn assert_disagrees(found: &Expanded, needle: &str) {
        assert!(
            found.mismatches.iter().any(|m| m.contains(needle)),
            "expected a disagreement naming {needle:?}, got {:?}",
            found.mismatches
        );
    }

    #[test]
    fn a_static_that_normalization_would_wrap_is_found() {
        let (_, images) = corpus("templates");
        let images = seeded(&images, "main.nx", |artifact| {
            let template = template_of(artifact, "tags");
            // `many=3` at an `int+` field: normalization makes it `[3]`.
            let hole = artifact.templates.as_ref().unwrap().templates[template]
                .holes
                .iter()
                .position(|hole| hole.field == 0)
                .unwrap();
            hole_to_static(artifact, template, hole);
        });
        let (_, found) = expand_function(&images, "main.nx", "tags", &[]);
        assert_disagrees(&found, "expands to");
    }

    /// The `templates` program with each static number of `function`'s template replaced by a new
    /// `float` constant of the decimal written in the source, which is not a `float32`: a section
    /// the reader accepts, since a consumer rounds a number at a `float32` field when it reads it.
    fn unrounded(function: &str) -> BTreeMap<String, Vec<u8>> {
        let (_, images) = corpus("templates");
        seeded(&images, "main.nx", |artifact| {
            let template = template_of(artifact, function);
            let nodes: Vec<u32> = artifact.templates.as_ref().unwrap().templates[template]
                .statics
                .iter()
                .map(|entry| entry.node)
                .collect();
            for node in nodes {
                let constant = artifact.nodes[node as usize].as_list().unwrap()[1]
                    .as_int()
                    .unwrap() as usize;
                let IrItem::Float(rounded) = artifact.constants[constant].as_list().unwrap()[1]
                else {
                    panic!("a float constant");
                };
                // The shortest decimal that rounds to the stored `float32`, as the source wrote it.
                let written: f64 = (rounded as f32).to_string().parse().unwrap();
                artifact.constants.push(IrItem::List(vec![
                    IrItem::Int(nx_ir::kinds::constant::FLOAT),
                    IrItem::Float(written),
                ]));
                let index = (artifact.constants.len() - 1) as i64;
                artifact.nodes[node as usize] = IrItem::ints([nx_ir::kinds::node::NUMBER, index]);
            }
        })
    }

    #[test]
    fn a_float32_static_is_read_rounded() {
        for function in ["swatch", "ramp"] {
            let images = unrounded(function);
            let (_, expected) = corpus("templates");
            let (recorded, _) = expand_function(&expected, "main.nx", function, &[]);
            let (json, found) = expand_function(&images, "main.nx", function, &[]);
            assert!(
                found.mismatches.is_empty(),
                "{function}: {:?}",
                found.mismatches
            );
            assert_eq!(json, recorded, "{function}");
        }
    }

    #[test]
    fn a_float32_static_the_expander_does_not_round_is_found() {
        for function in ["swatch", "ramp"] {
            let images = unrounded(function);
            ROUNDS.with(|rounds| rounds.set(false));
            let (_, found) = expand_function(&images, "main.nx", function, &[]);
            ROUNDS.with(|rounds| rounds.set(true));
            assert_disagrees(&found, "expands to");
        }
    }

    #[test]
    fn an_empty_static_at_an_optional_field_is_found() {
        let (_, images) = corpus("templates");
        let images = seeded(&images, "main.nx", |artifact| {
            let template = template_of(artifact, "tags");
            // `note={}` at an optional field: normalization leaves the field out.
            let hole = artifact.templates.as_ref().unwrap().templates[template]
                .holes
                .iter()
                .position(|hole| hole.field == 1)
                .unwrap();
            hole_to_static(artifact, template, hole);
        });
        let (_, found) = expand_function(&images, "main.nx", "tags", &[]);
        assert_disagrees(&found, "expands to");
    }

    #[test]
    fn a_positioned_empty_static_is_refused_by_the_reader() {
        let (_, images) = corpus("templates");
        let mut artifact = artifact(&images["main.nx"]);
        let template = template_of(&artifact, "panelSpliced");
        let hole = artifact.templates.as_ref().unwrap().templates[template]
            .holes
            .iter()
            .position(|hole| hole.kind == ITEMS)
            .unwrap();
        hole_to_static(&mut artifact, template, hole);
        let bytes = write_nx_ir_image(&artifact).expect("an image");
        let error = NxIrImage::open(&bytes).expect_err("a positioned `{}` static");
        assert!(error.to_string().contains("empty array"), "{error}");
    }

    #[test]
    fn a_wrong_linked_field_reference_is_refused_at_link() {
        let (_, images) = corpus("two-module");
        // `card` writes `Title="hi"` and `Theme={Theme.dark}`, statics at fields 0 and 1 of the
        // linked `Card`. Swap the two fields: the reader cannot resolve a linked field, and the
        // link finds the string at the union-typed field.
        let images = seeded(&images, "app/main.nx", |artifact| {
            let template = template_of(artifact, "card");
            let template = &mut artifact.templates.as_mut().unwrap().templates[template];
            for entry in &mut template.statics {
                entry.field = 1 - entry.field;
            }
            template
                .statics
                .sort_by_key(|entry| (entry.field, entry.position));
        });
        assert_link_refused(&images, "app/main.nx", "Card");
    }

    #[test]
    fn a_hole_outside_a_linked_field_list_is_refused_at_link() {
        let (_, images) = corpus("two-module");
        // `root`'s `Title={nameOf(user())}` is a value hole at field 0 of the linked `Card`, which
        // has two props; field 1 has its default hole, so the hole names field 2.
        let images = seeded(&images, "app/main.nx", |artifact| {
            let template = template_of(artifact, "root");
            let template = &mut artifact.templates.as_mut().unwrap().templates[template];
            let at = template
                .holes
                .iter()
                .position(|hole| hole.kind == VALUE && hole.field == 0)
                .unwrap();
            template.holes[at].field = 2;
        });
        assert_link_refused(&images, "app/main.nx", "Card");
    }

    #[test]
    fn a_missing_linked_default_hole_is_refused_at_link() {
        let (_, images) = corpus("two-module");
        let images = seeded(&images, "app/main.nx", |artifact| {
            let template = template_of(artifact, "root");
            let template = &mut artifact.templates.as_mut().unwrap().templates[template];
            let at = template
                .holes
                .iter()
                .position(|hole| hole.kind == DEFAULT)
                .unwrap();
            let k = template.holes.remove(at).tnode as usize;
            template.nodes[k].hole_count -= 1;
            for later in k + 1..template.nodes.len() {
                template.nodes[later].hole_start -= 1;
            }
        });
        assert_link_refused(&images, "app/main.nx", "Card");
    }

    #[test]
    fn a_wrong_handler_is_found() {
        let (manifest, images) = corpus("two-module");
        // The `<State.Update />` in `Panel`'s `onTapped` handler names the handler it is in.
        let images = seeded(&images, "app/main.nx", |artifact| {
            let template = artifact
                .templates
                .as_mut()
                .unwrap()
                .templates
                .iter_mut()
                .find(|template| template.handler != NONE)
                .expect("a template in a handler");
            template.handler = NONE;
        });
        let lifecycle = &manifest["lifecycles"][0];
        let batches: Vec<Vec<NxValue>> = lifecycle["batches"]
            .as_array()
            .unwrap()
            .iter()
            .map(|batch| batch.as_array().unwrap().iter().map(value).collect())
            .collect();
        let modules = prepare(&images);
        let program = link(&modules, "app/main.nx");
        let (_, found) = expanding(|| run_lifecycle(&program, "Panel", &BTreeMap::new(), &batches));
        assert_disagrees(&found, "but is written in case");
    }
}
