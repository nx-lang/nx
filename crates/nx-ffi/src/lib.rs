//! C ABI wrapper for NX tooling, intended for P/Invoke and other FFI consumers.

use nx_api::codegen::{
    emit_js_program_module, emit_nx_ir, write_nx_ir_bundle, GeneratedJsProgramModule,
    GeneratedJsProgramModuleComponentExport, GeneratedJsProgramModuleFunctionExport,
    JsProgramModuleOptions, NxIrEmitOptions,
};
use nx_api::ir_runtime::{RealizeItem, ReloadOptions, Session, SessionOptions};
use nx_api::{
    build_workspace_program_artifact, load_program_artifact_from_source, session_dispatch,
    session_flush, session_item_failures, session_realize, session_release_item, session_reload,
    session_reload_report, session_reset, session_set_arguments, session_set_environment,
    session_undo_flush, start_session, validate_workspace, LibraryRegistry, NxDiagnostic,
    NxSeverity, NxWorkspace, NxWorkspaceModule as ApiNxWorkspaceModule, ProgramArtifact,
    ProgramBuildContext, SessionError,
};
use nx_ir::explain_nx_ir_image;
use serde::Serialize;
use std::any::Any;
use std::panic;

pub const NX_FFI_ABI_VERSION: u32 = 17;

#[repr(C)]
pub struct NxBuffer {
    pub ptr: *mut u8,
    pub len: usize,
    pub cap: usize,
}

#[repr(C)]
pub struct NxWorkspaceModule {
    pub identity_ptr: *const u8,
    pub identity_len: usize,
    pub source_utf8_ptr: *const u8,
    pub source_utf8_len: usize,
    /// The module's version string as UTF-8; a zero length is no version.
    pub version_ptr: *const u8,
    pub version_len: usize,
}

/// One borrowed UTF-8 string, such as a workspace identity in an implicit-import list.
#[repr(C)]
pub struct NxUtf8Slice {
    pub ptr: *const u8,
    pub len: usize,
}

pub struct NxProgramArtifactHandle;

struct ProgramArtifactHandleInner {
    program_artifact: ProgramArtifact,
}

pub struct NxLibraryRegistryHandle;

struct LibraryRegistryHandleInner {
    registry: LibraryRegistry,
}

pub struct NxProgramBuildContextHandle;

struct ProgramBuildContextHandleInner {
    build_context: ProgramBuildContext,
}

/// A reactive session over a program artifact: the producer of one value stream.
pub struct NxSessionHandle;

struct SessionHandleInner {
    session: Session,
}

impl NxBuffer {
    fn empty() -> Self {
        Self {
            ptr: std::ptr::null_mut(),
            len: 0,
            cap: 0,
        }
    }
}

