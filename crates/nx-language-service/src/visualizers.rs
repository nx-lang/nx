//! Resolving the visualizer declarations a document's program loads, and a host's visualizer
//! modules, into one visualizer per declaration.
//!
//! <para>Visualizer declarations apply in order, each later one overriding only what it sets: along
//! inheritance from the furthest base to the declaration itself, and at each step the visualizer in
//! the declaring module, then those in the program's other modules, then the host's visualizer
//! modules in the order the host names them. `PropertyVisualizer`s merge by `property`, and
//! `CaseVisualizer`s by `case`.</para>

use crate::{DeclarationOrigin, WorkspaceDeclarations};
use nx_hir::VisualizerRecord;
use nx_program::{
    ProgramModule, ProgramVisualizer, VisualizerAttribute, VisualizerChild, VisualizerChoice,
    VisualizerValue,
};
use rustc_hash::{FxHashMap, FxHashSet};

/// The visualizer declarations that apply to one document's program, by target.
#[derive(Debug, Default)]
pub(crate) struct ProgramVisualizers {
    loaded_modules: FxHashSet<String>,
    /// Each target's visualizer declarations from the program, the declaring module's first.
    program: FxHashMap<DeclarationOrigin, Vec<ProgramVisualizer>>,
    /// Each target's visualizer declarations from the host's visualizer modules, in the order
    /// named.
    host: FxHashMap<DeclarationOrigin, Vec<ProgramVisualizer>>,
    /// The host visualizer modules the snapshot does not hold.
    pub missing: Vec<String>,
}

impl ProgramVisualizers {
    /// Gathers the visualizer declarations of the program whose entry is `entry`, and of the host
    /// visualizer modules named in `hosts`.
    ///
    /// <para>Two visualizer declarations of one target in two program modules that do not declare
    /// it are a `duplicate-visualizer` error, which analysis reports, and neither applies. A
    /// visualizer declaration with errors counts as one of two such, and never applies
    /// itself.</para>
    pub fn gather(
        workspace: &WorkspaceDeclarations,
        entry: &str,
        is_document: impl Fn(&str) -> bool,
        build_context: &nx_program::ProgramBuildContext,
        hosts: &[String],
    ) -> Self {
        let modules = nx_program::program_modules(
            entry,
            |identity| {
                is_document(identity)
                    .then(|| workspace.artifact(identity))
                    .flatten()
                    .map(|artifact| artifact.imports.as_slice())
            },
            build_context,
        );
        let visualizers =
            nx_program::program_visualizers(&modules, |identity| workspace.artifact(identity));
        let duplicates = nx_program::duplicate_program_visualizers(&visualizers)
            .into_iter()
            .map(|(origin, _)| origin)
            .collect::<FxHashSet<_>>();

        let mut gathered = ProgramVisualizers {
            loaded_modules: modules
                .iter()
                .map(|module| module.identity.clone())
                .collect(),
            ..ProgramVisualizers::default()
        };
        // The declaring module's visualizer declaration applies before any other module's.
        let (declaring, others): (Vec<_>, Vec<_>) = visualizers
            .into_iter()
            .partition(ProgramVisualizer::is_in_declaring_module);
        for visualizer in declaring
            .into_iter()
            .chain(
                others
                    .into_iter()
                    .filter(|visualizer| !duplicates.contains(&visualizer.target.origin)),
            )
            .filter(|visualizer| visualizer.clean)
        {
            gathered
                .program
                .entry(origin_of(&visualizer))
                .or_default()
                .push(visualizer);
        }

        for host in hosts {
            if !is_document(host) || workspace.artifact(host).is_none() {
                gathered.missing.push(host.clone());
                continue;
            }
            let module = [ProgramModule {
                identity: host.clone(),
                via: None,
            }];
            for visualizer in
                nx_program::program_visualizers(&module, |identity| workspace.artifact(identity))
                    .into_iter()
                    .filter(|visualizer| visualizer.clean)
            {
                gathered
                    .host
                    .entry(origin_of(&visualizer))
                    .or_default()
                    .push(visualizer);
            }
        }
        gathered
    }

