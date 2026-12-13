//! The lean live tree (`add-lean-live-tree`): constructions held directly at a block position,
//! value entries for the holes the compiler marked scalar, the props of an expanded placement
//! that are aliases of the cell their hole reads, and the census of what the tree holds.
//!
//! <para>A construction alone at a block position (a row body that is one `tr`, a component's
//! body that is one element) is the position's content: its template instance or component
//! instance is the parent's child, with no leaf between. The leaf's computation, which made the
//! fragment and watched the provide scopes around the position, is kept on the held slot, so
//! what follows a change of those scopes is what the leaf's run did.</para>
//!
//! <para>A value entry is a hole's computation kept in its template instance, which writes the
//! op the block or leaf it stands for would have written: one `SET` of a value hole's field,
//! including when an `if` inside it changes branch, and one `LIST_SET` of an items hole's
//! position.</para>

use super::encode::Sv;
use super::engine::{internal, Class, Engine, PropHoles, Src, StreamInfo};
use super::flush::Change;
use super::live::{At, CellRef, Comp, CompRef, Ctx, Held, Id, Kind, ValueEntry, ENTRY, PENDING};
use super::meter::Site;
use super::place::Spec;
use crate::error::{fail, Result};
use crate::eval::{Cx, Frame, Machine};
use crate::module::Node;
use crate::value::{Fragment, ScopeRef, Value};
use nx_ir::NONE;
use std::sync::Arc;

/// The code of a value entry whose value is not one scalar.
const SCALAR: &str = "nx-ir-templates-scalar";

/// What one run of a value entry gave: its items, whether the value was a list, and the
/// branches its `if`s took.
struct EntryRun {
    values: Vec<Value>,
    listed: bool,
    branches: Vec<u32>,
}

/// What the live tree holds, by kind: what the scripts of `add-lean-live-tree` check against
/// the counts the specification states. Both runtimes give the same census for the same tree.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Census {
    /// Slots by kind: the root, realized items, component instances (whose component declares
    /// state), expanded placements (whose component declares none), template instances,
    /// blocks and rows.
    pub root: u64,
    pub realized: u64,
    pub components: u64,
    pub placements: u64,
    pub instances: u64,
    pub blocks: u64,
    pub rows: u64,
    /// Held positions: template instances, component instances, placements and folded
    /// placements held directly at a block position.
    pub held: u64,
    /// The value entries of the template instances.
    pub value_entries: u64,
    /// The prop cells of component instances and expanded placements, an alias being none,
    /// and the props given as aliases.
    pub prop_cells: u64,
    pub aliases: u64,
    /// Folded placements (D10): the levels of every slot, which are no slots.
    pub folded: u64,
}

impl Census {
    /// Every slot of the tree.
    pub fn slots(&self) -> u64 {
        [
            self.root,
            self.realized,
            self.components,
            self.placements,
            self.instances,
            self.blocks,
            self.rows,
        ]
        .iter()
        .fold(0, |total, count| total.saturating_add(*count))
    }
}

impl<'p> Engine<'p> {
    // --------------------------------------------------------------------- held constructions

    /// Whether the content of block position `spec` is a construction held directly: its node
    /// is a construction whose derivation is a stream template or an authored component.
    fn holds_directly(&self, machine: &Machine<'p>, spec: &Spec) -> Result<bool> {
        if !matches!(self.class_of(spec.module, spec.node), Class::Lazy { .. }) {
            return Ok(false);
        }
        let cx = Cx {
            module: spec.module,
            declaration: spec.declaration,
            depth: 0,
        };
        Ok(matches!(
            machine.node(cx, spec.node)?,
            Node::Element(_) | Node::Component(_) | Node::Record(_) | Node::UnionCase(_)
        ))
    }

