//! The order in which the types of declarations without one are inferred.
//!
//! <para>A value without a type, or a function without a result type, has the type of its source,
//! which may read others like it, above or below it or in another file. Each is listed with the ones
//! it reads, and the graph gives the order: what a declaration reads comes before it. A group of
//! declarations that all reach each other has no such order, and is reported.</para>

use nx_diagnostics::{Diagnostic, Label};
use nx_hir::{
    Item, LocalDefinitionId, PreparedBinding, PreparedBindingTarget, PreparedModule,
    PreparedNamespace, TopLevelUse,
};
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::VecDeque;

/// One module of an analysis, with the top-level names each of its functions and values uses.
pub(crate) struct OrderedModule<'a> {
    pub module: &'a PreparedModule,
    pub uses: &'a FxHashMap<LocalDefinitionId, Vec<TopLevelUse>>,
}

/// A value without a type, or a function without a result type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Untyped {
    /// The index of its module in the analysis.
    pub module: usize,
    pub definition: LocalDefinitionId,
}

/// Declarations to infer together: one, or all those of a cycle.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Group {
    /// The declarations, by file and then by position.
    pub members: Vec<Untyped>,
    /// A shortest cycle through the first member, from it to the one that reads it. Empty when
    /// the group is no cycle.
    pub cycle: Vec<Untyped>,
}

/// Declarations that all reach each other, counting every tag that names a value as a read of it.
///
/// <para>Whether such a tag reads the value is only known with its type: `<footer/>` calls a value
/// `footer` that is a function, and is the element where it isn't. A circle that only such tags
/// close is therefore inferred as if there were none, and [`Order::tag_cycle`] tells afterwards
/// whether there is one.</para>
#[derive(Debug)]
pub(crate) struct Component {
    /// The declarations in the order to infer them.
    pub groups: Vec<Group>,
    nodes: Vec<usize>,
}

/// The declarations without a type of an analysis, in the order to infer them.
pub(crate) struct Order<'a> {
    graph: Graph<'a>,
}

impl<'a> Order<'a> {
    pub fn new(modules: &'a [OrderedModule<'a>]) -> Self {
        Self {
            graph: Graph::new(modules),
        }
    }

    pub fn components(&self) -> Vec<Component> {
        let graph = &self.graph;
        let all: Vec<usize> = (0..graph.nodes.len()).collect();
        graph
            .components(&all, |_| true)
            .into_iter()
            .map(|nodes| {
                let sure = |read: &Read| !read.if_function;
                let groups = graph
                    .components(&nodes, |read| {
                        sure(read) && nodes.binary_search(&read.node).is_ok()
                    })
                    .into_iter()
                    .map(|members| Group {
                        cycle: graph.untyped(&graph.cycle_through(members[0], &members, sure)),
                        members: graph.untyped(&members),
                    })
                    .collect();
                Component { groups, nodes }
            })
            .collect()
    }

    /// A shortest cycle through the first declaration of `component` that is on one, now that
    /// `is_function` tells which values the tags that name them call. Empty when there is none.
    pub fn tag_cycle(
        &self,
        component: &Component,
        is_function: impl Fn(&Untyped) -> bool,
    ) -> Vec<Untyped> {
        let graph = &self.graph;
        let follow = |read: &Read| !read.if_function || is_function(&graph.nodes[read.node]);
        component
            .nodes
            .iter()
            .map(|node| graph.cycle_through(*node, &component.nodes, follow))
            .find(|cycle| !cycle.is_empty())
            .map(|cycle| graph.untyped(&cycle))
            .unwrap_or_default()
    }
}

