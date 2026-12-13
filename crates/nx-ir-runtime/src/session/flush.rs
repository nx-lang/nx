//! Updating the live tree: the pass that runs each marked computation once, in tree order, the
//! reconciliation of what a computation gives with what its block holds, and the ops that say
//! what changed.

use super::encode::{each_string, SOp, Sv};
use super::engine::{
    internal, Engine, Entry, PropPart, PropTarget, Props, Src, Stream, StreamInfo,
};
use super::identity::signature;
use super::live::{
    At, BlockKind, CellRef, Comp, CompRef, Ctx, Id, Item, Kind, Mark, Placed, Slot, ENTRY, LEVEL,
    ROOT,
};
use super::place::Spec;
use crate::error::Result;
use crate::eval::{Cx, Machine};
use crate::value::{Fragment, Value};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

/// A template instance's stream template and its stream holes in the order a flush visits them.
type EntryOrder = (Arc<Stream>, Vec<(u32, Id)>);

/// One change to the items of a block's content, at positions counted from the block's start.
#[derive(Debug)]
pub(crate) enum Change {
    Set {
        at: u32,
        value: Sv,
    },
    Splice {
        at: u32,
        remove: u32,
        insert: Vec<Sv>,
    },
    Move {
        from: u32,
        to: u32,
    },
}

/// Where the content of a block is in the stream.
enum Sink {
    Root,
    /// The whole content of a realized item.
    Item(Id),
    /// The value of a stream hole, written whole or, while it stays a list, by list ops on
    /// the items from `offset`.
    Value {
        instance: Id,
        hole: usize,
        offset: u32,
    },
    /// A run of items of a list field, starting at `offset`.
    List {
        node: u32,
        field: u32,
        offset: u32,
    },
}

impl<'p> Engine<'p> {
    /// Whether two values are the same as a host would see them written, with fragments compared
    /// as the same fragment.
    pub(crate) fn same(&self, machine: &Machine<'p>, left: &Value, right: &Value) -> Result<bool> {
        crate::kept::same_written(
            left,
            right,
            false,
            &crate::eval::Meter::uncharged(self.program),
            &machine.stack,
        )
    }

    /// Writes a cell. A value that is the same as the one held changes nothing; any other marks
    /// every computation whose record holds the cell.
    pub(crate) fn write(&self, machine: &Machine<'p>, cell: CellRef, value: Value) -> Result<bool> {
        let held = match self.live.borrow().cell(cell) {
            Some(found) => found.value.clone(),
            None => return internal("A cell of the live tree is gone."),
        };
        if self.same(machine, &held, &value)? {
            return Ok(false);
        }
        let mut live = self.live.borrow_mut();
        let readers: Vec<CompRef> = match live.cell_mut(cell) {
            Some(found) => {
                found.value = value;
                found.readers.iter().copied().collect()
            }
            None => Vec::new(),
        };
        let mut tables = self.journaled.borrow_mut();
        for reader in readers {
            tables.mark(&live, reader, Mark::Run);
        }
        Ok(true)
    }

    /// Marks the computations whose environment takes entries from slot `source`, where the
    /// entries `old` gave way to `new`: the readers of the values those set have their records
    /// checked, and with `around` what captured the entries runs.
    pub(crate) fn mark_entries(
        &self,
        machine: &Machine<'p>,
        source: At,
        old: &[Value],
        new: &[Value],
        around: bool,
    ) {
        let mut keys = BTreeSet::new();
        let known = machine.entry_keys(old, &mut keys) && machine.entry_keys(new, &mut keys);
        self.mark_watchers(source, true, known.then_some(&keys), around);
    }

    // ---------------------------------------------------------------------------------- marks

    /// Marks the computations that take from `source`, a slot or a level, what changed there:
    /// see [`Journaled::mark_watchers`](super::tables::Journaled::mark_watchers).
    pub(crate) fn mark_watchers(
        &self,
        source: At,
        environment: bool,
        keys: Option<&BTreeSet<crate::environment::EnvKey>>,
        around: bool,
    ) {
        self.journaled.borrow_mut().mark_watchers(
            &self.live.borrow(),
            source,
            environment,
            keys,
            around,
        );
    }

    /// Marks slot `id` for the next flush to visit, with no computation of it marked.
    pub(crate) fn mark_slot(&self, id: Id) {
        self.journaled
            .borrow_mut()
            .mark_slot(&self.live.borrow(), id);
    }

    /// Clears the mark of a computation whose record is written, replaced or dropped.
    pub(crate) fn clear_mark(&self, at: CompRef) {
        self.journaled.borrow_mut().clear_mark(at);
    }

    /// Whether a computation of slot `id` is marked.
    pub(crate) fn holds_mark(&self, id: Id) -> bool {
        self.journaled
            .borrow()
            .marks()
            .holds(&self.live.borrow(), id)
    }

    /// Whether the flush has something to do at slot `id` or below it.
    fn has_work(&self, id: Id) -> bool {
        let tables = self.journaled.borrow();
        tables.marks().is_marked(id) || tables.marks().is_below(id)
    }

    /// Frees slot `id` and returns what it held. The marks of its computations and its own
    /// are cleared first, while the slot still says how many computations it has, so a slot
    /// that takes the id later inherits nothing.
    fn free_slot(&self, id: Id) -> Option<Slot> {
        let mut live = self.live.borrow_mut();
        self.journaled.borrow_mut().clear_slot(&live, id);
        live.remove(id)
    }

    // ---------------------------------------------------------------------------------- flush

    /// Runs every marked computation once, in one pass over the live tree in pre-order. What a
    /// computation marks is in its own slot, where it is taken before the slot is left, or
    /// under it, where the pass has yet to come: a slot left behind marked is an error.
    pub(crate) fn update(&self, machine: &Machine<'p>) -> Result<()> {
        self.visit(machine, ROOT)?;
        if self.has_work(ROOT) {
            return internal("A flush left a computation marked.");
        }
        // Every marked slot has the slots above it noted, up to the root: with the root clear
        // nothing is marked.
        debug_assert!(
            self.journaled.borrow().marks().is_empty(),
            "a flush left a mark the root does not know of"
        );
        Ok(())
    }

    pub(crate) fn visit(&self, machine: &Machine<'p>, id: Id) -> Result<()> {
        if !machine.stack.within() {
            return machine.stack.value_too_deep();
        }
        if self.live.borrow().realized(id).is_some() {
            return self.visit_item(machine, id);
        }
        let marked = {
            let mut tables = self.journaled.borrow_mut();
            let marks = tables.marks();
            if !(marks.is_marked(id) || marks.is_below(id)) || self.live.borrow().get(id).is_none()
            {
                return Ok(());
            }
            tables.clear_marked(id)
        };
        // A template instance's value entries run in hole order among its holes' blocks.
        let entries = self.entry_order(id);
        if marked {
            self.live.borrow_mut().running = Some(id);
            let ran = self.rerun(machine, id);
            self.live.borrow_mut().running = None;
            ran?;
            if entries.is_none() && self.holds_mark(id) {
                return internal("A flush left a computation of a slot it ran marked.");
            }
        }
        let children = self.children(id);
        match &entries {
            Some((stream, order)) => {
                let Stream::Template(info) = &**stream else {
                    return internal("A template instance has no stream template.");
                };
                for (hole, child) in order {
                    if *child != ENTRY {
                        self.visit(machine, *child)?;
                        continue;
                    }
                    if !marked {
                        continue;
                    }
                    let entry = self
                        .live
                        .borrow()
                        .instance(id)
                        .and_then(|instance| instance.entry_of(*hole as usize));
                    let Some(entry) = entry else {
                        return internal("A template instance has no such value entry.");
                    };
                    let plain = self
                        .live
                        .borrow()
                        .instance(id)
                        .map_or(0, |instance| instance.plain.len());
                    let at = CompRef {
                        slot: id,
                        index: plain.saturating_add(entry) as u32,
                    };
                    self.live.borrow_mut().running = Some(id);
                    let ran = match self.take_mark(machine, at) {
                        Ok(true) => self.rerun_entry(machine, id, info, entry),
                        Ok(false) => Ok(()),
                        Err(error) => Err(error),
                    };
                    self.live.borrow_mut().running = None;
                    ran?;
                }
                if self.holds_mark(id) {
                    return internal("A flush left a computation of a slot it ran marked.");
                }
            }
            None => {
                for child in &children {
                    self.visit(machine, *child)?;
                }
            }
        }
        // The realized items of an instance's elements, after the instance's own content.
        self.visit_items(machine, id)?;
        let mut tables = self.journaled.borrow_mut();
        let marks = tables.marks();
        // A slot the pass has left is marked again only by a write that reached backwards. A
        // child the pass dropped has no mark: freeing a slot clears them.
        let behind = children
            .iter()
            .any(|child| marks.is_marked(*child) || marks.is_below(*child));
        if behind || marks.is_marked(id) {
            return internal("A flush marked a computation it had already passed.");
        }
        tables.clear_below(id);
        Ok(())
    }

