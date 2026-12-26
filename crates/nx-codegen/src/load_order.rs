//! The order in which a generated module's top-level values are computed.
//!
//! <para>An NX value may read one declared below it or in another file. Generated JavaScript
//! computes a value where its `const` stands, and a `const` can't be read before that. So a module
//! emits each value after what the value reads. Files that import each other have no order that
//! works for both, since which one loads first depends on the importer; there a value that reads
//! the other file is computed at each read instead, as a value that reads the environment is.</para>

use crate::formulas::{key, Key, Reads};
use crate::model::{CodegenDeclaration, CodegenDeclarationKind, CodegenModule};
use nx_program::RuntimeModuleId;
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

/// The top-level values that read, directly or through what they name in their own file, another
/// file that imports theirs back.
pub(crate) fn values_across_import_cycles(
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
    modules
        .iter()
        .flat_map(|module| &module.declarations)
        .filter(|declaration| is_value(declaration))
        .map(|declaration| key(&declaration.reference))
        .filter(|key| found.contains(key))
        .collect()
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
