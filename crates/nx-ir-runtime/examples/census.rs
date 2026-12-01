//! Spike only: how much of a rendered tree is static, and how much changes on an update.
//!
//! ```text
//! cargo run --release -p nx-ir-runtime --features census --example census -- <images-dir> <entry> function <name>
//! cargo run --release -p nx-ir-runtime --features census --example census -- <images-dir> <entry> component <root-fn> [script.json]
//! cargo run --release -p nx-ir-runtime --features census --example census -- <images-dir> <entry> lifecycle <program.json>
//! ```

use nx_ir_runtime::census::{self, Census, Child, Dep, Prop};
use nx_ir_runtime::{
    ComponentInit, ComponentInstance, LinkOptions, PreparedModule, Program, RuntimeOptions,
};
use nx_value::NxValue;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;

fn collect(dir: &Path, modules: &mut BTreeMap<String, PreparedModule>) {
    for entry in fs::read_dir(dir).expect("a directory of images") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            collect(&path, modules);
        } else {
            let name = path.to_string_lossy();
            if name.ends_with(".nxir") && !name.ends_with(".stripped.nxir") {
                let module = PreparedModule::prepare(fs::read(&path).expect("an image"))
                    .unwrap_or_else(|error| panic!("{name}: {error}"));
                modules.insert(module.identity().to_string(), module);
            }
        }
    }
}

fn value(json: &serde_json::Value) -> NxValue {
    NxValue::from_json_str(&json.to_string()).expect("a canonical value")
}

fn pct(part: u64, whole: u64) -> String {
    if whole == 0 {
        "-".into()
    } else {
        format!("{:.0}%", part as f64 * 100.0 / whole as f64)
    }
}

fn report(title: &str, census: &Census, output: &NxValue) {
    let mut nodes = 0u64;
    let mut props = 0u64;
    let mut by_dep = BTreeMap::<String, u64>::new();
    let mut handlers = 0u64;
    let mut children = BTreeMap::<String, u64>::new();
    let mut fully_static = 0u64;
    let mut static_props_nodes = 0u64;
    let mut in_template: HashSet<(String, u32)> = HashSet::new();
    for ((module, _), (_, info)) in &census.entries {
        for child in &info.template_children {
            in_template.insert((module.to_string(), *child));
        }
    }
    let mut roots = 0u64;
    for ((module, index), (count, info)) in &census.entries {
        if module.starts_with("@nx/") {
            continue;
        }
        let count = *count;
        nodes += count;
        if !in_template.contains(&(module.to_string(), *index)) {
            roots += count;
        }
        let mut props_static = true;
        for (_, prop) in &info.props {
            props += count;
            match prop {
                Prop::Handler => handlers += count,
                Prop::Value(dep) => {
                    *by_dep.entry(format!("{dep:?}")).or_default() += count;
                    if *dep != Dep::Literal {
                        props_static = false;
                    }
                }
            }
        }
        let mut children_static = true;
        for child in &info.children {
            let name = match child {
                Child::Hole(dep) => format!("Hole({dep:?})"),
                other => format!("{other:?}"),
            };
            if !matches!(child, Child::Node | Child::Text) {
                children_static = false;
            }
            *children.entry(name).or_default() += count;
        }
        if props_static {
            static_props_nodes += count;
        }
        if props_static && children_static {
            fully_static += count;
        }
    }
    if std::env::var("CENSUS_SITES").is_ok() {
        for ((module, index), (count, info)) in &census.entries {
            if module.starts_with("@nx/") {
                continue;
            }
            println!(
                "  site {index} x{count} {} props {:?} children {:?}",
                info.label, info.props, info.children
            );
        }
    }
    let (records, leaves, handler_values) = shape(output);
    println!("== {title}");
    let sites = census
        .entries
        .keys()
        .filter(|(m, _)| !m.starts_with("@nx/"))
        .count();
    println!("  constructions evaluated: {nodes} (distinct sites {sites})");
    println!(
        "  nodes whose written props are all literal: {} ; also all children static: {}",
        pct(static_props_nodes, nodes),
        pct(fully_static, nodes)
    );
    println!(
        "  template instantiations (roots): {roots}, {:.1} nodes per template",
        nodes as f64 / roots.max(1) as f64
    );
    println!(
        "  written props: {props}; handlers {handlers} ({})",
        pct(handlers, props)
    );
    for (dep, n) in &by_dep {
        println!("    {dep:8} {n:6} ({})", pct(*n, props));
    }
    let child_total: u64 = children.values().sum();
    println!("  content children: {child_total}");
    for (kind, n) in &children {
        println!("    {kind:14} {n:6} ({})", pct(*n, child_total));
    }
    let holes: u64 = by_dep
        .iter()
        .filter(|(d, _)| d.as_str() != "Literal")
        .map(|(_, n)| n)
        .sum::<u64>()
        + children
            .iter()
            .filter(|(k, _)| k.starts_with("Hole"))
            .map(|(_, n)| n)
            .sum::<u64>();
    println!(
        "  output: {records} records, {leaves} leaf values ({handler_values} handlers); value holes {holes} = {} of leaves",
        pct(holes, leaves + handler_values)
    );
}

