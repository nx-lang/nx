//! The interpreter variant of the template architecture: templates and hole expressions are data
//! (as a runtime would hold them after preparing an image), an expression interpreter computes each
//! hole under a reactive graph that tracks what it read, and only holes whose value changed write
//! ops to the mutation stream.
//!
//! The JS counterpart (`web/codegen.js`) is the same design compiled: each hole is a JS closure
//! under a small signals library.

use crate::data::Rows;
use crate::ops::{OpWriter, APPEND, ATTR, CLEAR, CLONE, DEL_ATTR, INSERT_BEFORE, REMOVE, SET_TEXT};
use std::rc::Rc;

pub type SignalId = u32;
pub type CompId = u32;
pub type ExprId = u32;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Int(i64),
    Str(Rc<str>),
    Bool(bool),
    List(Rc<Vec<u32>>),
    /// A field that holds a signal: reading it reads the signal.
    Signal(SignalId),
}

/// A hole expression, as an image's node table would hold it once prepared: field reads are
/// resolved to indices.
pub enum Expr {
    Lit(Value),
    /// A field of the loop item, by index.
    ItemField(usize),
    /// A top-level signal (state).
    Global(SignalId),
    Eq(ExprId, ExprId),
    If(ExprId, ExprId, ExprId),
    Text(ExprId),
}

#[derive(Clone, Copy)]
enum Hole {
    Text(u32),
    Class(u32),
    List,
}

struct Comp {
    hole: Hole,
    expr: ExprId,
    /// The loop item the hole is evaluated against.
    item: Option<u32>,
    last: Option<Value>,
    generation: u32,
    alive: bool,
    queued: bool,
}

struct Signal {
    value: Value,
    /// Subscribers with the generation they subscribed in; an older generation is stale.
    subs: Vec<(CompId, u32)>,
}

struct Entry {
    row: u32,
    base: u32,
    comps: [CompId; 2],
}

/// A row's fields: 0 is `id`, 1 is `label` (a signal).
struct RowRecord {
    fields: [Value; 2],
}

#[derive(Default)]
pub struct Reactive {
    started: bool,
    exprs: Vec<Expr>,
    signals: Vec<Signal>,
    comps: Vec<Comp>,
    free_comps: Vec<CompId>,
    queue: Vec<CompId>,
    records: Vec<RowRecord>,
    entries: Vec<Entry>,
    rows_signal: SignalId,
    selected_signal: SignalId,
    class_expr: ExprId,
    label_expr: ExprId,
    tbody: u32,
    row_template: u32,
    list_comp: CompId,
    /// The data generator only; the reactive state lives in signals.
    data: Rows,
}

impl Reactive {
    fn expr(&mut self, e: Expr) -> ExprId {
        self.exprs.push(e);
        (self.exprs.len() - 1) as ExprId
    }

    fn signal(&mut self, value: Value) -> SignalId {
        self.signals.push(Signal {
            value,
            subs: Vec::new(),
        });
        (self.signals.len() - 1) as SignalId
    }

    fn start(&mut self, w: &mut OpWriter, root_parent: u32) {
        // Static structure: the same template ops as the hand-written core.
        let mut core = crate::ops::TemplateCore::default();
        let (tbody, row_template) = core.start_public(w, root_parent);
        self.tbody = tbody;
        self.row_template = row_template;
        self.rows_signal = self.signal(Value::List(Rc::new(Vec::new())));
        self.selected_signal = self.signal(Value::Int(0));
        // class={if row.id == selected { "danger" } else { "" }}
        let id = self.expr(Expr::ItemField(0));
        let sel = self.expr(Expr::Global(self.selected_signal));
        let eq = self.expr(Expr::Eq(id, sel));
        let danger = self.expr(Expr::Lit(Value::Str(Rc::from("danger"))));
        let empty = self.expr(Expr::Lit(Value::Str(Rc::from(""))));
        self.class_expr = self.expr(Expr::If(eq, danger, empty));
        // {row.label}
        self.label_expr = self.expr(Expr::ItemField(1));
        let list_expr = self.expr(Expr::Global(self.rows_signal));
        self.list_comp = self.new_comp(Hole::List, list_expr, None);
        self.started = true;
        self.run(self.list_comp, w);
    }

    fn new_comp(&mut self, hole: Hole, expr: ExprId, item: Option<u32>) -> CompId {
        let comp = Comp {
            hole,
            expr,
            item,
            last: None,
            generation: 0,
            alive: true,
            queued: false,
        };
        match self.free_comps.pop() {
            Some(id) => {
                let generation = self.comps[id as usize].generation + 1;
                self.comps[id as usize] = Comp { generation, ..comp };
                id
            }
            None => {
                self.comps.push(comp);
                (self.comps.len() - 1) as CompId
            }
        }
    }

    fn dispose(&mut self, comp: CompId) {
        let c = &mut self.comps[comp as usize];
        c.alive = false;
        c.generation += 1;
        self.free_comps.push(comp);
    }

    fn read(&mut self, signal: SignalId, reader: CompId) -> Value {
        let generation = self.comps[reader as usize].generation;
        let s = &mut self.signals[signal as usize];
        s.subs.push((reader, generation));
        s.value.clone()
    }

