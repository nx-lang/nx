//! Building the live tree: blocks, items, template instances and component instances, and the ops
//! that create what they place.

use super::encode::{SOp, Sv};
use super::engine::{
    internal, Class, Engine, PlainInfo, PropHoles, PropPart, PropTarget, Props, Reads, Src, Stream,
    StreamInfo,
};
use super::identity::signature;
use super::live::{
    At, Block, BlockKind, Cell, Comp, CompRef, Component, Ctx, FieldRef, Id, Instance, Item, Kind,
    Made, Placed, Plain, Row, BODY, PENDING, ROOT,
};
use super::meter::{Meter as _, Site, SiteKind};
use super::options::{MAX_INSTANCE_DEPTH, MAX_LIVE_ITEMS, MAX_LIVE_NODES};
use super::probe;
use crate::environment::ENV_FIELD;
use crate::error::{fail, fail_limit, Limit, Result};
use crate::eval::{bind, Caller, Cx, Frame, LoopItems, Machine};
use crate::module::{ComponentDecl, DeclarationKind, Field, Node, Type};
use crate::normalize::{Labeled, Path};
use crate::value::{fields_from_host, get_field, Fields, Fragment, Record, Value};
use nx_ir::NONE;
use nx_value::NxValue;
use nx_value_stream::schema::Declared;
use nx_value_stream::wire::{float_bits, namespace};
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

const MAX_COMPONENT_DEPTH: &str = "maxComponentDepth";

/// The property a parent binds a handler for an emit under, as a diagnostic names it.
struct HandlerProperty<'a>(&'a str);

impl std::fmt::Display for HandlerProperty<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "on{}", self.0)
    }
}

/// A block position to build: where its node is, what its computation is charged at and how its
/// content is placed.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Spec {
    pub(crate) module: u32,
    pub(crate) declaration: u32,
    pub(crate) node: u32,
    pub(crate) site: Option<Site>,
    pub(crate) within: Option<Site>,
    pub(crate) body: bool,
    pub(crate) ctx: Ctx,
}

impl<'p> Engine<'p> {
    // ---------------------------------------------------------------------------------- nodes

    /// Counts `nodes` more live nodes, created at once: one for a node of data, a template
    /// instance's nodes together. The count is checked each time it rises, so a call fails while
    /// creating what takes it above `max_live_nodes`, holding at most the limit and those nodes.
    pub(crate) fn alive(&self, nodes: u64) -> Result<()> {
        let count = {
            let mut live = self.live.borrow_mut();
            live.live_nodes = live.live_nodes.saturating_add(nodes);
            probe::live(live.live_nodes, live.live_items);
            live.live_nodes
        };
        if count > self.options.max_live_nodes {
            return past_limit(MAX_LIVE_NODES, self.options.max_live_nodes, "live nodes");
        }
        Ok(())
    }

    /// Counts `items` more live items, created at once: a row of a for block, or items of a
    /// leaf. Checked against `max_live_items` as [`alive`](Self::alive) checks nodes.
    pub(crate) fn items_alive(&self, items: u64) -> Result<()> {
        let count = {
            let mut live = self.live.borrow_mut();
            live.live_items = live.live_items.saturating_add(items);
            probe::live(live.live_nodes, live.live_items);
            live.live_items
        };
        if count > self.options.max_live_items {
            return past_limit(MAX_LIVE_ITEMS, self.options.max_live_items, "live items");
        }
        Ok(())
    }

    /// Counts `items` live items fewer: rows and leaf items that were dropped.
    pub(crate) fn items_gone(&self, items: u64) {
        let mut live = self.live.borrow_mut();
        live.live_items = live.live_items.saturating_sub(items);
    }

    /// Takes a run of `count` node ids.
    fn ids(&self, count: u32) -> Result<u32> {
        let mut live = self.live.borrow_mut();
        match live.runs_mut().allocate(count) {
            Some(base) if base.checked_add(count).is_some_and(|end| end < NONE) => {
                self.taken.borrow_mut().push((base, count));
                Ok(base)
            }
            _ => internal("The session ran out of node ids."),
        }
    }

    /// Holds a handler for a dispatch, and returns the handle its placed value carries.
    fn hold(&self, handler: &Arc<crate::value::Handler>) -> u32 {
        #[cfg(test)]
        self.handlers.borrow_mut().push(Arc::clone(handler));
        self.journaled.borrow_mut().hold(Arc::clone(handler))
    }

    // --------------------------------------------------------------------------------- blocks

    /// A new block under `parent`, with no content yet.
    pub(crate) fn new_block(&self, parent: Id, spec: Spec) -> Id {
        self.live.borrow_mut().build_into(
            parent,
            Kind::Block(Arc::new(Block {
                module: spec.module,
                declaration: spec.declaration,
                node: spec.node,
                site: spec.site,
                within: spec.within,
                body: spec.body,
                ctx: spec.ctx,
                comp: Comp::default(),
                kind: BlockKind::Leaf { items: Vec::new() },
                len: 0,
                listed: false,
            })),
        )
    }

    fn spec_of(&self, id: Id) -> Result<Spec> {
        match self.live.borrow().block(id) {
            Some(block) => Ok(Spec {
                module: block.module,
                declaration: block.declaration,
                node: block.node,
                site: block.site,
                within: block.within,
                body: block.body,
                ctx: block.ctx,
            }),
            None => internal("A block of the live tree is gone."),
        }
    }

    /// The block position of a node nested in `spec`'s: a branch, a loop body, a sequence
    /// element or a provide body.
    fn child_spec(&self, spec: &Spec, node: u32, items: bool) -> Spec {
        let site = matches!(
            self.class_of(spec.module, node),
            Class::Block | Class::Hole { .. }
        )
        .then(|| Site::new(spec.module, SiteKind::Node, node));
        Spec {
            node,
            site,
            within: None,
            body: false,
            ctx: Ctx {
                items: spec.ctx.items || items,
                ..spec.ctx
            },
            ..*spec
        }
    }

    /// Runs a computation of block `id` over the frame of the block's scope, in the environment
    /// of its position, charging one hole run at `site` first.
    pub(crate) fn run_block<T>(
        &self,
        machine: &Machine<'p>,
        id: Id,
        spec: &Spec,
        site: Option<Site>,
        work: impl FnOnce(&mut Frame) -> Result<T>,
    ) -> Result<(T, Reads)> {
        let cx = Cx {
            module: spec.module,
            declaration: spec.declaration,
            depth: 0,
        };
        if let Some(site) = site {
            self.charge(machine, cx, spec.node, site)?;
        }
        let scope = self.scope_at(id);
        let environment = self.environment_of(At::own(id), false);
        let around = self.around_of(At::own(id), false);
        self.run(
            machine,
            cx,
            spec.node,
            scope,
            &environment,
            &around,
            spec.within.or(site).or(spec.site),
            spec.ctx.ns,
            work,
        )
    }

    /// Builds the content of a new block.
    pub(crate) fn fill(&self, machine: &Machine<'p>, id: Id) -> Result<()> {
        if !machine.stack.within() {
            return machine.stack.value_too_deep();
        }
        let spec = self.spec_of(id)?;
        let cx = Cx {
            module: spec.module,
            declaration: spec.declaration,
            depth: 0,
        };
        match machine.node(cx, spec.node)? {
            Node::If { .. } | Node::IfIs { .. } => {
                let taken = self.run_if(machine, id, &spec)?;
                self.build_branch(machine, id, &spec, taken)
            }
            Node::For(_) => {
                let looped = self.run_for(machine, id, &spec)?;
                if let Some(block) = self.live.borrow_mut().block_mut(id) {
                    block.kind = BlockKind::For { rows: Vec::new() };
                    block.listed = looped.listed;
                }
                let mut keys = looped.keys.map(Vec::into_iter);
                for (position, item) in looped.items.into_iter().enumerate() {
                    let key = keys.as_mut().and_then(Iterator::next);
                    let row = self.build_row(machine, id, &spec, position, item, key)?;
                    let len = self.row_len(row);
                    let mut live = self.live.borrow_mut();
                    if let Some(block) = live.block_mut(id) {
                        if let BlockKind::For { rows } = &mut block.kind {
                            rows.push(row);
                        }
                        block.len = block.len.saturating_add(len);
                    }
                }
                Ok(())
            }
            Node::Array(elements) => {
                if let Some(site) = spec.site {
                    self.charge(machine, cx, spec.node, site)?;
                }
                if let Some(block) = self.live.borrow_mut().block_mut(id) {
                    block.kind = BlockKind::Seq {
                        elements: Vec::new(),
                    };
                    block.listed = true;
                }
                for element in elements.iter() {
                    let child = self.new_block(id, self.child_spec(&spec, *element, true));
                    self.fill(machine, child)?;
                    let len = self.block_len(child);
                    let mut live = self.live.borrow_mut();
                    if let Some(block) = live.block_mut(id) {
                        if let BlockKind::Seq { elements } = &mut block.kind {
                            elements.push(child);
                        }
                        block.len = block.len.saturating_add(len);
                    }
                }
                Ok(())
            }
            Node::EnvProvide { overrides, body } => {
                if let Some(site) = spec.site {
                    self.charge(machine, cx, spec.node, site)?;
                }
                debug_assert!(!self.holds_mark(id), "new computations of a marked slot");
                if let Some(block) = self.live.borrow_mut().block_mut(id) {
                    block.kind = BlockKind::Provide {
                        entries: vec![Vec::new(); overrides.len()],
                        comps: vec![Comp::default(); overrides.len()],
                        body: None,
                    };
                }
                for index in 0..overrides.len() {
                    let entry = self.run_override(machine, id, &spec, index)?;
                    if let Some(block) = self.live.borrow_mut().block_mut(id) {
                        if let BlockKind::Provide { entries, .. } = &mut block.kind {
                            if let Some(slot) = entries.get_mut(index) {
                                *slot = vec![entry];
                            }
                        }
                    }
                }
                let child = self.build_position(
                    machine,
                    At::own(id),
                    self.child_spec(&spec, *body, false),
                )?;
                let (len, listed) = (self.block_len(child), self.block_listed(child));
                if let Some(block) = self.live.borrow_mut().block_mut(id) {
                    block.len = len;
                    block.listed = listed;
                }
                Ok(())
            }
            _ => {
                let value = self.run_leaf(machine, id, &spec)?;
                let (values, listed) =
                    self.items_of(machine, At::own(id), &spec.ctx, value, true)?;
                self.fill_leaf(machine, id, &spec.ctx, values, listed)
            }
        }
    }