/// Records, leaf values (defaults included) and handlers in a host value.
fn shape(value: &NxValue) -> (u64, u64, u64) {
    match value {
        NxValue::Array(items) => items.iter().fold((0, 0, 0), |a, v| add(a, shape(v))),
        NxValue::Record {
            type_name,
            properties,
        } => {
            if type_name.as_deref() == Some("ActionHandler") {
                return (0, 0, 1);
            }
            properties.values().fold((1, 0, 0), |a, v| add(a, shape(v)))
        }
        _ => (0, 1, 0),
    }
}

fn add(a: (u64, u64, u64), b: (u64, u64, u64)) -> (u64, u64, u64) {
    (a.0 + b.0, a.1 + b.1, a.2 + b.2)
}

#[derive(Default, Clone, Copy)]
struct Diff {
    leaves: u64,
    changed: u64,
    records: u64,
    touched: u64,
    inserted: u64,
    removed: u64,
}

impl std::ops::AddAssign for Diff {
    fn add_assign(&mut self, o: Diff) {
        self.leaves += o.leaves;
        self.changed += o.changed;
        self.records += o.records;
        self.touched += o.touched;
        self.inserted += o.inserted;
        self.removed += o.removed;
    }
}

/// Equal, ignoring handler tokens.
fn same(a: &NxValue, b: &NxValue) -> bool {
    match (a, b) {
        (NxValue::Array(x), NxValue::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(a, b)| same(a, b))
        }
        (
            NxValue::Record {
                type_name: t1,
                properties: p1,
            },
            NxValue::Record {
                type_name: t2,
                properties: p2,
            },
        ) => {
            if t1 != t2 {
                return false;
            }
            if t1.as_deref() == Some("ActionHandler") {
                return true;
            }
            p1.len() == p2.len()
                && p1
                    .iter()
                    .all(|(k, v)| p2.get(k).is_some_and(|w| same(v, w)))
        }
        _ => a == b,
    }
}

fn type_of(v: &NxValue) -> Option<&str> {
    match v {
        NxValue::Record { type_name, .. } => type_name.as_deref(),
        _ => None,
    }
}

