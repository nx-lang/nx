//! Realized items: the content a host asks for, one item of a list at a time, the way a
//! virtualizing list view asks for its visible rows.
//!
//! <para>A realized item is one call of the function an element's template field holds, with one
//! item of the element's items field. It stands in the live tree under the template instance
//! that holds the element, as the root function stands under the root: its cells are the
//! function's parameters and its content is the block of the function's body. Everything below
//! it is tracked as anywhere else, so a flush updates it in place.</para>

use super::encode::{SOp, Sv};
use super::engine::{internal, Engine, Stream};
use super::identity::{signature, written, Step};
use super::live::{
    At, BlockKind, Cell, CellRef, Comp, CompRef, Ctx, FailedOn, FieldRef, Id, ItemKey, Kind, Live,
    Realized,
};
use super::meter::{Meter as _, Site, SiteKind, MAX_FUEL};
use super::options::{MAX_BATCH_CELLS, MAX_LIVE_ITEMS, MAX_LIVE_NODES};
use super::place::Spec;
use crate::error::{fail, NxIrRuntimeError, Result};
use crate::eval::{Caller, Cx, Machine};
use crate::module::{DeclarationKind, FunctionTypeParam, Type};
use crate::normalize::Path;
use crate::value::{key_cost, FunctionRef, Value};
use nx_value_stream::schema::Declared;
use nx_value_stream::wire::type_kind;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// The code of every refusal of `realize_item` that is about what the host named.
const ITEM: &str = "nx-session-item";

/// What a host names to realize an item.
#[derive(Debug, Clone)]
pub(crate) struct ItemRequest<'a> {
    pub node: u32,
    pub template: &'a str,
    pub items: &'a str,
    pub index: u32,
    pub item: &'a str,
    pub index_param: Option<&'a str>,
}

/// A realized item as the rebuild model holds it: where its element is, and what was asked.
#[derive(Debug, Clone)]
pub(crate) struct ItemSeed {
    pub item: u32,
    /// The identity path of the template instance that holds the element.
    pub path: Vec<Step>,
    pub tnode: u32,
    pub template: u32,
    pub items: u32,
    pub item_param: Arc<str>,
    pub index_param: Option<Arc<str>>,
    pub key: ItemKey,
    /// For an item whose failure dropped component state, what it had from outside its content
    /// when it failed: it stays empty only while a build finds the same.
    pub failed_on: Option<Arc<FailedOn>>,
    /// Where the item was held: it tells apart two items of one key in a list the session has
    /// not matched, which only a change of the list refuses.
    pub index: u32,
    depth: usize,
}

/// A function's parameters: each one's name, type, and whether it is content and optional.
type Params = Vec<(Arc<str>, Arc<Type>, bool, bool)>;

/// An element and two of its fields, found in the live tree.
struct Element {
    instance: Id,
    tnode: u32,
    node: u32,
    ns: u32,
    template: u32,
    items: u32,
    template_hole: u32,
    items_hole: u32,
    /// The parameters the template field's function type states.
    params: Option<Params>,
    /// Where the template field is declared, for a check against its types.
    declared: Cx,
}

/// Whether a failure bounds the whole call, and so fails a flush and not one item.
fn whole_call(error: &NxIrRuntimeError) -> bool {
    error.diagnostics.iter().any(|diagnostic| {
        diagnostic.limit.is_some_and(|limit| {
            limit.name == MAX_FUEL
                || limit.name == MAX_LIVE_NODES
                || limit.name == MAX_LIVE_ITEMS
                || limit.name == MAX_BATCH_CELLS
        })
    })
}

/// Whether a failure is a limit of the call, which a check returns as it is rather than as a
/// refusal of the value it checked.
fn hit_limit(error: &NxIrRuntimeError) -> bool {
    error
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.limit.is_some())
}

/// What keys the records of one type: the type that declares the key clause, and the names of
/// its key fields in written order.
#[derive(Debug)]
pub(crate) struct KeyInfo {
    declaring: (u32, u32),
    fields: Vec<Arc<str>>,
}

/// Feeds a key's value to a hasher: equal keys give equal hashes.
fn hash_key(value: &Value, state: &mut DefaultHasher) {
    match value {
        Value::Bool(value) => (0u8, value).hash(state),
        Value::Int(value) => (1u8, value).hash(state),
        Value::Float(value) => (2u8, value.to_bits()).hash(state),
        Value::Str(text) => (3u8, &**text).hash(state),
        Value::Seq(items) => {
            (4u8, items.len()).hash(state);
            for item in items.iter() {
                hash_key(item, state);
            }
        }
        other => {
            let mut text = String::new();
            signature(other, &mut text);
            (5u8, text).hash(state);
        }
    }
}

/// Whether two key values are one key, as a for block tells its rows' keys apart.
fn same_key(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Bool(left), Value::Bool(right)) => left == right,
        (Value::Int(left), Value::Int(right)) => left == right,
        (Value::Float(left), Value::Float(right)) => left.to_bits() == right.to_bits(),
        (Value::Str(left), Value::Str(right)) => left == right,
        (Value::Seq(left), Value::Seq(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right.iter())
                    .all(|(left, right)| same_key(left, right))
        }
        (Value::Bool(_) | Value::Int(_) | Value::Float(_) | Value::Str(_) | Value::Seq(_), _)
        | (_, Value::Bool(_) | Value::Int(_) | Value::Float(_) | Value::Str(_) | Value::Seq(_)) => {
            false
        }
        (left, right) => {
            let (mut first, mut second) = (String::new(), String::new());
            signature(left, &mut first);
            signature(right, &mut second);
            first == second
        }
    }
}

impl ItemKey {
    pub(crate) fn same(&self, other: &ItemKey) -> bool {
        self.hash == other.hash
            && self.declaring == other.declaring
            && same_key(&self.value, &other.value)
    }

    /// The key as text, for an identity path.
    pub(crate) fn text(&self) -> String {
        let mut text = match self.declaring {
            Some((module, declaration)) => format!("K{module}.{declaration}|"),
            None => String::from("P"),
        };
        signature(&self.value, &mut text);
        text
    }
}

fn params_of(params: &[FunctionTypeParam]) -> Params {
    params
        .iter()
        .map(|param| {
            (
                Arc::clone(&param.name),
                Arc::clone(&param.ty),
                param.is_content,
                param.is_optional,
            )
        })
        .collect()
}

impl Live {
    /// The realized items a rebuild builds again, outermost first and then by id.
    pub(crate) fn item_seeds(&self) -> Vec<ItemSeed> {
        let mut seeds: Vec<ItemSeed> = self
            .item_slots()
            .filter_map(|(_, slot)| {
                let slot = &slot;
                let realized = self.realized(*slot)?;
                if realized.releasing {
                    return None;
                }
                let instance = self.get(*slot)?.parent?;
                Some(ItemSeed {
                    item: realized.item,
                    path: self.path_of(instance, &[]),
                    tnode: realized.tnode,
                    template: realized.template,
                    items: realized.items,
                    item_param: Arc::clone(&realized.item_param),
                    index_param: realized.index_param.clone(),
                    key: realized.key.clone(),
                    failed_on: realized
                        .failed_on
                        .clone()
                        .filter(|_| realized.failed && realized.lost_state),
                    index: realized.index,
                    depth: realized.chain.len(),
                })
            })
            .collect();
        seeds.sort_by_key(|seed| (seed.depth, seed.item));
        seeds
    }
}