    /// For a template instance with value entries, its stream template and each stream hole in
    /// the order a flush visits them, with its block or [`ENTRY`].
    fn entry_order(&self, id: Id) -> Option<EntryOrder> {
        let live = self.live.borrow();
        let instance = live.instance(id)?;
        if instance.entries.is_empty() {
            return None;
        }
        let Stream::Template(info) = &*instance.stream else {
            return None;
        };
        let order = info
            .order
            .iter()
            .filter_map(|hole| Some((*hole, *instance.holes.get(*hole as usize)?)))
            .collect();
        Some((Arc::clone(&instance.stream), order))
    }

    /// The slots directly under a slot, in the order a flush visits them.
    pub(crate) fn children(&self, id: Id) -> Vec<Id> {
        let live = self.live.borrow();
        let Some(slot) = live.get(id) else {
            return Vec::new();
        };
        match &slot.kind {
            Kind::Reserved => Vec::new(),
            Kind::Root(root) => root.child.iter().copied().collect(),
            Kind::Realized(realized) => realized.body.iter().copied().collect(),
            Kind::Component(component) => component.body.iter().copied().collect(),
            Kind::Row(row) => row.body.iter().copied().collect(),
            Kind::Instance(instance) => match &*instance.stream {
                Stream::Template(info) => info
                    .order
                    .iter()
                    .filter_map(|hole| instance.holes.get(*hole as usize).copied())
                    .filter(|block| *block != ENTRY)
                    .collect(),
                Stream::Component => Vec::new(),
            },
            Kind::Block(block) => match &block.kind {
                BlockKind::Leaf { items } => {
                    let mut out = Vec::new();
                    for item in items {
                        placed_slots(&item.placed, &mut out);
                    }
                    out
                }
                BlockKind::If { body, .. } | BlockKind::Provide { body, .. } => {
                    body.iter().copied().collect()
                }
                BlockKind::For { rows } => rows.clone(),
                BlockKind::Seq { elements } => elements.clone(),
            },
        }
    }

    /// Takes the mark of a computation: whether it is to run. One marked to be checked runs
    /// only when an input of its record does not hold in the environment of its place.
    pub(crate) fn take_mark(&self, machine: &Machine<'p>, at: CompRef) -> Result<bool> {
        let mark = self.journaled.borrow_mut().clear_mark(at);
        if mark != Mark::Check {
            return Ok(mark == Mark::Run && self.live.borrow().comp(at).is_some());
        }
        let (inputs, verified) = match self.live.borrow().comp(at) {
            Some(comp) => (Arc::clone(&comp.inputs), comp.verified),
            None => return Ok(false),
        };
        if inputs.is_empty() {
            return Ok(false);
        }
        let found = {
            let live = self.live.borrow();
            let place = live.comp_place(at);
            match live.get(at.slot).map(|slot| &slot.kind) {
                _ if place.is_level()
                    || matches!(
                        live.get(at.slot).map(|slot| &slot.kind),
                        Some(Kind::Instance(_) | Kind::Component(_))
                    ) =>
                {
                    // A held position's own computation stands where the leaf it replaces
                    // stood: above the position, not inside what it holds, as it runs and as
                    // `Live::sources_of` walks it.
                    let own = live.held_comp_at(place) != Some(at);
                    live.made_at(place)
                        .map(|made| (made.module, made.declaration, made.node, place, own))
                }
                Some(Kind::Block(block)) => {
                    Some((block.module, block.declaration, block.node, place, false))
                }
                _ => None,
            }
        };
        let Some((module, declaration, node, place, own)) = found else {
            return Ok(true);
        };
        let cx = Cx {
            module,
            declaration,
            depth: 0,
        };
        let environment = self.environment_of(place, own);
        let around = self.around_of(place, own);
        let holds = self.outside(|| {
            machine.in_environment(cx, node, &environment, &around, || {
                machine.record_holds(&inputs, verified)
            })
        })?;
        // A record that holds takes the revision it was checked at, which the next check
        // compares its inputs with: a write of the record, and so of its page.
        if holds {
            let revision = self.live.borrow().kept.revision;
            if let Some(comp) = self.live.borrow_mut().comp_mut(at) {
                comp.verified = revision;
            }
        }
        Ok(!holds)
    }

    /// Runs the marked computations of one slot: each level's, outermost first, in the order
    /// of the placement slots they replace, then the own part's (D10, *Flushing*).
    fn rerun(&self, machine: &Machine<'p>, id: Id) -> Result<()> {
        enum What {
            Block,
            Instance(Arc<Stream>, usize),
            Component(usize),
            Other,
        }
        let levels = self.live.borrow().levels(id).len();
        for level in 0..levels {
            let at = At::level(id, level);
            let held = self.live.borrow().held_comp_at(at);
            if let Some(comp) = held {
                if self.take_mark(machine, comp)? {
                    self.rerun_held(machine, at)?;
                }
            }
            let count = self
                .live
                .borrow()
                .level(at)
                .map_or(0, |level| level.component.plain.len());
            self.rerun_props(machine, at, count)?;
        }
        let what = {
            let live = self.live.borrow();
            match live.get(id).map(|slot| &slot.kind) {
                Some(Kind::Block(_)) => What::Block,
                Some(Kind::Instance(instance)) => {
                    What::Instance(Arc::clone(&instance.stream), instance.plain.len())
                }
                Some(Kind::Component(component)) => What::Component(component.plain.len()),
                _ => What::Other,
            }
        };
        // A construction held directly runs first, as the leaf it stands for did.
        let held = self.live.borrow().held_comp_at(At::own(id));
        if let Some(at) = held {
            if self.take_mark(machine, at)? {
                self.rerun_held(machine, At::own(id))?;
            }
        }
        match what {
            What::Block => self.rerun_block(machine, id),
            What::Instance(stream, count) => {
                let Stream::Template(info) = &*stream else {
                    return Ok(());
                };
                for index in 0..count {
                    if self.take_mark(
                        machine,
                        CompRef {
                            slot: id,
                            index: index as u32,
                        },
                    )? {
                        self.rerun_plain(machine, id, info, index)?;
                    }
                }
                Ok(())
            }
            What::Component(count) => self.rerun_props(machine, At::own(id), count),
            What::Other => Ok(()),
        }
    }

    /// Runs the marked prop computations of `id`, a component instance or a level, of which it
    /// holds `count`.
    fn rerun_props(&self, machine: &Machine<'p>, id: At, count: usize) -> Result<()> {
        if count == 0 {
            return Ok(());
        }
        let base = self.live.borrow().comp_base(id);
        let comp = |index: usize| CompRef {
            slot: id.id,
            index: base.saturating_add(index as u32),
        };
        let props = self.props_at(machine, id)?;
        let holes = match &*props {
            Props::Whole => {
                if self.take_mark(machine, comp(0))? {
                    let descriptor = self.run_props(machine, id)?;
                    self.set_props(machine, id, &descriptor)?;
                }
                return Ok(());
            }
            Props::Holes(holes) => holes,
        };
        // Each marked hole runs by itself, and then the props and the handlers they give are
        // written: a prop written the value it holds does not change. A default runs when its
        // prop is reached, after the props it may read are written.
        let mut changed = vec![false; holes.props.len()];
        let mut emits = false;
        for index in 0..count {
            if holes.holes.get(index).is_some_and(|hole| hole.default)
                || !self.take_mark(machine, comp(index))?
            {
                continue;
            }
            self.run_prop(machine, id, holes, index)?;
            match holes.holes.get(index).map(|hole| hole.target) {
                Some(PropTarget::Prop(prop)) => {
                    if let Some(changed) = changed.get_mut(prop as usize) {
                        *changed = true;
                    }
                }
                Some(PropTarget::Emit(_)) => emits = true,
                None => {
                    for (parts, changed) in holes.props.iter().zip(changed.iter_mut()) {
                        *changed |= parts
                            .parts
                            .iter()
                            .any(|part| matches!(part, PropPart::Fixed(_)));
                    }
                }
            }
        }
        for (prop, (parts, changed)) in holes.props.iter().zip(changed).enumerate() {
            let mut changed = changed;
            if let Some(default) = holes.default_of(parts) {
                if self.take_mark(machine, comp(default))? {
                    self.run_prop(machine, id, holes, default)?;
                    changed = true;
                }
            }
            if changed {
                let value = self.prop_value(machine, id, holes, prop)?;
                let cell = self.live.borrow().prop_cell_ref(id, prop as u32);
                self.write(machine, cell, value)?;
            }
        }
        if emits {
            self.set_emits(id, holes);
        }
        Ok(())
    }

