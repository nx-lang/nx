//! The live tree: the arena of template instances, component instances, blocks and rows a session
//! holds between calls, with their cells and the records of their computations.
//!
//! <para>Everything here is plain data, addressed by index and never by pointer, so a session is
//! `Send` and a call that fails restores the tree by putting back the one it started from. Each
//! slot is shared until a call first writes it, so that copy costs one pointer per slot and a call
//! pays for the slots it changes.</para>
//!
//! <para>A call still copies the slot vector and, on its first write, each whole shared table, so
//! its cost grows with the tree as well as with the change. `specs/future.md` records a chunked
//! representation for when large trees need it.</para>

use super::encode::{SOp, Sv};
use super::engine::{Key, Stream};
use super::meter::Site;
use crate::environment::EnvKey;
use crate::kept::Input;
use crate::value::{FunctionRef, Handler, ScopeRef, Value};
use nx_value_stream::schema::Declared;
use nx_value_stream::{NodeRuns, TypeKey};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

/// The index of a slot of the arena.
pub(crate) type Id = u32;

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
#[derive(Debug, Clone, Default)]
pub(crate) struct Comp {
    pub mark: Mark,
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
    /// The slots its environment takes entries from, innermost first, when it reads or captures
    /// the environment: the provide blocks around its place and the instances whose stamps,
    /// layers or around are among them. Each of those slots holds it as a watcher.
    pub sources: Vec<Id>,
    /// How many of the first of `sources` give what it captures as the overrides around it.
    pub around: u32,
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

/// One instantiation of a stream template.
#[derive(Debug, Clone)]
pub(crate) struct Instance {
    pub made: Made,
    pub key: Key,
    pub stream: Arc<Stream>,
    pub base: u32,
    pub plain: Vec<Plain>,
    /// The block of each stream hole.
    pub holes: Vec<Id>,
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
    pub made: Option<Made>,
    pub module: u32,
    pub index: u32,
    pub name: Arc<str>,
    pub ns: u32,
    pub props: Vec<Cell>,
    pub state: Vec<Cell>,
    /// The handler bound to each emit, in the declaration's order.
    pub emits: Vec<Option<Arc<Handler>>>,
    /// The computations of its template node, in the IR template's hole order.
    pub plain: Vec<Plain>,
    /// The `$env` entries a descriptor carried: layers of the instance's environment.
    pub carried: Vec<Value>,
    pub body: Option<Id>,
}

/// How a leaf's value becomes items of the stream, and where nested content is placed.
#[derive(Debug, Clone, Copy)]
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

#[derive(Debug, Clone)]
pub(crate) enum Kind {
    Root(Root),
    Realized(Box<Realized>),
    Component(Box<Component>),
    Instance(Box<Instance>),
    Block(Box<Block>),
    Row(Box<Row>),
}

#[derive(Debug, Clone)]
pub(crate) struct Slot {
    pub parent: Option<Id>,
    /// Whether a computation of the slot is marked, and whether one below it is.
    pub marked: bool,
    pub below: bool,
    /// For an instance a leaf's item placed: which of the instances placed for the item it is,
    /// in the order they were placed.
    pub ordinal: u32,
    /// The computations whose environment takes entries from this slot: see [`Comp::sources`].
    /// Shared, so a slot that is copied to be written does not copy them.
    pub watchers: Arc<BTreeSet<CompRef>>,
    pub kind: Kind,
}

/// A handler the session has placed in the stream or holds for a dispatch.
#[derive(Debug, Clone)]
pub(crate) struct Held {
    pub handler: Arc<Handler>,
    /// The token the stream knows it by, once a batch has sent it.
    pub token: Option<u32>,
}

/// A string the session has sent.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SentString {
    /// The id the string was sent with, once a batch has named it.
    pub id: Option<u32>,
    /// How many values of live nodes hold it.
    pub count: u32,
    /// Whether a type or template entry names it, which holds it for the session.
    pub pinned: bool,
}

/// What a session has sent of its tables, and its counters.
#[derive(Debug, Clone, Default)]
pub(crate) struct Tables {
    pub strings: HashMap<Arc<str>, SentString>,
    pub next_string: u32,
    pub types: HashMap<TypeKey, u32>,
    pub templates: HashMap<Key, u32>,
    pub next_token: u32,
    /// The handlers held, by the handle their placed value carries, and the handle of each token.
    pub held: HashMap<u32, Held>,
    pub tokens: HashMap<u32, u32>,
    pub next_handle: u32,
}

/// How many entries a page of [`Pages`] holds.
const PAGE: usize = 256;