#[repr(u32)]
pub enum NxEvalStatus {
    Ok = 0,
    Error = 1,
    InvalidArgument = 2,
    Panic = 255,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsonGeneratedJsProgramModule {
    source_text: String,
    logical_module_name: String,
    runtime_import_specifier: String,
    runtime_abi: String,
    program_fingerprint: u64,
    function_exports: Vec<JsonGeneratedJsProgramModuleFunctionExport>,
    component_exports: Vec<JsonGeneratedJsProgramModuleComponentExport>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsonGeneratedJsProgramModuleFunctionExport {
    entrypoint_name: String,
    export_name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsonGeneratedJsProgramModuleComponentExport {
    component_name: String,
    component_export_name: String,
    schema_export_name: String,
    initial_state_export_name: Option<String>,
    render_export_name: Option<String>,
}

enum FfiPayload {
    Json(String),
    /// Bytes in a format the export documents: an NX IR bundle, or explained text.
    Bytes(Vec<u8>),
}

impl FfiPayload {
    fn write(self, out_buffer: *mut NxBuffer) {
        match self {
            Self::Bytes(payload) => write_msgpack_payload(out_buffer, payload),
            Self::Json(payload) => write_json_payload(out_buffer, payload),
        }
    }
}

#[no_mangle]
pub extern "C" fn nx_ffi_abi_version() -> u32 {
    NX_FFI_ABI_VERSION
}

/// Releases a buffer this library wrote.
///
/// # Safety
///
/// `buffer` must be a buffer one of this library's entry points wrote and has not yet released, or
/// a null buffer. It must not be used again afterwards.
#[no_mangle]
pub unsafe extern "C" fn nx_free_buffer(buffer: NxBuffer) {
    if buffer.ptr.is_null() {
        return;
    }

    unsafe {
        let _ = Vec::from_raw_parts(buffer.ptr, buffer.len, buffer.cap);
    }
}

fn ffi_error_diagnostics(message: String) -> Vec<NxDiagnostic> {
    vec![NxDiagnostic {
        severity: NxSeverity::Error,
        code: Some("ffi-error".to_string()),
        message,
        labels: Vec::new(),
        help: None,
        note: None,
    }]
}

fn write_msgpack_payload(out_buffer: *mut NxBuffer, payload: Vec<u8>) {
    unsafe {
        *out_buffer = vec_to_buffer(payload);
    }
}

fn write_json_payload(out_buffer: *mut NxBuffer, payload: String) {
    unsafe {
        *out_buffer = vec_to_buffer(payload.into_bytes());
    }
}

fn prepare_out_buffer(out_buffer: *mut NxBuffer) -> Result<(), NxEvalStatus> {
    unsafe {
        if out_buffer.is_null() {
            return Err(NxEvalStatus::InvalidArgument);
        }
        *out_buffer = NxBuffer::empty();
    }

    Ok(())
}

fn prepare_out_program_artifact_handle(
    out_handle: *mut *mut NxProgramArtifactHandle,
) -> Result<(), NxEvalStatus> {
    unsafe {
        if out_handle.is_null() {
            return Err(NxEvalStatus::InvalidArgument);
        }

        *out_handle = std::ptr::null_mut();
    }

    Ok(())
}

fn prepare_out_library_registry_handle(
    out_handle: *mut *mut NxLibraryRegistryHandle,
) -> Result<(), NxEvalStatus> {
    unsafe {
        if out_handle.is_null() {
            return Err(NxEvalStatus::InvalidArgument);
        }

        *out_handle = std::ptr::null_mut();
    }

    Ok(())
}

fn prepare_out_build_context_handle(
    out_handle: *mut *mut NxProgramBuildContextHandle,
) -> Result<(), NxEvalStatus> {
    unsafe {
        if out_handle.is_null() {
            return Err(NxEvalStatus::InvalidArgument);
        }

        *out_handle = std::ptr::null_mut();
    }

    Ok(())
}

/// What `panic::catch_unwind` hands back from an entry point's body: the payload it produced, the
/// message it failed with, which is reported as diagnostics, or the panic it did not survive.
type CaughtEntry<T> = Result<Result<(NxEvalStatus, T), String>, Box<dyn Any + Send>>;

fn finish_msgpack_entry(out_buffer: *mut NxBuffer, result: CaughtEntry<Vec<u8>>) -> NxEvalStatus {
    match result {
        Ok(Ok((status, payload))) => {
            write_msgpack_payload(out_buffer, payload);
            status
        }
        Ok(Err(message)) => {
            if let Ok(payload) = rmp_serde::to_vec_named(&ffi_error_diagnostics(message)) {
                write_msgpack_payload(out_buffer, payload);
            }
            NxEvalStatus::Error
        }
        Err(_) => NxEvalStatus::Panic,
    }
}

fn finish_output_entry(out_buffer: *mut NxBuffer, result: CaughtEntry<FfiPayload>) -> NxEvalStatus {
    match result {
        Ok(Ok((status, payload))) => {
            payload.write(out_buffer);
            status
        }
        Ok(Err(message)) => {
            if let Ok(payload) = serialize_diagnostics_payload(&ffi_error_diagnostics(message)) {
                payload.write(out_buffer);
            }
            NxEvalStatus::Error
        }
        Err(_) => NxEvalStatus::Panic,
    }
}

fn parse_file_name(file_name_ptr: *const u8, file_name_len: usize) -> Result<String, String> {
    let file_name = unsafe { slice_to_str(file_name_ptr, file_name_len) }.unwrap_or("input.nx");
    if file_name.is_empty() {
        Ok("input.nx".to_string())
    } else {
        Ok(file_name.to_string())
    }
}

fn parse_workspace_modules(
    modules_ptr: *const NxWorkspaceModule,
    module_count: usize,
) -> Result<NxWorkspace, NxEvalStatus> {
    if module_count > 0 && modules_ptr.is_null() {
        return Err(NxEvalStatus::InvalidArgument);
    }

    let descriptors = if module_count == 0 {
        &[][..]
    } else {
        unsafe { std::slice::from_raw_parts(modules_ptr, module_count) }
    };
    let mut modules = Vec::with_capacity(descriptors.len());
    for descriptor in descriptors {
        let identity = unsafe {
            slice_to_str(descriptor.identity_ptr, descriptor.identity_len)
                .map_err(|_| NxEvalStatus::InvalidArgument)?
        };
        let source_utf8 = unsafe {
            slice_to_bytes(descriptor.source_utf8_ptr, descriptor.source_utf8_len)
                .map_err(|_| NxEvalStatus::InvalidArgument)?
        };
        let source = std::str::from_utf8(source_utf8).map_err(|_| NxEvalStatus::InvalidArgument)?;
        let version = unsafe {
            slice_to_str(descriptor.version_ptr, descriptor.version_len)
                .map_err(|_| NxEvalStatus::InvalidArgument)?
        };

        modules.push(
            ApiNxWorkspaceModule::from_source(identity, source)
                .map_err(|_| NxEvalStatus::InvalidArgument)?
                .with_version(version),
        );
    }

    NxWorkspace::new(modules).map_err(|_| NxEvalStatus::InvalidArgument)
}

fn parse_utf8_slices(
    slices_ptr: *const NxUtf8Slice,
    slice_count: usize,
) -> Result<Vec<String>, NxEvalStatus> {
    if slice_count > 0 && slices_ptr.is_null() {
        return Err(NxEvalStatus::InvalidArgument);
    }

    let slices = if slice_count == 0 {
        &[][..]
    } else {
        unsafe { std::slice::from_raw_parts(slices_ptr, slice_count) }
    };
    slices
        .iter()
        .map(|slice| parse_required_utf8(slice.ptr, slice.len))
        .collect()
}

/// The build context a workspace call runs against: the handle's own, or a copy of it naming the
/// implicit imports the caller passed.
fn workspace_build_context(
    build_context: &ProgramBuildContext,
    implicit_imports: Vec<String>,
) -> std::borrow::Cow<'_, ProgramBuildContext> {
    if implicit_imports.is_empty() {
        std::borrow::Cow::Borrowed(build_context)
    } else {
        std::borrow::Cow::Owned(
            build_context
                .clone()
                .with_implicit_imports(implicit_imports),
        )
    }
}

fn parse_required_utf8(ptr: *const u8, len: usize) -> Result<String, NxEvalStatus> {
    unsafe { slice_to_str(ptr, len) }
        .map(str::to_string)
        .map_err(|_| NxEvalStatus::InvalidArgument)
}

fn with_program_artifact<T>(
    handle_ptr: *const NxProgramArtifactHandle,
    f: impl FnOnce(&ProgramArtifact) -> Result<T, String>,
) -> Result<T, String> {
    if handle_ptr.is_null() {
        return Err("program artifact handle is null".to_string());
    }

    let handle = unsafe { &*handle_ptr.cast::<ProgramArtifactHandleInner>() };
    f(&handle.program_artifact)
}

fn with_library_registry<T>(
    handle_ptr: *const NxLibraryRegistryHandle,
    f: impl FnOnce(&LibraryRegistry) -> Result<T, String>,
) -> Result<T, String> {
    if handle_ptr.is_null() {
        return Err("library registry handle is null".to_string());
    }

    let handle = unsafe { &*handle_ptr.cast::<LibraryRegistryHandleInner>() };
    f(&handle.registry)
}

fn serialize_diagnostics_payload(diagnostics: &[NxDiagnostic]) -> Result<FfiPayload, String> {
    Ok(FfiPayload::Json(
        serde_json::to_string(diagnostics)
            .map_err(|error| format!("json serialize failed: {error}"))?,
    ))
}

fn json_generated_js_program_module_payload(
    module: GeneratedJsProgramModule,
) -> Result<String, String> {
    serde_json::to_string(&JsonGeneratedJsProgramModule::from(module))
        .map_err(|e| format!("json serialize failed: {e}"))
}

impl From<GeneratedJsProgramModule> for JsonGeneratedJsProgramModule {
    fn from(module: GeneratedJsProgramModule) -> Self {
        Self {
            source_text: module.source_text,
            logical_module_name: module.logical_module_name,
            runtime_import_specifier: module.runtime_import_specifier,
            runtime_abi: module.runtime_abi,
            program_fingerprint: module.program_fingerprint,
            function_exports: module
                .function_exports
                .into_iter()
                .map(JsonGeneratedJsProgramModuleFunctionExport::from)
                .collect(),
            component_exports: module
                .component_exports
                .into_iter()
                .map(JsonGeneratedJsProgramModuleComponentExport::from)
                .collect(),
        }
    }
}

impl From<GeneratedJsProgramModuleFunctionExport> for JsonGeneratedJsProgramModuleFunctionExport {
    fn from(export: GeneratedJsProgramModuleFunctionExport) -> Self {
        Self {
            entrypoint_name: export.entrypoint_name,
            export_name: export.export_name,
        }
    }
}

impl From<GeneratedJsProgramModuleComponentExport> for JsonGeneratedJsProgramModuleComponentExport {
    fn from(export: GeneratedJsProgramModuleComponentExport) -> Self {
        Self {
            component_name: export.component_name,
            component_export_name: export.component_export_name,
            schema_export_name: export.schema_export_name,
            initial_state_export_name: export.initial_state_export_name,
            render_export_name: export.render_export_name,
        }
    }
}

/// # Safety
///
/// `build_context_ptr` must be a build context this library returned and has not yet freed.
///
/// `source_ptr`/`source_len` and `file_name_ptr`/`file_name_len` must each describe one readable
/// region of that many bytes.
///
/// `out_handle` must point to a writable slot; a handle written to it is released with
/// [`nx_free_program_artifact`].
///
/// `out_buffer` must point to a writable `NxBuffer` the caller owns; the payload written to it
/// is released with [`nx_free_buffer`].
#[no_mangle]
pub unsafe extern "C" fn nx_build_program_artifact(
    build_context_ptr: *const NxProgramBuildContextHandle,
    source_ptr: *const u8,
    source_len: usize,
    file_name_ptr: *const u8,
    file_name_len: usize,
    out_handle: *mut *mut NxProgramArtifactHandle,
    out_buffer: *mut NxBuffer,
) -> NxEvalStatus {
    if let Err(status) = prepare_out_program_artifact_handle(out_handle) {
        return status;
    }

    if let Err(status) = prepare_out_buffer(out_buffer) {
        return status;
    }

    if build_context_ptr.is_null() {
        return NxEvalStatus::InvalidArgument;
    }

    let result = panic::catch_unwind(|| {
        let source = unsafe { slice_to_str(source_ptr, source_len) }?;
        let file_name = parse_file_name(file_name_ptr, file_name_len)?;
        let handle = unsafe { &*build_context_ptr.cast::<ProgramBuildContextHandleInner>() };
        let build_context = handle.build_context.clone();

        match load_program_artifact_from_source(source, &file_name, &build_context) {
            Ok(program_artifact) => {
                let handle = Box::new(ProgramArtifactHandleInner { program_artifact });
                unsafe {
                    *out_handle = Box::into_raw(handle).cast::<NxProgramArtifactHandle>();
                }
                Ok((NxEvalStatus::Ok, Vec::new()))
            }
            Err(diagnostics) => {
                let payload = rmp_serde::to_vec_named(&diagnostics)
                    .map_err(|e| format!("messagepack serialize failed: {e}"))?;
                Ok((NxEvalStatus::Error, payload))
            }
        }
    });

    finish_msgpack_entry(out_buffer, result)
}

/// # Safety
///
/// `build_context_ptr` must be a build context this library returned and has not yet freed.
///
/// `modules_ptr` must point to `module_count` readable `NxWorkspaceModule` values, and each one's
/// own pointer/length pairs must describe readable regions; `implicit_imports_ptr` must likewise
/// point to `implicit_import_count` readable `NxUtf8Slice` values.
///
/// `out_buffer` must point to a writable `NxBuffer` the caller owns; the payload written to it
/// is released with [`nx_free_buffer`].
#[no_mangle]
pub unsafe extern "C" fn nx_validate_workspace(
    build_context_ptr: *const NxProgramBuildContextHandle,
    modules_ptr: *const NxWorkspaceModule,
    module_count: usize,
    implicit_imports_ptr: *const NxUtf8Slice,
    implicit_import_count: usize,
    out_buffer: *mut NxBuffer,
) -> NxEvalStatus {
    if let Err(status) = prepare_out_buffer(out_buffer) {
        return status;
    }

    if build_context_ptr.is_null() {
        return NxEvalStatus::InvalidArgument;
    }

    let workspace = match parse_workspace_modules(modules_ptr, module_count) {
        Ok(workspace) => workspace,
        Err(status) => return status,
    };
    let implicit_imports = match parse_utf8_slices(implicit_imports_ptr, implicit_import_count) {
        Ok(implicit_imports) => implicit_imports,
        Err(status) => return status,
    };

    let result = panic::catch_unwind(|| {
        let handle = unsafe { &*build_context_ptr.cast::<ProgramBuildContextHandleInner>() };
        let build_context = workspace_build_context(&handle.build_context, implicit_imports);
        let diagnostics = validate_workspace(&workspace, &build_context);
        let payload = rmp_serde::to_vec_named(&diagnostics)
            .map_err(|e| format!("messagepack serialize failed: {e}"))?;
        Ok((NxEvalStatus::Ok, payload))
    });

    finish_msgpack_entry(out_buffer, result)
}

/// # Safety
///
/// `build_context_ptr` must be a build context this library returned and has not yet freed.
///
/// `modules_ptr` must point to `module_count` readable `NxWorkspaceModule` values, and each one's
/// own pointer/length pairs must describe readable regions; `implicit_imports_ptr` must likewise
/// point to `implicit_import_count` readable `NxUtf8Slice` values.
///
/// `entry_identity_ptr`/`entry_identity_len` must describe one readable region of that many bytes.
///
/// `out_handle` must point to a writable slot; a handle written to it is released with
/// [`nx_free_program_artifact`].
///
/// `out_buffer` must point to a writable `NxBuffer` the caller owns; the payload written to it
/// is released with [`nx_free_buffer`].
#[no_mangle]
pub unsafe extern "C" fn nx_build_workspace_program_artifact(
    build_context_ptr: *const NxProgramBuildContextHandle,
    modules_ptr: *const NxWorkspaceModule,
    module_count: usize,
    entry_identity_ptr: *const u8,
    entry_identity_len: usize,
    implicit_imports_ptr: *const NxUtf8Slice,
    implicit_import_count: usize,
    out_handle: *mut *mut NxProgramArtifactHandle,
    out_buffer: *mut NxBuffer,
) -> NxEvalStatus {
    if let Err(status) = prepare_out_program_artifact_handle(out_handle) {
        return status;
    }

    if let Err(status) = prepare_out_buffer(out_buffer) {
        return status;
    }

    if build_context_ptr.is_null() {
        return NxEvalStatus::InvalidArgument;
    }

    let workspace = match parse_workspace_modules(modules_ptr, module_count) {
        Ok(workspace) => workspace,
        Err(status) => return status,
    };
    let entry_identity = match parse_required_utf8(entry_identity_ptr, entry_identity_len) {
        Ok(entry_identity) => entry_identity,
        Err(status) => return status,
    };
    let implicit_imports = match parse_utf8_slices(implicit_imports_ptr, implicit_import_count) {
        Ok(implicit_imports) => implicit_imports,
        Err(status) => return status,
    };

    let result = panic::catch_unwind(|| {
        let handle = unsafe { &*build_context_ptr.cast::<ProgramBuildContextHandleInner>() };
        let build_context = workspace_build_context(&handle.build_context, implicit_imports);
        match build_workspace_program_artifact(&workspace, &entry_identity, &build_context) {
            Ok(program_artifact) => {
                let handle = Box::new(ProgramArtifactHandleInner { program_artifact });
                unsafe {
                    *out_handle = Box::into_raw(handle).cast::<NxProgramArtifactHandle>();
                }
                Ok((NxEvalStatus::Ok, Vec::new()))
            }
            Err(diagnostics) => {
                let payload = rmp_serde::to_vec_named(&diagnostics)
                    .map_err(|e| format!("messagepack serialize failed: {e}"))?;
                Ok((NxEvalStatus::Error, payload))
            }
        }
    });

    finish_msgpack_entry(out_buffer, result)
}

/// # Safety
///
/// `out_handle` must point to a writable slot; a handle written to it is released with
/// [`nx_free_library_registry`].
#[no_mangle]
pub unsafe extern "C" fn nx_create_library_registry(
    out_handle: *mut *mut NxLibraryRegistryHandle,
) -> NxEvalStatus {
    if let Err(status) = prepare_out_library_registry_handle(out_handle) {
        return status;
    }

    let handle = Box::new(LibraryRegistryHandleInner {
        registry: LibraryRegistry::new(),
    });
    unsafe {
        *out_handle = Box::into_raw(handle).cast::<NxLibraryRegistryHandle>();
    }
    NxEvalStatus::Ok
}

/// # Safety
///
/// `handle` must be a registry this library returned and has not yet freed, or null. It must not
/// be used again afterwards.
#[no_mangle]
pub unsafe extern "C" fn nx_free_library_registry(handle: *mut NxLibraryRegistryHandle) {
    if handle.is_null() {
        return;
    }

    unsafe {
        let _ = Box::from_raw(handle.cast::<LibraryRegistryHandleInner>());
    }
}

/// # Safety
///
/// `registry_ptr` must be a registry this library returned and has not yet freed.
///
/// `root_path_ptr`/`root_path_len` must describe one readable region of that many bytes.
///
/// `out_buffer` must point to a writable `NxBuffer` the caller owns; the payload written to it
/// is released with [`nx_free_buffer`].
#[no_mangle]
pub unsafe extern "C" fn nx_load_library_into_registry(
    registry_ptr: *const NxLibraryRegistryHandle,
    root_path_ptr: *const u8,
    root_path_len: usize,
    out_buffer: *mut NxBuffer,
) -> NxEvalStatus {
    if let Err(status) = prepare_out_buffer(out_buffer) {
        return status;
    }

    if registry_ptr.is_null() {
        return NxEvalStatus::InvalidArgument;
    }

    let result = panic::catch_unwind(|| {
        let root_path = unsafe { slice_to_str(root_path_ptr, root_path_len) }?;
        if root_path.is_empty() {
            return Err("library root path is empty".to_string());
        }

        let bytes = with_library_registry(registry_ptr, |registry| {
            match registry.load_library_from_directory(root_path) {
                Ok(_) => Ok((NxEvalStatus::Ok, Vec::new())),
                Err(diagnostics) => {
                    let payload = rmp_serde::to_vec_named(&diagnostics)
                        .map_err(|e| format!("messagepack serialize failed: {e}"))?;
                    Ok((NxEvalStatus::Error, payload))
                }
            }
        })?;

        Ok(bytes)
    });

    finish_msgpack_entry(out_buffer, result)
}

/// # Safety
///
/// `registry_ptr` must be a registry this library returned and has not yet freed; it must outlive
/// the build context.
///
/// `out_handle` must point to a writable slot; a handle written to it is released with
/// [`nx_free_program_build_context`].
#[no_mangle]
pub unsafe extern "C" fn nx_create_program_build_context(
    registry_ptr: *const NxLibraryRegistryHandle,
    out_handle: *mut *mut NxProgramBuildContextHandle,
) -> NxEvalStatus {
    if let Err(status) = prepare_out_build_context_handle(out_handle) {
        return status;
    }

    if registry_ptr.is_null() {
        return NxEvalStatus::InvalidArgument;
    }

    let result = panic::catch_unwind(|| {
        let build_context =
            with_library_registry(registry_ptr, |registry| Ok(registry.build_context()))?;
        let handle = Box::new(ProgramBuildContextHandleInner { build_context });
        unsafe {
            *out_handle = Box::into_raw(handle).cast::<NxProgramBuildContextHandle>();
        }
        Ok::<(), String>(())
    });

    match result {
        Ok(Ok(())) => NxEvalStatus::Ok,
        Ok(Err(_)) => NxEvalStatus::Error,
        Err(_) => NxEvalStatus::Panic,
    }
}

/// # Safety
///
/// `handle` must be a build context this library returned and has not yet freed, or null. It must
/// not be used again afterwards.
#[no_mangle]
pub unsafe extern "C" fn nx_free_program_build_context(handle: *mut NxProgramBuildContextHandle) {
    if handle.is_null() {
        return;
    }

    unsafe {
        let _ = Box::from_raw(handle.cast::<ProgramBuildContextHandleInner>());
    }
}

/// # Safety
///
/// `handle` must be a program artifact this library returned and has not yet freed, or null. It
/// must not be used again afterwards.
#[no_mangle]
pub unsafe extern "C" fn nx_free_program_artifact(handle: *mut NxProgramArtifactHandle) {
    if handle.is_null() {
        return;
    }

    unsafe {
        let _ = Box::from_raw(handle.cast::<ProgramArtifactHandleInner>());
    }
}

/// # Safety
///
/// `program_artifact_ptr` must be a program artifact this library returned and has not yet freed.
///
/// `logical_module_name_ptr`/`logical_module_name_len` and
/// `runtime_import_specifier_ptr`/`runtime_import_specifier_len` must each describe one readable
/// region of that many bytes.
///
/// `out_buffer` must point to a writable `NxBuffer` the caller owns; the payload written to it
/// is released with [`nx_free_buffer`].
#[no_mangle]
pub unsafe extern "C" fn nx_codegen_js_program_module(
    program_artifact_ptr: *const NxProgramArtifactHandle,
    logical_module_name_ptr: *const u8,
    logical_module_name_len: usize,
    runtime_import_specifier_ptr: *const u8,
    runtime_import_specifier_len: usize,
    out_buffer: *mut NxBuffer,
) -> NxEvalStatus {
    if let Err(status) = prepare_out_buffer(out_buffer) {
        return status;
    }

    if program_artifact_ptr.is_null() {
        return NxEvalStatus::InvalidArgument;
    }

    let result = panic::catch_unwind(|| {
        let logical_module_name =
            unsafe { slice_to_str(logical_module_name_ptr, logical_module_name_len) }?;
        let runtime_import_specifier =
            unsafe { slice_to_str(runtime_import_specifier_ptr, runtime_import_specifier_len) }?;
        let mut options = JsProgramModuleOptions::javascript();
        if !logical_module_name.is_empty() {
            options.logical_module_name = logical_module_name.to_string();
        }
        if !runtime_import_specifier.is_empty() {
            options.runtime_import_specifier = runtime_import_specifier.to_string();
        }

        let payload = with_program_artifact(program_artifact_ptr, |program_artifact| {
            match emit_js_program_module(program_artifact, &options) {
                Ok(module) => Ok((
                    NxEvalStatus::Ok,
                    FfiPayload::Json(json_generated_js_program_module_payload(module)?),
                )),
                Err(error) => {
                    let diagnostics = error
                        .diagnostics
                        .iter()
                        .map(|diagnostic| NxDiagnostic {
                            severity: diagnostic.severity().into(),
                            code: diagnostic.code().map(str::to_string),
                            message: diagnostic.message().to_string(),
                            labels: Vec::new(),
                            help: None,
                            note: None,
                        })
                        .collect::<Vec<_>>();
                    Ok((
                        NxEvalStatus::Error,
                        serialize_diagnostics_payload(&diagnostics)?,
                    ))
                }
            }
        })?;

        Ok(payload)
    });

    finish_output_entry(out_buffer, result)
}

/// Explains an NX IR image as text with every table index resolved.
///
/// `image_ptr` and `image_len` describe the image. The payload is the UTF-8 text on success, or
/// the JSON diagnostics with [`NxEvalStatus::Error`] when the image is malformed, truncated or of
/// a schema version this build does not read. The image is validated before it is read, so no
/// input traps.
///
/// # Safety
///
/// `image_ptr`/`image_len` must describe one readable region of that many bytes.
///
/// `out_buffer` must point to a writable `NxBuffer` the caller owns; the payload written to it
/// is released with [`nx_free_buffer`].
#[no_mangle]
pub unsafe extern "C" fn nx_ir_explain(
    image_ptr: *const u8,
    image_len: usize,
    out_buffer: *mut NxBuffer,
) -> NxEvalStatus {
    if let Err(status) = prepare_out_buffer(out_buffer) {
        return status;
    }
    if image_ptr.is_null() && image_len > 0 {
        return NxEvalStatus::InvalidArgument;
    }
    let image: &[u8] = if image_len == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(image_ptr, image_len) }
    };