    fn rerun_plain(
        &self,
        machine: &Machine<'p>,
        id: Id,
        info: &StreamInfo,
        index: usize,
    ) -> Result<()> {
        let values = self.run_plain(machine, id, info, index)?;
        let old = {
            let mut live = self.live.borrow_mut();
            match live
                .instance_mut(id)
                .and_then(|instance| instance.plain.get_mut(index))
            {
                Some(plain) => std::mem::replace(&mut plain.values, values.clone()),
                None => return Ok(()),
            }
        };
        for (hole, shape) in info.holes.iter().enumerate() {
            let Src::Plain { plain, at } = shape.src else {
                continue;
            };
            if plain as usize != index {
                continue;
            }
            let new = values.get(at as usize).cloned().flatten();
            let was = old.get(at as usize).cloned().flatten();
            let same = match (&was, &new) {
                (None, None) => true,
                (Some(was), Some(new)) => self.same(machine, was, new)?,
                _ => false,
            };
            if same {
                continue;
            }
            let block = self
                .live
                .borrow()
                .instance(id)
                .and_then(|instance| instance.holes.get(hole).copied());
            let Some(block) = block else {
                continue;
            };
            let ctx = match self.live.borrow().block(block) {
                Some(found) => found.ctx,
                None => continue,
            };
            let unset = new.is_none();
            let (items, listed) = match new {
                Some(value) => self.items_of(machine, At::own(block), &ctx, value, false)?,
                None => (Vec::new(), true),
            };
            let changed = self.reconcile(machine, block, &ctx, items, listed)?;
            // A field that goes between unset and empty changes with no item to show for it.
            if !changed && unset != was.is_none() {
                self.changed(block, Vec::new())?;
            }
        }
        Ok(())
    }

    fn rerun_block(&self, machine: &Machine<'p>, id: Id) -> Result<()> {
        enum What {
            Leaf,
            If(Option<u32>, Option<Id>),
            For,
            Provide(usize),
            Seq,
        }
        let (spec, what) = {
            let live = self.live.borrow();
            let Some(block) = live.block(id) else {
                return Ok(());
            };
            let spec = Spec {
                module: block.module,
                declaration: block.declaration,
                node: block.node,
                site: block.site,
                within: block.within,
                body: block.body,
                ctx: block.ctx,
            };
            let what = match &block.kind {
                BlockKind::Leaf { .. } => What::Leaf,
                BlockKind::If { taken, body } => What::If(*taken, *body),
                BlockKind::For { .. } => What::For,
                BlockKind::Provide { comps, .. } => What::Provide(comps.len()),
                BlockKind::Seq { .. } => What::Seq,
            };
            (spec, what)
        };
        match what {
            What::Seq => Ok(()),
            What::Leaf => {
                if !self.take_mark(machine, CompRef { slot: id, index: 0 })? {
                    return Ok(());
                }
                let value = self.run_leaf(machine, id, &spec)?;
                let (values, listed) =
                    self.items_of(machine, At::own(id), &spec.ctx, value, true)?;
                self.reconcile(machine, id, &spec.ctx, values, listed)?;
                Ok(())
            }
            What::If(taken, body) => {
                if !self.take_mark(machine, CompRef { slot: id, index: 0 })? {
                    return Ok(());
                }
                let next = self.run_if(machine, id, &spec)?;
                if next == taken {
                    return Ok(());
                }
                let removed = body.map_or(0, |body| self.block_len(body));
                self.build_branch(machine, id, &spec, next)?;
                let mut insert = Vec::new();
                self.block_refs(id, &mut insert);
                let delta = (insert.len() as i64).saturating_sub(i64::from(removed));
                self.adjust(id, delta);
                if removed > 0 || !insert.is_empty() {
                    self.changed(
                        id,
                        vec![Change::Splice {
                            at: 0,
                            remove: removed,
                            insert,
                        }],
                    )?;
                }
                if let Some(body) = body {
                    self.drop_block(body, true);
                }
                Ok(())
            }
            What::For => {
                if !self.take_mark(machine, CompRef { slot: id, index: 0 })? {
                    return Ok(());
                }
                self.rerun_for(machine, id, &spec)
            }
            What::Provide(count) => {
                for index in 0..count {
                    if !self.take_mark(
                        machine,
                        CompRef {
                            slot: id,
                            index: (index as u32).saturating_add(1),
                        },
                    )? {
                        continue;
                    }
                    let entry = self.run_override(machine, id, &spec, index)?;
                    let held = match self.live.borrow().block(id).map(|block| &block.kind) {
                        Some(BlockKind::Provide { entries, .. }) => {
                            entries.get(index).and_then(|entry| entry.first()).cloned()
                        }
                        _ => None,
                    };
                    if let Some(held) = &held {
                        if self.same(machine, held, &entry)? {
                            continue;
                        }
                    }
                    if let Some(block) = self.live.borrow_mut().block_mut(id) {
                        if let BlockKind::Provide { entries, .. } = &mut block.kind {
                            if let Some(slot) = entries.get_mut(index) {
                                *slot = vec![entry.clone()];
                            }
                        }
                    }
                    // Only what is under the scope takes the entry: the readers of the values
                    // it sets, and the handlers and fragments made there, which capture it.
                    self.mark_entries(machine, At::own(id), held.as_slice(), &[entry], true);
                }
                Ok(())
            }
        }
    }