    /// Builds block position `spec` under `parent`, which names its content: the construction
    /// held there directly, or a block. The parent names the content before what it holds is
    /// built, so that content reads the environment of the position. A level's body position is
    /// built into the level's reserved slot, as the next level or the slot's own part (D10).
    pub(crate) fn build_position(
        &self,
        machine: &Machine<'p>,
        parent: At,
        spec: Spec,
    ) -> Result<Id> {
        // Whether the parent is an own part that names its content.
        let names = !parent.is_level();
        if !self.holds_directly(machine, &spec)? {
            let block = self.new_block(parent.id, spec);
            if names {
                self.live.borrow_mut().set_child(parent.id, Some(block));
            }
            self.fill(machine, block)?;
            return Ok(block);
        }
        // The content of a level's body stands pending in the reserved slot, which the walks
        // read as that level's body.
        let below = if names {
            self.live.borrow_mut().set_child(parent.id, Some(PENDING));
            At::own(PENDING)
        } else {
            At::own(parent.id)
        };
        let cx = Cx {
            module: spec.module,
            declaration: spec.declaration,
            depth: 0,
        };
        let within = spec.within.or(spec.site);
        let (value, reads) =
            self.run_held(machine, parent, below, cx, spec.node, &spec.ctx, within)?;
        let (values, listed) = self.items_of(machine, parent, &spec.ctx, value, true)?;
        let fragment = match values.as_slice() {
            [Value::Fragment(fragment)]
                if fragment.module == spec.module && fragment.node == spec.node =>
            {
                Arc::clone(fragment)
            }
            // What a construction gave when it is evaluated whole, as inside a forcing: a leaf,
            // as it was before.
            _ => {
                let block = self.new_block(parent.id, spec);
                if names {
                    self.live.borrow_mut().set_child(parent.id, Some(block));
                }
                self.record(
                    CompRef {
                        slot: block,
                        index: 0,
                    },
                    reads,
                );
                self.fill_leaf(machine, block, &spec.ctx, values, listed)?;
                return Ok(block);
            }
        };
        // The leaf counted its one item before placing it.
        self.items_alive(1)?;
        let value = Value::Fragment(Arc::clone(&fragment));
        // A fragment the position's `Made` gives again is not kept, and a record alike in every
        // field is shared.
        let plain = plain_held(&fragment, spec.ctx.ns);
        let held = Held {
            comp: Comp::default(),
            value: (!plain).then(|| value.clone()),
            ctx: spec.ctx,
            listed,
            within,
        };
        let held = if plain {
            self.share_held(held)
        } else {
            Arc::new(held)
        };
        *self.holding.borrow_mut() = Some((parent, held));
        let placed = self.place(machine, parent.id, &value, spec.ctx.hint, spec.ctx.ns);
        let unclaimed = self.holding.borrow_mut().take().is_some();
        let id = match placed? {
            super::live::Placed::Instance(id) | super::live::Placed::Component(id)
                if !unclaimed =>
            {
                id
            }
            _ => return internal("A construction held directly made no slot of its own."),
        };
        let held = {
            let live = self.live.borrow();
            let at = if names {
                live.outer(id)
            } else {
                live.position(id, usize::from(parent.level).saturating_add(1))
            };
            live.held_comp_at(at)
        };
        let Some(at) = held else {
            return internal("A slot held directly holds no computation.");
        };
        self.record(at, reads);
        #[cfg(feature = "metered")]
        if plain {
            let live = self.live.borrow();
            let place = live.comp_place(at);
            if !same_rebuilt(self.held_value(&live, place).as_ref(), &fragment) {
                return internal("A held construction's fragment made again is another.");
            }
        }
        Ok(id)
    }

