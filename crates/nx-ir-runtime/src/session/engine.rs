//! The template engine's build path: fragments, template instances, component instances and the
//! ops of a first batch.
//!
//! <para>The engine runs the evaluator with itself attached. A construction that is the root of
//! a stream template, or of an authored component, then yields a [`Fragment`] and evaluates
//! nothing. Placing a fragment instantiates its template: each stream node's construction is
//! evaluated one level deep, in the frame the fragment captured and the environment of the
//! place, and each hole's value is read from the result and placed in turn. An authored component
//! is replaced by what its body places. What is placed is written as symbolic ops, children
//! before parents, which [`encode`](super::encode) turns into a batch.</para>
//!
//! <para>This is the build only. Nothing here records what a hole read or keeps a scope after the
//! call: the tracked tree, and the flush that updates it, are built on these instantiation
//! rules.</para>

use super::encode::{SOp, Sv};
use super::meter::{Meter as _, Metering, Site, SiteKind};
use super::options::{SessionOptions, MAX_INSTANCE_DEPTH, MAX_LIVE_NODES};
use crate::environment::ENV_FIELD;
use crate::error::{fail, fail_limit, Limit, NxIrRuntimeError, Result};
use crate::eval::{bind, Caller, Cx, Frame, Machine};
use crate::module::{ComponentDecl, DeclarationKind, Node};
use crate::normalize::{Labeled, Path};
use crate::program::ProgramData;
use crate::value::{fields_from_host, get_field, Fields, Fragment, Record, Value};
use nx_ir::kinds::template::{DEFAULT, ITEMS, SPREAD, VALUE};
use nx_ir::{NxIrArtifact, NxIrTemplate, NONE};
use nx_value::NxValue;
use nx_value_stream::schema::Declared;
use nx_value_stream::templates::{derive, Derivation, Derived, HoleSource, StreamTemplate};
use nx_value_stream::wire::{float_bits, hole_kind, namespace, type_kind};
use nx_value_stream::{Schema, TypeKey};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

/// The code of a failure in a templates section, or in what the engine made of one.
const TEMPLATES: &str = "nx-ir-templates";
const MAX_COMPONENT_DEPTH: &str = "maxComponentDepth";

/// A derivation by the module, the template, the template node at its root and the namespace
/// context it was derived in.
pub(crate) type Key = (u32, u32, u32, u32);

/// What the engine does with a node when the evaluator reaches it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    /// Ordinary evaluation.
    Plain,
    /// A construction that yields a fragment: a node of this template.
    Lazy { template: u32, tnode: u32 },
    /// The expression of a value or items hole on a stream node: one hole run at the hole's site.
    Hole { template: u32, hole: u32 },
    /// A nested block position: one hole run at the node's own site.
    Block,
}

/// What the engine reads of a program whatever it renders: its modules as the stream derivation
/// reads them, its schema, and the class of every node.
#[derive(Debug)]
pub(crate) struct Statics {
    artifacts: Vec<NxIrArtifact>,
    schema: Schema,
    classes: Vec<Vec<Class>>,
    /// Every template of the program derived in the HTML namespace, which every call shares. A
    /// call derives for itself only the templates it meets in another namespace.
    streams: HashMap<Key, Arc<Stream>>,
}

fn template_error(module: &str, message: impl std::fmt::Display) -> NxIrRuntimeError {
    NxIrRuntimeError::new(TEMPLATES, format!("Module '{module}': {message}"))
}

impl Statics {
    /// Builds the statics of a program, refusing one with an image that has no templates section.
    pub(crate) fn build(program: &ProgramData) -> Result<Statics> {
        let mut artifacts = Vec::with_capacity(program.modules.len());
        for linked in &program.modules {
            let image = linked.module.image();
            if !image.has_templates() {
                return fail(
                    TEMPLATES,
                    format!(
                        "Module '{}' has no templates section, so the program cannot be rendered by the template engine.",
                        linked.module.identity
                    ),
                );
            }
            artifacts.push(image.to_artifact());
        }
        let refs: Vec<&NxIrArtifact> = artifacts.iter().collect();
        let mut schema = Schema::from_modules(&refs)
            .map_err(|error| NxIrRuntimeError::new(TEMPLATES, error.0))?;
        let mut classes = Vec::with_capacity(artifacts.len());
        let mut streams = HashMap::new();
        for (module, (linked, artifact)) in program.modules.iter().zip(&artifacts).enumerate() {
            let identity = &linked.module.identity;
            let mut table = vec![Class::Plain; linked.module.node_count()];
            let templates = artifact
                .templates
                .as_ref()
                .map(|section| section.templates.as_slice())
                .unwrap_or_default();
            // Every lazy node first: a hole whose expression is itself a template's root is that
            // root.
            let mut holes = Vec::new();
            for (index, template) in templates.iter().enumerate() {
                let derived = derive(&mut schema, artifact, template, namespace::HTML)
                    .map_err(|error| template_error(identity, error.0))?;
                classify(&derived, 0, index as u32, template, &mut table, &mut holes);
                let at = (module as u32, index as u32, namespace::HTML);
                register(&mut streams, &schema, at, template, derived, 0).ok_or_else(|| {
                    template_error(identity, "a derived template names a node out of range")
                })?;
            }
            for (node, class) in holes {
                set_class(&mut table, node, class);
                if matches!(class, Class::Hole { .. }) {
                    blocks(&linked.module, node, &mut table);
                }
            }
            classes.push(table);
        }
        Ok(Statics {
            artifacts,
            schema,
            classes,
            streams,
        })
    }

    /// The program's schema, before any render adds an element type to its own copy.
    #[cfg(test)]
    pub(crate) fn schema(&self) -> &Schema {
        &self.schema
    }

    fn class(&self, module: u32, node: u32) -> Class {
        self.classes
            .get(module as usize)
            .and_then(|table| table.get(node as usize))
            .copied()
            .unwrap_or(Class::Plain)
    }

    fn template(&self, module: u32, template: u32) -> Option<(&NxIrArtifact, &NxIrTemplate)> {
        let artifact = self.artifacts.get(module as usize)?;
        let template = artifact
            .templates
            .as_ref()?
            .templates
            .get(template as usize)?;
        Some((artifact, template))
    }
}

fn set_class(table: &mut [Class], node: u32, class: Class) {
    if let Some(entry) = table.get_mut(node as usize) {
        if *entry == Class::Plain {
            *entry = class;
        }
    }
}

fn node_of(template: &NxIrTemplate, tnode: usize) -> Option<u32> {
    template.nodes.get(tnode).map(|tnode| tnode.node)
}

/// Marks the lazy nodes of one derivation, and collects the classes of its holes' expressions.
fn classify(
    derived: &Derived,
    root: usize,
    index: u32,
    template: &NxIrTemplate,
    table: &mut [Class],
    holes: &mut Vec<(u32, Class)>,
) {
    let lazy = |table: &mut [Class], tnode: usize| {
        if let Some(node) = node_of(template, tnode) {
            set_class(
                table,
                node,
                Class::Lazy {
                    template: index,
                    tnode: tnode as u32,
                },
            );
        }
    };
    match &derived.root {
        Derivation::Template(stream) => {
            lazy(table, root);
            for tnode in &stream.tnodes {
                lazy(table, tnode.ir_tnode);
            }
            for hole in &stream.holes {
                classify_source(&hole.source, index, template, table, holes);
            }
        }
        Derivation::ComponentBody { .. } => lazy(table, root),
        Derivation::Inline => {}
    }
    for (tnode, content) in &derived.content {
        classify(content, *tnode, index, template, table, holes);
    }
}

