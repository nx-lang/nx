//! Markup formulas: markup whose evaluation reads the environment and whose place is not known
//! where it is written.
//!
//! <para>An `envContent` node captures its markup as a formula: the module, the declaration and
//! the node, the module's fingerprint, the locals the markup reads, and the `$env` entries of the
//! provides around it (`around`), which handlers made when it runs capture. The formula is a record
//! of the reserved type `$content`, which is also its host form. It passes through locals,
//! arguments, lists, records and props unrun, as one element. Placing an output runs every formula
//! the output holds outside authored component descriptors, in the environment of the place;
//! settling a value written to state or returned by a handler runs every formula it holds; a
//! member read, a field pattern, `==` and text run the formula they read. Every run applies the
//! formula's stamps as an `envProvide` would: as layers for its reads, and in front of every
//! descriptor and formula its result holds.</para>

use crate::component::Built;
use crate::error::Result;
use crate::eval::{bind, Cx, Frame, Machine, Meter};
use crate::module::Node;
use crate::program::ProgramData;
use crate::value::{get_field, Fields, NodeRef, Record, Value};
use std::sync::atomic::Ordering;
use std::sync::Arc;

/// The reserved type of a markup formula, in the runtime and in host form.
pub(crate) const CONTENT_TYPE: &str = "$content";

/// Whether `value` is a markup formula.
#[allow(dead_code)]
pub(crate) fn is_content(value: &Value) -> bool {
    matches!(value, Value::Record(record) if record.type_name() == Some(CONTENT_TYPE))
}

/// `formula` with the refusal its first run reports, kept off its fields: see
/// [`Record::refusal`].
pub(crate) fn mismatched(formula: &Record, message: &str) -> Value {
    formula.noted(|note| note.refusal = Some(message.to_string()))
}

/// Where entering props stands in the formulas the node above built.
struct Taking<'a> {
    known: Option<&'a Built>,
    next: usize,
}

/// The indexes of `fields` in the order of their names, the order the host form writes them.
fn by_name(fields: &Fields) -> Vec<usize> {
    let mut order: Vec<usize> = (0..fields.len()).collect();
    order.sort_by(|&left, &right| {
        let name = |index: usize| fields.get(index).map(|(name, _)| name);
        name(left).cmp(&name(right))
    });
    order
}

/// One slot a formula's markup reads: its index, its name, and whether only handler bodies
/// beneath the markup read it.
type ContentSlot = (u32, Arc<str>, bool);

/// The slots a markup formula's body reads, shared from the program's cache.
pub(crate) type ContentSlots = Arc<[ContentSlot]>;

impl<'p> Machine<'p> {
    /// The name of the type a formula's markup builds: its component's declaration or its
    /// element's tag. `None` when the formula is not one of this program's, which its run refuses.
    pub(crate) fn content_builds(&self, formula: &Record) -> Option<Arc<str>> {
        let Some(Value::Str(identity)) = formula.get("module") else {
            return None;
        };
        let Some(Value::Int(node)) = formula.get("node") else {
            return None;
        };
        let module = self.program.by_identity.get(identity).copied()?;
        let linked = self.program.linked(module)?;
        let Ok(Node::EnvContent(body)) = linked.module.node(u32::try_from(*node).ok()?) else {
            return None;
        };
        match linked.module.node(*body).ok()? {
            Node::Component(construct) => self
                .program
                .resolve(module, &construct.target)
                .ok()
                .map(|(_, _, declaration)| Arc::clone(&declaration.name)),
            Node::Element(element) => Some(Arc::clone(&element.tag)),
            _ => None,
        }
    }

    /// The node that built the formula running now, when it is not the node this call renders:
    /// what a handler the run makes runs against. `None` outside a run, for a formula the call's
    /// own node built, and for one no tree render built.
    pub(crate) fn running_elsewhere(&self) -> Option<NodeRef> {
        let builder = (*self.running.borrow().last()?)?;
        (Some(builder) != self.building.get()).then_some(builder)
    }

    /// The node a formula captured now is built by: the builder of the run it is captured in,
    /// when one is running, or else the node this call renders.
    fn capturing_builder(&self) -> Option<NodeRef> {
        match self.running.borrow().last() {
            Some(builder) => *builder,
            None => self.building.get(),
        }
    }