    /// Makes `at`, a level or an own part just made under `owner`, the content held directly at
    /// the position the engine is building under `owner`, when it is building one.
    pub(crate) fn adopt(&self, at: At, owner: Id) {
        let held = {
            let mut holding = self.holding.borrow_mut();
            match holding.as_ref() {
                Some((parent, _)) if parent.id == owner => holding.take(),
                _ => None,
            }
        };
        let Some((parent, held)) = held else {
            return;
        };
        let mut live = self.live.borrow_mut();
        if let Some(level) = live.level_mut(at) {
            level.component.held = Some(held);
        } else if let Some(slot) = live.get_mut(at.id) {
            match &mut slot.kind {
                Kind::Instance(instance) => Arc::make_mut(instance).held = Some(held),
                Kind::Component(component) => {
                    Arc::make_mut(component).held = Some(held);
                }
                _ => {}
            }
        }
        if !parent.is_level() {
            live.set_child(owner, Some(at.id));
        }
    }

    /// Runs the computation of a construction held under `parent`, whose content is `below`:
    /// the leaf's run, which makes the construction's fragment and charges nothing.
    #[allow(clippy::too_many_arguments)]
    fn run_held(
        &self,
        machine: &Machine<'p>,
        parent: At,
        below: At,
        cx: Cx,
        node: u32,
        ctx: &Ctx,
        within: Option<Site>,
    ) -> Result<(Value, super::engine::Reads)> {
        let scope = self.scope_at_place(parent);
        let environment = self.environment_under(Some(parent), below);
        let around = self.around_under(Some(parent), below);
        self.run(
            machine,
            cx,
            node,
            scope,
            &environment,
            &around,
            within,
            ctx.ns,
            |frame| machine.eval(cx, frame, node),
        )
    }

    /// Runs again the computation of held position `at`, a level or an own part, marked
    /// because a provide scope around its position changed: the new fragment's around and stamps
    /// are carried to it, as the leaf's run carried them to the instance it kept.
    pub(crate) fn rerun_held(&self, machine: &Machine<'p>, at: At) -> Result<()> {
        let found = {
            let live = self.live.borrow();
            let parent = live.up(at);
            match (
                parent,
                live.made_at(at),
                live.held_at(at),
                live.held_comp_at(at),
            ) {
                (Some(parent), Some(made), Some(held), Some(comp)) => Some((
                    parent,
                    Cx {
                        module: made.module,
                        declaration: made.declaration,
                        depth: 0,
                    },
                    made.node,
                    held.ctx,
                    held.within,
                    comp,
                )),
                _ => None,
            }
        };
        let Some((parent, cx, node, ctx, within, comp)) = found else {
            return internal("A slot held directly is gone.");
        };
        let (value, reads) = self.run_held(machine, parent, at, cx, node, &ctx, within)?;
        self.record(comp, reads);
        let (values, listed) = self.items_of(machine, parent, &ctx, value, true)?;
        let [Value::Fragment(fragment)] = values.as_slice() else {
            return internal("A construction held directly gave no fragment.");
        };
        if !self.kept_made(at, fragment, ctx.ns) {
            return internal("A construction held directly gave the fragment of another place.");
        }
        let fragment = Arc::clone(fragment);
        self.carry(machine, at, &fragment)?;
        let plain = plain_held(&fragment, ctx.ns);
        if let Some(held) = self.live.borrow_mut().held_at_mut(at) {
            held.value = (!plain).then(|| Value::Fragment(fragment));
            held.listed = listed;
        }
        Ok(())
    }

    // -------------------------------------------------------------------------------- aliases

    /// For each prop of the component placed as `id`, the cell the prop reads as an alias: for
    /// an expanded placement, a prop whose one hole the compiler marked an alias reads the cell
    /// its hole's node reads. A component that declares state has no alias.
    pub(crate) fn aliases(
        &self,
        machine: &Machine<'p>,
        id: At,
        (module, index): (u32, u32),
        holes: &PropHoles,
        fragment: &Fragment,
    ) -> Result<Vec<Option<CellRef>>> {
        let mut aliases = vec![None; holes.props.len()];
        if !self.component_decl(module, index)?.state.is_empty() {
            return Ok(aliases);
        }
        let cx = Cx {
            module: fragment.module,
            declaration: fragment.declaration,
            depth: 0,
        };
        for (prop, parts) in holes.props.iter().enumerate() {
            let Some(hole) = parts.only_hole() else {
                continue;
            };
            let Some(found) = holes.holes.get(hole as usize) else {
                continue;
            };
            if !found.alias || found.default || found.node == NONE {
                continue;
            }
            let Node::Slot { slot, .. } = machine.node(cx, found.node)? else {
                continue;
            };
            if let Some(alias) = aliases.get_mut(prop) {
                *alias = self.origin_of(id, *slot);
            }
        }
        Ok(aliases)
    }