    /// Runs a for block again: its rows are matched with the new items by position, each kept
    /// row's item written to its cell, and the rows past the shorter of the two are dropped or
    /// built, with one splice at the end.
    fn rerun_for(&self, machine: &Machine<'p>, id: Id, spec: &Spec) -> Result<()> {
        let looped = self.run_for(machine, id, spec)?;
        let old: Vec<Id> = match self.live.borrow().block(id).map(|block| &block.kind) {
            Some(BlockKind::For { rows }) => rows.clone(),
            _ => return internal("A for block holds no rows."),
        };
        // Each new item's old row: the one of its key, or of its position in a loop with no key.
        // A loop with no key matches by position, which is read and not listed.
        let matched: Option<Vec<Option<usize>>> = looped.keys.as_ref().map(|keys| {
            let mut by_key: HashMap<String, usize> = HashMap::with_capacity(old.len());
            {
                let live = self.live.borrow();
                for (position, row) in old.iter().enumerate() {
                    if let Some(key) = live.row(*row).and_then(|row| row.key.as_ref()) {
                        let mut text = String::new();
                        signature(key, &mut text);
                        by_key.insert(text, position);
                    }
                }
            }
            keys.iter()
                .map(|key| {
                    let mut text = String::new();
                    signature(key, &mut text);
                    by_key.get(&text).copied()
                })
                .collect()
        });
        let from_of = |position: usize| match &matched {
            Some(matched) => matched.get(position).copied().flatten(),
            None => (position < old.len()).then_some(position),
        };
        // Kept rows take their item and index; new rows are built, in the new order.
        let mut keys = looped.keys.map(Vec::into_iter);
        let capacity = looped.items.capacity();
        let mut rows: Vec<Id> = Vec::with_capacity(capacity);
        let mut is_new: Vec<bool> = Vec::with_capacity(capacity);
        let mut stays = vec![false; old.len()];
        for (position, item) in looped.items.into_iter().enumerate() {
            let key = keys.as_mut().and_then(Iterator::next);
            let kept = from_of(position).and_then(|from| Some((from, *old.get(from)?)));
            match kept {
                Some((from, row)) => {
                    if let Some(stays) = stays.get_mut(from) {
                        *stays = true;
                    }
                    self.write(machine, CellRef::Item(row), item)?;
                    self.write(machine, CellRef::Index(row), Value::Int(position as i64))?;
                    if let Some(row) = self.live.borrow_mut().row_mut(row) {
                        row.key = key;
                    }
                    rows.push(row);
                    is_new.push(false);
                }
                None => {
                    rows.push(self.build_row(machine, id, spec, position, item, key)?);
                    is_new.push(true);
                }
            }
        }
        let lens: HashMap<Id, u32> = old
            .iter()
            .chain(rows.iter())
            .map(|row| (*row, self.row_len(*row)))
            .collect();
        let len_of = |row: &Id| lens.get(row).copied().unwrap_or(0);
        let mut changes: Vec<Change> = Vec::new();
        // Removes: one splice for each maximal run of adjacent rows whose keys are gone.
        let mut current: Vec<Id> = Vec::with_capacity(old.len());
        let mut dropped: Vec<Id> = Vec::new();
        let mut at: u32 = 0;
        let mut run: u32 = 0;
        let mut removed_any = false;
        for (row, stays) in old.iter().zip(stays.iter()) {
            if *stays {
                if removed_any && run > 0 {
                    changes.push(Change::Splice {
                        at,
                        remove: run,
                        insert: Vec::new(),
                    });
                }
                removed_any = false;
                run = 0;
                at = at.saturating_add(len_of(row));
                current.push(*row);
            } else {
                removed_any = true;
                run = run.saturating_add(len_of(row));
                dropped.push(*row);
            }
        }
        if removed_any && run > 0 {
            changes.push(Change::Splice {
                at,
                remove: run,
                insert: Vec::new(),
            });
        }
        // Moves: the kept rows outside the longest increasing run of old positions, in the new
        // order, each item to directly after the row before it.
        let kept: Vec<Id> = rows
            .iter()
            .zip(is_new.iter())
            .filter(|(_, new)| !**new)
            .map(|(row, _)| *row)
            .collect();
        let old_rank: HashMap<Id, usize> = current
            .iter()
            .enumerate()
            .map(|(rank, row)| (*row, rank))
            .collect();
        let ranks: Vec<usize> = kept
            .iter()
            .map(|row| old_rank.get(row).copied().unwrap_or(0))
            .collect();
        let staying = increasing(&ranks);
        for (place, row) in kept.iter().enumerate() {
            if staying.get(place).copied().unwrap_or(true) {
                continue;
            }
            let Some(now) = current.iter().position(|other| other == row) else {
                continue;
            };
            current.remove(now);
            let target = match place.checked_sub(1).and_then(|before| kept.get(before)) {
                Some(before) => current
                    .iter()
                    .position(|other| other == before)
                    .map_or(0, |found| found.saturating_add(1)),
                None => 0,
            };
            let from: u32 = current.iter().take(now).map(&len_of).sum();
            let to: u32 = current.iter().take(target).map(&len_of).sum();
            let count = len_of(row);
            current.insert(target.min(current.len()), *row);
            for item in 0..count {
                if to > from {
                    // The items still to move stand before the place: each lands at its end.
                    changes.push(Change::Move {
                        from,
                        to: to.saturating_add(count).saturating_sub(1),
                    });
                } else if to < from {
                    changes.push(Change::Move {
                        from: from.saturating_add(item),
                        to: to.saturating_add(item),
                    });
                }
            }
        }
        // Inserts: one splice for each maximal run of adjacent new rows.
        let mut at: u32 = 0;
        let mut insert: Vec<Sv> = Vec::new();
        let mut start: u32 = 0;
        for (row, new) in rows.iter().zip(is_new.iter()) {
            if *new {
                if insert.is_empty() {
                    start = at;
                }
                let body = self.live.borrow().row(*row).and_then(|row| row.body);
                if let Some(body) = body {
                    self.block_refs(body, &mut insert);
                }
            } else if !insert.is_empty() {
                changes.push(Change::Splice {
                    at: start,
                    remove: 0,
                    insert: std::mem::take(&mut insert),
                });
            }
            at = at.saturating_add(len_of(row));
        }
        if !insert.is_empty() {
            changes.push(Change::Splice {
                at: start,
                remove: 0,
                insert,
            });
        }
        let before: u32 = old.iter().map(&len_of).sum();
        let delta = i64::from(at).saturating_sub(i64::from(before));
        if let Some(block) = self.live.borrow_mut().block_mut(id) {
            if let BlockKind::For { rows: held } = &mut block.kind {
                *held = rows;
            }
            block.listed = looped.listed;
            block.len = at;
        }
        self.adjust(id, delta);
        if !changes.is_empty() {
            self.changed(id, changes)?;
        }
        for row in dropped {
            self.drop_row(row, true);
        }
        Ok(())
    }

    // ------------------------------------------------------------------------ reconciliation

    /// Whether a new item is a fragment of the template instance or component instance an old
    /// item placed: the same template of the same module, made in the same scope.
    /// The item's slot is compared at its outer position: level 0's fragment when it holds
    /// levels.
    fn kept_instance(&self, old: &Item, new: &Value, ns: u32) -> Option<At> {
        let id = match &old.placed {
            Placed::Instance(id) | Placed::Component(id) => *id,
            _ => return None,
        };
        let Value::Fragment(fragment) = new else {
            return None;
        };
        let at = self.live.borrow().outer(id);
        self.kept_made(at, fragment, ns).then_some(at)
    }

    /// Whether `fragment` is one of the template instance, component instance or level `id`
    /// was placed from: the same template of the same module, made in the same scope.
    pub(crate) fn kept_made(&self, id: At, fragment: &Fragment, ns: u32) -> bool {
        let live = self.live.borrow();
        let Some(made) = live.made_at(id) else {
            return false;
        };
        made.module == fragment.module
            && made.template == fragment.template
            && made.tnode == fragment.tnode
            && live.creator_at(id) == fragment.scope
            && made.through == fragment.through
            && made.ns == fragment.ns.unwrap_or(ns)
            && made.captures.len() == fragment.frame.iter().flatten().count()
            && made
                .captures
                .iter()
                .all(|(slot, _)| matches!(fragment.frame.get(*slot as usize), Some(Some(_))))
    }

    /// Writes what a kept instance's new fragment carries that differs: each capture to its
    /// cell, the stamps and the around.
    pub(crate) fn carry(&self, machine: &Machine<'p>, id: At, fragment: &Fragment) -> Result<()> {
        let slots: Vec<u32> = match self.live.borrow().made_at(id) {
            Some(made) => made.captures.iter().map(|(slot, _)| *slot).collect(),
            None => return Ok(()),
        };
        for (index, slot) in slots.iter().enumerate() {
            if let Some(Some(value)) = fragment.frame.get(*slot as usize) {
                let cell = self.live.borrow().capture_ref(id, index as u32);
                self.write(machine, cell, value.clone())?;
            }
        }
        let (stamps, around, environment) = match self.live.borrow().made_at(id) {
            Some(made) => (
                Value::seq(made.stamps.clone()),
                made.around.clone(),
                made.environment.clone(),
            ),
            None => return Ok(()),
        };
        let same_stamps = self.same(machine, &stamps, &Value::seq(fragment.stamps.clone()))?
            && self.same(machine, &environment, &fragment.environment)?;
        let same_around = self.same(machine, &around, &fragment.around)?;
        if same_stamps && same_around {
            return Ok(());
        }
        let (old_stamps, data) = match self.live.borrow_mut().made_at_mut(id) {
            Some(made) => {
                made.around = fragment.around.clone();
                made.environment = fragment.environment.clone();
                (
                    std::mem::replace(&mut made.stamps, fragment.stamps.clone()),
                    made.is_data,
                )
            }
            None => return Ok(()),
        };
        // Only what is under the instance takes these: the readers of the values the stamps
        // set, and with a new around the handlers and fragments made in the instance's content,
        // which capture it.
        if !same_stamps {
            if data {
                self.mark_watchers(id, true, None, false);
            } else {
                self.mark_entries(machine, id, &old_stamps, &fragment.stamps, false);
            }
        }
        if !same_around {
            self.mark_watchers(id, false, None, true);
            if !id.is_level() {
                self.carry_around(machine, id.id, &fragment.around)?;
            }
        }
        Ok(())
    }

