//! Dispatch: a held handler run against its owner, and what it returns routed in order.

use super::engine::{internal, Engine};
use super::live::{At, CellRef, Id};
use super::meter::{Meter as _, Site, SiteKind};
use crate::error::{fail, fail_limit, Limit, Result};
use crate::eval::{Cx, Frame, Machine};
use crate::normalize::{Labeled, Path};
use crate::value::{get_field, set_field, Fields, Handler, Record, Value};
use std::sync::Arc;

const MAX_CALL_DEPTH: &str = "maxCallDepth";

/// What a handler's run left for the host: an action no handler of the tree took, and the name
/// of the component whose instance produced it, or none for the root.
pub(crate) type Produced = (Option<Arc<str>>, Value);

impl<'p> Engine<'p> {
    /// Runs `handler` with `action` against its owner, to its end: each value it returns is
    /// handled before the next, a patch of the owner's state written to the state cells, an
    /// action the owner emits given to the handler bound for it, and anything else left for the
    /// host in `effects`.
    pub(crate) fn run_handler(
        &self,
        machine: &Machine<'p>,
        handler: &Arc<Handler>,
        action: &Record,
        depth: u32,
        effects: &mut Vec<Produced>,
    ) -> Result<()> {
        let limit = machine.options.max_call_depth;
        if depth > limit {
            return fail_limit(
                Limit {
                    name: MAX_CALL_DEPTH,
                    value: Some(u64::from(limit)),
                },
                format!("Emits nest more than the {limit} levels {MAX_CALL_DEPTH} allows."),
            );
        }
        let owner = handler.scope.and_then(|scope| self.owner_of(scope));
        let stale = || {
            fail(
                "nx-ir-component",
                format!(
                    "Handler {}.{} is not a handler of this program.",
                    handler.component_name, handler.emit
                ),
            )
        };
        let Some(module) = {
            crate::session::probe::name_hash();
            &self.program.by_identity
        }
        .get(&handler.module)
        .copied() else {
            return stale();
        };
        let Some((declaration, _)) = self
            .program
            .linked(module)
            .and_then(|linked| linked.module.find(&handler.declaration))
        else {
            return stale();
        };
        let cx = Cx {
            module,
            declaration,
            depth: 0,
        };
        // The owner: its declaration, its name, its state as it stands, and the environment of
        // its place.
        let owned = match owner {
            Some(id) => {
                let (owner_module, index, name, state, body) = {
                    let live = self.live.borrow();
                    let Some(component) = live.component_at(id) else {
                        return internal("A handler's owner is no component instance.");
                    };
                    (
                        component.module(),
                        component.index(),
                        Arc::clone(component.name()),
                        component
                            .state
                            .iter()
                            .map(|cell| cell.value.clone())
                            .collect::<Vec<Value>>(),
                        component.body,
                    )
                };
                let decl = self.component_decl(owner_module, index)?;
                let state: Fields = decl
                    .state
                    .iter()
                    .zip(state)
                    .map(|(field, value)| (Arc::clone(&field.name), value))
                    .collect();
                // A level's body is the next level or the slot's own part.
                let environment = match body {
                    _ if id.is_level() => self.environment_under(Some(id), At::own(id.id)),
                    Some(body) => self.environment_under(Some(id), At::own(body)),
                    None => Value::empty(),
                };
                Some((id, owner_module, index, name, decl, state, environment))
            }
            None => None,
        };
        let site = match &owned {
            Some((_, module, index, ..)) => Site::new(*module, SiteKind::Component, *index),
            None => Site::new(module, SiteKind::Function, declaration),
        };
        machine.metered(cx, Some(handler.node), |meter| meter.handler_run(site))?;
        let outer = self.metering().enter(site);
        let results = {
            // The handler reads its owner's state live when its body was written in the owner's
            // own declaration, whose frame holds the state.
            let live = owned
                .as_ref()
                .and_then(|(_, owner_module, _, name, decl, state, _)| {
                    let key = format!("{}::{name}", self.program.identity(*owner_module));
                    (handler.owner.as_deref() == Some(key.as_str())).then_some((*decl, state))
                });
            // A handler with no owner that a realized item's function body made runs in the
            // environment of the item's position.
            let environment = match &owned {
                Some(owned) => owned.6.clone(),
                None => handler
                    .scope
                    .and_then(|scope| self.item_of(scope))
                    .map_or_else(Value::empty, |item| {
                        let outer = self.live.borrow().outer(item);
                        self.environment_of(outer, false)
                    }),
            };
            self.outside(|| {
                self.forcing(|| {
                    machine.in_environment(cx, handler.node, &environment, &Value::empty(), || {
                        machine.invoke_handler(handler, action, live)
                    })
                })
            })
        };
        self.metering().enter(outer);
        for result in results? {
            let Some(record) = result.as_record() else {
                effects.push((owned.as_ref().map(|owned| Arc::clone(&owned.3)), result));
                continue;
            };
            let Some((id, owner_module, index, name, decl, _, _)) = &owned else {
                effects.push((None, result));
                continue;
            };
            let state_key = decl
                .state_record
                .as_ref()
                .map(|state| self.program.key(*owner_module, state));
            if state_key
                .as_deref()
                .is_some_and(|key| machine.is_update_record_for(&result, key))
            {
                // A level holds no state: only an own part is patched.
                self.patch(machine, id.id, (*owner_module, *index), name, record)?;
                continue;
            }
            let emitted = decl.emits.iter().position(|emit| {
                self.program
                    .resolve(*owner_module, &emit.action)
                    .is_ok_and(|(_, _, declaration)| record.type_name() == Some(&*declaration.name))
            });
            let bound = emitted.and_then(|emit| {
                self.live
                    .borrow()
                    .component_at(*id)
                    .and_then(|component| component.emits.get(emit).cloned().flatten())
            });
            match bound {
                Some(bound) => {
                    self.run_handler(machine, &bound, record, depth.saturating_add(1), effects)?
                }
                None => effects.push((Some(Arc::clone(name)), result)),
            }
        }
        Ok(())
    }

