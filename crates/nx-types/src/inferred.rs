//! The types that analysis inferred for declarations that write none.

use crate::{ty::DeclaringOrigin, Type};
use nx_hir::{LocalDefinitionId, PreparedModule};
use rustc_hash::FxHashMap;

/// What analysis inferred for one module's declarations without a type: the type of each value, and
/// the result type of each function. A declaration whose type an error hides is not in it.
pub type ModuleInferredTypes = FxHashMap<LocalDefinitionId, Type>;

/// The inferred types an analysis can read: those of the libraries, found before it began, and
/// those it has found for its own modules so far.
#[derive(Debug, Default)]
pub struct InferredTypes<'a> {
    libraries: FxHashMap<&'a str, &'a ModuleInferredTypes>,
    analyzed: FxHashMap<DeclaringOrigin, Type>,
}

impl<'a> InferredTypes<'a> {
    /// The types that the analysis of a library found for its module `identity`.
    pub fn add_library_module(&mut self, identity: &'a str, types: &'a ModuleInferredTypes) {
        self.libraries.insert(identity, types);
    }

    pub(crate) fn insert(&mut self, origin: DeclaringOrigin, ty: Type) {
        self.analyzed.insert(origin, ty);
    }

    /// Forgets what was inferred for the modules of the analysis, to infer them again.
    pub(crate) fn clear_analyzed(&mut self) {
        self.analyzed.clear();
    }

    /// What was inferred for a module of the analysis.
    pub(crate) fn of_module(&self, module: &PreparedModule) -> ModuleInferredTypes {
        (0..module.raw_module().items().len())
            .map(nx_hir::local_definition_id)
            .filter_map(|definition| {
                let origin = DeclaringOrigin::new(module.module_identity(), definition);
                Some((definition, self.analyzed.get(&origin)?.clone()))
            })
            .collect()
    }

    /// The type of a value, or the result type of a function, at `origin`.
    pub(crate) fn get(&self, origin: &DeclaringOrigin) -> Option<&Type> {
        self.analyzed.get(origin).or_else(|| {
            self.libraries
                .get(origin.module_identity())?
                .get(&origin.definition_id())
        })
    }
}
