//! Writes `openspec/changes/archive/2026-12-14-add-lean-live-tree/golden-moves.md`: every runtime
//! golden whose fuel or meter counts moved against a base commit, and the reason for each moved
//! count, by the rule of D6 in that change's design.
//!
//! <para>Run with `NX_GOLDEN_MOVES=<base commit>` after the goldens are written again; without it
//! the test does nothing. A count that fell at a `node` site whose node is a construction is a
//! construction held at a block position; at a `node` site whose node lies under the node of a
//! hole marked scalar it was a run below that hole, now part of the value entry's one hole run;
//! at a `hole` site whose hole is
//! marked alias it was the prop computation of an alias prop. Any other move is listed as
//! unexplained, and the test fails on it.</para>

mod common;

use common::{corpus_root, load_corpus, CorpusProgram};
use nx_ir::kinds::node::{COMPONENT, ELEMENT, RECORD, UNION_CASE};
use nx_ir::kinds::template::{ALIAS, ITEMS, SCALAR, VALUE};
use nx_ir::{IrItem, NxIrImageBuf, Table};
use serde_json::Value as Json;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

/// Why a count moved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Reason {
    /// A construction alone at a block position is held there, with no leaf run.
    Held,
    /// A run below a hole marked scalar is part of its value entry's one hole run.
    Entry,
    /// A prop marked alias reads its source, with no computation.
    Alias,
    /// Nothing of D6 names it.
    Unexplained,
}

impl Reason {
    fn text(self) -> &'static str {
        match self {
            Reason::Held => "held construction",
            Reason::Entry => "value entry",
            Reason::Alias => "alias prop",
            Reason::Unexplained => "unexplained",
        }
    }
}

/// A corpus image, opened, and the nodes under the node of a hole marked scalar.
struct Image {
    image: NxIrImageBuf,
    under_scalar: BTreeSet<u32>,
}

/// The corpus program's images, opened, by module identity.
fn images(program: &CorpusProgram) -> BTreeMap<String, Image> {
    program
        .images
        .iter()
        .map(|(identity, bytes)| {
            let image = NxIrImageBuf::open(bytes.clone()).expect("a corpus image opens");
            let under_scalar = under_scalar(&image);
            (
                identity.clone(),
                Image {
                    image,
                    under_scalar,
                },
            )
        })
        .collect()
}

/// Every node a hole marked scalar evaluates: its node and the nodes below it.
fn under_scalar(image: &NxIrImageBuf) -> BTreeSet<u32> {
    let artifact = image.image().to_artifact();
    let mut stack: Vec<u32> = artifact
        .templates
        .iter()
        .flat_map(|templates| &templates.templates)
        .flat_map(|template| &template.holes)
        .filter(|hole| matches!(hole.kind, VALUE | ITEMS) && hole.extra & SCALAR != 0)
        .map(|hole| hole.node)
        .collect();
    let mut found = BTreeSet::new();
    while let Some(node) = stack.pop() {
        if !found.insert(node) {
            continue;
        }
        if let Some(IrItem::List(entry)) = artifact.nodes.get(node as usize) {
            stack.extend(nx_ir::node_operands(entry));
        }
    }
    found
}

/// The reason a count at `site` moved by `delta`.
fn reason(images: &BTreeMap<String, Image>, site: &Json, event: &str, delta: i64) -> Reason {
    if delta >= 0 || event != "holeRun" {
        return Reason::Unexplained;
    }
    let Some(image) = site["module"]
        .as_str()
        .and_then(|module| images.get(module))
    else {
        return Reason::Unexplained;
    };
    let under_scalar = &image.under_scalar;
    let image = image.image.image();
    match site["kind"].as_str() {
        Some("node") => {
            let node = site["node"].as_u64().unwrap_or(u64::MAX) as u32;
            let kind = image
                .entry(Table::Nodes, node)
                .and_then(|cells| cells.get(0))
                .map(i64::from);
            match kind {
                Some(ELEMENT | COMPONENT | RECORD | UNION_CASE) => Reason::Held,
                Some(_) if under_scalar.contains(&node) => Reason::Entry,
                _ => Reason::Unexplained,
            }
        }
        Some("hole") => {
            let template = site["template"].as_u64().unwrap_or(u64::MAX) as usize;
            let hole = site["hole"].as_u64().unwrap_or(u64::MAX) as usize;
            let extra = image
                .templates()
                .and_then(|templates| templates.templates.get(template).cloned())
                .and_then(|template| template.holes.get(hole).map(|hole| hole.extra));
            match extra {
                Some(extra) if extra & ALIAS != 0 => Reason::Alias,
                Some(extra) if extra & SCALAR != 0 => Reason::Entry,
                _ => Reason::Unexplained,
            }
        }
        _ => Reason::Unexplained,
    }
}