    let result = panic::catch_unwind(|| match explain_nx_ir_image(image) {
        Ok(text) => Ok((NxEvalStatus::Ok, FfiPayload::Bytes(text.into_bytes()))),
        Err(error) => {
            let code = match error {
                nx_ir::ExplainError::SchemaVersion { .. } => "nx-ir-schema-version",
                nx_ir::ExplainError::Malformed(_) => "nx-ir-malformed",
                nx_ir::ExplainError::Templates(_) => "nx-ir-templates",
            };
            let diagnostics = vec![NxDiagnostic {
                severity: NxSeverity::Error,
                code: Some(code.to_string()),
                message: error.to_string(),
                labels: Vec::new(),
                help: None,
                note: None,
            }];
            Ok((
                NxEvalStatus::Error,
                serialize_diagnostics_payload(&diagnostics)?,
            ))
        }
    });

    finish_output_entry(out_buffer, result)
}

/// Emits NX IR artifacts from a program artifact.
///
/// `options_ptr` and `options_len` describe the emit options as UTF-8 JSON, `{ "modules": [...],
/// "debug": false }` with every key optional; an empty text is the default, which emits the entry
/// module alone without its debug section. Each module's version comes from the workspace the
/// program was built from.
///
/// The payload is an NX IR bundle: a little-endian `u32` header length, a JSON header
/// `[{ identity, metadata, offset, length }]`, zero padding to four bytes, then the images at the
/// offsets the header gives, measured from the start of the payload. On error the payload is the
/// JSON diagnostics.
///
/// # Safety
///
/// `program_artifact_ptr` must be a program artifact this library returned and has not yet freed.
///
/// `options_ptr`/`options_len` must describe one readable region of that many bytes.
///
/// `out_buffer` must point to a writable `NxBuffer` the caller owns; the payload written to it
/// is released with [`nx_free_buffer`].
#[no_mangle]
pub unsafe extern "C" fn nx_codegen_nx_ir(
    program_artifact_ptr: *const NxProgramArtifactHandle,
    options_ptr: *const u8,
    options_len: usize,
    out_buffer: *mut NxBuffer,
) -> NxEvalStatus {
    if let Err(status) = prepare_out_buffer(out_buffer) {
        return status;
    }

    if program_artifact_ptr.is_null() {
        return NxEvalStatus::InvalidArgument;
    }
    let options_json = if options_len == 0 {
        String::new()
    } else {
        match parse_required_utf8(options_ptr, options_len) {
            Ok(options) => options,
            Err(status) => return status,
        }
    };
    let options = match NxIrEmitOptions::from_json(&options_json) {
        Ok(options) => options,
        Err(_) => return NxEvalStatus::InvalidArgument,
    };

    let result = panic::catch_unwind(|| {
        let payload = with_program_artifact(program_artifact_ptr, |program_artifact| {
            match emit_nx_ir(program_artifact, &options) {
                Ok(artifacts) => Ok((
                    NxEvalStatus::Ok,
                    FfiPayload::Bytes(
                        write_nx_ir_bundle(&artifacts)
                            .map_err(|e| format!("bundle serialize failed: {e}"))?,
                    ),
                )),
                Err(error) => {
                    let fallback_source = program_artifact
                        .source_text(&program_artifact.entry_identity)
                        .unwrap_or_default();
                    let diagnostics = nx_api::program_diagnostics_to_api(
                        program_artifact,
                        &error.diagnostics,
                        fallback_source,
                    );
                    Ok((
                        NxEvalStatus::Error,
                        serialize_diagnostics_payload(&diagnostics)?,
                    ))
                }
            }
        })?;

        Ok(payload)
    });

    finish_output_entry(out_buffer, result)
}