    /// Carries a template instance's new around to the components its template uses. Such a
    /// component is no computation's item: it was placed from a fragment the instance made of
    /// its own around when it was built, so nothing else brings it the new one, and its prop
    /// computations capture what the component holds (RF64).
    fn carry_around(&self, machine: &Machine<'p>, id: Id, around: &Value) -> Result<()> {
        let uses: Vec<(Id, usize, Id, Arc<Fragment>)> = {
            let live = self.live.borrow();
            let Some(instance) = live.instance(id) else {
                return Ok(());
            };
            let Stream::Template(info) = &*instance.stream else {
                return Ok(());
            };
            let mut uses = Vec::new();
            for (hole, block) in info.holes.iter().zip(&instance.holes) {
                if !matches!(hole.src, Src::Component { .. }) {
                    continue;
                }
                let Some(BlockKind::Leaf { items }) = live.block(*block).map(|block| &block.kind)
                else {
                    continue;
                };
                for (index, item) in items.iter().enumerate() {
                    if let (Value::Fragment(fragment), Placed::Component(component)) =
                        (&item.value, &item.placed)
                    {
                        uses.push((*block, index, *component, Arc::clone(fragment)));
                    }
                }
            }
            uses
        };
        for (block, index, component, fragment) in uses {
            let mut fragment = (*fragment).clone();
            fragment.around = around.clone();
            let fragment = Arc::new(fragment);
            let outer = self.live.borrow().outer(component);
            self.carry(machine, outer, &fragment)?;
            let mut live = self.live.borrow_mut();
            if let Some(BlockKind::Leaf { items }) =
                live.block_mut(block).map(|block| &mut block.kind)
            {
                if let Some(item) = items.get_mut(index) {
                    item.value = Value::Fragment(fragment);
                }
            }
        }
        Ok(())
    }

    /// Matches a leaf's new items with its old ones by position, and writes what changed: one
    /// `LIST_SET` for each position whose item is replaced, then one splice at the end when the
    /// length changes. Returns whether anything changed.
    pub(crate) fn reconcile(
        &self,
        machine: &Machine<'p>,
        id: Id,
        ctx: &Ctx,
        values: Vec<Value>,
        listed: bool,
    ) -> Result<bool> {
        let (old, was_listed, old_len) = {
            let mut live = self.live.borrow_mut();
            let Some(block) = live.block_mut(id) else {
                return internal("A leaf of the live tree is gone.");
            };
            let listed = block.listed;
            let len = block.len;
            match &mut block.kind {
                BlockKind::Leaf { items } => (std::mem::take(items), listed, len),
                _ => return internal("A leaf holds no items."),
            }
        };
        // In a value hole, the items that end the old and the new content alike stay as they
        // are, so an item put in or taken out before them is one splice. Only values that hold
        // no node are matched this way: a node's place among its leaf's items is its identity.
        let (mut old, mut values) = (old, values);
        let mut tail: Vec<Item> = Vec::new();
        if matches!(self.sink_of(id)?, Sink::Value { .. }) {
            while let (Some(was), Some(value)) = (old.last(), values.last()) {
                if !matches!(was.placed, Placed::Inline(_))
                    || !self.same(machine, &was.value, value)?
                {
                    break;
                }
                tail.extend(old.pop());
                values.pop();
            }
            tail.reverse();
        }
        let mut old = old.into_iter();
        let mut items: Vec<Item> = Vec::with_capacity(values.len().saturating_add(tail.len()));
        let mut changes = Vec::new();
        let mut dropped = Vec::new();
        let mut offset: u32 = 0;
        let mut values = values.into_iter();
        loop {
            let Some(was) = old.next() else {
                break;
            };
            let Some(value) = values.next() else {
                old = vec![was]
                    .into_iter()
                    .chain(old)
                    .collect::<Vec<_>>()
                    .into_iter();
                break;
            };
            if let Some(kept) = self.kept_instance(&was, &value, ctx.ns) {
                if let Value::Fragment(fragment) = &value {
                    self.carry(machine, kept, fragment)?;
                }
                offset = offset.saturating_add(self.placed_len(&was.placed));
                items.push(Item {
                    value,
                    placed: was.placed,
                });
                continue;
            }
            if self.same(machine, &was.value, &value)? {
                offset = offset.saturating_add(self.placed_len(&was.placed));
                items.push(was);
                continue;
            }
            // A changed leaf counts each item it places as it places it, and the items it
            // replaces as they are dropped, after.
            self.items_alive(1)?;
            let placed = self.place_item(machine, id, items.len(), &value, ctx.hint, ctx.ns)?;
            let (removed, added) = (self.placed_len(&was.placed), self.placed_len(&placed));
            // The items the placement is in the stream, flattened: a component whose body is a
            // listed block of one item is that one item here, not a list of it (review RF68).
            let mut insert = Vec::new();
            self.refs_into(&placed, &mut insert);
            if removed == 1 && insert.len() == 1 {
                changes.push(Change::Set {
                    at: offset,
                    value: insert.pop().unwrap_or(Sv::Empty),
                });
            } else {
                changes.push(Change::Splice {
                    at: offset,
                    remove: removed,
                    insert,
                });
            }
            offset = offset.saturating_add(added);
            dropped.push(was.placed);
            items.push(Item { value, placed });
        }
        let mut removed: u32 = 0;
        for was in old {
            removed = removed.saturating_add(self.placed_len(&was.placed));
            dropped.push(was.placed);
        }
        let mut insert = Vec::new();
        for value in values {
            self.items_alive(1)?;
            let placed = self.place_item(machine, id, items.len(), &value, ctx.hint, ctx.ns)?;
            self.refs_into(&placed, &mut insert);
            items.push(Item { value, placed });
        }
        let at = offset;
        offset = offset.saturating_add(insert.len() as u32);
        if removed > 0 || !insert.is_empty() {
            changes.push(Change::Splice {
                at,
                remove: removed,
                insert,
            });
        }
        offset = offset.saturating_add(tail.len() as u32);
        items.extend(tail);
        if let Some(block) = self.live.borrow_mut().block_mut(id) {
            block.kind = BlockKind::Leaf { items };
            block.len = offset;
            block.listed = listed;
        }
        self.adjust(id, i64::from(offset).saturating_sub(i64::from(old_len)));
        let changed = !changes.is_empty();
        if changed || was_listed != listed {
            self.changed(id, changes)?;
        }
        self.items_gone(dropped.len() as u64);
        for placed in &dropped {
            self.drop_placed(placed, true);
        }
        Ok(changed)
    }

    /// Adds `delta` to the length of every block the content of block `id` is part of.
    fn adjust(&self, id: Id, delta: i64) {
        if delta == 0 {
            return;
        }
        let mut live = self.live.borrow_mut();
        let mut at = live.get(id).and_then(|slot| slot.parent);
        while let Some(next) = at {
            let Some(slot) = live.get(next) else {
                break;
            };
            let parent = slot.parent;
            match &slot.kind {
                Kind::Block(_) => {
                    if let Some(block) = live.block_mut(next) {
                        block.len = i64::from(block.len).saturating_add(delta).max(0) as u32;
                    }
                }
                Kind::Row(_) | Kind::Component(_) | Kind::Reserved => {}
                Kind::Instance(_) | Kind::Root(_) | Kind::Realized(_) => break,
            }
            at = parent;
        }
    }