    /// Runs an if block's computation: the branch its condition or scrutinee selects.
    pub(crate) fn run_if(&self, machine: &Machine<'p>, id: Id, spec: &Spec) -> Result<Option<u32>> {
        let cx = Cx {
            module: spec.module,
            declaration: spec.declaration,
            depth: 0,
        };
        let node = machine.node(cx, spec.node)?;
        let (taken, reads) = self.run_block(machine, id, spec, spec.site, |frame| match node {
            Node::If {
                condition,
                then,
                otherwise,
            } => {
                let value = machine.eval(cx, frame, *condition)?;
                Ok(if machine.boolean(cx, spec.node, &value, "if condition")? {
                    Some(*then)
                } else {
                    *otherwise
                })
            }
            Node::IfIs {
                scrutinee,
                arms,
                otherwise,
            } => machine.taken_arm(cx, frame, *scrutinee, arms, *otherwise),
            _ => internal("An if block's node is no conditional."),
        })?;
        self.record(CompRef { slot: id, index: 0 }, reads);
        Ok(taken)
    }

    /// Builds the branch an if block selected.
    pub(crate) fn build_branch(
        &self,
        machine: &Machine<'p>,
        id: Id,
        spec: &Spec,
        taken: Option<u32>,
    ) -> Result<()> {
        if let Some(block) = self.live.borrow_mut().block_mut(id) {
            block.kind = BlockKind::If { taken, body: None };
            block.len = 0;
            block.listed = true;
        }
        if let Some(branch) = taken {
            let body =
                self.build_position(machine, At::own(id), self.child_spec(spec, branch, false))?;
            let (len, listed) = (self.block_len(body), self.block_listed(body));
            if let Some(block) = self.live.borrow_mut().block_mut(id) {
                block.len = len;
                block.listed = listed;
            }
        }
        Ok(())
    }

    /// Runs a for block's computation: the items of its iterable, and whether its content is a
    /// list.
    pub(crate) fn run_for(&self, machine: &Machine<'p>, id: Id, spec: &Spec) -> Result<Looped> {
        let cx = Cx {
            module: spec.module,
            declaration: spec.declaration,
            depth: 0,
        };
        let Node::For(for_node) = machine.node(cx, spec.node)? else {
            return internal("A for block's node is no loop.");
        };
        let (looped, reads) = self.run_block(machine, id, spec, spec.site, |frame| {
            let iterable = machine.eval(cx, frame, for_node.iterable)?;
            let (items, listed) = machine.loop_items(cx, spec.node, for_node, iterable)?;
            // Each item's key, with the item and its index bound, before any row is matched:
            // what a key reads is a read of this computation.
            let keys = match for_node.key {
                Some(key) => {
                    let mut keys = Vec::with_capacity(items.capacity());
                    for position in 0..items.len() {
                        let Some(item) = items.get(position) else {
                            break;
                        };
                        bind(frame, for_node.item_slot as usize, item)?;
                        if let Some(index_slot) = for_node.index_slot {
                            bind(frame, index_slot as usize, Value::Int(position as i64))?;
                        }
                        let value = machine.eval(cx, frame, key)?;
                        keys.push(self.forced(machine, value)?);
                    }
                    Some(keys)
                }
                None => None,
            };
            Ok(Looped {
                items,
                listed,
                keys,
            })
        })?;
        self.record(CompRef { slot: id, index: 0 }, reads);
        if let Some(keys) = &looped.keys {
            self.match_keys(machine, cx, spec, &looped.items, keys)?;
        }
        Ok(looped)
    }

    /// Charges one `key` event for each item's key and refuses a key an earlier item of the run
    /// has.
    fn match_keys(
        &self,
        machine: &Machine<'p>,
        cx: Cx,
        spec: &Spec,
        items: &LoopItems,
        keys: &[Value],
    ) -> Result<()> {
        let site = spec.site.unwrap_or_else(|| self.metering().site());
        let mut seen: HashSet<String> = HashSet::with_capacity(keys.len());
        for (position, key) in keys.iter().enumerate() {
            let mut text = String::new();
            signature(key, &mut text);
            if !seen.insert(text) {
                let item = items.get(position).unwrap_or_else(Value::empty);
                return machine.fail(
                    cx,
                    spec.node,
                    "nx-ir-duplicate-key",
                    self.duplicate_key(machine, cx, spec, &item, key),
                );
            }
            let units = crate::value::key_cost(key);
            machine.metered(cx, Some(spec.node), |meter| meter.key(site, units))?;
        }
        Ok(())
    }

    /// What the `nx-ir-duplicate-key` diagnostic says: the key as written, whose key it is, and
    /// how to match the loop's rows by position.
    fn duplicate_key(
        &self,
        machine: &Machine<'p>,
        cx: Cx,
        spec: &Spec,
        item: &Value,
        key: &Value,
    ) -> String {
        let mut written = String::new();
        crate::session::identity::written(key, &mut written);
        let item_type = match item {
            Value::Record(record) => record.type_name().map(str::to_string),
            Value::Fragment(fragment) => Some(fragment.type_name.to_string()),
            _ => None,
        };
        // A key a type's clause gave carries the whole loop's span; one the loop wrote has its
        // own.
        let spans = match machine.node(cx, spec.node) {
            Ok(Node::For(for_node)) => machine.program.linked(cx.module).and_then(|module| {
                let image = module.module.image();
                let key = image.node_span(for_node.key?)?;
                Some(image.node_span(spec.node)? == key)
            }),
            _ => None,
        };
        let whose = match (spans, item_type) {
            (Some(true), Some(name)) => format!("the key of their type '{name}'"),
            (Some(true), None) => "the key of their type".to_string(),
            (Some(false), _) => "which the loop wrote".to_string(),
            (None, Some(name)) => {
                format!("which is the loop's key or the key of the type '{name}'")
            }
            (None, None) => "which is the loop's key or the key of the items' type".to_string(),
        };
        format!(
            "Two items of this loop have the key {written}, {whose}. A loop's rows are matched by \
             key, so a key must not repeat. To match the rows by position, write `key i` on the \
             loop with an index binding `i`, as in `for item, i in items key i`."
        )
    }

    /// Builds one row of a for block: its scope, one iteration, and its body.
    pub(crate) fn build_row(
        &self,
        machine: &Machine<'p>,
        id: Id,
        spec: &Spec,
        position: usize,
        item: Value,
        key: Option<Value>,
    ) -> Result<Id> {
        let cx = Cx {
            module: spec.module,
            declaration: spec.declaration,
            depth: 0,
        };
        let Node::For(for_node) = machine.node(cx, spec.node)? else {
            return internal("A for block's node is no loop.");
        };
        let row = self.live.borrow_mut().insert(
            Some(id),
            Kind::Row(Box::new(Row {
                item_slot: for_node.item_slot,
                index_slot: for_node.index_slot,
                item: Cell::new(item),
                index: Cell::new(Value::Int(position as i64)),
                key,
                body: None,
            })),
        );
        self.items_alive(1)?;
        let site = spec.site.unwrap_or_else(|| self.metering().site());
        machine.metered(cx, Some(spec.node), |meter| meter.iteration(site))?;
        self.build_position(
            machine,
            At::own(row),
            self.child_spec(spec, for_node.body, true),
        )?;
        Ok(row)
    }

    /// Runs one override of a provide scope: the `$env` entry it gives.
    pub(crate) fn run_override(
        &self,
        machine: &Machine<'p>,
        id: Id,
        spec: &Spec,
        index: usize,
    ) -> Result<Value> {
        let cx = Cx {
            module: spec.module,
            declaration: spec.declaration,
            depth: 0,
        };
        let Node::EnvProvide { overrides, .. } = machine.node(cx, spec.node)? else {
            return internal("A provide scope's node is no provide.");
        };
        let Some(entry) = overrides.get(index) else {
            return internal("A provide scope has no such override.");
        };
        let site = Site::new(spec.module, SiteKind::Node, entry.value);
        let (value, reads) = self.run_block(machine, id, spec, Some(site), |frame| {
            machine.override_entry(cx, frame, spec.node, entry)
        })?;
        self.record(
            CompRef {
                slot: id,
                index: (index as u32).saturating_add(1),
            },
            reads,
        );
        Ok(value)
    }

    /// Runs a leaf's computation: the value of its node.
    pub(crate) fn run_leaf(&self, machine: &Machine<'p>, id: Id, spec: &Spec) -> Result<Value> {
        let cx = Cx {
            module: spec.module,
            declaration: spec.declaration,
            depth: 0,
        };
        // A construction and deferred markup are no computation of the leaf's: the first costs
        // nothing here, and the second charges its own capture.
        let site = spec.site.filter(|_| {
            spec.body
                || matches!(
                    self.class_of(spec.module, spec.node),
                    Class::Block | Class::Hole { .. }
                )
        });
        let (value, reads) = self.run_block(machine, id, spec, site, |frame| {
            machine.eval(cx, frame, spec.node)
        })?;
        self.record(CompRef { slot: id, index: 0 }, reads);
        Ok(value)
    }

    pub(crate) fn record(&self, at: CompRef, reads: Reads) {
        let mut live = self.live.borrow_mut();
        let old = match live.comp(at) {
            Some(comp) => Arc::clone(&comp.inputs),
            None => return,
        };
        if !old.is_empty() || !reads.inputs.is_empty() {
            self.links
                .borrow_mut()
                .push((at, old, Arc::clone(&reads.inputs)));
        }
        let revision = live.kept.revision;
        self.journaled.borrow_mut().clear_mark(at);
        live.record(
            at,
            reads.cells,
            reads.inputs,
            reads.overridden,
            reads.captured,
        );
        // A record already at the revision is not written: a held record shared by alike
        // positions stays shared, as `Live::record` keeps it (review RF88).
        if live.comp(at).is_some_and(|comp| comp.verified != revision) {
            if let Some(comp) = live.comp_mut(at) {
                comp.verified = revision;
            }
        }
    }

    /// How many items of the stream the content at a block position is.
    pub(crate) fn block_len(&self, id: Id) -> u32 {
        self.live.borrow().len_of(id)
    }

    /// Whether the content at a block position is a list whatever it holds.
    pub(crate) fn block_listed(&self, id: Id) -> bool {
        self.live.borrow().listed_of(id)
    }

    pub(crate) fn row_len(&self, id: Id) -> u32 {
        let live = self.live.borrow();
        live.row(id)
            .and_then(|row| row.body)
            .map_or(0, |body| live.len_of(body))
    }

    /// The declared field a template names.
    pub(crate) fn field(&self, at: FieldRef) -> Result<(&'p Field, &'p Arc<str>, bool)> {
        let declaration = self
            .program
            .linked(at.module)
            .and_then(|linked| linked.module.declaration(at.declaration));
        let Some(declaration) = declaration else {
            return internal("A template names a declaration the program does not hold.");
        };
        let (fields, props): (&[Field], bool) = match (&declaration.kind, at.case) {
            (DeclarationKind::Record(record), None) => (&record.fields, false),
            (DeclarationKind::Component(component), None) => (&component.props, true),
            (DeclarationKind::Union(union), Some(case)) => match union.cases.get(case as usize) {
                Some(case) => (&case.fields, false),
                None => return internal("A template names a case its union does not hold."),
            },
            _ => return internal("A template names a field of a declaration that has none."),
        };
        match fields.get(at.field as usize) {
            Some(field) => Ok((field, &declaration.name, props)),
            None => internal("A template names a field its declaration does not hold."),
        }
    }