/// What a session call gives back: the payload of a success, or the diagnostics of a failure
/// the session survives.
fn session_outcome(
    result: Result<Vec<u8>, SessionError>,
) -> Result<(NxEvalStatus, FfiPayload), String> {
    match result {
        Ok(payload) => Ok((NxEvalStatus::Ok, FfiPayload::Bytes(payload))),
        Err(SessionError::Diagnostics(diagnostics)) => Ok((
            NxEvalStatus::Error,
            serialize_diagnostics_payload(&diagnostics)?,
        )),
        Err(SessionError::Transport(message)) => Err(message),
    }
}

/// Writes a session call's payload. A success with nothing to say leaves the buffer null.
fn finish_session_entry(
    out_buffer: *mut NxBuffer,
    result: CaughtEntry<FfiPayload>,
) -> NxEvalStatus {
    match result {
        Ok(Ok((NxEvalStatus::Ok, FfiPayload::Bytes(payload)))) if payload.is_empty() => {
            NxEvalStatus::Ok
        }
        other => finish_output_entry(out_buffer, other),
    }
}

/// Runs `call` on the session `handle` names.
///
/// # Safety
///
/// `handle` must be null or a session this library returned and has not yet freed, and no other
/// call may be using it.
unsafe fn with_session(
    handle: *mut NxSessionHandle,
    out_buffer: *mut NxBuffer,
    call: impl FnOnce(&mut Session) -> Result<Vec<u8>, SessionError>,
) -> NxEvalStatus {
    if let Err(status) = prepare_out_buffer(out_buffer) {
        return status;
    }
    if handle.is_null() {
        return NxEvalStatus::InvalidArgument;
    }
    let inner = unsafe { &mut *handle.cast::<SessionHandleInner>() };
    // A session call changes the session only once the engine's work is done: it works on a
    // copy of the tree and undoes its table writes from their journal when it fails or unwinds,
    // and a reload builds its whole new state aside. So a panic part way through a call leaves
    // the session as it was before the call, and the handle stays usable after
    // `NxEvalStatus::Panic`. The runtime's tests pin this for each call.
    let result = panic::catch_unwind(panic::AssertUnwindSafe(|| {
        session_outcome(call(&mut inner.session))
    }));
    finish_session_entry(out_buffer, result)
}

