//! The live tree: the arena of template instances, component instances, blocks and rows a session
//! holds between calls, with their cells and the records of their computations.
//!
//! <para>Everything here is plain data, addressed by index and never by pointer, so a session is
//! `Send` and a call that fails restores the tree by putting back the one it started from. Each
//! slot is shared until a call first writes it, so that copy costs one pointer per slot and a call
//! pays for the slots it changes.</para>
//!
//! <para>The slots, their generations, the node owners and the realized items are in shared pages
//! of 256 entries, so a call copies one pointer for each page and then the pages it writes. The
//! id tables are not here: the session owns them and journals their writes
//! ([`tables`](super::tables)), so no call copies one. What a call still copies whole is the slot
//! free list and the free item ids on their first write, the node id runs, and the kept-results
//! store when the call keeps results; `specs/future.md` records them.</para>

use super::encode::{SOp, Sv};
use super::engine::{Key, Stream};
use super::meter::Site;
use crate::environment::EnvKey;
use crate::kept::Input;
use crate::value::{FunctionRef, Handler, ScopeRef, Value};
use nx_value_stream::schema::Declared;
use nx_value_stream::{NodeRuns, TypeKey};
use std::collections::BTreeSet;
use std::sync::Arc;

/// The index of a slot of the arena.
pub(crate) type Id = u32;

/// The level of a reference that names a slot's own part, and not one of its levels.
pub(crate) const OWN: u16 = u16::MAX;

/// The first computation index of a slot's levels: the own part's computations keep the indices
/// from 0 they have in a slot with no levels (D10, *References to a level*).
pub(crate) const LEVEL: u32 = 0x8_0000;

/// A place of the tree that holds computations, cells and watchers: a slot's own part, or one of
/// the levels a slot holds (a folded stateless placement), by its index from the outermost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct At {
    pub id: Id,
    pub level: u16,
}

impl At {
    /// The own part of slot `id`.
    pub(crate) fn own(id: Id) -> At {
        At { id, level: OWN }
    }

    /// Level `level` of slot `id`.
    pub(crate) fn level(id: Id, level: usize) -> At {
        At {
            id,
            level: u16::try_from(level).unwrap_or(OWN - 1),
        }
    }

    pub(crate) fn is_level(self) -> bool {
        self.level != OWN
    }
}

/// One computation: a slot and which of its computations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct CompRef {
    pub slot: Id,
    pub index: u32,
}

/// One cell: the slot that holds it and which of its cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum CellRef {
    /// A root function's argument, by its position among the cells of the root.
    Arg(u32),
    /// A component instance's prop, by its index in the declaration's props.
    Prop(Id, u32),
    /// A component instance's state field, by its index in the declaration's state.
    State(Id, u32),
    /// A capture of a template instance or of a component instance's fragment, by its position
    /// among the captures.
    Capture(Id, u32),
    /// A capture or a prop entry of a level of the slot, numbered through the slot's levels,
    /// outermost first: each level's captures, then its props.
    Level(Id, u32),
    /// A row's item and its index.
    Item(Id),
    Index(Id),
    /// A parameter of a realized item's function, by its position among the item's cells.
    Param(Id, u32),
}

/// A value and the computations whose records hold a read of it.
#[derive(Debug, Clone)]
pub(crate) struct Cell {
    pub value: Value,
    pub readers: BTreeSet<CompRef>,
}

impl Cell {
    pub(crate) fn new(value: Value) -> Cell {
        Cell {
            value,
            readers: BTreeSet::new(),
        }
    }
}

/// Whether a computation is to run in the flush under way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub(crate) enum Mark {
    #[default]
    Clean,
    /// An environment value or a kept result it read may have changed: its record is checked, and
    /// it runs only when an input does not hold.
    Check,
    /// A cell it read changed.
    Run,
}

/// What a computation read when it last ran.
///
/// <para>Whether it is to run in the next flush is no part of the record: the session keeps the
/// marks beside its tables ([`Marks`](super::tables::Marks)), so marking a computation and
/// taking its mark write no slot.</para>
#[derive(Debug, Clone, Default)]
pub(crate) struct Comp {
    pub cells: Vec<CellRef>,
    /// The environment values and kept results it read, in the direct-input form.
    pub inputs: Arc<[Input]>,
    /// The revision of the kept results its inputs were recorded or last checked at.
    pub verified: u64,
    /// Whether it read a value through an override of its place, which its inputs do not hold.
    pub overridden: bool,
    /// Whether it captured the overrides written around it, as a fragment or a handler that
    /// reads the environment does.
    pub captured: bool,
    /// The slots and levels its environment takes entries from, innermost first, when it reads
    /// or captures the environment: the provide blocks around its place and the instances whose
    /// stamps, layers or around are among them. Each of those holds it as a watcher.
    pub sources: Vec<At>,
    /// How many of the first of `sources` give what it captures as the overrides around it.
    pub around: u32,
}

/// The creator of a `Made` derived at a level's body (D10, *The `Made` each level keeps*): the
/// body scope of the level just above the place that holds it, which [`Live::creator_at`] reads.
pub(crate) const BODY: ScopeRef = ScopeRef {
    id: Id::MAX,
    generation: u32::MAX,
    body: true,
    level: OWN,
};

/// What a component declaration placed in a namespace holds for every one of its placements and
/// levels, shared through the statics: its names and the `Made` derived at its body, once a
/// placement's body gave one (D10, *The `Made` each level keeps*).
#[derive(Debug)]
pub(crate) struct Decl {
    pub module: u32,
    pub index: u32,
    pub name: Arc<str>,
    pub ns: u32,
    pub body: std::sync::OnceLock<Arc<Made>>,
}

/// What a fragment's place holds of it: where it was made and what it carried there.
#[derive(Debug, Clone)]
pub(crate) struct Made {
    pub module: u32,
    pub declaration: u32,
    pub node: u32,
    pub template: u32,
    pub tnode: u32,
    /// The namespace context of the instantiation.
    pub ns: u32,
    /// The scope that made the fragment, and whether a slot the fragment did not capture is read
    /// from it.
    /// [`BODY`] for a `Made` derived at a level's body, which every place of that body shares:
    /// read it through [`Live::creator_at`].
    pub creator: Option<ScopeRef>,
    pub through: bool,
    /// The captures, by slot in ascending order.
    pub captures: Vec<(u32, Cell)>,
    /// The overrides stamped on the fragment, the overrides written around it where it was made,
    /// and, for data, the whole environment it was made in.
    pub stamps: Vec<Value>,
    pub around: Value,
    pub environment: Value,
    pub is_data: bool,
}

/// A computation of a template node that is no block: a spread group, a default, a prop or a
/// handler property.
#[derive(Debug, Clone)]
pub(crate) struct Plain {
    pub comp: Comp,
    /// What it gave: one value, or for a group one value per field of the group, `None` where
    /// nothing set the field.
    pub values: Vec<Option<Value>>,
}

/// A scalar hole of a template instance (`ir-templates`' scalar mark): a computation the
/// instance holds, with no block or leaf below it.
#[derive(Debug, Clone)]
pub(crate) struct ValueEntry {
    /// The stream hole it gives.
    pub hole: u32,
    pub comp: Comp,
    /// What its last run gave, normalized: the value and, for one item, the item placed.
    pub value: Value,
    pub placed: Option<Sv>,
    /// Whether the value was a list, as a leaf's `listed` is.
    pub listed: bool,
    /// The branch each `if` or `ifIs` took on the way to the value, outermost first, `NONE` for
    /// none: a change of branch writes the field again, as the if block it stands for did.
    pub branches: Vec<u32>,
}