/// A vector in shared pages: a clone copies one pointer for each page, and a write copies the
/// one page it changes. The session's tables are held this way, so a snapshot of a large tree
/// costs a small fraction of its size and a call pays for the pages it writes.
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
    pub tables: Arc<Tables>,
    /// The kept derived results, their revisions and their reverse indexes.
    pub kept: Arc<crate::kept::Store>,
    pub live_nodes: u64,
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
                    marked: false,
                    below: false,
                    watchers: Arc::new(BTreeSet::new()),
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
            tables: Arc::new(Tables::default()),
            kept: Arc::new(crate::kept::Store::default()),
            live_nodes: 0,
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

    /// The id tables, to write.
    pub(crate) fn tables_mut(&mut self) -> &mut Tables {
        if Arc::strong_count(&self.tables) > 1 {
            let tables = &self.tables;
            super::probe::table_copy(
                [
                    tables.strings.len(),
                    tables.types.len(),
                    tables.templates.len(),
                    tables.held.len(),
                    tables.tokens.len(),
                ]
                .iter()
                .sum(),
            );
        }
        Arc::make_mut(&mut self.tables)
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
            marked: false,
            below: false,
            ordinal: 0,
            watchers: Arc::new(BTreeSet::new()),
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
        ScopeRef {
            id,
            generation: self.generation(id),
            body,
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
            Kind::Block(block) => Some(block),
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
            Kind::Instance(instance) => Some(instance),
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
            Kind::Component(component) => Some(component),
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
            Kind::Realized(realized) => Some(realized),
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

    /// The fragment a slot was placed from, for a template instance or a component instance.
    pub(crate) fn made(&self, id: Id) -> Option<&Made> {
        match &self.get(id)?.kind {
            Kind::Instance(instance) => Some(&instance.made),
            Kind::Component(component) => component.made.as_ref(),
            _ => None,
        }
    }

    pub(crate) fn made_mut(&mut self, id: Id) -> Option<&mut Made> {
        match &mut self.get_mut(id)?.kind {
            Kind::Instance(instance) => Some(&mut instance.made),
            Kind::Component(component) => component.made.as_mut(),
            _ => None,
        }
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
                .made_mut(id)?
                .captures
                .get_mut(index as usize)
                .map(|(_, cell)| cell),
            CellRef::Item(id) => self.row_mut(id).map(|row| &mut row.item),
            CellRef::Index(id) => self.row_mut(id).map(|row| &mut row.index),
            CellRef::Param(id, index) => self
                .realized_mut(id)?
                .args
                .get_mut(index as usize)
                .map(|(_, cell)| cell),
        }
    }

    /// The record of a computation.
    pub(crate) fn comp(&self, at: CompRef) -> Option<&Comp> {
        match &self.get(at.slot)?.kind {
            Kind::Block(block) => match (&block.kind, at.index) {
                (_, 0) => Some(&block.comp),
                (BlockKind::Provide { comps, .. }, index) => {
                    comps.get((index as usize).saturating_sub(1))
                }
                _ => None,
            },
            Kind::Instance(instance) => instance
                .plain
                .get(at.index as usize)
                .map(|plain| &plain.comp),
            Kind::Component(component) => component
                .plain
                .get(at.index as usize)
                .map(|plain| &plain.comp),
            Kind::Realized(realized) if at.index == 0 => Some(&realized.comp),
            _ => None,
        }
    }

    pub(crate) fn comp_mut(&mut self, at: CompRef) -> Option<&mut Comp> {
        match &mut self.get_mut(at.slot)?.kind {
            Kind::Block(block) => match (&mut block.kind, at.index) {
                (_, 0) => Some(&mut block.comp),
                (BlockKind::Provide { comps, .. }, index) => {
                    comps.get_mut((index as usize).saturating_sub(1))
                }
                _ => None,
            },
            Kind::Instance(instance) => instance
                .plain
                .get_mut(at.index as usize)
                .map(|plain| &mut plain.comp),
            Kind::Component(component) => component
                .plain
                .get_mut(at.index as usize)
                .map(|plain| &mut plain.comp),
            Kind::Realized(realized) if at.index == 0 => Some(&mut realized.comp),
            _ => None,
        }
    }

    /// Marks a computation, and every slot above it as holding a marked one.
    pub(crate) fn mark(&mut self, at: CompRef, mark: Mark) {
        let Some(comp) = self.comp_mut(at) else {
            return;
        };
        if comp.mark >= mark {
            return;
        }
        comp.mark = mark;
        if self.running == Some(at.slot) {
            return;
        }
        let Some(slot) = self.get_mut(at.slot) else {
            return;
        };
        slot.marked = true;
        let mut above = slot.parent;
        while let Some(id) = above {
            match self.get(id) {
                Some(slot) if !slot.below => {}
                _ => break,
            }
            let Some(slot) = self.get_mut(id) else {
                break;
            };
            slot.below = true;
            above = slot.parent;
        }
    }

    /// Marks slot `id` for the next flush to visit, with no computation of it marked.
    pub(crate) fn mark_slot(&mut self, id: Id) {
        let Some(slot) = self.get_mut(id) else {
            return;
        };
        slot.marked = true;
        let mut above = slot.parent;
        while let Some(id) = above {
            match self.get(id) {
                Some(slot) if !slot.below => {}
                _ => break,
            }
            let Some(slot) = self.get_mut(id) else {
                break;
            };
            slot.below = true;
            above = slot.parent;
        }
    }

    /// How many computations a slot holds.
    pub(crate) fn computations(&self, id: Id) -> u32 {
        let count = match self.get(id).map(|slot| &slot.kind) {
            Some(Kind::Instance(instance)) => instance.plain.len(),
            Some(Kind::Component(component)) => component.plain.len(),
            Some(Kind::Block(block)) => match &block.kind {
                BlockKind::Provide { comps, .. } => comps.len().saturating_add(1),
                _ => 1,
            },
            Some(Kind::Realized(_)) => 1,
            _ => 0,
        };
        count as u32
    }

    /// Whether a computation of slot `id` is marked.
    pub(crate) fn holds_mark(&self, id: Id) -> bool {
        (0..self.computations(id)).any(|index| {
            self.comp(CompRef { slot: id, index })
                .is_some_and(|comp| comp.mark != Mark::Clean)
        })
    }

    /// The slots the environment of a computation takes entries from, innermost first, and how
    /// many of the first of them give the overrides written around it: the walks of the engine's
    /// `environment_of` and `around_of`. The last is the root, for the host's own values and
    /// overrides, which are under every place: a fragment made as data holds the layers above it
    /// but not those.
    fn sources_of(&self, at: CompRef) -> (Vec<Id>, u32) {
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
        let own = matches!(slot.kind, Kind::Instance(_) | Kind::Component(_));
        let mut below = at.slot;
        let mut next = if own { Some(at.slot) } else { slot.parent };
        while let Some(id) = next {
            let Some(slot) = self.get(id) else {
                break;
            };
            match &slot.kind {
                Kind::Root(_) => {
                    sources.push(id);
                    break;
                }
                _ if !layers_open => {}
                Kind::Block(block) => {
                    if let BlockKind::Provide { body, .. } = &block.kind {
                        if *body == Some(below) {
                            sources.push(id);
                            if around_open {
                                around = sources.len() as u32;
                            }
                        }
                    }
                }
                Kind::Instance(instance) => {
                    sources.push(id);
                    if around_open {
                        around = sources.len() as u32;
                        around_open = whole;
                    }
                    if instance.made.is_data {
                        layers_open = false;
                    }
                }
                Kind::Component(component) => {
                    sources.push(id);
                    if around_open {
                        if whole || component.body != Some(below) {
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
            below = id;
            next = slot.parent;
        }
        (sources, around)
    }

    /// Replaces what a computation read, moving it between the readers of the cells and the
    /// watchers of the slots its environment comes from.
    pub(crate) fn record(
        &mut self,
        at: CompRef,
        cells: Vec<CellRef>,
        inputs: Arc<[Input]>,
        overridden: bool,
        captured: bool,
    ) {
        let (old, watched) = match self.comp(at) {
            Some(comp) => (comp.cells.clone(), comp.sources.clone()),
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
                if let Some(slot) = self.get_mut(*source) {
                    Arc::make_mut(&mut slot.watchers).remove(&at);
                }
            }
            for source in &sources {
                if let Some(slot) = self.get_mut(*source) {
                    Arc::make_mut(&mut slot.watchers).insert(at);
                }
            }
        }
        if let Some(comp) = self.comp_mut(at) {
            comp.cells = cells;
            comp.inputs = inputs;
            comp.overridden = overridden;
            comp.captured = captured;
            comp.sources = sources;
            comp.around = around;
            comp.mark = Mark::Clean;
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
                .get(*source)
                .is_some_and(|slot| slot.watchers.contains(&at))
            {
                if let Some(slot) = self.get_mut(*source) {
                    Arc::make_mut(&mut slot.watchers).remove(&at);
                }
            }
        }
    }

    /// Marks the computations that take from slot `source` what changed there. `keys` is the
    /// environment values whose entries changed, or `None` when any may have: a computation
    /// that read one of them, or a kept result, has its record checked. `around` is whether
    /// the entries are also what a fragment or a handler made under the slot captures: a
    /// computation that captured them runs.
    pub(crate) fn mark_watchers(
        &mut self,
        source: Id,
        environment: bool,
        keys: Option<&BTreeSet<EnvKey>>,
        around: bool,
    ) {
        let watchers = match self.get(source) {
            Some(slot) => Arc::clone(&slot.watchers),
            None => return,
        };
        for watcher in watchers.iter().copied() {
            let Some(comp) = self.comp(watcher) else {
                continue;
            };
            let captures = around
                && comp.captured
                && comp
                    .sources
                    .iter()
                    .take(comp.around as usize)
                    .any(|held| *held == source);
            let mark = if captures || (environment && comp.overridden) {
                Mark::Run
            } else if environment && reads_any(&comp.inputs, keys) {
                Mark::Check
            } else {
                continue;
            };
            self.mark(watcher, mark);
        }
    }
}

/// Whether a record's inputs may depend on one of `keys`: one that read such a value, wholly or
/// through a lookup, or that used a kept result, whose own record says what it read.
fn reads_any(inputs: &[Input], keys: Option<&BTreeSet<EnvKey>>) -> bool {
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