    /// Normalizes a hole's value at its declared field, as the construction's normalization
    /// would. Under a loop or a sequence the value is some of the field's items.
    pub(crate) fn normalized(
        &self,
        machine: &Machine<'p>,
        at: FieldRef,
        items: bool,
        value: Value,
    ) -> Result<Value> {
        let (field, name, props) = self.field(at)?;
        let cx = Cx {
            module: at.module,
            declaration: at.declaration,
            depth: 0,
        };
        let relaxed;
        let ty: &Type = match (&*field.ty, items) {
            (Type::Seq { item, .. }, true) => {
                relaxed = Type::Seq {
                    item: Arc::clone(item),
                    may_be_empty: true,
                    may_be_many: true,
                };
                &relaxed
            }
            (_, true) => {
                relaxed = Type::Seq {
                    item: Arc::clone(&field.ty),
                    may_be_empty: true,
                    may_be_many: true,
                };
                &relaxed
            }
            (ty, false) => ty,
        };
        if props {
            let label = Labeled(name, " props");
            machine.normalize(
                cx,
                ty,
                value,
                &Path::Field(&Path::Root(&label), &field.name),
            )
        } else {
            machine.normalize(cx, ty, value, &Path::Field(&Path::Root(name), &field.name))
        }
    }

    /// The items a leaf's value is: normalized at the leaf's field, every markup formula built
    /// as the fragment of its markup, and every list spliced. The second result is whether the
    /// value was a list.
    pub(crate) fn items_of(
        &self,
        machine: &Machine<'p>,
        id: At,
        ctx: &Ctx,
        value: Value,
        normalize: bool,
    ) -> Result<(Vec<Value>, bool)> {
        let value = match (ctx.field, ctx.result) {
            (Some(field), _) if normalize => self.normalized(machine, field, ctx.items, value)?,
            (None, Some((module, function))) if normalize && !ctx.items => {
                let (name, function) = machine.function(module, function)?;
                match &function.result {
                    Some(ty) => {
                        let cx = Cx {
                            module,
                            declaration: 0,
                            depth: 0,
                        };
                        let label = format!("return value for '{name}'");
                        machine.normalize(cx, ty, value, &Path::Root(&label))?
                    }
                    None => value,
                }
            }
            _ => value,
        };
        let listed = matches!(value, Value::Seq(_));
        let mut items = Vec::new();
        self.splice(machine, id, value, &mut items)?;
        Ok((items, listed))
    }

    fn splice(
        &self,
        machine: &Machine<'p>,
        id: At,
        value: Value,
        out: &mut Vec<Value>,
    ) -> Result<()> {
        match value {
            Value::Seq(items) => {
                for item in items.iter() {
                    self.splice(machine, id, item.clone(), out)?;
                }
                Ok(())
            }
            Value::Record(record) if record.type_name() == Some(crate::content::CONTENT_TYPE) => {
                let value = self.formula(machine, id, &record)?;
                self.splice(machine, id, value, out)
            }
            other => {
                out.push(other);
                Ok(())
            }
        }
    }

    /// The markup of a markup formula, which only a host's value or forced data holds, built as
    /// a fragment in the environment of the position of slot `id`, with its stamps on the
    /// result. Building it is no event; its template's instantiation and holes are.
    fn formula(&self, machine: &Machine<'p>, id: At, formula: &Record) -> Result<Value> {
        let mut run = machine.open_content(None, None, formula)?;
        let mut entries: Vec<Value> = match self.environment_of(id, false) {
            Value::Seq(items) => items.to_vec(),
            _ => Vec::new(),
        };
        entries.extend(run.stamps.iter().cloned());
        let environment = Value::seq(entries);
        let around = Value::Seq(Arc::clone(&run.around));
        let value = self.outside(|| {
            machine.in_environment(run.cx, run.node, &environment, &around, || {
                machine.eval(run.cx, &mut run.frame, run.body)
            })
        })?;
        machine.stamp(run.cx, run.node, value, &run.stamps)
    }

    /// Places the items of a new leaf.
    pub(crate) fn fill_leaf(
        &self,
        machine: &Machine<'p>,
        id: Id,
        ctx: &Ctx,
        values: Vec<Value>,
        listed: bool,
    ) -> Result<()> {
        // A new leaf's items are counted together, before any is placed.
        self.items_alive(values.len() as u64)?;
        let mut items = Vec::with_capacity(values.len());
        let mut len: u32 = 0;
        for value in values {
            let placed = self.place_item(machine, id, items.len(), &value, ctx.hint, ctx.ns)?;
            len = len.saturating_add(self.placed_len(&placed));
            items.push(Item { value, placed });
        }
        if let Some(block) = self.live.borrow_mut().block_mut(id) {
            block.kind = BlockKind::Leaf { items };
            block.len = len;
            block.listed = listed;
        }
        Ok(())
    }

    /// How many items of the stream a placed item is.
    pub(crate) fn placed_len(&self, placed: &Placed) -> u32 {
        match placed {
            // A slot with levels holds level 0's body position's content itself.
            Placed::Component(id) => {
                let live = self.live.borrow();
                if !live.levels(*id).is_empty() {
                    return live.len_of(*id);
                }
                live.component(*id)
                    .and_then(|component| component.body)
                    .map_or(0, |body| live.len_of(body))
            }
            _ => 1,
        }
    }

    // -------------------------------------------------------------------------------- placing