    /// The cell slot `slot` is read from in the construction of the fragment component `id` was
    /// placed from: one of its captures, or a cell of the scope that made it.
    fn origin_of(&self, id: At, slot: u32) -> Option<CellRef> {
        let live = self.live.borrow();
        let made = live.made_at(id)?;
        if let Some(index) = made.captures.iter().position(|(found, _)| *found == slot) {
            return Some(live.capture_ref(id, index as u32));
        }
        let mut scope: ScopeRef = match live.creator_at(id) {
            Some(creator) if made.through => creator,
            _ => return None,
        };
        drop(live);
        loop {
            let next = {
                let live = self.live.borrow();
                let at = scope.id;
                let found = live.get(at)?;
                let place = At {
                    id: at,
                    level: scope.level,
                };
                if let Some(level) = live.level(place) {
                    let component = &level.component;
                    if scope.body {
                        let props = component.props.len().max(component.aliases.len());
                        return ((slot as usize) < props).then(|| live.prop_ref(place, slot));
                    }
                    let made = component.made.as_ref()?;
                    if let Some(index) = made.captures.iter().position(|(found, _)| *found == slot)
                    {
                        return Some(live.capture_ref(place, index as u32));
                    }
                    match live.creator_at(place) {
                        Some(creator) if made.through => creator,
                        _ => return None,
                    }
                } else {
                    match &found.kind {
                        Kind::Root(root) => {
                            return root
                                .args
                                .iter()
                                .position(|(found, _)| *found == slot)
                                .map(|index| CellRef::Arg(index as u32));
                        }
                        Kind::Realized(realized) => {
                            return realized
                                .args
                                .iter()
                                .position(|(found, _)| *found == slot)
                                .map(|index| CellRef::Param(at, index as u32));
                        }
                        Kind::Row(row) => {
                            if row.item_slot == slot {
                                return Some(CellRef::Item(at));
                            }
                            if row.index_slot == Some(slot) {
                                return Some(CellRef::Index(at));
                            }
                            let parent = found.parent?;
                            drop(live);
                            self.scope_at(parent)
                        }
                        Kind::Component(component) if scope.body => {
                            let props = component.props.len().max(component.aliases.len());
                            let slot = slot as usize;
                            if slot < props {
                                return Some(live.prop_ref(At::own(at), slot as u32));
                            }
                            let state = slot.checked_sub(props)?;
                            return (state < component.state.len())
                                .then_some(CellRef::State(at, state as u32));
                        }
                        Kind::Component(_) | Kind::Instance(_) => {
                            let made = live.made(at)?;
                            if let Some(index) =
                                made.captures.iter().position(|(found, _)| *found == slot)
                            {
                                return Some(CellRef::Capture(at, index as u32));
                            }
                            match live.creator_at(At::own(at)) {
                                Some(creator) if made.through => creator,
                                _ => return None,
                            }
                        }
                        Kind::Block(_) | Kind::Reserved => return None,
                    }
                }
            };
            scope = next;
        }
    }

    // ---------------------------------------------------------------------------- value entries

