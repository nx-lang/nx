//! Checks that two spellings of a program are one program: a shorthand leaves no trace when its
//! IR, generated code and value are those of what it stands for.

use crate::support::{eval_program_artifact, EvalResult};
use nx_api::{
    build_workspace_program_artifact, NxWorkspace, NxWorkspaceModule, ProgramArtifact,
    ProgramBuildContext,
};
use nx_codegen::{emit_nx_ir, emit_program, CodegenOptions, NxIrEmitOptions};
use std::collections::BTreeMap;

/// The program of `main`, which can import `library` as `./lib/ui.nx`. It must check cleanly.
#[track_caller]
pub fn build(library: &str, main: &str) -> ProgramArtifact {
    let modules = [("lib/ui.nx", library), ("main.nx", main)]
        .into_iter()
        .map(|(identity, source)| {
            NxWorkspaceModule::from_source(identity, source).expect("workspace module")
        })
        .collect::<Vec<_>>();
    let workspace = NxWorkspace::new(modules).expect("workspace");
    let artifact =
        build_workspace_program_artifact(&workspace, "main.nx", &ProgramBuildContext::empty())
            .unwrap_or_else(|diagnostics| panic!("`{main}`: {diagnostics:#?}"));
    assert!(
        artifact.diagnostics.is_empty(),
        "`{main}`: {:#?}",
        artifact.diagnostics
    );
    artifact
}

/// The messages of the errors a main module is reported for.
pub fn errors(library: &str, main: &str) -> Vec<String> {
    let modules = [("lib/ui.nx", library), ("main.nx", main)]
        .into_iter()
        .map(|(identity, source)| {
            NxWorkspaceModule::from_source(identity, source).expect("workspace module")
        })
        .collect::<Vec<_>>();
    let workspace = NxWorkspace::new(modules).expect("workspace");
    let program =
        build_workspace_program_artifact(&workspace, "main.nx", &ProgramBuildContext::empty());
    match program {
        Ok(artifact) => (artifact.diagnostics.iter())
            .map(|diagnostic| diagnostic.message().to_string())
            .collect(),
        Err(diagnostics) => diagnostics
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect(),
    }
}

/// Every module's image without its debug section, with the fingerprint, a hash of the source
/// text, blanked.
pub fn images(artifact: &ProgramArtifact) -> BTreeMap<String, Vec<u8>> {
    let options = NxIrEmitOptions {
        modules: Some(Vec::new()),
        debug: false,
    };
    emit_nx_ir(artifact, &options)
        .expect("nx ir")
        .into_iter()
        .map(|image| {
            let fingerprint = image.metadata.fingerprint.to_le_bytes();
            let mut bytes = image.bytes;
            let at = bytes
                .windows(fingerprint.len())
                .position(|window| window == fingerprint)
                .expect("the image holds its fingerprint");
            bytes[at..at + fingerprint.len()].fill(0);
            (image.identity, bytes)
        })
        .collect()
}

pub fn generated(artifact: &ProgramArtifact, options: &CodegenOptions) -> BTreeMap<String, String> {
    emit_program(artifact, options)
        .expect("generated code")
        .files
        .into_iter()
        .map(|file| {
            // Each file names the program's fingerprint, a hash of the source text.
            let code = file
                .content
                .lines()
                .filter(|line| !line.starts_with("// nx-fingerprint:"))
                .collect::<Vec<_>>()
                .join("\n");
            (file.relative_path.to_string_lossy().into_owned(), code)
        })
        .collect()
}

/// Checks that two main modules have the same IR, generated code and value.
#[track_caller]
pub fn assert_same_program(library: &str, short: &str, long: &str) {
    let (short_artifact, long_artifact) = (build(library, short), build(library, long));
    assert!(
        images(&short_artifact) == images(&long_artifact),
        "`{short}` and `{long}` have different IR"
    );
    for options in [CodegenOptions::javascript(), CodegenOptions::typescript()] {
        assert_eq!(
            generated(&short_artifact, &options),
            generated(&long_artifact, &options),
            "`{short}`"
        );
    }
    let evaluate = |artifact: &ProgramArtifact| match eval_program_artifact(artifact) {
        EvalResult::Ok(value) => value,
        EvalResult::Err(diagnostics) => panic!("`{short}`: {diagnostics:?}"),
    };
    assert_eq!(
        evaluate(&short_artifact),
        evaluate(&long_artifact),
        "`{short}`"
    );
}