impl<'p> Engine<'p> {
    // ------------------------------------------------------------------------------ reading

    /// The values a hole's block holds, as its computations gave them.
    /// A construction held directly at a block position is the one value its leaf held.
    /// A slot with levels is level 0's held construction, whatever its own part is (D10).
    fn block_values(&self, live: &Live, id: Id, out: &mut Vec<Value>) {
        let block = live.block(id).filter(|_| live.levels(id).is_empty());
        let Some(block) = block else {
            if let Some(value) = self.held_value(live, live.outer(id)) {
                out.push(value);
            }
            return;
        };
        match &block.kind {
            BlockKind::Leaf { items } => out.extend(items.iter().map(|item| item.value.clone())),
            BlockKind::If { body, .. } | BlockKind::Provide { body, .. } => {
                if let Some(body) = body {
                    self.block_values(live, *body, out);
                }
            }
            BlockKind::Seq { elements } => {
                for element in elements {
                    self.block_values(live, *element, out);
                }
            }
            BlockKind::For { rows } => {
                for row in rows {
                    if let Some(body) = live.row(*row).and_then(|row| row.body) {
                        self.block_values(live, body, out);
                    }
                }
            }
        }
    }

    /// The values of stream hole `hole` of `instance`, as the last flush left them.
    fn hole_values(&self, instance: Id, hole: u32) -> Vec<Value> {
        let live = self.live.borrow();
        let mut out = Vec::new();
        if let Some(block) = live
            .instance(instance)
            .and_then(|found| found.holes.get(hole as usize).copied())
        {
            self.block_values(&live, block, &mut out);
        }
        out
    }

    /// The value at `position` of a block's content, without reading the others, or how many
    /// values the block holds when it has no such position.
    /// A construction held directly is one value, as [`Self::block_values`] reads it.
    fn block_value(
        &self,
        live: &Live,
        id: Id,
        position: usize,
    ) -> std::result::Result<Value, usize> {
        let block = live.block(id).filter(|_| live.levels(id).is_empty());
        let Some(block) = block else {
            return match live.held(id) {
                Some(_) if position == 0 => self.held_value(live, live.outer(id)).ok_or(0),
                Some(_) => Err(1),
                None => Err(0),
            };
        };
        let mut before = 0usize;
        let mut inner = |id: Id| match self.block_value(live, id, position.saturating_sub(before)) {
            Ok(value) if position >= before => Some(value),
            Ok(_) => None,
            Err(count) => {
                before = before.saturating_add(count);
                None
            }
        };
        match &block.kind {
            BlockKind::Leaf { items } => {
                return match items.get(position) {
                    Some(item) => Ok(item.value.clone()),
                    None => Err(items.len()),
                };
            }
            BlockKind::If { body, .. } | BlockKind::Provide { body, .. } => {
                if let Some(found) = body.and_then(&mut inner) {
                    return Ok(found);
                }
            }
            BlockKind::Seq { elements } => {
                for element in elements {
                    if let Some(found) = inner(*element) {
                        return Ok(found);
                    }
                }
            }
            BlockKind::For { rows } => {
                for row in rows {
                    let body = live.row(*row).and_then(|row| row.body);
                    if let Some(found) = body.and_then(&mut inner) {
                        return Ok(found);
                    }
                }
            }
        }
        Err(before)
    }

    /// The value at `position` of stream hole `hole` of `instance`, or the hole's length.
    fn hole_value_at(
        &self,
        instance: Id,
        hole: u32,
        position: usize,
    ) -> std::result::Result<Value, usize> {
        let live = self.live.borrow();
        match live
            .instance(instance)
            .and_then(|found| found.holes.get(hole as usize).copied())
        {
            Some(block) => self.block_value(&live, block, position),
            None => Err(0),
        }
    }

    /// The function a template hole holds, when it holds exactly one.
    fn template_function(&self, instance: Id, hole: u32) -> Option<Arc<FunctionRef>> {
        match (
            self.hole_value_at(instance, hole, 0),
            self.hole_value_at(instance, hole, 1),
        ) {
            (Ok(Value::Function(function)), Err(_)) => Some(function),
            _ => None,
        }
    }

    /// The instance and stream node whose wire id is `node`.
    fn node_at(&self, node: u32) -> Option<(Id, u32, Arc<Stream>)> {
        let live = self.live.borrow();
        let id = live.owner(node)?;
        let instance = live.instance(id)?;
        let Stream::Template(info) = &*instance.stream else {
            return None;
        };
        let offset = node.checked_sub(instance.base)?;
        let tnode = info
            .offsets
            .iter()
            .position(|found| *found == Some(offset))?;
        Some((id, tnode as u32, Arc::clone(&instance.stream)))
    }

    /// The element `tnode` of `instance` with its fields `template` and `items`, by name.
    fn element_of(
        &self,
        instance: Id,
        tnode: u32,
        stream: &Stream,
        template: &str,
        items: &str,
    ) -> Result<Element> {
        let Stream::Template(info) = stream else {
            return internal("A template instance has no stream template.");
        };
        let Some(found) = info.template.tnodes.get(tnode as usize) else {
            return internal("A stream template has no such node.");
        };
        let (template_field, items_field) = {
            let schema = self.schema.borrow();
            let ty = schema.get(found.ty);
            if ty.kind != type_kind::ELEMENT && ty.kind != type_kind::EXTERNAL_COMPONENT {
                return fail(ITEM, format!("The node is a {}, not an element.", ty.name));
            }
            let field = |name: &str| match ty.field_index(name) {
                Some(index) => Ok(index),
                None => fail(ITEM, format!("{} has no field '{name}'.", ty.name)),
            };
            (field(template)?, field(items)?)
        };
        let hole = |field: u32, name: &str| match info
            .template
            .holes
            .iter()
            .position(|hole| hole.tnode == tnode && hole.field == field)
        {
            Some(hole) => Ok(hole as u32),
            None => fail(
                ITEM,
                format!("The field '{name}' is not set by an expression."),
            ),
        };
        let (template_hole, items_hole) =
            (hole(template_field, template)?, hole(items_field, items)?);
        let Some(at): Option<FieldRef> = info
            .holes
            .get(template_hole as usize)
            .and_then(|hole| hole.field)
        else {
            return fail(
                ITEM,
                format!("The field '{template}' has no declared type."),
            );
        };
        let (field, _, _) = self.field(at)?;
        let ty: &Type = match &*field.ty {
            Type::Seq { item, .. } => item,
            ty => ty,
        };
        let Type::Function(params) = ty else {
            return fail(
                ITEM,
                format!("The field '{template}' is not declared with a function type."),
            );
        };
        let node = {
            let live = self.live.borrow();
            let base = live.instance(instance).map_or(0, |found| found.base);
            match info.offsets.get(tnode as usize) {
                Some(Some(offset)) => base.saturating_add(*offset),
                _ => return internal("An element with a hole has no id."),
            }
        };
        Ok(Element {
            instance,
            tnode,
            node,
            ns: info
                .child_ns
                .get(tnode as usize)
                .copied()
                .unwrap_or(nx_value_stream::wire::namespace::HTML),
            template: template_field,
            items: items_field,
            template_hole,
            items_hole,
            params: params.as_deref().map(params_of),
            declared: Cx {
                module: at.module,
                declaration: at.declaration,
                depth: 0,
            },
        })
    }

