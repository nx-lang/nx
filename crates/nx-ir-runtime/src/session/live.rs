//! The live tree: the arena of template instances, component instances, blocks and rows a session
//! holds between calls, with their cells and the records of their computations.
//!
//! <para>Everything here is plain data, addressed by index and never by pointer, so a session is
//! `Send` and a call that fails restores the tree by putting back the one it started from. Each
//! slot is shared until a call first writes it, so that copy costs one pointer per slot and a call
//! pays for the slots it changes.</para>

use super::encode::Sv;
use super::engine::{Key, Stream};
use super::meter::Site;
use crate::kept::Input;
use crate::value::{Handler, ScopeRef, Value};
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
    /// The root function whose declared result the value is normalized at.
    pub result: Option<u32>,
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

#[derive(Debug, Clone)]
pub(crate) enum Kind {
    Root(Root),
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

/// Everything a session holds between calls.
#[derive(Debug, Clone)]
pub(crate) struct Live {
    slots: Vec<Option<Arc<Slot>>>,
    /// How many times each index has been freed: a reference to a slot that is gone is told by
    /// it.
    generations: Arc<Vec<u32>>,
    free: Arc<Vec<Id>>,
    pub runs: Arc<NodeRuns>,
    pub tables: Arc<Tables>,
    /// The kept derived results, their revisions and their reverse indexes.
    pub kept: Arc<crate::kept::Store>,
    pub live_nodes: u64,
    /// The sequence number of the next batch.
    pub sequence: u32,
    /// The computations that read the environment: every one is checked when an override or a
    /// root value changes.
    pub environment_readers: Arc<BTreeSet<CompRef>>,
}

/// The slot the root is in.
pub(crate) const ROOT: Id = 0;

impl Default for Live {
    fn default() -> Self {
        Live {
            slots: vec![Some(Arc::new(Slot {
                parent: None,
                marked: false,
                below: false,
                ordinal: 0,
                kind: Kind::Root(Root::default()),
            }))],
            generations: Arc::new(vec![0]),
            free: Arc::new(Vec::new()),
            runs: Arc::new(NodeRuns::new()),
            tables: Arc::new(Tables::default()),
            kept: Arc::new(crate::kept::Store::default()),
            live_nodes: 0,
            sequence: 0,
            environment_readers: Arc::new(BTreeSet::new()),
        }
    }
}

impl Live {
    pub(crate) fn get(&self, id: Id) -> Option<&Slot> {
        self.slots.get(id as usize)?.as_deref()
    }

    /// The slot `id`, to write: the call's own copy of it from here on.
    pub(crate) fn get_mut(&mut self, id: Id) -> Option<&mut Slot> {
        self.slots.get_mut(id as usize)?.as_mut().map(Arc::make_mut)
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
            kind,
        }));
        match Arc::make_mut(&mut self.free).pop() {
            Some(id) => {
                if let Some(entry) = self.slots.get_mut(id as usize) {
                    *entry = slot;
                }
                id
            }
            None => {
                let id = self.slots.len() as Id;
                self.slots.push(slot);
                Arc::make_mut(&mut self.generations).push(0);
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
        let slot = self.slots.get_mut(id as usize)?.take()?;
        if let Some(generation) = Arc::make_mut(&mut self.generations).get_mut(id as usize) {
            *generation = generation.wrapping_add(1);
        }
        Arc::make_mut(&mut self.free).push(id);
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

    /// Replaces what a computation read, moving it between the readers of the cells.
    pub(crate) fn record(
        &mut self,
        at: CompRef,
        cells: Vec<CellRef>,
        inputs: Arc<[Input]>,
        overridden: bool,
    ) {
        let old = match self.comp(at) {
            Some(comp) => comp.cells.clone(),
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
        let reads_environment = overridden || !inputs.is_empty();
        if reads_environment != self.environment_readers.contains(&at) {
            let readers = Arc::make_mut(&mut self.environment_readers);
            if reads_environment {
                readers.insert(at);
            } else {
                readers.remove(&at);
            }
        }
        if let Some(comp) = self.comp_mut(at) {
            comp.cells = cells;
            comp.inputs = inputs;
            comp.overridden = overridden;
            comp.mark = Mark::Clean;
        }
    }

    /// Forgets a computation that is being dropped: no cell names it any longer.
    pub(crate) fn forget(&mut self, at: CompRef, comp: &Comp) {
        for cell in &comp.cells {
            if let Some(cell) = self.cell_mut(*cell) {
                cell.readers.remove(&at);
            }
        }
        if comp.overridden || !comp.inputs.is_empty() {
            Arc::make_mut(&mut self.environment_readers).remove(&at);
        }
    }

    /// Marks every computation that read the environment to have its record checked.
    pub(crate) fn mark_environment(&mut self) {
        let readers: Vec<CompRef> = self.environment_readers.iter().copied().collect();
        for reader in readers {
            let overridden = self.comp(reader).is_some_and(|comp| comp.overridden);
            self.mark(reader, if overridden { Mark::Run } else { Mark::Check });
        }
    }
}