fn classify_source(
    source: &HoleSource,
    index: u32,
    template: &NxIrTemplate,
    table: &mut [Class],
    holes: &mut Vec<(u32, Class)>,
) {
    match source {
        HoleSource::Hole { hole, .. } => {
            if let Some(found) = template.holes.get(*hole) {
                if (found.kind == VALUE || found.kind == ITEMS) && found.node != NONE {
                    holes.push((
                        found.node,
                        Class::Hole {
                            template: index,
                            hole: *hole as u32,
                        },
                    ));
                }
            }
        }
        HoleSource::Merged(sources) => {
            for source in sources {
                classify_source(source, index, template, table, holes);
            }
        }
        HoleSource::Component { tnode } => {
            if let Some(node) = node_of(template, *tnode) {
                set_class(
                    table,
                    node,
                    Class::Lazy {
                        template: index,
                        tnode: *tnode as u32,
                    },
                );
            }
        }
        HoleSource::InlineRecord { tnode } => {
            if let Some(node) = node_of(template, *tnode) {
                holes.push((node, Class::Block));
            }
        }
        HoleSource::SpreadField { .. } | HoleSource::Static { .. } => {}
    }
}

/// Marks the block positions nested in a hole's expression: the branches of an `if`, the body of
/// a loop or a provide, and the elements of a sequence, as deep as they nest.
fn blocks(module: &crate::module::ModuleData, node: u32, table: &mut [Class]) {
    let mut stack = vec![node];
    while let Some(index) = stack.pop() {
        let mut nested = Vec::new();
        match module.node(index) {
            Ok(Node::If {
                then, otherwise, ..
            }) => {
                nested.push(*then);
                nested.extend(*otherwise);
            }
            Ok(Node::IfIs {
                arms, otherwise, ..
            }) => {
                nested.extend(arms.iter().map(|arm| arm.body));
                nested.extend(*otherwise);
            }
            Ok(Node::For(node)) => nested.push(node.body),
            Ok(Node::Array(elements)) => nested.extend(elements.iter().copied()),
            Ok(Node::EnvProvide { body, .. }) => nested.push(*body),
            _ => {}
        }
        for child in nested {
            // Deferred markup is no computation of its own: it is evaluated inside the one that
            // reaches it, as the construction it wraps was, and costs its capture alone.
            if matches!(module.node(child), Ok(Node::EnvContent(_))) {
                continue;
            }
            set_class(table, child, Class::Block);
            stack.push(child);
        }
    }
}

/// One entry of a content list as a template lays it out: one item, or the items of a hole.
#[derive(Debug, Clone, Copy)]
enum Entry {
    One,
    /// The items the hole whose expression is this node gave.
    Hole(u32),
}

/// A content list's positions and, beside each, its entry.
type Layout = (Vec<u32>, Arc<[Entry]>);

/// The slots each lazy node reads, by module and node.
type Captures = HashMap<(u32, u32), Arc<[u32]>>;

/// What the engine reads of one stream hole when it fills it.
#[derive(Debug)]
struct HoleInfo {
    name: Arc<str>,
    hint: Declared,
    /// Whether the field is an element's content, whose value is always a list.
    wraps: bool,
    /// For an items hole, the entries of its content list and which of them it is.
    layout: Option<(Arc<[Entry]>, usize)>,
}

/// A stream template with what the engine needs to instantiate it.
#[derive(Debug)]
pub(crate) struct StreamInfo {
    pub(crate) template: StreamTemplate,
    /// Each stream node's construction node.
    nodes: Vec<u32>,
    /// The namespace context each stream node gives the content placed in it.
    child_ns: Vec<u32>,
    /// The spread and default holes of each stream node, charged when the node is evaluated.
    upfront: Vec<Vec<u32>>,
    holes: Vec<HoleInfo>,
    addressable: u32,
}

/// What a lazy node derives to.
#[derive(Debug)]
pub(crate) enum Stream {
    Template(StreamInfo),
    /// An authored component: its body's output goes in its place.
    Component,
}

impl StreamInfo {
    fn new(schema: &Schema, ir: &NxIrTemplate, template: StreamTemplate) -> Option<StreamInfo> {
        let mut nodes = Vec::with_capacity(template.tnodes.len());
        let mut child_ns: Vec<u32> = Vec::with_capacity(template.tnodes.len());
        let mut upfront = Vec::with_capacity(template.tnodes.len());
        let mut addressable: u32 = 0;
        for tnode in &template.tnodes {
            let ir_tnode = ir.nodes.get(tnode.ir_tnode)?;
            nodes.push(ir_tnode.node);
            let ty = schema.get(tnode.ty);
            let around = match tnode.parent {
                Some(parent) => *child_ns.get(parent as usize)?,
                None => template.ns,
            };
            child_ns.push(if ty.kind != type_kind::ELEMENT {
                around
            } else if ty.ns == namespace::SVG && ty.name == "foreignObject" {
                namespace::HTML
            } else {
                ty.ns
            });
            let start = ir_tnode.hole_start as usize;
            let end = start.saturating_add(ir_tnode.hole_count as usize);
            upfront.push(
                (start..end)
                    .filter(|hole| {
                        ir.holes
                            .get(*hole)
                            .is_some_and(|hole| hole.kind == SPREAD || hole.kind == DEFAULT)
                    })
                    .map(|hole| hole as u32)
                    .collect(),
            );
            if tnode.addressable {
                addressable = addressable.saturating_add(1);
            }
        }
        // The entries of each content list, by stream node and field, in position order.
        let mut lists: BTreeMap<(u32, u32), Vec<(u32, Entry)>> = BTreeMap::new();
        for (index, tnode) in template.tnodes.iter().enumerate() {
            for (field, position, _) in &tnode.statics {
                if let Some(position) = position {
                    lists
                        .entry((index as u32, *field))
                        .or_default()
                        .push((*position, Entry::One));
                }
            }
            if let (Some(parent), Some(field), Some(position)) =
                (tnode.parent, tnode.field, tnode.position)
            {
                lists
                    .entry((parent, field))
                    .or_default()
                    .push((position, Entry::One));
            }
        }
        for hole in &template.holes {
            if let Some(position) = hole.position {
                let entry = match &hole.source {
                    HoleSource::Hole { hole, .. } => Entry::Hole(ir.holes.get(*hole)?.node),
                    _ => Entry::One,
                };
                lists
                    .entry((hole.tnode, hole.field))
                    .or_default()
                    .push((position, entry));
            }
        }
        let lists: BTreeMap<(u32, u32), Layout> = lists
            .into_iter()
            .map(|(key, mut entries)| {
                entries.sort_by_key(|(position, _)| *position);
                let positions = entries.iter().map(|(position, _)| *position).collect();
                let entries: Arc<[Entry]> = entries.into_iter().map(|(_, entry)| entry).collect();
                (key, (positions, entries))
            })
            .collect();
        let mut holes = Vec::with_capacity(template.holes.len());
        for hole in &template.holes {
            let ty = schema.get(template.tnodes.get(hole.tnode as usize)?.ty);
            let field = ty.fields.get(hole.field as usize)?;
            let layout = match hole.position {
                Some(position) if hole.kind == hole_kind::ITEMS => {
                    let (positions, entries) = lists.get(&(hole.tnode, hole.field))?;
                    let at = positions.iter().position(|found| *found == position)?;
                    Some((Arc::clone(entries), at))
                }
                _ => None,
            };
            holes.push(HoleInfo {
                name: Arc::from(field.name.as_str()),
                hint: field.declared,
                wraps: ty.kind == type_kind::ELEMENT && field.content,
                layout,
            });
        }
        Some(StreamInfo {
            template,
            nodes,
            child_ns,
            upfront,
            holes,
            addressable,
        })
    }
}