    /// Builds the value entry of stream hole `hole` of template instance `id`.
    pub(crate) fn build_entry(
        &self,
        machine: &Machine<'p>,
        id: Id,
        info: &StreamInfo,
        hole: usize,
    ) -> Result<()> {
        let entry = {
            let mut live = self.live.borrow_mut();
            let Some(instance) = live.instance_mut(id) else {
                return internal("A template instance is gone.");
            };
            instance.holes.push(ENTRY);
            instance.entries.push(ValueEntry {
                hole: hole as u32,
                comp: Comp::default(),
                value: Value::empty(),
                placed: None,
                listed: true,
                branches: Vec::new(),
            });
            instance.entries.len().saturating_sub(1)
        };
        let run = self.run_entry(machine, id, info, entry)?;
        // A new leaf's items are counted together, before any is placed.
        self.items_alive(run.values.len() as u64)?;
        let item = match run.values.into_iter().next() {
            Some(value) => Some((self.place_scalar(machine, info, hole, &value)?, value)),
            None => None,
        };
        let mut live = self.live.borrow_mut();
        if let Some(found) = live
            .instance_mut(id)
            .and_then(|instance| instance.entries.get_mut(entry))
        {
            if let Some((placed, value)) = item {
                found.placed = Some(placed);
                found.value = value;
            }
            found.listed = run.listed;
            found.branches = run.branches;
        }
        Ok(())
    }

    /// Places a value entry's one item, which holds no node, and counts its strings.
    fn place_scalar(
        &self,
        machine: &Machine<'p>,
        info: &StreamInfo,
        hole: usize,
        value: &Value,
    ) -> Result<Sv> {
        let hint = info
            .holes
            .get(hole)
            .map_or(nx_value_stream::schema::Declared::Any, |shape| shape.hint);
        let placed = self.place(machine, ENTRY, value, hint, 0)?;
        self.hold_placed(&placed);
        match placed {
            super::live::Placed::Inline(value) => Ok(value),
            _ => internal("A value entry placed a node."),
        }
    }

    /// The computation index of value entry `entry` of instance `id`.
    fn entry_comp(&self, id: Id, entry: usize) -> CompRef {
        let plain = self
            .live
            .borrow()
            .instance(id)
            .map_or(0, |instance| instance.plain.len());
        CompRef {
            slot: id,
            index: plain.saturating_add(entry) as u32,
        }
    }

    /// Runs value entry `entry` of instance `id`: one hole run at its hole's site, the hole's
    /// node evaluated as ordinary evaluation evaluates it, normalized as a leaf's value is,
    /// and checked to be one scalar.
    fn run_entry(
        &self,
        machine: &Machine<'p>,
        id: Id,
        info: &StreamInfo,
        entry: usize,
    ) -> Result<EntryRun> {
        let (module, declaration, template, hole) = {
            let live = self.live.borrow();
            let Some(instance) = live.instance(id) else {
                return internal("A template instance is gone.");
            };
            let Some(found) = instance.entries.get(entry) else {
                return internal("A template instance has no such value entry.");
            };
            (
                instance.made.module,
                instance.made.declaration,
                instance.made.template,
                found.hole as usize,
            )
        };
        let (Some(shape), Some(stream_hole)) =
            (info.holes.get(hole), info.template.holes.get(hole))
        else {
            return internal("A stream template has no such hole.");
        };
        let Src::Block {
            hole: ir_hole,
            node,
        } = shape.src
        else {
            return internal("A value entry's hole is no value or items hole.");
        };
        let cx = Cx {
            module,
            declaration,
            depth: 0,
        };
        let site = Site::hole(module, template, ir_hole);
        self.charge(machine, cx, node, site)?;
        let ns = info
            .child_ns
            .get(stream_hole.tnode as usize)
            .copied()
            .unwrap_or(nx_value_stream::wire::namespace::HTML);
        let ctx = Ctx {
            hint: shape.hint,
            ns,
            field: shape.field,
            result: None,
            items: shape.layout.is_some(),
        };
        let scope = self.live.borrow().scope_ref(id, false);
        let environment = self.environment_of(At::own(id), true);
        let around = self.around_of(At::own(id), true);
        let mut branches = Vec::new();
        let (value, reads) = self.run(
            machine,
            cx,
            node,
            scope,
            &environment,
            &around,
            Some(site),
            ns,
            |frame| self.entry_eval(machine, cx, frame, node, &mut branches),
        )?;
        self.record(self.entry_comp(id, entry), reads);
        let (values, listed) = self.items_of(machine, At::own(id), &ctx, value, true)?;
        let scalar = values.iter().all(|value| {
            matches!(
                value,
                Value::Bool(_) | Value::Int(_) | Value::Float(_) | Value::Str(_) | Value::Case(_)
            )
        });
        let one = match values.len() {
            0 => shape.layout.is_none(),
            1 => !listed,
            _ => false,
        };
        if !(scalar && one) {
            return fail(
                SCALAR,
                format!(
                    "Template {template} marks hole {ir_hole} scalar, but its value is not one \
                     scalar."
                ),
            );
        }
        Ok(EntryRun {
            values,
            listed,
            branches,
        })
    }

