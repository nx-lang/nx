//! The template engine: what a call of a session holds while it runs, and how a computation is
//! run.
//!
//! <para>The engine runs the evaluator with itself attached. A construction that is the root of
//! a stream template, or of an authored component, then yields a [`Fragment`] and evaluates
//! nothing. Placing a fragment instantiates its template in the live tree
//! ([`live`](super::live)): one computation for each hole, run in the frame of the scope that made
//! the fragment and the environment of the place. An authored component is replaced by what its
//! body places. What is placed is written as symbolic ops, children before parents, which
//! [`encode`](super::encode) turns into a batch.</para>
//!
//! <para>A run records what it read: the cells of the scopes around it, and the environment
//! values and kept results, in the direct-input form. The build is in [`place`](super::place),
//! the flush that runs marked computations again in [`flush`](super::flush), and a handler's run
//! in [`dispatch`](super::dispatch).</para>

use super::encode::SOp;
use super::live::{
    At, BlockKind, Cell as LiveCell, CellRef, CompRef, Decl, FieldRef, Id, Kind, Live, ROOT,
};
use super::meter::{Meter as _, Metering, Site, SiteKind};
use super::options::SessionOptions;
use super::tables::Journaled;
use crate::environment::ENV_FIELD;
use crate::error::{fail, NxIrRuntimeError, Result};
use crate::eval::{bind, Cx, Frame, Machine};
use crate::kept::Input;
use crate::module::{DeclarationKind, Node, Ref, Type};
use crate::program::ProgramData;
use crate::value::ScopeRef;
use crate::value::{Fragment, Record, Value};
use nx_ir::kinds::template::{ALIAS, DEFAULT, HANDLER_FIELD, ITEMS, SCALAR, VALUE};
use nx_ir::{NxIrArtifact, NxIrTemplate, NONE};
use nx_value_stream::schema::Declared;
use nx_value_stream::templates::{derive, Derivation, Derived, HoleSource, StreamTemplate};
use nx_value_stream::wire::{hole_kind, namespace, type_kind};
use nx_value_stream::{Schema, TypeKey};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

/// The code of a failure in a templates section, or in what the engine made of one.
const TEMPLATES: &str = "nx-ir-templates";

/// A derivation by the module, the template, the template node at its root and the namespace
/// context it was derived in.
pub(crate) type Key = (u32, u32, u32, u32);

/// What the engine does with a node when the evaluator reaches it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Class {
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
    /// Whether what each construction node makes can capture the overrides written around it,
    /// found when the node is first made into a fragment.
    captures: std::sync::Mutex<HashMap<(u32, u32), bool>>,
    /// Whether each component declaration folds (D10), found when it is first placed from a
    /// fragment. A function of the declaration and the image alone.
    folds: std::sync::Mutex<HashMap<(u32, u32), Option<Fold>>>,
    /// What every placement of a component declaration in a namespace shares (D10), by module,
    /// declaration and namespace.
    decls: std::sync::Mutex<HashMap<(u32, u32, u32), Arc<Decl>>>,
}

/// What a component declaration that folds (D10) holds for the per-slot bounds: the sums over
/// its walk, from the declaration on, of what its levels take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Fold {
    /// The levels a chain that starts at the declaration adds.
    pub levels: u32,
    /// The props every level's declaration declares: an upper bound of the level cells their
    /// prop entries take.
    pub props: u32,
    /// The computations of every level after the first, counted from the body nodes their
    /// constructions are: each one's prop holes, a fixed group and a held record.
    pub comps: u32,
}

/// The per-slot bounds of a chain of levels (D10, *References to a level*): the most levels on
/// one slot, level cells and level computations. A chain past any keeps its outer slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FoldBounds {
    pub levels: u32,
    pub cells: u32,
    pub comps: u32,
}

impl FoldBounds {
    /// Whether a level whose chain has taken `taken` level cells before it, and whose `Made`
    /// captures `captures` slots, fits the cell bound with the `props` its declaration and the
    /// declarations after it declare: what the chain's level cells can still number (review
    /// RF86). Level 0 has taken none; a later level counts what the levels before it took,
    /// captures included, so a later level whose fragment a run made, which keeps its captures
    /// as level cells, is counted as level 0's are.
    pub(crate) fn cells_fit(self, taken: u32, captures: usize, props: u32) -> bool {
        u64::from(taken)
            .saturating_add(captures as u64)
            .saturating_add(u64::from(props))
            <= u64::from(self.cells)
    }
}

impl Default for FoldBounds {
    fn default() -> FoldBounds {
        FoldBounds {
            levels: 0xFF,
            cells: 0x1_0000,
            comps: crate::session::live::LEVEL,
        }
    }
}

#[cfg(feature = "test-hooks")]
thread_local! {
    /// The bounds a test lowered for the calls this thread makes (`foldBounds`).
    static FOLD_BOUNDS: Cell<Option<FoldBounds>> = const { Cell::new(None) };
}

impl FoldBounds {
    /// The bounds of a call: those of every build, or what a test lowered them to.
    fn current() -> FoldBounds {
        #[cfg(feature = "test-hooks")]
        if let Some(bounds) = FOLD_BOUNDS.with(Cell::get) {
            return bounds;
        }
        FoldBounds::default()
    }
}

/// Lowers the fold bounds of the calls this thread makes from here on, each one given (`levels`,
/// level cells, level computations), the others as in every build; `None` puts them back. Only
/// the session scripts' `foldBounds` reach it.
#[cfg(feature = "test-hooks")]
pub fn set_fold_bounds(bounds: Option<(Option<u32>, Option<u32>, Option<u32>)>) {
    let bounds = bounds.map(|(levels, cells, comps)| {
        let every = FoldBounds::default();
        FoldBounds {
            levels: levels.unwrap_or(every.levels),
            cells: cells.unwrap_or(every.cells),
            comps: comps.unwrap_or(every.comps),
        }
    });
    FOLD_BOUNDS.with(|found| found.set(bounds));
}

/// One step of the fold walk from a declaration's body.
enum FoldStep {
    /// The body is a construction of a stateless authored component that may fold, made at
    /// tnode `tnode` of the declaration's module's template `template`.
    Next { module: u32, index: u32, comps: u32 },
    /// The body makes the end slot's own part, which takes at most `comps` computations.
    End { comps: u32 },
}

/// Whether a value of type `ty` can hold nothing that captures: text, a number, a boolean, an
/// enumeration, or a list of those. Any other type may hold markup, a handler or a function.
fn holds_no_capture(program: &ProgramData, module: u32, ty: &Type) -> bool {
    use crate::module::Primitive;
    match ty {
        Type::Primitive(Primitive::Object) => false,
        Type::Primitive(_) | Type::Constrained { .. } => true,
        Type::Seq { item, .. } => holds_no_capture(program, module, item),
        Type::Nominal(reference) => match program.resolve(module, reference) {
            Ok((_, _, declaration)) => match &declaration.kind {
                DeclarationKind::Union(union) => {
                    union.bases.is_empty() && union.cases.iter().all(|case| case.is_constant)
                }
                _ => false,
            },
            Err(_) => false,
        },
        Type::UnknownPrimitive(_) | Type::Function(_) => false,
    }
}