    fn eval(&mut self, expr: ExprId, comp: CompId) -> Value {
        // The interpreter: a match per node, values boxed in an enum, as an IR runtime would.
        match &self.exprs[expr as usize] {
            Expr::Lit(v) => v.clone(),
            Expr::ItemField(index) => {
                let index = *index;
                let item = self.comps[comp as usize].item.expect("an item");
                match self.records[item as usize].fields[index].clone() {
                    Value::Signal(s) => self.read(s, comp),
                    other => other,
                }
            }
            Expr::Global(s) => {
                let s = *s;
                self.read(s, comp)
            }
            Expr::Eq(a, b) => {
                let (a, b) = (*a, *b);
                Value::Bool(self.eval(a, comp) == self.eval(b, comp))
            }
            Expr::If(c, a, b) => {
                let (c, a, b) = (*c, *a, *b);
                if self.eval(c, comp) == Value::Bool(true) {
                    self.eval(a, comp)
                } else {
                    self.eval(b, comp)
                }
            }
            Expr::Text(a) => {
                let a = *a;
                match self.eval(a, comp) {
                    Value::Int(i) => Value::Str(Rc::from(i.to_string())),
                    other => other,
                }
            }
        }
    }

    /// Re-runs one computation: a new generation (so old subscriptions go stale), evaluate, and
    /// write ops only if the value changed.
    fn run(&mut self, comp: CompId, w: &mut OpWriter) {
        {
            let c = &mut self.comps[comp as usize];
            if !c.alive {
                return;
            }
            c.generation += 1;
            c.queued = false;
        }
        let expr = self.comps[comp as usize].expr;
        let value = self.eval(expr, comp);
        if self.comps[comp as usize].last.as_ref() == Some(&value) {
            return;
        }
        let hole = self.comps[comp as usize].hole;
        match hole {
            Hole::Text(node) => {
                if let Value::Str(s) = &value {
                    let s = w.string(s);
                    w.op(&[SET_TEXT, node, s]);
                }
            }
            Hole::Class(node) => {
                let class = w.string("class");
                match &value {
                    Value::Str(s) if s.is_empty() => {
                        if self.comps[comp as usize].last.is_some() {
                            w.op(&[DEL_ATTR, node, class]);
                        }
                    }
                    Value::Str(s) => {
                        let s = w.string(s);
                        w.op(&[ATTR, node, class, s]);
                    }
                    _ => {}
                }
            }
            Hole::List => {
                if let Value::List(rows) = &value {
                    self.reconcile(rows.clone(), w);
                }
            }
        }
        self.comps[comp as usize].last = Some(value);
    }

    fn set(&mut self, signal: SignalId, value: Value) {
        let s = &mut self.signals[signal as usize];
        if s.value == value {
            return;
        }
        s.value = value;
        let subs = std::mem::take(&mut s.subs);
        for (comp, generation) in subs {
            let c = &mut self.comps[comp as usize];
            if c.alive && c.generation == generation && !c.queued {
                c.queued = true;
                self.queue.push(comp);
            }
        }
    }

    fn flush(&mut self, w: &mut OpWriter) {
        let mut i = 0;
        while i < self.queue.len() {
            let comp = self.queue[i];
            self.run(comp, w);
            i += 1;
        }
        self.queue.clear();
    }

    fn create_entry(&mut self, row: u32, w: &mut OpWriter) -> Entry {
        let base = w.reserve_ids(3);
        w.op(&[CLONE, base, self.row_template]);
        // The id is a plain field: written once, no computation.
        if let Value::Int(id) = self.records[row as usize].fields[0] {
            let s = w.string(&id.to_string());
            w.op(&[SET_TEXT, base + 1, s]);
        }
        let label = self.new_comp(Hole::Text(base + 2), self.label_expr, Some(row));
        let class = self.new_comp(Hole::Class(base), self.class_expr, Some(row));
        self.run(label, w);
        self.run(class, w);
        Entry {
            row,
            base,
            comps: [label, class],
        }
    }

    fn drop_entry(&mut self, entry: &Entry) {
        for comp in entry.comps {
            self.dispose(comp);
        }
    }