    // --------------------------------------------------------------------------------- keys

    /// What keys records named `name`, as a list whose template is declared in `module` sees
    /// the type: looked up once for each type in a call.
    fn key_info(&self, module: u32, name: &Arc<str>) -> Option<Arc<KeyInfo>> {
        if let Some(found) = self.item_keys.borrow().get(&(module, Arc::clone(name))) {
            return found.clone();
        }
        let describe = |(found, shape): (u32, &crate::module::Shape)| {
            let linked = self.program.linked(found)?;
            let declaration = linked.module.declaration(shape.declaration)?;
            let DeclarationKind::Record(decl) = &declaration.kind else {
                return None;
            };
            if decl.key_fields.is_empty() {
                return None;
            }
            // The type that declares the clause: the farthest base that carries it.
            let mut declaring = (found, shape.declaration);
            for base in decl.bases.iter() {
                if let Ok((base_module, base_index, base_decl)) = self.program.resolve(found, base)
                {
                    if let DeclarationKind::Record(base_decl) = &base_decl.kind {
                        if !base_decl.key_fields.is_empty() {
                            declaring = (base_module, base_index);
                        }
                    }
                }
            }
            let fields = decl
                .key_fields
                .iter()
                .filter_map(|field| decl.fields.get(*field as usize))
                .map(|field| Arc::clone(&field.name))
                .collect();
            Some((found, Arc::new(KeyInfo { declaring, fields })))
        };
        // A record value carries its type's name and no module. Of two modules that declare
        // the name, the template's own module is taken first.
        let mut first = None;
        let mut own = None;
        for (found, info) in self.program.shapes(name).filter_map(describe) {
            if found == module {
                own = Some(info);
                break;
            }
            first.get_or_insert(info);
        }
        let info = own.or(first);
        self.item_keys
            .borrow_mut()
            .insert((module, Arc::clone(name)), info.clone());
        info
    }

    /// An item's key: the record type that declares its key clause with the values of the key
    /// fields, or its position. Computing it is one `key` event. `element` is the element's
    /// stream node and its template and items fields, which the key's hash covers.
    fn item_key(
        &self,
        machine: &Machine<'p>,
        cx: Cx,
        node: u32,
        element: (u32, u32, u32),
        item: &Value,
        position: usize,
    ) -> Result<ItemKey> {
        let item = self.forced(machine, item.clone())?;
        let keyed = match &item {
            Value::Record(record) => record
                .type_name
                .as_ref()
                .and_then(|name| self.key_info(cx.module, name))
                .map(|info| {
                    let values: Vec<Value> = info
                        .fields
                        .iter()
                        .map(|field| record.get(field).cloned().unwrap_or_else(Value::empty))
                        .collect();
                    (info.declaring, values)
                }),
            _ => None,
        };
        let (declaring, value) = match keyed {
            Some((declaring, values)) => {
                let key = match values.len() {
                    1 => values.into_iter().next().unwrap_or_else(Value::empty),
                    _ => Value::seq(values),
                };
                (Some(declaring), self.forced(machine, key)?)
            }
            None => (None, Value::Int(position as i64)),
        };
        let site = Site::new(cx.module, SiteKind::Function, cx.declaration);
        let units = key_cost(&value);
        machine.metered(cx, Some(node), |meter| meter.key(site, units))?;
        let mut state = DefaultHasher::new();
        (element, declaring).hash(&mut state);
        hash_key(&value, &mut state);
        Ok(ItemKey {
            declaring,
            value,
            hash: state.finish(),
        })
    }

    /// The realized item of `instance` that has `key`, when one is held and not released.
    fn keyed_item(&self, instance: Id, key: &ItemKey) -> Option<Id> {
        let live = self.live.borrow();
        let keyed = &live.instance(instance)?.keyed;
        let from = keyed.partition_point(|(hash, _)| *hash < key.hash);
        keyed
            .get(from..)?
            .iter()
            .take_while(|(hash, _)| *hash == key.hash)
            .map(|(_, slot)| *slot)
            .find(|slot| {
                live.realized(*slot)
                    .is_some_and(|realized| !realized.releasing && realized.key.same(key))
            })
    }

    /// Enters realized item `slot` in the tables of its instance and of the session.
    fn index_item(&self, instance: Id, item: u32, hash: u64, slot: Id) {
        let mut live = self.live.borrow_mut();
        live.hold_item(item, slot);
        if let Some(found) = live.instance_mut(instance) {
            let at = found.realized.partition_point(|(held, _)| *held < item);
            found.realized.insert(at, (item, slot));
            let at = found.keyed.partition_point(|(held, _)| *held < hash);
            found.keyed.insert(at, (hash, slot));
        }
    }

    /// Takes realized item `slot` out of its instance's tables.
    fn unindex_item(&self, slot: Id) {
        let mut live = self.live.borrow_mut();
        let Some(parent) = live.get(slot).and_then(|found| found.parent) else {
            return;
        };
        let Some((item, hash)) = live
            .realized(slot)
            .map(|realized| (realized.item, realized.key.hash))
        else {
            return;
        };
        if let Some(instance) = live.instance_mut(parent) {
            let at = instance.realized.partition_point(|(held, _)| *held < item);
            if instance.realized.get(at).is_some_and(|held| held.1 == slot) {
                instance.realized.remove(at);
            }
            let from = instance.keyed.partition_point(|(held, _)| *held < hash);
            let found = instance
                .keyed
                .get(from..)
                .and_then(|rest| rest.iter().position(|held| held.1 == slot));
            if let Some(found) = found {
                instance.keyed.remove(from.saturating_add(found));
            }
        }
    }

    fn duplicate_item_key<T>(
        &self,
        machine: &Machine<'p>,
        cx: Cx,
        node: u32,
        key: &Value,
        first: usize,
        second: usize,
    ) -> Result<T> {
        let mut text = String::new();
        written(key, &mut text);
        machine.fail(
            cx,
            node,
            "nx-ir-duplicate-key",
            format!(
                "The items at {first} and {second} of this list have the key {text}, which is \
                 the key of their type. Realized items are matched by key, so a key must not \
                 repeat."
            ),
        )
    }

    // ----------------------------------------------------------------------------- building