/// The search behind [`Statics::captures`]: over the nodes under `node` and everything a use of
/// a declaration they name evaluates where the use is, each declaration once. That is the body
/// and the parameter defaults of a function, a top-level value, the field defaults of a record
/// or a union's cases, and the prop defaults of a component. An environment value is read where
/// the read is, through its default, a formula or a bundle, so a read of one captures unless its
/// type can hold nothing that does. Anything the search cannot follow captures.
fn captures(program: &ProgramData, module: u32, node: u32) -> bool {
    use crate::module::Field;
    let mut seen: HashSet<(u32, u32)> = HashSet::new();
    let mut pending = vec![(module, node)];
    // What a use of the declaration `reference` names evaluates at the use, or `None` when the
    // use captures whatever that is.
    let mut follow = |module: u32, reference: &Ref, pending: &mut Vec<(u32, u32)>| -> bool {
        let mut references = vec![(module, reference.clone())];
        while let Some((module, reference)) = references.pop() {
            let Ok((target, index, declaration)) = program.resolve(module, &reference) else {
                return false;
            };
            if !seen.insert((target, index)) {
                continue;
            }
            let mut defaults = |fields: &[Field]| {
                pending.extend(
                    fields
                        .iter()
                        .filter_map(|field| Some((target, field.default?))),
                );
            };
            match &declaration.kind {
                DeclarationKind::Function(function) => {
                    pending.push((target, function.body));
                    pending.extend(
                        function
                            .params
                            .iter()
                            .filter_map(|param| Some((target, param.default?))),
                    );
                }
                DeclarationKind::Value { value, .. } => pending.push((target, *value)),
                DeclarationKind::Record(record) => {
                    defaults(&record.fields);
                    references.extend(record.bases.iter().map(|base| (target, base.clone())));
                }
                DeclarationKind::Component(component) => defaults(&component.props),
                DeclarationKind::Union(union) => {
                    for case in &union.cases {
                        defaults(&case.fields);
                    }
                    references.extend(union.bases.iter().map(|base| (target, base.clone())));
                }
                DeclarationKind::Environment { ty, .. } => {
                    if !holds_no_capture(program, target, ty) {
                        return false;
                    }
                }
                DeclarationKind::TypeAlias | DeclarationKind::Provides(_) => {}
            }
        }
        true
    };
    while let Some((module, node)) = pending.pop() {
        let Some(linked) = program.linked(module) else {
            return true;
        };
        let Ok(found) = linked.module.node(node) else {
            return true;
        };
        let named = |callee: u32| matches!(linked.module.node(callee), Ok(Node::Reference(_)));
        let followed = match found {
            Node::ActionHandler(handler) if handler.reads_environment => return true,
            Node::EnvContent(_) => return true,
            // A function that is a value: what it makes is not known here.
            Node::Call { callee, .. } | Node::NamedCall { callee, .. } if !named(*callee) => {
                return true;
            }
            Node::Reference(reference) | Node::EnvRead(reference) => {
                follow(module, reference, &mut pending)
            }
            Node::Record(construct) | Node::Component(construct) => {
                follow(module, &construct.target, &mut pending)
            }
            Node::UnionCase(construct) => follow(module, &construct.union, &mut pending),
            _ => true,
        };
        if !followed {
            return true;
        }
        found.children(&mut |child| pending.push((module, child)));
    }
    false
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
                register(program, &mut streams, &schema, at, template, derived, 0).ok_or_else(
                    || template_error(identity, "a derived template names a node out of range"),
                )?;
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
            captures: std::sync::Mutex::new(HashMap::new()),
            folds: std::sync::Mutex::new(HashMap::new()),
            decls: std::sync::Mutex::new(HashMap::new()),
        })
    }

    /// What every placement of component declaration `index` of `module` named `name`, in
    /// namespace `ns`, shares: one record for them all, which keeps the `Made` derived at their
    /// body (D10, *The `Made` each level keeps*).
    pub(crate) fn decl(&self, (module, index): (u32, u32), name: &str, ns: u32) -> Arc<Decl> {
        let make = || {
            Arc::new(Decl {
                module,
                index,
                name: Arc::from(name),
                ns,
                body: std::sync::OnceLock::new(),
            })
        };
        let Ok(mut known) = self.decls.lock() else {
            return make();
        };
        let found = known.entry((module, index, ns)).or_insert_with(make);
        if &*found.name == name {
            Arc::clone(found)
        } else {
            make()
        }
    }

    /// The fold of component declaration `index` of `module`, or `None` when its placements
    /// keep their slots (D10, *Which placements fold*): its walk follows each body held directly
    /// that constructs a stateless authored component with a body, and meets a declaration
    /// already on the walk, or ends at an own part that takes [`LEVEL`] computations or more.
    pub(crate) fn fold(&self, program: &ProgramData, module: u32, index: u32) -> Option<Fold> {
        if let Ok(known) = self.folds.lock() {
            if let Some(known) = known.get(&(module, index)) {
                return *known;
            }
        }
        let found = self.walk_fold(program, module, index);
        if let Ok(mut known) = self.folds.lock() {
            known.insert((module, index), found);
        }
        found
    }

    fn walk_fold(&self, program: &ProgramData, module: u32, index: u32) -> Option<Fold> {
        let mut seen: Vec<(u32, u32)> = Vec::new();
        let mut fold = Fold {
            levels: 0,
            props: 0,
            comps: 0,
        };
        let (mut module, mut index) = (module, index);
        loop {
            if seen.contains(&(module, index)) {
                return None;
            }
            seen.push((module, index));
            let DeclarationKind::Component(component) =
                &program.linked(module)?.module.declaration(index)?.kind
            else {
                return None;
            };
            // Only a component that declares no state folds.
            if !component.state.is_empty() {
                return None;
            }
            fold.levels = fold.levels.saturating_add(1);
            fold.props = fold.props.saturating_add(component.props.len() as u32);
            match self.fold_step(program, module, component.body?) {
                FoldStep::Next {
                    module: next,
                    index: at,
                    comps,
                } => {
                    fold.comps = fold.comps.saturating_add(comps);
                    (module, index) = (next, at);
                }
                FoldStep::End { comps } => {
                    return (comps < crate::session::live::LEVEL).then_some(fold);
                }
            }
        }
    }

    /// Where a component's body node `body` of `module` leads the fold walk.
    fn fold_step(&self, program: &ProgramData, module: u32, body: u32) -> FoldStep {
        let Some(linked) = program.linked(module) else {
            return FoldStep::End { comps: 0 };
        };
        let Class::Lazy { template, tnode } = self.class(module, body) else {
            // A block: its one computation, or one more for each override of a provide.
            let comps = match linked.module.node(body) {
                Ok(Node::EnvProvide { overrides, .. }) => {
                    (overrides.len() as u32).saturating_add(1)
                }
                _ => 1,
            };
            return FoldStep::End { comps };
        };
        let holes = self
            .template(module, template)
            .map_or(0, |(_, ir)| ir.holes.len() as u32);
        let level_comps = self
            .template(module, template)
            .and_then(|(_, ir)| ir.nodes.get(tnode as usize))
            .map_or(0, |found| found.hole_count)
            .saturating_add(2);
        let authored = matches!(
            self.streams
                .get(&(module, template, tnode, namespace::HTML))
                .map(|stream| &**stream),
            Some(Stream::Component)
        );
        let construct = match linked.module.node(body) {
            Ok(Node::Component(construct)) if authored => construct,
            // A template instance: its plain computations and value entries, at most two for
            // each hole, and its held record.
            _ => {
                return FoldStep::End {
                    comps: holes.saturating_mul(2).saturating_add(1),
                }
            }
        };
        let Ok((target, index, declaration)) = program.resolve(module, &construct.target) else {
            return FoldStep::End { comps: 0 };
        };
        match &declaration.kind {
            DeclarationKind::Component(component)
                if component.body.is_some() && !component.is_abstract =>
            {
                if component.state.is_empty() {
                    FoldStep::Next {
                        module: target,
                        index,
                        comps: level_comps,
                    }
                } else {
                    FoldStep::End { comps: level_comps }
                }
            }
            _ => FoldStep::End { comps: 0 },
        }
    }

    /// Whether evaluating node `node` of `module`, or anything it holds, can capture the
    /// overrides written around it: it holds a handler that reads the environment or a markup
    /// formula, uses a declaration whose body or defaults do, reads an environment value that
    /// may hold one, or calls a function it does not name. A fragment of such a node holds its
    /// `around` for something; the `around` of any other is never read.
    pub(crate) fn captures(&self, program: &ProgramData, module: u32, node: u32) -> bool {
        if let Ok(known) = self.captures.lock() {
            if let Some(known) = known.get(&(module, node)) {
                return *known;
            }
        }
        let found = captures(program, module, node);
        if let Ok(mut known) = self.captures.lock() {
            known.insert((module, node), found);
        }
        found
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

    pub(crate) fn template(
        &self,
        module: u32,
        template: u32,
    ) -> Option<(&NxIrArtifact, &NxIrTemplate)> {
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
pub(crate) enum Entry {
    One,
    /// The items the stream hole with this index gives.
    Hole(u32),
}

/// The positions of a content list's entries, and the entries.
type Layout = (Vec<u32>, Arc<[Entry]>);

/// A record the call replaced or dropped: the computation, the inputs its record held and the
/// inputs it holds now.
pub(crate) type Link = (CompRef, Arc<[Input]>, Arc<[Input]>);

/// The slots each lazy node reads, by module and node.
type Captures = HashMap<(u32, u32), Arc<[u32]>>;

/// Where a stream hole's value comes from.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Src {
    /// A value or items hole: a block position at the IR hole's node.
    Block { hole: u32, node: u32 },
    /// An authored component: template node `tnode`, whose construction is `node`.
    Component { tnode: u32, node: u32 },
    /// An inline record that holds a hole, evaluated whole.
    Inline { node: u32 },
    /// What one of the instance's plain computations gives: a default, or field `at` of a spread
    /// group.
    Plain { plain: u32, at: u32 },
}

/// What the engine reads of one stream hole when it fills it.
#[derive(Debug)]
pub(crate) struct HoleInfo {
    pub(crate) hint: Declared,
    /// Whether the field is an element's content, whose value is always a list.
    pub(crate) wraps: bool,
    /// For an items hole, the entries of its content list and which of them it is.
    pub(crate) layout: Option<(Arc<[Entry]>, usize)>,
    /// The declared field the hole's value is normalized at, for a node that is not an element.
    pub(crate) field: Option<FieldRef>,
    pub(crate) src: Src,
    /// Whether the compiler marked the hole scalar: a value entry of the instance, not a block.
    pub(crate) scalar: bool,
}

/// One field a spread group gives.
#[derive(Debug)]
pub(crate) struct GroupField {
    pub(crate) name: Arc<str>,
    pub(crate) field: Option<FieldRef>,
    /// The conditional default, evaluated when no bag and no property set the field: its hole,
    /// and its node when the declaration is this module's.
    pub(crate) default: Option<(u32, Option<u32>)>,
}

/// A computation of a stream node that is no block position.
#[derive(Debug)]
pub(crate) enum PlainInfo {
    /// A default hole: the declared default, evaluated in the declaration's frame. `construction`
    /// is the node that leaves the field out.
    Default {
        hole: u32,
        node: Option<u32>,
        field: FieldRef,
        construction: u32,
    },
    /// The spreads of one stream node, with the plain properties and conditional defaults of the
    /// fields a bag can set, evaluated in the order the properties were written.
    Group {
        hole: u32,
        /// Each property entry the group evaluates: the field of the group it sets, or `None`
        /// for a spread, and its node.
        entries: Vec<(Option<u32>, u32)>,
        fields: Vec<GroupField>,
    },
}

/// A stream template with what the engine needs to instantiate it.
#[derive(Debug)]
pub(crate) struct StreamInfo {
    pub(crate) template: StreamTemplate,
    /// The namespace context each stream node gives the content placed in it.
    pub(crate) child_ns: Vec<u32>,
    /// The id each stream node takes, as an offset from the instance's base, for a node that is
    /// addressable.
    pub(crate) offsets: Vec<Option<u32>>,
    pub(crate) holes: Vec<HoleInfo>,
    pub(crate) plain: Vec<PlainInfo>,
    /// The stream holes in the order of the IR template's hole list, which a flush visits them
    /// in.
    pub(crate) order: Vec<u32>,
    /// The lowest IR hole each stream hole's source names.
    pub(crate) first: Vec<u32>,
    pub(crate) addressable: u32,
}

/// What a lazy node derives to.
#[derive(Debug)]
pub(crate) enum Stream {
    Template(Box<StreamInfo>),
    /// An authored component: its body's output goes in its place.
    Component,
}

/// How the template node of an authored component gives the component its props.
#[derive(Debug)]
pub(crate) enum Props {
    /// A node with a spread: one computation of the whole construction, since the order and
    /// precedence of a spread's entries and the plain properties are one evaluation.
    Whole,
    Holes(PropHoles),
}

/// The computations of a component's template node: one for each of its holes, in the IR
/// template's hole order, and then one for its literals and child constructions when it has any.
/// Every prop and emit is addressed by its index in the component's declaration, which is the
/// field reference the template gives and the stream field index of the component's type.
#[derive(Debug)]
pub(crate) struct PropHoles {
    /// The node's first hole in the IR template's hole list.
    pub(crate) first: u32,
    pub(crate) holes: Vec<PropHole>,
    /// The nodes of the template node's static entries and of its child constructions.
    pub(crate) fixed: Vec<u32>,
    /// What gives each prop its value, in content order.
    pub(crate) props: Vec<PropParts>,
    /// The hole that gives each emit its handler.
    pub(crate) emits: Vec<Option<u32>>,
}

impl PropHoles {
    /// The default hole that gives the prop of `parts` its value, if one does.
    pub(crate) fn default_of(&self, parts: &PropParts) -> Option<usize> {
        let hole = parts.only_hole()? as usize;
        self.holes.get(hole)?.default.then_some(hole)
    }

    /// How many computations the node has.
    pub(crate) fn computations(&self) -> usize {
        self.holes
            .len()
            .saturating_add(usize::from(!self.fixed.is_empty()))
    }
}

#[derive(Debug)]
pub(crate) struct PropHole {
    /// The hole's expression, or `NONE` for the default of a declaration in a linked module.
    pub(crate) node: u32,
    pub(crate) default: bool,
    /// For a default, whether it reads a prop declared before it: it then runs over the props.
    pub(crate) reads: bool,
    pub(crate) target: PropTarget,
    /// Whether the compiler marked the hole an alias of the cell its node reads.
    pub(crate) alias: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PropTarget {
    Prop(u32),
    Emit(u32),
}

#[derive(Debug, Default)]
pub(crate) struct PropParts {
    pub(crate) parts: Vec<PropPart>,
    /// Whether the parts are the items of the construction's content.
    pub(crate) content: bool,
}

impl PropParts {
    /// The one hole whose computation gives the prop its whole value, normalized.
    pub(crate) fn only_hole(&self) -> Option<u32> {
        match self.parts.as_slice() {
            [PropPart::Hole(hole)] => Some(*hole),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum PropPart {
    /// A hole, by its offset among the node's holes.
    Hole(u32),
    /// A literal or a child construction, by its index among the node's fixed nodes.
    Fixed(u32),
}

/// The declared field a stream field of the construction `node` of `module` is, for a record, a
/// union case or an external component; `None` for an element and for a handler property.
fn declared_field(
    program: &ProgramData,
    schema: &Schema,
    module: u32,
    node: u32,
    ty: TypeKey,
    field: u32,
) -> Option<FieldRef> {
    let linked = program.linked(module)?;
    let found = schema.get(ty).fields.get(field as usize)?;
    let by_name = |fields: &[crate::module::Field]| {
        fields
            .iter()
            .position(|declared| *declared.name == *found.name)
            .map(|index| index as u32)
    };
    match linked.module.node(node).ok()? {
        Node::Record(construct) => {
            let (module, declaration, found) = program.resolve(module, &construct.target).ok()?;
            let DeclarationKind::Record(record) = &found.kind else {
                return None;
            };
            Some(FieldRef {
                module,
                declaration,
                case: None,
                field: by_name(&record.fields)?,
            })
        }
        Node::UnionCase(construct) => {
            let (module, declaration, found) = program.resolve(module, &construct.union).ok()?;
            let DeclarationKind::Union(union) = &found.kind else {
                return None;
            };
            let case = union
                .cases
                .iter()
                .position(|case| case.name == construct.case)?;
            Some(FieldRef {
                module,
                declaration,
                case: Some(case as u32),
                field: by_name(&union.cases.get(case)?.fields)?,
            })
        }
        Node::Component(construct) => {
            let (module, declaration, found) = program.resolve(module, &construct.target).ok()?;
            let DeclarationKind::Component(component) = &found.kind else {
                return None;
            };
            Some(FieldRef {
                module,
                declaration,
                case: None,
                field: by_name(&component.props)?,
            })
        }
        _ => None,
    }
}

/// The lowest IR hole a stream hole's source names: where the hole stands in a flush's order.
fn first_hole(source: &HoleSource, ir: &NxIrTemplate) -> u32 {
    match source {
        HoleSource::Hole { hole, .. } | HoleSource::SpreadField { hole, .. } => *hole as u32,
        HoleSource::Component { tnode } | HoleSource::InlineRecord { tnode } => ir
            .nodes
            .get(*tnode)
            .map_or(u32::MAX, |tnode| tnode.hole_start),
        HoleSource::Merged(sources) => sources
            .iter()
            .map(|source| first_hole(source, ir))
            .min()
            .unwrap_or(u32::MAX),
        HoleSource::Static { .. } => u32::MAX,
    }
}

impl StreamInfo {
    fn new(
        program: &ProgramData,
        module: u32,
        schema: &Schema,
        ir: &NxIrTemplate,
        template: StreamTemplate,
    ) -> Option<StreamInfo> {
        let mut nodes = Vec::with_capacity(template.tnodes.len());
        let mut child_ns: Vec<u32> = Vec::with_capacity(template.tnodes.len());
        let mut offsets = Vec::with_capacity(template.tnodes.len());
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
            if tnode.addressable {
                offsets.push(Some(addressable));
                addressable = addressable.saturating_add(1);
            } else {
                offsets.push(None);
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
        for (index, hole) in template.holes.iter().enumerate() {
            if let Some(position) = hole.position {
                lists
                    .entry((hole.tnode, hole.field))
                    .or_default()
                    .push((position, Entry::Hole(index as u32)));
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
        let linked = program.linked(module)?;
        let mut plain: Vec<PlainInfo> = Vec::new();
        // The group of each stream node that has a spread, by stream node.
        let mut groups: HashMap<u32, u32> = HashMap::new();
        let mut holes = Vec::with_capacity(template.holes.len());
        for hole in &template.holes {
            let tnode = template.tnodes.get(hole.tnode as usize)?;
            let construction = *nodes.get(hole.tnode as usize)?;
            let ty = schema.get(tnode.ty);
            let field = ty.fields.get(hole.field as usize)?;
            let layout = match hole.position {
                Some(position) if hole.kind == hole_kind::ITEMS => {
                    let (positions, entries) = lists.get(&(hole.tnode, hole.field))?;
                    let at = positions.iter().position(|found| *found == position)?;
                    Some((Arc::clone(entries), at))
                }
                _ => None,
            };
            let declared =
                declared_field(program, schema, module, construction, tnode.ty, hole.field);
            let mut scalar = false;
            let src = match &hole.source {
                HoleSource::Hole { hole: index, .. } => {
                    let found = ir.holes.get(*index)?;
                    if found.kind == DEFAULT {
                        plain.push(PlainInfo::Default {
                            hole: *index as u32,
                            node: (found.node != NONE).then_some(found.node),
                            field: declared?,
                            construction,
                        });
                        Src::Plain {
                            plain: plain.len().saturating_sub(1) as u32,
                            at: 0,
                        }
                    } else {
                        scalar = found.extra & SCALAR != 0
                            && (found.kind == VALUE || found.kind == ITEMS)
                            && found.node != NONE;
                        Src::Block {
                            hole: *index as u32,
                            node: found.node,
                        }
                    }
                }
                HoleSource::Component { tnode } => Src::Component {
                    tnode: *tnode as u32,
                    node: ir.nodes.get(*tnode)?.node,
                },
                HoleSource::InlineRecord { tnode } => Src::Inline {
                    node: ir.nodes.get(*tnode)?.node,
                },
                HoleSource::SpreadField { .. }
                | HoleSource::Merged(_)
                | HoleSource::Static { .. } => {
                    let group = match groups.get(&hole.tnode) {
                        Some(group) => *group,
                        None => {
                            let properties: &[(Option<Arc<str>>, u32)] =
                                match linked.module.node(construction).ok()? {
                                    Node::Element(element) => &element.properties,
                                    Node::Component(construct) | Node::Record(construct) => {
                                        &construct.properties
                                    }
                                    Node::UnionCase(construct) => &construct.properties,
                                    _ => return None,
                                };
                            plain.push(PlainInfo::Group {
                                hole: first_hole(&hole.source, ir),
                                entries: properties
                                    .iter()
                                    .filter(|(name, _)| name.is_none())
                                    .map(|(_, node)| (None, *node))
                                    .collect(),
                                fields: Vec::new(),
                            });
                            let group = plain.len().saturating_sub(1) as u32;
                            groups.insert(hole.tnode, group);
                            group
                        }
                    };
                    let mut sources = Vec::new();
                    match &hole.source {
                        HoleSource::Merged(merged) => sources.extend(merged.iter()),
                        other => sources.push(other),
                    }
                    let default = sources.iter().find_map(|source| match source {
                        HoleSource::Hole { hole, .. } => {
                            let found = ir.holes.get(*hole)?;
                            (found.kind == DEFAULT).then_some((
                                *hole as u32,
                                (found.node != NONE).then_some(found.node),
                            ))
                        }
                        _ => None,
                    });
                    let PlainInfo::Group {
                        entries, fields, ..
                    } = plain.get_mut(group as usize)?
                    else {
                        return None;
                    };
                    let at = fields.len() as u32;
                    fields.push(GroupField {
                        name: Arc::from(field.name.as_str()),
                        field: declared,
                        default,
                    });
                    // The plain property that sets the field, in its place among the spreads.
                    let properties: &[(Option<Arc<str>>, u32)] =
                        match linked.module.node(construction).ok()? {
                            Node::Element(element) => &element.properties,
                            Node::Component(construct) | Node::Record(construct) => {
                                &construct.properties
                            }
                            Node::UnionCase(construct) => &construct.properties,
                            _ => return None,
                        };
                    let mut merged: Vec<(Option<u32>, u32)> = Vec::with_capacity(properties.len());
                    for (name, node) in properties {
                        match name {
                            None => merged.push((None, *node)),
                            Some(name) if **name == *field.name => merged.push((Some(at), *node)),
                            Some(_) => {
                                if let Some(found) = entries
                                    .iter()
                                    .find(|(target, found)| target.is_some() && found == node)
                                {
                                    merged.push(*found);
                                }
                            }
                        }
                    }
                    *entries = merged;
                    Src::Plain { plain: group, at }
                }
            };
            holes.push(HoleInfo {
                hint: field.declared,
                wraps: ty.kind == type_kind::ELEMENT && field.content,
                layout,
                field: declared,
                src,
                scalar,
            });
        }
        let first: Vec<u32> = template
            .holes
            .iter()
            .map(|hole| first_hole(&hole.source, ir))
            .collect();
        let mut order: Vec<u32> = (0..template.holes.len() as u32).collect();
        order.sort_by_key(|index| first.get(*index as usize).copied().unwrap_or(u32::MAX));
        Some(StreamInfo {
            template,
            child_ns,
            offsets,
            holes,
            plain,
            first,
            order,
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
    /// The index of the field named `name`, which is at or after `from` in a record that holds
    /// its fields in the type's order; before it in one that does not.
    fn at_or_after(&self, from: usize, name: &str) -> Option<usize> {
        let named = |(index, found): (usize, &Arc<str>)| (**found == *name).then_some(index);
        let fields = self.names.iter().enumerate();
        fields
            .clone()
            .skip(from)
            .find_map(named)
            .or_else(|| fields.take(from).find_map(named))
    }
}

/// What a session keeps of a program between calls beside its live tree: the schema with the
/// element types its output has used, the templates derived outside the HTML namespace, and what
/// is found once for a node of the program, so that no later call resolves a name for it: how
/// each component template node gives its props, and the slots each lazy node reads.
#[derive(Debug, Clone)]
pub(crate) struct Caches {
    pub(crate) schema: Arc<Schema>,
    streams: HashMap<Key, Arc<Stream>>,
    derived: HashSet<(u32, u32, u32)>,
    props: HashMap<(u32, u32, u32), Arc<Props>>,
    captures: Captures,
}

impl Caches {
    /// How many entries a copy of the caches copies.
    pub(crate) fn entries(&self) -> usize {
        [
            self.streams.len(),
            self.derived.len(),
            self.props.len(),
            self.captures.len(),
        ]
        .iter()
        .sum()
    }
}

/// The computation running: the scope it runs in, the cell each slot of its frame was read from,
/// and the cells it read beside its frame.
struct Running {
    scope: ScopeRef,
    origins: Vec<Option<CellRef>>,
    extra: Vec<CellRef>,
}

/// The frame of a scope: its slots, the cell each was bound from, and the slots of the owner's
/// state when the frame is a component body's.
pub(crate) struct Framed {
    pub(crate) frame: Frame,
    pub(crate) origins: Vec<Option<CellRef>>,
    pub(crate) state: std::ops::Range<usize>,
}

/// What one run of a computation read.
#[derive(Debug, Default)]
pub(crate) struct Reads {
    pub(crate) cells: Vec<CellRef>,
    pub(crate) inputs: Arc<[Input]>,
    /// Whether a read met an override of the environment of the place, which no input stands for.
    pub(crate) overridden: bool,
    /// Whether the run captured the overrides written around it.
    pub(crate) captured: bool,
}

/// What a call leaves: the live tree, the caches, the ops it wrote, the id runs it let go of and
/// what it spent.
#[derive(Debug)]
pub(crate) struct Finished {
    pub(crate) live: Live,
    pub(crate) caches: Caches,
    pub(crate) ops: Vec<SOp>,
    pub(crate) released: Vec<(u32, u32)>,
    pub(crate) links: Vec<Link>,
    pub(crate) item_failures: Vec<(u32, crate::NxIrRuntimeError)>,
    pub(crate) fuel: u64,
    /// What the build of a reload found, when the call was one.
    pub(crate) reload: Option<Box<super::reload::Build>>,
    #[cfg(feature = "metered")]
    pub(crate) counts: Vec<(Site, super::meter::Event, u64)>,
}

/// One call of a session, or one render.
pub(crate) struct Engine<'p> {
    pub(crate) program: &'p ProgramData,
    pub(crate) statics: &'p Statics,
    pub(crate) options: &'p SessionOptions,
    metering: Metering,
    pub(crate) schema: RefCell<Arc<Schema>>,
    /// The derivations made so far, and the templates and namespaces they were made for.
    streams: RefCell<HashMap<Key, Arc<Stream>>>,
    derived: RefCell<HashSet<(u32, u32, u32)>>,
    tables: RefCell<HashMap<TypeKey, Rc<TypeTable>>>,
    /// How each component template node gives its props, by module, template and node.
    props: RefCell<HashMap<(u32, u32, u32), Arc<Props>>>,
    /// The slots each lazy node reads, in ascending order.
    captures: RefCell<Captures>,
    /// How many forcings are under way: a forced construction is evaluated as ordinary
    /// evaluation evaluates it, at every depth.
    forcing: Cell<u32>,
    /// The namespace context of the instantiation whose nodes are being evaluated.
    key_ns: Cell<u32>,
    pub(crate) live: RefCell<Live>,
    /// The ops of the batch being written, the nodes it detached and the id runs they held.
    pub(crate) ops: RefCell<Vec<SOp>>,
    pub(crate) frees: RefCell<Vec<u32>>,
    pub(crate) released: RefCell<Vec<(u32, u32)>>,
    /// The node id runs the call took, in order.
    pub(crate) taken: RefCell<Vec<(u32, u32)>>,
    /// The runs taken for content that failed and was put back: no op names them, and they
    /// are released when the batch is written.
    pub(crate) orphans: RefCell<Vec<(u32, u32)>>,
    /// The `ITEM_INDEX` ops of the batch, in visit order, and the realized items it releases,
    /// each by its chain of ids.
    pub(crate) item_index: RefCell<Vec<SOp>>,
    pub(crate) item_release: RefCell<Vec<Arc<[u32]>>>,
    /// The element fields whose value the call changed, by node and field.
    pub(crate) touched: RefCell<HashSet<(u32, u32)>>,
    /// The session's stream tables, handler table and marks, lent for the call. Every write of them
    /// is journaled, so a guarded step that fails, and a call that fails, undoes its own.
    pub(crate) journaled: Rc<RefCell<Journaled>>,
    /// The same fields in the order they were first changed, so a guarded step that fails
    /// takes back the ones it added.
    pub(crate) touched_log: RefCell<Vec<(u32, u32)>>,
    /// What keys the records of each type a list of realized items held in this call, by the
    /// module of the list's template and the type's name.
    pub(crate) item_keys: RefCell<ItemKeys>,
    /// The realized items that failed in the flush, in visit order.
    pub(crate) item_failures: RefCell<Vec<(u32, crate::NxIrRuntimeError)>>,
    current: RefCell<Option<Running>>,
    /// The records the call replaced or dropped: the computation, the inputs its record held
    /// and the inputs it holds now, for the reverse indexes of the kept results.
    pub(crate) links: RefCell<Vec<Link>>,
    /// The items of leaves being placed, innermost last.
    pub(crate) placing: RefCell<Vec<super::identity::Placing>>,
    /// The construction being placed to be held directly at a block position: its parent and
    /// what the slot made for it keeps, which the first slot made under the parent takes.
    pub(crate) holding: RefCell<Option<(At, Arc<super::live::Held>)>>,
    /// The held records [`Self::share_held`] gave last, by a round of four: most positions of
    /// one list are alike.
    shared_held: RefCell<([Option<Arc<super::live::Held>>; 4], usize)>,
    /// The per-slot bounds a chain of levels is held to (D10, *References to a level*).
    pub(crate) fold_bounds: FoldBounds,
    /// For a build of the rebuild model: the state each component instance starts with, by its
    /// identity path, in place of its defaults.
    pub(crate) seed: RefCell<Option<HashMap<Vec<super::identity::Step>, Vec<Value>>>>,
    /// Whether every use of a top-level value evaluates it, with no result kept or reused: the
    /// rebuild model's build, which so owes nothing to the rules for sharing a result.
    pub(crate) fresh: Cell<bool>,
    /// For the build of a reload: the state of the old program's tree by reload path, and what
    /// the build has matched and reset so far.
    pub(crate) reload: RefCell<Option<Box<super::reload::Build>>>,
    /// The environment of the computation running, as `$env` entries, outermost first, and how
    /// many entries of what a handler would capture now were captured before it started. A
    /// fragment that is data takes its environment from the two.
    scope: RefCell<(Value, usize)>,
    /// The handlers the call placed, in the order it placed them.
    #[cfg(test)]
    pub(crate) handlers: RefCell<Vec<Arc<crate::value::Handler>>>,
}

pub(crate) fn internal<T>(message: impl Into<String>) -> Result<T> {
    fail(TEMPLATES, message)
}

/// The key descriptor of each record type name, as the module of a template function sees it.
pub(crate) type ItemKeys = HashMap<(u32, Arc<str>), Option<Arc<super::items::KeyInfo>>>;

impl<'p> Engine<'p> {
    /// The statics of a program, and the caches a new session starts with.
    pub(crate) fn caches(program: &'p ProgramData) -> Result<Caches> {
        let statics = Self::statics(program)?;
        Ok(Caches {
            schema: Arc::new(statics.schema.clone()),
            streams: HashMap::new(),
            derived: HashSet::new(),
            props: HashMap::new(),
            captures: HashMap::new(),
        })
    }

    fn statics(program: &'p ProgramData) -> Result<&'p Statics> {
        match program.statics.get_or_init(|| Statics::build(program)) {
            Ok(statics) => Ok(statics),
            Err(error) => Err(error.clone()),
        }
    }

    pub(crate) fn new(
        program: &'p ProgramData,
        options: &'p SessionOptions,
        caches: Caches,
        live: Live,
        journaled: Rc<RefCell<Journaled>>,
    ) -> Result<Engine<'p>> {
        Ok(Engine {
            program,
            statics: Self::statics(program)?,
            options,
            metering: Metering::new(options.max_fuel, Site::new(0, SiteKind::Value, 0)),
            schema: RefCell::new(caches.schema),
            streams: RefCell::new(caches.streams),
            derived: RefCell::new(caches.derived),
            tables: RefCell::new(HashMap::new()),
            props: RefCell::new(caches.props),
            captures: RefCell::new(caches.captures),
            forcing: Cell::new(0),
            key_ns: Cell::new(namespace::HTML),
            live: RefCell::new(live),
            ops: RefCell::new(Vec::new()),
            frees: RefCell::new(Vec::new()),
            released: RefCell::new(Vec::new()),
            taken: RefCell::new(Vec::new()),
            orphans: RefCell::new(Vec::new()),
            item_index: RefCell::new(Vec::new()),
            item_release: RefCell::new(Vec::new()),
            touched: RefCell::new(HashSet::new()),
            touched_log: RefCell::new(Vec::new()),
            journaled,
            item_keys: RefCell::new(HashMap::new()),
            item_failures: RefCell::new(Vec::new()),
            current: RefCell::new(None),
            links: RefCell::new(Vec::new()),
            placing: RefCell::new(Vec::new()),
            holding: RefCell::new(None),
            shared_held: RefCell::new((Default::default(), 0)),
            fold_bounds: FoldBounds::current(),
            seed: RefCell::new(None),
            fresh: Cell::new(false),
            reload: RefCell::new(None),
            scope: RefCell::new((Value::empty(), 0)),
            #[cfg(test)]
            handlers: RefCell::new(Vec::new()),
        })
    }

    pub(crate) fn metering(&self) -> &Metering {
        &self.metering
    }

    /// What the call leaves: the live tree, the caches, the ops it wrote and what it spent.
    pub(crate) fn finish(self) -> Finished {
        let mut frees = self.frees.into_inner();
        frees.sort_unstable();
        frees.dedup();
        let mut ops = self.ops.into_inner();
        ops.extend(self.item_index.into_inner());
        // A released item's nested items come before it, and siblings in ascending id.
        let mut releases = self.item_release.into_inner();
        releases.sort_by(|left, right| {
            let shared = left.len().min(right.len());
            left.get(..shared)
                .cmp(&right.get(..shared))
                .then(right.len().cmp(&left.len()))
        });
        ops.extend(
            releases
                .iter()
                .filter_map(|chain| chain.last().copied())
                .map(SOp::ItemRelease),
        );
        ops.extend(frees.into_iter().map(SOp::Free));
        Finished {
            live: self.live.into_inner(),
            caches: Caches {
                schema: self.schema.into_inner(),
                streams: self.streams.into_inner(),
                derived: self.derived.into_inner(),
                props: self.props.into_inner(),
                captures: self.captures.into_inner(),
            },
            ops,
            released: {
                let mut released = self.released.into_inner();
                released.extend(self.orphans.into_inner());
                released
            },
            links: self.links.into_inner(),
            item_failures: self.item_failures.into_inner(),
            fuel: self.metering.spent(),
            reload: self.reload.into_inner(),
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
            Class::Lazy { template, tnode } => {
                Some(self.fragment(machine, cx, frame, index, template, tnode))
            }
            // A block position is reached by the engine's own walk. The evaluator reaches one
            // only inside a computation that evaluates it whole, which is no event.
            Class::Plain | Class::Hole { .. } | Class::Block => None,
        }
    }

    pub(crate) fn class_of(&self, module: u32, node: u32) -> Class {
        self.statics.class(module, node)
    }

    /// The fragment a lazy node yields: what it constructs, the scope it is made in, the slots
    /// its nodes read that are no cells of that scope, as they stand, and the overrides written
    /// around it. A fragment that is data, a record or a union case, also takes the whole
    /// environment it is made in.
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
        // What the fragment holds of the overrides around it is read only by a handler or a
        // markup formula made inside it: a construction that can make neither captures nothing.
        let around = machine.overrides_around();
        // The fragment belongs to the scope that made it, whatever it holds.
        machine.made_scoped.set(true);
        if self.statics.captures(self.program, cx.module, index) {
            machine.captured.set(true);
        }
        let environment = if is_data {
            // Data holds the whole environment it was made in, which no input stands for.
            machine.made_data.set(true);
            self.made_in(&around)
        } else {
            Value::empty()
        };
        let slots = self.slots(machine, cx.module, index);
        let current = self.current.borrow();
        // In the computation's own frame a slot that is a cell of the scope is read from there
        // when a hole runs, and is no capture.
        let through = current.is_some() && machine.is_render_frame(frame);
        let origins: &[Option<CellRef>] = match &*current {
            Some(running) if through => &running.origins,
            _ => &[],
        };
        let mut captured: Frame = Vec::new();
        for slot in slots.iter() {
            let slot = *slot as usize;
            if matches!(origins.get(slot), Some(Some(_))) {
                continue;
            }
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
            scope: current.as_ref().map(|running| running.scope),
            through,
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

    /// A held record that keeps no fragment (D10) alike in every field to `held`: one given
    /// before, which is shared, since a write of a shared record copies it first; or `held`,
    /// kept to share from here. So the positions of the rows of one list, which read nothing and
    /// keep no fragment, hold one record.
    pub(crate) fn share_held(&self, held: super::live::Held) -> Arc<super::live::Held> {
        let mut shared = self.shared_held.borrow_mut();
        let empty = |comp: &super::live::Comp| {
            comp.cells.is_empty()
                && comp.inputs.is_empty()
                && comp.verified == 0
                && !comp.overridden
                && !comp.captured
                && comp.sources.is_empty()
                && comp.around == 0
        };
        if held.value.is_none() && empty(&held.comp) {
            for found in shared.0.iter().flatten() {
                if found.value.is_none()
                    && empty(&found.comp)
                    && found.ctx == held.ctx
                    && found.listed == held.listed
                    && found.within == held.within
                {
                    return Arc::clone(found);
                }
            }
        }
        let held = Arc::new(held);
        let next = shared.1;
        if let Some(entry) = shared.0.get_mut(next) {
            *entry = Some(Arc::clone(&held));
        }
        shared.1 = next.wrapping_add(1) & 3;
        held
    }

    /// The fragment held at `at`, a level or an own part: the one its held record keeps, or the
    /// one its `Made` gives again (D10), with call depth 0 and no deferred node, as every held
    /// construction's fragment has.
    pub(crate) fn held_value(&self, live: &Live, at: At) -> Option<Value> {
        let held = live.held_at(at)?;
        if let Some(value) = &held.value {
            return Some(value.clone());
        }
        let made = live.made_at(at)?;
        let node = self
            .program
            .linked(made.module)
            .and_then(|linked| linked.module.node(made.node).ok())?;
        let type_name: Arc<str> = match node {
            Node::Element(element) => Arc::clone(&element.tag),
            Node::Component(construct) | Node::Record(construct) => {
                Arc::clone(&construct.target.name)
            }
            Node::UnionCase(construct) => {
                Arc::from(format!("{}.{}", construct.union.name, construct.case))
            }
            _ => return None,
        };
        Some(Value::Fragment(Arc::new(Fragment {
            module: made.module,
            declaration: made.declaration,
            depth: 0,
            node: made.node,
            template: made.template,
            tnode: made.tnode,
            type_name,
            frame: Vec::new(),
            around: made.around.clone(),
            environment: made.environment.clone(),
            stamps: Vec::new(),
            ns: (made.tnode != 0).then_some(made.ns),
            deferred: None,
            scope: live.creator_at(at),
            through: true,
        })))
    }

    /// Runs `work` as no computation: what it makes belongs to no scope and what it reads is
    /// recorded nowhere.
    pub(crate) fn outside<T>(&self, work: impl FnOnce() -> Result<T>) -> Result<T> {
        let outer = self.current.take();
        let result = work();
        self.current.replace(outer);
        result
    }

    /// The stream field index and declared type of each field of a record of type `key`, in the
    /// record's order, and whether the type is a node's.
    pub(crate) fn data_fields(
        &self,
        key: TypeKey,
        name: &str,
        record: &Record,
    ) -> Result<(Vec<(u32, Declared)>, bool)> {
        let table = self.table(key);
        let mut out = Vec::with_capacity(record.fields.len());
        // A record holds its fields in its type's order, so the record and the table are walked
        // side by side.
        let mut next = 0usize;
        for (field, _) in &record.fields {
            let Some(index) = table.at_or_after(next, field) else {
                return internal(format!("{name} has no field {field}."));
            };
            next = index.saturating_add(1);
            let hint = if &**field == ENV_FIELD {
                Declared::Any
            } else {
                table.declared.get(index).copied().unwrap_or(Declared::Any)
            };
            out.push((index as u32, hint));
        }
        Ok((out, table.is_node))
    }

    /// The scope of the computation running, which a handler made now belongs to.
    pub(crate) fn scope_now(&self) -> Option<ScopeRef> {
        self.current.borrow().as_ref().map(|running| running.scope)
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

    /// The frame a fragment's nodes are evaluated in: its captures, and under them the cells of
    /// the scope it was made in, as they stand. The computation running takes a read of each
    /// such cell the fragment's nodes read.
    fn fragment_frame(&self, machine: &Machine<'p>, fragment: &Fragment) -> Result<Frame> {
        let mut frame = fragment.frame.clone();
        let scope = match fragment.scope {
            Some(scope) if fragment.through => scope,
            _ => return Ok(frame),
        };
        if !self.live.borrow().alive(scope) {
            return internal("A fragment outlived the scope it was made in.");
        }
        let framed = self.frame_of(scope)?;
        let slots = self.slots(machine, fragment.module, fragment.node);
        let mut current = self.current.borrow_mut();
        for slot in slots.iter() {
            let slot = *slot as usize;
            if matches!(frame.get(slot), Some(Some(_))) {
                continue;
            }
            if let Some(Some(value)) = framed.frame.get(slot) {
                bind(&mut frame, slot, value.clone())?;
                if let (Some(running), Some(Some(cell))) =
                    (current.as_mut(), framed.origins.get(slot))
                {
                    running.extra.push(*cell);
                }
            }
        }
        Ok(frame)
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
        let mut frame = self.fragment_frame(machine, &fragment)?;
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
    pub(crate) fn stream(
        &self,
        module: u32,
        template: u32,
        tnode: u32,
        ns: u32,
    ) -> Result<Arc<Stream>> {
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
            let derived = derive(
                Arc::make_mut(&mut self.schema.borrow_mut()),
                artifact,
                ir,
                ns,
            )
            .map_err(|error| template_error(&identity, error.0))?;
            register(
                self.program,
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

    pub(crate) fn element_type(&self, ns: u32, tag: &str) -> TypeKey {
        if let Some(key) = self.schema.borrow().find_element_type(ns, tag) {
            return key;
        }
        Arc::make_mut(&mut self.schema.borrow_mut()).element_type(ns, tag)
    }

    pub(crate) fn element_field(&self, key: TypeKey, name: &str) -> u32 {
        if let Some(index) = self.schema.borrow().get(key).field_index(name) {
            return index;
        }
        Arc::make_mut(&mut self.schema.borrow_mut()).element_field(key, name)
    }

    /// How the component template node `tnode` of template `template` of `module`, whose
    /// construction is `node`, gives its props: found once for the node.
    pub(crate) fn props_of(
        &self,
        machine: &Machine<'p>,
        cx: Cx,
        template: u32,
        tnode: u32,
        node: u32,
    ) -> Result<Arc<Props>> {
        let key = (cx.module, template, tnode);
        if let Some(found) = self.props.borrow().get(&key) {
            return Ok(Arc::clone(found));
        }
        let props = Arc::new(
            self.derive_props(machine, cx, template, tnode, node)?
                .map_or(Props::Whole, Props::Holes),
        );
        self.props.borrow_mut().insert(key, Arc::clone(&props));
        Ok(props)
    }

    /// The computations of a component's template node, or `None` when its props are one
    /// evaluation.
    fn derive_props(
        &self,
        machine: &Machine<'p>,
        cx: Cx,
        template: u32,
        tnode: u32,
        node: u32,
    ) -> Result<Option<PropHoles>> {
        let Some((_, ir)) = self.statics.template(cx.module, template) else {
            return Ok(None);
        };
        let Some(found) = ir.nodes.get(tnode as usize) else {
            return Ok(None);
        };
        let Node::Component(construct) = machine.node(cx, node)? else {
            return internal("A component's template node is no component construction.");
        };
        let (module, _, declaration) = machine.resolve(cx, node, &construct.target)?;
        let DeclarationKind::Component(component) = &declaration.kind else {
            return internal("A component construction names no component.");
        };
        let content = component
            .props
            .iter()
            .position(|field| field.is_content)
            .filter(|_| !construct.content.is_empty());
        let mut parts: Vec<Vec<(u32, PropPart)>> = vec![Vec::new(); component.props.len()];
        let mut emits: Vec<Option<u32>> = vec![None; component.emits.len()];
        let mut holes = Vec::with_capacity(found.hole_count as usize);
        let listed = ir
            .holes
            .iter()
            .skip(found.hole_start as usize)
            .take(found.hole_count as usize);
        for (offset, hole) in listed.enumerate() {
            let offset = offset as u32;
            let mut reads = false;
            let handler = hole.field != NONE && hole.field & HANDLER_FIELD != 0;
            let index = hole.field & !HANDLER_FIELD;
            let target = match hole.kind {
                VALUE if handler => {
                    let Some(emit) = emits.get_mut(index as usize) else {
                        return Ok(None);
                    };
                    *emit = Some(offset);
                    PropTarget::Emit(index)
                }
                VALUE | ITEMS | DEFAULT if !handler => {
                    let (Some(field), Some(entries)) = (
                        component.props.get(index as usize),
                        parts.get_mut(index as usize),
                    ) else {
                        return Ok(None);
                    };
                    if hole.kind == DEFAULT {
                        // A default reads only props declared before it, and one a spread may
                        // set is evaluated only when none did.
                        let Some(default) =
                            (hole.node != NONE).then_some(hole.node).or(field.default)
                        else {
                            return Ok(None);
                        };
                        let slots = machine.slots_read(module, default);
                        if hole.extra != 0 || slots.iter().any(|(slot, _)| *slot >= index) {
                            return Ok(None);
                        }
                        reads = !slots.is_empty();
                    }
                    entries.push((hole.position, PropPart::Hole(offset)));
                    PropTarget::Prop(index)
                }
                _ => return Ok(None),
            };
            holes.push(PropHole {
                node: hole.node,
                default: hole.kind == DEFAULT,
                reads,
                target,
                alias: hole.kind == VALUE && !handler && hole.extra & ALIAS != 0,
            });
        }
        let mut fixed = Vec::new();
        let statics = ir
            .statics
            .iter()
            .skip(found.static_start as usize)
            .take(found.static_count as usize)
            .map(|entry| (entry.field, entry.position, entry.node));
        let children = ir
            .nodes
            .iter()
            .filter(|child| child.parent == tnode)
            .map(|child| (child.field, child.position, child.node));
        for (field, position, node) in statics.chain(children) {
            let Some(entries) = parts.get_mut(field as usize) else {
                return Ok(None);
            };
            entries.push((position, PropPart::Fixed(fixed.len() as u32)));
            fixed.push(node);
        }
        let mut props = Vec::with_capacity(parts.len());
        for (index, mut entries) in parts.into_iter().enumerate() {
            let content = content == Some(index);
            if entries.len() > 1 && !content {
                return Ok(None);
            }
            entries.sort_by_key(|(position, _)| *position);
            props.push(PropParts {
                parts: entries.into_iter().map(|(_, part)| part).collect(),
                content,
            });
        }
        Ok(Some(PropHoles {
            first: found.hole_start,
            holes,
            fixed,
            props,
            emits,
        }))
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

    // --------------------------------------------------------------------------------- scopes

    /// The scope a computation of the block or row `id` runs in: the nearest row, template
    /// instance or component body at or above it, or the root.
    pub(crate) fn scope_at(&self, id: Id) -> ScopeRef {
        self.scope_at_place(At::own(id))
    }

    /// The scope a computation at `at` runs in: a level's body, or the nearest row, template
    /// instance, component body or level body at or above a slot's own part, or the root.
    pub(crate) fn scope_at_place(&self, at: At) -> ScopeRef {
        let live = self.live.borrow();
        let mut at = at;
        loop {
            if at.is_level() {
                return live.scope_ref_at(at, true);
            }
            let Some(slot) = live.get(at.id) else {
                return live.scope_ref(ROOT, true);
            };
            match &slot.kind {
                Kind::Row(_) | Kind::Realized(_) => return live.scope_ref(at.id, true),
                Kind::Instance(_) => return live.scope_ref(at.id, false),
                Kind::Component(_) => return live.scope_ref(at.id, true),
                Kind::Root(_) => return live.scope_ref(ROOT, true),
                Kind::Block(_) | Kind::Reserved => {}
            }
            match live.up(at) {
                Some(next) => at = next,
                None => return live.scope_ref(ROOT, true),
            }
        }
    }

    /// The frame of a scope: each slot the scope binds, innermost first, down to the component
    /// body, the root or a fragment made in a frame of its own.
    pub(crate) fn frame_of(&self, scope: ScopeRef) -> Result<Framed> {
        let live = self.live.borrow();
        let mut frame: Frame = Vec::new();
        let mut origins: Vec<Option<CellRef>> = Vec::new();
        let mut state = 0..0;
        let mut put =
            |frame: &mut Frame, slot: u32, cell: &LiveCell, origin: CellRef| -> Result<()> {
                let slot = slot as usize;
                if matches!(frame.get(slot), Some(Some(_))) {
                    return Ok(());
                }
                bind(frame, slot, cell.value.clone())?;
                if origins.len() <= slot {
                    origins.resize(slot.saturating_add(1), None);
                }
                if let Some(entry) = origins.get_mut(slot) {
                    *entry = Some(origin);
                }
                Ok(())
            };
        let mut scope = scope;
        loop {
            let id = scope.id;
            let Some(slot) = live.get(id) else {
                return internal("A scope of the live tree is gone.");
            };
            let place = At {
                id,
                level: scope.level,
            };
            if let Some(level) = live.level(place) {
                let component = &level.component;
                if scope.body {
                    for (index, cell) in component.props.iter().enumerate() {
                        let origin = live.prop_ref(place, index as u32);
                        let cell = match component.aliases.get(index) {
                            Some(Some(source)) => match live.cell(*source) {
                                Some(found) => found,
                                None => return internal("An alias's cell is gone."),
                            },
                            _ => cell,
                        };
                        put(&mut frame, index as u32, cell, origin)?;
                    }
                    break;
                }
                let Some(made) = &component.made else {
                    break;
                };
                for (index, (slot, cell)) in made.captures.iter().enumerate() {
                    put(
                        &mut frame,
                        *slot,
                        cell,
                        live.capture_ref(place, index as u32),
                    )?;
                }
                match live.creator_at(place) {
                    Some(creator) if made.through => scope = creator,
                    _ => break,
                }
                continue;
            }
            match &slot.kind {
                Kind::Root(root) => {
                    for (index, (slot, cell)) in root.args.iter().enumerate() {
                        put(&mut frame, *slot, cell, CellRef::Arg(index as u32))?;
                    }
                    break;
                }
                Kind::Realized(realized) => {
                    for (index, (slot, cell)) in realized.args.iter().enumerate() {
                        put(&mut frame, *slot, cell, CellRef::Param(id, index as u32))?;
                    }
                    break;
                }
                Kind::Row(row) => {
                    put(&mut frame, row.item_slot, &row.item, CellRef::Item(id))?;
                    if let Some(index_slot) = row.index_slot {
                        put(&mut frame, index_slot, &row.index, CellRef::Index(id))?;
                    }
                    let Some(parent) = slot.parent else {
                        break;
                    };
                    drop(live);
                    let scope = self.scope_at(parent);
                    return self.frame_under(scope, frame, origins, state);
                }
                Kind::Component(component) if scope.body => {
                    for (index, cell) in component.props.iter().enumerate() {
                        // An alias reads the cell its hole's node reads.
                        // The source may itself be a prop cell of the placement above.
                        let origin = live.prop_ref(At::own(id), index as u32);
                        let cell = match component.aliases.get(index) {
                            Some(Some(source)) => match live.cell(*source) {
                                Some(found) => found,
                                None => return internal("An alias's cell is gone."),
                            },
                            _ => cell,
                        };
                        put(&mut frame, index as u32, cell, origin)?;
                    }
                    let first = component.props.len();
                    for (index, cell) in component.state.iter().enumerate() {
                        put(
                            &mut frame,
                            first.saturating_add(index) as u32,
                            cell,
                            CellRef::State(id, index as u32),
                        )?;
                    }
                    state = first..first.saturating_add(component.state.len());
                    break;
                }
                Kind::Component(_) | Kind::Instance(_) => {
                    let Some(made) = live.made(id) else {
                        break;
                    };
                    for (index, (slot, cell)) in made.captures.iter().enumerate() {
                        put(&mut frame, *slot, cell, CellRef::Capture(id, index as u32))?;
                    }
                    match live.creator_at(At::own(id)) {
                        Some(creator) if made.through => scope = creator,
                        _ => break,
                    }
                }
                Kind::Block(_) | Kind::Reserved => return internal("A block is no scope."),
            }
        }
        Ok(Framed {
            frame,
            origins,
            state,
        })
    }

    /// The rest of a frame: the slots `scope` and the scopes under it bind that `frame` does not
    /// hold yet.
    fn frame_under(
        &self,
        scope: ScopeRef,
        mut frame: Frame,
        mut origins: Vec<Option<CellRef>>,
        state: std::ops::Range<usize>,
    ) -> Result<Framed> {
        let under = self.frame_of(scope)?;
        for (slot, value) in under.frame.into_iter().enumerate() {
            let Some(value) = value else {
                continue;
            };
            if matches!(frame.get(slot), Some(Some(_))) {
                continue;
            }
            bind(&mut frame, slot, value)?;
            if origins.len() <= slot {
                origins.resize(slot.saturating_add(1), None);
            }
            if let (Some(entry), Some(origin)) = (origins.get_mut(slot), under.origins.get(slot)) {
                *entry = *origin;
            }
        }
        Ok(Framed {
            frame,
            origins,
            state: if state.is_empty() { under.state } else { state },
        })
    }

    /// The component instance whose body, or a function it called, made the scope: the owner of
    /// a handler made there. `None` for the root.
    pub(crate) fn owner_of(&self, scope: ScopeRef) -> Option<At> {
        let mut scope = scope;
        loop {
            let next = {
                let live = self.live.borrow();
                if !live.alive(scope) {
                    return None;
                }
                let place = At {
                    id: scope.id,
                    level: scope.level,
                };
                if place.is_level() {
                    if scope.body {
                        return Some(place);
                    }
                    live.creator_at(place)?
                } else {
                    let slot = live.get(scope.id)?;
                    match &slot.kind {
                        Kind::Root(_) | Kind::Block(_) | Kind::Realized(_) | Kind::Reserved => {
                            return None
                        }
                        Kind::Component(_) if scope.body => return Some(place),
                        Kind::Component(_) | Kind::Instance(_) => {
                            live.creator_at(At::own(scope.id))?
                        }
                        Kind::Row(_) => {
                            let parent = slot.parent?;
                            drop(live);
                            self.scope_at(parent)
                        }
                    }
                }
            };
            scope = next;
        }
    }

    /// The realized item whose function body, outside any component, made the scope: where a
    /// handler made there runs. `None` for any other scope.
    pub(crate) fn item_of(&self, scope: ScopeRef) -> Option<Id> {
        let mut scope = scope;
        loop {
            let next = {
                let live = self.live.borrow();
                if !live.alive(scope) {
                    return None;
                }
                let place = At {
                    id: scope.id,
                    level: scope.level,
                };
                if place.is_level() {
                    if scope.body {
                        return None;
                    }
                    live.creator_at(place)?
                } else {
                    let slot = live.get(scope.id)?;
                    match &slot.kind {
                        Kind::Realized(_) => return Some(scope.id),
                        Kind::Root(_) | Kind::Block(_) | Kind::Reserved => return None,
                        Kind::Component(_) if scope.body => return None,
                        Kind::Component(_) | Kind::Instance(_) => {
                            live.creator_at(At::own(scope.id))?
                        }
                        Kind::Row(_) => {
                            let parent = slot.parent?;
                            drop(live);
                            self.scope_at(parent)
                        }
                    }
                }
            };
            scope = next;
        }
    }

    /// The environment of the position of `child`, a slot's own part or a level, as `$env`
    /// entries, outermost first: the provide scopes, the stamps of the template instances and
    /// the layers of the component instances and levels above it. `own` is whether the layers of
    /// `child` itself are among them, as they are for the holes of an instance and the body of a
    /// component.
    pub(crate) fn environment_of(&self, child: At, own: bool) -> Value {
        let at = if own {
            Some(child)
        } else {
            self.live.borrow().up(child)
        };
        self.environment_under(at, child)
    }

    /// The environment of a position under `at` whose content is `below`: the walk of
    /// [`environment_of`](Self::environment_of) from `at` up. A level reads as the stateless
    /// component slot it folds.
    pub(crate) fn environment_under(&self, at: Option<At>, below: At) -> Value {
        let live = self.live.borrow();
        // Innermost first, each layer's entries in order.
        let mut layers: Vec<&[Value]> = Vec::new();
        let mut whole: Option<&Value> = None;
        let mut below = below;
        let mut at = at;
        while let Some(pos) = at {
            let Some(slot) = live.get(pos.id) else {
                break;
            };
            if let Some(level) = live.level(pos) {
                if Live::level_body(pos, below) {
                    layers.push(&level.component.carried);
                }
                if let Some(made) = &level.component.made {
                    layers.push(&made.stamps);
                }
                below = pos;
                at = live.up(pos);
                continue;
            }
            let body_of = |body: &Option<Id>| *body == Some(below.id) && below.id != pos.id;
            match &slot.kind {
                Kind::Block(block) => {
                    if let BlockKind::Provide { entries, body, .. } = &block.kind {
                        if body_of(body) {
                            for entry in entries.iter().rev() {
                                layers.push(entry);
                            }
                        }
                    }
                }
                Kind::Instance(instance) => {
                    layers.push(&instance.made.stamps);
                    if instance.made.is_data {
                        whole = Some(&instance.made.environment);
                        break;
                    }
                }
                Kind::Component(component) => {
                    // The body reads the layers a descriptor carried; the computations of the
                    // component's own template node do not.
                    if body_of(&component.body) {
                        layers.push(&component.carried);
                    }
                    if let Some(made) = &component.made {
                        layers.push(&made.stamps);
                    }
                }
                Kind::Row(_) | Kind::Root(_) | Kind::Realized(_) | Kind::Reserved => {}
            }
            below = pos;
            at = live.up(pos);
        }
        let mut entries: Vec<Value> = match whole {
            Some(Value::Seq(items)) => items.to_vec(),
            _ => Vec::new(),
        };
        for layer in layers.iter().rev() {
            entries.extend(layer.iter().cloned());
        }
        if entries.is_empty() {
            Value::empty()
        } else {
            Value::seq(entries)
        }
    }

    /// The overrides written around the position of `child`, which a handler or a fragment
    /// made there captures before the provides its own computation evaluates: the around of the
    /// fragment whose instance the position is in, then the provide scopes between the two. A
    /// component's body, and a level's, starts from nothing.
    pub(crate) fn around_of(&self, child: At, own: bool) -> Value {
        let at = if own {
            Some(child)
        } else {
            self.live.borrow().up(child)
        };
        self.around_under(at, child)
    }

    /// The overrides written around a position under `at` whose content is `below`: the walk of
    /// [`around_of`](Self::around_of) from `at` up.
    pub(crate) fn around_under(&self, at: Option<At>, below: At) -> Value {
        let live = self.live.borrow();
        let mut layers: Vec<&[Value]> = Vec::new();
        let mut base: Option<&Value> = None;
        let mut item: Option<Id> = None;
        let mut below = below;
        let mut at = at;
        while let Some(pos) = at {
            let Some(slot) = live.get(pos.id) else {
                break;
            };
            if let Some(level) = live.level(pos) {
                if !Live::level_body(pos, below) {
                    base = level.component.made.as_ref().map(|made| &made.around);
                }
                break;
            }
            let body_of = |body: &Option<Id>| *body == Some(below.id) && below.id != pos.id;
            match &slot.kind {
                Kind::Block(block) => {
                    if let BlockKind::Provide { entries, body, .. } = &block.kind {
                        if body_of(body) {
                            for entry in entries.iter().rev() {
                                layers.push(entry);
                            }
                        }
                    }
                }
                Kind::Instance(instance) => {
                    base = Some(&instance.made.around);
                    break;
                }
                Kind::Component(component) => {
                    if !body_of(&component.body) {
                        base = component.made.as_ref().map(|made| &made.around);
                    }
                    break;
                }
                Kind::Row(_) | Kind::Reserved => {}
                Kind::Realized(_) => {
                    item = Some(pos.id);
                    break;
                }
                Kind::Root(_) => break,
            }
            below = pos;
            at = live.up(pos);
        }
        // A realized item's function body starts from the whole environment of the item's
        // position: a handler made there outside any component captures it.
        let position = item.map(|id| self.environment_of(live.outer(id), false));
        if let Some(position) = &position {
            base = Some(position);
        }
        if layers.is_empty() {
            return base.cloned().unwrap_or_else(Value::empty);
        }
        let mut entries: Vec<Value> = match base {
            Some(Value::Seq(items)) => items.to_vec(),
            _ => Vec::new(),
        };
        for layer in layers.iter().rev() {
            entries.extend(layer.iter().cloned());
        }
        Value::seq(entries)
    }

    /// Runs `work` as a computation of `scope` in `environment`, at `site`, over the scope's
    /// frame, and returns what it gave with what it read.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn run<T>(
        &self,
        machine: &Machine<'p>,
        cx: Cx,
        node: u32,
        scope: ScopeRef,
        environment: &Value,
        around: &Value,
        site: Option<Site>,
        ns: u32,
        work: impl FnOnce(&mut Frame) -> Result<T>,
    ) -> Result<(T, Reads)> {
        let framed = self.frame_of(scope)?;
        let mut frame = framed.frame;
        let outer = self.current.replace(Some(Running {
            scope,
            origins: framed.origins,
            extra: Vec::new(),
        }));
        let outer_site = site.map(|site| self.metering.enter(site));
        let outer_ns = self.key_ns.replace(ns);
        let around_len = match around {
            Value::Seq(items) => items.len(),
            _ => 0,
        };
        let outer_scope = self.scope.replace((environment.clone(), around_len));
        machine.begin_frame(&frame, framed.state);
        let outer_captured = machine.captured.replace(false);
        let outer_whole = machine.made_data.replace(false);
        let outer_scoped = machine.made_scoped.replace(false);
        let result = machine.in_environment(cx, node, environment, around, || work(&mut frame));
        let (read, inputs) = machine.end_render();
        let overridden =
            machine.render_overridden.replace(false) | machine.made_data.replace(outer_whole);
        let captured = machine.captured.replace(outer_captured);
        machine.made_scoped.set(outer_scoped);
        self.scope.replace(outer_scope);
        self.key_ns.set(outer_ns);
        if let Some(outer_site) = outer_site {
            self.metering.enter(outer_site);
        }
        let running = self.current.replace(outer);
        let value = result?;
        let mut cells = Vec::new();
        if let Some(running) = running {
            for (slot, read) in read.iter().enumerate() {
                if *read {
                    if let Some(Some(cell)) = running.origins.get(slot) {
                        cells.push(*cell);
                    }
                }
            }
            for cell in running.extra {
                if !cells.contains(&cell) {
                    cells.push(cell);
                }
            }
        }
        Ok((
            value,
            Reads {
                cells,
                inputs: inputs
                    .map(Arc::from)
                    .unwrap_or_else(|| Arc::from(Vec::new())),
                overridden,
                captured,
            },
        ))
    }

    /// Charges one hole run at `site`.
    pub(crate) fn charge(
        &self,
        machine: &Machine<'p>,
        cx: Cx,
        node: u32,
        site: Site,
    ) -> Result<()> {
        machine.metered(cx, Some(node), |meter| meter.hole_run(site))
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

/// Records what each node of one derivation of template `(module, template)` in `ns` derives to.
fn register(
    program: &ProgramData,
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
            Some(Stream::Template(Box::new(StreamInfo::new(
                program, module, schema, ir, stream,
            )?)))
        }
        Derivation::ComponentBody { .. } => Some(Stream::Component),
        Derivation::Inline => None,
    };
    if let Some(stream) = stream {
        streams.insert((module, template, tnode as u32, ns), Arc::new(stream));
    }
    for (tnode, content) in derived.content {
        register(
            program,
            streams,
            schema,
            (module, template, ns),
            ir,
            content,
            tnode,
        )?;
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