/// A declared type's fields as the data encoder reads them: built once for the type.
#[derive(Debug)]
struct TypeTable {
    names: Vec<Arc<str>>,
    declared: Vec<Declared>,
    is_node: bool,
}

impl TypeTable {
    fn index(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|found| &**found == name)
    }
}

/// What a build wrote.
#[derive(Debug, Default)]
struct Output {
    ops: Vec<SOp>,
    next_node: u32,
    live: u64,
}

/// What a build made: the ops of the first batch and the schema they are typed against.
pub(crate) struct Built {
    pub(crate) ops: Vec<SOp>,
    pub(crate) schema: Schema,
    pub(crate) next_node: u32,
    pub(crate) live: u64,
    pub(crate) fuel: u64,
    #[cfg(feature = "metered")]
    pub(crate) counts: Vec<(Site, super::meter::Event, u64)>,
}

/// One build of a root.
pub(crate) struct Engine<'p> {
    program: &'p ProgramData,
    statics: &'p Statics,
    options: &'p SessionOptions,
    metering: Metering,
    schema: RefCell<Schema>,
    /// The derivations made so far, and the templates and namespaces they were made for.
    streams: RefCell<HashMap<Key, Arc<Stream>>>,
    derived: RefCell<HashSet<(u32, u32, u32)>>,
    tables: RefCell<HashMap<TypeKey, Rc<TypeTable>>>,
    /// The slots each lazy node reads, in ascending order.
    captures: RefCell<Captures>,
    /// How many forcings are under way: a forced construction is evaluated as ordinary
    /// evaluation evaluates it, at every depth.
    forcing: Cell<u32>,
    /// The namespace context of the instantiation whose nodes are being evaluated.
    key_ns: Cell<u32>,
    /// For each stream node being evaluated, the items each of its holes' expressions gave.
    counts: RefCell<Vec<Vec<(u32, usize)>>>,
    /// The environment of the component instance whose output is being placed: its `$env`
    /// entries, outermost first.
    place: RefCell<Value>,
    /// The environment of the computation running, as `$env` entries, outermost first, and how
    /// many entries of what a handler would capture now were captured before it started. A
    /// fragment that is data takes its environment from the two.
    scope: RefCell<(Value, usize)>,
    /// The body of the root entrypoint, when it is a function: its module and node.
    root_body: Cell<Option<(u32, u32)>>,
    instance_depth: Cell<u32>,
    component_depth: Cell<u32>,
    out: RefCell<Output>,
    /// The handlers the build placed, in the order it placed them.
    #[cfg(test)]
    pub(crate) handlers: RefCell<Vec<Arc<crate::value::Handler>>>,
}

fn internal<T>(message: impl Into<String>) -> Result<T> {
    fail(TEMPLATES, message)
}