    /// `fields` with each markup formula noted with the node it belongs to as it is entered: one
    /// the node above built takes back that builder, found by its place among the formulas
    /// [`known`](Machine::known) to that node's output (see [`Built`]); one a host supplied takes
    /// the node this call renders, the farthest node whose output can hold it, so its handlers
    /// run there.
    pub(crate) fn note_known(&self, fields: Fields) -> Result<Fields> {
        if self.building.get().is_none() || !self.program.has_content {
            return Ok(fields);
        }
        let known = self.known.borrow().clone();
        let mut taking = Taking {
            known: known.as_deref(),
            next: known
                .as_ref()
                .map_or(0, |known| known.next.load(Ordering::Relaxed)),
        };
        let mut fields = fields;
        for index in by_name(&fields) {
            if let Some((_, value)) = fields.get_mut(index) {
                if let Some(noted) = self.note_value(value, &mut taking)? {
                    *value = noted;
                }
            }
        }
        if let Some(known) = &known {
            known.next.store(taking.next, Ordering::Relaxed);
        }
        Ok(fields)
    }

    /// `value` with its formulas noted as [`note_known`](Machine::note_known) says, taken in the
    /// order [`Built`] lists them; `None` when it holds none to note.
    fn note_value(&self, value: &Value, taking: &mut Taking<'_>) -> Result<Option<Value>> {
        if matches!(value, Value::Seq(_) | Value::Record(_)) && !self.stack.within() {
            return self.stack.value_too_deep();
        }
        match value {
            Value::Seq(items) => {
                let mut noted = Vec::new();
                for (index, item) in items.iter().enumerate() {
                    if let Some(item) = self.note_value(item, taking)? {
                        if noted.is_empty() {
                            noted = items.to_vec();
                        }
                        if let Some(slot) = noted.get_mut(index) {
                            *slot = item;
                        }
                    }
                }
                Ok((!noted.is_empty()).then(|| Value::seq(noted)))
            }
            Value::Record(record) => {
                // A formula comes before the formulas its locals hold, as in `Built`.
                let builder =
                    if record.type_name() == Some(CONTENT_TYPE) && record.builder().is_none() {
                        Some(self.take_known(value, taking)?.or(self.building.get()))
                    } else {
                        None
                    };
                let mut fields = Vec::new();
                for index in by_name(&record.fields) {
                    let Some((_, field)) = record.fields.get(index) else {
                        continue;
                    };
                    if let Some(field) = self.note_value(field, taking)? {
                        if fields.is_empty() {
                            fields = record.fields.clone();
                        }
                        if let Some((_, slot)) = fields.get_mut(index) {
                            *slot = field;
                        }
                    }
                }
                let changed = !fields.is_empty();
                let value = if changed {
                    Value::rebuilt(record, fields)
                } else {
                    value.clone()
                };
                Ok(match (builder.flatten(), &value) {
                    (Some(builder), Value::Record(record)) => {
                        Some(record.noted(|note| note.builder = Some(builder)))
                    }
                    _ => changed.then_some(value),
                })
            }
            _ => Ok(None),
        }
    }

    /// The builder of the first formula equal to `formula` among those the node above built,
    /// looking from where the last one taken was and then from the start, and taking it.
    fn take_known(&self, formula: &Value, taking: &mut Taking<'_>) -> Result<Option<NodeRef>> {
        let Some(known) = taking.known else {
            return Ok(None);
        };
        let start = taking.next.min(known.list.len());
        let order = (start..known.list.len()).chain(0..start);
        for index in order {
            let Some((candidate, builder)) = known.list.get(index) else {
                continue;
            };
            // Exactly equal, the handler-only locals included.
            if crate::value::values_equal(candidate, formula, &Meter::free(), &self.stack)? {
                taking.next = index.saturating_add(1);
                return Ok(Some(*builder));
            }
        }
        Ok(None)
    }

    /// The markup formulas `value` holds at any depth that a tree render built, each with its
    /// builder, in the order [`Built`] says: what a node's render keeps for the nodes below to
    /// enter them by.
    pub(crate) fn formulas_built(&self, value: &Value) -> Result<Arc<Built>> {
        let mut list = Vec::new();
        if self.program.has_content {
            self.collect_built(value, &mut list)?;
        }
        Ok(Arc::new(Built {
            list,
            next: Default::default(),
        }))
    }

