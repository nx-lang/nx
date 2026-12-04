//! The Meter: every costed event of the engine, reported with its source site.
//!
//! <para>The engine is compiled against exactly one implementation, [`ActiveMeter`], chosen at
//! build time: the [`GuardMeter`] by default, which only counts fuel, and the [`SiteMeter`] under
//! the crate feature `metered`, which also counts each event by site. Neither is reached through
//! dynamic dispatch, and the engine has one call site for each hook, so both builds run the same
//! engine code.</para>

use crate::error::Limit;
use std::cell::{Cell, RefCell};

/// What a site is, inside its module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SiteKind {
    /// A template: `index` is its index in the module's templates section.
    Template,
    /// A hole: `index` is its template's index and `hole` its index in the template's hole list.
    Hole,
    /// A node: `index` is its index in the module's node table.
    Node,
    /// A component declaration: `index` is the declaration's index, which names it.
    Component,
    /// A function declaration: `index` is the declaration's index, which names it.
    Function,
    /// A top-level value, a default or an entry-module provide: `index` is the declaration's
    /// index, which names it.
    Value,
}

/// Where an event happened in the source: a module of the program, in link order, a kind, and an
/// index inside the module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Site {
    /// The module's index in the linked program; `0` is the entry.
    pub module: u32,
    pub kind: SiteKind,
    pub index: u32,
    /// The hole's index for a [`SiteKind::Hole`], and `0` otherwise.
    pub hole: u32,
}

impl Site {
    pub(crate) fn new(module: u32, kind: SiteKind, index: u32) -> Self {
        Self {
            module,
            kind,
            index,
            hole: 0,
        }
    }

    pub(crate) fn hole(module: u32, template: u32, hole: u32) -> Self {
        Self {
            module,
            kind: SiteKind::Hole,
            index: template,
            hole,
        }
    }
}

/// The costed events of the engine. Each hook is told the event's site, and fails with the limit
/// the event reached.
pub trait Meter {
    /// A template instance is built.
    fn instantiation(&mut self, site: Site) -> Result<(), Limit>;
    /// A hole's, block's, leaf's or override's computation runs.
    fn hole_run(&mut self, site: Site) -> Result<(), Limit>;
    /// A top-level value, default or entry-module provide is evaluated.
    fn derived_run(&mut self, site: Site) -> Result<(), Limit>;
    /// A component instance is created.
    fn component(&mut self, site: Site) -> Result<(), Limit>;
    /// A `call` or `namedCall` node calls a function.
    fn call(&mut self, site: Site) -> Result<(), Limit>;
    /// A `for` or `forRange` body runs once.
    fn iteration(&mut self, site: Site) -> Result<(), Limit>;
    /// A for block matches one item's key to a row, at the cost of `units`.
    fn key(&mut self, site: Site, units: u64) -> Result<(), Limit>;
    /// A dispatch runs a handler.
    fn handler_run(&mut self, site: Site) -> Result<(), Limit>;
}

/// The name of the fuel limit.
pub(crate) const MAX_FUEL: &str = "maxFuel";

/// The meter of the default build: one fuel subtraction for each event, and nothing by site.
#[derive(Debug, Clone)]
pub struct GuardMeter {
    limit: u64,
    left: u64,
}

impl GuardMeter {
    /// A meter with `max_fuel` units for one call.
    pub fn new(max_fuel: u64) -> Self {
        Self {
            limit: max_fuel,
            left: max_fuel,
        }
    }

    /// The fuel spent since the meter was made or refilled.
    pub fn spent(&self) -> u64 {
        self.limit.saturating_sub(self.left)
    }

    /// Gives the meter its whole fuel again, for the next call.
    pub fn refill(&mut self) {
        self.left = self.limit;
    }

    /// Charges `units` before the work they stand for.
    #[inline]
    fn spend(&mut self, units: u64) -> Result<(), Limit> {
        match self.left.checked_sub(units) {
            Some(left) => {
                self.left = left;
                Ok(())
            }
            None => {
                self.left = 0;
                Err(Limit {
                    name: MAX_FUEL,
                    value: Some(self.limit),
                })
            }
        }
    }
}

impl Meter for GuardMeter {
    #[inline]
    fn instantiation(&mut self, _site: Site) -> Result<(), Limit> {
        self.spend(1)
    }

    #[inline]
    fn hole_run(&mut self, _site: Site) -> Result<(), Limit> {
        self.spend(1)
    }

    #[inline]
    fn derived_run(&mut self, _site: Site) -> Result<(), Limit> {
        self.spend(1)
    }

    #[inline]
    fn component(&mut self, _site: Site) -> Result<(), Limit> {
        self.spend(1)
    }

    #[inline]
    fn call(&mut self, _site: Site) -> Result<(), Limit> {
        self.spend(1)
    }

    #[inline]
    fn iteration(&mut self, _site: Site) -> Result<(), Limit> {
        self.spend(1)
    }

    #[inline]
    fn key(&mut self, _site: Site, units: u64) -> Result<(), Limit> {
        self.spend(units)
    }

    #[inline]
    fn handler_run(&mut self, _site: Site) -> Result<(), Limit> {
        self.spend(1)
    }
}

