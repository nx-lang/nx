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

#[cfg(feature = "metered")]
impl Event {
    /// The event's name in a recorded report.
    pub fn name(self) -> &'static str {
        match self {
            Event::Instantiation => "instantiation",
            Event::HoleRun => "holeRun",
            Event::DerivedRun => "derivedRun",
            Event::Component => "component",
            Event::Call => "call",
            Event::Iteration => "iteration",
            Event::Key => "key",
            Event::HandlerRun => "handlerRun",
        }
    }
}

/// One line of a [`MeterReport`]: how often one kind of event happened at one site.
#[cfg(feature = "metered")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteCount {
    /// The identity of the site's module.
    pub module: String,
    pub kind: SiteKind,
    /// The template's index for a `template` or `hole` site and the node's index for a `node`
    /// site; `0` for a site that is a declaration, which `name` names.
    pub index: u32,
    /// The hole's index in its template's hole list for a `hole` site, and `0` otherwise.
    pub hole: u32,
    /// The declaration's name, for a `component`, `function` or `value` site.
    pub name: Option<String>,
    pub event: Event,
    pub count: u64,
}

/// What one successful `start`, `flush` or `reset` wrote.
#[cfg(feature = "metered")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlushCount {
    /// The ops of the batch, or `0` for a flush that wrote none.
    pub ops: u64,
    /// The cells of the batch, or `0` for a flush that wrote none.
    pub cells: u64,
    /// The wall-clock time of the call. It differs from run to run, so it is never recorded or
    /// compared.
    pub time: std::time::Duration,
}

/// What the `metered` build counted since the report was last taken.
///
/// <para>`sites` holds each site that had an event, with the count of each kind of event there,
/// sorted by module in link order, then by the site's kind (`template`, `hole`, `node`,
/// `component`, `function`, `value`), then by its index or name, then by the event. `flushes`
/// holds one entry for each `start`, `flush` and `reset` that succeeded, in order. A call that
/// fails changes nothing and reports nothing. Every count is a function of the images, the
/// inputs and what the session holds.</para>
#[cfg(feature = "metered")]
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MeterReport {
    pub sites: Vec<SiteCount>,
    pub flushes: Vec<FlushCount>,
}

#[cfg(feature = "metered")]
impl MeterReport {
    /// The report in its recorded form (`specs/value-stream/README.md`), as JSON text: `sites`,
    /// one object for each site with the count of each kind of event it had, and `flushes`, the
    /// ops and cells of each. Times are left out.
    pub fn to_json(&self) -> String {
        fn quote(text: &str, out: &mut String) {
            out.push('"');
            for character in text.chars() {
                match character {
                    '"' => out.push_str("\\\""),
                    '\\' => out.push_str("\\\\"),
                    control if (control as u32) < 0x20 => {
                        out.push_str(&format!("\\u{:04x}", control as u32));
                    }
                    other => out.push(other),
                }
            }
            out.push('"');
        }
        let mut out = String::from("{\"sites\":[");
        let mut previous: Option<&SiteCount> = None;
        for line in &self.sites {
            let same = previous.is_some_and(|held| {
                (&held.module, held.kind, held.index, held.hole, &held.name)
                    == (&line.module, line.kind, line.index, line.hole, &line.name)
            });
            if !same {
                if previous.is_some() {
                    out.push_str("},");
                }
                out.push_str("{\"module\":");
                quote(&line.module, &mut out);
                out.push_str(&format!(",\"kind\":\"{}\"", line.kind.name()));
                match (&line.name, line.kind) {
                    (Some(name), _) => {
                        out.push_str(",\"name\":");
                        quote(name, &mut out);
                    }
                    (None, SiteKind::Node) => out.push_str(&format!(",\"node\":{}", line.index)),
                    (None, SiteKind::Hole) => out.push_str(&format!(
                        ",\"template\":{},\"hole\":{}",
                        line.index, line.hole
                    )),
                    (None, _) => out.push_str(&format!(",\"template\":{}", line.index)),
                }
            }
            out.push_str(&format!(",\"{}\":{}", line.event.name(), line.count));
            previous = Some(line);
        }
        if previous.is_some() {
            out.push('}');
        }
        out.push_str("],\"flushes\":[");
        for (index, flush) in self.flushes.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push_str(&format!(
                "{{\"ops\":{},\"cells\":{}}}",
                flush.ops, flush.cells
            ));
        }
        out.push_str("]}");
        out
    }
}

#[cfg(feature = "metered")]
impl SiteKind {
    /// The kind's name in a recorded report.
    pub fn name(self) -> &'static str {
        match self {
            SiteKind::Template => "template",
            SiteKind::Hole => "hole",
            SiteKind::Node => "node",
            SiteKind::Component => "component",
            SiteKind::Function => "function",
            SiteKind::Value => "value",
        }
    }
}

/// The counts of a session's calls since its report was last taken, before they are named.
#[cfg(feature = "metered")]
#[derive(Debug, Clone, Default)]
pub(crate) struct Counted {
    counts: std::collections::BTreeMap<(Site, Event), u64>,
    flushes: Vec<FlushCount>,
}

#[cfg(feature = "metered")]
impl Counted {
    /// Adds the counts one call took.
    pub(crate) fn add(&mut self, counts: &[(Site, Event, u64)]) {
        for (site, event, count) in counts {
            let held = self.counts.entry((*site, *event)).or_insert(0);
            *held = held.saturating_add(*count);
        }
    }

    /// Adds what one call wrote.
    pub(crate) fn wrote(&mut self, batch: Option<(u64, u64)>, time: std::time::Duration) {
        let (ops, cells) = batch.unwrap_or((0, 0));
        self.flushes.push(FlushCount { ops, cells, time });
    }

    /// The report of what was counted, with each site named from `program`.
    pub(crate) fn report(self, program: &crate::program::ProgramData) -> MeterReport {
        let mut sites: Vec<(u32, SiteCount)> = self
            .counts
            .into_iter()
            .map(|((site, event), count)| {
                let declared = matches!(
                    site.kind,
                    SiteKind::Component | SiteKind::Function | SiteKind::Value
                );
                let name = declared.then(|| {
                    program
                        .linked(site.module)
                        .and_then(|linked| linked.module.declarations.get(site.index as usize))
                        .map(|declaration| declaration.name.to_string())
                        .unwrap_or_default()
                });
                let line = SiteCount {
                    module: program.identity(site.module).to_string(),
                    kind: site.kind,
                    index: if declared { 0 } else { site.index },
                    hole: site.hole,
                    name,
                    event,
                    count,
                };
                (site.module, line)
            })
            .collect();
        sites.sort_by(|(left_module, left), (right_module, right)| {
            (
                left_module,
                left.kind,
                left.index,
                left.hole,
                &left.name,
                left.event,
            )
                .cmp(&(
                    right_module,
                    right.kind,
                    right.index,
                    right.hole,
                    &right.name,
                    right.event,
                ))
        });
        MeterReport {
            sites: sites.into_iter().map(|(_, line)| line).collect(),
            flushes: self.flushes,
        }
    }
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