/// The error for a group whose declarations read themselves, at the first of them.
pub(crate) fn cycle_diagnostic(
    modules: &[OrderedModule<'_>],
    file_name: &str,
    cycle: &[Untyped],
) -> Diagnostic {
    let first = cycle[0];
    let item = |untyped: &Untyped| untyped_item(modules[untyped.module].module, untyped.definition);
    let name = |untyped: &Untyped| {
        let name = item(untyped).name();
        if untyped.module == first.module {
            format!("`{name}`")
        } else {
            let module = modules[untyped.module].module.module_identity();
            format!("`{name}` in '{module}'")
        }
    };
    let first_name = item(&first).name().clone();
    let through = match &cycle[1..] {
        [] => String::new(),
        others => format!(
            " through {}",
            others.iter().map(name).collect::<Vec<_>>().join(", then ")
        ),
    };
    let is_function = |untyped: &Untyped| matches!(item(untyped), Item::Function(_));
    let message = if is_function(&first) {
        let uses = if cycle.len() == 1 { "calls" } else { "uses" };
        format!(
            "`{first_name}` {uses} itself{through}, so its result type can't be inferred; write \
             one, as in {}",
            function_example(item(&first))
        )
    } else if let Some(function) = cycle.iter().find(|untyped| is_function(untyped)) {
        format!(
            "`{first_name}` reads itself{through}, so its type can't be inferred; write a result \
             type for {}",
            name(function)
        )
    } else {
        format!(
            "`{first_name}` reads itself{through}, so it has no value to take a type from; if \
             that is intended, write its type, as in `let {first_name}: Type = …`"
        )
    };
    Diagnostic::error("inferred-type-cycle")
        .with_message(message)
        .with_label(Label::primary(file_name, item(&first).span()))
        .build()
}

/// How a function writes a result type, for a message.
fn function_example(item: &Item) -> String {
    let name = item.name();
    match item {
        Item::Function(function) if function.form == nx_hir::FunctionForm::Element => {
            format!("`let <{name} … />: Type = …`")
        }
        _ => format!("`let {name}(…): Type = …`"),
    }
}

fn untyped_item(module: &PreparedModule, definition: LocalDefinitionId) -> &Item {
    module
        .raw_module()
        .item_by_definition(definition)
        .expect("an untyped declaration is an item of its module")
}

/// A read of one node by another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Read {
    node: usize,
    /// Whether it is by a tag that names a value, which reads the value only if it is a function.
    if_function: bool,
}

struct Graph<'a> {
    modules: &'a [OrderedModule<'a>],
    module_indices: FxHashMap<&'a str, usize>,
    /// By file, and then by position, so that nothing depends on the order files are given in.
    nodes: Vec<Untyped>,
    indices: FxHashMap<(usize, LocalDefinitionId), usize>,
    /// What each node reads, in source order.
    reads: Vec<Vec<Read>>,
}

