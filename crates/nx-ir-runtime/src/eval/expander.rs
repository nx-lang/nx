//! The template expander, for tests only: proof that the templates section loses nothing.
//!
//! <para>While a test runs with the expander on, every construction that is the root of a
//! template is built from its template instead of from its node: static entries, child template
//! nodes, and value, items and spread holes evaluated by the ordinary evaluator in the same frame;
//! content bound by the ordinary rules; defaults through the ordinary default path, a conditional
//! one only when no spread set the field. Each root is also evaluated the ordinary way, with the
//! expander off, and the two values must be the same, field order included. The expander resolves
//! every field reference against the declaration the program links, so it also checks references
//! into linked modules and the constness of linked union cases, which the reader cannot.</para>
//!
//! <para>Every disagreement is recorded rather than raised, and the corpus test fails on any.</para>

use super::*;
use crate::module::DeclarationKind;
use nx_ir::kinds::template::{DEFAULT, HANDLER_FIELD, ITEMS, SPREAD, VALUE};
use nx_ir::{NxIrTemplate, NxIrTemplates, NONE};
use std::collections::HashMap;
use std::rc::Rc;

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    /// Keyed by the module's address; each entry holds the module, so no other takes its address.
    static TEMPLATES: RefCell<HashMap<usize, Rc<ModuleTemplates>>> = RefCell::new(HashMap::new());
    static MISMATCHES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// How many template roots were expanded, so a test can see that the expander ran.
    static EXPANDED: Cell<usize> = const { Cell::new(0) };
}

/// A module's templates, decoded once.
struct ModuleTemplates {
    _module: Arc<crate::module::ModuleData>,
    templates: NxIrTemplates,
    strings: Vec<String>,
    identity: String,
    by_root: HashMap<u32, usize>,
    in_tnode: HashMap<u32, usize>,
}

pub(crate) fn active() -> bool {
    ACTIVE.with(Cell::get)
}