    /// Patches the state of component instance `id`, field by field. A field patched to the
    /// value it holds does not change its cell.
    fn patch(
        &self,
        machine: &Machine<'p>,
        id: Id,
        (module, index): (u32, u32),
        name: &str,
        patch: &Record,
    ) -> Result<()> {
        let decl = self.component_decl(module, index)?;
        let current: Vec<Value> = match self.live.borrow().component(id) {
            Some(component) => component
                .state
                .iter()
                .map(|cell| cell.value.clone())
                .collect(),
            None => return internal("A patched component instance is gone."),
        };
        let mut merged: Fields = decl
            .state
            .iter()
            .zip(current)
            .map(|(field, value)| (Arc::clone(&field.name), value))
            .collect();
        for (key, value) in &patch.fields {
            if !decl.state.iter().any(|field| field.name == *key) {
                return fail(
                    "nx-ir-state-field",
                    format!("Unknown {name} state field '{key}'."),
                );
            }
            set_field(&mut merged, Arc::clone(key), value.clone());
        }
        let cx = Cx {
            module,
            declaration: index,
            depth: 0,
        };
        let mut frame: Frame = vec![None; decl.props.len()];
        let next = machine.normalize_fields(
            cx,
            &decl.state,
            &merged,
            &mut frame,
            &Path::Root(&Labeled(name, " state")),
            true,
        )?;
        // Only a field the patch supplies can have changed.
        crate::value::Depths::default().check(
            next.iter()
                .filter(|(name, _)| get_field(&patch.fields, name).is_some()),
            &machine.stack,
        )?;
        for (position, field) in decl.state.iter().enumerate() {
            if get_field(&patch.fields, &field.name).is_none() {
                continue;
            }
            let value = get_field(&next, &field.name)
                .cloned()
                .unwrap_or_else(Value::empty);
            self.write(machine, CellRef::State(id, position as u32), value)?;
        }
        Ok(())
    }
}