impl<'a> Graph<'a> {
    fn new(modules: &'a [OrderedModule<'a>]) -> Self {
        let module_indices = modules
            .iter()
            .enumerate()
            .map(|(index, module)| (module.module.module_identity(), index))
            .collect();
        let mut nodes = Vec::new();
        for (module, ordered) in modules.iter().enumerate() {
            for (index, item) in ordered.module.raw_module().items().iter().enumerate() {
                if is_untyped(item) {
                    nodes.push(Untyped {
                        module,
                        definition: nx_hir::local_definition_id(index),
                    });
                }
            }
        }
        nodes.sort_by_cached_key(|node| {
            let module = modules[node.module].module;
            (
                module.module_identity(),
                untyped_item(module, node.definition).span().start(),
                node.definition.as_u32(),
            )
        });
        let indices = nodes
            .iter()
            .enumerate()
            .map(|(index, node)| ((node.module, node.definition), index))
            .collect();
        let mut graph = Self {
            modules,
            module_indices,
            nodes,
            indices,
            reads: Vec::new(),
        };
        graph.reads = (0..graph.nodes.len())
            .map(|node| graph.reads_of(node))
            .collect();
        graph
    }

    fn untyped(&self, nodes: &[usize]) -> Vec<Untyped> {
        nodes.iter().map(|node| self.nodes[*node]).collect()
    }

    fn reads_of(&self, node: usize) -> Vec<Read> {
        let Untyped { module, definition } = self.nodes[node];
        let Some(uses) = self.modules[module].uses.get(&definition) else {
            return Vec::new();
        };
        let mut seen = FxHashSet::default();
        uses.iter()
            .filter_map(|found| self.read(module, found))
            .filter(|read| seen.insert(*read))
            .collect()
    }

    /// What a name used in a module reads, if it reaches a node.
    fn read(&self, module: usize, found: &TopLevelUse) -> Option<Read> {
        let prepared = self.modules[module].module;
        let node = |namespace| {
            let binding = prepared.resolve_binding(namespace, &found.name)?;
            self.node_of(module, binding)
        };
        if let Some(node) = node(PreparedNamespace::Value) {
            let Untyped { module, definition } = self.nodes[node];
            let item = untyped_item(self.modules[module].module, definition);
            return Some(Read {
                node,
                if_function: found.is_tag && matches!(item, Item::Value(_)),
            });
        }
        let node = found
            .is_tag
            .then(|| node(PreparedNamespace::Element))
            .flatten()?;
        Some(Read {
            node,
            if_function: false,
        })
    }

    fn node_of(&self, module: usize, binding: &PreparedBinding) -> Option<usize> {
        let (module, definition) = match &binding.target {
            PreparedBindingTarget::Local { definition_id } => (module, *definition_id),
            PreparedBindingTarget::Peer {
                module_identity,
                definition_id,
            } => (
                *self.module_indices.get(module_identity.as_str())?,
                *definition_id,
            ),
            PreparedBindingTarget::Imported { .. } => return None,
        };
        self.indices.get(&(module, definition)).copied()
    }

    /// The groups of `nodes` that all reach each other by the reads that `follow` accepts, each
    /// after the groups it reads.
    ///
    /// <para>Tarjan's algorithm, with its own stack: a long chain of declarations must not
    /// overflow the thread's.</para>
    fn components(&self, nodes: &[usize], follow: impl Fn(&Read) -> bool) -> Vec<Vec<usize>> {
        const UNSEEN: usize = usize::MAX;
        let mut index = vec![UNSEEN; self.nodes.len()];
        let mut low = vec![0; self.nodes.len()];
        let mut on_stack = vec![false; self.nodes.len()];
        let mut stack = Vec::new();
        let mut next = 0;
        let mut components = Vec::new();
        for root in nodes.iter().copied() {
            if index[root] != UNSEEN {
                continue;
            }
            // Each entry is a node and how many of its reads have been followed.
            let mut walk = vec![(root, 0)];
            while let Some((node, followed)) = walk.last_mut() {
                let node = *node;
                if *followed == 0 {
                    index[node] = next;
                    low[node] = next;
                    next += 1;
                    stack.push(node);
                    on_stack[node] = true;
                }
                if let Some(read) = self.reads[node].get(*followed) {
                    *followed += 1;
                    if !follow(read) {
                        continue;
                    }
                    let read = read.node;
                    if index[read] == UNSEEN {
                        walk.push((read, 0));
                    } else if on_stack[read] {
                        low[node] = low[node].min(index[read]);
                    }
                    continue;
                }
                walk.pop();
                if let Some((reader, _)) = walk.last() {
                    low[*reader] = low[*reader].min(low[node]);
                }
                if low[node] == index[node] {
                    let start = stack
                        .iter()
                        .rposition(|on_stack| *on_stack == node)
                        .expect("a node stays on the stack until its group is found");
                    let mut members = stack.split_off(start);
                    for member in &members {
                        on_stack[*member] = false;
                    }
                    members.sort_unstable();
                    components.push(members);
                }
            }
        }
        components
    }

    /// A shortest cycle from `start` through its group back to it, by the reads that `follow`
    /// accepts, or nothing when `start` is not on one.
    fn cycle_through(
        &self,
        start: usize,
        group: &[usize],
        follow: impl Fn(&Read) -> bool,
    ) -> Vec<usize> {
        let mut reached_from = FxHashMap::default();
        let mut queue = VecDeque::from([start]);
        while let Some(node) = queue.pop_front() {
            for read in self.reads[node].iter().filter(|read| follow(read)) {
                let read = read.node;
                if read == start {
                    let mut cycle = vec![node];
                    while let Some(from) = reached_from.get(cycle.last().expect("never empty")) {
                        cycle.push(*from);
                    }
                    cycle.reverse();
                    return cycle;
                }
                if group.binary_search(&read).is_ok() && !reached_from.contains_key(&read) {
                    reached_from.insert(read, node);
                    queue.push_back(read);
                }
            }
        }
        Vec::new()
    }
}