    /// Binds a function's parameters for an item: the cells of the item's scope, and which of
    /// them hold the item and the index.
    #[allow(clippy::type_complexity)]
    fn bind_item(
        &self,
        machine: &Machine<'p>,
        function: &FunctionRef,
        item_param: &str,
        index_param: Option<&str>,
        item: Value,
        index: u32,
    ) -> Result<(u32, u32, Vec<(u32, Cell)>, Option<u32>, Option<u32>)> {
        let (module, declaration) = machine.resolve_function(function, &"the template field")?;
        let (name, decl) = machine.function(module, declaration)?;
        let cx = Cx {
            module,
            declaration,
            depth: 0,
        };
        let positional: Vec<Option<Value>> = decl
            .params
            .iter()
            .map(|param| {
                if &*param.name == item_param {
                    Some(item.clone())
                } else if Some(&*param.name) == index_param {
                    Some(Value::Int(i64::from(index)))
                } else {
                    None
                }
            })
            .collect();
        let site = Site::new(module, SiteKind::Function, declaration);
        let outer = self.metering().enter(site);
        let frame = machine.bind_parameters(cx, name, decl, positional, Caller::Program);
        self.metering().enter(outer);
        let cells: Vec<(u32, Cell)> = frame?
            .into_iter()
            .enumerate()
            .filter_map(|(slot, value)| value.map(|value| (slot as u32, Cell::new(value))))
            .collect();
        let arg = |wanted: Option<&str>| {
            let slot = decl
                .params
                .iter()
                .position(|param| Some(&*param.name) == wanted)?;
            cells
                .iter()
                .position(|(found, _)| *found as usize == slot)
                .map(|position| position as u32)
        };
        let (item_arg, index_arg) = (arg(Some(item_param)), arg(index_param));
        Ok((module, declaration, cells, item_arg, index_arg))
    }

    /// Builds the content of realized item `id`: the block of its function's body.
    fn build_item(&self, machine: &Machine<'p>, id: Id) -> Result<()> {
        let (module, declaration, ns) = match self.live.borrow().realized(id) {
            Some(realized) => (realized.module, realized.declaration, realized.ns),
            None => return internal("A realized item is gone."),
        };
        let body = machine.function(module, declaration)?.1.body;
        let block = self.new_block(
            id,
            Spec {
                module,
                declaration,
                node: body,
                site: Some(Site::new(module, SiteKind::Node, body)),
                within: Some(Site::new(module, SiteKind::Function, declaration)),
                body: true,
                ctx: Ctx {
                    hint: Declared::Any,
                    ns,
                    field: None,
                    result: Some((module, declaration)),
                    items: false,
                },
            },
        );
        if let Some(realized) = self.live.borrow_mut().realized_mut(id) {
            realized.body = Some(block);
        }
        self.fill(machine, block)
    }

    /// Checks what the host named against the function type and the item, and returns the
    /// item's value.
    fn admit(
        &self,
        machine: &Machine<'p>,
        element: &Element,
        function: &FunctionRef,
        request: &ItemRequest<'_>,
        item: &Value,
    ) -> Result<()> {
        if request.index_param == Some(request.item) {
            return fail(
                ITEM,
                format!(
                    "The item and the index are both bound to '{}'.",
                    request.item
                ),
            );
        }
        // A function reference type states no parameters: the function's own stand for them.
        let own;
        let params = match &element.params {
            Some(params) => params,
            None => {
                let (module, declaration) =
                    machine.resolve_function(function, &"the template field")?;
                own = machine
                    .function(module, declaration)?
                    .1
                    .params
                    .iter()
                    .map(|param| {
                        (
                            Arc::clone(&param.name),
                            Arc::clone(&param.ty),
                            param.is_content,
                            param.is_optional || param.default.is_some(),
                        )
                    })
                    .collect();
                &own
            }
        };
        let find = |name: &str| match params.iter().find(|(found, ..)| &**found == name) {
            Some(param) => Ok(param),
            None => fail(
                ITEM,
                format!("The template's function type has no parameter '{name}'."),
            ),
        };
        let item_param = find(request.item)?;
        if item_param.2 {
            return fail(ITEM, format!("'{}' is a content parameter.", request.item));
        }
        if let Some(name) = request.index_param {
            let index = find(name)?;
            let label = format!("parameter '{name}'");
            if let Err(error) = machine.normalize(
                element.declared,
                &index.1,
                Value::Int(i64::from(request.index)),
                &Path::Root(&label),
            ) {
                // A limit the check ran into is the call's failure, not the parameter's.
                if hit_limit(&error) {
                    return Err(error);
                }
                return fail(
                    ITEM,
                    format!("The parameter '{name}' does not take an int."),
                );
            }
        }
        if let Some((name, ..)) = params.iter().find(|(name, _, _, optional)| {
            !optional && &**name != request.item && Some(&**name) != request.index_param
        }) {
            return fail(
                ITEM,
                format!("The template's function type requires the parameter '{name}'."),
            );
        }
        let label = format!("parameter '{}'", request.item);
        if let Err(error) = machine.normalize(
            element.declared,
            &item_param.1,
            item.clone(),
            &Path::Root(&label),
        ) {
            // A limit the check ran into is the call's failure, not the parameter's.
            if hit_limit(&error) {
                return Err(error);
            }
            return fail(ITEM, error.to_string());
        }
        Ok(())
    }

    /// Realizes an item for a host. Returns the item's id and whether it is a new one.
    pub(crate) fn realize_item(
        &self,
        machine: &Machine<'p>,
        request: &ItemRequest<'_>,
    ) -> Result<(u32, bool)> {
        let Some((instance, tnode, stream)) = self.node_at(request.node) else {
            return fail(
                ITEM,
                format!("Node {} is not a live element.", request.node),
            );
        };
        let element = self.element_of(instance, tnode, &stream, request.template, request.items)?;
        let id = self.realize_in(machine, &element, request, None, true)?;
        match id {
            (item, Some(slot)) => {
                self.mark_slot(slot);
                Ok((item, true))
            }
            (item, None) => Ok((item, false)),
        }
    }