impl<'p> Engine<'p> {
    pub(crate) fn new(
        program: &'p ProgramData,
        options: &'p SessionOptions,
        next_node: u32,
    ) -> Result<Engine<'p>> {
        let statics = match program.statics.get_or_init(|| Statics::build(program)) {
            Ok(statics) => statics,
            Err(error) => return Err(error.clone()),
        };
        Ok(Engine {
            program,
            statics,
            options,
            metering: Metering::new(options.max_fuel, Site::new(0, SiteKind::Value, 0)),
            schema: RefCell::new(statics.schema.clone()),
            streams: RefCell::new(HashMap::new()),
            derived: RefCell::new(HashSet::new()),
            tables: RefCell::new(HashMap::new()),
            captures: RefCell::new(HashMap::new()),
            forcing: Cell::new(0),
            key_ns: Cell::new(namespace::HTML),
            counts: RefCell::new(Vec::new()),
            place: RefCell::new(Value::empty()),
            scope: RefCell::new((Value::empty(), 0)),
            root_body: Cell::new(None),
            instance_depth: Cell::new(0),
            component_depth: Cell::new(0),
            out: RefCell::new(Output {
                next_node,
                ..Output::default()
            }),
            #[cfg(test)]
            handlers: RefCell::new(Vec::new()),
        })
    }

    pub(crate) fn metering(&self) -> &Metering {
        &self.metering
    }

    /// What the build wrote, once the root has been placed.
    pub(crate) fn finish(self) -> Built {
        let out = self.out.into_inner();
        Built {
            ops: out.ops,
            schema: self.schema.into_inner(),
            next_node: out.next_node,
            live: out.live,
            fuel: self.metering.spent(),
            #[cfg(feature = "metered")]
            counts: self.metering.take_counts(),
        }
    }

    // ------------------------------------------------------------------- the evaluator's side

    /// What the engine makes of a node the evaluator reached, or `None` for ordinary evaluation.
    #[inline]
    pub(crate) fn intercept(
        &self,
        machine: &Machine<'p>,
        cx: Cx,
        frame: &mut Frame,
        index: u32,
    ) -> Option<Result<Value>> {
        if self.forcing.get() > 0 {
            return None;
        }
        match self.statics.class(cx.module, index) {
            Class::Plain => None,
            Class::Lazy { template, tnode } => {
                Some(self.fragment(machine, cx, frame, index, template, tnode))
            }
            Class::Hole { template, hole } => {
                let site = Site::hole(cx.module, template, hole);
                let result = self.charged(machine, cx, frame, index, site);
                if let Ok(value) = &result {
                    let items = match value {
                        Value::Seq(items) => items.len(),
                        _ => 1,
                    };
                    if let Some(counts) = self.counts.borrow_mut().last_mut() {
                        counts.push((index, items));
                    }
                }
                Some(result)
            }
            Class::Block => {
                let site = Site::new(cx.module, SiteKind::Node, index);
                Some(self.charged(machine, cx, frame, index, site))
            }
        }
    }

    /// Whether an `envProvide` node is a provide scope: one at a block position (a hole's
    /// expression, or a branch, loop body, sequence element or provide body nested in one), or the
    /// body of a component or of the root entrypoint. Any other is evaluated inside its
    /// computation as ordinary evaluation evaluates it, and so is every node of a forced
    /// fragment.
    pub(crate) fn provide_scope(&self, cx: Cx, node: u32) -> bool {
        if self.forcing.get() > 0 {
            return false;
        }
        if matches!(
            self.statics.class(cx.module, node),
            Class::Hole { .. } | Class::Block
        ) {
            return true;
        }
        // The root's own invocation only: a call of the root function from inside a hole is part
        // of that hole's computation.
        if cx.depth == 0 && self.root_body.get() == Some((cx.module, node)) {
            return true;
        }
        let declaration = self
            .program
            .linked(cx.module)
            .and_then(|linked| linked.module.declaration(cx.declaration));
        matches!(
            declaration.map(|declaration| &declaration.kind),
            Some(DeclarationKind::Component(component)) if component.body == Some(node)
        )
    }

    /// One hole run at `site`, which is the site of the loop iterations the node runs.
    fn charged(
        &self,
        machine: &Machine<'p>,
        cx: Cx,
        frame: &mut Frame,
        index: u32,
        site: Site,
    ) -> Result<Value> {
        machine.metered(cx, Some(index), |meter| meter.hole_run(site))?;
        let outer = self.metering.enter(site);
        let result = machine.eval_plain(cx, frame, index);
        self.metering.enter(outer);
        result
    }

    /// The fragment a lazy node yields: what it constructs, the slots its nodes read as they
    /// stand, and the overrides written around it. A fragment that is data, a record or a union
    /// case, also takes the whole environment it is made in.
    fn fragment(
        &self,
        machine: &Machine<'p>,
        cx: Cx,
        frame: &Frame,
        index: u32,
        template: u32,
        tnode: u32,
    ) -> Result<Value> {
        let (type_name, is_data): (Arc<str>, bool) = match machine.node(cx, index)? {
            Node::Element(element) => (Arc::clone(&element.tag), false),
            Node::Component(construct) => (Arc::clone(&construct.target.name), false),
            Node::Record(construct) => (Arc::clone(&construct.target.name), true),
            Node::UnionCase(construct) => (
                Arc::from(format!("{}.{}", construct.union.name, construct.case)),
                true,
            ),
            _ => return internal("A template node is not a construction."),
        };
        let around = machine.captured_overrides();
        let environment = if is_data {
            self.made_in(&around)
        } else {
            Value::empty()
        };
        let slots = self.slots(machine, cx.module, index);
        let mut captured: Frame = Vec::new();
        for slot in slots.iter() {
            let slot = *slot as usize;
            if let Some(Some(value)) = frame.get(slot) {
                bind(&mut captured, slot, value.clone())?;
            }
        }
        Ok(Value::Fragment(Arc::new(Fragment {
            module: cx.module,
            declaration: cx.declaration,
            depth: cx.depth,
            node: index,
            template,
            tnode,
            type_name,
            frame: captured,
            around,
            environment,
            stamps: Vec::new(),
            ns: (tnode != 0).then(|| self.key_ns.get()),
            deferred: None,
        })))
    }

    /// The whole environment of the evaluation, as `$env` entries: the running computation's,
    /// then the provides it is evaluating, which are the entries of `around` it did not start
    /// with.
    fn made_in(&self, around: &Value) -> Value {
        let scope = self.scope.borrow();
        let inner: &[Value] = match around {
            Value::Seq(items) => items.get(scope.1..).unwrap_or_default(),
            _ => &[],
        };
        if inner.is_empty() {
            return scope.0.clone();
        }
        let mut entries: Vec<Value> = match &scope.0 {
            Value::Seq(items) => items.to_vec(),
            _ => Vec::new(),
        };
        entries.extend(inner.iter().cloned());
        Value::seq(entries)
    }

    /// Runs `work` as a computation whose environment is `environment` and no other, with
    /// `around` as what a handler it makes captures before the provides it evaluates itself.
    fn run_in<T>(
        &self,
        machine: &Machine<'p>,
        cx: Cx,
        node: u32,
        environment: &Value,
        around: &Value,
        work: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        let captured = match around {
            Value::Seq(items) => items.len(),
            _ => 0,
        };
        let outer = self.scope.replace((environment.clone(), captured));
        let result = machine.in_environment(cx, node, environment, around, work);
        self.scope.replace(outer);
        result
    }

    /// The environment of a position in the output being placed: the placing instance's, then
    /// `stamps`, the provide scopes around the position.
    fn environment_at(&self, stamps: &[Value]) -> Value {
        let place = self.place.borrow();
        if stamps.is_empty() {
            return place.clone();
        }
        let mut entries: Vec<Value> = match &*place {
            Value::Seq(items) => items.to_vec(),
            _ => Vec::new(),
        };
        entries.extend(stamps.iter().cloned());
        Value::seq(entries)
    }

    /// The environment a fragment's holes run in: its place's for markup, and the one it was made
    /// in for data.
    fn environment_of(&self, machine: &Machine<'p>, fragment: &Fragment) -> Result<Value> {
        let is_data = matches!(
            machine.node(fragment_cx(fragment), fragment.node)?,
            Node::Record(_) | Node::UnionCase(_)
        );
        Ok(if is_data {
            fragment.environment.clone()
        } else {
            self.environment_at(&fragment.stamps)
        })
    }

    /// An `envContent` node: one hole run at the node's own site, and then its body, which is the
    /// root of a template of its own and so yields a fragment. Inside a forced fragment it is
    /// what ordinary evaluation makes of it, a markup formula, and no event.
    pub(crate) fn content(
        &self,
        machine: &Machine<'p>,
        cx: Cx,
        frame: &mut Frame,
        node: u32,
        body: u32,
    ) -> Result<Value> {
        if self.forcing.get() > 0 {
            return machine.capture_content(cx, frame, node, body);
        }
        let site = Site::new(cx.module, SiteKind::Node, node);
        machine.metered(cx, Some(node), |meter| meter.hole_run(site))?;
        let mut value = machine.eval(cx, frame, body)?;
        // The fragment stands for the formula ordinary evaluation captures here.
        if let Value::Fragment(fragment) = &mut value {
            Arc::make_mut(fragment).deferred = Some(node);
        }
        Ok(value)
    }

    /// Runs `work` with every construction it evaluates evaluated as ordinary evaluation
    /// evaluates it.
    pub(crate) fn forcing<T>(&self, work: impl FnOnce() -> Result<T>) -> Result<T> {
        self.forcing.set(self.forcing.get().saturating_add(1));
        let result = work();
        self.forcing.set(self.forcing.get().saturating_sub(1));
        result
    }

    fn slots(&self, machine: &Machine<'p>, module: u32, node: u32) -> Arc<[u32]> {
        if let Some(slots) = self.captures.borrow().get(&(module, node)) {
            return Arc::clone(slots);
        }
        let mut slots: Vec<u32> = machine
            .slots_read(module, node)
            .into_iter()
            .map(|(slot, _)| slot)
            .collect();
        slots.sort_unstable();
        slots.dedup();
        let slots: Arc<[u32]> = Arc::from(slots);
        self.captures
            .borrow_mut()
            .insert((module, node), Arc::clone(&slots));
        slots
    }

    /// A fragment evaluated as ordinary evaluation evaluates its construction. Markup is
    /// evaluated in the environment of the operation that forces it, with the overrides stamped
    /// on it since inside, as a markup formula is run; data is evaluated in the environment it
    /// was made in. Either way the stamps go on the result, and a handler made on the way
    /// captures the overrides the fragment was made under. Any other value is itself.
    pub(crate) fn forced(&self, machine: &Machine<'p>, value: Value) -> Result<Value> {
        let Value::Fragment(fragment) = value else {
            return Ok(value);
        };
        let cx = fragment_cx(&fragment);
        let mut frame = fragment.frame.clone();
        let is_data = matches!(
            machine.node(cx, fragment.node)?,
            Node::Record(_) | Node::UnionCase(_)
        );
        let result = self.forcing(|| {
            if is_data {
                machine.in_environment(
                    cx,
                    fragment.node,
                    &fragment.environment,
                    &fragment.around,
                    || machine.eval_plain(cx, &mut frame, fragment.node),
                )
            } else {
                let around: Arc<[Value]> = match &fragment.around {
                    Value::Seq(items) => Arc::clone(items),
                    _ => Arc::from(Vec::new()),
                };
                machine.with_run_environment(cx, fragment.node, &fragment.stamps, around, || {
                    machine.eval_plain(cx, &mut frame, fragment.node)
                })
            }
        });
        machine.stamp(cx, fragment.node, result?, &fragment.stamps)
    }

    // ---------------------------------------------------------------------------- derivations

    /// What the node `(template, tnode)` of `module` derives to in the namespace context `ns`.
    fn stream(&self, module: u32, template: u32, tnode: u32, ns: u32) -> Result<Arc<Stream>> {
        let key = (module, template, tnode, ns);
        if let Some(stream) = self.statics.streams.get(&key) {
            return Ok(Arc::clone(stream));
        }
        if let Some(stream) = self.streams.borrow().get(&key) {
            return Ok(Arc::clone(stream));
        }
        if ns != namespace::HTML && self.derived.borrow_mut().insert((module, template, ns)) {
            let identity = self.program.identity(module);
            let Some((artifact, ir)) = self.statics.template(module, template) else {
                return Err(template_error(&identity, "a fragment names no template"));
            };
            let derived = derive(&mut self.schema.borrow_mut(), artifact, ir, ns)
                .map_err(|error| template_error(&identity, error.0))?;
            register(
                &mut self.streams.borrow_mut(),
                &self.schema.borrow(),
                (module, template, ns),
                ir,
                derived,
                0,
            )
            .ok_or_else(|| {
                template_error(&identity, "a derived template names a node out of range")
            })?;
        }
        match self.streams.borrow().get(&key) {
            Some(stream) => Ok(Arc::clone(stream)),
            None => internal("A fragment was placed whose node derives to no stream template."),
        }
    }

    // ------------------------------------------------------------------------------- placing

    fn alive(&self, nodes: u64) -> Result<()> {
        let mut out = self.out.borrow_mut();
        out.live = out.live.saturating_add(nodes);
        if out.live > self.options.max_live_nodes {
            return fail_limit(
                Limit {
                    name: MAX_LIVE_NODES,
                    value: Some(self.options.max_live_nodes),
                },
                format!(
                    "The output holds more than the {} live nodes {MAX_LIVE_NODES} allows.",
                    self.options.max_live_nodes
                ),
            );
        }
        Ok(())
    }

    /// Takes a run of `count` node ids.
    fn ids(&self, count: u32) -> Result<u32> {
        let mut out = self.out.borrow_mut();
        let base = out.next_node;
        match base.checked_add(count) {
            Some(next) if next < NONE => {
                out.next_node = next;
                Ok(base)
            }
            _ => internal("The session ran out of node ids."),
        }
    }

    fn create(
        &self,
        ty: Option<TypeKey>,
        fields: Vec<(u32, Sv)>,
        named: Vec<(Arc<str>, Sv)>,
    ) -> Result<Sv> {
        self.alive(1)?;
        let node = self.ids(1)?;
        self.out.borrow_mut().ops.push(SOp::Create {
            node,
            ty,
            fields,
            named,
        });
        Ok(Sv::Node(node))
    }

    /// The value placed in a field, in a hole or at the root, with every fragment it holds
    /// instantiated and every authored component's descriptor replaced by its body's output.
    pub(crate) fn place(
        &self,
        machine: &Machine<'p>,
        value: &Value,
        hint: Declared,
        ns: u32,
    ) -> Result<Sv> {
        if !machine.stack.within() {
            return machine.stack.value_too_deep();
        }
        Ok(match value {
            Value::Bool(value) => Sv::Bool(*value),
            Value::Int(value) => Sv::Int(*value),
            Value::Float(value) => Sv::Float(float_bits(*value)),
            Value::Str(text) => match self.schema.borrow().resolve_case(text, hint) {
                Some((union, index)) => Sv::Case(union, index),
                None => Sv::Str(Arc::clone(text)),
            },
            Value::Case(case) => match self.schema.borrow().resolve_case(&case.case, hint) {
                Some((union, index)) => Sv::Case(union, index),
                None => Sv::Str(Arc::clone(&case.case)),
            },
            Value::Seq(items) => {
                let mut placed = Vec::with_capacity(items.len());
                for item in items.iter() {
                    self.place_items(machine, item, hint, ns, &mut placed)?;
                }
                if placed.is_empty() {
                    Sv::Empty
                } else {
                    Sv::List(placed)
                }
            }
            Value::Function(function) => Sv::Function {
                module: Arc::clone(&function.module),
                name: Arc::clone(&function.name),
            },
            Value::Handler(handler) => {
                #[cfg(test)]
                self.handlers.borrow_mut().push(Arc::clone(handler));
                let action = self
                    .schema
                    .borrow()
                    .resolve_type(&handler.action_name, Declared::Any);
                match action {
                    Some(action) => Sv::Handler { action },
                    None => {
                        return internal(format!(
                            "A handler accepts '{}', which the schema does not hold.",
                            handler.action_name
                        ))
                    }
                }
            }
            Value::Fragment(fragment) => self.instantiate(machine, fragment, ns)?,
            Value::Record(record) => {
                let name = record.type_name();
                let authored = name.is_some_and(|name| self.program.is_component_name(name));
                if name == Some(crate::content::CONTENT_TYPE) {
                    self.formula(machine, record, hint, ns)?
                } else if authored {
                    self.descriptor(machine, record, &[], ns, false)?
                } else {
                    self.data(machine, record, hint, ns)?
                }
            }
        })
    }

    /// Appends the items `value` places in a list: none for the empty value, each item of a
    /// list, and any other value itself.
    fn place_items(
        &self,
        machine: &Machine<'p>,
        value: &Value,
        hint: Declared,
        ns: u32,
        out: &mut Vec<Sv>,
    ) -> Result<()> {
        match self.place(machine, value, hint, ns)? {
            Sv::Empty => {}
            Sv::List(items) => out.extend(items),
            other => out.push(other),
        }
        Ok(())
    }

    /// Places a markup formula, which only a host's value or forced data holds: its markup is
    /// built as a fragment in the environment of the position, with its stamps on the result, and
    /// the result is placed. Building it is no event; its template's instantiation and holes are.
    fn formula(
        &self,
        machine: &Machine<'p>,
        formula: &Record,
        hint: Declared,
        ns: u32,
    ) -> Result<Sv> {
        let mut run = machine.open_content(None, None, formula)?;
        let environment = self.environment_at(&run.stamps);
        let around = Value::Seq(Arc::clone(&run.around));
        let value = self.run_in(machine, run.cx, run.node, &environment, &around, || {
            machine.eval(run.cx, &mut run.frame, run.body)
        })?;
        let value = machine.stamp(run.cx, run.node, value, &run.stamps)?;
        self.place(machine, &value, hint, ns)
    }

    fn table(&self, key: TypeKey) -> Rc<TypeTable> {
        if let Some(table) = self.tables.borrow().get(&key) {
            return Rc::clone(table);
        }
        let schema = self.schema.borrow();
        let ty = schema.get(key);
        let table = Rc::new(TypeTable {
            names: ty
                .fields
                .iter()
                .map(|field| Arc::from(field.name.as_str()))
                .collect(),
            declared: ty.fields.iter().map(|field| field.declared).collect(),
            is_node: ty.is_node_kind(),
        });
        self.tables.borrow_mut().insert(key, Rc::clone(&table));
        table
    }

    /// A record that is data: a declared record, case or external component by its type's field
    /// indexes, an intrinsic element, or an open record by name. One that is a node, or holds
    /// one, is created.
    fn data(&self, machine: &Machine<'p>, record: &Record, hint: Declared, ns: u32) -> Result<Sv> {
        let Some(name) = record.type_name() else {
            return self.open(machine, None, record, ns);
        };
        let key = self.schema.borrow().resolve_type(name, hint);
        let Some(key) = key else {
            if self.schema.borrow().is_element_tag(name) {
                return self.element(machine, name, record, ns);
            }
            return self.open(machine, Some(name), record, ns);
        };
        let table = self.table(key);
        let mut fields = Vec::with_capacity(record.fields.len());
        for (field, value) in &record.fields {
            let Some(index) = table.index(field) else {
                return internal(format!("{name} has no field {field}."));
            };
            let hint = if &**field == ENV_FIELD {
                Declared::Any
            } else {
                table.declared.get(index).copied().unwrap_or(Declared::Any)
            };
            fields.push((index as u32, self.place(machine, value, hint, ns)?));
        }
        fields.sort_by_key(|(index, _)| *index);
        if table.is_node || fields.iter().any(|(_, value)| value.holds_node()) {
            self.create(Some(key), fields, Vec::new())
        } else {
            Ok(Sv::Record(key, fields))
        }
    }

    fn element(&self, machine: &Machine<'p>, tag: &str, record: &Record, ns: u32) -> Result<Sv> {
        let ns = match tag {
            "svg" => namespace::SVG,
            "math" => namespace::MATHML,
            _ => ns,
        };
        let child_ns = if ns == namespace::SVG && tag == "foreignObject" {
            namespace::HTML
        } else {
            ns
        };
        let key = self.schema.borrow_mut().element_type(ns, tag);
        let mut fields = Vec::with_capacity(record.fields.len());
        for (field, value) in &record.fields {
            let index = self.schema.borrow_mut().element_field(key, field);
            let is_content = self
                .schema
                .borrow()
                .get(key)
                .fields
                .get(index as usize)
                .is_some_and(|field| field.content);
            let mut placed = self.place(machine, value, Declared::Any, child_ns)?;
            if is_content && !matches!(placed, Sv::List(_) | Sv::Empty) {
                placed = Sv::List(vec![placed]);
            }
            fields.push((index, placed));
        }
        fields.sort_by_key(|(index, _)| *index);
        self.create(Some(key), fields, Vec::new())
    }

    fn open(
        &self,
        machine: &Machine<'p>,
        name: Option<&str>,
        record: &Record,
        ns: u32,
    ) -> Result<Sv> {
        let mut entries: Vec<(Arc<str>, Sv)> =
            Vec::with_capacity(record.fields.len().saturating_add(1));
        if let Some(name) = name {
            entries.push((
                Arc::from(nx_value_stream::mirror::TYPE_ENTRY),
                Sv::Str(Arc::from(name)),
            ));
        }
        for (field, value) in &record.fields {
            entries.push((
                Arc::clone(field),
                self.place(machine, value, Declared::Any, ns)?,
            ));
        }
        entries.sort_by(|left, right| left.0.as_bytes().cmp(right.0.as_bytes()));
        if entries.iter().any(|(_, value)| value.holds_node()) {
            self.create(None, Vec::new(), entries)
        } else {
            Ok(Sv::Open(entries))
        }
    }

    // ------------------------------------------------------------------------------ instances

    fn deeper(&self, machine: &Machine<'p>, cx: Cx, node: u32) -> Result<u32> {
        let depth = self.instance_depth.get();
        if depth >= self.options.max_instance_depth {
            return machine.fail_limit(
                cx,
                Some(node),
                Limit {
                    name: MAX_INSTANCE_DEPTH,
                    value: Some(u64::from(self.options.max_instance_depth)),
                },
                format!(
                    "Template instances nest more than the {} levels {MAX_INSTANCE_DEPTH} allows.",
                    self.options.max_instance_depth
                ),
            );
        }
        self.instance_depth.set(depth.saturating_add(1));
        Ok(depth)
    }

    /// Places a fragment: instantiates its template, or renders the component it describes.
    fn instantiate(&self, machine: &Machine<'p>, fragment: &Fragment, ns: u32) -> Result<Sv> {
        let key_ns = fragment.ns.unwrap_or(ns);
        let stream = self.stream(fragment.module, fragment.template, fragment.tnode, key_ns)?;
        let cx = placed_cx(fragment);
        let depth = self.deeper(machine, cx, fragment.node)?;
        let result = match &*stream {
            Stream::Template(info) => {
                let key = (fragment.module, fragment.template, fragment.tnode, key_ns);
                self.instance(machine, fragment, key, &stream, info)
            }
            Stream::Component => self.component_fragment(machine, fragment, key_ns, ns),
        };
        self.instance_depth.set(depth);
        result
    }

    /// Runs `work` with the nodes it evaluates belonging to an instantiation in `key_ns`.
    fn within<T>(&self, key_ns: u32, work: impl FnOnce() -> Result<T>) -> Result<T> {
        let outer = self.key_ns.replace(key_ns);
        let result = work();
        self.key_ns.set(outer);
        result
    }

    fn instance(
        &self,
        machine: &Machine<'p>,
        fragment: &Fragment,
        key: Key,
        stream: &Arc<Stream>,
        info: &StreamInfo,
    ) -> Result<Sv> {
        let cx = placed_cx(fragment);
        let site = Site::new(fragment.module, SiteKind::Template, fragment.template);
        machine.metered(cx, Some(fragment.node), |meter| meter.instantiation(site))?;
        // Each stream node's construction, one level deep: its holes run, its child nodes stay
        // fragments.
        let mut frame = fragment.frame.clone();
        let mut records: Vec<Arc<Record>> = Vec::with_capacity(info.nodes.len());
        let mut counts: Vec<Vec<(u32, usize)>> = Vec::with_capacity(info.nodes.len());
        // Markup reads the environment of its place: the placing instance's, with the provide
        // scopes around the position, which are the fragment's stamps, inside it.
        let environment = self.environment_of(machine, fragment)?;
        self.run_in(
            machine,
            cx,
            fragment.node,
            &environment,
            &fragment.around,
            || {
                self.within(key.3, || {
                    for (node, upfront) in info.nodes.iter().zip(&info.upfront) {
                        for hole in upfront {
                            let site = Site::hole(fragment.module, fragment.template, *hole);
                            machine.metered(cx, Some(*node), |meter| meter.hole_run(site))?;
                        }
                        self.counts.borrow_mut().push(Vec::new());
                        let outer = self.metering.enter(site);
                        let value = machine.eval_plain(cx, &mut frame, *node);
                        self.metering.enter(outer);
                        counts.push(self.counts.borrow_mut().pop().unwrap_or_default());
                        match value? {
                            Value::Record(record) => records.push(record),
                            _ => return internal("A stream node's construction gave no record."),
                        }
                    }
                    Ok(())
                })
            },
        )?;
        let mut values = Vec::with_capacity(info.holes.len());
        for (hole, shape) in info.template.holes.iter().zip(&info.holes) {
            let (Some(record), Some(counted), Some(child_ns)) = (
                records.get(hole.tnode as usize),
                counts.get(hole.tnode as usize),
                info.child_ns.get(hole.tnode as usize).copied(),
            ) else {
                return internal("A stream hole names a node out of range.");
            };
            let field = get_field(&record.fields, &shape.name);
            let value = match &shape.layout {
                None => match field {
                    None => Sv::Absent,
                    Some(value) => {
                        let value =
                            machine.stamp(cx, fragment.node, value.clone(), &fragment.stamps)?;
                        let placed = self.place(machine, &value, shape.hint, child_ns)?;
                        if shape.wraps && !matches!(placed, Sv::List(_) | Sv::Empty) {
                            Sv::List(vec![placed])
                        } else {
                            placed
                        }
                    }
                },
                Some((entries, at)) => {
                    let items: &[Value] = match field {
                        None => &[],
                        Some(Value::Seq(items)) => items,
                        Some(other) => std::slice::from_ref(other),
                    };
                    let (start, length) = self.slice(fragment, entries, *at, counted, items)?;
                    let mut placed = Vec::with_capacity(length);
                    for item in items.iter().skip(start).take(length) {
                        let item =
                            machine.stamp(cx, fragment.node, item.clone(), &fragment.stamps)?;
                        self.place_items(machine, &item, shape.hint, child_ns, &mut placed)?;
                    }
                    if placed.is_empty() {
                        Sv::Empty
                    } else {
                        Sv::List(placed)
                    }
                }
            };
            values.push(value);
        }
        self.alive(info.nodes.len() as u64)?;
        let base = self.ids(info.addressable)?;
        self.out.borrow_mut().ops.push(SOp::Instance {
            base,
            key,
            stream: Arc::clone(stream),
            values,
        });
        Ok(Sv::Node(base))
    }

    /// Where an items hole's items are in its content list: the items of the entries before it,
    /// and its own.
    fn slice(
        &self,
        fragment: &Fragment,
        entries: &[Entry],
        at: usize,
        counted: &[(u32, usize)],
        items: &[Value],
    ) -> Result<(usize, usize)> {
        let mut start: usize = 0;
        let mut length: usize = 0;
        let mut total: usize = 0;
        for (index, entry) in entries.iter().enumerate() {
            let count = match entry {
                Entry::One => 1,
                Entry::Hole(node) => {
                    match counted.iter().find(|(counted, _)| counted == node) {
                        Some((_, count)) => *count,
                        // A hole whose expression is a construction gives that one node.
                        None if matches!(
                            self.statics.class(fragment.module, *node),
                            Class::Lazy { .. }
                        ) =>
                        {
                            1
                        }
                        None => return internal("An items hole's expression was not evaluated."),
                    }
                }
            };
            if index < at {
                start = start.saturating_add(count);
            } else if index == at {
                length = count;
            }
            total = total.saturating_add(count);
        }
        if total != items.len() {
            return internal(format!(
                "A content list of '{}' holds {} items where its template lays out {total}.",
                fragment.type_name,
                items.len()
            ));
        }
        Ok((start, length))
    }

    // ----------------------------------------------------------------------------- components

    /// A fragment that is an authored component: its descriptor is built as ordinary evaluation
    /// builds it, with its content left as fragments, and the component is rendered from it.
    fn component_fragment(
        &self,
        machine: &Machine<'p>,
        fragment: &Fragment,
        key_ns: u32,
        ns: u32,
    ) -> Result<Sv> {
        let cx = placed_cx(fragment);
        let mut frame = fragment.frame.clone();
        let environment = self.environment_at(&fragment.stamps);
        let descriptor = self.run_in(
            machine,
            cx,
            fragment.node,
            &environment,
            &fragment.around,
            || self.within(key_ns, || machine.eval_plain(cx, &mut frame, fragment.node)),
        )?;
        match descriptor {
            Value::Record(record) => self.descriptor(machine, &record, &fragment.stamps, ns, true),
            _ => internal("A component's construction gave no descriptor."),
        }
    }

    /// The declaration of the authored component named `name`: the entry module's, or the first
    /// linked module's that declares one.
    fn component_named(&self, name: &str) -> Option<(u32, u32, &'p ComponentDecl)> {
        self.program
            .modules
            .iter()
            .enumerate()
            .find_map(|(module, linked)| {
                let (index, declaration) = linked.module.find(name)?;
                match &declaration.kind {
                    DeclarationKind::Component(component) if component.body.is_some() => {
                        Some((module as u32, index, component))
                    }
                    _ => None,
                }
            })
    }

    /// Renders the component a descriptor names, with the descriptor's fields as its props, in
    /// the environment of its place with the descriptor's `$env` entries and `stamps` inside it.
    ///
    /// <para>A fragment that is an authored component is built in the environment of its place,
    /// as the holes of any markup are run, so `stamps` are layers of the build and of the
    /// instance alike.</para>
    ///
    /// <para>A descriptor the engine has just built from its construction is `built`: its props
    /// are normalized already. Any other may be a host's (one from forced data is normalized a
    /// second time, which changes nothing), so its props are normalized as a
    /// component's props are at the boundary (unknown fields refused, each prop checked, defaults
    /// evaluated, handler properties split off) and its `$env` entries are checked to be this
    /// program's.</para>
    fn descriptor(
        &self,
        machine: &Machine<'p>,
        record: &Record,
        stamps: &[Value],
        ns: u32,
        built: bool,
    ) -> Result<Sv> {
        let name = record.type_name().unwrap_or_default();
        let Some((module, index, component)) = self.component_named(name) else {
            return fail(
                "nx-ir-component",
                format!("Component '{name}' was not found."),
            );
        };
        let mut environment: Vec<Value> = match &*self.place.borrow() {
            Value::Seq(items) => items.to_vec(),
            _ => Vec::new(),
        };
        environment.extend(stamps.iter().cloned());
        if let Some(Value::Seq(carried)) = record.get(ENV_FIELD) {
            environment.extend(carried.iter().cloned());
        }
        let mut frame: Frame =
            Vec::with_capacity(component.props.len().saturating_add(component.state.len()));
        let environment = Value::seq(environment);
        if built {
            for field in component.props.iter() {
                frame.push(Some(
                    get_field(&record.fields, &field.name)
                        .cloned()
                        .unwrap_or_else(Value::empty),
                ));
            }
        } else {
            let cx = Cx {
                module,
                declaration: index,
                depth: 0,
            };
            let node = component.body.unwrap_or(0);
            if let Some(carried) = record.get(ENV_FIELD) {
                machine.check_captured_overrides(cx, node, carried)?;
            }
            let path = Labeled(name, " props");
            let supplied: Fields = record
                .fields
                .iter()
                .filter(|(field, _)| &**field != ENV_FIELD)
                .cloned()
                .collect();
            // An `ActionHandler` record names a handler only through a parent instance, and a
            // descriptor placed as data has none.
            let supplied = machine.without_handler_records(supplied, &path)?;
            let (props, _) = machine.split_handler_properties(module, index, supplied, &path)?;
            self.run_in(machine, cx, node, &environment, &Value::empty(), || {
                machine.normalize_fields(
                    cx,
                    &component.props,
                    &props,
                    &mut frame,
                    &Path::Root(&path),
                    false,
                )
            })?;
        }
        self.component(
            machine,
            (module, index),
            name,
            component,
            frame,
            environment,
            ns,
        )
    }

    /// One component instance: its state from its defaults, its body evaluated in `environment`,
    /// and the body's value placed where the component stands.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn component(
        &self,
        machine: &Machine<'p>,
        (module, index): (u32, u32),
        name: &str,
        component: &ComponentDecl,
        mut frame: Frame,
        environment: Value,
        ns: u32,
    ) -> Result<Sv> {
        let Some(body) = component.body.filter(|_| !component.is_abstract) else {
            return fail(
                "nx-ir-component",
                format!("Component '{name}' cannot be rendered because it has no body."),
            );
        };
        let cx = Cx {
            module,
            declaration: index,
            depth: 0,
        };
        let depth = self.component_depth.get();
        if depth >= self.options.max_component_depth {
            return machine.fail_limit(
                cx,
                None,
                Limit {
                    name: MAX_COMPONENT_DEPTH,
                    value: Some(u64::from(self.options.max_component_depth)),
                },
                format!(
                    "Component instances nest more than the {} levels {MAX_COMPONENT_DEPTH} allows.",
                    self.options.max_component_depth
                ),
            );
        }
        let site = Site::new(module, SiteKind::Component, index);
        machine.metered(cx, None, |meter| meter.component(site))?;
        let outer_site = self.metering.enter(site);
        // A handler the body makes captures the provides the body writes around it, and nothing
        // of the instance's place.
        let value = self.run_in(machine, cx, body, &environment, &Value::empty(), || {
            let state_path = Labeled(name, " state");
            machine.normalize_fields(
                cx,
                &component.state,
                &[],
                &mut frame,
                &Path::Root(&state_path),
                false,
            )?;
            // State is data: every fragment and markup formula a state default holds is
            // evaluated here, in the component's environment, and never at a later place.
            let first = component.props.len();
            let state = frame.iter_mut().skip(first).take(component.state.len());
            for value in state.flatten() {
                machine.force_deep(value)?;
                let held = std::mem::replace(value, Value::empty());
                *value = machine.forcing(|| machine.settle(cx, held))?;
            }
            // The body is one computation, at its node's own site.
            let body_site = Site::new(module, SiteKind::Node, body);
            machine.metered(cx, Some(body), |meter| meter.hole_run(body_site))?;
            self.metering.enter(body_site);
            machine.eval(cx, &mut frame, body)
        });
        self.metering.enter(outer_site);
        let value = value?;
        self.component_depth.set(depth.saturating_add(1));
        let outer = self.place.replace(environment);
        let placed = self.place(machine, &value, Declared::Any, ns);
        self.place.replace(outer);
        self.component_depth.set(depth);
        placed
    }

    // ----------------------------------------------------------------------------------- root

    /// Renders the root entrypoint `root` of the entry module with `arguments` by name, and
    /// writes the op that makes its value the root.
    pub(crate) fn root(
        &self,
        machine: &Machine<'p>,
        root: &str,
        arguments: &BTreeMap<String, NxValue>,
    ) -> Result<()> {
        let entry = &self.program.entry;
        let placed = if let Some((index, _)) = entry.entrypoint(&entry.function_entrypoints, root) {
            let site = Site::new(0, SiteKind::Function, index);
            let outer = self.metering.enter(site);
            let arguments = fields_from_host(arguments, &machine.stack)?;
            // The root entrypoint's body is one computation, at its node's own site. The loops it
            // runs are the function's.
            let body = machine.function(0, index)?.1.body;
            let cx = Cx {
                module: 0,
                declaration: index,
                depth: 0,
            };
            machine.metered(cx, Some(body), |meter| {
                meter.hole_run(Site::new(0, SiteKind::Node, body))
            })?;
            self.root_body.set(Some((0, body)));
            let value = machine.invoke_by_name(0, index, &arguments, 0, Caller::Host);
            self.metering.enter(outer);
            self.place(machine, &value?, Declared::Any, namespace::HTML)?
        } else if entry
            .entrypoint(&entry.component_entrypoints, root)
            .is_some()
        {
            let (index, _, component) = machine.component(root)?;
            let normalized = machine.normalize_props(index, root, component, arguments, None)?;
            self.component(
                machine,
                (0, index),
                root,
                component,
                normalized.frame,
                Value::empty(),
                namespace::HTML,
            )?
        } else {
            return fail(
                "nx-ir-missing-entrypoint",
                format!("Root entrypoint '{root}' was not found."),
            );
        };
        self.out.borrow_mut().ops.push(SOp::Root(placed));
        Ok(())
    }
}

