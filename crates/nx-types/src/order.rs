//! The order in which the types of declarations without one are inferred.
//!
//! <para>A value without a type, or a function without a result type, has the type of its source,
//! which may read others like it, above or below it or in another file. Each is listed with the ones
//! it reads, and the graph gives the order: what a declaration reads comes before it. A group of
//! declarations that all reach each other has no such order, and is reported.</para>

use nx_diagnostics::{Diagnostic, Label};
use nx_hir::{
    ast, ExprId, Item, LocalDefinitionId, PreparedBinding, PreparedBindingTarget, PreparedModule,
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

/// The declarations without a type in `modules`, in the order to infer them.
pub(crate) fn untyped_declarations(modules: &[OrderedModule<'_>]) -> Vec<Group> {
    let graph = Graph::new(modules);
    graph
        .components()
        .into_iter()
        .map(|members| {
            let cycle = graph.cycle_through(members[0], &members);
            Group {
                members: members.iter().map(|node| graph.nodes[*node]).collect(),
                cycle: cycle.iter().map(|node| graph.nodes[*node]).collect(),
            }
        })
        .collect()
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

/// How many declarations to look through for whether a tag calls a function, so that a long chain
/// of them stays within the thread's stack. Past it, the tag is taken to call one.
const MAX_JUDGED: usize = 64;

struct Graph<'a> {
    modules: &'a [OrderedModule<'a>],
    module_indices: FxHashMap<&'a str, usize>,
    /// By file, and then by position, so that nothing depends on the order files are given in.
    nodes: Vec<Untyped>,
    indices: FxHashMap<(usize, LocalDefinitionId), usize>,
    /// The nodes that each node reads, in source order.
    reads: Vec<Vec<usize>>,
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

    fn reads_of(&self, node: usize) -> Vec<usize> {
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

    /// The node that a name used in a module reads, if it reaches one.
    fn read(&self, module: usize, found: &TopLevelUse) -> Option<usize> {
        let prepared = self.modules[module].module;
        if let Some(node) = prepared
            .resolve_binding(PreparedNamespace::Value, &found.name)
            .and_then(|binding| self.node_of(module, binding))
        {
            // A tag calls a value only when the value is a function: in `let div = <div />` it
            // is the element, and the value reads nothing.
            if !found.is_tag || self.may_be_function(node, &mut FxHashSet::default()) {
                return Some(node);
            }
        }
        found
            .is_tag
            .then(|| prepared.resolve_binding(PreparedNamespace::Element, &found.name))
            .flatten()
            .and_then(|binding| self.node_of(module, binding))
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

    /// Whether the value of a node may be a function, judged by its source: false only when the
    /// source can't produce one. `visiting` holds the nodes being judged, which a source that
    /// goes in a circle reaches again and says nothing by.
    fn may_be_function(&self, node: usize, visiting: &mut FxHashSet<usize>) -> bool {
        if visiting.len() > MAX_JUDGED {
            return true;
        }
        if !visiting.insert(node) {
            return false;
        }
        let Untyped { module, definition } = self.nodes[node];
        match untyped_item(self.modules[module].module, definition) {
            Item::Value(value) => self.may_produce_function(module, value.value, visiting),
            _ => true,
        }
    }

    fn may_produce_function(
        &self,
        module: usize,
        expr: ExprId,
        visiting: &mut FxHashSet<usize>,
    ) -> bool {
        let raw = self.modules[module].module.raw_module();
        match raw.expr(expr) {
            ast::Expr::Array { elements, .. } => {
                matches!(elements[..], [only] if self.may_produce_function(module, only, visiting))
            }
            ast::Expr::If {
                then_branch,
                else_branch,
                ..
            } => {
                self.may_produce_function(module, *then_branch, visiting)
                    || else_branch
                        .is_some_and(|branch| self.may_produce_function(module, branch, visiting))
            }
            ast::Expr::Match {
                arms, else_branch, ..
            } => {
                arms.iter()
                    .any(|arm| self.may_produce_function(module, arm.body, visiting))
                    || else_branch
                        .is_some_and(|branch| self.may_produce_function(module, branch, visiting))
            }
            ast::Expr::Element { element, .. } => {
                let tag = &raw.element(*element).tag;
                let prepared = self.modules[module].module;
                [PreparedNamespace::Value, PreparedNamespace::Element]
                    .into_iter()
                    .filter_map(|namespace| prepared.resolve_binding(namespace, tag))
                    .any(|binding| self.element_may_be_function(module, binding, visiting))
            }
            ast::Expr::Literal(_)
            | ast::Expr::SuffixedLiteral { .. }
            | ast::Expr::StandardColor { .. }
            | ast::Expr::StandardMath { .. }
            | ast::Expr::BinaryOp { .. }
            | ast::Expr::UnaryOp { .. }
            | ast::Expr::Concat { .. }
            | ast::Expr::ToText { .. }
            | ast::Expr::Range { .. }
            | ast::Expr::Exists { .. }
            | ast::Expr::For { .. }
            | ast::Expr::RecordLiteral { .. }
            | ast::Expr::With { .. }
            | ast::Expr::EnvUpdate { .. }
            | ast::Expr::ResolvedUnionCase { .. } => false,
            _ => true,
        }
    }

    /// Whether an element whose tag reaches `binding` may be a function: only when the tag calls
    /// one that may return a function.
    fn element_may_be_function(
        &self,
        module: usize,
        binding: &PreparedBinding,
        visiting: &mut FxHashSet<usize>,
    ) -> bool {
        match binding.kind {
            nx_hir::PreparedItemKind::Function | nx_hir::PreparedItemKind::Value => {}
            _ => return false,
        }
        let Some(node) = self.node_of(module, binding) else {
            // Its type is written, or a library's.
            return true;
        };
        let Untyped { module, definition } = self.nodes[node];
        match untyped_item(self.modules[module].module, definition) {
            Item::Function(function) => {
                let body = function.body;
                visiting.insert(node) && self.may_produce_function(module, body, visiting)
            }
            _ => self.may_be_function(node, visiting),
        }
    }

    /// The groups of nodes that all reach each other, each after the groups it reads.
    ///
    /// <para>Tarjan's algorithm, with its own stack: a long chain of declarations must not
    /// overflow the thread's.</para>
    fn components(&self) -> Vec<Vec<usize>> {
        const UNSEEN: usize = usize::MAX;
        let mut index = vec![UNSEEN; self.nodes.len()];
        let mut low = vec![0; self.nodes.len()];
        let mut on_stack = vec![false; self.nodes.len()];
        let mut stack = Vec::new();
        let mut next = 0;
        let mut components = Vec::new();
        for root in 0..self.nodes.len() {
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
                if let Some(read) = self.reads[node].get(*followed).copied() {
                    *followed += 1;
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

    /// A shortest cycle from `start` through its group back to it, or nothing when `start` is not
    /// on one.
    fn cycle_through(&self, start: usize, group: &[usize]) -> Vec<usize> {
        let mut reached_from = FxHashMap::default();
        let mut queue = VecDeque::from([start]);
        while let Some(node) = queue.pop_front() {
            for read in &self.reads[node] {
                if *read == start {
                    let mut cycle = vec![node];
                    while let Some(from) = reached_from.get(cycle.last().expect("never empty")) {
                        cycle.push(*from);
                    }
                    cycle.reverse();
                    return cycle;
                }
                if group.binary_search(read).is_ok() && !reached_from.contains_key(read) {
                    reached_from.insert(*read, node);
                    queue.push_back(*read);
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
mod tests {
    use super::*;
    use nx_hir::{Name, SourceId};

    /// The groups of `files`, each file seeing the declarations of the others by name, and by
    /// name behind the file's own name as an alias: `red` of `ui.nx` is `red` and `ui.red`.
    /// A cycle is written `a -> b -> a`, and other members of its group follow in brackets.
    fn order(files: &[(&str, &str)]) -> Vec<String> {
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
        untyped_declarations(&ordered)
            .iter()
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
        // A tag calls a value only where that may be a function.
        assert_eq!(
            order_of("let show = <pick/>\nlet pick = {count}\nlet count() = { 2 }\n"),
            ["count", "pick", "show"]
        );
        assert_eq!(order_of("let div = <div/>\n"), ["div"]);
        assert_eq!(order_of("let a = <b/>\nlet b = <a/>\n"), ["a", "b"]);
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