/// Runs `run` with the expander on, and returns its result, the disagreements it found and how
/// many roots it expanded.
pub(crate) fn expanding<T>(run: impl FnOnce() -> T) -> (T, Vec<String>, usize) {
    ACTIVE.with(|active| active.set(true));
    EXPANDED.with(|expanded| expanded.set(0));
    let result = run();
    ACTIVE.with(|active| active.set(false));
    let mismatches = MISMATCHES.with(|mismatches| std::mem::take(&mut *mismatches.borrow_mut()));
    (result, mismatches, EXPANDED.with(Cell::get))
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
    EXPANDED.with(|expanded| expanded.set(expanded.get() + 1));
    let ordinary = inactive(|| machine.eval_node(cx, frame, index));
    let expanded = Expansion {
        machine,
        cx,
        templates: &templates,
        template,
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
    /// has no such entry, which has been noted.
    fn value(
        &self,
        frame: &mut Frame,
        k: usize,
        field: Option<u32>,
        position: u32,
        expected: u32,
    ) -> Result<Value> {
        let Some(field) = field else {
            self.note(format!("node {expected}'s field could not be resolved"));
            return self.machine.eval(self.cx, frame, expected);
        };
        match self.entry(k, field, position, expected) {
            Some(Entry::Static(node)) => {
                self.check_static(node);
                self.machine.eval(self.cx, frame, node)
            }
            Some(Entry::Child(child)) => self.tnode(frame, child),
            Some(Entry::Hole(node)) => self.machine.eval(self.cx, frame, node),
            None => self.machine.eval(self.cx, frame, expected),
        }
    }

    /// A static `unionCase` must be a constant case, even of a linked union.
    fn check_static(&self, node: u32) {
        if let Ok(Node::UnionCase(construct)) = self.machine.node(self.cx, node) {
            if let Ok((_, _, declaration)) = self.machine.resolve(self.cx, node, &construct.union) {
                if let DeclarationKind::Union(union) = &declaration.kind {
                    let constant = union
                        .cases
                        .iter()
                        .any(|case| case.name == construct.case && case.is_constant);
                    if !constant {
                        self.note(format!(
                            "static node {node} is a union case that is not constant"
                        ));
                    }
                }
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
                    let value = self.value(frame, k, field, NONE, *node)?;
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

    /// The content items, each entry's value placed as a sequence node places an item.
    fn content(
        &self,
        frame: &mut Frame,
        k: usize,
        content: &[u32],
        field: Option<u32>,
        positioned: bool,
    ) -> Result<Vec<Value>> {
        let node = self.template.nodes[k].node;
        let mut items = Vec::with_capacity(content.len());
        for (position, item) in content.iter().enumerate() {
            let position = if positioned { position as u32 } else { NONE };
            let value = self.value(frame, k, field, position, *item)?;
            self.machine.place(self.cx, node, &mut items, value)?;
        }
        Ok(items)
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
                let mut content =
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
                let mut input = self.written(
                    frame,
                    k,
                    &construct.properties,
                    &construct.content,
                    &record.fields,
                    &[],
                    name,
                )?;
                let declared = Cx {
                    module,
                    declaration: declaration_index,
                    depth: cx.depth,
                };
                let fields = if record.update_target.is_some() {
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
                let mut input = self.written(
                    frame,
                    k,
                    &construct.properties,
                    &construct.content,
                    &case.fields,
                    &[],
                    &path,
                )?;
                self.defaults(frame, k, &mut input, &case.fields, module)?;
                let declared = Cx {
                    module,
                    declaration: declaration_index,
                    depth: cx.depth,
                };
                let fields = machine.normalize_fields(
                    declared,
                    &case.fields,
                    &input.0,
                    &mut Vec::new(),
                    &Path::Root(&path),
                    false,
                )?;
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
                let emits: Vec<&str> = component.emits.iter().map(|emit| &*emit.name).collect();
                let resolve = |name: &str| resolve_field(&component.props, &emits, name);
                let (properties, plain) =
                    self.properties(frame, k, &construct.properties, &resolve)?;
                let content_field = component.props.iter().position(|field| field.is_content);
                let positioned = content_field
                    .is_some_and(|field| component.props[field].ty.admits_many())
                    || construct.content.len() > 1;
                let content = self.content(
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
    /// field. Returns the fields the properties and the content set as well.
    #[allow(clippy::too_many_arguments)]
    fn written(
        &self,
        frame: &mut Frame,
        k: usize,
        properties: &crate::module::Properties,
        content: &[u32],
        fields: &[Field],
        emits: &[&str],
        path: &dyn fmt::Display,
    ) -> Result<(Fields, Vec<u32>)> {
        let resolve = |name: &str| resolve_field(fields, emits, name);
        let (mut input, mut plain) = self.properties(frame, k, properties, &resolve)?;
        let content_field = fields.iter().position(|field| field.is_content);
        let positioned =
            content_field.is_some_and(|field| fields[field].ty.admits_many()) || content.len() > 1;
        let items = self.content(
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
        Ok((input, plain))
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

/// A field reference by the runtime's rules: `on<Emit>` for a declared emit is a handler,
/// otherwise the field's position.
fn resolve_field(fields: &[Field], emits: &[&str], name: &str) -> Option<u32> {
    if let Some(emit) = name
        .strip_prefix("on")
        .and_then(|emit| emits.iter().position(|candidate| *candidate == emit))
    {
        return Some(HANDLER_FIELD | emit as u32);
    }
    fields
        .iter()
        .position(|field| *field.name == *name)
        .map(|index| index as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ComponentInit, Environment, LinkOptions, PreparedModule, Program};
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    fn value(json: &serde_json::Value) -> NxValue {
        NxValue::from_json_str(&json.to_string()).expect("a canonical value")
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
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../specs/ir-conformance");
        let mut names: Vec<_> = std::fs::read_dir(&root)
            .expect("the corpus")
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.path().is_dir())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        let (mut runs, mut roots, mut failures) = (0, 0, Vec::new());
        for name in names {
            let dir = root.join(&name);
            let manifest: serde_json::Value = serde_json::from_str(
                &std::fs::read_to_string(dir.join("program.json")).expect("program.json"),
            )
            .expect("program.json");
            let modules: BTreeMap<String, PreparedModule> = manifest["emit"]
                .as_array()
                .expect("emit")
                .iter()
                .map(|identity| {
                    let identity = identity.as_str().expect("identity").to_string();
                    let path = dir
                        .join("expected")
                        .join(format!("{}.nxir", identity.replace('/', "__")));
                    let bytes = std::fs::read(&path).expect("an image");
                    let module = PreparedModule::prepare(bytes).expect("a corpus image prepares");
                    assert!(
                        module.image().has_templates(),
                        "{name}/{identity}: no templates"
                    );
                    (identity, module)
                })
                .collect();
            let link = |entry: &str| {
                Program::link(
                    &modules[entry],
                    |identity| modules.get(identity).cloned(),
                    &LinkOptions::default(),
                )
                .expect("a corpus program links")
            };
            let mut compare = |label: String, run: &dyn Fn() -> String| {
                let ordinary = run();
                let (expanded, mismatches, count) = expanding(run);
                runs += 1;
                roots += count;
                if ordinary != expanded {
                    failures.push(format!(
                        "{name} {label}: expanded\n  {expanded}\nordinary\n  {ordinary}"
                    ));
                }
                failures.extend(
                    mismatches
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
                let program = link(module);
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
                let program = link(module);
                compare(format!("{module} <{component}>"), &|| {
                    let options = RuntimeOptions::default();
                    let mut log = Vec::new();
                    match program.initialize_component(
                        &component,
                        &props,
                        &ComponentInit::default(),
                        &options,
                    ) {
                        Ok(initialized) => {
                            log.push(format!(
                                "{:?} {:?}",
                                initialized.rendered, initialized.state
                            ));
                            let mut instance = initialized.instance;
                            for batch in &batches {
                                match program.dispatch_component_actions(&instance, batch, &options)
                                {
                                    Ok(dispatched) => {
                                        log.push(format!(
                                            "{:?} {:?} {:?}",
                                            dispatched.rendered,
                                            dispatched.effects,
                                            dispatched.state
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
                });
            }
        }
        assert!(runs > 0 && roots > 0, "{runs} runs expanded {roots} roots");
        assert!(
            failures.is_empty(),
            "{} disagreements:\n{}",
            failures.len(),
            failures.join("\n")
        );
        println!("{runs} corpus runs expanded {roots} template roots with no disagreement");
    }
}