    /// All program/host targets, including targets not referenced directly by the entry document.
    pub fn targets(&self, workspace: &WorkspaceDeclarations) -> Vec<DeclarationOrigin> {
        let mut targets: Vec<_> = self
            .program
            .keys()
            .chain(self.host.keys())
            .filter(|origin| self.loaded_modules.contains(&origin.0))
            .cloned()
            .collect();
        targets.extend(
            workspace
                .by_origin
                .keys()
                .filter(|origin| {
                    self.loaded_modules.contains(&origin.0)
                        && crate::source_tree::base_chain(workspace, origin)
                            .iter()
                            .chain(std::iter::once(*origin))
                            .any(|step| self.of(step).next().is_some())
                })
                .cloned(),
        );
        targets.sort_by_key(|(module, id)| (module.clone(), id.as_u32()));
        targets.dedup();
        targets
    }

    /// The program's visualizer declarations that apply and that `module` holds, each with its
    /// target, in no set order.
    pub fn declared_in<'a>(
        &'a self,
        module: &'a str,
    ) -> impl Iterator<Item = (&'a DeclarationOrigin, &'a ProgramVisualizer)> + 'a {
        self.program.iter().flat_map(move |(origin, visualizers)| {
            visualizers
                .iter()
                .filter(move |visualizer| visualizer.module == module)
                .map(move |visualizer| (origin, visualizer))
        })
    }

    /// The visualizer declarations of `origin`, in the order they apply.
    fn of(&self, origin: &DeclarationOrigin) -> impl Iterator<Item = &ProgramVisualizer> {
        self.program
            .get(origin)
            .into_iter()
            .flatten()
            .chain(self.host.get(origin).into_iter().flatten())
    }

    /// The resolved visualizer of the declaration at `origin`, whose bases are `chain`, nearest
    /// first; `None` when no visualizer declaration of it or of a base applies.
    pub fn resolve(
        &self,
        origin: &DeclarationOrigin,
        chain: &[DeclarationOrigin],
    ) -> Option<ResolvedVisualizer> {
        let mut resolved: Option<ResolvedVisualizer> = None;
        for step in chain.iter().rev().chain(std::iter::once(origin)) {
            for visualizer in self.of(step) {
                let current = resolved
                    .get_or_insert_with(|| ResolvedVisualizer::new(visualizer.value.record));
                current.apply(&visualizer.value, step == origin);
            }
        }
        resolved
    }
}

fn origin_of(visualizer: &ProgramVisualizer) -> DeclarationOrigin {
    (
        visualizer.target.origin.module_identity().to_string(),
        visualizer.target.origin.definition_id(),
    )
}

/// One declaration's visualizer, with every visualizer declaration that applies to it merged in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ResolvedVisualizer {
    pub record: Option<VisualizerRecord>,
    pub title: Option<String>,
    pub id: Option<String>,
    pub id_position: Option<String>,
    pub icon: Option<String>,
    /// The name the kind reads by. Only a visualizer declaration of the kind itself sets it: a kind
    /// does not inherit its base's.
    pub label: Option<String>,
    /// `true` or `false`: whether an element value reads its properties on its field's line.
    pub inline: Option<String>,
    /// `true` or `false`: whether an element starts collapsed to its line.
    pub collapsed: Option<String>,
    pub preview: Option<String>,
    pub format: Option<String>,
    /// Every editor hint the `ValueVisualizer`s write, by name, as text, the latest first: a reader
    /// takes the first of a name that fits the value, so a later hint that does not fit leaves an
    /// earlier one in force.
    pub hints: Vec<(String, String)>,
    /// The choices of each `ValueVisualizer` that gives any, the latest first: a reader takes the
    /// first set any of whose choices fit, whole.
    pub choices: Vec<Vec<VisualizerChoice>>,
    /// The property visualizers, in their resolved order.
    pub properties: Vec<ResolvedChild>,
    /// Each case of a union a `CaseVisualizer` describes, and its latest description, in the order
    /// the cases were first described. An empty description, written to clear an earlier one, is
    /// kept empty.
    pub case_descriptions: Vec<(String, String)>,
}

/// The editor hints a `PropertyVisualizer` or a `ValueVisualizer` may set as attributes,
/// `multiline` and `placeholder` on a `PropertyVisualizer` only. Choices are their content.
pub(crate) const EDITOR_HINTS: [&str; 6] =
    ["editor", "min", "max", "step", "multiline", "placeholder"];

/// One merged `PropertyVisualizer`: the property it describes, the attributes it sets (the latest
/// of each name), every editor hint and set of choices those merged write, the latest first, as for
/// a `ValueVisualizer`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ResolvedChild {
    pub property: String,
    pub attributes: Vec<(String, String)>,
    pub hints: Vec<(String, String)>,
    pub choices: Vec<Vec<VisualizerChoice>>,
}