/// What a construction held directly at a block position keeps of the leaf it stands for: the
/// computation that made its fragment, which watches the provide scopes around the position,
/// the fragment, how the position's value is placed and whether it was a list.
#[derive(Debug, Clone)]
pub(crate) struct Held {
    pub comp: Comp,
    /// The fragment, or `None` when the place's `Made` gives it again (D10): see
    /// `Engine::held_value`.
    pub value: Option<Value>,
    pub ctx: Ctx,
    pub listed: bool,
    /// The site entered while its computation runs, as the leaf's was.
    pub within: Option<Site>,
}

/// No slot: the entry of [`Instance::holes`] for a hole that is a value entry.
pub(crate) const ENTRY: Id = Id::MAX;

/// No slot yet: what a parent names as the content of a block position while the construction
/// held there is being made, before its slot is.
pub(crate) const PENDING: Id = Id::MAX - 1;

/// One instantiation of a stream template.
#[derive(Debug, Clone)]
pub(crate) struct Instance {
    pub made: Arc<Made>,
    pub key: Key,
    pub stream: Arc<Stream>,
    pub base: u32,
    pub plain: Vec<Plain>,
    /// The block of each stream hole, or [`ENTRY`] for a hole that is a value entry.
    pub holes: Vec<Id>,
    /// The value entries, in the order of the template's hole list. A computation of one is
    /// numbered after the plain computations.
    pub entries: Vec<ValueEntry>,
    /// When the instance is held directly at a block position.
    pub held: Option<Arc<Held>>,
    /// The realized items of the instance's element nodes, in ascending item id: each item's
    /// id and its slot.
    pub realized: Vec<(u32, Id)>,
    /// The same items by the hash of their key, in ascending hash: where a key is looked up.
    pub keyed: Vec<(u64, Id)>,
}

/// One instance of an authored component.
#[derive(Debug, Clone)]
pub(crate) struct Component {
    /// The fragment it was placed from, or `None` for a descriptor that data held and for the
    /// root.
    pub made: Option<Arc<Made>>,
    /// Its declaration, names and namespace, shared by every placement of them.
    pub decl: Arc<Decl>,
    pub props: Vec<Cell>,
    pub state: Vec<Cell>,
    /// The handler bound to each emit, in the declaration's order.
    pub emits: Vec<Option<Arc<Handler>>>,
    /// The computations of its template node, in the IR template's hole order.
    pub plain: Vec<Plain>,
    /// The `$env` entries a descriptor carried: layers of the instance's environment.
    pub carried: Vec<Value>,
    /// For each prop of an expanded placement given as an alias, the cell its hole's node
    /// reads: a read of the prop reads that cell, and the entry of `props` holds nothing.
    pub aliases: Vec<Option<CellRef>>,
    pub body: Option<Id>,
    /// When the instance or placement is held directly at a block position: shared by alike
    /// positions that keep no fragment.
    pub held: Option<Arc<Held>>,
}

impl Component {
    pub(crate) fn module(&self) -> u32 {
        self.decl.module
    }

    pub(crate) fn index(&self) -> u32 {
        self.decl.index
    }

    pub(crate) fn name(&self) -> &Arc<str> {
        &self.decl.name
    }

    pub(crate) fn ns(&self) -> u32 {
        self.decl.ns
    }
}

impl Instance {
    /// The value entry of stream hole `hole`, by its index among the entries.
    pub(crate) fn entry_of(&self, hole: usize) -> Option<usize> {
        if self.holes.get(hole).copied() != Some(ENTRY) {
            return None;
        }
        self.entries
            .iter()
            .position(|entry| entry.hole as usize == hole)
    }
}

/// How a leaf's value becomes items of the stream, and where nested content is placed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Ctx {
    pub hint: Declared,
    pub ns: u32,
    /// The declared field the value is normalized at, when its node is not an element.
    pub field: Option<FieldRef>,
    /// The function whose declared result the value is normalized at, by module and
    /// declaration: the root function, or a realized item's.
    pub result: Option<(u32, u32)>,
    /// Whether the position is one of several that make the field's value, so a leaf's value is
    /// normalized as items of the field and not as the field's whole value.
    pub items: bool,
}

/// A field of a declaration, as a template names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct FieldRef {
    pub module: u32,
    pub declaration: u32,
    /// The union case whose field it is, for a field of a case.
    pub case: Option<u32>,
    pub field: u32,
}

/// One item of a leaf: its value as the leaf's computation gave it, and what was placed for it.
#[derive(Debug, Clone)]
pub(crate) struct Item {
    pub value: Value,
    pub placed: Placed,
}

/// What a session placed for a value.
#[derive(Debug, Clone)]
pub(crate) enum Placed {
    /// A value that holds no node: sent inline, whole.
    Inline(Sv),
    /// A data node the session created, with what it placed in each field.
    Data {
        node: u32,
        ty: Option<TypeKey>,
        fields: Vec<(u32, Placed)>,
        named: Vec<(Arc<str>, Placed)>,
    },
    /// A list inside data that holds a node.
    List(Vec<Placed>),
    Instance(Id),
    Component(Id),
}

/// The content of a block position.
#[derive(Debug, Clone)]
pub(crate) enum BlockKind {
    Leaf {
        items: Vec<Item>,
    },
    If {
        /// The branch taken: its node, or `None` when no branch was.
        taken: Option<u32>,
        body: Option<Id>,
    },
    For {
        rows: Vec<Id>,
    },
    Provide {
        /// The `$env` entry each override gave.
        entries: Vec<Vec<Value>>,
        comps: Vec<Comp>,
        body: Option<Id>,
    },
    Seq {
        elements: Vec<Id>,
    },
}

/// A block position and its content.
#[derive(Debug, Clone)]
pub(crate) struct Block {
    pub module: u32,
    pub declaration: u32,
    pub node: u32,
    /// The site of the block's own computation, or `None` when it has none to charge.
    pub site: Option<Site>,
    /// The site entered while the block's computation runs, when it is not its own: the root
    /// function's, for the block of its body.
    pub within: Option<Site>,
    /// Whether the block is the body of a component or of the root entrypoint.
    pub body: bool,
    pub ctx: Ctx,
    pub comp: Comp,
    pub kind: BlockKind,
    /// How many items of the stream the content is.
    pub len: u32,
    /// Whether the content is a list whatever it holds: a leaf whose value was a sequence, a
    /// loop over a list.
    pub listed: bool,
}

/// One row of a for block.
#[derive(Debug, Clone)]
pub(crate) struct Row {
    /// The slots the loop binds the item and the index to.
    pub item_slot: u32,
    pub index_slot: Option<u32>,
    pub item: Cell,
    pub index: Cell,
    pub key: Option<Value>,
    pub body: Option<Id>,
}

/// The root of the tree: a root function's argument cells and the block of its body, or the root
/// component's instance.
#[derive(Debug, Clone, Default)]
pub(crate) struct Root {
    /// The function's parameters, by slot.
    pub args: Vec<(u32, Cell)>,
    pub child: Option<Id>,
}

/// What a realized item had from outside its content when it failed: the value of its item
/// cell, its index when a parameter takes it, the function its template field held, and the
/// environment of its position, as `$env` entries and the host's root values.
#[derive(Debug, Clone)]
pub(crate) struct FailedOn {
    pub item: Option<Value>,
    pub index: Option<u32>,
    pub function: Arc<FunctionRef>,
    pub overrides: Value,
    pub root: crate::Environment,
}