    /// Evaluates a value entry's node as ordinary evaluation does, noting the branch each `if`
    /// and `ifIs` on the way to the value takes.
    fn entry_eval(
        &self,
        machine: &Machine<'p>,
        cx: Cx,
        frame: &mut Frame,
        node: u32,
        branches: &mut Vec<u32>,
    ) -> Result<Value> {
        let taken = match machine.node(cx, node)? {
            Node::If {
                condition,
                then,
                otherwise,
            } => {
                let value = machine.eval(cx, frame, *condition)?;
                if machine.boolean(cx, node, &value, "if condition")? {
                    Some(*then)
                } else {
                    *otherwise
                }
            }
            Node::IfIs {
                scrutinee,
                arms,
                otherwise,
            } => machine.taken_arm(cx, frame, *scrutinee, arms, *otherwise)?,
            _ => return machine.eval(cx, frame, node),
        };
        branches.push(taken.unwrap_or(NONE));
        match taken {
            Some(branch) => self.entry_eval(machine, cx, frame, branch, branches),
            None => Ok(Value::empty()),
        }
    }

    /// Runs value entry `entry` of instance `id` again, and writes what changed: the ops the
    /// if block or leaf it stands for would have written.
    pub(crate) fn rerun_entry(
        &self,
        machine: &Machine<'p>,
        id: Id,
        info: &StreamInfo,
        entry: usize,
    ) -> Result<()> {
        let run = self.run_entry(machine, id, info, entry)?;
        let (hole, old_value, old_placed, old_listed, old_branches) = {
            let live = self.live.borrow();
            let Some(found) = live
                .instance(id)
                .and_then(|instance| instance.entries.get(entry))
            else {
                return internal("A value entry is gone.");
            };
            (
                found.hole as usize,
                found.value.clone(),
                found.placed.clone(),
                found.listed,
                found.branches.clone(),
            )
        };
        let new = run.values.into_iter().next();
        let old_count = u32::from(old_placed.is_some());
        let new_count = u32::from(new.is_some());
        let layout = info
            .holes
            .get(hole)
            .is_some_and(|shape| shape.layout.is_some());
        // A branch that changes rebuilds what the old one held: the if block's one splice,
        // when either holds an item.
        let branched = old_branches != run.branches;
        let same = match (&old_placed, &new) {
            (None, None) => true,
            (Some(_), Some(value)) => !branched && self.same(machine, &old_value, value)?,
            _ => false,
        };
        let mut placed = old_placed.clone();
        let mut value = old_value;
        let mut change = None;
        let mut dropped = None;
        if !same {
            if let Some(next) = new {
                self.items_alive(1)?;
                let sv = self.place_scalar(machine, info, hole, &next)?;
                change = Some(match old_placed.as_ref() {
                    Some(_) if !branched => Change::Set {
                        at: 0,
                        value: sv.clone(),
                    },
                    _ => Change::Splice {
                        at: 0,
                        remove: old_count,
                        insert: vec![sv.clone()],
                    },
                });
                placed = Some(sv);
                value = next;
            } else {
                change = Some(Change::Splice {
                    at: 0,
                    remove: old_count,
                    insert: Vec::new(),
                });
                placed = None;
                value = Value::empty();
            }
            dropped = old_placed;
        }
        {
            let mut live = self.live.borrow_mut();
            if let Some(found) = live
                .instance_mut(id)
                .and_then(|instance| instance.entries.get_mut(entry))
            {
                found.value = value;
                found.placed = placed;
                found.listed = run.listed;
                found.branches = run.branches;
            }
        }
        let written = if branched {
            old_count > 0 || new_count > 0
        } else {
            change.is_some() || old_listed != run.listed
        };
        if written {
            self.entry_changed(id, info, hole, change, layout)?;
        }
        if let Some(dropped) = dropped {
            self.items_gone(1);
            self.release(&dropped);
        }
        Ok(())
    }