    /// Realizes an item of `element`. With `pending` its creation ops wait for the next flush;
    /// without, they are the call's own. Returns the item's id, and its slot when it is new.
    fn realize_in(
        &self,
        machine: &Machine<'p>,
        element: &Element,
        request: &ItemRequest<'_>,
        id: Option<u32>,
        pending: bool,
    ) -> Result<(u32, Option<Id>)> {
        let Some(function) = self.template_function(element.instance, element.template_hole) else {
            return fail(
                ITEM,
                format!("The field '{}' holds no function.", request.template),
            );
        };
        let item = match self.hole_value_at(
            element.instance,
            element.items_hole,
            request.index as usize,
        ) {
            Ok(item) => item,
            Err(count) => {
                return fail(
                    ITEM,
                    format!(
                        "Index {} is outside the {count} items of '{}'.",
                        request.index, request.items
                    ),
                );
            }
        };
        self.admit(machine, element, &function, request, &item)?;
        let (module, declaration, args, item_arg, index_arg) = self.bind_item(
            machine,
            &function,
            request.item,
            request.index_param,
            item.clone(),
            request.index,
        )?;
        let cx = Cx {
            module,
            declaration,
            depth: 0,
        };
        let body = machine.function(module, declaration)?.1.body;
        let key = self.item_key(
            machine,
            cx,
            body,
            (element.tnode, element.template, element.items),
            &item,
            request.index as usize,
        )?;
        // An item of the same key is the same item.
        let held = self.keyed_item(element.instance, &key).and_then(|slot| {
            self.live
                .borrow()
                .realized(slot)
                .map(|realized| (realized.item, realized.index))
        });
        if let Some((held, index)) = held {
            if index == request.index {
                return Ok((held, None));
            }
            return self.duplicate_item_key(
                machine,
                cx,
                body,
                &key.value,
                index as usize,
                request.index as usize,
            );
        }
        let (item_id, chain) = {
            let live = self.live.borrow();
            let item_id = id.unwrap_or_else(|| live.free_item());
            let mut chain = vec![item_id];
            let mut at = Some(element.instance);
            while let Some(slot) = at.and_then(|id| live.get(id)) {
                if let Kind::Realized(above) = &slot.kind {
                    chain.push(above.item);
                }
                at = slot.parent;
            }
            chain.reverse();
            (item_id, chain)
        };
        let hash = key.hash;
        let slot = self.live.borrow_mut().insert(
            Some(element.instance),
            Kind::Realized(Arc::new(Realized {
                item: item_id,
                tnode: element.tnode,
                node: element.node,
                template: element.template,
                items: element.items,
                template_hole: element.template_hole,
                items_hole: element.items_hole,
                item_param: Arc::from(request.item),
                index_param: request.index_param.map(Arc::from),
                function,
                module,
                declaration,
                key,
                index: request.index,
                args,
                item_arg,
                index_arg,
                body: None,
                ns: element.ns,
                chain: chain.into(),
                pending: None,
                written: false,
                releasing: false,
                failed: false,
                lost_state: false,
                failed_on: None,
                dirty: false,
                comp: Comp::default(),
            })),
        );
        self.index_item(element.instance, item_id, hash, slot);
        let first = self.ops.borrow().len();
        self.build_item(machine, slot)?;
        if pending {
            let ops = self.ops.borrow_mut().split_off(first);
            if let Some(realized) = self.live.borrow_mut().realized_mut(slot) {
                realized.pending = Some(Arc::new(ops));
            }
        }
        Ok((item_id, Some(slot)))
    }

    /// Takes a host's release of an item: the next flush drops it. Returns whether the session
    /// holds the item.
    pub(crate) fn release_item(&self, item: u32) -> bool {
        let mut live = self.live.borrow_mut();
        let Some(slot) = live.item_slot(item) else {
            return false;
        };
        match live.realized_mut(slot) {
            Some(realized) if !realized.releasing => realized.releasing = true,
            _ => return false,
        }
        self.journaled.borrow_mut().mark_slot(&live, slot);
        true
    }

    // ------------------------------------------------------------------------------ the flush

    /// Runs `work`, and when it fails with anything but a guard of the whole call, puts the
    /// tree and the batch back as they were and returns the failure. The node runs the work
    /// took stay taken until the batch is written.
    fn guarded<T>(
        &self,
        work: impl FnOnce() -> Result<T>,
    ) -> Result<std::result::Result<T, NxIrRuntimeError>> {
        // The tables and the marks are no part of the snapshot: what the step writes to them
        // is journaled, and undone back to here.
        super::probe::guard();
        let snapshot = self.live.borrow().clone();
        let undo = self.journaled.borrow().position();
        let touched = self.touched_log.borrow().len();
        let marks = (
            self.ops.borrow().len(),
            self.frees.borrow().len(),
            self.released.borrow().len(),
            self.links.borrow().len(),
            self.item_index.borrow().len(),
            self.item_release.borrow().len(),
            self.taken.borrow().len(),
            self.item_failures.borrow().len(),
            self.placing.borrow().len(),
        );
        match work() {
            Ok(value) => Ok(Ok(value)),
            Err(error) if whole_call(&error) => Err(error),
            Err(error) => {
                self.journaled.borrow_mut().undo_to(undo);
                let runs = Arc::clone(&self.live.borrow().runs);
                let kept = Arc::clone(&self.live.borrow().kept);
                {
                    let mut live = self.live.borrow_mut();
                    *live = snapshot;
                    live.runs = runs;
                    live.kept = kept;
                }
                let undone = self.touched_log.borrow_mut().split_off(touched);
                for entry in undone {
                    self.touched.borrow_mut().remove(&entry);
                }
                self.ops.borrow_mut().truncate(marks.0);
                self.frees.borrow_mut().truncate(marks.1);
                self.released.borrow_mut().truncate(marks.2);
                self.links.borrow_mut().truncate(marks.3);
                self.item_index.borrow_mut().truncate(marks.4);
                self.item_release.borrow_mut().truncate(marks.5);
                let taken = self.taken.borrow_mut().split_off(marks.6);
                self.orphans.borrow_mut().extend(taken);
                self.item_failures.borrow_mut().truncate(marks.7);
                self.placing.borrow_mut().truncate(marks.8);
                Ok(Err(error))
            }
        }
    }

    /// Empties realized item `id`, whose content failed, and reports the failure. The item
    /// stays realized, and waits on its cells and on the environment of its position.
    fn fail_item(&self, machine: &Machine<'p>, id: Id, error: NxIrRuntimeError) {
        let overrides = self.environment_of(At::own(id), false);
        // The state of a component in the content goes with the content.
        let lost_state = {
            let mut below: Vec<Id> = self.children(id);
            let mut found = false;
            while let Some(slot) = below.pop() {
                let live = self.live.borrow();
                if live.component(slot).is_some() || !live.levels(slot).is_empty() {
                    found = true;
                    break;
                }
                below.extend(self.children(slot));
            }
            found
        };
        let found = {
            let mut live = self.live.borrow_mut();
            live.realized_mut(id).map(|realized| {
                realized.pending = None;
                let was = realized.failed;
                realized.failed = true;
                realized.lost_state = lost_state;
                realized.failed_on = Some(Arc::new(FailedOn {
                    item: realized
                        .item_arg
                        .and_then(|arg| realized.args.get(arg as usize))
                        .map(|(_, cell)| cell.value.clone()),
                    index: realized.index_arg.map(|_| realized.index),
                    function: Arc::clone(&realized.function),
                    overrides,
                    root: machine.options.environment.clone(),
                }));
                // A host that holds the item empty already is told nothing.
                realized.dirty = !(was && realized.written);
                (
                    realized.item,
                    realized.body.take(),
                    realized.written,
                    realized.args.len(),
                    std::mem::take(&mut realized.comp),
                )
            })
        };
        let Some((item, body, written, cells, comp)) = found else {
            return;
        };
        let at = CompRef { slot: id, index: 0 };
        self.forget(at, &comp);
        if let Some(body) = body {
            self.drop_block(body, written);
        }
        let cells = (0..cells as u32)
            .map(|index| CellRef::Param(id, index))
            .collect();
        self.clear_mark(at);
        self.live
            .borrow_mut()
            .record(at, cells, Arc::from(Vec::new()), true, false);
        self.item_failures.borrow_mut().push((item, error));
    }