    /// Places a value in a field, in a hole or at the root, under the block `owner`: every
    /// fragment it holds is instantiated and every authored component's descriptor becomes a
    /// component instance.
    pub(crate) fn place(
        &self,
        machine: &Machine<'p>,
        owner: Id,
        value: &Value,
        hint: Declared,
        ns: u32,
    ) -> Result<Placed> {
        if !machine.stack.within() {
            return machine.stack.value_too_deep();
        }
        Ok(Placed::Inline(match value {
            Value::Bool(value) => Sv::Bool(*value),
            Value::Int(value) => Sv::Int(*value),
            Value::Float(value) => match nx_value_stream::schema::float_as_int(*value, hint) {
                Some(int) => Sv::Int(int),
                None => Sv::Float(float_bits(*value)),
            },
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
                    match self.place(machine, owner, item, hint, ns)? {
                        Placed::Inline(Sv::Empty) => {}
                        Placed::Inline(Sv::List(items)) => {
                            placed.extend(items.into_iter().map(Placed::Inline));
                        }
                        Placed::List(items) => placed.extend(items),
                        other => placed.push(other),
                    }
                }
                if placed.iter().all(|item| matches!(item, Placed::Inline(_))) {
                    let items: Vec<Sv> = placed
                        .into_iter()
                        .filter_map(|item| match item {
                            Placed::Inline(value) => Some(value),
                            _ => None,
                        })
                        .collect();
                    if items.is_empty() {
                        Sv::Empty
                    } else {
                        Sv::List(items)
                    }
                } else {
                    return Ok(Placed::List(placed));
                }
            }
            Value::Function(function) => Sv::Function {
                module: Arc::clone(&function.module),
                name: Arc::clone(&function.name),
            },
            Value::Handler(handler) => {
                let action = self
                    .schema
                    .borrow()
                    .resolve_type(&handler.action_name, Declared::Any);
                match action {
                    Some(action) => Sv::Handler {
                        action,
                        handle: self.hold(handler),
                    },
                    None => {
                        return internal(format!(
                            "A handler accepts '{}', which the schema does not hold.",
                            handler.action_name
                        ))
                    }
                }
            }
            Value::Fragment(fragment) => return self.instantiate(machine, owner, fragment, ns),
            Value::Record(record) => {
                let name = record.type_name();
                let authored = name.is_some_and(|name| self.program.is_component_name(name));
                return if name == Some(crate::content::CONTENT_TYPE) {
                    let value = self.formula(machine, At::own(owner), record)?;
                    self.place(machine, owner, &value, hint, ns)
                } else if authored {
                    self.descriptor(machine, owner, record, ns)
                } else {
                    self.data(machine, owner, record, hint, ns)
                };
            }
        }))
    }

    /// What an op names for something placed and kept: a node by its id, and an inline value
    /// whole.
    pub(crate) fn refs(&self, placed: &Placed) -> Sv {
        match placed {
            Placed::Inline(value) => value.clone(),
            Placed::Data { node, .. } => Sv::Node(*node),
            Placed::Instance(id) => Sv::Node(
                self.live
                    .borrow()
                    .instance(*id)
                    .map_or(NONE, |instance| instance.base),
            ),
            Placed::Component(id) => {
                if !self.live.borrow().levels(*id).is_empty() {
                    return self.compose_at(*id, 1);
                }
                let body = self
                    .live
                    .borrow()
                    .component(*id)
                    .and_then(|component| component.body);
                match body {
                    Some(body) => self.compose(body),
                    None => Sv::Empty,
                }
            }
            Placed::List(items) => {
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    self.refs_into(item, &mut out);
                }
                if out.is_empty() {
                    Sv::Empty
                } else {
                    Sv::List(out)
                }
            }
        }
    }

    /// Appends the items of the stream a placed item is.
    pub(crate) fn refs_into(&self, placed: &Placed, out: &mut Vec<Sv>) {
        match placed {
            Placed::Component(id) => {
                if !self.live.borrow().levels(*id).is_empty() {
                    self.block_refs(*id, out);
                    return;
                }
                let body = self
                    .live
                    .borrow()
                    .component(*id)
                    .and_then(|component| component.body);
                if let Some(body) = body {
                    self.block_refs(body, out);
                }
            }
            other => out.push(self.refs(other)),
        }
    }

    /// Appends the items of the stream a block's content is, in order.
    pub(crate) fn block_refs(&self, id: Id, out: &mut Vec<Sv>) {
        enum Next {
            Items(Vec<Placed>),
            Blocks(Vec<Id>),
            Rows(Vec<Id>),
        }
        let next = {
            let live = self.live.borrow();
            let Some(slot) = live.get(id) else {
                return;
            };
            let block = match &slot.kind {
                Kind::Block(block) => Some(block),
                _ => None,
            };
            match (&slot.kind, block.map(|block| &block.kind)) {
                // A construction held directly at the position.
                (Kind::Instance(instance), _) => {
                    out.push(Sv::Node(instance.base));
                    return;
                }
                (Kind::Component(component), _) => {
                    Next::Blocks(component.body.into_iter().collect())
                }
                (_, None) => return,
                (_, Some(kind)) => match kind {
                    BlockKind::Leaf { items } => {
                        Next::Items(items.iter().map(|item| item.placed.clone()).collect())
                    }
                    BlockKind::If { body, .. } | BlockKind::Provide { body, .. } => {
                        Next::Blocks(body.iter().copied().collect())
                    }
                    BlockKind::Seq { elements } => Next::Blocks(elements.clone()),
                    BlockKind::For { rows } => Next::Rows(rows.clone()),
                },
            }
        };
        match next {
            Next::Items(items) => {
                for item in &items {
                    self.refs_into(item, out);
                }
            }
            Next::Blocks(blocks) => {
                for block in blocks {
                    self.block_refs(block, out);
                }
            }
            Next::Rows(rows) => {
                for row in rows {
                    let body = self.live.borrow().row(row).and_then(|row| row.body);
                    if let Some(body) = body {
                        self.block_refs(body, out);
                    }
                }
            }
        }
    }

    /// The whole value of a block's content: its one item, a list of its items, or `empty`.
    pub(crate) fn compose(&self, id: Id) -> Sv {
        self.compose_at(id, 0)
    }

    /// The whole value of position `position` of slot `id` (D10, *Which position a slot
    /// answers for*): every position holds the same items, and only its `listed` differs.
    pub(crate) fn compose_at(&self, id: Id, position: usize) -> Sv {
        let mut items = Vec::new();
        self.block_refs(id, &mut items);
        let listed = self.live.borrow().listed_at(id, position);
        match items.len() {
            0 => Sv::Empty,
            1 if !listed => items.pop().unwrap_or(Sv::Empty),
            _ => Sv::List(items),
        }
    }

    pub(crate) fn create(
        &self,
        ty: Option<nx_value_stream::TypeKey>,
        fields: Vec<(u32, Placed)>,
        named: Vec<(Arc<str>, Placed)>,
    ) -> Result<Placed> {
        self.alive(1)?;
        let node = self.ids(1)?;
        let op = SOp::Create {
            node,
            ty,
            fields: fields
                .iter()
                .map(|(index, placed)| (*index, self.refs(placed)))
                .collect(),
            named: named
                .iter()
                .map(|(name, placed)| (Arc::clone(name), self.refs(placed)))
                .collect(),
        };
        self.ops.borrow_mut().push(op);
        Ok(Placed::Data {
            node,
            ty,
            fields,
            named,
        })
    }

    /// A record that is data: a declared record, case or external component by its type's field
    /// indexes, an intrinsic element, or an open record by name. One that is a node, or holds
    /// one, is created.
    fn data(
        &self,
        machine: &Machine<'p>,
        owner: Id,
        record: &Record,
        hint: Declared,
        ns: u32,
    ) -> Result<Placed> {
        let Some(name) = record.type_name() else {
            return self.open(machine, owner, None, record, ns);
        };
        let key = self.schema.borrow().resolve_type(name, hint);
        let Some(key) = key else {
            if self.schema.borrow().is_element_tag(name) {
                return self.element(machine, owner, name, record, ns);
            }
            return self.open(machine, owner, Some(name), record, ns);
        };
        let (indexes, is_node) = self.data_fields(key, name, record)?;
        let mut fields = Vec::with_capacity(record.fields.len());
        for ((_, value), (index, hint)) in record.fields.iter().zip(indexes) {
            fields.push((index, self.place(machine, owner, value, hint, ns)?));
        }
        fields.sort_by_key(|(index, _)| *index);
        if is_node
            || fields
                .iter()
                .any(|(_, placed)| !matches!(placed, Placed::Inline(_)))
        {
            self.create(Some(key), fields, Vec::new())
        } else {
            Ok(Placed::Inline(Sv::Record(
                key,
                fields
                    .into_iter()
                    .filter_map(|(index, placed)| match placed {
                        Placed::Inline(value) => Some((index, value)),
                        _ => None,
                    })
                    .collect(),
            )))
        }
    }

    fn element(
        &self,
        machine: &Machine<'p>,
        owner: Id,
        tag: &str,
        record: &Record,
        ns: u32,
    ) -> Result<Placed> {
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
        let key = self.element_type(ns, tag);
        let mut fields = Vec::with_capacity(record.fields.len());
        for (field, value) in &record.fields {
            let index = self.element_field(key, field);
            let is_content = self
                .schema
                .borrow()
                .get(key)
                .fields
                .get(index as usize)
                .is_some_and(|field| field.content);
            let mut placed = self.place(machine, owner, value, Declared::Any, child_ns)?;
            if is_content {
                placed = match placed {
                    Placed::Inline(Sv::List(_) | Sv::Empty) | Placed::List(_) => placed,
                    Placed::Inline(value) => Placed::Inline(Sv::List(vec![value])),
                    other => Placed::List(vec![other]),
                };
            }
            fields.push((index, placed));
        }
        fields.sort_by_key(|(index, _)| *index);
        self.create(Some(key), fields, Vec::new())
    }

    fn open(
        &self,
        machine: &Machine<'p>,
        owner: Id,
        name: Option<&str>,
        record: &Record,
        ns: u32,
    ) -> Result<Placed> {
        let mut entries: Vec<(Arc<str>, Placed)> =
            Vec::with_capacity(record.fields.len().saturating_add(1));
        if let Some(name) = name {
            entries.push((
                Arc::from(nx_value_stream::mirror::TYPE_ENTRY),
                Placed::Inline(Sv::Str(Arc::from(name))),
            ));
        }
        for (field, value) in &record.fields {
            entries.push((
                Arc::clone(field),
                self.place(machine, owner, value, Declared::Any, ns)?,
            ));
        }
        entries.sort_by(|left, right| left.0.as_bytes().cmp(right.0.as_bytes()));
        if entries
            .iter()
            .any(|(_, placed)| !matches!(placed, Placed::Inline(_)))
        {
            self.create(None, Vec::new(), entries)
        } else {
            Ok(Placed::Inline(Sv::Open(
                entries
                    .into_iter()
                    .filter_map(|(name, placed)| match placed {
                        Placed::Inline(value) => Some((name, value)),
                        _ => None,
                    })
                    .collect(),
            )))
        }
    }

    // ------------------------------------------------------------------------------ instances

    /// What the place of `fragment`, placed under `owner` in namespace `ns`, keeps of it: the
    /// `Made` derived at a level's body when it gives the same ([`Self::derived_made`]), or one
    /// of its own.
    fn made(
        &self,
        machine: &Machine<'p>,
        owner: Id,
        fragment: &Fragment,
        ns: u32,
    ) -> Result<Arc<Made>> {
        let is_data = matches!(
            machine.node(
                Cx {
                    module: fragment.module,
                    declaration: fragment.declaration,
                    depth: 0,
                },
                fragment.node
            )?,
            Node::Record(_) | Node::UnionCase(_)
        );
        if !is_data {
            if let Some(made) = self.derived_made(owner, fragment, ns) {
                return Ok(made);
            }
        }
        Ok(Arc::new(Self::own_made(fragment, ns, is_data)))
    }

    /// A `Made` of `fragment`'s own.
    fn own_made(fragment: &Fragment, ns: u32, is_data: bool) -> Made {
        Made {
            module: fragment.module,
            declaration: fragment.declaration,
            node: fragment.node,
            template: fragment.template,
            tnode: fragment.tnode,
            ns,
            creator: fragment.scope,
            through: fragment.through,
            captures: fragment
                .frame
                .iter()
                .enumerate()
                .filter_map(|(slot, value)| {
                    value
                        .as_ref()
                        .map(|value| (slot as u32, Cell::new(value.clone())))
                })
                .collect(),
            stamps: fragment.stamps.clone(),
            around: fragment.around.clone(),
            environment: fragment.environment.clone(),
            is_data,
        }
    }

    /// The `Made` derived at the body of a level of `owner`, when the construction being placed
    /// is held at that body position and `fragment`, which is no data, gives what the position
    /// gives by construction (D10, *The `Made` each level keeps*): no capture, stamp, around or
    /// data environment, made in the level's body scope. Every place of that body shares it, with
    /// [`BODY`] for its creator. `None` otherwise: a fragment a forcing or a run made keeps a
    /// `Made` of its own.
    fn derived_made(&self, owner: Id, fragment: &Fragment, ns: u32) -> Option<Arc<Made>> {
        let parent = match &*self.holding.borrow() {
            Some((parent, _)) if parent.is_level() && parent.id == owner => *parent,
            _ => return None,
        };
        let live = self.live.borrow();
        let scope = fragment.scope?;
        if !fragment.through
            || !fragment.stamps.is_empty()
            || !fragment.around.is_empty()
            || !fragment.environment.is_empty()
            || scope.id != owner
            || scope.level != parent.level
            || !scope.body
            || scope.generation != live.generation(owner)
            || fragment.frame.iter().any(Option::is_some)
        {
            return None;
        }
        let decl = &live.level(parent)?.component.decl;
        let known = decl.body.get_or_init(|| {
            Arc::new(Made {
                creator: Some(BODY),
                captures: Vec::new(),
                stamps: Vec::new(),
                ..Self::own_made(fragment, ns, false)
            })
        });
        (known.module == fragment.module
            && known.declaration == fragment.declaration
            && known.node == fragment.node
            && known.template == fragment.template
            && known.tnode == fragment.tnode
            && known.ns == ns)
            .then(|| Arc::clone(known))
    }

    /// How many template instances, or how many component steps, are at or above `id`: a
    /// slot is one instance when its own part is a template instance, and each of its levels is
    /// a component step, as its own part is when it is a component instance (D10, *Building*).
    fn depth(&self, id: Id, instances: bool) -> u32 {
        let live = self.live.borrow();
        let mut depth: u32 = 0;
        let mut at = Some(id);
        while let Some(id) = at {
            let Some(slot) = live.get(id) else {
                break;
            };
            match &slot.kind {
                Kind::Instance(_) if instances => depth = depth.saturating_add(1),
                Kind::Component(_) if !instances => depth = depth.saturating_add(1),
                _ => {}
            }
            if !instances {
                depth = depth.saturating_add(slot.levels.len() as u32);
            }
            at = slot.parent;
        }
        depth
    }

    /// Places a fragment: instantiates its template, or creates the component instance it
    /// describes.
    fn instantiate(
        &self,
        machine: &Machine<'p>,
        owner: Id,
        fragment: &Fragment,
        ns: u32,
    ) -> Result<Placed> {
        let key_ns = fragment.ns.unwrap_or(ns);
        let stream = self.stream(fragment.module, fragment.template, fragment.tnode, key_ns)?;
        let cx = Cx {
            module: fragment.module,
            declaration: fragment.declaration,
            depth: 0,
        };
        if self.depth(owner, true) >= self.options.max_instance_depth {
            return machine.fail_limit(
                cx,
                Some(fragment.node),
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
        match &*stream {
            Stream::Template(info) => {
                let key = (fragment.module, fragment.template, fragment.tnode, key_ns);
                self.instance(machine, owner, fragment, key, &stream, info)
            }
            Stream::Component => self.component_fragment(machine, owner, fragment, key_ns, ns),
        }
    }

    fn instance(
        &self,
        machine: &Machine<'p>,
        owner: Id,
        fragment: &Fragment,
        key: super::engine::Key,
        stream: &Arc<Stream>,
        info: &StreamInfo,
    ) -> Result<Placed> {
        let cx = Cx {
            module: fragment.module,
            declaration: fragment.declaration,
            depth: 0,
        };
        let site = Site::new(fragment.module, SiteKind::Template, fragment.template);
        machine.metered(cx, Some(fragment.node), |meter| meter.instantiation(site))?;
        let made = self.made(machine, owner, fragment, key.3)?;
        let id = self.live.borrow_mut().build_into(
            owner,
            Kind::Instance(Arc::new(Instance {
                made,
                key,
                stream: Arc::clone(stream),
                base: NONE,
                plain: Vec::new(),
                holes: Vec::new(),
                entries: Vec::new(),
                held: None,
                realized: Vec::new(),
                keyed: Vec::new(),
            })),
        );
        if id != owner {
            self.number(id, owner);
        }
        self.adopt(At::own(id), owner);
        debug_assert!(!self.holds_mark(id), "new computations of a marked slot");
        if let Some(instance) = self.live.borrow_mut().instance_mut(id) {
            instance.plain = (0..info.plain.len())
                .map(|_| Plain {
                    comp: Comp::default(),
                    values: Vec::new(),
                })
                .collect();
        }
        // A plain computation runs where the first hole it feeds stands among the holes, and
        // before any hole it feeds.
        let mut ran = vec![false; info.plain.len()];
        let run = |index: usize, ran: &mut Vec<bool>| -> Result<()> {
            match ran.get_mut(index) {
                Some(ran) if !*ran => *ran = true,
                _ => return Ok(()),
            }
            let values = self.run_plain(machine, id, info, index)?;
            if let Some(instance) = self.live.borrow_mut().instance_mut(id) {
                if let Some(plain) = instance.plain.get_mut(index) {
                    plain.values = values;
                }
            }
            Ok(())
        };
        for index in 0..info.holes.len() {
            let first = info.first.get(index).copied().unwrap_or(u32::MAX);
            for (plain, found) in info.plain.iter().enumerate() {
                let at = match found {
                    PlainInfo::Default { hole, .. } | PlainInfo::Group { hole, .. } => *hole,
                };
                let feeds = matches!(
                    info.holes.get(index).map(|hole| hole.src),
                    Some(Src::Plain { plain: fed, .. }) if fed as usize == plain
                );
                if at <= first || feeds {
                    run(plain, &mut ran)?;
                }
            }
            if info.holes.get(index).is_some_and(|hole| hole.scalar) {
                self.build_entry(machine, id, info, index)?;
                continue;
            }
            let block = self.hole_block(machine, id, info, index)?;
            if let Some(instance) = self.live.borrow_mut().instance_mut(id) {
                instance.holes.push(block);
            }
            self.fill_hole(machine, id, info, index, block)?;
        }
        for plain in 0..info.plain.len() {
            run(plain, &mut ran)?;
        }
        self.emit_instance(id, key, stream, info)?;
        Ok(Placed::Instance(id))
    }

    /// Takes the nodes of a template instance whose holes hold their content, and writes its
    /// `INSTANCE`.
    pub(crate) fn emit_instance(
        &self,
        id: Id,
        key: super::engine::Key,
        stream: &Arc<Stream>,
        info: &StreamInfo,
    ) -> Result<()> {
        self.alive(info.template.tnodes.len() as u64)?;
        let base = self.ids(info.addressable)?;
        {
            let mut live = self.live.borrow_mut();
            if let Some(instance) = live.instance_mut(id) {
                instance.base = base;
            }
            live.own(base, info.addressable, Some(id));
        }
        let values = (0..info.holes.len())
            .map(|index| self.hole_value(id, info, index))
            .collect();
        self.ops.borrow_mut().push(SOp::Instance {
            base,
            key,
            stream: Arc::clone(stream),
            values,
        });
        Ok(())
    }

    /// The whole value of a stream hole, as an `INSTANCE` or a `SET` writes it.
    pub(crate) fn hole_value(&self, instance: Id, info: &StreamInfo, index: usize) -> Sv {
        let Some(hole) = info.holes.get(index) else {
            return Sv::Absent;
        };
        if let Some(value) = self.entry_value(instance, hole, index) {
            return value;
        }
        let (block, unset) = {
            let live = self.live.borrow();
            let Some(found) = live.instance(instance) else {
                return Sv::Absent;
            };
            let unset = match hole.src {
                Src::Plain { plain, at } => found
                    .plain
                    .get(plain as usize)
                    .and_then(|plain| plain.values.get(at as usize))
                    .is_none_or(Option::is_none),
                _ => false,
            };
            (found.holes.get(index).copied(), unset)
        };
        let Some(block) = block else {
            return Sv::Absent;
        };
        if hole.layout.is_some() {
            let mut items = Vec::new();
            self.block_refs(block, &mut items);
            return if items.is_empty() {
                Sv::Empty
            } else {
                Sv::List(items)
            };
        }
        match self.compose(block) {
            Sv::Empty if unset => Sv::Absent,
            Sv::Empty
                if hole.field.is_some_and(|field| {
                    self.field(field)
                        .is_ok_and(|(field, _, _)| field.ty.admits_empty())
                }) =>
            {
                Sv::Absent
            }
            value @ (Sv::List(_) | Sv::Empty) => value,
            value if hole.wraps => Sv::List(vec![value]),
            value => value,
        }
    }

    /// The block of a stream hole, before it has content.
    fn hole_block(
        &self,
        _machine: &Machine<'p>,
        instance: Id,
        info: &StreamInfo,
        index: usize,
    ) -> Result<Id> {
        let (Some(hole), Some(shape)) = (info.template.holes.get(index), info.holes.get(index))
        else {
            return internal("A stream template has no such hole.");
        };
        let (module, declaration, template) = {
            let live = self.live.borrow();
            match live.instance(instance) {
                Some(found) => (
                    found.made.module,
                    found.made.declaration,
                    found.made.template,
                ),
                None => return internal("A template instance is gone."),
            }
        };
        let ns = info
            .child_ns
            .get(hole.tnode as usize)
            .copied()
            .unwrap_or(namespace::HTML);
        let ctx = Ctx {
            hint: shape.hint,
            ns,
            field: shape.field,
            result: None,
            items: shape.layout.is_some(),
        };
        let spec = match shape.src {
            Src::Block { hole, node } => Spec {
                module,
                declaration,
                node,
                site: Some(Site::hole(module, template, hole)),
                within: None,
                body: false,
                ctx,
            },
            Src::Inline { node } => Spec {
                module,
                declaration,
                node,
                site: Some(Site::new(module, SiteKind::Node, node)),
                within: None,
                body: false,
                ctx: Ctx { field: None, ..ctx },
            },
            Src::Component { .. } | Src::Plain { .. } => Spec {
                module,
                declaration,
                node: NONE,
                site: None,
                within: None,
                body: false,
                ctx,
            },
        };
        Ok(self.new_block(instance, spec))
    }

    fn fill_hole(
        &self,
        machine: &Machine<'p>,
        instance: Id,
        info: &StreamInfo,
        index: usize,
        block: Id,
    ) -> Result<()> {
        let Some(shape) = info.holes.get(index) else {
            return internal("A stream template has no such hole.");
        };
        let spec = self.spec_of(block)?;
        match shape.src {
            Src::Block { .. } | Src::Inline { .. } => self.fill(machine, block),
            Src::Component { tnode, node } => {
                let fragment = {
                    let live = self.live.borrow();
                    let Some(found) = live.instance(instance) else {
                        return internal("A template instance is gone.");
                    };
                    let type_name: Arc<str> = match machine.node(
                        Cx {
                            module: found.made.module,
                            declaration: found.made.declaration,
                            depth: 0,
                        },
                        node,
                    )? {
                        Node::Component(construct) => Arc::clone(&construct.target.name),
                        _ => return internal("A component hole's node is no component."),
                    };
                    Fragment {
                        module: found.made.module,
                        declaration: found.made.declaration,
                        depth: 0,
                        node,
                        template: found.made.template,
                        tnode,
                        type_name,
                        frame: Vec::new(),
                        around: found.made.around.clone(),
                        environment: Value::empty(),
                        stamps: Vec::new(),
                        ns: Some(found.key.3),
                        deferred: None,
                        scope: Some(live.scope_ref(instance, false)),
                        through: true,
                    }
                };
                self.fill_leaf(
                    machine,
                    block,
                    &spec.ctx,
                    vec![Value::Fragment(Arc::new(fragment))],
                    false,
                )
            }
            Src::Plain { plain, at } => {
                let value = self
                    .live
                    .borrow()
                    .instance(instance)
                    .and_then(|found| found.plain.get(plain as usize))
                    .and_then(|plain| plain.values.get(at as usize).cloned())
                    .flatten();
                let (values, listed) = match value {
                    Some(value) => {
                        self.items_of(machine, At::own(block), &spec.ctx, value, false)?
                    }
                    None => (Vec::new(), true),
                };
                self.fill_leaf(machine, block, &spec.ctx, values, listed)
            }
        }
    }

    /// Runs a plain computation of a template instance: a default, or a spread group.
    pub(crate) fn run_plain(
        &self,
        machine: &Machine<'p>,
        id: Id,
        info: &StreamInfo,
        index: usize,
    ) -> Result<Vec<Option<Value>>> {
        let (module, declaration, template, node, around, ns) = {
            let live = self.live.borrow();
            match live.instance(id) {
                Some(found) => (
                    found.made.module,
                    found.made.declaration,
                    found.made.template,
                    found.made.node,
                    found.made.around.clone(),
                    found.key.3,
                ),
                None => return internal("A template instance is gone."),
            }
        };
        let cx = Cx {
            module,
            declaration,
            depth: 0,
        };
        let scope = self.live.borrow().scope_ref(id, false);
        let environment = self.environment_of(At::own(id), true);
        let Some(plain) = info.plain.get(index) else {
            return internal("A stream template has no such computation.");
        };
        let at = CompRef {
            slot: id,
            index: index as u32,
        };
        match plain {
            PlainInfo::Default {
                hole,
                node: default,
                field,
                construction,
            } => {
                let site = Site::hole(module, template, *hole);
                self.charge(machine, cx, node, site)?;
                let (value, reads) = self.run(
                    machine,
                    cx,
                    node,
                    scope,
                    &environment,
                    &around,
                    Some(site),
                    ns,
                    |frame| self.default_value(machine, cx, frame, *field, *default, *construction),
                )?;
                self.record(at, reads);
                Ok(vec![Some(value)])
            }
            PlainInfo::Group {
                hole,
                entries,
                fields,
            } => {
                let site = Site::hole(module, template, *hole);
                self.charge(machine, cx, node, site)?;
                let (values, reads) = self.run(
                    machine,
                    cx,
                    node,
                    scope,
                    &environment,
                    &around,
                    Some(site),
                    ns,
                    |frame| {
                        let mut values: Vec<Option<Value>> = vec![None; fields.len()];
                        for (target, node) in entries {
                            let value = machine.eval(cx, frame, *node)?;
                            match target {
                                Some(at) => {
                                    if let Some(slot) = values.get_mut(*at as usize) {
                                        *slot = Some(value);
                                    }
                                }
                                None => {
                                    let Value::Record(bag) = value else {
                                        return fail(
                                            "nx-ir-type",
                                            "Expected a property binding bag.",
                                        );
                                    };
                                    for (name, value) in &bag.fields {
                                        probe::name_scan();
                                        let at =
                                            fields.iter().position(|field| field.name == *name);
                                        if let Some(slot) = at.and_then(|at| values.get_mut(at)) {
                                            *slot = Some(value.clone());
                                        }
                                    }
                                }
                            }
                        }
                        for (field, value) in fields.iter().zip(values.iter_mut()) {
                            match (value.take(), field.field, field.default) {
                                (Some(set), Some(at), _) => {
                                    let set = self.normalized(machine, at, false, set)?;
                                    // An optional field that is empty is stored as no entry.
                                    let (declared, _, _) = self.field(at)?;
                                    if !(declared.ty.admits_empty() && set.is_empty()) {
                                        *value = Some(set);
                                    }
                                }
                                (Some(set), None, _) => *value = Some(set),
                                (None, Some(at), Some((hole, default))) => {
                                    let site = Site::hole(module, template, hole);
                                    self.charge(machine, cx, node, site)?;
                                    *value = Some(
                                        self.default_value(machine, cx, frame, at, default, node)?,
                                    );
                                }
                                (None, _, _) => {}
                            }
                        }
                        Ok(values)
                    },
                )?;
                self.record(at, reads);
                Ok(values)
            }
        }
    }

    /// A default hole's value. A default that reads no field before it is evaluated by itself,
    /// in its declaration; one that does is read from the whole construction, evaluated as
    /// ordinary evaluation evaluates it.
    fn default_value(
        &self,
        machine: &Machine<'p>,
        cx: Cx,
        frame: &mut Frame,
        at: FieldRef,
        default: Option<u32>,
        construction: u32,
    ) -> Result<Value> {
        let (field, _, _) = self.field(at)?;
        let Some(node) = default.or(field.default) else {
            return internal("A default hole's field declares no default.");
        };
        let declared = Cx {
            module: at.module,
            declaration: at.declaration,
            depth: 0,
        };
        if machine.slots_read(at.module, node).is_empty() {
            let value = machine
                .eval(declared, &mut Vec::new(), node)
                .map_err(|error| machine.default_failed(error))?;
            return self
                .normalized(machine, at, false, value)
                .map_err(|error| machine.default_failed(error));
        }
        let whole = self.forcing(|| machine.eval_plain(cx, frame, construction))?;
        match &whole {
            Value::Record(record) => Ok(get_field(&record.fields, &field.name)
                .cloned()
                .unwrap_or_else(Value::empty)),
            _ => internal("A construction gave no record."),
        }
    }

    // ----------------------------------------------------------------------------- components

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

    pub(crate) fn component_decl(&self, module: u32, index: u32) -> Result<&'p ComponentDecl> {
        let declaration = self
            .program
            .linked(module)
            .and_then(|linked| linked.module.declaration(index));
        match declaration.map(|declaration| &declaration.kind) {
            Some(DeclarationKind::Component(component)) => Ok(component),
            _ => internal("A component instance names no component."),
        }
    }

    /// Makes the component instance or the level a placement under `owner` is, after its body
    /// and depth checks: a level when `fold` is set, added to `owner` when it is a reserved slot
    /// and on a new reserved slot otherwise (D10, *Building*); else a component slot, built into
    /// `owner` when it is reserved.
    #[allow(clippy::too_many_arguments)]
    fn new_component(
        &self,
        machine: &Machine<'p>,
        owner: Id,
        made: Option<Arc<Made>>,
        (module, index): (u32, u32),
        name: &str,
        ns: u32,
        fold: bool,
    ) -> Result<At> {
        let component = self.component_decl(module, index)?;
        if component.body.is_none() || component.is_abstract {
            return fail(
                "nx-ir-component",
                format!("Component '{name}' cannot be rendered because it has no body."),
            );
        }
        let cx = Cx {
            module,
            declaration: index,
            depth: 0,
        };
        if self.depth(owner, false) >= self.options.max_component_depth {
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
        let built = Component {
            made,
            decl: self.statics.decl((module, index), name, ns),
            props: Vec::new(),
            state: Vec::new(),
            emits: vec![None; component.emits.len()],
            plain: Vec::new(),
            carried: Vec::new(),
            aliases: Vec::new(),
            body: None,
            held: None,
        };
        let at = if fold {
            let mut live = self.live.borrow_mut();
            let reserved = matches!(live.get(owner).map(|slot| &slot.kind), Some(Kind::Reserved));
            let id = if reserved {
                owner
            } else {
                live.insert(Some(owner), Kind::Reserved)
            };
            let at = live.add_level(id, built, component.props.len() as u32);
            // Every level cell the chain may number is below the cell bound (review RF86).
            debug_assert!(live.level(at).is_some_and(|level| u64::from(level.cells)
                .saturating_add(u64::from(level.cell_count))
                <= u64::from(self.fold_bounds.cells)));
            drop(live);
            if !reserved {
                self.number(id, owner);
            }
            at
        } else {
            let id = self
                .live
                .borrow_mut()
                .build_into(owner, Kind::Component(Arc::new(built)));
            if id != owner {
                self.number(id, owner);
            }
            At::own(id)
        };
        self.adopt(at, owner);
        Ok(at)
    }

    /// A fragment that is an authored component: a component instance whose props its
    /// construction gives, evaluated in the scope that made the fragment and the environment of
    /// its place, with its content left as fragments.
    fn component_fragment(
        &self,
        machine: &Machine<'p>,
        owner: Id,
        fragment: &Fragment,
        key_ns: u32,
        ns: u32,
    ) -> Result<Placed> {
        let cx = Cx {
            module: fragment.module,
            declaration: fragment.declaration,
            depth: 0,
        };
        let Node::Component(construct) = machine.node(cx, fragment.node)? else {
            return internal("A component's fragment is no component construction.");
        };
        let (module, index, _) = machine.resolve(cx, fragment.node, &construct.target)?;
        let made = self.made(machine, owner, fragment, key_ns)?;
        let fold = self.folds(
            machine,
            owner,
            (module, index),
            fragment,
            made.captures.len(),
        );
        let id = self.new_component(
            machine,
            owner,
            Some(made),
            (module, index),
            &construct.target.name,
            ns,
            fold,
        )?;
        let props = self.props_of(
            machine,
            cx,
            fragment.template,
            fragment.tnode,
            fragment.node,
        )?;
        let computations = match &*props {
            Props::Whole => 1,
            Props::Holes(holes) => holes.computations(),
        };
        debug_assert!(!self.holds_mark(id.id), "new computations of a marked slot");
        if let Some(component) = self.live.borrow_mut().component_at_mut(id) {
            component.plain = (0..computations)
                .map(|_| Plain {
                    comp: Comp::default(),
                    values: Vec::new(),
                })
                .collect();
        }
        match &*props {
            Props::Whole => {
                let descriptor = self.run_props(machine, id)?;
                self.set_props(machine, id, &descriptor)?;
            }
            Props::Holes(holes) => {
                // An expanded placement reads each prop the compiler marked an alias from the
                // cell its hole's node reads: no computation, normalized nowhere.
                let aliases = self.aliases(machine, id, (module, index), holes, fragment)?;
                let alias_hole = |hole: usize| {
                    holes.props.iter().zip(&aliases).any(|(parts, alias)| {
                        alias.is_some() && parts.only_hole() == Some(hole as u32)
                    })
                };
                // The holes the construction wrote run first, then each default as its prop is
                // reached, since a default may read the props before it. That is the order of
                // the IR template's hole list.
                if let Some(found) = self.live.borrow_mut().component_at_mut(id) {
                    found.aliases = aliases.clone();
                }
                for index in 0..computations {
                    if !holes.holes.get(index).is_some_and(|hole| hole.default)
                        && !alias_hole(index)
                    {
                        self.run_prop(machine, id, holes, index)?;
                    }
                }
                for (prop, parts) in holes.props.iter().enumerate() {
                    if aliases.get(prop).is_some_and(Option::is_some) {
                        if let Some(found) = self.live.borrow_mut().component_at_mut(id) {
                            found.props.push(Cell::new(Value::empty()));
                        }
                        continue;
                    }
                    if let Some(default) = holes.default_of(parts) {
                        self.run_prop(machine, id, holes, default)?;
                    }
                    let value = self.prop_value(machine, id, holes, prop)?;
                    if let Some(found) = self.live.borrow_mut().component_at_mut(id) {
                        found.props.push(Cell::new(value));
                    }
                }
                self.set_emits(id, holes);
            }
        }
        self.start(machine, id)?;
        Ok(Placed::Component(id.id))
    }

    /// Whether a placement of component `target` from `fragment` under `owner` folds (D10): its
    /// declaration folds, and, when it would start a chain (its owner is no reserved slot), the
    /// chain passes none of the per-slot bounds of *References to a level*. The bounds count
    /// level 0's captures and computations from the fragment, and the rest from the
    /// declaration's walk. A later level is checked again against the cell bound with the cells
    /// the levels before it took and its own captures (review RF86): one that does not fit
    /// ends the chain as the reserved slot's own part.
    fn folds(
        &self,
        machine: &Machine<'p>,
        owner: Id,
        (module, index): (u32, u32),
        fragment: &Fragment,
        captures: usize,
    ) -> bool {
        let Some(fold) = self.statics.fold(self.program, module, index) else {
            return false;
        };
        let taken = match self.live.borrow().get(owner) {
            Some(slot) if matches!(slot.kind, Kind::Reserved) => Some(
                slot.levels
                    .last()
                    .map_or(0, |last| last.cells.saturating_add(last.cell_count)),
            ),
            _ => None,
        };
        if let Some(taken) = taken {
            return self.fold_bounds.cells_fit(taken, captures, fold.props);
        }
        let _ = machine;
        let first = self
            .statics
            .template(fragment.module, fragment.template)
            .and_then(|(_, ir)| ir.nodes.get(fragment.tnode as usize))
            .map_or(0, |found| found.hole_count)
            .saturating_add(2);
        let bounds = self.fold_bounds;
        u64::from(fold.levels) <= u64::from(bounds.levels)
            && bounds.cells_fit(0, captures, fold.props)
            && u64::from(first).saturating_add(u64::from(fold.comps)) <= u64::from(bounds.comps)
    }

    /// How the template node of the component instance `id` gives its props.
    pub(crate) fn props_at(&self, machine: &Machine<'p>, id: At) -> Result<Arc<Props>> {
        let (cx, template, tnode, node) = {
            let live = self.live.borrow();
            match live.made_at(id) {
                Some(made) => (
                    Cx {
                        module: made.module,
                        declaration: made.declaration,
                        depth: 0,
                    },
                    made.template,
                    made.tnode,
                    made.node,
                ),
                None => return internal("A component instance has no construction."),
            }
        };
        self.props_of(machine, cx, template, tnode, node)
    }

    /// Runs one computation of a component instance's template node and keeps what it gave: a
    /// hole, which is one hole run, or the node's literals and child constructions. A hole that
    /// alone gives a prop gives it normalized, and a handler property's hole gives the handler
    /// checked against the emit.
    pub(crate) fn run_prop(
        &self,
        machine: &Machine<'p>,
        id: At,
        holes: &PropHoles,
        index: usize,
    ) -> Result<()> {
        let (module, declaration, template, node, around, ns) = {
            let live = self.live.borrow();
            match live.made_at(id) {
                Some(made) => (
                    made.module,
                    made.declaration,
                    made.template,
                    made.node,
                    made.around.clone(),
                    made.ns,
                ),
                None => return internal("A component instance has no construction."),
            }
        };
        let (target, index_of) = match self.live.borrow().component_at(id) {
            Some(component) => (component.module(), component.index()),
            None => return internal("A component instance is gone."),
        };
        let cx = Cx {
            module,
            declaration,
            depth: 0,
        };
        // A default that reads the props before it runs over the instance's props.
        let over_props = holes
            .holes
            .get(index)
            .is_some_and(|hole| hole.default && hole.reads);
        let scope = self.live.borrow().scope_ref_at(id, over_props);
        let environment = self.environment_of(id, true);
        let (values, reads) = match holes.holes.get(index) {
            Some(hole) => {
                let site = Site::hole(module, template, holes.first.saturating_add(index as u32));
                self.charge(machine, cx, node, site)?;
                let (value, reads) = self.run(
                    machine,
                    cx,
                    node,
                    scope,
                    &environment,
                    &around,
                    Some(site),
                    ns,
                    |frame| match hole.target {
                        PropTarget::Emit(emit) => {
                            let value = machine.eval(cx, frame, hole.node)?;
                            self.emit_value(machine, (target, index_of), emit, value)
                        }
                        PropTarget::Prop(prop) => {
                            let at = FieldRef {
                                module: target,
                                declaration: index_of,
                                case: None,
                                field: prop,
                            };
                            if hole.default {
                                let default = (hole.node != NONE).then_some(hole.node);
                                if !hole.reads {
                                    return self
                                        .default_value(machine, cx, frame, at, default, node);
                                }
                                let (field, _, _) = self.field(at)?;
                                let Some(default) = default.or(field.default) else {
                                    return internal("A default hole's field declares no default.");
                                };
                                let declared = Cx {
                                    module: at.module,
                                    declaration: at.declaration,
                                    depth: 0,
                                };
                                return machine
                                    .eval(declared, frame, default)
                                    .and_then(|value| self.normalized(machine, at, false, value))
                                    .map_err(|error| machine.default_failed(error));
                            }
                            let value = machine.eval(cx, frame, hole.node)?;
                            match holes.props.get(prop as usize) {
                                Some(parts) if parts.only_hole().is_some() => {
                                    self.finish_prop(machine, at, parts.content, vec![value])
                                }
                                _ => Ok(value),
                            }
                        }
                    },
                )?;
                (vec![Some(value)], reads)
            }
            None => self.run(
                machine,
                cx,
                node,
                scope,
                &environment,
                &around,
                None,
                ns,
                |frame| {
                    holes
                        .fixed
                        .iter()
                        .map(|fixed| machine.eval(cx, frame, *fixed).map(Some))
                        .collect::<Result<Vec<_>>>()
                },
            )?,
        };
        let base = self.live.borrow().comp_base(id);
        self.record(
            CompRef {
                slot: id.id,
                index: base.saturating_add(index as u32),
            },
            reads,
        );
        if let Some(plain) = self
            .live
            .borrow_mut()
            .component_at_mut(id)
            .and_then(|component| component.plain.get_mut(index))
        {
            plain.values = values;
        }
        Ok(())
    }

    /// The handler a handler property's hole gave, checked as the construction's evaluation
    /// checks it.
    fn emit_value(
        &self,
        machine: &Machine<'p>,
        (module, index): (u32, u32),
        emit: u32,
        value: Value,
    ) -> Result<Value> {
        let declaration = self
            .program
            .linked(module)
            .and_then(|linked| linked.module.declaration(index));
        let Some((name, DeclarationKind::Component(component))) =
            declaration.map(|declaration| (&declaration.name, &declaration.kind))
        else {
            return internal("A component instance's declaration is no component.");
        };
        let Some(emit) = component.emits.get(emit as usize) else {
            return internal("A template names an emit its component does not declare.");
        };
        let path = Labeled(name, " props");
        let key = HandlerProperty(&emit.name);
        machine
            .emit_handler(module, name, emit, value, &path, &key)
            .map(Value::Handler)
    }

    /// A prop's value from the values of its parts: the items of the content placed in order
    /// and bound as content is, or the one value a property gave, normalized at the prop.
    fn finish_prop(
        &self,
        machine: &Machine<'p>,
        at: FieldRef,
        content: bool,
        values: Vec<Value>,
    ) -> Result<Value> {
        let value = if content {
            let (field, _, _) = self.field(at)?;
            let mut items = Vec::with_capacity(values.len());
            for value in values {
                match value {
                    Value::Seq(elements) => items.extend(elements.iter().cloned()),
                    other => items.push(other),
                }
            }
            match items.pop() {
                Some(only) if items.is_empty() && !field.ty.admits_many() => only,
                Some(last) => {
                    items.push(last);
                    Value::seq(items)
                }
                None => Value::seq(items),
            }
        } else {
            values.into_iter().next().unwrap_or_else(Value::empty)
        };
        self.normalized(machine, at, false, value)
    }

    /// The value of prop `prop` of the component instance `id`, from what the computations of
    /// its template node gave.
    pub(crate) fn prop_value(
        &self,
        machine: &Machine<'p>,
        id: At,
        holes: &PropHoles,
        prop: usize,
    ) -> Result<Value> {
        let Some(parts) = holes.props.get(prop) else {
            return internal("A component's template node has no such prop.");
        };
        let (values, at) = {
            let live = self.live.borrow();
            let Some(component) = live.component_at(id) else {
                return internal("A component instance is gone.");
            };
            let given = |index: usize, at: usize| {
                component
                    .plain
                    .get(index)
                    .and_then(|plain| plain.values.get(at).cloned())
                    .flatten()
                    .unwrap_or_else(Value::empty)
            };
            let values: Vec<Value> = parts
                .parts
                .iter()
                .map(|part| match part {
                    PropPart::Hole(hole) => given(*hole as usize, 0),
                    PropPart::Fixed(fixed) => given(holes.holes.len(), *fixed as usize),
                })
                .collect();
            let at = FieldRef {
                module: component.module(),
                declaration: component.index(),
                case: None,
                field: prop as u32,
            };
            (values, at)
        };
        if parts.only_hole().is_some() {
            return Ok(values.into_iter().next().unwrap_or_else(Value::empty));
        }
        if parts.parts.is_empty() {
            // A prop the construction leaves out that has no default is an empty optional.
            let (field, name, _) = self.field(at)?;
            if !field.is_required && field.ty.admits_empty() {
                return Ok(Value::empty());
            }
            return fail(
                "nx-ir-boundary-field",
                format!("Missing required {name} props field '{}'.", field.name),
            );
        }
        self.outside(|| self.finish_prop(machine, at, parts.content, values))
    }

    /// Writes a component instance's emit table from what its handler properties' holes gave.
    pub(crate) fn set_emits(&self, id: At, holes: &PropHoles) {
        let mut live = self.live.borrow_mut();
        let Some(component) = live.component_at_mut(id) else {
            return;
        };
        component.emits = holes
            .emits
            .iter()
            .map(|hole| {
                let given = component
                    .plain
                    .get((*hole)? as usize)
                    .and_then(|plain| plain.values.first().cloned())
                    .flatten();
                match given {
                    Some(Value::Handler(handler)) => Some(handler),
                    _ => None,
                }
            })
            .collect();
    }

    /// Runs the one computation of a component instance's template node whose props are one
    /// evaluation ([`Props::Whole`]): its construction, which gives the descriptor whose fields
    /// are the props. Each hole of the node is one hole run.
    pub(crate) fn run_props(&self, machine: &Machine<'p>, id: At) -> Result<Arc<Record>> {
        let (module, declaration, template, tnode, node, around, ns) = {
            let live = self.live.borrow();
            match live.made_at(id) {
                Some(made) => (
                    made.module,
                    made.declaration,
                    made.template,
                    made.tnode,
                    made.node,
                    made.around.clone(),
                    made.ns,
                ),
                None => return internal("A component instance has no construction."),
            }
        };
        let cx = Cx {
            module,
            declaration,
            depth: 0,
        };
        if let Some((_, ir)) = self.statics.template(module, template) {
            if let Some(found) = ir.nodes.get(tnode as usize) {
                let first = found.hole_start;
                for hole in first..first.saturating_add(found.hole_count) {
                    self.charge(machine, cx, node, Site::hole(module, template, hole))?;
                }
            }
        }
        let scope = self.live.borrow().scope_ref_at(id, false);
        let environment = self.environment_of(id, true);
        let (value, reads) = self.run(
            machine,
            cx,
            node,
            scope,
            &environment,
            &around,
            None,
            ns,
            |frame| machine.eval_plain(cx, frame, node),
        )?;
        let index = self.live.borrow().comp_base(id);
        self.record(CompRef { slot: id.id, index }, reads);
        match value {
            Value::Record(record) => Ok(record),
            _ => internal("A component's construction gave no descriptor."),
        }
    }

    /// Writes a component instance's props, its emit table and the layers its descriptor
    /// carried from the descriptor's fields. A prop written the value it holds does not change.
    pub(crate) fn set_props(
        &self,
        machine: &Machine<'p>,
        id: At,
        descriptor: &Record,
    ) -> Result<()> {
        let (module, index) = match self.live.borrow().component_at(id) {
            Some(component) => (component.module(), component.index()),
            None => return internal("A component instance is gone."),
        };
        let component = self.component_decl(module, index)?;
        let first = self
            .live
            .borrow()
            .component_at(id)
            .is_none_or(|found| found.props.is_empty());
        for (prop, field) in component.props.iter().enumerate() {
            let value = get_field(&descriptor.fields, &field.name)
                .cloned()
                .unwrap_or_else(Value::empty);
            if first {
                if let Some(found) = self.live.borrow_mut().component_at_mut(id) {
                    found.props.push(Cell::new(value));
                }
            } else {
                let cell = self.live.borrow().prop_cell_ref(id, prop as u32);
                self.write(machine, cell, value)?;
            }
        }
        let mut emits = Vec::with_capacity(component.emits.len());
        for emit in &component.emits {
            let property = crate::component::handler_property(&emit.name);
            emits.push(match get_field(&descriptor.fields, &property) {
                Some(Value::Handler(handler)) => Some(Arc::clone(handler)),
                _ => None,
            });
        }
        let carried: Vec<Value> = match descriptor.get(ENV_FIELD) {
            Some(Value::Seq(entries)) => entries.to_vec(),
            _ => Vec::new(),
        };
        let old = match self.live.borrow_mut().component_at_mut(id) {
            Some(found) => {
                found.emits = emits;
                std::mem::replace(&mut found.carried, carried.clone())
            }
            None => return Ok(()),
        };
        if !first
            && !self.same(
                machine,
                &Value::seq(old.clone()),
                &Value::seq(carried.clone()),
            )?
        {
            self.mark_entries(machine, id, &old, &carried, false);
        }
        Ok(())
    }

    /// Starts a component instance whose props are set: its state from its defaults, evaluated
    /// once and forced at every depth, and its body.
    fn start(&self, machine: &Machine<'p>, id: At) -> Result<()> {
        let (module, index, name, ns) = match self.live.borrow().component_at(id) {
            Some(component) => (
                component.module(),
                component.index(),
                Arc::clone(component.name()),
                component.ns(),
            ),
            None => return internal("A component instance is gone."),
        };
        let component = self.component_decl(module, index)?;
        let Some(body) = component.body else {
            return internal("A component instance has no body.");
        };
        let cx = Cx {
            module,
            declaration: index,
            depth: 0,
        };
        let site = Site::new(module, SiteKind::Component, index);
        machine.metered(cx, None, |meter| meter.component(site))?;
        let spec = Spec {
            module,
            declaration: index,
            node: body,
            site: Some(Site::new(module, SiteKind::Node, body)),
            within: None,
            body: true,
            ctx: Ctx {
                hint: Declared::Any,
                ns,
                field: None,
                result: None,
                items: false,
            },
        };
        // The body's position stands named before its content is built, so the state defaults
        // read the environment of the body. A level's body is pending in its reserved slot.
        let below = if id.is_level() {
            At::own(id.id)
        } else {
            self.live.borrow_mut().set_child(id.id, Some(PENDING));
            At::own(PENDING)
        };
        let scope = self.live.borrow().scope_ref_at(id, true);
        let environment = self.environment_under(Some(id), below);
        // State is data: every fragment and markup formula a state default holds is evaluated
        // here, in the component's environment, and never at a later place. Nothing the
        // defaults read is recorded.
        let (state, _) = self.run(
            machine,
            cx,
            body,
            scope,
            &environment,
            &Value::empty(),
            Some(site),
            ns,
            |frame| {
                let state_path = Labeled(&name, " state");
                frame.resize(component.props.len(), None);
                machine.normalize_fields(
                    cx,
                    &component.state,
                    &[],
                    frame,
                    &Path::Root(&state_path),
                    false,
                )?;
                let first = component.props.len();
                let mut state = Vec::with_capacity(component.state.len());
                for value in frame.iter_mut().skip(first).take(component.state.len()) {
                    let mut value = value.take().unwrap_or_else(Value::empty);
                    machine.force_deep(&mut value)?;
                    state.push(machine.forcing(|| machine.settle(cx, value))?);
                }
                Ok(state)
            },
        )?;
        // A build of the rebuild model starts an instance from the state its path held.
        let seeded = self.seed.borrow().as_ref().and_then(|seed| {
            let path = self.live.borrow().path_at(id, &self.placing.borrow());
            seed.get(&path).cloned()
        });
        let state = match seeded {
            Some(seeded) if seeded.len() == state.len() => seeded,
            _ => state,
        };
        // The build of a reload starts it from the state the old program's instance held, where
        // the reload keeps it.
        let state = self.reload_state(machine, cx, id, component, state)?;
        if !id.is_level() {
            if let Some(component) = self.live.borrow_mut().component_mut(id.id) {
                component.state = state.into_iter().map(Cell::new).collect();
            }
        }
        self.build_position(machine, id, spec)?;
        Ok(())
    }

    /// Places the component a descriptor that data held names, with the descriptor's fields as
    /// props that never change and the handlers it binds for emits as its emit table, in the
    /// environment of its place with the descriptor's `$env` entries inside it.
    ///
    /// <para>The descriptor may be a host's (one from forced data is normalized a second time,
    /// which changes nothing), so its props are normalized as a component's props are at the
    /// boundary (unknown fields refused, each prop checked, defaults evaluated, handler
    /// properties split off) and its `$env` entries are checked to be this program's.</para>
    fn descriptor(
        &self,
        machine: &Machine<'p>,
        owner: Id,
        record: &Record,
        ns: u32,
    ) -> Result<Placed> {
        let name = record.type_name().unwrap_or_default();
        let Some((module, index, component)) = self.component_named(name) else {
            return fail(
                "nx-ir-component",
                format!("Component '{name}' was not found."),
            );
        };
        let cx = Cx {
            module,
            declaration: index,
            depth: 0,
        };
        let node = component.body.unwrap_or(0);
        if let Some(carried) = record.get(ENV_FIELD) {
            machine.check_captured_overrides(cx, node, carried)?;
        }
        let mut entries: Vec<Value> = match self.environment_of(At::own(owner), true) {
            Value::Seq(items) => items.to_vec(),
            _ => Vec::new(),
        };
        if let Some(Value::Seq(carried)) = record.get(ENV_FIELD) {
            entries.extend(carried.iter().cloned());
        }
        let environment = Value::seq(entries);
        let path = Labeled(name, " props");
        let supplied: Fields = record
            .fields
            .iter()
            .filter(|(field, _)| &**field != ENV_FIELD)
            .cloned()
            .collect();
        // An `ActionHandler` record names a handler only through a parent instance, and a
        // descriptor placed as data has none. A handler the descriptor's construction bound for
        // an emit stays bound: it runs against the instance whose body wrote it, as it would
        // with the construction placed where it is written.
        let supplied = machine.without_handler_records(supplied, &path)?;
        let (props, handlers) = machine.split_handler_properties(module, index, supplied, &path)?;
        let emits = component
            .emits
            .iter()
            .map(|emit| {
                let property = crate::component::handler_property(&emit.name);
                handlers
                    .iter()
                    .find(|(key, _)| **key == *property)
                    .map(|(_, handler)| Arc::clone(handler))
            })
            .collect();
        let mut frame: Frame = Vec::with_capacity(component.props.len());
        self.outside(|| {
            machine.in_environment(cx, node, &environment, &Value::empty(), || {
                machine.normalize_fields(
                    cx,
                    &component.props,
                    &props,
                    &mut frame,
                    &Path::Root(&path),
                    false,
                )
            })
        })?;
        let id = self.new_component(machine, owner, None, (module, index), name, ns, false)?;
        if let Some(found) = self.live.borrow_mut().component_at_mut(id) {
            found.props = (0..component.props.len())
                .map(|slot| {
                    Cell::new(
                        frame
                            .get(slot)
                            .cloned()
                            .flatten()
                            .unwrap_or_else(Value::empty),
                    )
                })
                .collect();
            found.emits = emits;
            if let Some(Value::Seq(carried)) = record.get(ENV_FIELD) {
                found.carried = carried.to_vec();
            }
        }
        self.start(machine, id)?;
        Ok(Placed::Component(id.id))
    }

    // ----------------------------------------------------------------------------------- root

    /// Builds the root entrypoint `root` of the entry module with `arguments` by name, and
    /// writes the op that makes its content the root.
    pub(crate) fn root(
        &self,
        machine: &Machine<'p>,
        root: &str,
        arguments: &BTreeMap<String, NxValue>,
    ) -> Result<()> {
        let entry = &self.program.entry;
        let ctx = Ctx {
            hint: Declared::Any,
            ns: namespace::HTML,
            field: None,
            result: None,
            items: false,
        };
        let child = if let Some((index, _)) = entry.entrypoint(&entry.function_entrypoints, root) {
            let site = Site::new(0, SiteKind::Function, index);
            let outer = self.metering().enter(site);
            let cells = self.arguments(machine, index, arguments);
            self.metering().enter(outer);
            if let Some(found) = self.live.borrow_mut().root_mut() {
                found.args = cells?;
            }
            let body = machine.function(0, index)?.1.body;
            self.build_position(
                machine,
                At::own(ROOT),
                Spec {
                    module: 0,
                    declaration: index,
                    node: body,
                    site: Some(Site::new(0, SiteKind::Node, body)),
                    within: Some(site),
                    body: true,
                    ctx: Ctx {
                        result: Some((0, index)),
                        ..ctx
                    },
                },
            )?
        } else if entry
            .entrypoint(&entry.component_entrypoints, root)
            .is_some()
        {
            let (index, _, component) = machine.component(root)?;
            let normalized = machine.normalize_props(index, root, component, arguments, None)?;
            let id = self
                .new_component(
                    machine,
                    ROOT,
                    None,
                    (0, index),
                    root,
                    namespace::HTML,
                    false,
                )?
                .id;
            if let Some(found) = self.live.borrow_mut().component_mut(id) {
                found.props = (0..component.props.len())
                    .map(|slot| {
                        Cell::new(
                            normalized
                                .frame
                                .get(slot)
                                .cloned()
                                .flatten()
                                .unwrap_or_else(Value::empty),
                        )
                    })
                    .collect();
            }
            if let Some(found) = self.live.borrow_mut().root_mut() {
                found.child = Some(id);
            }
            self.start(machine, At::own(id))?;
            id
        } else {
            return fail(
                "nx-ir-missing-entrypoint",
                format!("Root entrypoint '{root}' was not found."),
            );
        };
        let value = self.root_value(child);
        self.ops.borrow_mut().push(SOp::Root(value));
        Ok(())
    }

    /// The whole value of the root position.
    pub(crate) fn root_value(&self, child: Id) -> Sv {
        let body = {
            let live = self.live.borrow();
            match live.get(child).map(|slot| &slot.kind) {
                // The root component, which is no construction held at the root's position.
                Some(Kind::Component(component)) if component.held.is_none() => component.body,
                _ => Some(child),
            }
        };
        match body {
            Some(body) => self.compose(body),
            None => Sv::Empty,
        }
    }

    /// The cells of a root function's parameters, bound to `arguments` by name as a host's call
    /// binds them: an argument the host left out takes its default or the empty value.
    pub(crate) fn arguments(
        &self,
        machine: &Machine<'p>,
        index: u32,
        arguments: &BTreeMap<String, NxValue>,
    ) -> Result<Vec<(u32, Cell)>> {
        let arguments = fields_from_host(arguments, &machine.stack)?;
        let (name, function) = machine.function(0, index)?;
        let positional = function
            .params
            .iter()
            .map(|param| get_field(&arguments, &param.name).cloned())
            .collect();
        let cx = Cx {
            module: 0,
            declaration: index,
            depth: 0,
        };
        let frame = machine.bind_parameters(cx, name, function, positional, Caller::Host)?;
        Ok(frame
            .into_iter()
            .enumerate()
            .filter_map(|(slot, value)| value.map(|value| (slot as u32, Cell::new(value))))
            .collect())
    }
}

/// What one run of a for block's computation gives: the items, whether they are a list, and each
/// item's key when the loop has one.
#[derive(Debug)]
pub(crate) struct Looped {
    pub(crate) items: LoopItems,
    pub(crate) listed: bool,
    pub(crate) keys: Option<Vec<Value>>,
}

/// Fails a call whose output holds more than a live limit allows.
fn past_limit<T>(name: &'static str, value: u64, what: &str) -> Result<T> {
    fail_limit(
        Limit {
            name,
            value: Some(value),
        },
        format!("The output holds more than the {value} {what} {name} allows."),
    )
}