    /// Keyed reconciliation: common prefix and suffix, a swap of the two ends, appends, and
    /// otherwise a rebuild of the middle.
    fn reconcile(&mut self, rows: Rc<Vec<u32>>, w: &mut OpWriter) {
        let old = std::mem::take(&mut self.entries);
        if rows.is_empty() {
            if !old.is_empty() {
                w.op(&[CLEAR, self.tbody]);
                for e in &old {
                    self.drop_entry(e);
                }
            }
            return;
        }
        let (n, m) = (old.len(), rows.len());
        let mut start = 0;
        while start < n && start < m && old[start].row == rows[start] {
            start += 1;
        }
        let (mut end_old, mut end_new) = (n, m);
        while end_old > start && end_new > start && old[end_old - 1].row == rows[end_new - 1] {
            end_old -= 1;
            end_new -= 1;
        }
        let mut old: Vec<Option<Entry>> = old.into_iter().map(Some).collect();
        let mut entries: Vec<Entry> = Vec::with_capacity(m);
        for e in old[..start].iter_mut() {
            entries.push(e.take().unwrap());
        }
        if start == end_old {
            // Pure insertion.
            let before = old.get(end_old).and_then(|e| e.as_ref().map(|e| e.base));
            for &row in &rows[start..end_new] {
                let e = self.create_entry(row, w);
                match before {
                    Some(b) => w.op(&[INSERT_BEFORE, self.tbody, e.base, b]),
                    None => w.op(&[APPEND, self.tbody, e.base]),
                }
                entries.push(e);
            }
        } else if end_old - start == end_new - start
            && end_new - start >= 2
            && old[start].as_ref().unwrap().row == rows[end_new - 1]
            && old[end_old - 1].as_ref().unwrap().row == rows[start]
            && (start + 1..end_new - 1).all(|i| old[i].as_ref().unwrap().row == rows[i])
        {
            // A swap of the two ends.
            let a = old[start].take().unwrap();
            let b = old[end_old - 1].take().unwrap();
            let after_a = old[start + 1].as_ref().map(|e| e.base).unwrap_or(b.base);
            let after_b = old.get(end_old).and_then(|e| e.as_ref().map(|e| e.base));
            w.op(&[INSERT_BEFORE, self.tbody, b.base, after_a]);
            match after_b {
                Some(next) => w.op(&[INSERT_BEFORE, self.tbody, a.base, next]),
                None => w.op(&[APPEND, self.tbody, a.base]),
            }
            entries.push(b);
            for e in old[start + 1..end_old - 1].iter_mut() {
                entries.push(e.take().unwrap());
            }
            entries.push(a);
        } else {
            for e in old[start..end_old].iter_mut() {
                let e = e.take().unwrap();
                w.op(&[REMOVE, e.base]);
                self.drop_entry(&e);
            }
            let before = old.get(end_old).and_then(|e| e.as_ref().map(|e| e.base));
            for &row in &rows[start..end_new] {
                let e = self.create_entry(row, w);
                match before {
                    Some(b) => w.op(&[INSERT_BEFORE, self.tbody, e.base, b]),
                    None => w.op(&[APPEND, self.tbody, e.base]),
                }
                entries.push(e);
            }
        }
        for e in old[end_old..].iter_mut() {
            entries.push(e.take().unwrap());
        }
        self.entries = entries;
    }

    fn rows_value(&self) -> Vec<u32> {
        match &self.signals[self.rows_signal as usize].value {
            Value::List(rows) => rows.as_ref().clone(),
            _ => Vec::new(),
        }
    }

    fn add_records(&mut self, count: usize, rows: &mut Vec<u32>) {
        let from = self.data.rows.len();
        self.data.append(count);
        for i in from..self.data.rows.len() {
            let (id, label) = (self.data.rows[i].id, self.data.rows[i].label.clone());
            let label = self.signal(Value::Str(Rc::from(label)));
            self.records.push(RowRecord {
                fields: [Value::Int(id), Value::Signal(label)],
            });
            rows.push((self.records.len() - 1) as u32);
        }
    }

    // ---- The operations, each one batch ----

    pub fn begin(&mut self, w: &mut OpWriter, root_parent: u32) {
        if !self.started {
            self.start(w, root_parent);
        }
    }

    pub fn create(&mut self, count: usize, w: &mut OpWriter) {
        let mut rows = Vec::with_capacity(count);
        self.add_records(count, &mut rows);
        self.set(self.rows_signal, Value::List(Rc::new(rows)));
        self.flush(w);
    }

    pub fn append(&mut self, count: usize, w: &mut OpWriter) {
        let mut rows = self.rows_value();
        self.add_records(count, &mut rows);
        self.set(self.rows_signal, Value::List(Rc::new(rows)));
        self.flush(w);
    }

    pub fn update10(&mut self, w: &mut OpWriter) {
        let rows = self.rows_value();
        for &row in rows.iter().step_by(10) {
            if let Value::Signal(s) = self.records[row as usize].fields[1] {
                let label = match &self.signals[s as usize].value {
                    Value::Str(l) => format!("{l} !!!"),
                    _ => unreachable!(),
                };
                self.set(s, Value::Str(Rc::from(label)));
            }
        }
        self.flush(w);
    }

    pub fn select(&mut self, index: usize, w: &mut OpWriter) {
        let rows = self.rows_value();
        if let Some(&row) = rows.get(index) {
            let id = self.records[row as usize].fields[0].clone();
            self.set(self.selected_signal, id);
        }
        self.flush(w);
    }

    pub fn swap(&mut self, w: &mut OpWriter) {
        let mut rows = self.rows_value();
        if rows.len() > 998 {
            rows.swap(1, 998);
            self.set(self.rows_signal, Value::List(Rc::new(rows)));
        }
        self.flush(w);
    }

    pub fn clear(&mut self, w: &mut OpWriter) {
        self.set(self.rows_signal, Value::List(Rc::new(Vec::new())));
        self.flush(w);
    }
}