    /// Writes the op for a change of value entry `hole` of `instance`: its field whole for a
    /// value hole, and list ops at its position for an items hole.
    fn entry_changed(
        &self,
        instance: Id,
        info: &StreamInfo,
        hole: usize,
        change: Option<Change>,
        layout: bool,
    ) -> Result<()> {
        let (base, offset) = {
            let live = self.live.borrow();
            let Some(found) = live.instance(instance) else {
                return Ok(());
            };
            let mut offset: u32 = 0;
            if let Some((entries, position)) =
                info.holes.get(hole).and_then(|shape| shape.layout.as_ref())
            {
                for entry in entries.iter().take(*position) {
                    offset = offset.saturating_add(match entry {
                        super::engine::Entry::One => 1,
                        super::engine::Entry::Hole(other) => live.hole_len(found, *other as usize),
                    });
                }
            }
            (found.base, offset)
        };
        let Some(shape) = info.template.holes.get(hole) else {
            return Ok(());
        };
        let Some(Some(node)) = info.offsets.get(shape.tnode as usize) else {
            return internal("A hole's node has no id.");
        };
        let node = base.saturating_add(*node);
        self.write_field(
            node,
            shape.field,
            offset,
            change,
            layout,
            instance,
            info,
            hole,
        );
        Ok(())
    }

    /// The whole value of stream hole `index` of `instance` when it is a value entry, as an
    /// `INSTANCE` or a `SET` writes it.
    pub(crate) fn entry_value(
        &self,
        instance: Id,
        hole: &super::engine::HoleInfo,
        index: usize,
    ) -> Option<Sv> {
        let live = self.live.borrow();
        let found = live.instance(instance)?;
        let entry = found.entries.get(found.entry_of(index)?)?;
        let items: Vec<Sv> = entry.placed.iter().cloned().collect();
        if hole.layout.is_some() {
            return Some(if items.is_empty() {
                Sv::Empty
            } else {
                Sv::List(items)
            });
        }
        let value = match items.len() {
            0 => Sv::Empty,
            1 if !entry.listed => items.into_iter().next().unwrap_or(Sv::Empty),
            _ => Sv::List(items),
        };
        drop(live);
        Some(match value {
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
        })
    }
}