impl ResolvedChild {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    fn set(&mut self, name: &str, value: String) {
        match self.attributes.iter_mut().find(|(key, _)| key == name) {
            Some((_, existing)) => *existing = value,
            None => self.attributes.push((name.to_string(), value)),
        }
    }
}

impl ResolvedVisualizer {
    fn new(record: VisualizerRecord) -> Self {
        Self {
            record: Some(record),
            ..Self::default()
        }
    }

    /// Applies one visualizer declaration's value over what earlier ones resolved; `own` when it
    /// is a declaration of the resolved kind itself rather than of a base.
    fn apply(&mut self, value: &VisualizerValue, own: bool) {
        let text = |name: &str| {
            value
                .attribute(name)
                .map(VisualizerAttribute::text)
                .filter(|text| is_known_value(name, text))
        };
        for (slot, name) in [
            (&mut self.title, "title"),
            (&mut self.id, "id"),
            (&mut self.id_position, "idPosition"),
            (&mut self.icon, "icon"),
            (&mut self.inline, "inline"),
            (&mut self.collapsed, "collapsed"),
            (&mut self.format, "format"),
        ] {
            if let Some(value) = text(name) {
                *slot = Some(value);
            }
        }
        if own {
            if let Some(label) = text("label") {
                self.label = Some(label);
            }
        }
        if let Some(preview) = &value.preview {
            self.preview = Some(preview.clone());
        }
        match value.record {
            VisualizerRecord::Element | VisualizerRecord::Function => {
                // The later visualizer's property visualizers come first, in its order; the earlier
                // ones it does not name follow in theirs. Two of one property in one visualizer
                // merge too.
                let mut earlier = std::mem::take(&mut self.properties);
                for child in &value.children {
                    let Some(property) = property_of(child) else {
                        continue;
                    };
                    if let Some(merged) = self
                        .properties
                        .iter_mut()
                        .find(|existing| existing.property == property)
                    {
                        merge_child(merged, child);
                        continue;
                    }
                    let mut merged = match earlier
                        .iter()
                        .position(|existing| existing.property == property)
                    {
                        Some(index) => earlier.remove(index),
                        None => ResolvedChild {
                            property,
                            ..ResolvedChild::default()
                        },
                    };
                    merge_child(&mut merged, child);
                    self.properties.push(merged);
                }
                self.properties.extend(earlier);
            }
            VisualizerRecord::Union => {
                for child in &value.children {
                    let Some(case) = child.attribute("case").map(VisualizerAttribute::text) else {
                        continue;
                    };
                    let Some(VisualizerAttribute::Text(description)) =
                        child.attribute("description")
                    else {
                        continue;
                    };
                    let description = description.trim().to_string();
                    match self
                        .case_descriptions
                        .iter_mut()
                        .find(|(name, _)| *name == case)
                    {
                        Some((_, existing)) => *existing = description,
                        None => self.case_descriptions.push((case, description)),
                    }
                }
            }
            VisualizerRecord::Value => {
                if !value.choices.is_empty() {
                    self.choices.insert(0, value.choices.clone());
                }
                for name in EDITOR_HINTS {
                    if let Some(value) = text(name) {
                        self.hints.insert(0, (name.to_string(), value));
                    }
                }
            }
        }
    }
}

fn property_of(child: &VisualizerChild) -> Option<String> {
    child.attribute("property").map(VisualizerAttribute::text)
}

fn merge_child(merged: &mut ResolvedChild, child: &VisualizerChild) {
    if !child.choices.is_empty() {
        merged.choices.insert(0, child.choices.clone());
    }
    for (name, value) in &child.attributes {
        let text = value.text();
        if name != "property" && is_known_value(name, &text) {
            if EDITOR_HINTS.contains(&name.as_str()) {
                merged.hints.insert(0, (name.clone(), text.clone()));
            }
            merged.set(name, text);
        }
    }
}

/// Whether `text` is a value the visualizer protocol allows for the attribute `name`. Analysis
/// already rejects any other, and a visualizer declaration with an error never applies; this keeps
/// a value outside the protocol's unions from reaching a reader all the same.
fn is_known_value(name: &str, text: &str) -> bool {
    match name {
        "idPosition" => matches!(text, "start" | "end"),
        "format" => matches!(text, "id" | "color"),
        "inline" | "collapsed" => matches!(text, "true" | "false"),
        "editor" => matches!(text, "field" | "dropdown"),
        _ => true,
    }
}