/// Leaves in `new` and how many differ from `old`; lists are aligned by longest common
/// subsequence, so an inserted item does not count the items after it as changed.
fn diff(old: Option<&NxValue>, new: &NxValue) -> Diff {
    match new {
        NxValue::Array(items) => {
            let Some(NxValue::Array(olds)) = old else {
                let mut d = Diff::default();
                for item in items {
                    d += diff(None, item);
                }
                if old.is_some() {
                    d.inserted += shape(new).0;
                }
                return d;
            };
            let (n, m) = (olds.len(), items.len());
            let mut lcs = vec![vec![0u32; m + 1]; n + 1];
            for i in (0..n).rev() {
                for j in (0..m).rev() {
                    lcs[i][j] = if same(&olds[i], &items[j]) {
                        lcs[i + 1][j + 1] + 1
                    } else {
                        lcs[i + 1][j].max(lcs[i][j + 1])
                    };
                }
            }
            let mut d = Diff::default();
            let (mut i, mut j) = (0, 0);
            let mut gap_old: Vec<&NxValue> = Vec::new();
            let mut gap_new: Vec<&NxValue> = Vec::new();
            let flush = |d: &mut Diff, gap_old: &mut Vec<&NxValue>, gap_new: &mut Vec<&NxValue>| {
                let mut used = vec![false; gap_old.len()];
                for item in gap_new.drain(..) {
                    let partner = gap_old
                        .iter()
                        .enumerate()
                        .find(|(k, o)| !used[*k] && type_of(o) == type_of(item))
                        .map(|(k, _)| k);
                    match partner {
                        Some(k) => {
                            used[k] = true;
                            *d += diff(Some(gap_old[k]), item);
                        }
                        None => {
                            let mut inner = diff(None, item);
                            inner.inserted += shape(item).0;
                            *d += inner;
                        }
                    }
                }
                for (k, o) in gap_old.drain(..).enumerate() {
                    if !used[k] {
                        d.removed += shape(o).0;
                    }
                }
            };
            while i < n || j < m {
                if i < n && j < m && same(&olds[i], &items[j]) {
                    flush(&mut d, &mut gap_old, &mut gap_new);
                    d += diff(Some(&olds[i]), &items[j]);
                    i += 1;
                    j += 1;
                } else if j < m && (i == n || lcs[i][j + 1] >= lcs[i + 1][j]) {
                    gap_new.push(&items[j]);
                    j += 1;
                } else {
                    gap_old.push(&olds[i]);
                    i += 1;
                }
            }
            flush(&mut d, &mut gap_old, &mut gap_new);
            d
        }
        NxValue::Record {
            type_name,
            properties,
        } => {
            if type_name.as_deref() == Some("ActionHandler") {
                return Diff::default();
            }
            let olds = match old {
                Some(NxValue::Record {
                    type_name: t,
                    properties: p,
                }) if t == type_name => Some(p),
                _ => None,
            };
            if let (Some(old), None) = (old, olds) {
                // Another type: the node is replaced.
                let (records, leaves, _) = shape(new);
                return Diff {
                    leaves,
                    changed: leaves,
                    records,
                    touched: 0,
                    inserted: records,
                    removed: shape(old).0,
                };
            }
            let mut d = Diff {
                records: 1,
                ..Diff::default()
            };
            let mut own_changed = false;
            for (name, field) in properties {
                let inner = diff(olds.and_then(|o| o.get(name)), field);
                if olds.is_some()
                    && !matches!(field, NxValue::Array(_) | NxValue::Record { .. })
                    && inner.changed > 0
                {
                    own_changed = true;
                }
                d += inner;
            }
            if own_changed {
                d.touched += 1;
            }
            d
        }
        leaf => Diff {
            leaves: 1,
            changed: u64::from(old.is_some_and(|o| o != leaf)),
            ..Diff::default()
        },
    }
}

fn print_diff(step: &str, old: &NxValue, new: &NxValue) {
    let d = diff(Some(old), new);
    println!(
        "  update '{step}': {} of {} leaf values changed in place ({}); {} of {} records had a value change ({}); {} records inserted, {} removed",
        d.changed,
        d.leaves,
        pct(d.changed, d.leaves),
        d.touched,
        d.records,
        pct(d.touched, d.records),
        d.inserted,
        d.removed
    );
}