impl super::live::Live {
    /// What the tree holds, by kind, under `program`, the program it was built under.
    pub(crate) fn census(&self, program: &crate::program::ProgramData) -> Census {
        let mut census = Census::default();
        for id in self.ids() {
            let Some(slot) = self.get(id) else {
                continue;
            };
            for level in &slot.levels {
                let component = &level.component;
                census.folded = census.folded.saturating_add(1);
                census.held = census
                    .held
                    .saturating_add(u64::from(component.held.is_some()));
                let aliases = component
                    .aliases
                    .iter()
                    .filter(|alias| alias.is_some())
                    .count();
                census.aliases = census.aliases.saturating_add(aliases as u64);
                census.prop_cells = census
                    .prop_cells
                    .saturating_add(component.props.len().saturating_sub(aliases) as u64);
            }
            match &slot.kind {
                Kind::Reserved => {}
                Kind::Root(_) => census.root = census.root.saturating_add(1),
                Kind::Realized(_) => census.realized = census.realized.saturating_add(1),
                Kind::Block(_) => census.blocks = census.blocks.saturating_add(1),
                Kind::Row(_) => census.rows = census.rows.saturating_add(1),
                Kind::Instance(instance) => {
                    census.instances = census.instances.saturating_add(1);
                    census.held = census
                        .held
                        .saturating_add(u64::from(instance.held.is_some()));
                    census.value_entries = census
                        .value_entries
                        .saturating_add(instance.entries.len() as u64);
                }
                Kind::Component(component) => {
                    let stateful = program
                        .linked(component.module())
                        .and_then(|linked| linked.module.declaration(component.index()))
                        .is_some_and(|declaration| match &declaration.kind {
                            crate::module::DeclarationKind::Component(decl) => {
                                !decl.state.is_empty()
                            }
                            _ => false,
                        });
                    if stateful {
                        census.components = census.components.saturating_add(1);
                    } else {
                        census.placements = census.placements.saturating_add(1);
                    }
                    census.held = census
                        .held
                        .saturating_add(u64::from(component.held.is_some()));
                    let aliases = component
                        .aliases
                        .iter()
                        .filter(|alias| alias.is_some())
                        .count();
                    census.aliases = census.aliases.saturating_add(aliases as u64);
                    census.prop_cells = census
                        .prop_cells
                        .saturating_add(component.props.len().saturating_sub(aliases) as u64);
                }
            }
        }
        census
    }

    /// How many items of the stream stream hole `hole` of `instance` holds: its value entry's
    /// item, or its block's.
    pub(crate) fn hole_len(&self, instance: &super::live::Instance, hole: usize) -> u32 {
        match instance.entry_of(hole) {
            Some(entry) => instance
                .entries
                .get(entry)
                .map_or(0, |entry| u32::from(entry.placed.is_some())),
            None => instance
                .holes
                .get(hole)
                .map_or(0, |block| self.len_of(*block)),
        }
    }
}

/// Whether `fragment`, held at a position of namespace `ns`, is the one
/// [`Engine::held_value`] makes again from the `Made` its placement keeps, so the position need
/// not keep it: a held construction's fragment, with call depth 0, no deferred node, no capture
/// and no stamp. Its `Made` holds the rest: the template, the creator, the around and the data
/// environment.
fn plain_held(fragment: &Fragment, ns: u32) -> bool {
    fragment.depth == 0
        && fragment.deferred.is_none()
        && fragment.through
        && fragment.frame.iter().all(Option::is_none)
        && fragment.stamps.is_empty()
        && fragment.ns == (fragment.tnode != 0).then_some(ns)
}

/// Whether `rebuilt`, the fragment a held position makes again, is `fragment` in every field.
#[cfg(feature = "metered")]
fn same_rebuilt(rebuilt: Option<&Value>, fragment: &Fragment) -> bool {
    let Some(Value::Fragment(rebuilt)) = rebuilt else {
        return false;
    };
    let same_value = |a: &Value, b: &Value| match (a, b) {
        (Value::Seq(a), Value::Seq(b)) => Arc::ptr_eq(a, b) || (a.is_empty() && b.is_empty()),
        _ => false,
    };
    rebuilt.module == fragment.module
        && rebuilt.declaration == fragment.declaration
        && rebuilt.depth == fragment.depth
        && rebuilt.node == fragment.node
        && rebuilt.template == fragment.template
        && rebuilt.tnode == fragment.tnode
        && rebuilt.type_name == fragment.type_name
        && same_value(&rebuilt.around, &fragment.around)
        && same_value(&rebuilt.environment, &fragment.environment)
        && rebuilt.stamps.is_empty()
        && rebuilt.ns == fragment.ns
        && rebuilt.deferred == fragment.deferred
        && rebuilt.scope == fragment.scope
        && rebuilt.through == fragment.through
}