    /// Where the content of block `id` is in the stream.
    fn sink_of(&self, id: Id) -> Result<Sink> {
        let live = self.live.borrow();
        let mut offset: u32 = 0;
        let mut at = id;
        loop {
            let Some(parent) = live.get(at).and_then(|slot| slot.parent) else {
                return Ok(Sink::Root);
            };
            let Some(slot) = live.get(parent) else {
                return internal("A slot's parent is gone.");
            };
            match &slot.kind {
                Kind::Root(_) => return Ok(Sink::Root),
                Kind::Realized(_) => return Ok(Sink::Item(parent)),
                Kind::Component(_) | Kind::Reserved => {}
                Kind::Row(_) => {
                    // The rows before this one in its for block.
                    let Some(above) = slot.parent else {
                        return internal("A row has no for block.");
                    };
                    if let Some(BlockKind::For { rows }) =
                        live.block(above).map(|block| &block.kind)
                    {
                        for row in rows {
                            if *row == parent {
                                break;
                            }
                            offset = offset.saturating_add(
                                live.row(*row)
                                    .and_then(|row| row.body)
                                    .map_or(0, |body| live.len_of(body)),
                            );
                        }
                    }
                    at = above;
                    continue;
                }
                Kind::Block(block) => match &block.kind {
                    BlockKind::If { .. } | BlockKind::Provide { .. } | BlockKind::For { .. } => {}
                    BlockKind::Seq { elements } => {
                        for element in elements {
                            if *element == at {
                                break;
                            }
                            offset = offset
                                .saturating_add(live.block(*element).map_or(0, |block| block.len));
                        }
                    }
                    BlockKind::Leaf { items } => {
                        let mut found = false;
                        for item in items {
                            let top = matches!(&item.placed,
                                Placed::Instance(found) | Placed::Component(found) if *found == at);
                            if top {
                                found = true;
                                break;
                            }
                            let mut inside = Vec::new();
                            placed_slots(&item.placed, &mut inside);
                            if inside.contains(&at) {
                                // Inside data only a component's body lies in the list of
                                // something else, and its one item is a fixed construction,
                                // which a flush keeps: nothing under data changes in place.
                                return internal(
                                    "The content of a component held by data changed.",
                                );
                            }
                            offset = offset.saturating_add(match &item.placed {
                                // A slot with levels holds level 0's body content itself.
                                Placed::Component(component)
                                    if !live.levels(*component).is_empty() =>
                                {
                                    live.len_of(*component)
                                }
                                Placed::Component(component) => live
                                    .component(*component)
                                    .and_then(|component| component.body)
                                    .map_or(0, |body| live.len_of(body)),
                                _ => 1,
                            });
                        }
                        if !found {
                            return internal("A leaf does not hold the item placed under it.");
                        }
                    }
                },
                Kind::Instance(instance) => {
                    let Stream::Template(info) = &*instance.stream else {
                        return internal("A template instance has no stream template.");
                    };
                    let Some(hole) = instance.holes.iter().position(|block| *block == at) else {
                        return internal("A template instance does not hold its hole's block.");
                    };
                    let (Some(shape), Some(found)) =
                        (info.holes.get(hole), info.template.holes.get(hole))
                    else {
                        return internal("A stream template has no such hole.");
                    };
                    let Some((entries, position)) = &shape.layout else {
                        return Ok(Sink::Value {
                            instance: parent,
                            hole,
                            offset,
                        });
                    };
                    for entry in entries.iter().take(*position) {
                        offset = offset.saturating_add(match entry {
                            Entry::One => 1,
                            Entry::Hole(other) => live.hole_len(instance, *other as usize),
                        });
                    }
                    let Some(Some(node)) = info.offsets.get(found.tnode as usize) else {
                        return internal("A hole's node has no id.");
                    };
                    return Ok(Sink::List {
                        node: instance.base.saturating_add(*node),
                        field: found.field,
                        offset,
                    });
                }
            }
            at = parent;
        }
    }

    /// Counts the string occurrences of a value a live node now holds, or with `held` false
    /// one it holds no more. Each count is journaled, so a failure takes it back.
    pub(crate) fn count_strings(&self, value: &Sv, held: bool) {
        let mut tables = self.journaled.borrow_mut();
        each_string(value, &mut |text| {
            if held {
                tables.hold_string(text);
            } else {
                tables.release_string(text);
            }
        });
    }

    /// Notes that the call changed field `field` of node `node`.
    fn touch(&self, node: u32, field: u32) {
        if self.touched.borrow_mut().insert((node, field)) {
            self.touched_log.borrow_mut().push((node, field));
        }
    }

    /// Writes the ops for changes to the content of block `id`, whose tree already holds the new
    /// content. A value hole and the root are written whole, even with no change to an item.
    pub(crate) fn changed(&self, id: Id, changes: Vec<Change>) -> Result<()> {
        match self.sink_of(id)? {
            Sink::Root => {
                let child = self.live.borrow().root().and_then(|root| root.child);
                if let Some(child) = child {
                    let value = self.root_value(child);
                    self.ops.borrow_mut().push(SOp::Root(value));
                }
            }
            // An item's content is written whole, once, after the flush has visited it.
            Sink::Item(item) => {
                if let Some(realized) = self.live.borrow_mut().realized_mut(item) {
                    realized.dirty = true;
                }
            }
            Sink::Value {
                instance,
                hole,
                offset,
            } => {
                let found = {
                    let live = self.live.borrow();
                    live.instance(instance).map(|found| {
                        (
                            Arc::clone(&found.stream),
                            found.base,
                            found
                                .holes
                                .get(hole)
                                .and_then(|block| live.block(*block))
                                .map_or(0, |block| i64::from(block.len)),
                        )
                    })
                };
                let Some((stream, base, len)) = found else {
                    return Ok(());
                };
                let Stream::Template(info) = &*stream else {
                    return Ok(());
                };
                let Some(shape) = info.template.holes.get(hole) else {
                    return Ok(());
                };
                let Some(Some(node)) = info.offsets.get(shape.tnode as usize) else {
                    return internal("A hole's node has no id.");
                };
                let node = base.saturating_add(*node);
                self.touch(node, shape.field);
                // A value of two or more items is a list in the stream. While it stays one,
                // the changes are written as list ops, so a long list is not sent again.
                let was = changes.iter().fold(len, |len, change| match change {
                    Change::Splice { remove, insert, .. } => len
                        .saturating_sub(insert.len() as i64)
                        .saturating_add(i64::from(*remove)),
                    Change::Set { .. } | Change::Move { .. } => len,
                });
                if !changes.is_empty() && len >= 2 && was >= 2 {
                    self.list_ops(node, shape.field, offset, changes);
                } else {
                    let value = self.hole_value(instance, info, hole);
                    self.ops.borrow_mut().push(SOp::Set {
                        node,
                        field: shape.field,
                        value,
                    });
                }
            }
            Sink::List {
                node,
                field,
                offset,
            } => {
                self.touch(node, field);
                self.list_ops(node, field, offset, changes);
            }
        }
        Ok(())
    }