/// The kinds of event, in the order a report lists them.
#[cfg(feature = "metered")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Event {
    Instantiation,
    HoleRun,
    DerivedRun,
    Component,
    Call,
    Iteration,
    Key,
    HandlerRun,
}

/// The meter of the `metered` build: the guard meter's fuel, and a count of each event by site.
#[cfg(feature = "metered")]
#[derive(Debug, Clone)]
pub struct SiteMeter {
    guard: GuardMeter,
    counts: std::collections::BTreeMap<(Site, Event), u64>,
}

#[cfg(feature = "metered")]
impl SiteMeter {
    /// A meter with `max_fuel` units for one call and no counts.
    pub fn new(max_fuel: u64) -> Self {
        Self {
            guard: GuardMeter::new(max_fuel),
            counts: std::collections::BTreeMap::new(),
        }
    }

    /// The fuel spent since the meter was made or refilled.
    pub fn spent(&self) -> u64 {
        self.guard.spent()
    }

    /// Gives the meter its whole fuel again, for the next call. The counts stay until taken.
    pub fn refill(&mut self) {
        self.guard.refill();
    }

    /// The count of each event at each site since the counts were last taken, sorted by module
    /// in link order, then kind, then index.
    pub fn take_counts(&mut self) -> Vec<(Site, Event, u64)> {
        std::mem::take(&mut self.counts)
            .into_iter()
            .map(|((site, event), count)| (site, event, count))
            .collect()
    }

    fn count(&mut self, site: Site, event: Event, units: u64) -> Result<(), Limit> {
        self.guard.spend(units)?;
        let count = self.counts.entry((site, event)).or_insert(0);
        *count = count.saturating_add(1);
        Ok(())
    }
}

#[cfg(feature = "metered")]
impl Meter for SiteMeter {
    fn instantiation(&mut self, site: Site) -> Result<(), Limit> {
        self.count(site, Event::Instantiation, 1)
    }

    fn hole_run(&mut self, site: Site) -> Result<(), Limit> {
        self.count(site, Event::HoleRun, 1)
    }

    fn derived_run(&mut self, site: Site) -> Result<(), Limit> {
        self.count(site, Event::DerivedRun, 1)
    }

    fn component(&mut self, site: Site) -> Result<(), Limit> {
        self.count(site, Event::Component, 1)
    }

    fn call(&mut self, site: Site) -> Result<(), Limit> {
        self.count(site, Event::Call, 1)
    }

    fn iteration(&mut self, site: Site) -> Result<(), Limit> {
        self.count(site, Event::Iteration, 1)
    }

    fn key(&mut self, site: Site, units: u64) -> Result<(), Limit> {
        self.count(site, Event::Key, units)
    }

    fn handler_run(&mut self, site: Site) -> Result<(), Limit> {
        self.count(site, Event::HandlerRun, 1)
    }
}

/// The one meter the engine is compiled against.
#[cfg(not(feature = "metered"))]
pub type ActiveMeter = GuardMeter;
/// The one meter the engine is compiled against.
#[cfg(feature = "metered")]
pub type ActiveMeter = SiteMeter;

/// The meter of one call of the engine, and the site the evaluator's own events are charged to.
///
/// <para>The evaluator reports two events itself while it runs for the engine: a call of a
/// function, at the function's site, and an iteration of a loop that is not a for block, at the
/// site of the function whose body holds the loop or, outside any function, of the computation
/// that runs it. `site` is that enclosing site.</para>
#[derive(Debug)]
pub(crate) struct Metering {
    meter: RefCell<ActiveMeter>,
    site: Cell<Site>,
}

impl Metering {
    pub(crate) fn new(max_fuel: u64, site: Site) -> Self {
        Self {
            meter: RefCell::new(ActiveMeter::new(max_fuel)),
            site: Cell::new(site),
        }
    }

    /// Reports one event. A meter is never borrowed across an evaluation, so the borrow holds.
    #[inline]
    pub(crate) fn report(
        &self,
        event: impl FnOnce(&mut ActiveMeter) -> Result<(), Limit>,
    ) -> Result<(), Limit> {
        match self.meter.try_borrow_mut() {
            Ok(mut meter) => event(&mut meter),
            Err(_) => Ok(()),
        }
    }

    /// The site the evaluator's own events are charged to.
    pub(crate) fn site(&self) -> Site {
        self.site.get()
    }

    /// Sets the enclosing site and returns the one it replaces.
    pub(crate) fn enter(&self, site: Site) -> Site {
        self.site.replace(site)
    }

    /// The fuel the call has spent.
    pub(crate) fn spent(&self) -> u64 {
        self.meter.try_borrow().map_or(0, |meter| meter.spent())
    }

    /// Gives the meter its whole fuel again, for the next call.
    /// The counts by site since they were last taken.
    #[cfg(feature = "metered")]
    pub(crate) fn take_counts(&self) -> Vec<(Site, Event, u64)> {
        self.meter
            .try_borrow_mut()
            .map(|mut meter| meter.take_counts())
            .unwrap_or_default()
    }

    #[allow(dead_code)]
    pub(crate) fn refill(&self) {
        if let Ok(mut meter) = self.meter.try_borrow_mut() {
            meter.refill();
        }
    }
}