/// A site's identity, without its counts.
fn site_key(site: &Json) -> String {
    let mut site = site.as_object().cloned().unwrap_or_default();
    site.retain(|key, _| {
        matches!(
            key.as_str(),
            "program" | "module" | "kind" | "name" | "node" | "template" | "hole"
        )
    });
    Json::Object(site).to_string()
}

/// Counts by site and event, each site's identity by its key, and the fuel recorded.
type Counts = (BTreeMap<(String, String), i64>, BTreeMap<String, Json>, i64);

/// Every count of every step's meter, summed by site and event.
fn counts(steps: &[(&str, &Json)]) -> Counts {
    let mut counts = BTreeMap::new();
    let mut sites = BTreeMap::new();
    let mut fuel = 0;
    for (program, step) in steps {
        fuel += step["fuel"].as_i64().unwrap_or(0);
        for site in step["meter"]["sites"].as_array().into_iter().flatten() {
            let mut site = site.clone();
            site["program"] = Json::from(*program);
            let site = &site;
            let key = site_key(site);
            for (event, count) in site.as_object().into_iter().flatten() {
                if let Some(count) = count.as_i64() {
                    if !matches!(event.as_str(), "node" | "template" | "hole") {
                        *counts.entry((key.clone(), event.clone())).or_insert(0) += count;
                    }
                }
            }
            sites.insert(key, site.clone());
        }
    }
    (counts, sites, fuel)
}

/// One golden's moves: its fuel before and after, and each reason's moved counts.
struct Moves {
    fuel: (i64, i64),
    reasons: BTreeMap<Reason, i64>,
    unexplained: Vec<String>,
}

fn moves(
    images: &BTreeMap<&str, BTreeMap<String, Image>>,
    old: &[(&str, &Json)],
    new: &[(&str, &Json)],
) -> Option<Moves> {
    let (old_counts, mut sites, old_fuel) = counts(old);
    let (new_counts, new_sites, new_fuel) = counts(new);
    sites.extend(new_sites);
    let mut keys: Vec<&(String, String)> = old_counts.keys().chain(new_counts.keys()).collect();
    keys.sort();
    keys.dedup();
    let mut reasons = BTreeMap::new();
    let mut unexplained = Vec::new();
    for key in keys {
        let delta =
            new_counts.get(key).copied().unwrap_or(0) - old_counts.get(key).copied().unwrap_or(0);
        if delta == 0 {
            continue;
        }
        let site = &sites[&key.0];
        let why = site["program"]
            .as_str()
            .and_then(|program| images.get(program))
            .map_or(Reason::Unexplained, |images| {
                reason(images, site, &key.1, delta)
            });
        *reasons.entry(why).or_insert(0) += delta;
        if why == Reason::Unexplained {
            unexplained.push(format!("{} {} {delta:+}", key.0, key.1));
        }
    }
    (old_fuel != new_fuel || !reasons.is_empty()).then_some(Moves {
        fuel: (old_fuel, new_fuel),
        reasons,
        unexplained,
    })
}

fn at_base(base: &str, path: &str) -> Option<Json> {
    let output = Command::new("git")
        .args(["show", &format!("{base}:{path}")])
        .current_dir(repository())
        .output()
        .expect("git runs");
    output
        .status
        .success()
        .then(|| serde_json::from_slice(&output.stdout).expect("the base golden parses"))
}

