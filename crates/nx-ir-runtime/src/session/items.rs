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
    BlockKind, Cell, CellRef, Comp, CompRef, Ctx, FieldRef, Id, Kind, Live, Realized,
};
use super::meter::{Meter as _, Site, SiteKind, MAX_FUEL};
use super::options::{MAX_BATCH_CELLS, MAX_LIVE_NODES};
use super::place::Spec;
use crate::error::{fail, NxIrRuntimeError, Result};
use crate::eval::{Caller, Cx, Machine};
use crate::module::{DeclarationKind, FunctionTypeParam, Type};
use crate::normalize::Path;
use crate::value::{key_cost, FunctionRef, Value};
use nx_value_stream::schema::Declared;
use nx_value_stream::wire::type_kind;
use std::collections::HashMap;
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
    pub key: String,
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
            limit.name == MAX_FUEL || limit.name == MAX_LIVE_NODES || limit.name == MAX_BATCH_CELLS
        })
    })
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
            .items
            .values()
            .filter_map(|slot| {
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
    fn block_values(&self, live: &Live, id: Id, out: &mut Vec<Value>) {
        let Some(block) = live.block(id) else {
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

    /// The function a template hole holds, when it holds exactly one.
    fn template_function(&self, instance: Id, hole: u32) -> Option<Arc<FunctionRef>> {
        match self.hole_values(instance, hole).as_slice() {
            [Value::Function(function)] => Some(Arc::clone(function)),
            _ => None,
        }
    }

    /// The instance and stream node whose wire id is `node`.
    fn node_at(&self, node: u32) -> Option<(Id, u32, Arc<Stream>)> {
        let live = self.live.borrow();
        for id in live.ids() {
            let Some(instance) = live.instance(id) else {
                continue;
            };
            let Stream::Template(info) = &*instance.stream else {
                continue;
            };
            if instance.base == nx_ir::NONE {
                continue;
            }
            let Some(offset) = node
                .checked_sub(instance.base)
                .filter(|offset| *offset < info.addressable)
            else {
                continue;
            };
            let tnode = info
                .offsets
                .iter()
                .position(|found| *found == Some(offset))?;
            return Some((id, tnode as u32, Arc::clone(&instance.stream)));
        }
        None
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

    /// An item's key: the record type that declares its key clause with the values of the key
    /// fields, or its position. Computing it is one `key` event.
    fn item_key(
        &self,
        machine: &Machine<'p>,
        cx: Cx,
        node: u32,
        item: &Value,
        position: usize,
    ) -> Result<(String, Value)> {
        let item = self.forced(machine, item.clone())?;
        let keyed = match &item {
            Value::Record(record) => record.type_name().and_then(|name| {
                self.program.shapes(name).find_map(|(module, shape)| {
                    let linked = self.program.linked(module)?;
                    let declaration = linked.module.declaration(shape.declaration)?;
                    let DeclarationKind::Record(decl) = &declaration.kind else {
                        return None;
                    };
                    if decl.key_fields.is_empty() {
                        return None;
                    }
                    // The type that declares the clause: the farthest base that carries it.
                    let mut declaring = format!("{}::{}", self.program.identity(module), name);
                    for base in decl.bases.iter() {
                        if let Ok((base_module, _, found)) = self.program.resolve(module, base) {
                            if let DeclarationKind::Record(base_decl) = &found.kind {
                                if !base_decl.key_fields.is_empty() {
                                    declaring = format!(
                                        "{}::{}",
                                        self.program.identity(base_module),
                                        found.name
                                    );
                                }
                            }
                        }
                    }
                    let values: Vec<Value> = decl
                        .key_fields
                        .iter()
                        .filter_map(|field| decl.fields.get(*field as usize))
                        .map(|field| {
                            record
                                .get(&field.name)
                                .cloned()
                                .unwrap_or_else(Value::empty)
                        })
                        .collect();
                    Some((declaring, values))
                })
            }),
            _ => None,
        };
        let (text, key) = match keyed {
            Some((declaring, values)) => {
                let key = match values.len() {
                    1 => values.into_iter().next().unwrap_or_else(Value::empty),
                    _ => Value::seq(values),
                };
                let key = self.forced(machine, key)?;
                let mut text = format!("K{declaring}|");
                signature(&key, &mut text);
                (text, key)
            }
            None => (format!("P{position}"), Value::Int(position as i64)),
        };
        let site = Site::new(cx.module, SiteKind::Function, cx.declaration);
        let units = key_cost(&key);
        machine.metered(cx, Some(node), |meter| meter.key(site, units))?;
        Ok((text, key))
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
            if machine
                .normalize(
                    element.declared,
                    &index.1,
                    Value::Int(i64::from(request.index)),
                    &Path::Root(&label),
                )
                .is_err()
            {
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
            if whole_call(&error) {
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
                self.check_live()?;
                self.live.borrow_mut().mark_slot(slot);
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
        let values = self.hole_values(element.instance, element.items_hole);
        let Some(item) = values.get(request.index as usize).cloned() else {
            return fail(
                ITEM,
                format!(
                    "Index {} is outside the {} items of '{}'.",
                    request.index,
                    values.len(),
                    request.items
                ),
            );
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
        let (key, key_value) = self.item_key(machine, cx, body, &item, request.index as usize)?;
        // An item of the same key is the same item.
        let held = {
            let live = self.live.borrow();
            live.instance(element.instance).and_then(|found| {
                found.realized.iter().find_map(|slot| {
                    let realized = live.realized(*slot)?;
                    (realized.tnode == element.tnode
                        && realized.template == element.template
                        && realized.items == element.items
                        && !realized.releasing
                        && realized.key == key)
                        .then_some((realized.item, realized.index))
                })
            })
        };
        if let Some((held, index)) = held {
            if index == request.index {
                return Ok((held, None));
            }
            return self.duplicate_item_key(
                machine,
                cx,
                body,
                &key_value,
                index as usize,
                request.index as usize,
            );
        }
        let (item_id, chain) = {
            let live = self.live.borrow();
            let item_id = id.unwrap_or_else(|| {
                (0..=u32::MAX)
                    .find(|id| !live.items.contains_key(id))
                    .unwrap_or(u32::MAX)
            });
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
        let slot = self.live.borrow_mut().insert(
            Some(element.instance),
            Kind::Realized(Box::new(Realized {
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
                dirty: false,
                comp: Comp::default(),
            })),
        );
        {
            let mut live = self.live.borrow_mut();
            Arc::make_mut(&mut live.items).insert(item_id, slot);
            if let Some(found) = live.instance_mut(element.instance) {
                let ids: Vec<Id> = found.realized.clone();
                drop(ids);
                found.realized.push(slot);
            }
            // The items of an instance stand in ascending item id.
            let order: HashMap<Id, u32> = live
                .items
                .iter()
                .map(|(item, slot)| (*slot, *item))
                .collect();
            if let Some(found) = live.instance_mut(element.instance) {
                found
                    .realized
                    .sort_by_key(|slot| order.get(slot).copied().unwrap_or(u32::MAX));
            }
        }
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
        let Some(slot) = live.items.get(&item).copied() else {
            return false;
        };
        match live.realized_mut(slot) {
            Some(realized) if !realized.releasing => realized.releasing = true,
            _ => return false,
        }
        live.mark_slot(slot);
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
        let snapshot = self.live.borrow().clone();
        let touched = self.touched.borrow().clone();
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
                let runs = Arc::clone(&self.live.borrow().runs);
                let kept = Arc::clone(&self.live.borrow().kept);
                {
                    let mut live = self.live.borrow_mut();
                    *live = snapshot;
                    live.runs = runs;
                    live.kept = kept;
                }
                self.touched.replace(touched);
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
    fn fail_item(&self, id: Id, error: NxIrRuntimeError) {
        let found = {
            let mut live = self.live.borrow_mut();
            live.realized_mut(id).map(|realized| {
                realized.pending = None;
                let was = realized.failed;
                realized.failed = true;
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
                self.fail_item(id, error);
            }
        }
        Ok(())
    }

    /// Drops realized item `slot` now and writes its release.
    fn release_now(&self, slot: Id) {
        {
            let mut live = self.live.borrow_mut();
            let parent = live.get(slot).and_then(|found| found.parent);
            if let Some(instance) = parent.and_then(|parent| live.instance_mut(parent)) {
                instance.realized.retain(|held| *held != slot);
            }
        }
        self.drop_block(slot, true);
    }

    /// What dropping a realized item's slot leaves to do: its record, its content, and its
    /// release when a batch has realized it. A released item's nested items go first.
    pub(crate) fn drop_realized(&self, id: Id, realized: Realized) {
        {
            let mut live = self.live.borrow_mut();
            if live.items.get(&realized.item) == Some(&id) {
                Arc::make_mut(&mut live.items).remove(&realized.item);
            }
        }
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
            let next = self.live.borrow().items.values().next().copied();
            let Some(slot) = next else {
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
            Some(instance) if !instance.realized.is_empty() => instance.realized.clone(),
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
            Some(instance) => instance.realized.clone(),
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
            for slot in &instance.realized {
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
        let Some((module, declaration)) = slots.first().and_then(|slot| {
            self.live
                .borrow()
                .realized(*slot)
                .map(|realized| (realized.module, realized.declaration))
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
        let mut keys: HashMap<String, usize> = HashMap::with_capacity(values.len());
        for (position, value) in values.iter().enumerate() {
            let (key, written) = self.item_key(machine, cx, body, value, position)?;
            if let Some(first) = keys.insert(key, position) {
                return self.duplicate_item_key(machine, cx, body, &written, first, position);
            }
        }
        let mut kept = Vec::with_capacity(slots.len());
        for slot in slots {
            let found = self.live.borrow().realized(slot).map(|realized| {
                (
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
            let Some((key, index, item, item_arg, index_arg, written, module, declaration)) = found
            else {
                continue;
            };
            let Some(position) = keys.get(&key).copied() else {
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
            // The item is checked as the call's boundary checks an argument: one the
            // parameter does not admit fails the item alone.
            let written = self.guarded(|| {
                if let Some(arg) = item_arg {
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
                    let value = machine.normalize(cx, &param.ty, value, &Path::Root(&label))?;
                    self.write(machine, CellRef::Param(slot, arg), value)?;
                }
                if let Some(arg) = index_arg {
                    self.write(
                        machine,
                        CellRef::Param(slot, arg),
                        Value::Int(position as i64),
                    )?;
                }
                Ok(())
            })?;
            match written {
                Err(error) => {
                    self.fail_item(slot, error);
                    self.live.borrow_mut().mark_slot(slot);
                }
                Ok(()) => {
                    // A failed item whose item is admitted is built again: the cells of an item
                    // that failed here hold what they held before, so no write marks it.
                    let failed = self
                        .live
                        .borrow()
                        .realized(slot)
                        .filter(|realized| realized.failed)
                        .map(|realized| Arc::clone(&realized.function));
                    if let Some(function) = failed {
                        self.rebuild_item(machine, slot, Some(function))?;
                        let mut live = self.live.borrow_mut();
                        if let Some(realized) = live.realized_mut(slot) {
                            if !realized.failed {
                                realized.comp = Comp::default();
                            }
                        }
                        live.mark_slot(slot);
                    }
                }
            }
        }
        Ok(kept)
    }

    /// Visits realized item `id`: writes the ops that create it when no batch has, runs what is
    /// marked in its content, builds it again when it failed and something it waits on
    /// changed, and writes its content whole when an item of it changed.
    pub(crate) fn visit_item(&self, machine: &Machine<'p>, id: Id) -> Result<()> {
        let at = CompRef { slot: id, index: 0 };
        let failed = {
            let mut live = self.live.borrow_mut();
            // An item its element's matching built again or emptied is written though nothing
            // in it is marked.
            let dirty = live.realized(id).is_some_and(|realized| realized.dirty);
            match live.get(id) {
                Some(slot) if slot.marked || slot.below || dirty => {}
                _ => return Ok(()),
            }
            if let Some(slot) = live.get_mut(id) {
                slot.marked = false;
            }
            live.realized(id).is_some_and(|realized| realized.failed)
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
            }
        } else {
            let visited = self.guarded(|| {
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
            })?;
            match visited {
                Ok(()) => {
                    if let Some(realized) = self.live.borrow_mut().realized_mut(id) {
                        if realized.pending.take().is_some() {
                            realized.dirty = true;
                        }
                    }
                }
                Err(error) => self.fail_item(id, error),
            }
        }
        let write = {
            let mut live = self.live.borrow_mut();
            if let Some(slot) = live.get_mut(id) {
                slot.marked = false;
                slot.below = false;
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
            let positions = values.get(held).map(|value| (held, value)).into_iter();
            for (position, value) in positions.chain(values.iter().enumerate()) {
                if self.item_key(machine, cx, body, value, position)?.0 == seed.key {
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
            let first = self.ops.borrow().len();
            let built = self
                .guarded(|| self.realize_in(machine, &element, &request, Some(seed.item), false))?;
            let slot = match built {
                Ok((_, slot)) => slot,
                Err(error) => {
                    // The item is held empty, as a flush leaves one that fails.
                    self.ops.borrow_mut().truncate(first);
                    let slot = self.empty_item(machine, &element, &request, seed, function)?;
                    self.fail_item(slot, error);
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
        self.check_live()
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
            Kind::Realized(Box::new(Realized {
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
                dirty: false,
                comp: Comp::default(),
            })),
        );
        let mut live = self.live.borrow_mut();
        Arc::make_mut(&mut live.items).insert(seed.item, slot);
        if let Some(found) = live.instance_mut(element.instance) {
            found.realized.push(slot);
        }
        Ok(slot)
    }
}