/// The stack budget of a session whose start request names none: half the runtime's own
/// default, a mebibyte.
///
/// <para>Measured in a release build, a component nested in itself uses about 8 KiB of stack
/// for each level and a template instance about 4 KiB, so this budget renders about 60
/// components, or 125 template instances, nested in one another; the runtime's default reaches
/// its own `maxComponentDepth` of 100, and needs about 820 KiB for it. No one value both
/// reaches that depth and fits a thread given half a mebibyte of stack, as a macOS secondary
/// thread is. Half a mebibyte renders ordinary pages and leaves a thread with a mebibyte of
/// stack, the usual least, as much again for the frames above the call. A caller on a smaller
/// stack sets `maxStackBytes` to what it has free, and one that renders deeper output on a
/// larger stack raises it.</para>
const SESSION_STACK_BYTES: usize = 512 * 1024;

/// Starts a reactive session over a program artifact.
///
/// `request_ptr` and `request_len` describe the request as UTF-8 JSON: `{ "root": "Counter",
/// "arguments": { … }, "environment": { … }, "options": { "maxFuel": 1000 } }`. `root` names a
/// function or a component of the entry module; the arguments and the root environment values
/// are canonical JSON values by name; the options are the session's limits, by the names
/// diagnostics give them, and `"keepUndo": true`, which has the session keep what
/// [`nx_session_undo_flush`] needs. Every key but `root` is optional.
///
/// `maxStackBytes`, the native stack one call may use, defaults to 512 KiB here. In a release
/// build that renders about 60 components nested in one another (about 8 KiB a level), or 125
/// template instances, and output nested deeper fails with a diagnostic naming `maxStackBytes`.
/// The calling thread must have that much stack free: call on a thread with at least a mebibyte
/// of stack, or set `maxStackBytes` to what the thread has free (on a thread given 512 KiB,
/// about 256 KiB, for about 30 nested components). Raise it, on a thread with the stack for it,
/// to render deeper output: about 820 KiB reaches the default `maxComponentDepth` of 100.
///
/// On success `out_handle` is the session and the payload is its first batch, value-stream bytes
/// that build the root's output. On error `out_handle` is null and the payload is the JSON
/// diagnostics. The session copies what it needs of the artifact, which may be freed before it.
///
/// # Safety
///
/// `program_artifact_ptr` must be a program artifact this library returned and has not yet freed.
///
/// `request_ptr`/`request_len` must describe one readable region of that many bytes.
///
/// `out_handle` must point to a writable pointer; the session written to it is released with
/// [`nx_session_free`]. `out_buffer` must point to a writable `NxBuffer` the caller owns; the
/// payload written to it is released with [`nx_free_buffer`].
#[no_mangle]
pub unsafe extern "C" fn nx_session_start(
    program_artifact_ptr: *const NxProgramArtifactHandle,
    request_ptr: *const u8,
    request_len: usize,
    out_handle: *mut *mut NxSessionHandle,
    out_buffer: *mut NxBuffer,
) -> NxEvalStatus {
    if let Err(status) = prepare_out_buffer(out_buffer) {
        return status;
    }
    if out_handle.is_null() {
        return NxEvalStatus::InvalidArgument;
    }
    unsafe {
        *out_handle = std::ptr::null_mut();
    }
    if program_artifact_ptr.is_null() {
        return NxEvalStatus::InvalidArgument;
    }

    let result = panic::catch_unwind(|| {
        let request = unsafe { slice_to_str(request_ptr, request_len) }?;
        with_program_artifact(
            program_artifact_ptr,
            |program_artifact| match start_session(
                program_artifact,
                request,
                SessionOptions {
                    max_stack_bytes: SESSION_STACK_BYTES,
                    ..SessionOptions::default()
                },
            ) {
                Ok((session, batch)) => {
                    let handle = Box::into_raw(Box::new(SessionHandleInner { session }));
                    unsafe {
                        *out_handle = handle.cast::<NxSessionHandle>();
                    }
                    Ok((NxEvalStatus::Ok, FfiPayload::Bytes(batch)))
                }
                Err(error) => session_outcome(Err(error)),
            },
        )
    });

    finish_output_entry(out_buffer, result)
}