    /// Builds realized item `id` again from nothing, with `function` when the template field
    /// holds another: the same id, and none of the state it had.
    fn rebuild_item(
        &self,
        machine: &Machine<'p>,
        id: Id,
        function: Option<Arc<FunctionRef>>,
    ) -> Result<()> {
        let found = {
            let mut live = self.live.borrow_mut();
            let instance = live.get(id).and_then(|slot| slot.parent);
            live.realized_mut(id).map(|realized| {
                realized.pending = None;
                (
                    instance,
                    realized.body.take(),
                    realized.written,
                    std::mem::take(&mut realized.comp),
                    Arc::clone(&realized.item_param),
                    realized.index_param.clone(),
                    realized.items_hole,
                    realized.index,
                )
            })
        };
        let Some((instance, body, written, comp, item_param, index_param, items_hole, index)) =
            found
        else {
            return Ok(());
        };
        self.forget(CompRef { slot: id, index: 0 }, &comp);
        if let Some(body) = body {
            self.drop_block(body, written);
        }
        let built = self.guarded(|| {
            if let (Some(function), Some(instance)) = (&function, instance) {
                let Some(item) = self
                    .hole_values(instance, items_hole)
                    .get(index as usize)
                    .cloned()
                else {
                    return internal("A realized item has no item.");
                };
                let (module, declaration, args, item_arg, index_arg) = self.bind_item(
                    machine,
                    function,
                    &item_param,
                    index_param.as_deref(),
                    item,
                    index,
                )?;
                if let Some(realized) = self.live.borrow_mut().realized_mut(id) {
                    realized.function = Arc::clone(function);
                    realized.module = module;
                    realized.declaration = declaration;
                    realized.args = args;
                    realized.item_arg = item_arg;
                    realized.index_arg = index_arg;
                }
            }
            self.build_item(machine, id)
        })?;
        match built {
            Ok(()) => {
                if let Some(realized) = self.live.borrow_mut().realized_mut(id) {
                    realized.failed = false;
                    realized.lost_state = false;
                    realized.dirty = true;
                }
            }
            Err(error) => {
                // The function is the new one even when its first build fails.
                if let Some(function) = function {
                    if let Some(realized) = self.live.borrow_mut().realized_mut(id) {
                        realized.function = function;
                    }
                }
                self.fail_item(machine, id, error);
            }
        }
        Ok(())
    }

    /// Drops realized item `slot` now and writes its release.
    fn release_now(&self, slot: Id) {
        self.unindex_item(slot);
        self.drop_block(slot, true);
    }

    /// What dropping a realized item's slot leaves to do: its record, its content, and its
    /// release when a batch has realized it. A released item's nested items go first.
    pub(crate) fn drop_realized(&self, id: Id, realized: Realized) {
        self.live.borrow_mut().let_item(realized.item, id);
        self.forget(CompRef { slot: id, index: 0 }, &realized.comp);
        if let Some(body) = realized.body {
            self.drop_block(body, realized.written);
        }
        if realized.written {
            self.item_release.borrow_mut().push(realized.chain);
        }
    }

    /// Releases every realized item with no op, for a reset.
    pub(crate) fn drop_items(&self) {
        loop {
            let next = self.live.borrow().item_slots().next();
            let Some((_, slot)) = next else {
                break;
            };
            self.release_now(slot);
        }
        self.item_index.borrow_mut().clear();
        self.item_release.borrow_mut().clear();
    }

    /// The realized items of instance `id`: drops those the host released, matches the rest to
    /// the items and the template their element holds now, and visits each in ascending id.
    pub(crate) fn visit_items(&self, machine: &Machine<'p>, id: Id) -> Result<()> {
        let items: Vec<Id> = match self.live.borrow().instance(id) {
            Some(instance) if !instance.realized.is_empty() => {
                instance.realized.iter().map(|(_, slot)| *slot).collect()
            }
            _ => return Ok(()),
        };
        for slot in &items {
            let releasing = self
                .live
                .borrow()
                .realized(*slot)
                .is_some_and(|realized| realized.releasing);
            if releasing {
                self.release_now(*slot);
            }
        }
        self.match_items(machine, id)?;
        let items: Vec<Id> = match self.live.borrow().instance(id) {
            Some(instance) => instance.realized.iter().map(|(_, slot)| *slot).collect(),
            None => return Ok(()),
        };
        for slot in items {
            self.visit_item(machine, slot)?;
        }
        Ok(())
    }

    /// Matches the realized items of instance `id` to what their elements hold after the
    /// instance's own computations ran: a new function builds each again, and new items are
    /// matched by key.
    fn match_items(&self, machine: &Machine<'p>, id: Id) -> Result<()> {
        // Each element with items, by its stream node and fields.
        let mut groups: Vec<(u32, u32, u32, Vec<Id>)> = Vec::new();
        {
            let live = self.live.borrow();
            let Some(instance) = live.instance(id) else {
                return Ok(());
            };
            for (_, slot) in &instance.realized {
                let Some(realized) = live.realized(*slot) else {
                    continue;
                };
                let key = (realized.tnode, realized.template, realized.items);
                match groups
                    .iter_mut()
                    .find(|(tnode, template, items, _)| (*tnode, *template, *items) == key)
                {
                    Some(group) => group.3.push(*slot),
                    None => groups.push((key.0, key.1, key.2, vec![*slot])),
                }
            }
        }
        for (_, template, items, slots) in groups {
            let Some((node, template_hole, items_hole)) = slots.first().and_then(|slot| {
                self.live
                    .borrow()
                    .realized(*slot)
                    .map(|realized| (realized.node, realized.template_hole, realized.items_hole))
            }) else {
                continue;
            };
            let (template_changed, items_changed) = {
                let touched = self.touched.borrow();
                (
                    touched.contains(&(node, template)),
                    touched.contains(&(node, items)),
                )
            };
            if !template_changed && !items_changed {
                continue;
            }
            let mut slots = slots;
            if items_changed {
                slots = self.match_keys_of(machine, items_hole, id, slots)?;
            }
            if template_changed {
                let function = self.template_function(id, template_hole);
                for slot in slots {
                    let held = self
                        .live
                        .borrow()
                        .realized(slot)
                        .map(|realized| Arc::clone(&realized.function));
                    match (&function, held) {
                        (Some(function), Some(held)) if **function != *held => {
                            self.rebuild_item(machine, slot, Some(Arc::clone(function)))?;
                        }
                        // A field that holds no function any more has no items.
                        (None, Some(_)) => self.release_now(slot),
                        _ => {}
                    }
                }
            }
        }
        Ok(())
    }