/// A realized item: one call of the function an element's template field holds, for one item of
/// the element's items field, which a host asked for. It stands under the template instance
/// that holds the element, with the function's parameters as its cells and the block of the
/// function's body as its content, as the root function's stand under the root.
#[derive(Debug, Clone)]
pub(crate) struct Realized {
    /// The id the stream knows the item by.
    pub item: u32,
    /// The element: its stream node in the instance, and its wire id.
    pub tnode: u32,
    pub node: u32,
    /// The template and items fields, by index in the element's type and by stream hole.
    pub template: u32,
    pub items: u32,
    pub template_hole: u32,
    pub items_hole: u32,
    /// The parameter names the host bound the item and its index to.
    pub item_param: Arc<str>,
    pub index_param: Option<Arc<str>>,
    /// The function the template field held when the item was built, and its declaration.
    pub function: Arc<FunctionRef>,
    pub module: u32,
    pub declaration: u32,
    pub key: ItemKey,
    pub index: u32,
    /// The function's parameters, by slot, and which of them hold the item and the index.
    pub args: Vec<(u32, Cell)>,
    pub item_arg: Option<u32>,
    pub index_arg: Option<u32>,
    pub body: Option<Id>,
    pub ns: u32,
    /// The ids of the realized items this one is nested in, outermost first, then its own.
    pub chain: Arc<[u32]>,
    /// The ops that create its content, while no batch has written them.
    pub pending: Option<Arc<Vec<SOp>>>,
    /// Whether a batch has realized it for the host.
    pub written: bool,
    /// Whether the host released it: the next flush drops it.
    pub releasing: bool,
    /// Whether its content failed in a flush and is empty.
    pub failed: bool,
    /// For a failed item, whether the content the failure dropped held a component instance:
    /// its state is gone with it, so building it again from nothing may give content.
    pub lost_state: bool,
    /// For a failed item, what it had from outside its content when it failed. The rebuild
    /// model holds the item empty only while its own build finds the same.
    pub failed_on: Option<Arc<FailedOn>>,
    /// Whether the flush under way changed an item of its content.
    pub dirty: bool,
    /// What a failed item waits on: its cells and the environment of its position.
    pub comp: Comp,
}

/// A folded stateless placement (D10): everything an expanded placement's component slot held
/// but the slot. It stands on the slot its body makes, between the slot's own part and the
/// slot's parent.
#[derive(Debug, Clone)]
pub(crate) struct Level {
    /// The placement as a component slot held it: its `made` is always set, its `state` is
    /// empty and its `body` none, and its `held` is the record of the position that holds it.
    pub component: Component,
    /// The computations whose environment takes entries from the level.
    pub watchers: BTreeSet<CompRef>,
    /// Its first number among the slot's level cells, and how many it may use: its captures,
    /// then one for each prop its component declares.
    pub cells: u32,
    pub cell_count: u32,
    /// Its first computation, counted from [`LEVEL`].
    pub comps: u32,
}

impl Level {
    /// How many computations the level holds: its prop computations, then its held record.
    pub(crate) fn comp_count(&self) -> u32 {
        (self.component.plain.len() as u32).saturating_add(u32::from(self.component.held.is_some()))
    }
}

/// The two index ranges of a slot's computations: its own part's from 0, and its levels' from
/// [`LEVEL`].
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Computations {
    pub own: u32,
    pub levels: u32,
}

impl Computations {
    /// Every computation index of the slot, levels first.
    pub(crate) fn indices(self) -> impl Iterator<Item = u32> {
        (LEVEL..LEVEL.saturating_add(self.levels)).chain(0..self.own)
    }
}

#[derive(Debug, Clone)]
pub(crate) enum Kind {
    /// A slot that holds levels and has no own part yet, while its chain is being built.
    Reserved,
    Root(Root),
    // The own parts a slot can share with a copy of it: a write of the slot's shell or of one of
    // its levels copies none of them (D10, *Copying a written slot*).
    Realized(Arc<Realized>),
    Component(Arc<Component>),
    Instance(Arc<Instance>),
    Block(Arc<Block>),
    Row(Box<Row>),
}

#[derive(Debug, Clone)]
pub(crate) struct Slot {
    pub parent: Option<Id>,
    /// For an instance a leaf's item placed: which of the instances placed for the item it is,
    /// in the order they were placed.
    pub ordinal: u32,
    /// The computations whose environment takes entries from this slot: see [`Comp::sources`].
    /// Shared, so a slot that is copied to be written does not copy them.
    pub watchers: Arc<BTreeSet<CompRef>>,
    /// The folded placements that stand on the slot, outermost first, each shared on its own so
    /// that a write of one copies no other and no own part.
    pub levels: Vec<Arc<Level>>,
    pub kind: Kind,
}

/// How many entries a page of [`Pages`] holds.
const PAGE: usize = 256;

/// A vector in shared pages: a clone copies one pointer for each page, and a write copies the
/// one page it changes. The slots and the indexes of the live tree are held this way, so a
/// snapshot of a large tree costs a small fraction of its size and a call pays for the pages it
/// writes.
#[derive(Debug, Clone)]
pub(crate) struct Pages<T> {
    pages: Vec<Arc<Vec<T>>>,
    len: usize,
}

impl<T> Default for Pages<T> {
    fn default() -> Self {
        Pages {
            pages: Vec::new(),
            len: 0,
        }
    }
}

impl<T: Clone> Pages<T> {
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    pub(crate) fn get(&self, index: usize) -> Option<&T> {
        if index >= self.len {
            return None;
        }
        self.pages.get(index / PAGE)?.get(index % PAGE)
    }

    /// The entry at `index`, to write: the page it is in is the caller's own from here on.
    pub(crate) fn get_mut(&mut self, index: usize) -> Option<&mut T> {
        if index >= self.len {
            return None;
        }
        Arc::make_mut(self.pages.get_mut(index / PAGE)?).get_mut(index % PAGE)
    }

    /// Whether a write at `index` copies a page: the page it is in is shared.
    #[cfg(test)]
    pub(crate) fn shared(&self, index: usize) -> bool {
        self.pages
            .get(index / PAGE)
            .is_some_and(|page| Arc::strong_count(page) > 1)
    }

    pub(crate) fn push(&mut self, value: T) {
        if self.len.is_multiple_of(PAGE) {
            self.pages.push(Arc::new(Vec::with_capacity(PAGE)));
        }
        if let Some(page) = self.pages.last_mut() {
            Arc::make_mut(page).push(value);
        }
        self.len = self.len.saturating_add(1);
    }

    /// Writes `value` at `index`, with `fill` at every index before it that has no entry yet.
    pub(crate) fn set(&mut self, index: usize, value: T, fill: &T) {
        while self.len <= index {
            self.push(fill.clone());
        }
        if let Some(entry) = self.get_mut(index) {
            *entry = value;
        }
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &T> + '_ {
        self.pages.iter().flat_map(|page| page.iter())
    }
}

/// The key of a realized item: the type that declares the key clause with the values of the key
/// fields, or the item's position.
#[derive(Debug, Clone)]
pub(crate) struct ItemKey {
    /// The module and declaration of the record type that declares the key clause, or `None`
    /// for an item keyed by its position.
    pub declaring: Option<(u32, u32)>,
    pub value: Value,
    /// A hash of the two, and of the element's node and fields: what the index of an
    /// instance's realized items is sorted by.
    pub hash: u64,
}

/// Everything a session holds between calls.
#[derive(Debug, Clone)]
pub(crate) struct Live {
    slots: Pages<Option<Arc<Slot>>>,
    /// How many times each index has been freed: a reference to a slot that is gone is told by
    /// it.
    generations: Pages<u32>,
    free: Arc<Vec<Id>>,
    /// The template instance that owns each node id, by node id: `NO_SLOT` for an id no
    /// instance holds.
    owners: Pages<Id>,
    pub runs: Arc<NodeRuns>,
    /// The kept derived results, their revisions and their reverse indexes.
    pub kept: Arc<crate::kept::Store>,
    pub live_nodes: u64,
    /// The rows of for blocks and the items of leaves the tree holds: what `maxLiveItems`
    /// bounds.
    pub live_items: u64,
    /// The slot of each realized item, by item id: `NO_SLOT` for an id that is not realized.
    items: Pages<Id>,
    /// The item ids below the length of `items` that are not realized.
    items_free: Arc<BTreeSet<u32>>,
    /// The sequence number of the next batch.
    pub sequence: u32,
    /// The slot whose computations a flush is running: a mark one of them puts on another of
    /// the same slot is taken before the slot is left, so it does not mark the slot again.
    pub running: Option<Id>,
}