    fn collect_built(&self, value: &Value, found: &mut Vec<(Value, NodeRef)>) -> Result<()> {
        if matches!(value, Value::Seq(_) | Value::Record(_)) && !self.stack.within() {
            return self.stack.value_too_deep();
        }
        match value {
            Value::Seq(items) => {
                for item in items.iter() {
                    self.collect_built(item, found)?;
                }
            }
            Value::Record(record) => {
                if let Some(builder) = record.builder() {
                    found.push((value.clone(), builder));
                }
                for index in by_name(&record.fields) {
                    if let Some((_, field)) = record.fields.get(index) {
                        self.collect_built(field, found)?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// The slots node `body` of `module` and the nodes beneath it read: see
    /// [`ProgramData::content_slots`].
    fn content_slots(&self, module: u32, body: u32) -> ContentSlots {
        self.program.content_slots(module, body)
    }

    /// An `envContent` node: the markup formula of `body`, capturing the locals it reads in
    /// ascending slot order and the overrides of the provides around it. Capturing costs one
    /// operation. A slot only a handler beneath it reads is, for the render, what a handler's slot
    /// is: a prop is a read, state is not.
    pub(crate) fn capture_content(
        &self,
        cx: Cx,
        frame: &Frame,
        node: u32,
        body: u32,
    ) -> Result<Value> {
        self.charge(cx, Some(node), 1)?;
        let rendering = self.is_render_frame(frame);
        let mut locals: Fields = Vec::new();
        for (slot, name, handler_only) in self.content_slots(cx.module, body).iter() {
            if rendering {
                self.note_render_slot(*slot, *handler_only);
            }
            let Some(Some(bound)) = frame.get(*slot as usize) else {
                continue;
            };
            if locals.iter().all(|(known, _)| known != name) {
                locals.push((Arc::clone(name), bound.clone()));
            }
        }
        let linked = self.program.linked(cx.module);
        let identity = linked
            .map(|linked| Arc::clone(&linked.module.identity))
            .unwrap_or_else(|| Arc::from(""));
        let fingerprint = linked.map(|linked| linked.module.fingerprint).unwrap_or(0);
        let declaration = linked
            .and_then(|linked| linked.module.declaration(cx.declaration))
            .map(|declaration| Arc::clone(&declaration.name))
            .unwrap_or_else(|| Arc::from(""));
        let mut fields: Fields = vec![
            (Arc::from("module"), Value::Str(identity)),
            (Arc::from("declaration"), Value::Str(declaration)),
            (Arc::from("node"), Value::Int(i64::from(node))),
            (
                Arc::from("fingerprint"),
                Value::Str(Arc::from(fingerprint.to_string())),
            ),
            (Arc::from("locals"), Value::record(None, locals)),
        ];
        let around = self.captured_overrides();
        if !around.is_empty() {
            fields.push((Arc::from("around"), around));
        }
        let formula =
            Value::record_from(Some(Arc::from(CONTENT_TYPE)), fields, self.origin(cx, node));
        // The node whose render built it: the builder of the run it is captured in, or the node
        // the call renders.
        Ok(match (self.capturing_builder(), &formula) {
            (Some(builder), Value::Record(record)) => {
                record.noted(|note| note.builder = Some(builder))
            }
            _ => formula,
        })
    }

    /// The module, declaration, node and body node of a formula of this program: its module is linked,
    /// its fingerprint is that module's, it names a declaration there, and its node is an
    /// `envContent` node. Otherwise, why it is not one of this program's.
    pub(crate) fn locate_content(
        &self,
        formula: &Record,
    ) -> std::result::Result<(u32, u32, u32, u32), String> {
        let (
            Some(Value::Str(identity)),
            Some(Value::Str(declaration_name)),
            Some(Value::Int(node)),
            Some(Value::Str(fingerprint)),
        ) = (
            formula.get("module"),
            formula.get("declaration"),
            formula.get("node"),
            formula.get("fingerprint"),
        )
        else {
            return Err("it is not {module, declaration, node, fingerprint, locals}".to_string());
        };
        let Some(module) = self.program.by_identity.get(identity).copied() else {
            return Err(format!("module '{identity}' is not in the program"));
        };
        let Some(linked) = self.program.linked(module) else {
            return Err(format!("module '{identity}' is not in the program"));
        };
        if fingerprint.as_ref() != linked.module.fingerprint.to_string() {
            return Err(format!(
                "it was made by another build of '{identity}', whose fingerprint was {fingerprint}"
            ));
        }
        let Some((declaration, _)) = linked.module.find(declaration_name) else {
            return Err(format!(
                "'{identity}' declares nothing named '{declaration_name}'"
            ));
        };
        let Some(node) = u32::try_from(*node).ok() else {
            return Err(format!(
                "node {node} of '{identity}' is not an envContent node"
            ));
        };
        let Ok(Node::EnvContent(body)) = linked.module.node(node) else {
            return Err(format!(
                "node {node} of '{identity}' is not an envContent node"
            ));
        };
        Ok((module, declaration, node, *body))
    }

    /// Runs a markup formula in the environment of the evaluation: its body with its captured
    /// locals bound, its stamps as layers and its `around` as what handlers capture, and then its
    /// stamps in front of every descriptor and formula the result holds. A formula that is not one
    /// of this program's is refused with `nx-ir-boundary-type`.
    pub(crate) fn run_content(&self, cx: Cx, at: Option<u32>, formula: &Record) -> Result<Value> {
        let refuse = |reason: String| {
            Err(self.error(
                Some(cx),
                at,
                "nx-ir-boundary-type",
                format!("A markup formula is not one of this program's: {reason}."),
            ))
        };
        if let Some(message) = formula.refusal() {
            return Err(self.error(Some(cx), at, "nx-ir-boundary-type", message.to_string()));
        }
        let (module, declaration, node, body) = match self.locate_content(formula) {
            Ok(found) => found,
            Err(reason) => return refuse(reason),
        };
        let run_cx = Cx {
            module,
            declaration,
            depth: cx.depth,
        };
        let mut frame: Frame = Vec::new();
        if let Some(Value::Record(locals)) = formula.get("locals") {
            if !locals.fields.is_empty() {
                for (slot, name, _) in self.content_slots(module, body).iter() {
                    if let Some(value) = get_field(&locals.fields, name) {
                        bind(&mut frame, *slot as usize, value.clone())?;
                    }
                }
            }
        }
        let stamps: Arc<[Value]> = match formula.get(crate::environment::ENV_FIELD) {
            Some(Value::Seq(items)) => Arc::clone(items),
            _ => Arc::from(Vec::new()),
        };
        let around: Arc<[Value]> = match formula.get("around") {
            Some(Value::Seq(items)) => Arc::clone(items),
            _ => Arc::from(Vec::new()),
        };
        // A formula with no builder of its own, as one a run's locals held, is the running one's.
        let builder = formula
            .builder()
            .or_else(|| self.running.borrow().last().copied().flatten());
        self.running.borrow_mut().push(builder);
        let result = self.with_run_environment(run_cx, node, &stamps, around, || {
            self.eval(run_cx, &mut frame, body)
        });
        self.running.borrow_mut().pop();
        let result = result?;
        self.stamp(run_cx, node, result, &stamps)
    }

    /// `value`, run when it is a markup formula: what a member read, a field pattern and text see.
    pub(crate) fn run_if_content(&self, cx: Cx, at: u32, value: Value) -> Result<Value> {
        match &value {
            Value::Record(record) if record.type_name() == Some(CONTENT_TYPE) => {
                self.run_content(cx, Some(at), record)
            }
            _ => Ok(value),
        }
    }

    /// Places an output: every markup formula it holds outside authored component descriptors,
    /// whose props are the child's to place, is run in the environment of the evaluation and
    /// replaced by its result, which is placed in turn. The walk itself costs nothing.
    pub(crate) fn place_output(&self, cx: Cx, value: Value) -> Result<Value> {
        Ok(self.place_walk(cx, &value, false)?.unwrap_or(value))
    }

    /// Settles a value written to state, emitted or returned as an effect: every markup formula it
    /// holds, at any depth, authored descriptors' props included, is run in the environment of the
    /// write and replaced by its result.
    pub(crate) fn settle(&self, cx: Cx, value: Value) -> Result<Value> {
        Ok(self.place_walk(cx, &value, true)?.unwrap_or(value))
    }

    /// Settles a component's state as it starts, a default's value or the host's alike: state
    /// holds no formula, so each one is run in the component's environment, and the field's slot
    /// in `frame` is bound to the settled value.
    pub(crate) fn settle_state(
        &self,
        cx: Cx,
        component: &crate::module::ComponentDecl,
        state: Fields,
        frame: &mut Frame,
    ) -> Result<Fields> {
        if !self.program.has_content {
            return Ok(state);
        }
        let mut settled = Vec::with_capacity(state.len());
        for (name, value) in state {
            let Some(placed) = self.place_walk(cx, &value, true)? else {
                settled.push((name, value));
                continue;
            };
            if let Some(offset) = component.state.iter().position(|field| field.name == name) {
                bind(
                    frame,
                    component.props.len().saturating_add(offset),
                    placed.clone(),
                )?;
            }
            settled.push((name, placed));
        }
        Ok(settled)
    }

    /// The placement or settling walk: `None` when nothing beneath `value` changed.
    fn place_walk(&self, cx: Cx, value: &Value, settle: bool) -> Result<Option<Value>> {
        if !self.program.has_content {
            return Ok(None);
        }
        if !self.stack.within() {
            return self.stack.value_too_deep();
        }
        match value {
            Value::Seq(items) => {
                let mut changed: Option<Vec<Value>> = None;
                for (index, item) in items.iter().enumerate() {
                    if let Some(placed) = self.place_walk(cx, item, settle)? {
                        changed
                            .get_or_insert_with(|| items.get(..index).unwrap_or_default().to_vec())
                            .push(placed);
                    } else if let Some(changed) = changed.as_mut() {
                        changed.push(item.clone());
                    }
                }
                Ok(changed.map(Value::seq))
            }
            Value::Record(record) => {
                let name = record.type_name();
                if name == Some(CONTENT_TYPE) {
                    let result = self.run_content(cx, None, record)?;
                    return Ok(Some(
                        self.place_walk(cx, &result, settle)?.unwrap_or(result),
                    ));
                }
                if !settle && name.is_some_and(|name| self.program.is_component_name(name)) {
                    return Ok(None);
                }
                let mut changed: Option<Fields> = None;
                for (index, (key, field)) in record.fields.iter().enumerate() {
                    let placed = if &**key == crate::environment::ENV_FIELD {
                        None
                    } else {
                        self.place_walk(cx, field, settle)?
                    };
                    if let Some(placed) = placed {
                        changed
                            .get_or_insert_with(|| {
                                record.fields.get(..index).unwrap_or_default().to_vec()
                            })
                            .push((Arc::clone(key), placed));
                    } else if let Some(changed) = changed.as_mut() {
                        changed.push((Arc::clone(key), field.clone()));
                    }
                }
                Ok(changed.map(|fields| Value::rebuilt(record, fields)))
            }
            _ => Ok(None),
        }
    }
}

impl ProgramData {
    /// The slots node `body` of `module` and the nodes beneath it read, in ascending order, each
    /// once, with whether only handler bodies read it. Found once per node, and kept by the
    /// program.
    pub(crate) fn content_slots(&self, module: u32, body: u32) -> ContentSlots {
        let cache = &self.content_slots;
        if let Some(slots) = cache
            .lock()
            .ok()
            .and_then(|cache| cache.get(&(module, body)).cloned())
        {
            return slots;
        }
        let slots: ContentSlots = Arc::from(self.find_content_slots(module, body));
        if let Ok(mut cache) = cache.lock() {
            cache.insert((module, body), Arc::clone(&slots));
        }
        slots
    }

    fn find_content_slots(&self, module: u32, body: u32) -> Vec<ContentSlot> {
        let Some(linked) = self.linked(module) else {
            return Vec::new();
        };
        let mut found: Vec<ContentSlot> = Vec::new();
        let mut stack = vec![(body, false)];
        let mut seen = std::collections::HashSet::new();
        while let Some((index, in_handler)) = stack.pop() {
            if !seen.insert((index, in_handler)) {
                continue;
            }
            let Ok(node) = linked.module.node(index) else {
                continue;
            };
            if let Node::Slot { slot, name } = node {
                match found.iter_mut().find(|(known, _, _)| known == slot) {
                    Some(entry) => entry.2 &= in_handler,
                    None => found.push((*slot, Arc::clone(name), in_handler)),
                }
            }
            let below = in_handler || matches!(node, Node::ActionHandler(_));
            node.children(&mut |child| stack.push((child, below)));
        }
        found.sort_by_key(|(slot, _, _)| *slot);
        found
    }

    /// The locals two formulas of the markup node `node` of `declaration` in the module named
    /// `identity` are compared by, in ascending slot order: every local the markup captures except
    /// a state field only handler bodies beneath it read, which is not part of what it computes.
    /// `None` when the markup is not one of this program's.
    pub(crate) fn compared_locals(
        &self,
        identity: &str,
        declaration: &str,
        node: i64,
    ) -> Option<Vec<Arc<str>>> {
        let module = self.by_identity.get(identity).copied()?;
        let linked = self.linked(module)?;
        let (_, found) = linked.module.find(declaration)?;
        let Ok(Node::EnvContent(body)) = linked.module.node(u32::try_from(node).ok()?) else {
            return None;
        };
        let state = match &found.kind {
            crate::module::DeclarationKind::Component(component) => {
                let first = component.props.len();
                first..first.saturating_add(component.state.len())
            }
            _ => 0..0,
        };
        let mut names: Vec<Arc<str>> = Vec::new();
        for (slot, name, handler_only) in self.content_slots(module, *body).iter() {
            if *handler_only && state.contains(&(*slot as usize)) {
                continue;
            }
            if !names.contains(name) {
                names.push(Arc::clone(name));
            }
        }
        Some(names)
    }

    /// Whether two markup formulas are equal by computation: one markup node of one build, then
    /// their compared locals in ascending slot order (see [`compared_locals`](Self::compared_locals)),
    /// then their stamps and their `around` as two lists, stopping at the first difference. `equal`
    /// compares two values, and is charged as it charges; the pair itself is the caller's charge.
    /// `None` when the markup is not this program's, for the caller to compare the records.
    pub(crate) fn formulas_equal(
        &self,
        left: &Record,
        right: &Record,
        mut equal: impl FnMut(&Value, &Value) -> Result<bool>,
    ) -> Result<Option<bool>> {
        let identity = |record: &Record| {
            ["module", "declaration", "node", "fingerprint"].map(|name| record.get(name).cloned())
        };
        let (left_id, right_id) = (identity(left), identity(right));
        let same = left_id.iter().zip(right_id.iter()).all(|pair| match pair {
            (Some(Value::Str(a)), Some(Value::Str(b))) => a == b,
            (Some(Value::Int(a)), Some(Value::Int(b))) => a == b,
            _ => false,
        });
        let [Some(Value::Str(identity)), Some(Value::Str(declaration)), Some(Value::Int(node)), _] =
            left_id
        else {
            return Ok(None);
        };
        let Some(names) = self.compared_locals(&identity, &declaration, node) else {
            return Ok(None);
        };
        if !same {
            return Ok(Some(false));
        }
        let locals = |record: &Record| match record.get("locals") {
            Some(Value::Record(locals)) => Some(Arc::clone(locals)),
            _ => None,
        };
        let (left_locals, right_locals) = (locals(left), locals(right));
        for name in &names {
            let get = |locals: &Option<Arc<Record>>| {
                locals
                    .as_ref()
                    .and_then(|locals| get_field(&locals.fields, name).cloned())
            };
            match (get(&left_locals), get(&right_locals)) {
                (None, None) => {}
                (Some(a), Some(b)) => {
                    if !equal(&a, &b)? {
                        return Ok(Some(false));
                    }
                }
                _ => return Ok(Some(false)),
            }
        }
        for field in [crate::environment::ENV_FIELD, "around"] {
            let list = |record: &Record| match record.get(field) {
                Some(Value::Seq(items)) => Value::Seq(Arc::clone(items)),
                _ => Value::empty(),
            };
            if !equal(&list(left), &list(right))? {
                return Ok(Some(false));
            }
        }
        Ok(Some(true))
    }
}

#[cfg(test)]
mod tests {
    use crate::{Program, RuntimeOptions};

    /// Review RF37: a formula's slots are found once per body node and kept by the program, so
    /// capturing and running the same markup again does not walk its body again.
    #[test]
    fn a_formulas_slots_are_found_once_per_node() {
        let image = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/ir-conformance/environment-placed-content/expected/main.nx.nxir"
        ))
        .expect("corpus image");
        let program = Program::prepare(image).expect("program");
        let options = RuntimeOptions::default();
        program
            .evaluate_function("twice", &[], &options)
            .expect("twice");
        let cache = |program: &Program| {
            let cache = program.data.content_slots.lock().expect("cache");
            let mut entries = cache
                .iter()
                .map(|(key, slots)| (*key, std::sync::Arc::as_ptr(slots) as *const u8 as usize))
                .collect::<Vec<_>>();
            entries.sort_unstable();
            entries
        };
        let first = cache(&program);
        assert!(!first.is_empty());
        program
            .evaluate_function("twice", &[], &options)
            .expect("twice again");
        assert_eq!(cache(&program), first);
    }
}