    /// Matches the realized items `slots` of one element to its new items by key. Returns the
    /// items kept.
    fn match_keys_of(
        &self,
        machine: &Machine<'p>,
        items_hole: u32,
        instance: Id,
        slots: Vec<Id>,
    ) -> Result<Vec<Id>> {
        let Some((module, declaration, element)) = slots.first().and_then(|slot| {
            self.live.borrow().realized(*slot).map(|realized| {
                (
                    realized.module,
                    realized.declaration,
                    (realized.tnode, realized.template, realized.items),
                )
            })
        }) else {
            return Ok(slots);
        };
        let cx = Cx {
            module,
            declaration,
            depth: 0,
        };
        let body = machine.function(module, declaration)?.1.body;
        let values = self.hole_values(instance, items_hole);
        // Each key's last position by its hash, and for each position the one before it with
        // the same hash.
        let mut keys: Vec<ItemKey> = Vec::with_capacity(values.len());
        let mut by_hash: HashMap<u64, usize> = HashMap::with_capacity(values.len());
        let mut before: Vec<Option<usize>> = Vec::with_capacity(values.len());
        let position_of = |keys: &[ItemKey], before: &[Option<usize>], from, key: &ItemKey| {
            let mut at: Option<usize> = from;
            while let Some(position) = at {
                if keys.get(position).is_some_and(|found| found.same(key)) {
                    return Some(position);
                }
                at = before.get(position).copied().flatten();
            }
            None
        };
        for (position, value) in values.iter().enumerate() {
            let key = self.item_key(machine, cx, body, element, value, position)?;
            let earlier = by_hash.insert(key.hash, position);
            if let Some(first) = position_of(&keys, &before, earlier, &key) {
                return self.duplicate_item_key(machine, cx, body, &key.value, first, position);
            }
            keys.push(key);
            before.push(earlier);
        }
        let mut kept = Vec::with_capacity(slots.len());
        for slot in slots {
            let found = self.live.borrow().realized(slot).map(|realized| {
                (
                    by_hash.get(&realized.key.hash).copied(),
                    realized.key.clone(),
                    realized.index,
                    realized.item,
                    realized.item_arg,
                    realized.index_arg,
                    realized.written,
                    realized.module,
                    realized.declaration,
                )
            });
            let Some((from, key, index, item, item_arg, index_arg, written, module, declaration)) =
                found
            else {
                continue;
            };
            let Some(position) = position_of(&keys, &before, from, &key) else {
                self.release_now(slot);
                continue;
            };
            kept.push(slot);
            let Some(value) = values.get(position).cloned() else {
                continue;
            };
            if position as u32 != index {
                if let Some(realized) = self.live.borrow_mut().realized_mut(slot) {
                    realized.index = position as u32;
                }
                if written {
                    self.item_index.borrow_mut().push(SOp::ItemIndex {
                        item,
                        index: position as u32,
                    });
                }
            }
            // The item is checked as the call's boundary checks an argument, before any cell
            // is written: one the parameter does not admit fails the item alone.
            let raw = value.clone();
            let admitted = match item_arg {
                Some(arg) => {
                    let (name, decl) = machine.function(module, declaration)?;
                    let cx = Cx {
                        module,
                        declaration,
                        depth: 0,
                    };
                    let Some(param) = self
                        .live
                        .borrow()
                        .realized(slot)
                        .and_then(|realized| realized.args.get(arg as usize).map(|(slot, _)| *slot))
                        .and_then(|slot| decl.params.get(slot as usize))
                    else {
                        return internal("A realized item's parameter is gone.");
                    };
                    let label = format!("parameter '{}' of '{name}'", param.name);
                    match machine.normalize(cx, &param.ty, value, &Path::Root(&label)) {
                        Ok(value) => Ok(Some(value)),
                        Err(error) if whole_call(&error) => return Err(error),
                        Err(error) => Err(error),
                    }
                }
                None => Ok(None),
            };
            // The cells take the item and the index whether or not the item is admitted, so
            // a failed item is marked exactly when one of the two is another value.
            let refused = admitted.as_ref().err().cloned();
            if let Some(arg) = item_arg {
                let value = admitted.ok().flatten().unwrap_or(raw);
                self.write(machine, CellRef::Param(slot, arg), value)?;
            }
            if let Some(arg) = index_arg {
                self.write(
                    machine,
                    CellRef::Param(slot, arg),
                    Value::Int(position as i64),
                )?;
            }
            if let Some(error) = refused {
                self.fail_item(machine, slot, error);
                self.mark_slot(slot);
            }
        }
        Ok(kept)
    }

    /// Visits realized item `id`: writes the ops that create it when no batch has, runs what is
    /// marked in its content, builds it again when it failed and something it waits on
    /// changed, and writes its content whole when an item of it changed.
    pub(crate) fn visit_item(&self, machine: &Machine<'p>, id: Id) -> Result<()> {
        let at = CompRef { slot: id, index: 0 };
        let (failed, runs) = {
            let live = self.live.borrow();
            let mut tables = self.journaled.borrow_mut();
            // An item its element's matching built again or emptied is written though nothing
            // in it is marked.
            let dirty = live.realized(id).is_some_and(|realized| realized.dirty);
            let runs = tables.marks().is_below(id);
            if live.get(id).is_none() || !(tables.marks().is_marked(id) || runs || dirty) {
                return Ok(());
            }
            tables.clear_marked(id);
            (
                live.realized(id).is_some_and(|realized| realized.failed),
                runs,
            )
        };
        let heal = self.take_mark(machine, at)?;
        if failed {
            if heal {
                // The parameters are bound again: the failure may have been in binding them.
                let function = self
                    .live
                    .borrow()
                    .realized(id)
                    .map(|realized| Arc::clone(&realized.function));
                self.rebuild_item(machine, id, function)?;
                if let Some(realized) = self.live.borrow_mut().realized_mut(id) {
                    if !realized.failed {
                        // The record of a failed item is dropped when it heals.
                        realized.comp = Comp::default();
                    }
                }
                // The record is replaced in place, which clears no mark by itself.
                self.clear_mark(at);
            }
        } else {
            let visit = || {
                let pending = self
                    .live
                    .borrow()
                    .realized(id)
                    .and_then(|realized| realized.pending.clone());
                if let Some(pending) = pending {
                    self.ops.borrow_mut().extend(pending.iter().cloned());
                }
                for child in self.children(id) {
                    self.visit(machine, child)?;
                }
                Ok(())
            };
            // Nothing is marked below an item that is only new: its ops are written as they
            // were built, nothing runs, and so nothing is guarded.
            let visited = if runs {
                self.guarded(visit)?
            } else {
                Ok(visit()?)
            };
            match visited {
                Ok(()) => {
                    if let Some(realized) = self.live.borrow_mut().realized_mut(id) {
                        if realized.pending.take().is_some() {
                            realized.dirty = true;
                        }
                    }
                }
                Err(error) => self.fail_item(machine, id, error),
            }
        }
        let write = {
            {
                let mut tables = self.journaled.borrow_mut();
                tables.clear_marked(id);
                tables.clear_below(id);
            }
            let mut live = self.live.borrow_mut();
            // An item that is not to be written is not written to: its page stays shared.
            if !live.realized(id).is_some_and(|realized| realized.dirty) {
                return Ok(());
            }
            live.realized_mut(id).and_then(|realized| {
                if !std::mem::take(&mut realized.dirty) {
                    return None;
                }
                realized.written = true;
                Some((
                    realized.node,
                    realized.template,
                    realized.item,
                    realized.index,
                    realized.body,
                ))
            })
        };
        if let Some((node, field, item, index, body)) = write {
            let value = body.map_or(Sv::Empty, |body| self.compose(body));
            self.ops.borrow_mut().push(SOp::ItemRealize {
                node,
                field,
                item,
                index,
                value,
            });
        }
        Ok(())
    }