/// The slot the root is in.
pub(crate) const ROOT: Id = 0;

/// No slot: the entry of a table for an id nothing holds.
const NO_SLOT: Id = Id::MAX;

impl Default for Live {
    fn default() -> Self {
        Live {
            slots: {
                let mut slots = Pages::default();
                slots.push(Some(Arc::new(Slot {
                    parent: None,
                    watchers: Arc::new(BTreeSet::new()),
                    levels: Vec::new(),
                    ordinal: 0,
                    kind: Kind::Root(Root::default()),
                })));
                slots
            },
            generations: {
                let mut generations = Pages::default();
                generations.push(0);
                generations
            },
            free: Arc::new(Vec::new()),
            owners: Pages::default(),
            runs: Arc::new(NodeRuns::new()),
            kept: Arc::new(crate::kept::Store::default()),
            live_nodes: 0,
            live_items: 0,
            items: Pages::default(),
            items_free: Arc::new(BTreeSet::new()),
            sequence: 0,
            running: None,
        }
    }
}

impl Live {
    pub(crate) fn get(&self, id: Id) -> Option<&Slot> {
        self.slots.get(id as usize)?.as_deref()
    }

    /// The rows and leaf items the tree holds, counted by walking every slot: what
    /// `live_items` must equal.
    pub(crate) fn counted_items(&self) -> u64 {
        self.slots
            .iter()
            .flatten()
            .map(|slot| {
                let levels = slot
                    .levels
                    .iter()
                    .filter(|level| level.component.held.is_some())
                    .count() as u64;
                levels.saturating_add(match &slot.kind {
                    Kind::Row(_) => 1,
                    Kind::Block(block) => match &block.kind {
                        BlockKind::Leaf { items } => items.len() as u64,
                        _ => 0,
                    },
                    Kind::Instance(instance) => {
                        let entries = instance
                            .entries
                            .iter()
                            .filter(|entry| entry.placed.is_some())
                            .count() as u64;
                        entries.saturating_add(u64::from(instance.held.is_some()))
                    }
                    Kind::Component(component) => u64::from(component.held.is_some()),
                    _ => 0,
                })
            })
            .sum()
    }

    // ------------------------------------------------------------------------ realized items

    /// The slot of realized item `item`.
    pub(crate) fn item_slot(&self, item: u32) -> Option<Id> {
        self.items
            .get(item as usize)
            .copied()
            .filter(|slot| *slot != NO_SLOT)
    }