    /// Writes the op for a change of a value entry: the hole's field whole for a value hole,
    /// and the change as list ops at `offset` for an items hole, as the sink of the block the
    /// entry stands for wrote it.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn write_field(
        &self,
        node: u32,
        field: u32,
        offset: u32,
        change: Option<Change>,
        layout: bool,
        instance: Id,
        info: &StreamInfo,
        hole: usize,
    ) {
        self.touch(node, field);
        if layout {
            self.list_ops(node, field, offset, change.into_iter().collect());
        } else {
            let value = self.hole_value(instance, info, hole);
            self.ops.borrow_mut().push(SOp::Set { node, field, value });
        }
    }

    /// Writes changes to the items of a list field as list ops.
    fn list_ops(&self, node: u32, field: u32, offset: u32, changes: Vec<Change>) {
        let mut ops = self.ops.borrow_mut();
        for change in changes {
            ops.push(match change {
                Change::Set { at, value } => SOp::ListSet {
                    node,
                    field,
                    position: offset.saturating_add(at),
                    value,
                },
                Change::Splice { at, remove, insert } => SOp::ListSplice {
                    node,
                    field,
                    position: offset.saturating_add(at),
                    remove,
                    values: insert,
                },
                Change::Move { from, to } => SOp::ListMove {
                    node,
                    field,
                    from: offset.saturating_add(from),
                    to: offset.saturating_add(to),
                },
            });
        }
    }

    // -------------------------------------------------------------------------------- dropping

    pub(crate) fn forget(&self, at: CompRef, comp: &Comp) {
        if !comp.inputs.is_empty() {
            self.links
                .borrow_mut()
                .push((at, Arc::clone(&comp.inputs), Arc::from(Vec::new())));
        }
        // A computation that is dropped takes its mark with it.
        self.clear_mark(at);
        self.live.borrow_mut().forget(at, comp);
    }

    fn free(&self, node: u32, run: u32, nodes: u64, top: bool) {
        if top {
            self.frees.borrow_mut().push(node);
        }
        if run > 0 {
            self.released.borrow_mut().push((node, run));
        }
        let mut live = self.live.borrow_mut();
        live.live_nodes = live.live_nodes.saturating_sub(nodes);
    }

    /// Lets go of an inline value a live node no longer holds: its strings are counted out and
    /// its handlers' tokens retired.
    pub(crate) fn release(&self, value: &Sv) {
        self.count_strings(value, false);
        fn handlers(value: &Sv, out: &mut Vec<u32>) {
            match value {
                Sv::Handler { handle, .. } => out.push(*handle),
                Sv::List(items) => items.iter().for_each(|item| handlers(item, out)),
                Sv::Record(_, fields) => fields.iter().for_each(|(_, value)| handlers(value, out)),
                Sv::Open(entries) => entries.iter().for_each(|(_, value)| handlers(value, out)),
                _ => {}
            }
        }
        let mut handles = Vec::new();
        handlers(value, &mut handles);
        if handles.is_empty() {
            return;
        }
        let mut tables = self.journaled.borrow_mut();
        for handle in handles {
            tables.release(handle);
        }
    }

    /// Drops what was placed for an item: its instances, component instances and their state,
    /// their computations and records, the tokens of its handlers and its nodes. `top` is
    /// whether the item is detached itself, and not held by a node that is.
    pub(crate) fn drop_placed(&self, placed: &Placed, top: bool) {
        match placed {
            Placed::Inline(value) => self.release(value),
            Placed::Data {
                node,
                fields,
                named,
                ..
            } => {
                self.free(*node, 1, 1, top);
                for (_, placed) in fields {
                    self.drop_placed(placed, false);
                }
                for (name, placed) in named {
                    self.count_strings(&Sv::Str(Arc::clone(name)), false);
                    self.drop_placed(placed, false);
                }
            }
            Placed::List(items) => {
                for item in items {
                    self.drop_placed(item, top);
                }
            }
            Placed::Instance(id) | Placed::Component(id) => self.drop_slot(*id, top),
        }
    }

    /// Forgets the computation of a slot held directly, numbered `index`, and the one live item
    /// it counts as.
    fn forget_held(&self, id: Id, index: usize, comp: &Comp) {
        self.forget(
            CompRef {
                slot: id,
                index: index as u32,
            },
            comp,
        );
        self.items_gone(1);
    }

    pub(crate) fn drop_block(&self, id: Id, top: bool) {
        self.drop_slot(id, top);
    }

    pub(crate) fn drop_row(&self, id: Id, top: bool) {
        self.drop_slot(id, top);
    }

    fn drop_slot(&self, id: Id, top: bool) {
        let slot: Option<Slot> = self.free_slot(id);
        let Some(slot) = slot else {
            return;
        };
        // Its levels first, outermost first, as their placement slots were dropped.
        for level in &slot.levels {
            let first = LEVEL.saturating_add(level.comps);
            let component = &level.component;
            if let Some(held) = &component.held {
                let index = first.saturating_add(component.plain.len() as u32);
                self.forget_held(id, index as usize, &held.comp);
            }
            for (index, plain) in component.plain.iter().enumerate() {
                self.forget(
                    CompRef {
                        slot: id,
                        index: first.saturating_add(index as u32),
                    },
                    &plain.comp,
                );
            }
        }
        match slot.kind {
            Kind::Root(_) | Kind::Reserved => {}
            Kind::Realized(realized) => self.drop_realized(id, Arc::unwrap_or_clone(realized)),
            Kind::Row(row) => {
                self.items_gone(1);
                if let Some(body) = row.body {
                    self.drop_slot(body, top);
                }
            }
            Kind::Component(component) => {
                if let Some(held) = &component.held {
                    self.forget_held(id, component.plain.len(), &held.comp);
                }
                for (index, plain) in component.plain.iter().enumerate() {
                    self.forget(
                        CompRef {
                            slot: id,
                            index: index as u32,
                        },
                        &plain.comp,
                    );
                }
                if let Some(body) = component.body {
                    self.drop_slot(body, top);
                }
            }
            Kind::Instance(instance) => {
                let plain = instance.plain.len();
                if let Some(held) = &instance.held {
                    self.forget_held(id, plain.saturating_add(instance.entries.len()), &held.comp);
                }
                for (index, plain) in instance.plain.iter().enumerate() {
                    self.forget(
                        CompRef {
                            slot: id,
                            index: index as u32,
                        },
                        &plain.comp,
                    );
                }
                if let Stream::Template(info) = &*instance.stream {
                    if instance.base != nx_ir::NONE {
                        self.live
                            .borrow_mut()
                            .own(instance.base, info.addressable, None);
                        self.free(
                            instance.base,
                            info.addressable,
                            info.template.tnodes.len() as u64,
                            top,
                        );
                    }
                }
                for (hole, block) in instance.holes.iter().enumerate() {
                    if *block != ENTRY {
                        self.drop_slot(*block, false);
                        continue;
                    }
                    let Some(entry) = instance
                        .entries
                        .iter()
                        .position(|entry| entry.hole as usize == hole)
                    else {
                        continue;
                    };
                    if let Some(found) = instance.entries.get(entry) {
                        self.forget(
                            CompRef {
                                slot: id,
                                index: plain.saturating_add(entry) as u32,
                            },
                            &found.comp,
                        );
                        if let Some(placed) = &found.placed {
                            self.items_gone(1);
                            self.release(placed);
                        }
                    }
                }
                // The items of its elements are released with it, before its nodes are freed.
                for (_, item) in instance.realized.iter() {
                    self.drop_slot(*item, true);
                }
            }
            Kind::Block(block) => {
                self.forget(CompRef { slot: id, index: 0 }, &block.comp);
                match &block.kind {
                    BlockKind::Leaf { items } => {
                        self.items_gone(items.len() as u64);
                        for item in items {
                            self.drop_placed(&item.placed, top);
                        }
                    }
                    BlockKind::If { body, .. } => {
                        if let Some(body) = body {
                            self.drop_slot(*body, top);
                        }
                    }
                    BlockKind::Provide { comps, body, .. } => {
                        for (index, comp) in comps.iter().enumerate() {
                            self.forget(
                                CompRef {
                                    slot: id,
                                    index: (index as u32).saturating_add(1),
                                },
                                comp,
                            );
                        }
                        if let Some(body) = body {
                            self.drop_slot(*body, top);
                        }
                    }
                    BlockKind::For { rows } => {
                        for row in rows {
                            self.drop_slot(*row, top);
                        }
                    }
                    BlockKind::Seq { elements } => {
                        for element in elements {
                            self.drop_slot(*element, top);
                        }
                    }
                }
            }
        }
    }
}

impl<'p> Engine<'p> {
    /// Places an item of a leaf, and counts the strings its values hold.
    pub(crate) fn place_item(
        &self,
        machine: &Machine<'p>,
        owner: Id,
        index: usize,
        value: &Value,
        hint: nx_value_stream::schema::Declared,
        ns: u32,
    ) -> Result<Placed> {
        self.placing.borrow_mut().push(super::identity::Placing {
            leaf: owner,
            index: index as u32,
            value: value.clone(),
            next: 0,
        });
        let placed = self.place(machine, owner, value, hint, ns);
        self.placing.borrow_mut().pop();
        let placed = placed?;
        self.hold_placed(&placed);
        Ok(placed)
    }

    /// Numbers an instance just made among the instances the item being placed under `owner`
    /// has placed.
    pub(crate) fn number(&self, id: Id, owner: Id) {
        let mut placing = self.placing.borrow_mut();
        let Some(entry) = placing.last_mut().filter(|entry| entry.leaf == owner) else {
            return;
        };
        let ordinal = entry.next;
        entry.next = ordinal.saturating_add(1);
        if let Some(slot) = self.live.borrow_mut().get_mut(id) {
            slot.ordinal = ordinal;
        }
    }

    /// Counts every string occurrence in the values of an item a live node now holds.
    pub(crate) fn hold_placed(&self, placed: &Placed) {
        match placed {
            Placed::Inline(value) => self.count_strings(value, true),
            Placed::Data { fields, named, .. } => {
                for (_, placed) in fields {
                    self.hold_placed(placed);
                }
                for (name, placed) in named {
                    self.count_strings(&Sv::Str(Arc::clone(name)), true);
                    self.hold_placed(placed);
                }
            }
            Placed::List(items) => items.iter().for_each(|item| self.hold_placed(item)),
            Placed::Instance(_) | Placed::Component(_) => {}
        }
    }