/// The token of the first handler for `action` on a record whose fields match `matching`.
fn find_token(
    value: &NxValue,
    action: &str,
    matching: &BTreeMap<String, NxValue>,
) -> Option<String> {
    match value {
        NxValue::Array(items) => items.iter().find_map(|v| find_token(v, action, matching)),
        NxValue::Record { properties, .. } => {
            let matches = matching.iter().all(|(k, v)| properties.get(k) == Some(v));
            if matches {
                for field in properties.values() {
                    if let NxValue::Record {
                        type_name: Some(t),
                        properties: p,
                    } = field
                    {
                        if t == "ActionHandler"
                            && p.get("action") == Some(&NxValue::String(action.into()))
                        {
                            if let Some(NxValue::String(token)) = p.get("token") {
                                return Some(token.clone());
                            }
                        }
                    }
                }
            }
            properties
                .values()
                .find_map(|v| find_token(v, action, matching))
        }
        _ => None,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = Path::new(&args[1]);
    let entry = &args[2];
    let mode = args[3].as_str();
    let target = &args[4];

    let mut modules = BTreeMap::new();
    collect(dir, &mut modules);
    let program = Program::link(
        modules
            .get(entry)
            .unwrap_or_else(|| panic!("no image for {entry}; have {:?}", modules.keys())),
        |identity| modules.get(identity).cloned(),
        &LinkOptions::default(),
    )
    .expect("a linked program");
    let options = RuntimeOptions::default();
    let init = ComponentInit {
        parent: None,
        state: None,
    };

    match mode {
        "function" => {
            census::start();
            let output = program
                .evaluate_function(target, &[], &options)
                .expect("an evaluation");
            report(&format!("{entry} {target}()"), &census::stop(), &output);
        }
        "component" => {
            let descriptor = program
                .evaluate_function(target, &[], &options)
                .expect("a descriptor");
            let NxValue::Record {
                type_name: Some(component),
                properties,
            } = descriptor
            else {
                panic!("{target} is not a component descriptor");
            };
            census::start();
            let first = program
                .initialize_component(&component, &properties, &init, &options)
                .expect("an initialization");
            report(
                &format!("{entry} <{component}> first render"),
                &census::stop(),
                &first.rendered,
            );
            let mut rendered = first.rendered;
            let mut instance: ComponentInstance = first.instance;
            if let Some(script) = args.get(5) {
                let script: serde_json::Value =
                    serde_json::from_str(&fs::read_to_string(script).expect("script"))
                        .expect("JSON");
                for step in script["steps"].as_array().expect("steps") {
                    let action = step["action"].as_str().unwrap();
                    let matching: BTreeMap<String, NxValue> = step["where"]
                        .as_object()
                        .map(|o| o.iter().map(|(k, v)| (k.clone(), value(v))).collect())
                        .unwrap_or_default();
                    let token = find_token(&rendered, action, &matching)
                        .unwrap_or_else(|| panic!("no handler for {action} {matching:?}"));
                    let invocation = value(&serde_json::json!({
                        "$type": "ActionHandlerInvocation",
                        "token": token,
                        "action": step["payload"],
                    }));
                    let result = program
                        .dispatch_component_actions(&instance, &[invocation], &options)
                        .expect("a dispatch");
                    print_diff(
                        step["name"].as_str().unwrap_or(action),
                        &rendered,
                        &result.rendered,
                    );
                    rendered = result.rendered;
                    instance = result.instance;
                }
            }
        }
        "lifecycle" => {
            let manifest: serde_json::Value =
                serde_json::from_str(&fs::read_to_string(target).expect("program.json"))
                    .expect("JSON");
            let lifecycle = &manifest["lifecycles"][0];
            let component = lifecycle["component"]
                .as_str()
                .expect("component")
                .to_string();
            let props: BTreeMap<String, NxValue> = lifecycle["props"]
                .as_object()
                .map(|object| object.iter().map(|(k, v)| (k.clone(), value(v))).collect())
                .unwrap_or_default();
            census::start();
            let first = program
                .initialize_component(&component, &props, &init, &options)
                .expect("an initialization");
            report(
                &format!("{entry} <{component}> first render"),
                &census::stop(),
                &first.rendered,
            );
            let mut rendered = first.rendered;
            let mut instance = first.instance;
            for (i, batch) in lifecycle["batches"]
                .as_array()
                .expect("batches")
                .iter()
                .enumerate()
            {
                let batch: Vec<NxValue> = batch.as_array().unwrap().iter().map(value).collect();
                let result = program
                    .dispatch_component_actions(&instance, &batch, &options)
                    .expect("a dispatch");
                print_diff(&format!("batch {}", i + 1), &rendered, &result.rendered);
                rendered = result.rendered;
                instance = result.instance;
            }
        }
        other => panic!("unknown mode {other}"),
    }
}