/// Whether an item's type is inferred.
pub(crate) fn is_untyped(item: &Item) -> bool {
    match item {
        Item::Value(value) => value.ty.is_none(),
        Item::Function(function) => function.return_type.is_none(),
        _ => false,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use nx_hir::{Name, SourceId};

    /// The modules of `files`, each file seeing the declarations of the others by name, and by
    /// name behind the file's own name as an alias: `red` of `ui.nx` is `red` and `ui.red`.
    pub(crate) fn prepared_modules(files: &[(&str, &str)]) -> Vec<PreparedModule> {
        let mut modules = files
            .iter()
            .map(|(identity, source)| {
                let parsed = nx_syntax::parse_str(source, identity);
                assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
                let tree = parsed.tree.expect("a tree");
                let lowered = nx_hir::lower(tree.root(), SourceId::new(0));
                PreparedModule::standalone(*identity, lowered)
            })
            .collect::<Vec<_>>();
        let mut bindings = Vec::new();
        for (module, peer) in (0..files.len()).flat_map(|a| (0..files.len()).map(move |b| (a, b))) {
            if module == peer {
                continue;
            }
            let identity = modules[peer].module_identity().to_string();
            let alias = identity.trim_end_matches(".nx");
            for (index, item) in modules[peer].raw_module().items().iter().enumerate() {
                let kind = nx_hir::prepared_item_kind(item);
                for namespace in kind.namespaces() {
                    for visible in [item.name().to_string(), format!("{alias}.{}", item.name())] {
                        bindings.push((
                            module,
                            PreparedBinding {
                                visible_name: Name::new(&visible),
                                namespace: *namespace,
                                kind,
                                origin: nx_hir::PreparedBindingOrigin::Peer {
                                    module_identity: identity.clone(),
                                },
                                target: PreparedBindingTarget::Peer {
                                    module_identity: identity.clone(),
                                    definition_id: nx_hir::local_definition_id(index),
                                },
                            },
                        ));
                    }
                }
            }
        }
        let raw = modules
            .iter()
            .map(|module| {
                (
                    module.module_identity().to_string(),
                    std::sync::Arc::new(module.raw_module().clone()),
                )
            })
            .collect::<Vec<_>>();
        for module in &mut modules {
            for (identity, peer) in &raw {
                module.add_peer_module(identity.clone(), peer.clone());
            }
        }
        for (module, binding) in bindings {
            modules[module].insert_binding(binding);
        }
        modules
    }

    /// The groups of `files`. A cycle is written `a -> b -> a`, and other members of its group
    /// follow in brackets.
    fn order(files: &[(&str, &str)]) -> Vec<String> {
        let modules = prepared_modules(files);
        let uses = modules
            .iter()
            .map(|module| {
                let (scopes, _) = nx_hir::build_scopes(module);
                nx_hir::check_names(module, &scopes).uses
            })
            .collect::<Vec<_>>();
        let ordered = modules
            .iter()
            .zip(&uses)
            .map(|(module, uses)| OrderedModule { module, uses })
            .collect::<Vec<_>>();
        let name = |untyped: &Untyped| {
            untyped_item(&modules[untyped.module], untyped.definition)
                .name()
                .to_string()
        };
        Order::new(&ordered)
            .components()
            .iter()
            .flat_map(|component| &component.groups)
            .map(|group| {
                if group.cycle.is_empty() {
                    assert_eq!(group.members.len(), 1);
                    return name(&group.members[0]);
                }
                let cycle = group.cycle.iter().map(name).collect::<Vec<_>>();
                let others = group
                    .members
                    .iter()
                    .filter(|member| !group.cycle.contains(member))
                    .map(|member| format!(" [{}]", name(member)))
                    .collect::<String>();
                format!("{} -> {}{others}", cycle.join(" -> "), cycle[0])
            })
            .collect()
    }

    fn order_of(source: &str) -> Vec<String> {
        order(&[("main.nx", source)])
    }

    #[test]
    fn what_a_declaration_reads_comes_first() {
        assert_eq!(
            order_of("let a = {b + c}\nlet b = {d()}\nlet c = 1\nlet d() = { 2 }\n"),
            ["d", "b", "c", "a"]
        );
        // A written type ends it: `b` reads `a`, whose type is known.
        assert_eq!(order_of("let a: int = {b}\nlet b = {a}\n"), ["b"]);
    }

    #[test]
    fn a_shadowed_name_reads_nothing() {
        assert_eq!(
            order_of(
                "let f(f: int, xs: int*) = { for g in xs { f + g } }\nlet g() = { f(1, 2) }\n"
            ),
            ["f", "g"]
        );
        // The default is evaluated outside the function's own name, in its parameters.
        assert_eq!(
            order_of("let f(a: int, b: int = {a}) = { b }\nlet a = { f(1) }\n"),
            ["f", "a"]
        );
    }

    #[test]
    fn a_default_reads() {
        assert_eq!(
            order_of("let f(a: int = {b}) = { a }\nlet b = { f() }\n"),
            ["f -> b -> f"]
        );
    }

    #[test]
    fn a_bare_name_that_is_a_case_reads_nothing() {
        assert_eq!(
            order_of("let mode: Mode = dark\ntype Mode = light | dark\n"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_tag_reads_the_function_it_calls() {
        assert_eq!(
            order_of("let page = <Title/>\nlet <Title/> = <b/>\n"),
            ["Title", "page"]
        );
        assert_eq!(order_of("let <Tree/> = <b><Tree/></b>\n"), ["Tree -> Tree"]);
        // A tag that names a value may call it, so the value comes first where it can.
        assert_eq!(
            order_of("let show = <pick/>\nlet pick = {count}\nlet count() = { 2 }\n"),
            ["count", "pick", "show"]
        );
        assert_eq!(order_of("let div = <div/>\n"), ["div"]);
        assert_eq!(order_of("let a = <b/>\nlet b = <a/>\n"), ["a", "b"]);
        // One that only closes a circle is taken for an element until the types are known.
        assert_eq!(
            order_of("let footer = {site}\nlet site = <footer/>\n"),
            ["site", "footer"]
        );
    }

    /// A tag closes a cycle only when the value it names is a function.
    #[test]
    fn a_tag_that_names_a_value_closes_a_cycle_when_it_is_called() {
        let analyze = |source: &str| {
            let result = crate::check_str(source, "main.nx");
            let codes = result.diagnostics.iter();
            codes
                .map(|diagnostic| diagnostic.message().to_string())
                .collect::<Vec<_>>()
        };
        for source in [
            "let footer = {site}\nlet site = <footer><p/></footer>\n",
            "let footer = {if true {site} else {<div/>}}\nlet site = <footer/>\n",
            "type Layout = { part: object }\nlet section = {layout.part}\n\
             let layout = <Layout part=<section/> />\n",
            "let nav = {wrap(menu)}\nlet menu = <nav/>\n\
             let wrap(content: object): object = {content}\n",
        ] {
            assert_eq!(analyze(source), Vec::<String>::new(), "{source}");
        }
        assert_eq!(
            analyze("let s: string = {div}\nlet div = {mk}\nlet mk(x: int) = <div x={x}/>\n"),
            [
                "`div` reads itself through `mk`, so its type can't be inferred; write a result \
                 type for `mk`"
            ]
        );
    }

    #[test]
    fn a_component_is_not_read() {
        assert_eq!(
            order_of("let dot = <Dot/>\ncomponent <Dot/> = { <b>{size}</b> }\nlet size = {dot}\n"),
            ["dot", "size"]
        );
    }

    #[test]
    fn a_cycle_starts_at_its_first_declaration_and_is_the_shortest() {
        assert_eq!(
            order_of("let z = {a}\nlet a = {b + c}\nlet b = {c}\nlet c = {a}\n"),
            ["a -> c -> a [b]", "z"]
        );
        assert_eq!(order_of("let f(n: int) = { f(n - 1) }\n"), ["f -> f"]);
    }

    #[test]
    fn files_that_import_each_other_are_ordered_together() {
        let a = ("a.nx", "let x = {y}\nlet w = 1\n");
        let b = ("b.nx", "let y = {a.w + z}\nlet z = 3\n");
        let expected = ["w", "z", "y", "x"];
        assert_eq!(order(&[a, b]), expected);
        assert_eq!(order(&[b, a]), expected, "whatever order the files are in");

        let a = ("a.nx", "let x = {b.y}\n");
        let b = ("b.nx", "let y = {a.x}\n");
        assert_eq!(
            order(&[b, a]),
            ["x -> y -> x"],
            "the first file's is the first"
        );
    }

    #[test]
    fn a_long_chain_stays_within_the_stack() {
        let chain = |tag: bool| {
            (0..4_000)
                .map(|n| match tag {
                    true => format!("let v{n} = <v{}/>\n", n + 1),
                    false => format!("let v{n} = {{v{}}}\n", n + 1),
                })
                .collect::<String>()
                + "let v4000 = 1\n"
        };
        for tag in [false, true] {
            assert_eq!(order_of(&chain(tag)).len(), 4_001);
        }
    }
}
