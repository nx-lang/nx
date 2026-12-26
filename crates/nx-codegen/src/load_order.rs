//! The order in which a generated module's top-level values are computed.
//!
//! <para>An NX value may read one declared below it or in another file. Generated JavaScript
//! computes a value where its `const` stands, and a `const` can't be read before that. So a module
//! emits each value after what the value reads. Two kinds of values have no such order, and are
//! computed at each read instead, as a value that reads the environment is: those that read a file
//! that imports theirs, since which of the two loads first depends on the importer, and those that
//! name a function which reads them back.</para>

use crate::formulas::{key, Key, Reads};
use crate::model::{CodegenDeclaration, CodegenDeclarationKind, CodegenModule};
use nx_program::RuntimeModuleId;
use nx_types::connected_groups;
use rustc_hash::{FxHashMap, FxHashSet};

/// The module's declarations in source order, but with what a top-level value reads, directly or
/// through the functions it names, moved above the value where it is declared below it.
pub(crate) fn load_order<'a>(
    module: &'a CodegenModule,
    reads: &FxHashMap<Key, Reads>,
) -> Vec<&'a CodegenDeclaration> {
    let by_key: FxHashMap<Key, &CodegenDeclaration> = module
        .declarations
        .iter()
        .map(|declaration| (key(&declaration.reference), declaration))
        .collect();
    let mut ordered = Vec::with_capacity(module.declarations.len());
    let mut placed = FxHashSet::default();
    for declaration in &module.declarations {
        if is_value(declaration) {
            place_after_reads(declaration, &by_key, reads, &mut placed, &mut ordered);
        } else if placed.insert(key(&declaration.reference)) {
            ordered.push(declaration);
        }
    }
    ordered
}

/// Places `value` after the constants its evaluation reaches. The walk keeps its own stack, since
/// a chain of values can be long.
fn place_after_reads<'a>(
    value: &'a CodegenDeclaration,
    by_key: &FxHashMap<Key, &'a CodegenDeclaration>,
    reads: &FxHashMap<Key, Reads>,
    placed: &mut FxHashSet<Key>,
    ordered: &mut Vec<&'a CodegenDeclaration>,
) {
    let named = |declaration: &CodegenDeclaration| match reads.get(&key(&declaration.reference)) {
        Some(reads) => reads.named.iter(),
        None => [].iter(),
    };
    // Functions and components stay where they are: JavaScript hoists the functions they become.
    let mut walked = FxHashSet::from_iter([key(&value.reference)]);
    let mut stack = vec![(value, named(value))];
    while let Some((declaration, rest)) = stack.last_mut() {
        if let Some(next) = rest.next() {
            if !placed.contains(next) && walked.insert(*next) {
                if let Some(next) = by_key.get(next) {
                    stack.push((next, named(next)));
                }
            }
            continue;
        }
        if is_constant(declaration) && placed.insert(key(&declaration.reference)) {
            ordered.push(declaration);
        }
        stack.pop();
    }
}

fn is_value(declaration: &CodegenDeclaration) -> bool {
    matches!(declaration.kind, CodegenDeclarationKind::Value { .. })
}

/// Whether a declaration becomes a `const` that a value can read.
fn is_constant(declaration: &CodegenDeclaration) -> bool {
    matches!(
        declaration.kind,
        CodegenDeclarationKind::Value { .. }
            | CodegenDeclarationKind::Union { .. }
            | CodegenDeclarationKind::Environment { .. }
    )
}

/// The top-level values that can't be computed when their module loads.
pub(crate) fn values_without_load_order(
    modules: &[CodegenModule],
    reads: &FxHashMap<Key, Reads>,
) -> FxHashSet<Key> {
    let mut found = readers_across_import_cycles(modules, reads);
    found.extend(declarations_that_reach_themselves(reads));
    modules
        .iter()
        .flat_map(|module| &module.declarations)
        .filter(|declaration| is_value(declaration))
        .map(|declaration| key(&declaration.reference))
        .filter(|key| found.contains(key))
        .collect()
}

/// The declarations on a circle of reads. Nothing computes itself, but `let menu = <Menu
/// pick={select} />` names a function that may read `menu` when it is called.
fn declarations_that_reach_themselves(reads: &FxHashMap<Key, Reads>) -> Vec<Key> {
    let keys: Vec<Key> = reads.keys().copied().collect();
    let indices: FxHashMap<Key, usize> =
        (0..).zip(&keys).map(|(index, key)| (*key, index)).collect();
    let graph: Vec<Vec<usize>> = keys
        .iter()
        .map(|key| {
            let named = reads[key].named.iter();
            named
                .filter_map(|read| indices.get(read).copied())
                .collect()
        })
        .collect();
    connected_groups(&graph)
        .into_iter()
        .filter(|group| group.len() > 1 || graph[group[0]].contains(&group[0]))
        .flatten()
        .map(|index| keys[index])
        .collect()
}

/// The declarations that read, directly or through what they name in their own file, another file
/// that imports theirs back.
fn readers_across_import_cycles(
    modules: &[CodegenModule],
    reads: &FxHashMap<Key, Reads>,
) -> FxHashSet<Key> {
    let imports: FxHashMap<RuntimeModuleId, FxHashSet<RuntimeModuleId>> = modules
        .iter()
        .map(|module| {
            let imported = module.imports.iter().map(|import| import.module_id);
            (module.id, imported.collect())
        })
        .collect();
    let reachable: FxHashMap<RuntimeModuleId, FxHashSet<RuntimeModuleId>> = modules
        .iter()
        .map(|module| (module.id, reachable_modules(module.id, &imports)))
        .collect();
    let reaches = |from, to| reachable.get(&from).is_some_and(|ids| ids.contains(&to));

    let mut found: FxHashSet<Key> = reads
        .iter()
        .filter(|((module, _), reads)| {
            reads
                .named
                .iter()
                .any(|(other, _)| other != module && reaches(*other, *module))
        })
        .map(|(key, _)| *key)
        .collect();
    crate::formulas::add_readers(&mut found, reads, |reader, read| reader.0 == read.0);
    found
}

fn reachable_modules(
    from: RuntimeModuleId,
    imports: &FxHashMap<RuntimeModuleId, FxHashSet<RuntimeModuleId>>,
) -> FxHashSet<RuntimeModuleId> {
    let mut reached = FxHashSet::default();
    let mut pending = vec![from];
    while let Some(module) = pending.pop() {
        for imported in imports.get(&module).into_iter().flatten() {
            if reached.insert(*imported) {
                pending.push(*imported);
            }
        }
    }
    reached
}