    /// The realized items, in ascending id, each with its slot.
    pub(crate) fn item_slots(&self) -> impl Iterator<Item = (u32, Id)> + '_ {
        self.items
            .iter()
            .enumerate()
            .filter(|(_, slot)| **slot != NO_SLOT)
            .map(|(item, slot)| (item as u32, *slot))
    }

    /// The lowest item id that is not realized.
    pub(crate) fn free_item(&self) -> u32 {
        self.items_free
            .first()
            .copied()
            .unwrap_or(self.items.len() as u32)
    }

    pub(crate) fn hold_item(&mut self, item: u32, slot: Id) {
        let known = self.items.len() as u32;
        if item < known {
            self.items_free_mut().remove(&item);
        } else if item > known {
            self.items_free_mut().extend(known..item);
        }
        self.items.set(item as usize, slot, &NO_SLOT);
    }

    /// Lets go of item id `item` when `slot` holds it.
    pub(crate) fn let_item(&mut self, item: u32, slot: Id) {
        if self.item_slot(item) != Some(slot) {
            return;
        }
        if let Some(entry) = self.items.get_mut(item as usize) {
            *entry = NO_SLOT;
        }
        self.items_free_mut().insert(item);
    }

    // ------------------------------------------------------------------------------ node ids

    /// The template instance that holds node id `node`.
    pub(crate) fn owner(&self, node: u32) -> Option<Id> {
        self.owners
            .get(node as usize)
            .copied()
            .filter(|slot| *slot != NO_SLOT)
    }

    /// Records `instance` as the holder of the `count` node ids from `base`, or with `None`
    /// that nothing holds them.
    pub(crate) fn own(&mut self, base: u32, count: u32, instance: Option<Id>) {
        for node in base..base.saturating_add(count) {
            match instance {
                Some(instance) => self.owners.set(node as usize, instance, &NO_SLOT),
                None => {
                    if let Some(entry) = self.owners.get_mut(node as usize) {
                        *entry = NO_SLOT;
                    }
                }
            }
        }
    }

    /// The slot `id`, to write: the call's own copy of it from here on.
    pub(crate) fn get_mut(&mut self, id: Id) -> Option<&mut Slot> {
        self.slot_entry(id)?.as_mut().map(Arc::make_mut)
    }

    /// The entry of slot `id` in the arena, to write. Every write of a slot page goes through
    /// here or through a push, so the test build counts the pages copied.
    fn slot_entry(&mut self, id: Id) -> Option<&mut Option<Arc<Slot>>> {
        #[cfg(test)]
        if self.slots.shared(id as usize) && (id as usize) < self.slots.len() {
            super::probe::slot_page_copy();
        }
        self.slots.get_mut(id as usize)
    }

    /// The free list of slot ids, to write.
    fn free_mut(&mut self) -> &mut Vec<Id> {
        if Arc::strong_count(&self.free) > 1 {
            super::probe::free_list_copy();
        }
        Arc::make_mut(&mut self.free)
    }

    /// The free item ids, to write.
    fn items_free_mut(&mut self) -> &mut BTreeSet<u32> {
        if Arc::strong_count(&self.items_free) > 1 {
            super::probe::free_list_copy();
        }
        Arc::make_mut(&mut self.items_free)
    }

    /// The node id runs, to write.
    pub(crate) fn runs_mut(&mut self) -> &mut NodeRuns {
        if Arc::strong_count(&self.runs) > 1 {
            super::probe::node_runs_copy();
        }
        Arc::make_mut(&mut self.runs)
    }

    /// The kept-results store, to write.
    pub(crate) fn kept_mut(&mut self) -> &mut crate::kept::Store {
        if Arc::strong_count(&self.kept) > 1 {
            super::probe::kept_copy();
        }
        Arc::make_mut(&mut self.kept)
    }

    pub(crate) fn generation(&self, id: Id) -> u32 {
        self.generations.get(id as usize).copied().unwrap_or(0)
    }

    pub(crate) fn insert(&mut self, parent: Option<Id>, kind: Kind) -> Id {
        let slot = Some(Arc::new(Slot {
            parent,
            ordinal: 0,
            watchers: Arc::new(BTreeSet::new()),
            levels: Vec::new(),
            kind,
        }));
        match self.free_mut().pop() {
            Some(id) => {
                if let Some(entry) = self.slot_entry(id) {
                    *entry = slot;
                }
                id
            }
            None => {
                let id = self.slots.len() as Id;
                #[cfg(test)]
                if self.slots.shared(id as usize) {
                    super::probe::slot_page_copy();
                }
                self.slots.push(slot);
                self.generations.push(0);
                id
            }
        }
    }

    /// Makes `kind` the content of a position under `owner`: built into `owner` when it is a
    /// reserved slot, as its own part (D10, *The slot a body makes*), and a new slot under it
    /// otherwise.
    pub(crate) fn build_into(&mut self, owner: Id, kind: Kind) -> Id {
        if let Some(slot) = self.get_mut(owner) {
            if matches!(slot.kind, Kind::Reserved) {
                slot.kind = kind;
                return owner;
            }
        }
        self.insert(Some(owner), kind)
    }

    /// Adds a level for `component`, a placement whose declaration declares `props` props, to
    /// reserved slot `id`, after its other levels: its cells and computations are numbered after
    /// theirs.
    pub(crate) fn add_level(&mut self, id: Id, component: Component, props: u32) -> At {
        let Some(slot) = self.get_mut(id) else {
            return At::own(id);
        };
        let (cells, comps) = slot.levels.last().map_or((0, 0), |last| {
            (
                last.cells.saturating_add(last.cell_count),
                last.comps.saturating_add(last.comp_count()),
            )
        });
        let captures = component
            .made
            .as_ref()
            .map_or(0, |made| made.captures.len()) as u32;
        slot.levels.push(Arc::new(Level {
            component,
            watchers: BTreeSet::new(),
            cells,
            cell_count: captures.saturating_add(props),
            comps,
        }));
        At::level(id, slot.levels.len().saturating_sub(1))
    }

    /// The place that holds position `position` of slot `id`: level `position` while there is
    /// one, and the own part otherwise.
    pub(crate) fn position(&self, id: Id, position: usize) -> At {
        if position < self.levels(id).len() {
            At::level(id, position)
        } else {
            At::own(id)
        }
    }

    /// The ids of the slots the arena holds.
    pub(crate) fn ids(&self) -> impl Iterator<Item = Id> + '_ {
        self.slots
            .iter()
            .enumerate()
            .filter(|(_, slot)| slot.is_some())
            .map(|(id, _)| id as Id)
    }

    /// Removes a slot and returns what it held.
    pub(crate) fn remove(&mut self, id: Id) -> Option<Slot> {
        let slot = self.slot_entry(id)?.take()?;
        if let Some(generation) = self.generations.get_mut(id as usize) {
            *generation = generation.wrapping_add(1);
        }
        self.free_mut().push(id);
        Some(Arc::try_unwrap(slot).unwrap_or_else(|shared| (*shared).clone()))
    }

    pub(crate) fn scope_ref(&self, id: Id, body: bool) -> ScopeRef {
        self.scope_ref_at(At::own(id), body)
    }

    /// The scope of a slot's own part or of one of its levels.
    pub(crate) fn scope_ref_at(&self, at: At, body: bool) -> ScopeRef {
        ScopeRef {
            id: at.id,
            generation: self.generation(at.id),
            body,
            level: at.level,
        }
    }

    /// Whether `scope` names a slot that is still the one it named.
    pub(crate) fn alive(&self, scope: ScopeRef) -> bool {
        self.get(scope.id).is_some() && self.generation(scope.id) == scope.generation
    }

    pub(crate) fn block(&self, id: Id) -> Option<&Block> {
        match &self.get(id)?.kind {
            Kind::Block(block) => Some(block),
            _ => None,
        }
    }

    pub(crate) fn block_mut(&mut self, id: Id) -> Option<&mut Block> {
        match &mut self.get_mut(id)?.kind {
            Kind::Block(block) => Some(Arc::make_mut(block)),
            _ => None,
        }
    }

    pub(crate) fn instance(&self, id: Id) -> Option<&Instance> {
        match &self.get(id)?.kind {
            Kind::Instance(instance) => Some(instance),
            _ => None,
        }
    }

    pub(crate) fn instance_mut(&mut self, id: Id) -> Option<&mut Instance> {
        match &mut self.get_mut(id)?.kind {
            Kind::Instance(instance) => Some(Arc::make_mut(instance)),
            _ => None,
        }
    }

    pub(crate) fn component(&self, id: Id) -> Option<&Component> {
        match &self.get(id)?.kind {
            Kind::Component(component) => Some(component),
            _ => None,
        }
    }

    pub(crate) fn component_mut(&mut self, id: Id) -> Option<&mut Component> {
        match &mut self.get_mut(id)?.kind {
            Kind::Component(component) => Some(Arc::make_mut(component)),
            _ => None,
        }
    }

    pub(crate) fn row(&self, id: Id) -> Option<&Row> {
        match &self.get(id)?.kind {
            Kind::Row(row) => Some(row),
            _ => None,
        }
    }

    pub(crate) fn row_mut(&mut self, id: Id) -> Option<&mut Row> {
        match &mut self.get_mut(id)?.kind {
            Kind::Row(row) => Some(row),
            _ => None,
        }
    }

    pub(crate) fn realized(&self, id: Id) -> Option<&Realized> {
        match &self.get(id)?.kind {
            Kind::Realized(realized) => Some(realized),
            _ => None,
        }
    }

    pub(crate) fn realized_mut(&mut self, id: Id) -> Option<&mut Realized> {
        match &mut self.get_mut(id)?.kind {
            Kind::Realized(realized) => Some(Arc::make_mut(realized)),
            _ => None,
        }
    }

    pub(crate) fn root(&self) -> Option<&Root> {
        match &self.get(ROOT)?.kind {
            Kind::Root(root) => Some(root),
            _ => None,
        }
    }

    pub(crate) fn root_mut(&mut self) -> Option<&mut Root> {
        match &mut self.get_mut(ROOT)?.kind {
            Kind::Root(root) => Some(root),
            _ => None,
        }
    }

    // ---------------------------------------------------------------------------------- levels

    /// The levels slot `id` holds, outermost first.
    pub(crate) fn levels(&self, id: Id) -> &[Arc<Level>] {
        self.get(id).map_or(&[], |slot| slot.levels.as_slice())
    }

    pub(crate) fn level(&self, at: At) -> Option<&Level> {
        if !at.is_level() {
            return None;
        }
        self.get(at.id)?
            .levels
            .get(at.level as usize)
            .map(|level| &**level)
    }

    /// Level `at`, to write: the slot's shell and that level are the call's own from here on.
    pub(crate) fn level_mut(&mut self, at: At) -> Option<&mut Level> {
        if !at.is_level() {
            return None;
        }
        self.get_mut(at.id)?
            .levels
            .get_mut(at.level as usize)
            .map(Arc::make_mut)
    }

    /// What the slot's parent sees of slot `id`: its outermost level, or its own part.
    pub(crate) fn outer(&self, id: Id) -> At {
        if self.levels(id).is_empty() {
            At::own(id)
        } else {
            At::level(id, 0)
        }
    }

    /// The place a walk upward goes to from `at`: from the own part to the innermost level, from
    /// a level to the one outside it, and from the outermost level, or the own part of a slot
    /// with no levels, to the slot's parent.
    pub(crate) fn up(&self, at: At) -> Option<At> {
        let slot = self.get(at.id)?;
        if !at.is_level() {
            if let Some(last) = slot.levels.len().checked_sub(1) {
                return Some(At::level(at.id, last));
            }
        } else if at.level > 0 {
            return Some(At {
                id: at.id,
                level: at.level.saturating_sub(1),
            });
        }
        slot.parent.map(At::own)
    }

    /// Whether `below` is in the body of level `at`: a later level of the same slot, or its own
    /// part, pending or built.
    pub(crate) fn level_body(at: At, below: At) -> bool {
        below.id == at.id && below.level > at.level
    }

    /// The component instance or the level `at` names.
    pub(crate) fn component_at(&self, at: At) -> Option<&Component> {
        if at.is_level() {
            self.level(at).map(|level| &level.component)
        } else {
            self.component(at.id)
        }
    }

    pub(crate) fn component_at_mut(&mut self, at: At) -> Option<&mut Component> {
        if at.is_level() {
            self.level_mut(at).map(|level| &mut level.component)
        } else {
            self.component_mut(at.id)
        }
    }

    /// The fragment a slot's own part was placed from, for a template instance or a component
    /// instance.
    pub(crate) fn made(&self, id: Id) -> Option<&Made> {
        match &self.get(id)?.kind {
            Kind::Instance(instance) => Some(&instance.made),
            Kind::Component(component) => component.made.as_deref(),
            _ => None,
        }
    }

    /// The fragment a level or an own part was placed from.
    pub(crate) fn made_at(&self, at: At) -> Option<&Made> {
        if at.is_level() {
            self.level(at)?.component.made.as_deref()
        } else {
            self.made(at.id)
        }
    }

    pub(crate) fn made_at_mut(&mut self, at: At) -> Option<&mut Made> {
        if at.is_level() {
            return self
                .level_mut(at)?
                .component
                .made
                .as_mut()
                .map(Arc::make_mut);
        }
        match &mut self.get_mut(at.id)?.kind {
            Kind::Instance(instance) => Some(Arc::make_mut(&mut Arc::make_mut(instance).made)),
            Kind::Component(component) => Arc::make_mut(component).made.as_mut().map(Arc::make_mut),
            _ => None,
        }
    }

    /// The scope that made the fragment `at` was placed from: its `Made`'s creator, or for a
    /// `Made` derived at a level's body ([`BODY`]), the body scope of the level just above `at`.
    pub(crate) fn creator_at(&self, at: At) -> Option<ScopeRef> {
        let creator = self.made_at(at)?.creator?;
        if creator != BODY {
            return Some(creator);
        }
        let above = self.up(at)?;
        Some(self.scope_ref_at(above, true))
    }

    /// How many items of the stream the content at a block position is: a block's, a held
    /// template instance's one node, or a held component's body's. The levels of a slot add
    /// nothing: every position of the slot holds what its own part holds.
    pub(crate) fn len_of(&self, id: Id) -> u32 {
        match self.get(id).map(|slot| &slot.kind) {
            Some(Kind::Block(block)) => block.len,
            Some(Kind::Instance(_)) => 1,
            Some(Kind::Component(component)) => component.body.map_or(0, |body| self.len_of(body)),
            _ => 0,
        }
    }

    /// Whether the content at a block position is a list whatever it holds, as the slot's
    /// parent reads it: position 0 of the slot.
    pub(crate) fn listed_of(&self, id: Id) -> bool {
        self.listed_at(id, 0)
    }

    /// Whether position `position` of slot `id` is a list whatever it holds (D10, *Which
    /// position a slot answers for*): position 0 is the slot's outer position, and position `k +
    /// 1` the body position of level `k`. A level's position answers by the flag of its held
    /// record, as the held placement slot did; the own part's by a block's flag, or by its held
    /// record's.
    pub(crate) fn listed_at(&self, id: Id, position: usize) -> bool {
        let Some(slot) = self.get(id) else {
            return true;
        };
        if let Some(level) = slot.levels.get(position) {
            return level.component.held.as_ref().is_none_or(|held| held.listed);
        }
        match &slot.kind {
            Kind::Block(block) => block.listed,
            Kind::Instance(instance) => instance.held.as_ref().is_none_or(|held| held.listed),
            Kind::Component(component) => component.held.as_ref().is_none_or(|held| held.listed),
            _ => true,
        }
    }

    /// Names `child` as the content of block position `parent`: the root's, a row's, a
    /// component's body, an if block's branch or a provide scope's body.
    pub(crate) fn set_child(&mut self, parent: Id, child: Option<Id>) {
        let Some(slot) = self.get_mut(parent) else {
            return;
        };
        match &mut slot.kind {
            Kind::Root(root) => root.child = child,
            Kind::Row(row) => row.body = child,
            Kind::Component(component) => Arc::make_mut(component).body = child,
            Kind::Realized(realized) => Arc::make_mut(realized).body = child,
            Kind::Block(block) => match &mut Arc::make_mut(block).kind {
                BlockKind::If { body, .. } | BlockKind::Provide { body, .. } => *body = child,
                _ => {}
            },
            Kind::Instance(_) | Kind::Reserved => {}
        }
    }

    /// The first computation index of `at`: 0 for an own part, and from [`LEVEL`] for a level.
    pub(crate) fn comp_base(&self, at: At) -> u32 {
        match self.level(at) {
            Some(level) => LEVEL.saturating_add(level.comps),
            None => 0,
        }
    }

    /// The held record of the position that holds `at`, a level or an own part.
    pub(crate) fn held_comp_at(&self, at: At) -> Option<CompRef> {
        if at.is_level() {
            let level = self.level(at)?;
            level.component.held.as_ref()?;
            return Some(CompRef {
                slot: at.id,
                index: LEVEL
                    .saturating_add(level.comps)
                    .saturating_add(level.component.plain.len() as u32),
            });
        }
        let index = match &self.get(at.id)?.kind {
            Kind::Instance(instance) if instance.held.is_some() => {
                instance.plain.len().saturating_add(instance.entries.len())
            }
            Kind::Component(component) if component.held.is_some() => component.plain.len(),
            _ => return None,
        };
        Some(CompRef {
            slot: at.id,
            index: index as u32,
        })
    }

    /// What the position that holds `at` keeps of its leaf.
    pub(crate) fn held_at(&self, at: At) -> Option<&Held> {
        if at.is_level() {
            return self.level(at)?.component.held.as_deref();
        }
        match &self.get(at.id)?.kind {
            Kind::Instance(instance) => instance.held.as_deref(),
            Kind::Component(component) => component.held.as_deref(),
            _ => None,
        }
    }

    pub(crate) fn held_at_mut(&mut self, at: At) -> Option<&mut Held> {
        if at.is_level() {
            return self
                .level_mut(at)?
                .component
                .held
                .as_mut()
                .map(Arc::make_mut);
        }
        match &mut self.get_mut(at.id)?.kind {
            Kind::Instance(instance) => Arc::make_mut(instance).held.as_mut().map(Arc::make_mut),
            Kind::Component(component) => Arc::make_mut(component).held.as_mut().map(Arc::make_mut),
            _ => None,
        }
    }

    /// What slot `id`'s outer position keeps of its leaf, when a construction is held there.
    pub(crate) fn held(&self, id: Id) -> Option<&Held> {
        self.held_at(self.outer(id))
    }

    /// The cell a read of prop `index` of `at` reads: an alias's source, or the prop's own cell.
    pub(crate) fn prop_ref(&self, at: At, index: u32) -> CellRef {
        let Some(component) = self.component_at(at) else {
            return CellRef::Prop(at.id, index);
        };
        if let Some(Some(source)) = component.aliases.get(index as usize) {
            return *source;
        }
        self.prop_cell_ref(at, index)
    }

    /// The cell prop `index` of `at` holds itself, whether or not the prop reads an alias.
    pub(crate) fn prop_cell_ref(&self, at: At, index: u32) -> CellRef {
        match self.level(at) {
            Some(level) => {
                let captures = level
                    .component
                    .made
                    .as_ref()
                    .map_or(0, |made| made.captures.len());
                CellRef::Level(
                    at.id,
                    level
                        .cells
                        .saturating_add(captures as u32)
                        .saturating_add(index),
                )
            }
            None => CellRef::Prop(at.id, index),
        }
    }

    /// The cell of capture `index` of `at`.
    pub(crate) fn capture_ref(&self, at: At, index: u32) -> CellRef {
        match self.level(at) {
            Some(level) => CellRef::Level(at.id, level.cells.saturating_add(index)),
            None => CellRef::Capture(at.id, index),
        }
    }

    /// The level and the place among its captures and props of level cell `n` of slot `id`.
    fn level_cell(&self, id: Id, n: u32) -> Option<(usize, usize)> {
        let slot = self.get(id)?;
        slot.levels.iter().enumerate().find_map(|(index, level)| {
            (n >= level.cells && n < level.cells.saturating_add(level.cell_count))
                .then(|| (index, n.saturating_sub(level.cells) as usize))
        })
    }

    pub(crate) fn cell(&self, cell: CellRef) -> Option<&Cell> {
        match cell {
            CellRef::Arg(index) => self.root()?.args.get(index as usize).map(|(_, cell)| cell),
            CellRef::Prop(id, index) => self.component(id)?.props.get(index as usize),
            CellRef::State(id, index) => self.component(id)?.state.get(index as usize),
            CellRef::Capture(id, index) => self
                .made(id)?
                .captures
                .get(index as usize)
                .map(|(_, cell)| cell),
            CellRef::Level(id, n) => {
                let (level, at) = self.level_cell(id, n)?;
                let component = &self.get(id)?.levels.get(level)?.component;
                let captures = component
                    .made
                    .as_ref()
                    .map_or(&[][..], |made| &made.captures);
                match captures.get(at) {
                    Some((_, cell)) => Some(cell),
                    None => component.props.get(at.saturating_sub(captures.len())),
                }
            }
            CellRef::Item(id) => self.row(id).map(|row| &row.item),
            CellRef::Index(id) => self.row(id).map(|row| &row.index),
            CellRef::Param(id, index) => self
                .realized(id)?
                .args
                .get(index as usize)
                .map(|(_, cell)| cell),
        }
    }

    pub(crate) fn cell_mut(&mut self, cell: CellRef) -> Option<&mut Cell> {
        match cell {
            CellRef::Arg(index) => self
                .root_mut()?
                .args
                .get_mut(index as usize)
                .map(|(_, cell)| cell),
            CellRef::Prop(id, index) => self.component_mut(id)?.props.get_mut(index as usize),
            CellRef::State(id, index) => self.component_mut(id)?.state.get_mut(index as usize),
            CellRef::Capture(id, index) => self
                .made_at_mut(At::own(id))?
                .captures
                .get_mut(index as usize)
                .map(|(_, cell)| cell),
            CellRef::Level(id, n) => {
                let (level, at) = self.level_cell(id, n)?;
                let component = &mut self.level_mut(At::level(id, level))?.component;
                let captures = component
                    .made
                    .as_ref()
                    .map_or(0, |made| made.captures.len());
                if at < captures {
                    Arc::make_mut(component.made.as_mut()?)
                        .captures
                        .get_mut(at)
                        .map(|(_, cell)| cell)
                } else {
                    component.props.get_mut(at.saturating_sub(captures))
                }
            }
            CellRef::Item(id) => self.row_mut(id).map(|row| &mut row.item),
            CellRef::Index(id) => self.row_mut(id).map(|row| &mut row.index),
            CellRef::Param(id, index) => self
                .realized_mut(id)?
                .args
                .get_mut(index as usize)
                .map(|(_, cell)| cell),
        }
    }

    /// The level of slot `slot` that holds level computation `n`, and its index there.
    fn level_comp(&self, slot: Id, n: u32) -> Option<(usize, usize)> {
        self.get(slot)?
            .levels
            .iter()
            .enumerate()
            .find_map(|(index, level)| {
                (n >= level.comps && n < level.comps.saturating_add(level.comp_count()))
                    .then(|| (index, n.saturating_sub(level.comps) as usize))
            })
    }

    /// The place that holds computation `at`: one of its slot's levels, or the own part.
    pub(crate) fn comp_place(&self, at: CompRef) -> At {
        if !self.names_level(at) {
            return At::own(at.slot);
        }
        match self.level_comp(at.slot, at.index.saturating_sub(LEVEL)) {
            Some((level, _)) => At::level(at.slot, level),
            None => At::own(at.slot),
        }
    }

    /// Whether computation `at` is numbered among its slot's levels: an index from [`LEVEL`] on a
    /// slot that holds levels. A slot with none numbers its own part's computations from 0 with no
    /// bound, so there an index past [`LEVEL`] is its own part's (review RF84).
    fn names_level(&self, at: CompRef) -> bool {
        at.index >= LEVEL
            && self
                .get(at.slot)
                .is_some_and(|slot| !slot.levels.is_empty())
    }

    /// The record of a computation.
    pub(crate) fn comp(&self, at: CompRef) -> Option<&Comp> {
        if self.names_level(at) {
            let (level, index) = self.level_comp(at.slot, at.index.saturating_sub(LEVEL))?;
            let component = &self.get(at.slot)?.levels.get(level)?.component;
            return match component.plain.get(index) {
                Some(plain) => Some(&plain.comp),
                None => component.held.as_ref().map(|held| &held.comp),
            };
        }
        match &self.get(at.slot)?.kind {
            Kind::Block(block) => match (&block.kind, at.index) {
                (_, 0) => Some(&block.comp),
                (BlockKind::Provide { comps, .. }, index) => {
                    comps.get((index as usize).saturating_sub(1))
                }
                _ => None,
            },
            Kind::Instance(instance) => {
                let index = at.index as usize;
                let plain = instance.plain.len();
                let entries = plain.saturating_add(instance.entries.len());
                if index < plain {
                    instance.plain.get(index).map(|plain| &plain.comp)
                } else if index < entries {
                    instance
                        .entries
                        .get(index.saturating_sub(plain))
                        .map(|entry| &entry.comp)
                } else if index == entries {
                    instance.held.as_ref().map(|held| &held.comp)
                } else {
                    None
                }
            }
            Kind::Component(component) => {
                let index = at.index as usize;
                if index < component.plain.len() {
                    component.plain.get(index).map(|plain| &plain.comp)
                } else if index == component.plain.len() {
                    component.held.as_ref().map(|held| &held.comp)
                } else {
                    None
                }
            }
            Kind::Realized(realized) if at.index == 0 => Some(&realized.comp),
            _ => None,
        }
    }

    pub(crate) fn comp_mut(&mut self, at: CompRef) -> Option<&mut Comp> {
        if self.names_level(at) {
            let (level, index) = self.level_comp(at.slot, at.index.saturating_sub(LEVEL))?;
            let component = &mut self.level_mut(At::level(at.slot, level))?.component;
            return if index < component.plain.len() {
                component.plain.get_mut(index).map(|plain| &mut plain.comp)
            } else {
                component
                    .held
                    .as_mut()
                    .map(|held| &mut Arc::make_mut(held).comp)
            };
        }
        match &mut self.get_mut(at.slot)?.kind {
            Kind::Block(block) => {
                let block = Arc::make_mut(block);
                match (&mut block.kind, at.index) {
                    (_, 0) => Some(&mut block.comp),
                    (BlockKind::Provide { comps, .. }, index) => {
                        comps.get_mut((index as usize).saturating_sub(1))
                    }
                    _ => None,
                }
            }
            Kind::Instance(instance) => {
                let instance = Arc::make_mut(instance);
                let index = at.index as usize;
                let plain = instance.plain.len();
                let entries = plain.saturating_add(instance.entries.len());
                if index < plain {
                    instance.plain.get_mut(index).map(|plain| &mut plain.comp)
                } else if index < entries {
                    instance
                        .entries
                        .get_mut(index.saturating_sub(plain))
                        .map(|entry| &mut entry.comp)
                } else if index == entries {
                    instance
                        .held
                        .as_mut()
                        .map(|held| &mut Arc::make_mut(held).comp)
                } else {
                    None
                }
            }
            Kind::Component(component) => {
                let component = Arc::make_mut(component);
                let index = at.index as usize;
                if index < component.plain.len() {
                    component.plain.get_mut(index).map(|plain| &mut plain.comp)
                } else if index == component.plain.len() {
                    component
                        .held
                        .as_mut()
                        .map(|held| &mut Arc::make_mut(held).comp)
                } else {
                    None
                }
            }
            Kind::Realized(realized) if at.index == 0 => Some(&mut Arc::make_mut(realized).comp),
            _ => None,
        }
    }

    /// How many computations a slot holds: its own part's, numbered from 0, and its levels',
    /// numbered from [`LEVEL`] (review RF56).
    pub(crate) fn computations(&self, id: Id) -> Computations {
        let Some(slot) = self.get(id) else {
            return Computations::default();
        };
        let own = match &slot.kind {
            Kind::Instance(instance) => instance
                .plain
                .len()
                .saturating_add(instance.entries.len())
                .saturating_add(usize::from(instance.held.is_some())),
            Kind::Component(component) => component
                .plain
                .len()
                .saturating_add(usize::from(component.held.is_some())),
            Kind::Block(block) => match &block.kind {
                BlockKind::Provide { comps, .. } => comps.len().saturating_add(1),
                _ => 1,
            },
            Kind::Realized(_) => 1,
            _ => 0,
        };
        let levels = slot
            .levels
            .last()
            .map_or(0, |level| level.comps.saturating_add(level.comp_count()));
        debug_assert!(
            slot.levels.is_empty() || (own as u32) < LEVEL,
            "a slot with levels holds LEVEL own computations or more"
        );
        Computations {
            own: own as u32,
            levels,
        }
    }

    /// The watchers of a slot's own part or of a level.
    pub(crate) fn watchers_of(&self, source: At) -> Option<&BTreeSet<CompRef>> {
        if source.is_level() {
            self.level(source).map(|level| &level.watchers)
        } else {
            self.get(source.id).map(|slot| &*slot.watchers)
        }
    }

    fn watch(&mut self, source: At, at: CompRef, watching: bool) {
        let watchers = if source.is_level() {
            match self.level_mut(source) {
                Some(level) => &mut level.watchers,
                None => return,
            }
        } else {
            match self.get_mut(source.id) {
                Some(slot) => Arc::make_mut(&mut slot.watchers),
                None => return,
            }
        };
        if watching {
            watchers.insert(at);
        } else {
            watchers.remove(&at);
        }
    }

    /// The slots and levels the environment of a computation takes entries from, innermost
    /// first, and how many of the first of them give the overrides written around it: the walks
    /// of the engine's `environment_of` and `around_of`. The last is the root, for the host's
    /// own values and overrides, which are under every place: a fragment made as data holds the
    /// layers above it but not those. A level stands where its placement slot stood, between
    /// the own part and the slot's parent.
    fn sources_of(&self, at: CompRef) -> (Vec<At>, u32) {
        let mut sources = Vec::new();
        let mut around = 0u32;
        let mut around_open = true;
        let mut layers_open = true;
        // Under a realized item, what is captured as written around a place is the whole
        // environment of the item's position: every source but the root.
        let mut whole = false;
        let Some(slot) = self.get(at.slot) else {
            return (sources, around);
        };
        let place = self.comp_place(at);
        // A held position's own computation stands where the leaf it replaces stood: above the
        // position, not inside what it holds. A block's own computations start above it too.
        let own = (place.is_level() || matches!(slot.kind, Kind::Instance(_) | Kind::Component(_)))
            && self.held_comp_at(place) != Some(at);
        let mut below = place;
        let mut next = if own { Some(place) } else { self.up(place) };
        while let Some(pos) = next {
            let Some(slot) = self.get(pos.id) else {
                break;
            };
            if pos.is_level() {
                if layers_open {
                    sources.push(pos);
                    if around_open {
                        if whole || !Live::level_body(pos, below) {
                            around = sources.len() as u32;
                        }
                        around_open = whole;
                    }
                }
                below = pos;
                next = self.up(pos);
                continue;
            }
            let id = pos.id;
            match &slot.kind {
                Kind::Root(_) => {
                    sources.push(pos);
                    break;
                }
                _ if !layers_open => {}
                Kind::Reserved => {}
                Kind::Block(block) => {
                    if let BlockKind::Provide { body, .. } = &block.kind {
                        if *body == Some(below.id) && below.id != id {
                            sources.push(pos);
                            if around_open {
                                around = sources.len() as u32;
                            }
                        }
                    }
                }
                Kind::Instance(instance) => {
                    sources.push(pos);
                    if around_open {
                        around = sources.len() as u32;
                        around_open = whole;
                    }
                    if instance.made.is_data {
                        layers_open = false;
                    }
                }
                Kind::Component(component) => {
                    sources.push(pos);
                    if around_open {
                        if whole || component.body != Some(below.id) || below.id == id {
                            around = sources.len() as u32;
                        }
                        around_open = whole;
                    }
                }
                Kind::Row(_) => {}
                Kind::Realized(_) => {
                    if around_open {
                        whole = true;
                    }
                }
            }
            below = pos;
            next = self.up(pos);
        }
        (sources, around)
    }

    /// Replaces what a computation read, moving it between the readers of the cells and the
    /// watchers of the slots and levels its environment comes from. The caller clears the
    /// computation's mark: a record written is a computation that ran.
    pub(crate) fn record(
        &mut self,
        at: CompRef,
        cells: Vec<CellRef>,
        inputs: Arc<[Input]>,
        overridden: bool,
        captured: bool,
    ) {
        let (old, watched, same) = match self.comp(at) {
            Some(comp) => (
                comp.cells.clone(),
                comp.sources.clone(),
                comp.overridden == overridden
                    && comp.captured == captured
                    && (Arc::ptr_eq(&comp.inputs, &inputs)
                        || (comp.inputs.is_empty() && inputs.is_empty())),
            ),
            None => return,
        };
        for cell in &old {
            if !cells.contains(cell) {
                if let Some(cell) = self.cell_mut(*cell) {
                    cell.readers.remove(&at);
                }
            }
        }
        for cell in &cells {
            if !old.contains(cell) {
                if let Some(cell) = self.cell_mut(*cell) {
                    cell.readers.insert(at);
                }
            }
        }
        // A slot never moves under another, so the slots a computation watches are the same
        // for as long as it reads or captures the environment.
        let (sources, around) = if overridden || captured || !inputs.is_empty() {
            self.sources_of(at)
        } else {
            (Vec::new(), 0)
        };
        if sources != watched {
            for source in &watched {
                self.watch(*source, at, false);
            }
            for source in &sources {
                self.watch(*source, at, true);
            }
        }
        // A record written again as it was is not written: the slot, and a held record shared
        // by alike positions, stay shared.
        if same
            && old == cells
            && watched == sources
            && self.comp(at).is_some_and(|comp| comp.around == around)
        {
            return;
        }
        if let Some(comp) = self.comp_mut(at) {
            comp.cells = cells;
            comp.inputs = inputs;
            comp.overridden = overridden;
            comp.captured = captured;
            comp.sources = sources;
            comp.around = around;
        }
    }

    /// Forgets a computation that is being dropped: no cell and no slot names it any longer.
    pub(crate) fn forget(&mut self, at: CompRef, comp: &Comp) {
        for cell in &comp.cells {
            if let Some(cell) = self.cell_mut(*cell) {
                cell.readers.remove(&at);
            }
        }
        for source in &comp.sources {
            // A source that is dropped with it is already gone.
            if self
                .watchers_of(*source)
                .is_some_and(|watchers| watchers.contains(&at))
            {
                self.watch(*source, at, false);
            }
        }
    }
}

/// Whether a record's inputs may depend on one of `keys`: one that read such a value, wholly or
/// through a lookup, or that used a kept result, whose own record says what it read.
pub(crate) fn reads_any(inputs: &[Input], keys: Option<&BTreeSet<EnvKey>>) -> bool {
    let Some(keys) = keys else {
        return !inputs.is_empty();
    };
    inputs.iter().any(|input| match input {
        Input::Edge(_) | Input::Around(_) | Input::Place(_) => true,
        Input::Root { key, edges } => keys.contains(key) || !edges.is_empty(),
        Input::Unchecked { key } => keys.contains(key),
        Input::Override { key, lookup, .. } => {
            keys.contains(key) || lookup.iter().any(|read| keys.contains(read))
        }
    })
}