/// Gives a session's root new arguments: a UTF-8 JSON object of canonical values by name.
/// Nothing is written until the next [`nx_session_flush`]. On success the payload is null; on
/// error it is the JSON diagnostics and the session is as it was.
///
/// # Safety
///
/// `handle` must be a session this library returned and has not yet freed, used by one call at a
/// time. `arguments_ptr`/`arguments_len` must describe one readable region of that many bytes.
/// `out_buffer` must point to a writable `NxBuffer` the caller owns.
#[no_mangle]
pub unsafe extern "C" fn nx_session_set_arguments(
    handle: *mut NxSessionHandle,
    arguments_ptr: *const u8,
    arguments_len: usize,
    out_buffer: *mut NxBuffer,
) -> NxEvalStatus {
    unsafe {
        with_session(handle, out_buffer, |session| {
            let arguments =
                slice_to_str(arguments_ptr, arguments_len).map_err(SessionError::Transport)?;
            session_set_arguments(session, arguments).map(|()| Vec::new())
        })
    }
}

/// Gives a session new root environment values: a UTF-8 JSON object of canonical values by name.
/// Nothing is written until the next [`nx_session_flush`]. On success the payload is null; on
/// error it is the JSON diagnostics and the session is as it was.
///
/// # Safety
///
/// As [`nx_session_set_arguments`].
#[no_mangle]
pub unsafe extern "C" fn nx_session_set_environment(
    handle: *mut NxSessionHandle,
    environment_ptr: *const u8,
    environment_len: usize,
    out_buffer: *mut NxBuffer,
) -> NxEvalStatus {
    unsafe {
        with_session(handle, out_buffer, |session| {
            let environment =
                slice_to_str(environment_ptr, environment_len).map_err(SessionError::Transport)?;
            session_set_environment(session, environment).map(|()| Vec::new())
        })
    }
}