    /// Writes again the ops that make what was placed for an item, with new node ids, and
    /// returns what is placed now. A reset does this, which gave up every id of the session:
    /// nothing is freed and every string is counted again.
    pub(crate) fn again_placed(&self, placed: &Placed) -> Result<Placed> {
        Ok(match placed {
            Placed::Inline(value) => {
                self.count_strings(value, true);
                Placed::Inline(value.clone())
            }
            Placed::List(items) => Placed::List(
                items
                    .iter()
                    .map(|item| self.again_placed(item))
                    .collect::<Result<_>>()?,
            ),
            Placed::Data {
                ty, fields, named, ..
            } => {
                let fields = fields
                    .iter()
                    .map(|(index, placed)| Ok((*index, self.again_placed(placed)?)))
                    .collect::<Result<Vec<_>>>()?;
                let named = named
                    .iter()
                    .map(|(name, placed)| {
                        self.count_strings(&Sv::Str(Arc::clone(name)), true);
                        Ok((Arc::clone(name), self.again_placed(placed)?))
                    })
                    .collect::<Result<Vec<_>>>()?;
                self.create(*ty, fields, named)?
            }
            Placed::Instance(id) => {
                self.again_instance(*id)?;
                Placed::Instance(*id)
            }
            Placed::Component(id) => {
                self.again_block(*id)?;
                Placed::Component(*id)
            }
        })
    }

    /// Writes again the ops that make the content of a block.
    pub(crate) fn again_block(&self, id: Id) -> Result<()> {
        enum Next {
            Items(Vec<Placed>),
            Blocks(Vec<Id>),
        }
        let next = {
            let live = self.live.borrow();
            let Some(slot) = live.get(id) else {
                return Ok(());
            };
            let block = match &slot.kind {
                Kind::Block(block) => block,
                // A construction held directly at the position: a template instance, or a
                // component's body.
                Kind::Instance(_) => {
                    drop(live);
                    return self.again_instance(id);
                }
                Kind::Component(component) => {
                    let body = component.body;
                    drop(live);
                    return match body {
                        Some(body) => self.again_block(body),
                        None => Ok(()),
                    };
                }
                _ => return Ok(()),
            };
            match &block.kind {
                BlockKind::Leaf { items } => {
                    Next::Items(items.iter().map(|item| item.placed.clone()).collect())
                }
                BlockKind::If { body, .. } | BlockKind::Provide { body, .. } => {
                    Next::Blocks(body.iter().copied().collect())
                }
                BlockKind::Seq { elements } => Next::Blocks(elements.clone()),
                BlockKind::For { rows } => Next::Blocks(
                    rows.iter()
                        .filter_map(|row| live.row(*row).and_then(|row| row.body))
                        .collect(),
                ),
            }
        };
        match next {
            Next::Blocks(blocks) => {
                for block in blocks {
                    self.again_block(block)?;
                }
            }
            Next::Items(items) => {
                let mut placed = Vec::with_capacity(items.len());
                for item in &items {
                    placed.push(self.again_placed(item)?);
                }
                if let Some(block) = self.live.borrow_mut().block_mut(id) {
                    if let BlockKind::Leaf { items } = &mut block.kind {
                        for (item, placed) in items.iter_mut().zip(placed) {
                            item.placed = placed;
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn again_instance(&self, id: Id) -> Result<()> {
        let found = {
            let live = self.live.borrow();
            live.instance(id).map(|instance| {
                (
                    Arc::clone(&instance.stream),
                    instance.key,
                    instance.holes.clone(),
                )
            })
        };
        let Some((stream, key, holes)) = found else {
            return internal("A template instance of the live tree is gone.");
        };
        let Stream::Template(info) = &*stream else {
            return internal("A template instance has no stream template.");
        };
        for (hole, block) in holes.into_iter().enumerate() {
            if block != ENTRY {
                self.again_block(block)?;
                continue;
            }
            // A value entry's item holds no node: its strings are counted again.
            let placed = self.live.borrow().instance(id).and_then(|instance| {
                let entry = instance.entry_of(hole)?;
                instance.entries.get(entry)?.placed.clone()
            });
            if let Some(placed) = placed {
                self.count_strings(&placed, true);
            }
        }
        self.emit_instance(id, key, &stream, info)
    }
}

impl<'p> Engine<'p> {
    /// Writes new root arguments to the root's cells: a function's parameters, bound as a
    /// host's call binds them, or a component's props. Returns whether a cell changed.
    pub(crate) fn set_arguments(
        &self,
        machine: &Machine<'p>,
        root: &str,
        arguments: &std::collections::BTreeMap<String, nx_value::NxValue>,
    ) -> Result<bool> {
        let entry = &self.program.entry;
        let mut changed = false;
        if let Some((index, _)) = entry.entrypoint(&entry.function_entrypoints, root) {
            let cells = self.arguments(machine, index, arguments)?;
            let held: Vec<u32> = match self.live.borrow().root() {
                Some(root) => root.args.iter().map(|(slot, _)| *slot).collect(),
                None => Vec::new(),
            };
            if held != cells.iter().map(|(slot, _)| *slot).collect::<Vec<u32>>() {
                return internal("The root's parameters do not bind the slots they did.");
            }
            for (position, (_, cell)) in cells.into_iter().enumerate() {
                changed |= self.write(machine, CellRef::Arg(position as u32), cell.value)?;
            }
            return Ok(changed);
        }
        let (index, _, component) = machine.component(root)?;
        let normalized = machine.normalize_props(index, root, component, arguments, None)?;
        let Some(child) = self.live.borrow().root().and_then(|root| root.child) else {
            return internal("The root has no content.");
        };
        for slot in 0..component.props.len() {
            let value = normalized
                .frame
                .get(slot)
                .cloned()
                .flatten()
                .unwrap_or_else(Value::empty);
            changed |= self.write(machine, CellRef::Prop(child, slot as u32), value)?;
        }
        Ok(changed)
    }

    /// Writes the ops that build the live tree's output again from nothing: every node, type,
    /// template, string and token takes a new id from `0`. Component instances and their state
    /// are kept.
    pub(crate) fn reset(&self) -> Result<()> {
        // A reset releases every realized item: the reset batch holds no item op.
        self.drop_items();
        self.ops.borrow_mut().clear();
        self.frees.borrow_mut().clear();
        self.released.borrow_mut().clear();
        self.orphans.borrow_mut().clear();
        {
            let mut live = self.live.borrow_mut();
            live.runs_mut().clear();
            live.live_nodes = 0;
            live.sequence = 0;
        }
        self.journaled.borrow_mut().reset();
        let child = self.live.borrow().root().and_then(|root| root.child);
        let Some(child) = child else {
            return internal("The root has no content.");
        };
        let body = {
            let live = self.live.borrow();
            match live.get(child).map(|slot| &slot.kind) {
                Some(Kind::Component(component)) => component.body,
                _ => Some(child),
            }
        };
        if let Some(body) = body {
            self.again_block(body)?;
        }
        let value = self.root_value(child);
        self.ops.borrow_mut().push(SOp::Root(value));
        Ok(())
    }
}

/// The template instances and component instances placed for an item, at any depth of its data.
pub(crate) fn placed_slots(placed: &Placed, out: &mut Vec<Id>) {
    match placed {
        Placed::Inline(_) => {}
        Placed::Instance(id) | Placed::Component(id) => out.push(*id),
        Placed::List(items) => items.iter().for_each(|item| placed_slots(item, out)),
        Placed::Data { fields, named, .. } => {
            fields
                .iter()
                .for_each(|(_, placed)| placed_slots(placed, out));
            named
                .iter()
                .for_each(|(_, placed)| placed_slots(placed, out));
        }
    }
}

/// Which of the kept rows of a for block stay where they are: the longest strictly increasing
/// subsequence of `ranks`, each row's position among the kept rows in their old order, found by
/// scanning from the left, keeping for each length the subsequence whose last value is smallest,
/// and read back from the longest one's last element through each element's predecessor.
fn increasing(ranks: &[usize]) -> Vec<bool> {
    // For each length, the index of the last element of the best subsequence of that length.
    let mut tails: Vec<usize> = Vec::new();
    let mut before: Vec<Option<usize>> = Vec::with_capacity(ranks.len());
    for (index, rank) in ranks.iter().enumerate() {
        let length = tails.partition_point(|tail| ranks.get(*tail).is_some_and(|held| held < rank));
        before.push(
            length
                .checked_sub(1)
                .and_then(|shorter| tails.get(shorter).copied()),
        );
        match tails.get_mut(length) {
            Some(tail) => *tail = index,
            None => tails.push(index),
        }
    }
    let mut stays = vec![false; ranks.len()];
    let mut next = tails.last().copied();
    while let Some(index) = next {
        if let Some(stays) = stays.get_mut(index) {
            *stays = true;
        }
        next = before.get(index).copied().flatten();
    }
    stays
}