/// Where a forced fragment's construction is evaluated: in its declaration, at the call depth it
/// was made at.
fn fragment_cx(fragment: &Fragment) -> Cx {
    Cx {
        module: fragment.module,
        declaration: fragment.declaration,
        depth: fragment.depth,
    }
}

/// Where a placed fragment's holes run: in its declaration, at no call depth. The call that made
/// the fragment has returned, so a hole's calls nest in nothing; how deeply placed fragments nest
/// is the instance depth's to bound.
fn placed_cx(fragment: &Fragment) -> Cx {
    Cx {
        module: fragment.module,
        declaration: fragment.declaration,
        depth: 0,
    }
}

/// Records what each node of one derivation of template `(module, template)` in `ns` derives to.
fn register(
    streams: &mut HashMap<Key, Arc<Stream>>,
    schema: &Schema,
    (module, template, ns): (u32, u32, u32),
    ir: &NxIrTemplate,
    derived: Derived,
    tnode: usize,
) -> Option<()> {
    let stream = match derived.root {
        Derivation::Template(stream) => {
            let mut components = Vec::new();
            for hole in &stream.holes {
                component_sources(&hole.source, &mut components);
            }
            for component in components {
                streams.insert(
                    (module, template, component as u32, ns),
                    Arc::new(Stream::Component),
                );
            }
            Some(Stream::Template(StreamInfo::new(schema, ir, stream)?))
        }
        Derivation::ComponentBody { .. } => Some(Stream::Component),
        Derivation::Inline => None,
    };
    if let Some(stream) = stream {
        streams.insert((module, template, tnode as u32, ns), Arc::new(stream));
    }
    for (tnode, content) in derived.content {
        register(streams, schema, (module, template, ns), ir, content, tnode)?;
    }
    Some(())
}

fn component_sources(source: &HoleSource, out: &mut Vec<usize>) {
    match source {
        HoleSource::Component { tnode } => out.push(*tnode),
        HoleSource::Merged(sources) => {
            for source in sources {
                component_sources(source, out);
            }
        }
        _ => {}
    }
}