    // ------------------------------------------------------------------------ the rebuild model

    /// Builds again, in a fresh build, each realized item of the session the build is a model
    /// of: after its element, from the element's path, by its key. An item whose element or
    /// key the build did not reach is not built, and one that fails is held empty.
    pub(crate) fn realize_seeds(&self, machine: &Machine<'p>, seeds: &[ItemSeed]) -> Result<()> {
        for seed in seeds {
            let found = {
                let live = self.live.borrow();
                let mut found = None;
                for id in live.ids() {
                    if let Some(instance) = live.instance(id) {
                        if live.path_of(id, &[]) == seed.path {
                            found = Some((id, Arc::clone(&instance.stream)));
                            break;
                        }
                    }
                }
                found
            };
            let Some((instance, stream)) = found else {
                continue;
            };
            let Stream::Template(info) = &*stream else {
                continue;
            };
            let names = {
                let schema = self.schema.borrow();
                info.template.tnodes.get(seed.tnode as usize).map(|tnode| {
                    let ty = schema.get(tnode.ty);
                    let name = |field: u32| {
                        ty.fields
                            .get(field as usize)
                            .map(|field| field.name.clone())
                            .unwrap_or_default()
                    };
                    (name(seed.template), name(seed.items))
                })
            };
            let Some((template, items)) = names else {
                continue;
            };
            let Ok(element) = self.element_of(instance, seed.tnode, &stream, &template, &items)
            else {
                continue;
            };
            let Some(function) = self.template_function(instance, element.template_hole) else {
                continue;
            };
            let Ok((module, declaration)) =
                machine.resolve_function(&function, &"the template field")
            else {
                continue;
            };
            let cx = Cx {
                module,
                declaration,
                depth: 0,
            };
            let body = machine.function(module, declaration)?.1.body;
            let values = self.hole_values(instance, element.items_hole);
            let mut index = None;
            let held = seed.index as usize;
            let tag = (element.tnode, element.template, element.items);
            let positions = values.get(held).map(|value| (held, value)).into_iter();
            for (position, value) in positions.chain(values.iter().enumerate()) {
                if self
                    .item_key(machine, cx, body, tag, value, position)?
                    .same(&seed.key)
                {
                    index = Some(position as u32);
                    break;
                }
            }
            let Some(index) = index else {
                continue;
            };
            let request = ItemRequest {
                node: element.node,
                template: &template,
                items: &items,
                index,
                item: &seed.item_param,
                index_param: seed.index_param.as_deref(),
            };
            // An item whose failure dropped component state stays empty, though it builds from
            // nothing, while this build finds what it had from outside as it was at the failure.
            let held_empty = match &seed.failed_on {
                Some(on) => {
                    let raw = values
                        .get(index as usize)
                        .cloned()
                        .unwrap_or_else(Value::empty);
                    let (name, decl) = machine.function(module, declaration)?;
                    let item = match decl
                        .params
                        .iter()
                        .find(|param| *param.name == *seed.item_param)
                    {
                        Some(param) => {
                            let label = format!("parameter '{}' of '{name}'", param.name);
                            match machine.normalize(cx, &param.ty, raw.clone(), &Path::Root(&label))
                            {
                                Ok(value) => value,
                                Err(error) if whole_call(&error) => return Err(error),
                                Err(_) => raw,
                            }
                        }
                        None => raw,
                    };
                    let same_item = match &on.item {
                        Some(was) => self.same(machine, was, &item)?,
                        None => true,
                    };
                    same_item
                        && on.index.is_none_or(|was| was == index)
                        && *on.function == *function
                        && on.root == machine.options.environment
                        && self.same(
                            machine,
                            &on.overrides,
                            &self.environment_of(At::own(element.instance), true),
                        )?
                }
                None => false,
            };
            let first = self.ops.borrow().len();
            let built = self.guarded(|| {
                if held_empty {
                    return fail(ITEM, "The item is held empty since its content failed.");
                }
                self.realize_in(machine, &element, &request, Some(seed.item), false)
            })?;
            let slot = match built {
                Ok((_, slot)) => slot,
                Err(error) => {
                    // The item is held empty, as a flush leaves one that fails.
                    self.ops.borrow_mut().truncate(first);
                    let slot = self.empty_item(machine, &element, &request, seed, function)?;
                    self.fail_item(machine, slot, error);
                    Some(slot)
                }
            };
            if let Some(slot) = slot {
                let write = self.live.borrow_mut().realized_mut(slot).map(|realized| {
                    realized.dirty = false;
                    realized.written = true;
                    (realized.item, realized.index, realized.body)
                });
                if let Some((item, index, body)) = write {
                    let value = body.map_or(Sv::Empty, |body| self.compose(body));
                    self.ops.borrow_mut().push(SOp::ItemRealize {
                        node: element.node,
                        field: element.template,
                        item,
                        index,
                        value,
                    });
                }
            }
        }
        Ok(())
    }

    /// A realized item with no content and no cells, for one whose build failed.
    fn empty_item(
        &self,
        machine: &Machine<'p>,
        element: &Element,
        request: &ItemRequest<'_>,
        seed: &ItemSeed,
        function: Arc<FunctionRef>,
    ) -> Result<Id> {
        let (module, declaration) = machine.resolve_function(&function, &"the template field")?;
        let chain = {
            let live = self.live.borrow();
            let mut chain = vec![seed.item];
            let mut at = Some(element.instance);
            while let Some(slot) = at.and_then(|id| live.get(id)) {
                if let Kind::Realized(above) = &slot.kind {
                    chain.push(above.item);
                }
                at = slot.parent;
            }
            chain.reverse();
            chain
        };
        let slot = self.live.borrow_mut().insert(
            Some(element.instance),
            Kind::Realized(Arc::new(Realized {
                item: seed.item,
                tnode: element.tnode,
                node: element.node,
                template: element.template,
                items: element.items,
                template_hole: element.template_hole,
                items_hole: element.items_hole,
                item_param: Arc::from(request.item),
                index_param: request.index_param.map(Arc::from),
                function,
                module,
                declaration,
                key: seed.key.clone(),
                index: request.index,
                args: Vec::new(),
                item_arg: None,
                index_arg: None,
                body: None,
                ns: element.ns,
                chain: chain.into(),
                pending: None,
                written: false,
                releasing: false,
                failed: false,
                lost_state: false,
                failed_on: None,
                dirty: false,
                comp: Comp::default(),
            })),
        );
        self.index_item(element.instance, seed.item, seed.key.hash, slot);
        Ok(slot)
    }
}