/// Gives a session a dispatch batch, the value-stream bytes a host encodes for the handlers it
/// taps, and runs each handler. Nothing is written until the next [`nx_session_flush`].
///
/// On success the payload is UTF-8 JSON, `{ "effects": [{ "component", "action" }], "stale":
/// [token] }`: the actions no handler of the output took, each with the component that produced
/// it, and the tokens the session does not hold. On error it is the JSON diagnostics and every
/// state is as it was.
///
/// # Safety
///
/// `handle` must be a session this library returned and has not yet freed, used by one call at a
/// time. `batch_ptr`/`batch_len` must describe one readable region of that many bytes.
/// `out_buffer` must point to a writable `NxBuffer` the caller owns.
#[no_mangle]
pub unsafe extern "C" fn nx_session_dispatch(
    handle: *mut NxSessionHandle,
    batch_ptr: *const u8,
    batch_len: usize,
    out_buffer: *mut NxBuffer,
) -> NxEvalStatus {
    unsafe {
        with_session(handle, out_buffer, |session| {
            let batch = slice_to_bytes(batch_ptr, batch_len).map_err(SessionError::Transport)?;
            session_dispatch(session, batch).map(String::into_bytes)
        })
    }
}

/// Realizes one item of an element's list, as a virtualizing list view asks for a visible row:
/// calls the function the element's `template` field holds with the item at `index` of its
/// `items` field. `node` is the element's node id in the value stream. `item` and `index_param`
/// name the parameters of the template's function type that take the item and its index; a null
/// `index_param_ptr` passes no index. Each name is UTF-8.
///
/// On success `out_item` is the realized item's id and the payload is null. The next
/// [`nx_session_flush`] writes the item's content and keeps it current from then on. An item
/// already realized for the same key and index answers with its id. On error the payload is the
/// JSON diagnostics and the session is as it was.
///
/// # Safety
///
/// `handle` must be a session this library returned and has not yet freed, used by one call at a
/// time. Each pointer and length pair must describe one readable region of that many bytes.
/// `out_item` must point to a writable `uint32_t`, and `out_buffer` to a writable `NxBuffer` the
/// caller owns.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn nx_session_realize_item(
    handle: *mut NxSessionHandle,
    node: u32,
    template_ptr: *const u8,
    template_len: usize,
    items_ptr: *const u8,
    items_len: usize,
    index: u32,
    item_ptr: *const u8,
    item_len: usize,
    index_param_ptr: *const u8,
    index_param_len: usize,
    out_item: *mut u32,
    out_buffer: *mut NxBuffer,
) -> NxEvalStatus {
    if out_item.is_null() {
        return NxEvalStatus::InvalidArgument;
    }
    unsafe {
        with_session(handle, out_buffer, |session| {
            let text = |ptr, len| slice_to_str(ptr, len).map_err(SessionError::Transport);
            let index_param = if index_param_ptr.is_null() {
                None
            } else {
                Some(text(index_param_ptr, index_param_len)?)
            };
            let item = session_realize(
                session,
                RealizeItem {
                    node,
                    template: text(template_ptr, template_len)?,
                    items: text(items_ptr, items_len)?,
                    index,
                    item: text(item_ptr, item_len)?,
                    index_param,
                },
            )?;
            *out_item = item;
            Ok(Vec::new())
        })
    }
}

/// Releases a realized item by its id. The next [`nx_session_flush`] frees its content and
/// discards its state. Releasing an item the session does not hold changes nothing. On success
/// the payload is null.
///
/// # Safety
///
/// As [`nx_session_flush`].
#[no_mangle]
pub unsafe extern "C" fn nx_session_release_item(
    handle: *mut NxSessionHandle,
    item: u32,
    out_buffer: *mut NxBuffer,
) -> NxEvalStatus {
    unsafe {
        with_session(handle, out_buffer, |session| {
            session_release_item(session, item).map(|()| Vec::new())
        })
    }
}

/// Sets how much native stack each later call on the session may use, measured from where that
/// call begins (`maxStackBytes`). A host that calls from different depths of its own stack, such
/// as [`nx_session_realize_item`] from inside the layout of a nested list, sets it to what is
/// free before the call. It changes no output. On success the payload is null. A realized item
/// that runs out of stack in a flush fails alone and is not rebuilt when the budget is raised:
/// release it and realize it again.
///
/// # Safety
///
/// As [`nx_session_flush`].
#[no_mangle]
pub unsafe extern "C" fn nx_session_set_stack_budget(
    handle: *mut NxSessionHandle,
    bytes: usize,
    out_buffer: *mut NxBuffer,
) -> NxEvalStatus {
    unsafe {
        with_session(handle, out_buffer, |session| {
            session.set_stack_budget(bytes);
            Ok(Vec::new())
        })
    }
}

/// The realized items the last successful flush emptied because their content failed. The
/// payload is UTF-8 JSON, `[{ "item": 3, "diagnostics": [ … ] }]`, in the order the flush
/// visited them. Each stays realized, and a later flush builds it again when what it read
/// changes.
///
/// # Safety
///
/// As [`nx_session_flush`].
#[no_mangle]
pub unsafe extern "C" fn nx_session_item_failures(
    handle: *mut NxSessionHandle,
    out_buffer: *mut NxBuffer,
) -> NxEvalStatus {
    unsafe {
        with_session(handle, out_buffer, |session| {
            session_item_failures(session).map(String::into_bytes)
        })
    }
}