fn repository() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A script's recorded steps, the start first, each with the program whose images it runs: the
/// script's own, until a step reloads the session with another.
fn steps<'a>(program: &'a str, script: &'a Json, expected: &'a Json) -> Vec<(&'a str, &'a Json)> {
    let mut current = program;
    let mut steps = vec![(current, &expected["start"])];
    let written = script["steps"].as_array().into_iter().flatten();
    for (step, recorded) in written.zip(expected["steps"].as_array().into_iter().flatten()) {
        if let Some(reloaded) = step["reload"].as_str() {
            current = reloaded;
        }
        steps.push((current, recorded));
    }
    steps
}

fn line(name: &str, moves: &Moves) -> String {
    let reasons: Vec<String> = moves
        .reasons
        .iter()
        .map(|(reason, delta)| format!("{} {delta:+}", reason.text()))
        .collect();
    format!(
        "| `{name}` | {} | {} | {} |\n",
        moves.fuel.0,
        moves.fuel.1,
        reasons.join(", ")
    )
}

#[test]
fn golden_moves() {
    let Ok(base) = std::env::var("NX_GOLDEN_MOVES") else {
        return;
    };
    let corpus: BTreeMap<String, CorpusProgram> = load_corpus()
        .into_iter()
        .map(|program| (program.name.clone(), program))
        .collect();
    let opened: BTreeMap<&str, BTreeMap<String, Image>> = corpus
        .iter()
        .map(|(name, program)| (name.as_str(), images(program)))
        .collect();
    let value_stream = corpus_root().join("../value-stream");
    let mut out = String::new();
    let mut unexplained = Vec::new();
    let mut totals: BTreeMap<Reason, i64> = BTreeMap::new();
    let mut count = 0;

    let _ = writeln!(
        out,
        "# Golden moves\n\nGenerated by `NX_GOLDEN_MOVES={base} cargo test -p nx-ir-runtime \
         --features metered --test golden_moves`: each runtime golden whose fuel or meter moved \
         against `{base}`, its fuel summed over the calls that record it before and after (a \
         `realizeItem` or `dispatch` step records its meter but no fuel, so the moved counts can \
         exceed the fuel's move), and the moved `holeRun` counts by reason (D6): a *held construction* is a construction alone at a \
         block position, held with no leaf run; a *value entry* is a run below a hole marked \
         scalar, now one hole run; an *alias prop* is a prop computation an alias read \
         replaces. Batches, live item counts and every other field are unchanged.\n"
    );

    // Session scripts.
    let _ = writeln!(out, "## Session scripts\n\n| Script | Fuel before | Fuel after | Moved counts |\n| --- | --- | --- | --- |");
    let runtime = value_stream.join("runtime");
    let mut programs: Vec<_> = std::fs::read_dir(&runtime)
        .expect("the runtime goldens")
        .flatten()
        .collect();
    programs.sort_by_key(|entry| entry.file_name());
    for program in programs {
        let name = program.file_name().to_string_lossy().into_owned();
        if !opened.contains_key(name.as_str()) {
            continue;
        }
        let mut files: Vec<_> = std::fs::read_dir(program.path())
            .expect("a program's scripts")
            .flatten()
            .collect();
        files.sort_by_key(|entry| entry.file_name());
        for file in files {
            let file_name = file.file_name().to_string_lossy().into_owned();
            let Some(script) = file_name.strip_suffix(".expected.json") else {
                continue;
            };
            let path = format!("specs/value-stream/runtime/{name}/{file_name}");
            let new: Json =
                serde_json::from_str(&std::fs::read_to_string(file.path()).expect("a golden"))
                    .expect("json");
            let Some(old) = at_base(&base, &path) else {
                continue;
            };
            let script_path = program.path().join(format!("{script}.json"));
            let written: Json =
                serde_json::from_str(&std::fs::read_to_string(script_path).expect("a script"))
                    .expect("json");
            let Some(old_written) = at_base(
                &base,
                &format!("specs/value-stream/runtime/{name}/{script}.json"),
            ) else {
                continue;
            };
            if let Some(moved) = moves(
                &opened,
                &steps(&name, &old_written, &old),
                &steps(&name, &written, &new),
            ) {
                count += 1;
                for (reason, delta) in &moved.reasons {
                    *totals.entry(*reason).or_insert(0) += delta;
                }
                unexplained.extend(
                    moved
                        .unexplained
                        .iter()
                        .map(|what| format!("{name}/{script}: {what}")),
                );
                out.push_str(&line(&format!("{name}/{script}"), &moved));
            }
        }
    }

    // Render-once records.
    let _ = writeln!(out, "\n## Render-once records\n\n| Root | Fuel before | Fuel after | Moved counts |\n| --- | --- | --- | --- |");
    let render_once = value_stream.join("render-once");
    let mut files: Vec<_> = std::fs::read_dir(&render_once)
        .expect("the render-once records")
        .flatten()
        .collect();
    files.sort_by_key(|entry| entry.file_name());
    for file in files {
        let file_name = file.file_name().to_string_lossy().into_owned();
        let Some(name) = file_name.strip_suffix(".json") else {
            continue;
        };
        if !opened.contains_key(name) {
            continue;
        }
        let new: Json =
            serde_json::from_str(&std::fs::read_to_string(file.path()).expect("a record"))
                .expect("json");
        let Some(old) = at_base(
            &base,
            &format!("specs/value-stream/render-once/{file_name}"),
        ) else {
            continue;
        };
        for (root, record) in new.as_object().into_iter().flatten() {
            if let Some(moved) = moves(&opened, &[(name, &old[root])], &[(name, record)]) {
                count += 1;
                for (reason, delta) in &moved.reasons {
                    *totals.entry(*reason).or_insert(0) += delta;
                }
                unexplained.extend(
                    moved
                        .unexplained
                        .iter()
                        .map(|what| format!("{name} {root}: {what}")),
                );
                out.push_str(&line(&format!("{name} {root}"), &moved));
            }
        }
    }

    // Limit probes: their `maxFuel` sweeps follow the counts.
    let _ = writeln!(out, "\n## Limit probes\n\nA probe's `maxFuel` sweep lists where an outcome changes, so its values move with the fuel of the calls it sweeps; its `maxLiveNodes` and `maxLiveItems` sweeps do not move.\n\n| Probe | Moved |\n| --- | --- |");
    let probes = runtime.join("probes");
    let mut files: Vec<_> = std::fs::read_dir(&probes)
        .expect("the probes")
        .flatten()
        .collect();
    files.sort_by_key(|entry| entry.file_name());
    for file in files {
        let file_name = file.file_name().to_string_lossy().into_owned();
        let new: Json =
            serde_json::from_str(&std::fs::read_to_string(file.path()).expect("a probe"))
                .expect("json");
        let Some(old) = at_base(
            &base,
            &format!("specs/value-stream/runtime/probes/{file_name}"),
        ) else {
            continue;
        };
        let mut moved: Vec<String> = Vec::new();
        for (limit, sweep) in new["limits"].as_object().into_iter().flatten() {
            if old["limits"].get(limit.as_str()) != Some(sweep) {
                moved.push(format!("`limits.{limit}`"));
            }
        }
        let crossed = new["crossed"].as_array().map_or(&[][..], Vec::as_slice);
        let mut swept: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
        for (index, sweep) in crossed.iter().enumerate() {
            let entry = swept
                .entry(sweep["swept"].as_str().unwrap_or("?"))
                .or_default();
            entry.1 += 1;
            if old["crossed"].get(index) != Some(sweep) {
                entry.0 += 1;
            }
        }
        for (limit, (changed, all)) in swept {
            if changed > 0 {
                moved.push(format!("`crossed` sweeps of `{limit}`: {changed} of {all}"));
            }
        }
        if !moved.is_empty() {
            let _ = writeln!(out, "| `{file_name}` | {} |", moved.join(", "));
        }
    }

    let summary: Vec<String> = totals
        .iter()
        .map(|(reason, delta)| format!("{} {delta:+}", reason.text()))
        .collect();
    let _ = writeln!(
        out,
        "\n## Totals\n\n{count} goldens moved: {}.",
        summary.join(", ")
    );
    if !unexplained.is_empty() {
        let _ = writeln!(out, "\n## Unexplained\n");
        for what in &unexplained {
            let _ = writeln!(out, "- {what}");
        }
    }
    let path =
        repository().join("openspec/changes/archive/2026-12-14-add-lean-live-tree/golden-moves.md");
    std::fs::write(&path, out).expect("golden-moves.md is written");
    assert!(
        unexplained.is_empty(),
        "moves D6 does not explain:\n{}",
        unexplained.join("\n")
    );
}
