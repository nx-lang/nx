use nx_api::codegen::read_nx_ir_bundle;
use nx_api::NxDiagnostic;
use nx_ffi::{
    nx_build_program_artifact, nx_build_workspace_program_artifact, nx_codegen_js_program_module,
    nx_codegen_nx_ir, nx_create_library_registry, nx_create_program_build_context,
    nx_ffi_abi_version, nx_free_buffer, nx_free_library_registry, nx_free_program_artifact,
    nx_free_program_build_context, nx_ir_explain, nx_load_library_into_registry,
    nx_validate_workspace, NxBuffer, NxEvalStatus, NxLibraryRegistryHandle,
    NxProgramArtifactHandle, NxProgramBuildContextHandle, NxUtf8Slice, NxWorkspaceModule,
    NX_FFI_ABI_VERSION,
};
use nx_ir::NxIrImage;
use serde::Deserialize;
use tempfile::TempDir;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct JsProgramModulePayload {
    source_text: String,
    logical_module_name: String,
    runtime_import_specifier: String,
    runtime_abi: String,
    program_fingerprint: u64,
    function_exports: Vec<JsProgramModuleFunctionExport>,
    component_exports: Vec<JsProgramModuleComponentExport>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct JsProgramModuleFunctionExport {
    entrypoint_name: String,
    export_name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct JsProgramModuleComponentExport {
    component_name: String,
    component_export_name: String,
    schema_export_name: String,
    initial_state_export_name: Option<String>,
    render_export_name: Option<String>,
}

fn empty_buffer() -> NxBuffer {
    NxBuffer {
        ptr: std::ptr::null_mut(),
        len: 0,
        cap: 0,
    }
}

fn copy_and_free_buffer(buffer: NxBuffer) -> Vec<u8> {
    let bytes = if buffer.ptr.is_null() {
        Vec::new()
    } else {
        unsafe { std::slice::from_raw_parts(buffer.ptr, buffer.len) }.to_vec()
    };
    unsafe { nx_free_buffer(buffer) };
    bytes
}

fn create_library_registry() -> *mut NxLibraryRegistryHandle {
    let mut out_handle: *mut NxLibraryRegistryHandle = std::ptr::null_mut();
    let status =
        unsafe { nx_create_library_registry(&mut out_handle as *mut *mut NxLibraryRegistryHandle) };
    assert!(matches!(status, NxEvalStatus::Ok));
    assert!(!out_handle.is_null());
    out_handle
}

fn load_library_into_registry(
    registry: *mut NxLibraryRegistryHandle,
    root_path: &str,
) -> (NxEvalStatus, Vec<u8>) {
    let root_path_bytes = root_path.as_bytes();
    let mut out = empty_buffer();

    let status = unsafe {
        nx_load_library_into_registry(
            registry as *const NxLibraryRegistryHandle,
            root_path_bytes.as_ptr(),
            root_path_bytes.len(),
            &mut out as *mut NxBuffer,
        )
    };

    (status, copy_and_free_buffer(out))
}

fn create_program_build_context(
    registry: *mut NxLibraryRegistryHandle,
) -> *mut NxProgramBuildContextHandle {
    let mut out_handle: *mut NxProgramBuildContextHandle = std::ptr::null_mut();
    let status = unsafe {
        nx_create_program_build_context(
            registry as *const NxLibraryRegistryHandle,
            &mut out_handle as *mut *mut NxProgramBuildContextHandle,
        )
    };
    assert!(matches!(status, NxEvalStatus::Ok));
    assert!(!out_handle.is_null());
    out_handle
}

fn create_empty_build_context() -> *mut NxProgramBuildContextHandle {
    let registry = create_library_registry();
    let build_context = create_program_build_context(registry);
    unsafe { nx_free_library_registry(registry) };
    build_context
}

fn build_program_artifact_handle(
    build_context: *const NxProgramBuildContextHandle,
    source: &str,
    file_name: &str,
) -> (*mut NxProgramArtifactHandle, NxEvalStatus, Vec<u8>) {
    let source_bytes = source.as_bytes();
    let file_name_bytes = file_name.as_bytes();
    let mut out_handle: *mut NxProgramArtifactHandle = std::ptr::null_mut();
    let mut out = empty_buffer();

    let status = unsafe {
        nx_build_program_artifact(
            build_context,
            source_bytes.as_ptr(),
            source_bytes.len(),
            file_name_bytes.as_ptr(),
            file_name_bytes.len(),
            &mut out_handle as *mut *mut NxProgramArtifactHandle,
            &mut out as *mut NxBuffer,
        )
    };

    (out_handle, status, copy_and_free_buffer(out))
}

fn workspace_descriptors(
    modules: &[(&[u8], &[u8])],
) -> (Vec<Vec<u8>>, Vec<Vec<u8>>, Vec<NxWorkspaceModule>) {
    let identities = modules
        .iter()
        .map(|(identity, _)| identity.to_vec())
        .collect::<Vec<_>>();
    let sources = modules
        .iter()
        .map(|(_, source)| source.to_vec())
        .collect::<Vec<_>>();
    let descriptors = identities
        .iter()
        .zip(sources.iter())
        .map(|(identity, source)| NxWorkspaceModule {
            identity_ptr: identity.as_ptr(),
            identity_len: identity.len(),
            source_utf8_ptr: source.as_ptr(),
            source_utf8_len: source.len(),
            version_ptr: std::ptr::null(),
            version_len: 0,
        })
        .collect::<Vec<_>>();

    (identities, sources, descriptors)
}

fn utf8_slices(values: &[&str]) -> Vec<NxUtf8Slice> {
    values
        .iter()
        .map(|value| NxUtf8Slice {
            ptr: value.as_ptr(),
            len: value.len(),
        })
        .collect()
}

fn validate_workspace_handle(
    build_context: *const NxProgramBuildContextHandle,
    descriptors: &[NxWorkspaceModule],
) -> (NxEvalStatus, Vec<u8>) {
    validate_workspace_handle_with_implicit_imports(build_context, descriptors, &[])
}

fn validate_workspace_handle_with_implicit_imports(
    build_context: *const NxProgramBuildContextHandle,
    descriptors: &[NxWorkspaceModule],
    implicit_imports: &[&str],
) -> (NxEvalStatus, Vec<u8>) {
    let implicit_imports = utf8_slices(implicit_imports);
    let mut out = empty_buffer();
    let status = unsafe {
        nx_validate_workspace(
            build_context,
            descriptors.as_ptr(),
            descriptors.len(),
            implicit_imports.as_ptr(),
            implicit_imports.len(),
            &mut out as *mut NxBuffer,
        )
    };

    (status, copy_and_free_buffer(out))
}

fn build_workspace_artifact_handle(
    build_context: *const NxProgramBuildContextHandle,
    descriptors: &[NxWorkspaceModule],
    entry_identity: &str,
) -> (*mut NxProgramArtifactHandle, NxEvalStatus, Vec<u8>) {
    build_workspace_artifact_handle_with_implicit_imports(
        build_context,
        descriptors,
        entry_identity,
        &[],
    )
}

fn build_workspace_artifact_handle_with_implicit_imports(
    build_context: *const NxProgramBuildContextHandle,
    descriptors: &[NxWorkspaceModule],
    entry_identity: &str,
    implicit_imports: &[&str],
) -> (*mut NxProgramArtifactHandle, NxEvalStatus, Vec<u8>) {
    let entry_bytes = entry_identity.as_bytes();
    let implicit_imports = utf8_slices(implicit_imports);
    let mut out_handle: *mut NxProgramArtifactHandle = std::ptr::null_mut();
    let mut out = empty_buffer();

    let status = unsafe {
        nx_build_workspace_program_artifact(
            build_context,
            descriptors.as_ptr(),
            descriptors.len(),
            entry_bytes.as_ptr(),
            entry_bytes.len(),
            implicit_imports.as_ptr(),
            implicit_imports.len(),
            &mut out_handle as *mut *mut NxProgramArtifactHandle,
            &mut out as *mut NxBuffer,
        )
    };

    (out_handle, status, copy_and_free_buffer(out))
}

fn codegen_js_program_module(
    program_artifact: *mut NxProgramArtifactHandle,
    logical_module_name: &str,
    runtime_import_specifier: &str,
) -> (NxEvalStatus, String) {
    let logical_module_name_bytes = logical_module_name.as_bytes();
    let runtime_import_specifier_bytes = runtime_import_specifier.as_bytes();
    let mut out = empty_buffer();

    let status = unsafe {
        nx_codegen_js_program_module(
            program_artifact as *const NxProgramArtifactHandle,
            logical_module_name_bytes.as_ptr(),
            logical_module_name_bytes.len(),
            runtime_import_specifier_bytes.as_ptr(),
            runtime_import_specifier_bytes.len(),
            &mut out as *mut NxBuffer,
        )
    };

    (
        status,
        String::from_utf8(copy_and_free_buffer(out)).unwrap(),
    )
}

fn codegen_nx_ir(program_artifact: *mut NxProgramArtifactHandle) -> (NxEvalStatus, Vec<u8>) {
    codegen_nx_ir_with_options(program_artifact, "")
}

fn codegen_nx_ir_with_options(
    program_artifact: *mut NxProgramArtifactHandle,
    options: &str,
) -> (NxEvalStatus, Vec<u8>) {
    let mut out = empty_buffer();
    let status = unsafe {
        nx_codegen_nx_ir(
            program_artifact as *const NxProgramArtifactHandle,
            options.as_ptr(),
            options.len(),
            &mut out as *mut NxBuffer,
        )
    };

    (status, copy_and_free_buffer(out))
}

fn explain_nx_ir(image: &[u8]) -> (NxEvalStatus, Vec<u8>) {
    let mut out = empty_buffer();
    let status = unsafe { nx_ir_explain(image.as_ptr(), image.len(), &mut out as *mut NxBuffer) };
    (status, copy_and_free_buffer(out))
}

#[test]
fn ffi_registry_backed_program_build_reuses_preloaded_library() {
    let temp = TempDir::new().expect("temp dir");
    let app_root = temp.path().join("app");
    let library_root = temp.path().join("question-flow");
    std::fs::create_dir_all(&app_root).expect("app root");
    std::fs::create_dir_all(&library_root).expect("library root");
    std::fs::write(
        library_root.join("QuestionFlow.nx"),
        r#"export let answer() = { 42 }"#,
    )
    .expect("library file");

    let registry = create_library_registry();
    let (load_status, load_bytes) =
        load_library_into_registry(registry, &library_root.display().to_string());
    assert!(matches!(load_status, NxEvalStatus::Ok));
    assert!(load_bytes.is_empty());

    let build_context = create_program_build_context(registry);
    let main_path = app_root.join("main.nx");
    let source = r#"import "../question-flow"
let root() = { answer() }"#;
    std::fs::write(&main_path, source).expect("main file");

    let (program, build_status, build_bytes) = build_program_artifact_handle(
        build_context as *const NxProgramBuildContextHandle,
        source,
        &main_path.display().to_string(),
    );
    assert!(matches!(build_status, NxEvalStatus::Ok));
    assert!(build_bytes.is_empty());
    assert!(!program.is_null());

    unsafe { nx_free_program_build_context(build_context) };
    unsafe { nx_free_library_registry(registry) };

    let (eval_status, eval_bytes) = ir_after_build(program);
    unsafe { nx_free_program_artifact(program) };

    assert!(matches!(eval_status, NxEvalStatus::Ok));
    assert!(!read_nx_ir_bundle(&eval_bytes).unwrap().is_empty());
}

#[test]
fn ffi_codegen_js_program_module_returns_source_and_metadata() {
    let build_context = create_empty_build_context();
    let (program, build_status, build_bytes) = build_program_artifact_handle(
        build_context,
        r#"
external component <TextInput value:string />
component <SearchBox /> = { <TextInput value="docs" /> }
let root() = { <SearchBox /> }
"#,
        "root.nx",
    );
    unsafe { nx_free_program_build_context(build_context) };

    assert!(matches!(build_status, NxEvalStatus::Ok));
    assert!(build_bytes.is_empty());
    assert!(!program.is_null());

    let (status, json) = codegen_js_program_module(program, "managed/main", "./nx-runtime.js");
    unsafe { nx_free_program_artifact(program) };

    assert!(matches!(status, NxEvalStatus::Ok));
    let payload: JsProgramModulePayload = serde_json::from_str(&json).unwrap();
    assert_eq!(payload.logical_module_name, "managed/main");
    assert_eq!(payload.runtime_import_specifier, "./nx-runtime.js");
    assert_eq!(payload.runtime_abi, "nx-js-runtime-v1");
    assert!(payload.program_fingerprint > 0);
    assert_eq!(payload.function_exports.len(), 1);
    assert_eq!(payload.function_exports[0].entrypoint_name, "root");
    assert_eq!(payload.function_exports[0].export_name, "root");
    assert_eq!(payload.component_exports.len(), 2);
    let search_box = payload
        .component_exports
        .iter()
        .find(|export| export.component_name == "SearchBox")
        .expect("SearchBox export metadata");
    assert_eq!(search_box.component_export_name, "SearchBox");
    assert_eq!(search_box.schema_export_name, "SearchBoxSchema");
    assert!(search_box.initial_state_export_name.is_none());
    assert!(search_box.render_export_name.is_none());
    assert!(payload.source_text.contains("from \"./nx-runtime.js\";"));
    assert!(payload.source_text.contains("export function root()"));
    assert!(!payload
        .source_text
        .contains("nx-runtime.js\";\nexport function nxElement"));
}

#[test]
fn ffi_codegen_nx_ir_returns_a_bundle_of_images_and_metadata() {
    let build_context = create_empty_build_context();
    let (program, build_status, build_bytes) =
        build_program_artifact_handle(build_context, "let root() = { 1 + 2 }", "root.nx");
    unsafe { nx_free_program_build_context(build_context) };

    assert!(matches!(build_status, NxEvalStatus::Ok));
    assert!(build_bytes.is_empty());
    assert!(!program.is_null());

    let (status, bundle) = codegen_nx_ir(program);
    let (debug_status, debug_bundle) = codegen_nx_ir_with_options(program, r#"{"debug":true}"#);
    unsafe { nx_free_program_artifact(program) };

    assert!(matches!(status, NxEvalStatus::Ok));
    let artifacts = read_nx_ir_bundle(&bundle).expect("the payload is a bundle");
    assert_eq!(artifacts.len(), 1);
    let artifact = &artifacts[0];
    let image = NxIrImage::open(&artifact.bytes).expect("the image opens");

    assert_eq!(artifact.identity, "root.nx");
    assert!(!image.has_debug());
    assert_eq!(artifact.metadata.identity, "root.nx");
    assert_eq!(artifact.metadata.schema_version, 6);
    assert_eq!(artifact.metadata.runtime_abi, "nx-ir-runtime-v2");
    assert_eq!(
        artifact.metadata.fingerprint,
        image.modules().next().unwrap().fingerprint
    );
    assert_eq!(
        artifact.metadata.function_entrypoints,
        vec!["root".to_string()]
    );
    assert!(artifact.metadata.component_entrypoints.is_empty());

    assert!(matches!(debug_status, NxEvalStatus::Ok));
    let debug_artifacts = read_nx_ir_bundle(&debug_bundle).expect("the payload is a bundle");
    let debug_image = NxIrImage::open(&debug_artifacts[0].bytes).expect("the image opens");
    assert_eq!(debug_image.source(), Some("let root() = { 1 + 2 }"));

    let (status, text) = explain_nx_ir(&artifact.bytes);
    assert!(matches!(status, NxEvalStatus::Ok));
    let text = String::from_utf8(text).unwrap();
    assert!(text.contains("function root() ="), "{text}");

    let (status, payload) = explain_nx_ir(&artifact.bytes[..8]);
    assert!(matches!(status, NxEvalStatus::Error));
    let diagnostics: Vec<NxDiagnostic> = serde_json::from_slice(&payload).unwrap();
    assert_eq!(diagnostics[0].code.as_deref(), Some("nx-ir-malformed"));
}

/// Conditional property fragments emit the shared versioned representation.
#[test]
fn ffi_codegen_nx_ir_supports_conditional_property_fragments() {
    let build_context = create_empty_build_context();
    let (program, build_status, build_bytes) = build_program_artifact_handle(
        build_context,
        r#"
external component <Notice density:string />
let root(compact:boolean) = { <Notice if compact { density="tight" } else { density="normal" } /> }
"#,
        "root.nx",
    );
    unsafe { nx_free_program_build_context(build_context) };

    assert!(matches!(build_status, NxEvalStatus::Ok));
    assert!(build_bytes.is_empty());
    assert!(!program.is_null());

    let (status, bundle) = codegen_nx_ir(program);
    unsafe { nx_free_program_artifact(program) };
    assert!(matches!(status, NxEvalStatus::Ok));
    let artifacts = read_nx_ir_bundle(&bundle).expect("IR bundle");
    assert!(artifacts[0]
        .metadata
        .required_features
        .iter()
        .any(|feature| feature == "conditional-properties-v1"));
}

/// An action handler is an IR node, so the source the JavaScript target refuses below emits an
/// image whose explained text names the handler and whose feature list names handler support.
#[test]
fn ffi_codegen_nx_ir_carries_action_handlers() {
    let build_context = create_empty_build_context();
    let (program, build_status, build_bytes) = build_program_artifact_handle(
        build_context,
        r#"
external component <TextInput />
component <SearchBox emits { SearchSubmitted { query:string } } /> = { <TextInput /> }
action DoSearch = { query:string }
let root() = { <SearchBox onSearchSubmitted=<DoSearch query={action.query} /> /> }
"#,
        "root.nx",
    );
    unsafe { nx_free_program_build_context(build_context) };

    assert!(matches!(build_status, NxEvalStatus::Ok));
    assert!(build_bytes.is_empty());
    assert!(!program.is_null());

    let (status, bundle) = codegen_nx_ir(program);
    unsafe { nx_free_program_artifact(program) };

    assert!(matches!(status, NxEvalStatus::Ok));
    let artifacts = read_nx_ir_bundle(&bundle).expect("the payload is a bundle");
    assert_eq!(
        artifacts[0].metadata.required_features,
        vec!["action-handlers-v1".to_string()]
    );
    let (status, text) = explain_nx_ir(&artifacts[0].bytes);
    assert!(matches!(status, NxEvalStatus::Ok));
    let text = String::from_utf8(text).unwrap();
    assert!(
        text.contains(
            "onSearchSubmitted=handler SearchBox.SearchSubmitted action@0:SearchBox.SearchSubmitted =>"
        ),
        "{text}"
    );
}

#[test]
fn ffi_codegen_js_program_module_returns_json_diagnostics_for_codegen_errors() {
    let build_context = create_empty_build_context();
    let (program, build_status, build_bytes) = build_program_artifact_handle(
        build_context,
        r#"
external component <TextInput />
component <SearchBox emits { SearchSubmitted { query:string } } /> = { <TextInput /> }
action DoSearch = { query:string }
let root() = { <SearchBox onSearchSubmitted=<DoSearch query={action.query} /> /> }
"#,
        "root.nx",
    );
    unsafe { nx_free_program_build_context(build_context) };

    assert!(matches!(build_status, NxEvalStatus::Ok));
    assert!(build_bytes.is_empty());
    assert!(!program.is_null());

    let (status, json) = codegen_js_program_module(program, "", "");
    unsafe { nx_free_program_artifact(program) };

    assert!(matches!(status, NxEvalStatus::Error));
    let diagnostics: Vec<NxDiagnostic> = serde_json::from_str(&json).unwrap();
    assert!(diagnostics.iter().any(|diagnostic| diagnostic
        .message
        .contains("action-handler codegen is not supported")));
}

#[test]
fn ffi_build_program_artifact_reports_missing_library_from_context() {
    let temp = TempDir::new().expect("temp dir");
    let app_root = temp.path().join("app");
    let library_root = temp.path().join("question-flow");
    std::fs::create_dir_all(&app_root).expect("app root");
    std::fs::create_dir_all(&library_root).expect("library root");
    std::fs::write(
        library_root.join("QuestionFlow.nx"),
        r#"let answer() = { 42 }"#,
    )
    .expect("library file");

    let registry = create_library_registry();
    let build_context = create_program_build_context(registry);
    let main_path = app_root.join("main.nx");
    let source = r#"import "../question-flow"
let root() = { answer() }"#;
    std::fs::write(&main_path, source).expect("main file");

    let (program, build_status, build_bytes) = build_program_artifact_handle(
        build_context as *const NxProgramBuildContextHandle,
        source,
        &main_path.display().to_string(),
    );

    assert!(program.is_null());
    assert!(matches!(build_status, NxEvalStatus::Error));
    let diagnostics: Vec<NxDiagnostic> = rmp_serde::from_slice(&build_bytes).unwrap();
    assert!(diagnostics.iter().any(|diagnostic| diagnostic
        .message
        .contains("Missing workspace module or loaded library")));

    unsafe { nx_free_program_build_context(build_context) };
    unsafe { nx_free_library_registry(registry) };
}

#[test]
fn ffi_validate_workspace_returns_ok_with_diagnostics_payload() {
    let build_context = create_empty_build_context();
    let (_identities, _sources, descriptors) =
        workspace_descriptors(&[(b"main.nx", br#"let broken(): int = { "oops" }"#)]);

    let (status, bytes) = validate_workspace_handle(build_context, &descriptors);
    unsafe { nx_free_program_build_context(build_context) };

    assert!(matches!(status, NxEvalStatus::Ok));
    let diagnostics: Vec<NxDiagnostic> = rmp_serde::from_slice(&bytes).unwrap();
    assert!(diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code.as_deref() == Some("return-type-mismatch")));
}

#[test]
fn ffi_validate_workspace_returns_empty_diagnostics_payload_for_valid_workspace() {
    let build_context = create_empty_build_context();
    let (_identities, _sources, descriptors) =
        workspace_descriptors(&[(b"main.nx", br#"let root(): int = { 42 }"#)]);

    let (status, bytes) = validate_workspace_handle(build_context, &descriptors);
    unsafe { nx_free_program_build_context(build_context) };

    assert!(matches!(status, NxEvalStatus::Ok));
    let diagnostics: Vec<NxDiagnostic> = rmp_serde::from_slice(&bytes).unwrap();
    assert!(diagnostics.is_empty());
}

#[test]
fn ffi_workspace_calls_accept_implicit_imports() {
    let build_context = create_empty_build_context();
    let (_identities, _sources, descriptors) = workspace_descriptors(&[
        (
            b"drawnui.nx",
            b"export external component <SkiaLabel Text:string />",
        ),
        (b"input.nx", b"let root() = <SkiaLabel Text=\"hi\" />"),
    ]);

    let (status, bytes) = validate_workspace_handle_with_implicit_imports(
        build_context,
        &descriptors,
        &["drawnui.nx"],
    );
    assert!(matches!(status, NxEvalStatus::Ok));
    let diagnostics: Vec<NxDiagnostic> = rmp_serde::from_slice(&bytes).unwrap();
    assert!(diagnostics.is_empty(), "{diagnostics:?}");

    let (handle, status, bytes) = build_workspace_artifact_handle_with_implicit_imports(
        build_context,
        &descriptors,
        "input.nx",
        &["drawnui.nx"],
    );
    assert!(matches!(status, NxEvalStatus::Ok), "{bytes:?}");
    assert!(!handle.is_null());
    unsafe { nx_free_program_artifact(handle) };

    let (status, bytes) = validate_workspace_handle_with_implicit_imports(
        build_context,
        &descriptors,
        &["missing.nx"],
    );
    assert!(matches!(status, NxEvalStatus::Ok));
    let diagnostics: Vec<NxDiagnostic> = rmp_serde::from_slice(&bytes).unwrap();
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code.as_deref() == Some("implicit-import-not-found")),
        "{diagnostics:?}"
    );
    unsafe { nx_free_program_build_context(build_context) };
}

#[test]
fn ffi_workspace_module_version_reaches_the_module_table() {
    let build_context = create_empty_build_context();
    let (_identities, _sources, mut descriptors) = workspace_descriptors(&[
        (
            b"drawnui.nx",
            b"export external component <SkiaLabel Text:string />",
        ),
        (b"input.nx", b"let root() = <SkiaLabel Text=\"hi\" />"),
    ]);
    let version = b"9";
    descriptors[0].version_ptr = version.as_ptr();
    descriptors[0].version_len = version.len();

    let (handle, status, bytes) = build_workspace_artifact_handle_with_implicit_imports(
        build_context,
        &descriptors,
        "input.nx",
        &["drawnui.nx"],
    );
    unsafe { nx_free_program_build_context(build_context) };
    assert!(matches!(status, NxEvalStatus::Ok), "{bytes:?}");

    let (status, bundle) = codegen_nx_ir(handle);
    let (versions_status, versions_bytes) =
        codegen_nx_ir_with_options(handle, r#"{"versions":{"drawnui.nx":"9"}}"#);
    unsafe { nx_free_program_artifact(handle) };

    assert!(matches!(status, NxEvalStatus::Ok));
    let artifacts = read_nx_ir_bundle(&bundle).expect("the payload is a bundle");
    let image = NxIrImage::open(&artifacts[0].bytes).expect("the image opens");
    let modules = image
        .modules()
        .map(|module| (module.identity, module.version))
        .collect::<Vec<_>>();
    assert_eq!(modules, vec![("input.nx", ""), ("drawnui.nx", "9")]);

    // Versions are not an emit option any more; passing them is an error, not a silent no-op.
    assert!(matches!(versions_status, NxEvalStatus::InvalidArgument));
    assert!(versions_bytes.is_empty());
}

#[test]
fn ffi_validate_workspace_rejects_null_module_array_with_count() {
    let build_context = create_empty_build_context();
    let mut out = empty_buffer();

    let status = unsafe {
        nx_validate_workspace(
            build_context as *const NxProgramBuildContextHandle,
            std::ptr::null(),
            1,
            std::ptr::null(),
            0,
            &mut out as *mut NxBuffer,
        )
    };
    unsafe { nx_free_program_build_context(build_context) };

    assert!(matches!(status, NxEvalStatus::InvalidArgument));
}

#[test]
fn ffi_validate_workspace_rejects_non_empty_null_module_fields() {
    let build_context = create_empty_build_context();
    let identity = b"main.nx";
    let source = br#"let root(): int = { 42 }"#;

    let null_identity = NxWorkspaceModule {
        identity_ptr: std::ptr::null(),
        identity_len: identity.len(),
        source_utf8_ptr: source.as_ptr(),
        source_utf8_len: source.len(),
        version_ptr: std::ptr::null(),
        version_len: 0,
    };
    let (identity_status, identity_bytes) =
        validate_workspace_handle(build_context, &[null_identity]);

    let null_source = NxWorkspaceModule {
        identity_ptr: identity.as_ptr(),
        identity_len: identity.len(),
        source_utf8_ptr: std::ptr::null(),
        source_utf8_len: source.len(),
        version_ptr: std::ptr::null(),
        version_len: 0,
    };
    let (source_status, source_bytes) = validate_workspace_handle(build_context, &[null_source]);
    unsafe { nx_free_program_build_context(build_context) };

    assert!(matches!(identity_status, NxEvalStatus::InvalidArgument));
    assert!(identity_bytes.is_empty());
    assert!(matches!(source_status, NxEvalStatus::InvalidArgument));
    assert!(source_bytes.is_empty());
}

#[test]
fn ffi_validate_workspace_rejects_invalid_utf8() {
    let build_context = create_empty_build_context();
    let (_identities, _sources, descriptors) = workspace_descriptors(&[(b"main.nx", &[0xff])]);

    let (status, bytes) = validate_workspace_handle(build_context, &descriptors);
    unsafe { nx_free_program_build_context(build_context) };

    assert!(matches!(status, NxEvalStatus::InvalidArgument));
    assert!(bytes.is_empty());
}

#[test]
fn ffi_validate_workspace_rejects_duplicate_normalized_identities() {
    let build_context = create_empty_build_context();
    let (_identities, _sources, descriptors) = workspace_descriptors(&[
        (b"shared/value.nx", br#"let root() = { 1 }"#),
        (b"shared/./value.nx", br#"let root() = { 2 }"#),
    ]);

    let (status, bytes) = validate_workspace_handle(build_context, &descriptors);
    unsafe { nx_free_program_build_context(build_context) };

    assert!(matches!(status, NxEvalStatus::InvalidArgument));
    assert!(bytes.is_empty());
}

#[test]
fn ffi_build_workspace_program_artifact_reports_missing_entry_identity() {
    let build_context = create_empty_build_context();
    let (_identities, _sources, descriptors) =
        workspace_descriptors(&[(b"main.nx", br#"let root(): int = { 42 }"#)]);

    let (program, status, bytes) = build_workspace_artifact_handle(
        build_context as *const NxProgramBuildContextHandle,
        &descriptors,
        "missing.nx",
    );
    unsafe { nx_free_program_build_context(build_context) };

    assert!(program.is_null());
    assert!(matches!(status, NxEvalStatus::Error));
    let diagnostics: Vec<NxDiagnostic> = rmp_serde::from_slice(&bytes).unwrap();
    assert!(diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code.as_deref() == Some("workspace-entry-not-found")));
}

#[test]
fn ffi_build_workspace_program_artifact_emits_after_buffers_are_dropped() {
    let build_context = create_empty_build_context();
    let (program, build_status, build_bytes) = {
        let (_identities, _sources, descriptors) = workspace_descriptors(&[
            (
                b"app/main.nx",
                br#"import { answer } from "../shared/value.nx"
let root(): int = { answer() }"#,
            ),
            (b"shared/value.nx", br#"export let answer(): int = { 42 }"#),
        ]);
        build_workspace_artifact_handle(
            build_context as *const NxProgramBuildContextHandle,
            &descriptors,
            "app/main.nx",
        )
    };
    unsafe { nx_free_program_build_context(build_context) };

    assert!(matches!(build_status, NxEvalStatus::Ok));
    assert!(build_bytes.is_empty());
    assert!(!program.is_null());

    let (eval_status, eval_bytes) = ir_after_build(program);
    unsafe { nx_free_program_artifact(program) };
    assert!(matches!(eval_status, NxEvalStatus::Ok));
    assert!(!read_nx_ir_bundle(&eval_bytes).unwrap().is_empty());
}

#[test]
fn ffi_build_workspace_program_artifact_returns_static_diagnostics() {
    let build_context = create_empty_build_context();
    let (_identities, _sources, descriptors) =
        workspace_descriptors(&[(b"main.nx", br#"let root(): int = { "oops" }"#)]);

    let (program, status, bytes) = build_workspace_artifact_handle(
        build_context as *const NxProgramBuildContextHandle,
        &descriptors,
        "main.nx",
    );
    unsafe { nx_free_program_build_context(build_context) };

    assert!(program.is_null());
    assert!(matches!(status, NxEvalStatus::Error));
    let diagnostics: Vec<NxDiagnostic> = rmp_serde::from_slice(&bytes).unwrap();
    assert!(diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code.as_deref() == Some("return-type-mismatch")));
}

#[test]
fn ffi_load_library_into_registry_reports_module_diagnostics_with_file_context() {
    let temp = TempDir::new().expect("temp dir");
    let library_root = temp.path().join("question-flow");
    std::fs::create_dir_all(&library_root).expect("library root");
    let library_file = library_root.join("QuestionFlow.nx");
    std::fs::write(
        &library_file,
        "let answer() = { 42 }\nlet broken(): int = \"oops\"\n",
    )
    .expect("library file");

    let registry = create_library_registry();
    let (status, bytes) = load_library_into_registry(registry, &library_root.display().to_string());
    unsafe { nx_free_library_registry(registry) };

    assert!(matches!(status, NxEvalStatus::Error));
    let diagnostics: Vec<NxDiagnostic> = rmp_serde::from_slice(&bytes).unwrap();
    let mismatch = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code.as_deref() == Some("return-type-mismatch"))
        .expect("Expected return-type-mismatch diagnostic");
    let label = mismatch.labels.first().expect("Expected diagnostic label");
    assert_eq!(label.file, library_file.display().to_string());
}

#[test]
fn ffi_load_library_into_registry_validates_arguments() {
    let mut out = empty_buffer();
    let status = unsafe {
        nx_load_library_into_registry(
            std::ptr::null(),
            b"/tmp".as_ptr(),
            4,
            &mut out as *mut NxBuffer,
        )
    };
    assert!(matches!(status, NxEvalStatus::InvalidArgument));
    let _ = copy_and_free_buffer(out);

    let mut registry = std::ptr::null_mut();
    let status =
        unsafe { nx_create_library_registry(&mut registry as *mut *mut NxLibraryRegistryHandle) };
    assert!(matches!(status, NxEvalStatus::Ok));

    let status = unsafe {
        nx_load_library_into_registry(
            registry as *const NxLibraryRegistryHandle,
            std::ptr::null(),
            0,
            std::ptr::null_mut(),
        )
    };
    assert!(matches!(status, NxEvalStatus::InvalidArgument));
    unsafe { nx_free_library_registry(registry) };
}

#[test]
fn ffi_program_artifact_entry_points_reject_null_handles() {
    let mut out_handle: *mut NxProgramArtifactHandle = std::ptr::null_mut();
    let mut out = empty_buffer();
    let status = unsafe {
        nx_build_program_artifact(
            std::ptr::null(),
            b"let root() = { 42 }".as_ptr(),
            "let root() = { 42 }".len(),
            b"input.nx".as_ptr(),
            "input.nx".len(),
            &mut out_handle as *mut *mut NxProgramArtifactHandle,
            &mut out as *mut NxBuffer,
        )
    };
    assert!(matches!(status, NxEvalStatus::InvalidArgument));
    assert!(out_handle.is_null());
    let _ = copy_and_free_buffer(out);
}

#[test]
fn ffi_create_program_build_context_rejects_null_registry_handle() {
    let mut out_handle: *mut NxProgramBuildContextHandle = std::ptr::null_mut();
    let status = unsafe {
        nx_create_program_build_context(
            std::ptr::null(),
            &mut out_handle as *mut *mut NxProgramBuildContextHandle,
        )
    };
    assert!(matches!(status, NxEvalStatus::InvalidArgument));
    assert!(out_handle.is_null());
}

#[test]
fn ffi_exposes_abi_version() {
    assert_eq!(nx_ffi_abi_version(), NX_FFI_ABI_VERSION);
}

fn ir_after_build(program: *mut NxProgramArtifactHandle) -> (NxEvalStatus, Vec<u8>) {
    let options = b"{\"modules\":[]}";
    let mut out = empty_buffer();
    let status = unsafe { nx_codegen_nx_ir(program, options.as_ptr(), options.len(), &mut out) };
    (status, copy_and_free_buffer(out))
}

// ---------------------------------------------------------------------------- the session

use nx_ffi::{
    nx_session_dispatch, nx_session_flush, nx_session_free, nx_session_item_failures,
    nx_session_realize_item, nx_session_release_item, nx_session_reload, nx_session_reload_report,
    nx_session_reset, nx_session_set_arguments, nx_session_set_environment,
    nx_session_set_stack_budget, nx_session_start, nx_session_undo_flush, NxSessionHandle,
    NX_RELOAD_RESET_ALL,
};
use nx_value_stream::wire::Op;
use nx_value_stream::{decode_batch, encode_dispatch, HostMirror, HostValue};

const COUNTER: &str = r#"
external component <Label text:string />
external component <Button label:string emits { Tapped { } } />
external component <Stack content children:object+ />
environment unit: string = "taps"

component <Counter start:int = 0 emits { Changed { value:int } } /> = {
  state { count:int = {start} }
  <Stack>
    <Label text={count + " " + env.unit} />
    <Button label="More" onTapped={<State.Update count={count + 1} /> <Counter.Changed value={count + 1} />} />
    <Button label="Loop" onTapped=<State.Update count={count + 1000} /> />
    {for i in 0..count { <Label text={"" + i} /> }}
  </Stack>
}
"#;

/// A program artifact for `source`, built through the C ABI.
fn session_artifact(source: &str) -> *mut NxProgramArtifactHandle {
    let build_context = create_empty_build_context();
    let (artifact, status, payload) =
        build_program_artifact_handle(build_context, source, "main.nx");
    assert!(
        matches!(status, NxEvalStatus::Ok),
        "{}",
        String::from_utf8_lossy(&payload)
    );
    unsafe { nx_free_program_build_context(build_context) };
    artifact
}

fn start_session(
    artifact: *mut NxProgramArtifactHandle,
    request: &str,
) -> (*mut NxSessionHandle, NxEvalStatus, Vec<u8>) {
    let mut handle: *mut NxSessionHandle = std::ptr::null_mut();
    let mut out = empty_buffer();
    let status = unsafe {
        nx_session_start(
            artifact,
            request.as_ptr(),
            request.len(),
            &mut handle as *mut *mut NxSessionHandle,
            &mut out as *mut NxBuffer,
        )
    };
    (handle, status, copy_and_free_buffer(out))
}

/// A session call that takes bytes: its status, and its payload with whether it was null.
fn session_call(
    call: unsafe extern "C" fn(
        *mut NxSessionHandle,
        *const u8,
        usize,
        *mut NxBuffer,
    ) -> NxEvalStatus,
    session: *mut NxSessionHandle,
    input: &[u8],
) -> (NxEvalStatus, Vec<u8>) {
    let mut out = empty_buffer();
    let status = unsafe {
        call(
            session,
            input.as_ptr(),
            input.len(),
            &mut out as *mut NxBuffer,
        )
    };
    (status, copy_and_free_buffer(out))
}

fn flush(session: *mut NxSessionHandle) -> (NxEvalStatus, Option<Vec<u8>>) {
    let mut out = empty_buffer();
    let status = unsafe { nx_session_flush(session, &mut out as *mut NxBuffer) };
    let written = !out.ptr.is_null();
    let bytes = copy_and_free_buffer(out);
    (status, written.then_some(bytes))
}

/// Taps the `index`th handler of the mirror's value with an action of no fields.
fn tap(session: *mut NxSessionHandle, mirror: &HostMirror, sequence: u32, index: usize) -> Vec<u8> {
    tap_in(session, mirror, 0, sequence, index)
}

/// As [`tap`], in the epoch the host's tree was built in.
fn tap_in(
    session: *mut NxSessionHandle,
    mirror: &HostMirror,
    epoch: u32,
    sequence: u32,
    index: usize,
) -> Vec<u8> {
    let (token, action) = mirror.handlers()[index];
    let action = HostValue::Record {
        ty: action,
        fields: Vec::new(),
    };
    let batch = encode_dispatch(epoch, sequence, &[(token, action)]).expect("a dispatch batch");
    let (status, payload) = session_call(nx_session_dispatch, session, &batch);
    assert!(
        matches!(status, NxEvalStatus::Ok),
        "{}",
        String::from_utf8_lossy(&payload)
    );
    payload
}

fn first_text(mirror: &HostMirror) -> String {
    let value: serde_json::Value =
        serde_json::from_str(&mirror.read_value().to_json_string().expect("json")).expect("json");
    value["children"][0]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("no text in {value}"))
        .to_string()
}

fn diagnostic_codes(payload: &[u8]) -> Vec<String> {
    let diagnostics: Vec<NxDiagnostic> = serde_json::from_slice(payload)
        .unwrap_or_else(|error| panic!("{error}: {}", String::from_utf8_lossy(payload)));
    diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.code.unwrap_or_default())
        .collect()
}

#[test]
fn a_c_host_drives_a_counter() {
    let artifact = session_artifact(COUNTER);
    let (session, status, first) = start_session(
        artifact,
        r#"{ "root": "Counter", "arguments": { "start": 2 } }"#,
    );
    assert!(
        matches!(status, NxEvalStatus::Ok),
        "{}",
        String::from_utf8_lossy(&first)
    );
    assert!(!session.is_null());
    // The session holds what it needs of the artifact.
    unsafe { nx_free_program_artifact(artifact) };

    let mut mirror = HostMirror::new();
    mirror.apply(&first).expect("the first batch applies");
    assert_eq!(first_text(&mirror), "2 taps");

    // A tap: the handler's effect comes back, and nothing is written until the flush.
    let effects = tap(session, &mirror, 0, 0);
    let effects: serde_json::Value = serde_json::from_slice(&effects).expect("json");
    assert_eq!(
        effects,
        serde_json::json!({
            "effects": [{ "component": "Counter", "action": { "$type": "Counter.Changed", "value": 3 } }],
            "stale": []
        })
    );
    let (status, batch) = flush(session);
    assert!(matches!(status, NxEvalStatus::Ok));
    mirror
        .apply(&batch.expect("the flush writes a batch"))
        .expect("the batch applies");
    assert_eq!(first_text(&mirror), "3 taps");

    // A flush with nothing to say leaves the buffer null.
    let (status, batch) = flush(session);
    assert!(matches!(status, NxEvalStatus::Ok));
    assert_eq!(batch, None);

    // New arguments change nothing a component already read into its state; a new root
    // environment value reaches its reader.
    let (status, payload) = session_call(nx_session_set_arguments, session, br#"{ "start": 9 }"#);
    assert!(matches!(status, NxEvalStatus::Ok) && payload.is_empty());
    let (status, payload) = session_call(
        nx_session_set_environment,
        session,
        br#"{ "unit": "clicks" }"#,
    );
    assert!(matches!(status, NxEvalStatus::Ok) && payload.is_empty());
    let (status, batch) = flush(session);
    assert!(matches!(status, NxEvalStatus::Ok));
    mirror
        .apply(&batch.expect("a batch"))
        .expect("the batch applies");
    assert_eq!(first_text(&mirror), "3 clicks");

    // A reset builds the output again from nothing, in the next epoch.
    let mut out = empty_buffer();
    let status = unsafe { nx_session_reset(session, &mut out as *mut NxBuffer) };
    assert!(matches!(status, NxEvalStatus::Ok));
    let mut rebuilt = HostMirror::new();
    rebuilt
        .apply(&copy_and_free_buffer(out))
        .expect("the reset batch applies to an empty mirror");
    assert_eq!(rebuilt.read_value(), mirror.read_value());

    unsafe { nx_session_free(session) };
}

const TEMPLATED_LIST: &str = r#"
abstract external component <Node />
external component <Label extends Node text:string />
external component <List extends Node TItem:type ItemsSource?:TItem+ ItemTemplate?:<function Item:TItem Index:int />: Node />

type Contact = {
  key email

  email: string
  weight: int = 1
}

let <Row Item:Contact Index:int />: Node = <Label text={Item.email + " " + 100 / Item.weight + " #" + Index} />

let page(weight:int = 1) =
  <List TItem=Contact ItemsSource={<Contact email="ada" /> <Contact email="kai" weight={weight} />} ItemTemplate={Row} />
"#;

/// Realizes the item at `index` of the list `node` through the C ABI: the status, the item id,
/// and the payload.
fn realize_item(
    session: *mut NxSessionHandle,
    node: u32,
    index: u32,
    item: &str,
) -> (NxEvalStatus, u32, Vec<u8>) {
    let (template, items, index_param) = ("ItemTemplate", "ItemsSource", "Index");
    let mut realized = u32::MAX;
    let mut out = empty_buffer();
    let status = unsafe {
        nx_session_realize_item(
            session,
            node,
            template.as_ptr(),
            template.len(),
            items.as_ptr(),
            items.len(),
            index,
            item.as_ptr(),
            item.len(),
            index_param.as_ptr(),
            index_param.len(),
            &mut realized as *mut u32,
            &mut out as *mut NxBuffer,
        )
    };
    (status, realized, copy_and_free_buffer(out))
}

#[test]
fn a_c_host_realizes_an_item_of_a_templated_list() {
    let artifact = session_artifact(TEMPLATED_LIST);
    let (session, status, first) = start_session(artifact, r#"{ "root": "page" }"#);
    assert!(
        matches!(status, NxEvalStatus::Ok),
        "{}",
        String::from_utf8_lossy(&first)
    );
    unsafe { nx_free_program_artifact(artifact) };
    let mut mirror = HostMirror::new();
    mirror.apply(&first).expect("the first batch applies");
    let list = mirror.nodes_with_field("ItemTemplate")[0];

    // A parameter the template's function type does not have is refused, and changes nothing.
    let (status, _, payload) = realize_item(session, list, 1, "Row");
    assert!(matches!(status, NxEvalStatus::Error));
    assert_eq!(diagnostic_codes(&payload), ["nx-session-item"]);

    let (status, item, payload) = realize_item(session, list, 1, "Item");
    assert!(
        matches!(status, NxEvalStatus::Ok),
        "{}",
        String::from_utf8_lossy(&payload)
    );
    assert!(payload.is_empty());
    assert_eq!(item, 0);

    // The flush writes the item's content in an `ITEM_REALIZE` op on the list's node.
    let (status, batch) = flush(session);
    assert!(matches!(status, NxEvalStatus::Ok));
    let batch = batch.expect("a batch for the realized item");
    let decoded = decode_batch(&batch).expect("the batch decodes");
    let realized: Vec<(u32, u32, u32)> = decoded
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::ItemRealize {
                node, item, index, ..
            } => Some((*node, *item, *index)),
            _ => None,
        })
        .collect();
    assert_eq!(realized, [(list, 0, 1)]);
    mirror.apply(&batch).expect("the batch applies");
    let content: serde_json::Value = serde_json::from_str(
        &mirror
            .read_item_value(item)
            .expect("the item is realized")
            .to_json_string()
            .expect("json"),
    )
    .expect("json");
    assert_eq!(content["text"], "kai 100 #1");

    // An item whose content fails in a flush is emptied and reported, and the flush succeeds.
    let (status, payload) = session_call(nx_session_set_arguments, session, br#"{ "weight": 0 }"#);
    assert!(
        matches!(status, NxEvalStatus::Ok),
        "{}",
        String::from_utf8_lossy(&payload)
    );
    let (status, batch) = flush(session);
    assert!(matches!(status, NxEvalStatus::Ok));
    mirror
        .apply(&batch.expect("a batch that empties the item"))
        .expect("the batch applies");
    let mut out = empty_buffer();
    let status = unsafe { nx_session_item_failures(session, &mut out as *mut NxBuffer) };
    assert!(matches!(status, NxEvalStatus::Ok));
    let failures: serde_json::Value =
        serde_json::from_slice(&copy_and_free_buffer(out)).expect("json");
    assert_eq!(failures[0]["item"], 0);
    assert_eq!(
        failures[0]["diagnostics"][0]["code"],
        "nx-ir-division-by-zero"
    );

    // A host sets the stack budget for the calls that follow: with too little, the next call
    // fails naming `maxStackBytes` and the handle stays usable; with enough, it goes through.
    let set_budget = |bytes: usize| {
        let mut out = empty_buffer();
        let status =
            unsafe { nx_session_set_stack_budget(session, bytes, &mut out as *mut NxBuffer) };
        assert!(matches!(status, NxEvalStatus::Ok));
        assert!(out.ptr.is_null());
    };
    set_budget(1);
    let (status, payload) = session_call(nx_session_set_arguments, session, br#"{ "weight": 2 }"#);
    let payload = if matches!(status, NxEvalStatus::Ok) {
        let mut out = empty_buffer();
        let status = unsafe { nx_session_flush(session, &mut out as *mut NxBuffer) };
        assert!(
            !matches!(status, NxEvalStatus::Ok),
            "the flush has no stack"
        );
        copy_and_free_buffer(out)
    } else {
        payload
    };
    assert!(
        String::from_utf8_lossy(&payload).contains("maxStackBytes"),
        "{}",
        String::from_utf8_lossy(&payload)
    );
    set_budget(512 * 1024);
    let (status, payload) = session_call(nx_session_set_arguments, session, br#"{ "weight": 2 }"#);
    assert!(
        matches!(status, NxEvalStatus::Ok),
        "{}",
        String::from_utf8_lossy(&payload)
    );
    let (status, batch) = flush(session);
    assert!(matches!(status, NxEvalStatus::Ok));
    if let Some(batch) = batch {
        mirror.apply(&batch).expect("the batch applies");
    }

    let mut out = empty_buffer();
    let status = unsafe { nx_session_release_item(session, item, &mut out as *mut NxBuffer) };
    assert!(matches!(status, NxEvalStatus::Ok));
    assert!(out.ptr.is_null());
    let (status, batch) = flush(session);
    assert!(matches!(status, NxEvalStatus::Ok));
    mirror
        .apply(&batch.expect("a batch that releases the item"))
        .expect("the batch applies");
    assert_eq!(mirror.realized_items().count(), 0);

    unsafe { nx_session_free(session) };
}

#[test]
fn a_failed_flush_leaves_the_session_handle_usable() {
    let artifact = session_artifact(COUNTER);
    let (session, status, first) = start_session(
        artifact,
        r#"{ "root": "Counter", "options": { "maxFuel": 200 } }"#,
    );
    assert!(
        matches!(status, NxEvalStatus::Ok),
        "{}",
        String::from_utf8_lossy(&first)
    );
    unsafe { nx_free_program_artifact(artifact) };
    let mut mirror = HostMirror::new();
    mirror.apply(&first).expect("the first batch applies");

    // "Loop" adds a thousand to the count, and the body renders a row for each: more than the
    // fuel allows.
    tap(session, &mirror, 0, 1);
    let (status, payload) = flush(session);
    assert!(matches!(status, NxEvalStatus::Error));
    let payload = payload.expect("the diagnostics");
    assert_eq!(diagnostic_codes(&payload), ["nx-ir-resource-limit"]);
    let diagnostics: Vec<NxDiagnostic> = serde_json::from_slice(&payload).expect("diagnostics");
    assert_eq!(
        diagnostics[0].help.as_deref(),
        Some("The limit reached is maxFuel (200).")
    );
    assert_eq!(
        diagnostics[0].note.as_deref(),
        Some("In main.nx::Counter. Discarded inputs: dispatch 0.")
    );

    // The session is what it was after its last flush, and goes on.
    tap(session, &mirror, 1, 0);
    let (status, batch) = flush(session);
    assert!(matches!(status, NxEvalStatus::Ok));
    mirror
        .apply(&batch.expect("a batch"))
        .expect("the batch applies");
    assert_eq!(first_text(&mirror), "1 taps");

    unsafe { nx_session_free(session) };
}

#[test]
fn a_session_call_refuses_what_it_cannot_read() {
    let artifact = session_artifact(COUNTER);
    // No root of that name: diagnostics, and no handle.
    let (session, status, payload) = start_session(artifact, r#"{ "root": "Missing" }"#);
    assert!(matches!(status, NxEvalStatus::Error));
    assert!(session.is_null());
    assert!(!diagnostic_codes(&payload).is_empty());
    // A request that is not JSON.
    let (session, status, payload) = start_session(artifact, "{");
    assert!(matches!(status, NxEvalStatus::Error));
    assert!(session.is_null());
    assert_eq!(diagnostic_codes(&payload), ["nx-session-request"]);
    // A limit the session does not have.
    let (session, status, payload) = start_session(
        artifact,
        r#"{ "root": "Counter", "options": { "maxfuel": 1 } }"#,
    );
    assert!(matches!(status, NxEvalStatus::Error));
    assert!(session.is_null());
    assert_eq!(diagnostic_codes(&payload), ["nx-session-request"]);

    let (session, status, _) = start_session(artifact, r#"{ "root": "Counter" }"#);
    assert!(matches!(status, NxEvalStatus::Ok));
    // Arguments that are no canonical values are refused, and the session goes on.
    let (status, payload) = session_call(
        nx_session_set_arguments,
        session,
        br#"{ "start": { "$type": 5 } }"#,
    );
    assert!(matches!(status, NxEvalStatus::Error));
    assert_eq!(diagnostic_codes(&payload), ["nx-session-request"]);
    // Bytes that are no dispatch batch are refused, and the session goes on.
    let (status, payload) = session_call(nx_session_dispatch, session, &[1, 2, 3]);
    assert!(matches!(status, NxEvalStatus::Error));
    assert_eq!(diagnostic_codes(&payload), ["nx-ir-dispatch"]);
    let (status, batch) = flush(session);
    assert!(matches!(status, NxEvalStatus::Ok));
    assert_eq!(batch, None);

    // Null handles are refused, and freeing one does nothing.
    let mut out = empty_buffer();
    let status = unsafe { nx_session_flush(std::ptr::null_mut(), &mut out as *mut NxBuffer) };
    assert!(matches!(status, NxEvalStatus::InvalidArgument));
    unsafe {
        nx_session_free(std::ptr::null_mut());
        nx_session_free(session);
        nx_free_program_artifact(artifact);
    }
}

/// A root argument that holds a markup formula in host form, a `$content` record, is entered
/// as the runtime enters one and placed where the program puts it. The session's stream holds
/// no content type.
#[test]
fn a_session_places_a_content_record_a_host_passes_as_a_root_argument() {
    const BOXED: &str = r#"
environment mode: string = "light"
component <Box content body:object+ /> = { <div>{provide env.mode="box" { body }}</div> }
let boxed() = <Box><b>{env.mode}</b></Box>
"#;
    // What ordinary evaluation hands a host for the box's content.
    let descriptor = {
        let artifact = nx_api::build_program_artifact_from_source(
            BOXED,
            "main.nx",
            &nx_api::ProgramBuildContext::empty(),
        )
        .expect("the program builds");
        nx_api::link_program_artifact(&artifact)
            .expect("the program links")
            .evaluate_function("boxed", &[], &nx_api::ir_runtime::RuntimeOptions::default())
            .expect("the function evaluates")
    };
    let nx_value::NxValue::Record { properties, .. } = &descriptor else {
        panic!("a descriptor: {descriptor:?}");
    };
    let body = properties["body"].to_json_string().expect("json");
    assert!(body.contains(r#""$type":"$content""#), "{body}");

    let artifact = session_artifact(BOXED);
    let request = format!(r#"{{ "root": "Box", "arguments": {{ "body": {body} }} }}"#);
    let (session, status, first) = start_session(artifact, &request);
    assert!(
        matches!(status, NxEvalStatus::Ok),
        "{}",
        String::from_utf8_lossy(&first)
    );
    let batch = nx_value_stream::decode_batch(&first).expect("a batch");
    assert!(
        batch
            .types
            .iter()
            .all(|ty| ty.kind != nx_value_stream::wire::type_kind::CONTENT),
        "a session's stream holds no content type"
    );
    let mut mirror = HostMirror::new();
    mirror.apply(&first).expect("the first batch applies");
    assert_eq!(
        mirror.read_value().to_json_string().expect("json"),
        r#"{"$type":"div","content":{"$type":"b","content":"box"}}"#
    );
    unsafe {
        nx_session_free(session);
        nx_free_program_artifact(artifact);
    }
}

/// A root that renders itself ends at one of the session's limits on the stack budget the
/// library gives a session by default, which is smaller than the runtime's own.
#[test]
fn a_self_rendering_root_ends_at_a_limit_on_the_default_stack_budget() {
    let artifact = session_artifact("let Tree(n: int): object = <div>{Tree(n + 1)}</div>");
    let (session, status, payload) =
        start_session(artifact, r#"{ "root": "Tree", "arguments": { "n": 0 } }"#);
    assert!(matches!(status, NxEvalStatus::Error));
    assert!(session.is_null());
    assert_eq!(diagnostic_codes(&payload), ["nx-ir-resource-limit"]);
    // With the other limits out of the way, the stack budget is what ends it.
    let (session, status, payload) = start_session(
        artifact,
        r#"{ "root": "Tree", "arguments": { "n": 0 },
             "options": { "maxInstanceDepth": 1000000, "maxFuel": 1000000000 } }"#,
    );
    assert!(matches!(status, NxEvalStatus::Error));
    assert!(session.is_null());
    let diagnostics: Vec<NxDiagnostic> = serde_json::from_slice(&payload).expect("diagnostics");
    assert_eq!(
        diagnostics[0].help.as_deref(),
        Some("The limit reached is maxStackBytes (524288).")
    );
    unsafe { nx_free_program_artifact(artifact) };
}

/// A page of components nested in one another starts on the default stack budget. A release
/// build uses about 8 KiB of stack for each level, so the default 512 KiB renders about 60; a
/// debug build uses about four times that, and renders 15.
#[test]
fn a_deep_page_starts_on_the_default_stack_budget() {
    let depth = if cfg!(debug_assertions) { 12 } else { 50 };
    let artifact =
        session_artifact("component <C n:int /> = { <div>{if n > 0 { <C n={n - 1} /> }}</div> }");
    let (session, status, first) = start_session(
        artifact,
        &format!(r#"{{ "root": "C", "arguments": {{ "n": {depth} }} }}"#),
    );
    assert!(
        matches!(status, NxEvalStatus::Ok),
        "{}",
        String::from_utf8_lossy(&first)
    );
    unsafe {
        nx_session_free(session);
        nx_free_program_artifact(artifact);
    }
}

/// A session call that takes nothing but the session: its status and its payload.
fn session_read(
    call: unsafe extern "C" fn(*mut NxSessionHandle, *mut NxBuffer) -> NxEvalStatus,
    session: *mut NxSessionHandle,
) -> (NxEvalStatus, Vec<u8>) {
    let mut out = empty_buffer();
    let status = unsafe { call(session, &mut out as *mut NxBuffer) };
    (status, copy_and_free_buffer(out))
}

fn reload(
    session: *mut NxSessionHandle,
    artifact: *mut NxProgramArtifactHandle,
    flags: u32,
) -> (NxEvalStatus, Vec<u8>) {
    let mut out = empty_buffer();
    let status = unsafe { nx_session_reload(session, artifact, flags, &mut out as *mut NxBuffer) };
    (status, copy_and_free_buffer(out))
}

fn reload_report(session: *mut NxSessionHandle) -> serde_json::Value {
    let (status, payload) = session_read(nx_session_reload_report, session);
    assert!(matches!(status, NxEvalStatus::Ok));
    serde_json::from_slice(&payload).expect("the report is JSON")
}

/// An editor host: it edits the counter's label and reloads, and the count is kept; it resets
/// all, and the count starts over; a program that does not build changes nothing.
#[test]
fn a_c_host_reloads_a_counter() {
    let artifact = session_artifact(COUNTER);
    let (session, status, first) = start_session(
        artifact,
        r#"{ "root": "Counter", "arguments": { "start": 2 } }"#,
    );
    assert!(
        matches!(status, NxEvalStatus::Ok),
        "{}",
        String::from_utf8_lossy(&first)
    );
    unsafe { nx_free_program_artifact(artifact) };
    let mut mirror = HostMirror::new();
    mirror.apply(&first).expect("the first batch applies");
    assert_eq!(reload_report(session), serde_json::Value::Null);

    // A tap the host has not flushed is taken by the reload.
    tap(session, &mirror, 0, 0);
    let edited = session_artifact(&COUNTER.replace(r#"count + " ""#, r#""count " + count + " ""#));
    let (status, batch) = reload(session, edited, 0);
    assert!(
        matches!(status, NxEvalStatus::Ok),
        "{}",
        String::from_utf8_lossy(&batch)
    );
    // The session holds what it needs of the new artifact too.
    unsafe { nx_free_program_artifact(edited) };
    let mut mirror = HostMirror::new();
    mirror
        .apply(&batch)
        .expect("the reload batch applies to an empty mirror");
    assert_eq!(first_text(&mirror), "count 3 taps");
    assert_eq!(
        reload_report(session),
        serde_json::json!({ "all": false, "changed": [], "below": [], "unmatched": [] })
    );

    // The session goes on in the next epoch, with the new program.
    tap_in(session, &mirror, 1, 0, 0);
    let (status, batch) = flush(session);
    assert!(matches!(status, NxEvalStatus::Ok));
    mirror
        .apply(&batch.expect("a batch"))
        .expect("the batch applies");
    assert_eq!(first_text(&mirror), "count 4 taps");

    // A flag bit the call does not have is refused, and so is a null artifact.
    let same = session_artifact(COUNTER);
    let (status, payload) = reload(session, same, 2);
    assert!(matches!(status, NxEvalStatus::InvalidArgument) && payload.is_empty());
    let (status, _) = reload(session, std::ptr::null_mut(), 0);
    assert!(matches!(status, NxEvalStatus::InvalidArgument));

    // A program with no such root is refused with diagnostics, and the session goes on with
    // the program it had.
    let other = session_artifact("let page() = 1");
    let (status, payload) = reload(session, other, 0);
    assert!(matches!(status, NxEvalStatus::Error));
    assert!(!diagnostic_codes(&payload).is_empty());
    unsafe { nx_free_program_artifact(other) };
    tap_in(session, &mirror, 1, 1, 0);
    let (status, batch) = flush(session);
    assert!(matches!(status, NxEvalStatus::Ok));
    mirror
        .apply(&batch.expect("a batch"))
        .expect("the batch applies");
    assert_eq!(first_text(&mirror), "count 5 taps");

    // Reset all: every instance starts over, whatever its state declaration.
    let (status, batch) = reload(session, same, NX_RELOAD_RESET_ALL);
    assert!(matches!(status, NxEvalStatus::Ok));
    unsafe { nx_free_program_artifact(same) };
    let mut mirror = HostMirror::new();
    mirror.apply(&batch).expect("the reload batch applies");
    assert_eq!(first_text(&mirror), "2 taps");
    assert_eq!(
        reload_report(session),
        serde_json::json!({ "all": true, "changed": [], "below": [], "unmatched": [] })
    );

    unsafe { nx_session_free(session) };
}

/// A host that cannot apply a batch drops it and undoes the flush: the session is what the
/// host shows. A session started without `keepUndo` refuses.
#[test]
fn a_c_host_undoes_a_flush_and_a_reload() {
    let artifact = session_artifact(COUNTER);
    let (session, status, first) = start_session(
        artifact,
        r#"{ "root": "Counter", "options": { "keepUndo": true } }"#,
    );
    assert!(
        matches!(status, NxEvalStatus::Ok),
        "{}",
        String::from_utf8_lossy(&first)
    );
    let mut mirror = HostMirror::new();
    mirror.apply(&first).expect("the first batch applies");

    // Nothing to undo yet.
    let (status, payload) = session_read(nx_session_undo_flush, session);
    assert!(matches!(status, NxEvalStatus::Error));
    assert_eq!(diagnostic_codes(&payload), ["nx-session-undo"]);

    tap(session, &mirror, 0, 0);
    let (status, batch) = flush(session);
    assert!(matches!(status, NxEvalStatus::Ok) && batch.is_some());
    // The host drops the batch and undoes the flush: the tap is gone with it.
    let (status, payload) = session_read(nx_session_undo_flush, session);
    assert!(matches!(status, NxEvalStatus::Ok));
    assert_eq!(String::from_utf8_lossy(&payload), r#"["dispatch 0"]"#);
    let (status, batch) = flush(session);
    assert!(matches!(status, NxEvalStatus::Ok));
    assert_eq!(batch, None);

    // An undone reload: the session runs the old program in the old epoch, and the tokens
    // the host holds still run.
    let edited = session_artifact(&COUNTER.replace(r#"count + " ""#, r#""count " + count + " ""#));
    let (status, _) = reload(session, edited, 0);
    assert!(matches!(status, NxEvalStatus::Ok));
    assert_ne!(reload_report(session), serde_json::Value::Null);
    let (status, payload) = session_read(nx_session_undo_flush, session);
    assert!(matches!(status, NxEvalStatus::Ok));
    assert_eq!(String::from_utf8_lossy(&payload), "[]");
    assert_eq!(reload_report(session), serde_json::Value::Null);
    tap(session, &mirror, 1, 0);
    let (status, batch) = flush(session);
    assert!(matches!(status, NxEvalStatus::Ok));
    mirror
        .apply(&batch.expect("a batch"))
        .expect("the batch applies");
    assert_eq!(first_text(&mirror), "1 taps");
    unsafe { nx_session_free(session) };

    // Without `keepUndo` the session keeps nothing to undo with.
    let (session, status, first) = start_session(artifact, r#"{ "root": "Counter" }"#);
    assert!(matches!(status, NxEvalStatus::Ok));
    let mut mirror = HostMirror::new();
    mirror.apply(&first).expect("the first batch applies");
    tap(session, &mirror, 0, 0);
    let (status, _) = flush(session);
    assert!(matches!(status, NxEvalStatus::Ok));
    let (status, payload) = session_read(nx_session_undo_flush, session);
    assert!(matches!(status, NxEvalStatus::Error));
    assert_eq!(diagnostic_codes(&payload), ["nx-session-undo"]);
    unsafe {
        nx_session_free(session);
        nx_free_program_artifact(artifact);
    }
}