/// Runs what a session's inputs since its last flush changed. On success the payload is one
/// batch that brings the host's tree up to date, or a null buffer when there is nothing to say.
/// On error it is the JSON diagnostics, whose first note names the inputs the session discarded,
/// and the session is what it was after its last successful flush.
///
/// # Safety
///
/// `handle` must be a session this library returned and has not yet freed, used by one call at a
/// time. `out_buffer` must point to a writable `NxBuffer` the caller owns.
#[no_mangle]
pub unsafe extern "C" fn nx_session_flush(
    handle: *mut NxSessionHandle,
    out_buffer: *mut NxBuffer,
) -> NxEvalStatus {
    unsafe {
        with_session(handle, out_buffer, |session| {
            session_flush(session).map(Option::unwrap_or_default)
        })
    }
}

/// Flushes a session without a batch for it, and answers with a reset batch that builds its
/// output from nothing, in the next epoch. A host that lost its tree applies it to an empty one.
/// On error the payload is the JSON diagnostics, as [`nx_session_flush`] gives them.
///
/// # Safety
///
/// As [`nx_session_flush`].
#[no_mangle]
pub unsafe extern "C" fn nx_session_reset(
    handle: *mut NxSessionHandle,
    out_buffer: *mut NxBuffer,
) -> NxEvalStatus {
    unsafe { with_session(handle, out_buffer, session_reset) }
}

/// The bit of [`nx_session_reload`]'s `flags` that starts every component instance over,
/// whatever its state declaration: what an editor's "restart" does without a new session.
pub const NX_RELOAD_RESET_ALL: u32 = 1;

/// Swaps a new program into a session: hot reload. Each component instance keeps its state
/// where the new program declares that state as the old one did, at the same place of the
/// output; an instance whose state declaration changed starts over, with every instance below
/// it. Inputs not yet flushed are taken first, as a flush takes them.
///
/// `flags` is `0` or [`NX_RELOAD_RESET_ALL`]; any other bit is refused with
/// `NxEvalStatus::InvalidArgument`.
///
/// On success the payload is a reset batch that builds the new program's output from nothing,
/// in the next epoch: the host applies it to an empty tree, and the tokens and realized items
/// of the old epoch are gone. [`nx_session_reload_report`] says which instances started over.
/// On error the payload is the JSON diagnostics, the new program's or the runtime's, and the
/// session is as it was: it still runs the old program. The session copies what it needs of
/// the artifact, which may be freed before it.
///
/// # Safety
///
/// `handle` must be a session this library returned and has not yet freed, used by one call at a
/// time. `program_artifact_ptr` must be a program artifact this library returned and has not
/// yet freed. `out_buffer` must point to a writable `NxBuffer` the caller owns.
#[no_mangle]
pub unsafe extern "C" fn nx_session_reload(
    handle: *mut NxSessionHandle,
    program_artifact_ptr: *const NxProgramArtifactHandle,
    flags: u32,
    out_buffer: *mut NxBuffer,
) -> NxEvalStatus {
    if program_artifact_ptr.is_null() || flags & !NX_RELOAD_RESET_ALL != 0 {
        if let Err(status) = prepare_out_buffer(out_buffer) {
            return status;
        }
        return NxEvalStatus::InvalidArgument;
    }
    let artifact = unsafe { &*program_artifact_ptr.cast::<ProgramArtifactHandleInner>() };
    let options = ReloadOptions {
        reset_all: flags & NX_RELOAD_RESET_ALL != 0,
    };
    unsafe {
        with_session(handle, out_buffer, |session| {
            session_reload(session, &artifact.program_artifact, options)
        })
    }
}

/// What a session's last successful reload did to the state of its component instances, as
/// JSON: `{ "all": false, "changed": [{ "component", "module", "path" }], "below": [ … ],
/// "unmatched": [ … ] }`. `changed` lists the instances that started over because their state
/// declaration or a value of their state no longer fits, `below` the instances under one of
/// those, and `unmatched` the instances of the old output the new one has no place for. After
/// a reload asked to reset all, `all` is set and the lists are empty. The payload is `null`
/// for a session that has not reloaded. An undone reload puts back the report the session
/// held before it, which is `null` when that reload was its first.
///
/// # Safety
///
/// As [`nx_session_flush`].
#[no_mangle]
pub unsafe extern "C" fn nx_session_reload_report(
    handle: *mut NxSessionHandle,
    out_buffer: *mut NxBuffer,
) -> NxEvalStatus {
    unsafe {
        with_session(handle, out_buffer, |session| {
            Ok(session_reload_report(session).into_bytes())
        })
    }
}

/// Backs out a session's last successful flush, reset or reload, for a host that could not
/// apply its batch: the session is what it was after the flush before, and the host, which
/// drops the batch, still shows the session's output. Only a session started with
/// `"keepUndo": true` keeps what this needs, and only until its next flush.
///
/// On success the payload is a JSON array of the inputs that are gone with the undone call,
/// each written as a failed flush's note writes it: `["dispatch 3", "realizeItem 2"]`. On
/// error it is the JSON diagnostics (`nx-session-undo`: the session keeps no undo, or has
/// nothing to undo) and the session is as it was.
///
/// # Safety
///
/// As [`nx_session_flush`].
#[no_mangle]
pub unsafe extern "C" fn nx_session_undo_flush(
    handle: *mut NxSessionHandle,
    out_buffer: *mut NxBuffer,
) -> NxEvalStatus {
    unsafe {
        with_session(handle, out_buffer, |session| {
            session_undo_flush(session).map(String::into_bytes)
        })
    }
}

/// Releases a session.
///
/// # Safety
///
/// `handle` must be a session this library returned and has not yet freed, or null. It must not
/// be used again afterwards.
#[no_mangle]
pub unsafe extern "C" fn nx_session_free(handle: *mut NxSessionHandle) {
    if handle.is_null() {
        return;
    }

    unsafe {
        let _ = Box::from_raw(handle.cast::<SessionHandleInner>());
    }
}

unsafe fn slice_to_str<'a>(ptr: *const u8, len: usize) -> Result<&'a str, String> {
    if len == 0 {
        return Ok("");
    }
    if ptr.is_null() {
        return Err("null pointer".to_string());
    }

    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    std::str::from_utf8(bytes).map_err(|e| format!("invalid utf-8: {e}"))
}

unsafe fn slice_to_bytes<'a>(ptr: *const u8, len: usize) -> Result<&'a [u8], String> {
    if len == 0 {
        return Ok(&[]);
    }
    if ptr.is_null() {
        return Err("null pointer".to_string());
    }

    Ok(unsafe { std::slice::from_raw_parts(ptr, len) })
}

fn vec_to_buffer(vec: Vec<u8>) -> NxBuffer {
    let mut vec = std::mem::ManuallyDrop::new(vec);
    NxBuffer {
        ptr: vec.as_mut_ptr(),
        len: vec.len(),
        cap: vec.capacity(),
    }
}
