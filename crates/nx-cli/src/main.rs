//! NX CLI - Command-line tools for parsing, checking, and running NX code.
//!
//! Provides commands like:
//! - `nxlang run <file>` - Run an NX file and output the result
//! - `nxlang typegen <path> --language <csharp|typescript>` - Generate language-specific type definitions
//! - `nxlang codegen <path> --target <javascript|typescript|nx-ir>` - Generate executable output
//! - `nxlang parse <file>` - Parse and display AST (future)
//! - `nxlang check <file>` - Type check and report errors (future)
//! - `nxlang format <file>` - Format NX source code (future)

mod typegen;

use clap::{Parser, Subcommand};
use nx_api::codegen::{
    emit_js_program_module, emit_nx_ir, emit_program, CodegenOptions, JsProgramModuleOptions,
    NxIrEmitOptions,
};
use nx_api::ir_runtime::{
    Environment, FunctionValue, LinkOptions, PreparedModule, Program, RuntimeOptions,
};
use nx_api::{
    build_program_artifact_from_source, build_workspace_program_artifact, LibraryRegistry,
    NxDiagnostic, NxSeverity, NxWorkspace, ProgramArtifact, ProgramBuildContext,
};
use nx_diagnostics::{render_diagnostics_cli, Diagnostic, Label, Severity, TextSize, TextSpan};
use nx_hir::{lower_source_module, Item, LoweredModule};
use nx_ir::{explain_nx_ir_image, explain_nx_ir_image_stats};
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

#[derive(Parser)]
#[command(name = "nxlang")]
#[command(version = env!("CARGO_PKG_VERSION"))]
#[command(about = "NX Language CLI - Tools for NX development", long_about = None)]
#[command(disable_version_flag = true)]
struct Cli {
    /// Print version
    #[arg(short = 'v', short_alias = 'V', long = "version", action = clap::ArgAction::Version)]
    version: (),

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Run an NX file and output the result
    ///
    /// Executes the root function in the NX file and prints the result.
    /// If the file has no root element/function, an error is reported.
    /// Each run allows 1,000,000 IR operations, 100 nested calls and a 1 MiB evaluation stack.
    Run {
        /// Path to the NX file to run
        file: PathBuf,

        /// Output format for the evaluation result
        #[arg(long, default_value_t = OutputFormat::Nx)]
        format: OutputFormat,

        /// Write output to a file instead of stdout
        #[arg(short, long)]
        output: Option<PathBuf>,

        /// Set an environment value's root value, as `name=value`; may be repeated. The value is
        /// a bare word for a union case or a string, or JSON for anything else
        #[arg(long = "env", value_name = "NAME=VALUE")]
        env: Vec<String>,
    },

    /// Generate language-specific type definitions from an NX file, library directory, or
    /// standard library
    ///
    /// Outputs exported NX type declarations. File input generates one file. Directory input
    /// analyzes the full library and writes one generated file per contributing module. A standard
    /// library name such as `@nx/agent` generates that library's types from the source the
    /// compiler carries, as for a library directory.
    Typegen {
        /// Path to an NX source file or NX library directory, or a standard library name such as
        /// `@nx/agent`
        file: PathBuf,

        /// Target language for generated code
        #[arg(long, value_enum)]
        language: GenLanguage,

        /// Write output to a file for single-file generation or a directory for library generation
        #[arg(short, long)]
        output: Option<PathBuf>,

        /// Optional .editorconfig file to control formatting of generated output
        #[arg(long)]
        editorconfig: Option<PathBuf>,

        /// C# namespace for generated types (only used for --language csharp). Defaults to
        /// `Nx.Generated`, or for a standard library to the namespace its references use, such as
        /// `NxLang.Agent`
        #[arg(long)]
        csharp_namespace: Option<String>,

        /// Package prefix for TypeScript dependency-library imports (only used for --language
        /// typescript)
        #[arg(long = "typescript-package-prefix")]
        typescript_package_prefix: Option<String>,
    },

    /// Generate executable TypeScript, JavaScript, or NX IR from an NX file or workspace directory
    Codegen {
        /// Path to an NX source file or workspace directory
        file: PathBuf,

        /// Executable output target
        #[arg(long, value_enum)]
        target: ExecutableTarget,

        /// Output directory for generated program and runtime files
        #[arg(short, long)]
        output: PathBuf,

        /// Executable output format
        #[arg(long, default_value_t = ExecutableOutputFormat::Files)]
        format: ExecutableOutputFormat,

        /// Entry module identity when generating from a workspace directory
        #[arg(long)]
        entry: Option<String>,
    },

    /// Inspect NX IR artifacts
    Ir {
        #[command(subcommand)]
        command: IrCommands,
    },
}

#[derive(Subcommand)]
enum IrCommands {
    /// Print an NX IR artifact as readable text, with every table index resolved
    Explain {
        /// Path to an .nxir artifact
        artifact: PathBuf,
        /// Print the template statistics of the artifact's own module instead of the explanation
        #[arg(long)]
        stats: bool,
    },
}

#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum OutputFormat {
    Nx,
    Json,
}

#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum GenLanguage {
    Csharp,
    Typescript,
}

#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum ExecutableTarget {
    Javascript,
    Typescript,
    #[value(name = "nx-ir")]
    NxIr,
}

#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum ExecutableOutputFormat {
    Files,
    #[value(name = "program-module")]
    JsProgramModule,
}

impl std::fmt::Display for OutputFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OutputFormat::Nx => write!(f, "nx"),
            OutputFormat::Json => write!(f, "json"),
        }
    }
}

impl std::fmt::Display for ExecutableOutputFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExecutableOutputFormat::Files => write!(f, "files"),
            ExecutableOutputFormat::JsProgramModule => write!(f, "program-module"),
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();

    match cli.command {
        Commands::Run {
            file,
            format,
            output,
            env,
        } => run_file(&file, format, output.as_ref(), &env),
        Commands::Typegen {
            file,
            language,
            output,
            editorconfig,
            csharp_namespace,
            typescript_package_prefix,
        } => generate_types(
            &file,
            language,
            output.as_ref(),
            editorconfig.as_ref(),
            csharp_namespace.as_deref(),
            typescript_package_prefix.as_deref(),
        ),
        Commands::Codegen {
            file,
            target,
            output,
            format,
            entry,
        } => generate_executable_source(&file, target, format, &output, entry.as_deref()),
        Commands::Ir {
            command: IrCommands::Explain { artifact, stats },
        } => explain_ir_artifact(&artifact, stats),
    }
}

fn explain_ir_artifact(path: &Path, stats: bool) -> ExitCode {
    let image = match std::fs::read(path) {
        Ok(image) => image,
        Err(error) => {
            eprintln!("Error reading '{}': {}", path.display(), error);
            return ExitCode::from(1);
        }
    };
    let explained = if stats {
        explain_nx_ir_image_stats(&image)
    } else {
        explain_nx_ir_image(&image)
    };
    match explained {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::from(1)
        }
    }
}

/// The `--env name=value` arguments, as name and value text.
fn environment_args(args: &[String]) -> Result<Vec<(String, String)>, String> {
    let mut values = Vec::with_capacity(args.len());
    for arg in args {
        let Some((name, text)) = arg.split_once('=') else {
            return Err(format!(
                "Error: --env '{arg}' is not of the form name=value"
            ));
        };
        let name = name.trim();
        if name.is_empty() {
            return Err(format!("Error: --env '{arg}' names no environment value"));
        }
        values.push((name.to_string(), text.to_string()));
    }
    Ok(values)
}

/// The root environment the `--env` arguments give. A value of an environment value declared
/// `string` is its text as written, so `--env version=1.0` is the string `1.0`; any other value
/// is JSON, or a bare word, which is a union case's name or a string. The runtime checks each
/// against its declared type.
fn environment_from_args(program: &ProgramArtifact, args: Vec<(String, String)>) -> Environment {
    Environment::root(args.into_iter().map(|(name, text)| {
        let value = if environment_is_string(program, &name) {
            nx_value::NxValue::String(text)
        } else {
            nx_value::NxValue::from_json_str(&text).unwrap_or(nx_value::NxValue::String(text))
        };
        (name, value)
    }))
}

/// Whether every environment value of the program `name` can name is declared `string`.
fn environment_is_string(program: &ProgramArtifact, name: &str) -> bool {
    let (module, simple) = match name.rsplit_once("::") {
        Some((module, simple)) => (Some(module), simple),
        None => (None, name),
    };
    let item_name = format!("env.{simple}");
    let mut types = program
        .root_modules
        .iter()
        .chain(
            program
                .libraries
                .iter()
                .flat_map(|library| library.modules.iter()),
        )
        .filter(|artifact| module.is_none_or(|module| artifact.file_name == module))
        .filter_map(|artifact| artifact.lowered_module.as_deref())
        .flat_map(|lowered| lowered.items().iter())
        .filter_map(|item| match item {
            Item::Value(value) if value.name.as_str() == item_name => value.ty.as_ref(),
            _ => None,
        })
        .peekable();
    types.peek().is_some()
        && types.all(|ty| {
            matches!(
                nx_hir::ast::spell_type_ref(ty).as_str(),
                "string" | "string?"
            )
        })
}

fn run_file(
    path: &PathBuf,
    format: OutputFormat,
    output: Option<&PathBuf>,
    env: &[String],
) -> ExitCode {
    let environment = match environment_args(env) {
        Ok(environment) => environment,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(1);
        }
    };
    // Check if file exists
    if !path.exists() {
        eprintln!("Error: File not found: {}", path.display());
        return ExitCode::from(1);
    }

    // Check if it's an .nx file
    if path.extension().and_then(|e| e.to_str()) != Some("nx") {
        eprintln!(
            "Warning: File '{}' does not have .nx extension",
            path.display()
        );
    }

    // Read the source file once
    let source = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Error reading file: {}", e);
            return ExitCode::from(1);
        }
    };

    let program = match load_source_program_for_run(&source, path.as_path()) {
        Ok(program) => program,
        Err(exit_code) => return exit_code,
    };
    let Some(module) = program
        .root_modules
        .iter()
        .find(|module| module.file_name == program.entry_identity)
        .and_then(|artifact| artifact.lowered_module.as_ref())
    else {
        eprintln!("Error: No root module available for '{}'", path.display());
        return ExitCode::from(1);
    };

    // Check if there's a root function
    let has_root = module
        .items()
        .iter()
        .any(|item| matches!(item, Item::Function(f) if f.name.as_str() == "root"));

    if !has_root {
        eprintln!("Error: No root element found in '{}'", path.display());
        eprintln!("Hint: Add a top-level element to create an implicit root function.");
        return ExitCode::from(1);
    }

    let environment = environment_from_args(&program, environment);
    let value = match execute_program(&program, environment) {
        Ok(value) => value,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(1);
        }
    };
    let output_text = match format_output(&program, &value, format) {
        Ok(text) => text,
        Err(message) => {
            eprintln!("Error: {message}");
            return ExitCode::from(1);
        }
    };
    if let Some(output_path) = output {
        if let Err(error) = std::fs::write(output_path, format!("{output_text}\n")) {
            eprintln!(
                "Error writing output to '{}': {error}",
                output_path.display()
            );
            return ExitCode::from(1);
        }
    } else {
        println!("{output_text}");
    }
    ExitCode::SUCCESS
}

/// Each invocation compiles, links and receives a fresh finite operation budget.
fn execute_program(
    artifact: &ProgramArtifact,
    environment: Environment,
) -> Result<FunctionValue, String> {
    let images = emit_nx_ir(
        artifact,
        &NxIrEmitOptions {
            modules: Some(Vec::new()),
            debug: true,
        },
    )
    .map_err(|e| codegen_error_text(artifact, &e.diagnostics))?;
    let modules = images
        .into_iter()
        .map(|image| PreparedModule::prepare(image.bytes).map(|m| (image.identity, m)))
        .collect::<Result<BTreeMap<_, _>, _>>()
        .map_err(|e| runtime_error_text(artifact, e))?;
    let entry = modules
        .get(&artifact.entry_identity)
        .ok_or("No selected entry module")?;
    let program = Program::link(
        entry,
        |identity| modules.get(identity).cloned(),
        &LinkOptions::default(),
    )
    .map_err(|e| runtime_error_text(artifact, e))?;
    program
        .evaluate_function_value(
            "root",
            &[],
            &RuntimeOptions {
                max_operations: Some(1_000_000),
                environment,
                ..RuntimeOptions::default()
            },
        )
        .map_err(|error| runtime_error_text(artifact, error))
}

fn program_sources(artifact: &ProgramArtifact) -> HashMap<String, String> {
    artifact
        .source_entries()
        .into_iter()
        .map(|entry| (entry.identity.to_string(), entry.source.to_string()))
        .collect()
}

fn codegen_error_text(artifact: &ProgramArtifact, diagnostics: &[Diagnostic]) -> String {
    let diagnostics: Vec<_> = diagnostics
        .iter()
        .map(|diagnostic| {
            let code = diagnostic.code().unwrap_or("codegen-error");
            let mut builder = Diagnostic::error(code)
                .with_message(format!("[{code}] {}", diagnostic.message()))
                .with_labels(diagnostic.labels().iter().cloned());
            if let Some(help) = diagnostic.help() {
                builder = builder.with_help(help);
            }
            if let Some(note) = diagnostic.note() {
                builder = builder.with_note(note);
            }
            builder.build()
        })
        .collect();
    render_diagnostics_cli(&diagnostics, &program_sources(artifact))
}

fn runtime_error_text(
    artifact: &ProgramArtifact,
    error: nx_api::ir_runtime::NxIrRuntimeError,
) -> String {
    let sources = program_sources(artifact);
    error
        .diagnostics
        .into_iter()
        .map(|d| {
            let message = format!("[{}] {}", d.code, d.message);
            if let Some(span) = d.source.filter(|span| {
                sources
                    .get(&span.identity)
                    .is_some_and(|text| text.get(span.start as usize..span.end as usize).is_some())
            }) {
                let diagnostic = Diagnostic::error(d.code)
                    .with_message(message)
                    .with_label(Label::primary(
                        span.identity,
                        TextSpan::new(TextSize::from(span.start), TextSize::from(span.end)),
                    ))
                    .build();
                render_diagnostics_cli(&[diagnostic], &sources)
            } else {
                let declaration = d
                    .declaration
                    .unwrap_or_else(|| format!("{}::root", artifact.entry_identity));
                format!("error {declaration}: {message}\n")
            }
        })
        .collect()
}

fn generate_types(
    path: &Path,
    language: GenLanguage,
    output: Option<&PathBuf>,
    editorconfig: Option<&PathBuf>,
    csharp_namespace: Option<&str>,
    typescript_package_prefix: Option<&str>,
) -> ExitCode {
    // A name under `@nx/` is a standard library before it is a path.
    let standard_library = match standard_library_input(path) {
        Ok(library) => library,
        Err(message) => {
            eprintln!("Error: {}", message);
            return ExitCode::from(1);
        }
    };
    let input_kind = match standard_library {
        Some(_) => GenerateInputKind::LibraryDirectory,
        None => match classify_generate_input(path) {
            Ok(kind) => kind,
            Err(message) => {
                eprintln!("Error: {}", message);
                return ExitCode::from(1);
            }
        },
    };

    let target_language = match language {
        GenLanguage::Typescript => typegen::TargetLanguage::TypeScript,
        GenLanguage::Csharp => typegen::TargetLanguage::CSharp,
    };
    // A standard library's contracts default to the namespace every host library's generated code
    // refers to them by, so the two bind without the caller repeating it.
    let csharp_namespace = match language {
        GenLanguage::Typescript => None,
        GenLanguage::Csharp => Some(
            csharp_namespace
                .or(standard_library.map(|library| library.csharp_namespace))
                .unwrap_or(typegen::DEFAULT_CSHARP_NAMESPACE)
                .to_string(),
        ),
    };
    let typescript_package_prefix = match language {
        GenLanguage::Typescript => typescript_package_prefix.map(str::to_string),
        GenLanguage::Csharp => None,
    };

    let format_target_name = match input_kind {
        GenerateInputKind::SourceFile => output
            .and_then(|output_path| output_path.file_name().and_then(|name| name.to_str()))
            .unwrap_or(typegen::default_single_file_name(target_language)),
        GenerateInputKind::LibraryDirectory => {
            typegen::default_library_target_name(target_language)
        }
    };
    let format = match resolve_format_options(target_language, editorconfig, format_target_name) {
        Ok(format) => format,
        Err(message) => {
            eprintln!("Error: {}", message);
            return ExitCode::from(1);
        }
    };
    let opts = typegen::GenerateTypesOptions {
        language: target_language,
        csharp_namespace,
        typescript_package_prefix,
        format,
    };

    if let Some(library) = standard_library {
        return generate_types_from_library(path, output, &opts, || {
            Ok(Arc::clone(library.artifact()))
        });
    }
    match input_kind {
        GenerateInputKind::SourceFile => generate_types_from_file(path, output, &opts),
        GenerateInputKind::LibraryDirectory => {
            generate_types_from_library(path, output, &opts, || {
                LibraryRegistry::new().load_library_from_directory(path)
            })
        }
    }
}

/// The standard library `path` names, when it is written as one: `@nx/<name>`.
///
/// <para>Any argument under `@nx/` is read as a standard library name, so one that names none is an
/// error listing those that exist rather than a path that happens not to be there.</para>
fn standard_library_input(path: &Path) -> Result<Option<&'static nx_api::StandardLibrary>, String> {
    let name = path.to_string_lossy().replace('\\', "/");
    if name != "@nx" && !name.starts_with(nx_hir::NX_RESERVED_ROOT_PREFIX) {
        return Ok(None);
    }
    nx_api::standard_library_entry(&name)
        .map(Some)
        .ok_or_else(|| nx_api::unknown_standard_library_message(&name))
}

fn generate_executable_source(
    path: &Path,
    target: ExecutableTarget,
    format: ExecutableOutputFormat,
    output_root: &Path,
    entry: Option<&str>,
) -> ExitCode {
    let input_kind = match classify_generate_input(path) {
        Ok(kind) => kind,
        Err(message) => {
            eprintln!("Error: {}", message);
            return ExitCode::from(1);
        }
    };

    if output_root.exists() && !output_root.is_dir() {
        eprintln!("Error: Executable codegen requires --output to be a directory root");
        return ExitCode::from(1);
    }

    let artifact = match input_kind {
        GenerateInputKind::SourceFile => load_source_program_for_codegen(path),
        GenerateInputKind::LibraryDirectory => load_workspace_program_for_codegen(path, entry),
    };
    let artifact = match artifact {
        Ok(artifact) => artifact,
        Err(exit_code) => return exit_code,
    };

    if target == ExecutableTarget::NxIr {
        if format != ExecutableOutputFormat::Files {
            eprintln!("Error: NX IR codegen does not use --format; use --target nx-ir");
            return ExitCode::from(1);
        }
        return generate_executable_nx_ir(
            &artifact,
            output_root,
            input_kind == GenerateInputKind::SourceFile,
        );
    }

    if format == ExecutableOutputFormat::JsProgramModule {
        return generate_executable_js_program_module(&artifact, target, output_root);
    }

    let options = match target {
        ExecutableTarget::Typescript => CodegenOptions::typescript(),
        ExecutableTarget::Javascript => CodegenOptions::javascript(),
        ExecutableTarget::NxIr => unreachable!("NX IR target is handled before source codegen"),
    };
    let generated = match emit_program(&artifact, &options) {
        Ok(output) => output,
        Err(error) => return render_codegen_diagnostics(&artifact, &error.diagnostics),
    };

    for warning in &generated.warnings {
        eprintln!("Warning: {}", warning.message);
    }

    if let Err(error) = std::fs::create_dir_all(output_root) {
        eprintln!(
            "Error creating output directory '{}': {}",
            output_root.display(),
            error
        );
        return ExitCode::from(1);
    }

    for file in generated.files {
        let target_path = match resolve_generated_output_path(output_root, &file.relative_path) {
            Ok(path) => path,
            Err(message) => {
                eprintln!("Error: {}", message);
                return ExitCode::from(1);
            }
        };
        if let Some(parent) = target_path.parent() {
            if let Err(error) = std::fs::create_dir_all(parent) {
                eprintln!(
                    "Error creating output directory '{}': {}",
                    parent.display(),
                    error
                );
                return ExitCode::from(1);
            }
        }

        if let Err(error) = std::fs::write(&target_path, file.content) {
            eprintln!(
                "Error writing output to '{}': {}",
                target_path.display(),
                error
            );
            return ExitCode::from(1);
        }
    }

    ExitCode::SUCCESS
}

fn generate_executable_nx_ir(
    artifact: &ProgramArtifact,
    output_root: &Path,
    flatten: bool,
) -> ExitCode {
    let generated = match emit_nx_ir(artifact, &NxIrEmitOptions::every_module_with_debug()) {
        Ok(output) => output,
        Err(error) => return render_codegen_diagnostics(artifact, &error.diagnostics),
    };

    if let Err(error) = std::fs::create_dir_all(output_root) {
        eprintln!(
            "Error creating output directory '{}': {}",
            output_root.display(),
            error
        );
        return ExitCode::from(1);
    }

    for module in generated {
        let target_path = match resolve_generated_output_path(
            output_root,
            &nx_ir_relative_path(&module.identity, flatten),
        ) {
            Ok(path) => path,
            Err(message) => {
                eprintln!("Error: {}", message);
                return ExitCode::from(1);
            }
        };
        if let Some(parent) = target_path.parent() {
            if let Err(error) = std::fs::create_dir_all(parent) {
                eprintln!(
                    "Error creating output directory '{}': {}",
                    parent.display(),
                    error
                );
                return ExitCode::from(1);
            }
        }
        if let Err(error) = std::fs::write(&target_path, module.bytes) {
            eprintln!(
                "Error writing output to '{}': {}",
                target_path.display(),
                error
            );
            return ExitCode::from(1);
        }
    }

    ExitCode::SUCCESS
}

/// Where a module's artifact goes under the output root: its identity with `.nxir` in place of
/// `.nx`. A source-file build's identity is the path the caller gave (`flatten`), so only its
/// file name is kept; a workspace identity keeps its directories. A standard library module keeps
/// its directories either way: its identity is never a caller's path, and flattened it could take
/// the entry's own file name (`agent.nxir`).
fn nx_ir_relative_path(identity: &str, flatten: bool) -> PathBuf {
    let path = Path::new(identity);
    let flatten = flatten && nx_api::standard_library_for_module(identity).is_none();
    let escapes = flatten
        || path.is_absolute()
        || path.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        });
    let relative = if escapes {
        PathBuf::from(path.file_name().unwrap_or_default())
    } else {
        path.to_path_buf()
    };
    let stem = relative
        .file_stem()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("program")
        .to_string();
    relative.with_file_name(format!("{stem}.nxir"))
}

fn generate_executable_js_program_module(
    artifact: &ProgramArtifact,
    target: ExecutableTarget,
    output_root: &Path,
) -> ExitCode {
    if target != ExecutableTarget::Javascript {
        eprintln!("Error: Program-module codegen is only supported with --target javascript");
        return ExitCode::from(1);
    }

    let generated = match emit_js_program_module(artifact, &JsProgramModuleOptions::javascript()) {
        Ok(output) => output,
        Err(error) => return render_codegen_diagnostics(artifact, &error.diagnostics),
    };

    if let Err(error) = std::fs::create_dir_all(output_root) {
        eprintln!(
            "Error creating output directory '{}': {}",
            output_root.display(),
            error
        );
        return ExitCode::from(1);
    }

    let target_path = match resolve_generated_output_path(output_root, Path::new("program.js")) {
        Ok(path) => path,
        Err(message) => {
            eprintln!("Error: {}", message);
            return ExitCode::from(1);
        }
    };
    if let Err(error) = std::fs::write(&target_path, generated.source_text) {
        eprintln!(
            "Error writing output to '{}': {}",
            target_path.display(),
            error
        );
        return ExitCode::from(1);
    }

    ExitCode::SUCCESS
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GenerateInputKind {
    SourceFile,
    LibraryDirectory,
}

fn classify_generate_input(path: &Path) -> Result<GenerateInputKind, String> {
    let metadata =
        std::fs::metadata(path).map_err(|_| format!("Input not found: {}", path.display()))?;

    if metadata.is_dir() {
        return Ok(GenerateInputKind::LibraryDirectory);
    }

    if metadata.is_file() {
        if path.extension().and_then(|extension| extension.to_str()) == Some("nx") {
            return Ok(GenerateInputKind::SourceFile);
        }

        return Err(format!(
            "Unsupported input '{}': expected a .nx file or a directory",
            path.display()
        ));
    }

    Err(format!(
        "Unsupported input '{}': expected a .nx file or a directory",
        path.display()
    ))
}

fn resolve_format_options(
    language: typegen::TargetLanguage,
    editorconfig: Option<&PathBuf>,
    target_file_name: &str,
) -> Result<typegen::options::FormatOptions, String> {
    match editorconfig {
        Some(path) => typegen::format_options_from_editorconfig(language, path, target_file_name),
        None => Ok(typegen::options::FormatOptions::defaults_for(language)),
    }
}

fn generate_types_from_file(
    path: &Path,
    output: Option<&PathBuf>,
    opts: &typegen::GenerateTypesOptions,
) -> ExitCode {
    if output.is_some_and(|output_path| output_path.is_dir()) {
        eprintln!(
            "Error: Single-file generation requires --output to be a file path, not a directory"
        );
        return ExitCode::from(1);
    }

    let source = match std::fs::read_to_string(path) {
        Ok(source) => source,
        Err(error) => {
            eprintln!("Error reading file: {}", error);
            return ExitCode::from(1);
        }
    };

    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("unknown");
    if let Err(exit_code) = load_source_module(&source, file_name, path) {
        return exit_code;
    }

    let generated = match typegen::generate_types_with_warnings(&source, path, opts) {
        Ok(output) => output,
        Err(message) => {
            eprintln!("Error: {}", message);
            return ExitCode::from(1);
        }
    };
    render_generate_warnings(&generated.warnings);

    if let Some(output_path) = output {
        if let Err(error) = std::fs::write(output_path, generated.value) {
            eprintln!(
                "Error writing output to '{}': {}",
                output_path.display(),
                error
            );
            return ExitCode::from(1);
        }
    } else {
        print!("{}", generated.value);
    }

    ExitCode::SUCCESS
}

fn generate_types_from_library(
    path: &Path,
    output: Option<&PathBuf>,
    opts: &typegen::GenerateTypesOptions,
    load: impl FnOnce() -> Result<Arc<nx_api::LibraryArtifact>, Vec<nx_api::NxDiagnostic>>,
) -> ExitCode {
    let Some(output_root) = output else {
        eprintln!("Error: Library generation requires an output directory");
        return ExitCode::from(1);
    };

    if output_root.exists() && !output_root.is_dir() {
        eprintln!("Error: Library generation requires --output to be a directory root");
        return ExitCode::from(1);
    }

    let library = match load() {
        Ok(library) => library,
        Err(diagnostics) => return render_api_diagnostics(&diagnostics),
    };

    if library.modules.is_empty() {
        eprintln!(
            "Error: '{}' is not a valid NX library root because it contains no .nx source files",
            path.display()
        );
        return ExitCode::from(1);
    }

    let generated = match typegen::generate_library_types_with_warnings(library.as_ref(), opts) {
        Ok(output) => output,
        Err(message) => {
            eprintln!("Error: {}", message);
            return ExitCode::from(1);
        }
    };
    render_generate_warnings(&generated.warnings);

    if let Err(error) = std::fs::create_dir_all(output_root) {
        eprintln!(
            "Error creating output directory '{}': {}",
            output_root.display(),
            error
        );
        return ExitCode::from(1);
    }

    for file in generated.value {
        let target_path = match resolve_generated_output_path(output_root, &file.relative_path) {
            Ok(path) => path,
            Err(message) => {
                eprintln!("Error: {}", message);
                return ExitCode::from(1);
            }
        };
        if let Some(parent) = target_path.parent() {
            if let Err(error) = std::fs::create_dir_all(parent) {
                eprintln!(
                    "Error creating output directory '{}': {}",
                    parent.display(),
                    error
                );
                return ExitCode::from(1);
            }
        }

        if let Err(error) = std::fs::write(&target_path, file.content) {
            eprintln!(
                "Error writing output to '{}': {}",
                target_path.display(),
                error
            );
            return ExitCode::from(1);
        }
    }

    ExitCode::SUCCESS
}

fn load_source_program_for_codegen(path: &Path) -> Result<ProgramArtifact, ExitCode> {
    let source = match std::fs::read_to_string(path) {
        Ok(source) => source,
        Err(error) => {
            eprintln!("Error reading file: {}", error);
            return Err(ExitCode::from(1));
        }
    };

    load_source_program_for_run(&source, path)
}

fn load_workspace_program_for_codegen(
    root_path: &Path,
    entry: Option<&str>,
) -> Result<ProgramArtifact, ExitCode> {
    let workspace = match NxWorkspace::from_directory(root_path) {
        Ok(workspace) => workspace,
        Err(error) => {
            eprintln!("Error: {}", error);
            return Err(ExitCode::from(1));
        }
    };

    if workspace.modules().is_empty() {
        eprintln!(
            "Error: '{}' is not a valid NX workspace because it contains no .nx source files",
            root_path.display()
        );
        return Err(ExitCode::from(1));
    }

    let entry_identity = match entry {
        Some(entry) => entry.to_string(),
        None => match default_workspace_entry(&workspace) {
            Ok(identity) => identity,
            Err(message) => {
                eprintln!("Error: {}", message);
                return Err(ExitCode::from(1));
            }
        },
    };

    match build_workspace_program_artifact(
        &workspace,
        &entry_identity,
        &ProgramBuildContext::empty(),
    ) {
        Ok(program) => {
            print_program_diagnostics(&program, &program.source_diagnostics());
            Ok(program)
        }
        Err(diagnostics) => {
            let sources = workspace
                .modules()
                .iter()
                .map(|module| (module.identity().to_string(), module.source().to_string()))
                .collect::<HashMap<_, _>>();
            let diagnostics = diagnostics
                .iter()
                .map(diagnostic_from_api)
                .collect::<Vec<_>>();
            eprint!("{}", render_diagnostics_cli(&diagnostics, &sources));
            Err(ExitCode::from(1))
        }
    }
}

/// The compiler's form of a diagnostic that the API answered with, which the renderer takes.
fn diagnostic_from_api(diagnostic: &NxDiagnostic) -> Diagnostic {
    let code = diagnostic.code.clone().unwrap_or_default();
    let labels = diagnostic.labels.iter().map(|label| {
        let offset = |byte: i32| TextSize::from(u32::try_from(byte).unwrap_or(0));
        let span = TextSpan::new(offset(label.span.start_byte), offset(label.span.end_byte));
        let shown = if label.primary {
            Label::primary(label.file.clone(), span)
        } else {
            Label::secondary(label.file.clone(), span)
        };
        match &label.message {
            Some(message) => shown.with_message(message),
            None => shown,
        }
    });
    let mut builder = match diagnostic.severity {
        NxSeverity::Error => Diagnostic::error(code),
        NxSeverity::Warning => Diagnostic::warning(code),
        NxSeverity::Info => Diagnostic::info(code),
        NxSeverity::Hint => Diagnostic::hint(code),
    }
    .with_message(diagnostic.message.clone())
    .with_labels(labels);
    if let Some(help) = &diagnostic.help {
        builder = builder.with_help(help);
    }
    if let Some(note) = &diagnostic.note {
        builder = builder.with_note(note);
    }
    builder.build()
}

fn default_workspace_entry(workspace: &NxWorkspace) -> Result<String, String> {
    let modules = workspace.modules();
    if modules.len() == 1 {
        return Ok(modules[0].identity().to_string());
    }
    if modules.iter().any(|module| module.identity() == "main.nx") {
        return Ok("main.nx".to_string());
    }
    Err("Workspace executable codegen requires --entry when the directory contains multiple .nx files".to_string())
}

fn render_generate_warnings(warnings: &[String]) {
    for warning in warnings {
        eprintln!("Warning: {}", warning);
    }
}

fn resolve_generated_output_path(
    output_root: &Path,
    relative_path: &Path,
) -> Result<PathBuf, String> {
    if relative_path.as_os_str().is_empty() {
        return Err("Generated output path must not be empty".to_string());
    }

    for component in relative_path.components() {
        match component {
            Component::Normal(_) | Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!(
                    "Generated output path '{}' escapes the output directory",
                    relative_path.display()
                ));
            }
        }
    }

    Ok(output_root.join(relative_path))
}

fn render_api_diagnostics(diagnostics: &[NxDiagnostic]) -> ExitCode {
    for diagnostic in diagnostics {
        let severity = match diagnostic.severity {
            NxSeverity::Error => "error",
            NxSeverity::Warning => "warning",
            NxSeverity::Info => "info",
            NxSeverity::Hint => "hint",
        };
        eprintln!("{severity}: {}", diagnostic.message);

        for label in &diagnostic.labels {
            if label.file.is_empty() {
                continue;
            }

            eprintln!(
                "  --> {}:{}:{}",
                label.file, label.span.start_line, label.span.start_column
            );
            if let Some(message) = &label.message {
                eprintln!("   | {}", message);
            }
        }

        if let Some(help) = &diagnostic.help {
            eprintln!("help: {}", help);
        }

        if let Some(note) = &diagnostic.note {
            eprintln!("note: {}", note);
        }
    }

    ExitCode::from(1)
}

fn render_codegen_diagnostics(program: &ProgramArtifact, diagnostics: &[Diagnostic]) -> ExitCode {
    print_program_diagnostics(program, diagnostics);
    ExitCode::from(1)
}

/// Prints diagnostics about a program's sources to standard error, each with its own severity.
fn print_program_diagnostics(program: &ProgramArtifact, diagnostics: &[Diagnostic]) {
    let sources = program
        .source_entries()
        .iter()
        .map(|entry| (entry.identity.to_string(), entry.source.to_string()))
        .collect::<HashMap<_, _>>();
    eprint!("{}", render_diagnostics_cli(diagnostics, &sources));
}

/// Formats only the output requested by the caller; JSON does not require an NX spelling.
fn format_output(
    artifact: &ProgramArtifact,
    value: &FunctionValue,
    format: OutputFormat,
) -> Result<String, String> {
    match format {
        OutputFormat::Nx => nx_api::format_program_artifact_function_value(artifact, "root", value)
            .map(|value| value.text),
        OutputFormat::Json => value
            .canonical()
            .to_json_string_pretty()
            .map_err(|error| error.to_string()),
    }
}

fn load_source_module(
    source: &str,
    file_name: &str,
    _path: &Path,
) -> Result<LoweredModule, ExitCode> {
    match lower_source_module(source, file_name) {
        Ok(module) => Ok(module),
        Err(diagnostics) => Err(render_source_diagnostics(file_name, source, &diagnostics)),
    }
}

fn load_source_program_for_run(source: &str, path: &Path) -> Result<ProgramArtifact, ExitCode> {
    let file_name = path.display().to_string();
    let build_context = ProgramBuildContext::empty();
    let program = match build_program_artifact_from_source(source, &file_name, &build_context) {
        Ok(program) => program,
        Err(error) => {
            eprintln!("Error: Failed to build program artifact: {}", error);
            return Err(ExitCode::from(1));
        }
    };

    let diagnostics = program.source_diagnostics();
    print_program_diagnostics(&program, &diagnostics);
    let failed = diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity() == Severity::Error);
    if failed {
        return Err(ExitCode::from(1));
    }

    Ok(program)
}

fn render_source_diagnostics(
    file_name: &str,
    source: &str,
    diagnostics: &[nx_diagnostics::Diagnostic],
) -> ExitCode {
    let mut sources = HashMap::new();
    sources.insert(file_name.to_string(), source.to_string());
    for diagnostic in diagnostics {
        for label in diagnostic.labels() {
            sources
                .entry(label.file.clone())
                .or_insert_with(|| source.to_string());
        }
    }
    let rendered = render_diagnostics_cli(diagnostics, &sources);
    eprint!("{}", rendered);
    ExitCode::from(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nx_api::LibraryRegistry;
    use nx_hir::{lower, SourceId};
    use nx_ir::NxIrImage;
    use nx_syntax::parse_file;
    use nx_value::NxValue;
    use std::fs;
    use std::path::Path;
    use tempfile::TempDir;

    fn create_temp_nx_file(content: &str) -> (TempDir, PathBuf) {
        let dir = TempDir::new().unwrap();
        let file_path = dir.path().join("test.nx");
        fs::write(&file_path, content).unwrap();
        (dir, file_path)
    }

    fn create_temp_library(files: &[(&str, &str)]) -> (TempDir, PathBuf) {
        let dir = TempDir::new().unwrap();
        let library_path = dir.path().join("library");
        fs::create_dir_all(&library_path).unwrap();

        for (relative_path, content) in files {
            let file_path = library_path.join(relative_path);
            if let Some(parent) = file_path.parent() {
                fs::create_dir_all(parent).unwrap();
            }
            fs::write(&file_path, content).unwrap();
        }

        (dir, library_path)
    }

    fn build_import_resolved_program(path: &Path) -> ProgramArtifact {
        let source = fs::read_to_string(path).expect("source file should load");
        let file_name = path.display().to_string();
        let module = lower_source_module(&source, &file_name).unwrap_or_else(|diagnostics| {
            panic!("Expected {file_name} to lower, got {:?}", diagnostics)
        });
        let registry = LibraryRegistry::new();

        for import in &module.imports {
            if import.library_path.contains("://") || import.library_path.starts_with("git+") {
                continue;
            }

            let Some(parent) = path.parent() else {
                continue;
            };
            let library_root = parent.join(&import.library_path);
            registry
                .load_library_from_directory(&library_root)
                .unwrap_or_else(|diagnostics| {
                    panic!(
                        "Expected {} to load, got {:?}",
                        library_root.display(),
                        diagnostics
                    )
                });
        }

        let build_context = registry.build_context();
        let artifact = build_program_artifact_from_source(&source, &file_name, &build_context)
            .expect("program artifact should build");
        assert!(
            !artifact
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.severity() == Severity::Error),
            "Expected import-resolved program to analyze without errors, got {:?}",
            artifact.diagnostics
        );
        artifact
    }

    #[test]
    fn cli_operations_are_finite_and_each_invocation_starts_fresh() {
        let limited = build_program_artifact_from_source(
            "let root(): int* = { for n in 0..1000000 { n } }",
            "main.nx",
            &ProgramBuildContext::empty(),
        )
        .unwrap();
        let error = execute_program(&limited, Environment::default()).unwrap_err();
        assert!(error.contains("nx-ir-resource-limit"), "{error}");
        assert!(error.to_lowercase().contains("operation"), "{error}");
        let small = build_program_artifact_from_source(
            "let root() = {42}",
            "main.nx",
            &ProgramBuildContext::empty(),
        )
        .unwrap();
        for _ in 0..2 {
            assert_eq!(
                format_output(
                    &small,
                    &execute_program(&small, Environment::default()).unwrap(),
                    OutputFormat::Nx
                )
                .unwrap(),
                "42"
            );
        }
        assert_eq!(RuntimeOptions::default().max_operations, None);
    }

    /// Spec: "The CLI takes root environment values", and review RF7.
    #[test]
    fn env_arguments_give_root_values_read_against_their_declared_types() {
        let artifact = build_program_artifact_from_source(
            "type ColorMode = light | dark\n\
             environment colorMode: ColorMode = light\n\
             environment version: string = \"0\"\n\
             environment scale: int = 1\n\
             let mode() = { if env.colorMode is { light => \"light\" dark => \"dark\" } }\n\
             let root() = { mode() + \" \" + env.version + \" \" + env.scale }",
            "main.nx",
            &ProgramBuildContext::empty(),
        )
        .unwrap();
        let run = |args: &[&str]| {
            let args =
                environment_args(&args.iter().map(|arg| arg.to_string()).collect::<Vec<_>>())?;
            let value = execute_program(&artifact, environment_from_args(&artifact, args))?;
            format_output(&artifact, &value, OutputFormat::Nx)
        };
        assert_eq!(
            run(&["colorMode=dark", "version=1.0", "scale=3"]).unwrap(),
            "dark 1.0 3"
        );
        let wrong = run(&["colorMode=dim"]).unwrap_err();
        assert!(wrong.contains("colorMode"), "{wrong}");
        let unknown = run(&["colourMode=dark"]).unwrap_err();
        assert!(unknown.contains("nx-ir-environment-name"), "{unknown}");
        assert!(run(&["colorMode"]).unwrap_err().contains("name=value"));
    }

    #[test]
    fn runtime_diagnostics_keep_debug_locations_and_have_a_source_free_fallback() {
        let artifact = build_program_artifact_from_source(
            "let root() = { 1 / 0 }",
            "main.nx",
            &ProgramBuildContext::empty(),
        )
        .unwrap();
        let error = execute_program(&artifact, Environment::default()).unwrap_err();
        assert!(
            error.contains("nx-ir-division-by-zero") && error.contains("main.nx:1:"),
            "{error}"
        );
        let image = emit_nx_ir(
            &artifact,
            &NxIrEmitOptions {
                debug: false,
                ..Default::default()
            },
        )
        .unwrap()
        .remove(0);
        let program = Program::prepare(image.bytes).unwrap();
        let error = program
            .evaluate_function("root", &[], &RuntimeOptions::default())
            .unwrap_err();
        assert!(error.diagnostics[0].source.is_none());
        let text = runtime_error_text(&artifact, error);
        assert!(text.contains("main.nx::root"), "{text}");
        assert!(!text.contains(":1:"), "{text}");
    }

    #[test]
    fn emission_and_unlocated_runtime_errors_keep_codes_and_entry_context() {
        for (source, code) in [
            ("let a(n:int32): int32 = { n + n } let root() = { a(2000000000) }", "nx-ir-boundary-type"),
            ("let down(n:int): int = { if n == 0 { 0 } else { down(n - 1) } } let root() = { down(120) }", "nx-ir-resource-limit"),
        ] {
            let artifact = build_program_artifact_from_source(source, "main.nx", &ProgramBuildContext::empty()).unwrap();
            let text = execute_program(&artifact, Environment::default()).unwrap_err();
            assert!(text.contains("error") && text.contains(code) && text.contains("main.nx"), "{text}");
            assert!(!text.contains("<unknown>") && !text.contains(" : "), "{text}");
        }
    }

    #[test]
    fn source_run_executes_conditional_properties() {
        let artifact = build_program_artifact_from_source(
            "<button if true { label=\"Save\" } else { label=\"No\" } />",
            "main.nx",
            &ProgramBuildContext::empty(),
        )
        .unwrap();
        assert!(execute_program(&artifact, Environment::default()).is_ok());
        let rejected = build_program_artifact_from_source(
            "type User = { age:int = 30 }\nlet root() = { User() }",
            "main.nx",
            &ProgramBuildContext::empty(),
        )
        .unwrap();
        let error = execute_program(&rejected, Environment::default()).unwrap_err();
        assert!(error.contains("record-construction-requires-element"));
    }

    #[test]
    fn test_run_simple_element() {
        let (_dir, path) = create_temp_nx_file("<div class=\"test\" />");

        // Parse and run
        let parse_result = parse_file(&path).unwrap();
        assert!(parse_result.is_ok());

        let tree = parse_result.tree.unwrap();
        let _module = lower(tree.root(), SourceId::new(0));

        let source = fs::read_to_string(&path).unwrap();
        let program = load_source_program_for_run(&source, &path).unwrap();
        let result = execute_program(&program, Environment::default());

        assert!(result.is_ok());
    }

    #[test]
    fn test_run_namespace_imported_function() {
        let dir = TempDir::new().expect("temp dir");
        let app_dir = dir.path().join("app");
        let math_dir = dir.path().join("math");
        fs::create_dir_all(&app_dir).expect("app dir");
        fs::create_dir_all(&math_dir).expect("math dir");

        fs::write(
            math_dir.join("add.nx"),
            r#"export let addOne(n:int) = { n + 1 }"#,
        )
        .expect("math library");
        fs::write(
            app_dir.join("main.nx"),
            r#"import "../math" as Math
let root() = { Math.addOne(41) }"#,
        )
        .expect("root file");

        let program = build_import_resolved_program(&app_dir.join("main.nx"));
        let result = execute_program(&program, Environment::default());
        let result = result.expect("qualified imported function should execute");

        assert_eq!(
            format_output(&program, &result, OutputFormat::Nx).unwrap(),
            "42"
        );
    }

    #[test]
    fn test_run_qualified_selective_imported_function() {
        let dir = TempDir::new().expect("temp dir");
        let app_dir = dir.path().join("app");
        let ui_dir = dir.path().join("ui");
        fs::create_dir_all(&app_dir).expect("app dir");
        fs::create_dir_all(&ui_dir).expect("ui dir");

        fs::write(
            ui_dir.join("theme.nx"),
            r#"export let title() = { "Hello" }"#,
        )
        .expect("ui library");
        fs::write(
            app_dir.join("main.nx"),
            r#"import { title as Ui.title } from "../ui"
let root() = { Ui.title() }"#,
        )
        .expect("root file");

        let program = build_import_resolved_program(&app_dir.join("main.nx"));
        let result = execute_program(&program, Environment::default());
        let result = result.expect("qualified imported function should execute");

        assert_eq!(
            format_output(&program, &result, OutputFormat::Nx).unwrap(),
            "Hello"
        );
    }

    #[test]
    fn test_run_no_root() {
        // A file with only a function definition, no top-level element
        let (_dir, path) =
            create_temp_nx_file("let <Button text:string /> = <button>{text}</button>");

        let parse_result = parse_file(&path).unwrap();
        assert!(parse_result.is_ok());

        let tree = parse_result.tree.unwrap();
        let module = lower(tree.root(), SourceId::new(0));

        // Should have Button function but no root
        let has_root = module
            .items()
            .iter()
            .any(|item| matches!(item, Item::Function(f) if f.name.as_str() == "root"));

        assert!(!has_root);
    }

    #[test]
    fn test_run_explicit_root_with_int() {
        let (_dir, path) = create_temp_nx_file("let root() = { 42 }");

        let parse_result = parse_file(&path).unwrap();
        assert!(parse_result.is_ok());

        let tree = parse_result.tree.unwrap();
        let _module = lower(tree.root(), SourceId::new(0));

        let source = fs::read_to_string(&path).unwrap();
        let program = load_source_program_for_run(&source, &path).unwrap();
        let result = execute_program(&program, Environment::default());

        assert!(result.is_ok());
        let value = result.unwrap();
        assert_eq!(
            format_output(&program, &value, OutputFormat::Nx).unwrap(),
            "42"
        );
    }

    #[test]
    fn test_run_explicit_root_with_string() {
        let (_dir, path) = create_temp_nx_file("let root() = { \"Hello, World!\" }");

        let parse_result = parse_file(&path).unwrap();
        assert!(parse_result.is_ok());

        let tree = parse_result.tree.unwrap();
        let _module = lower(tree.root(), SourceId::new(0));

        let source = fs::read_to_string(&path).unwrap();
        let program = load_source_program_for_run(&source, &path).unwrap();
        let result = execute_program(&program, Environment::default());

        assert!(result.is_ok());
        let value = result.unwrap();
        assert_eq!(
            format_output(&program, &value, OutputFormat::Nx).unwrap(),
            "Hello, World!"
        );
    }

    #[test]
    fn test_run_explicit_root_with_arithmetic() {
        let (_dir, path) = create_temp_nx_file("let root() = { 2 + 3 * 4 }");

        let parse_result = parse_file(&path).unwrap();
        assert!(parse_result.is_ok());

        let tree = parse_result.tree.unwrap();
        let _module = lower(tree.root(), SourceId::new(0));

        let source = fs::read_to_string(&path).unwrap();
        let program = load_source_program_for_run(&source, &path).unwrap();
        let result = execute_program(&program, Environment::default());

        assert!(result.is_ok());
        let value = result.unwrap();
        assert_eq!(
            format_output(&program, &value, OutputFormat::Nx).unwrap(),
            "14"
        );
    }

    #[test]
    fn test_run_record_literal() {
        let source = r#"
            type User = {
              name: string
              age: int = 30
            }

            let root() = { <User name="Alice" /> }
        "#;
        let (_dir, path) = create_temp_nx_file(source);

        let parse_result = parse_file(&path).unwrap();
        assert!(parse_result.is_ok());

        let tree = parse_result.tree.unwrap();
        let _module = lower(tree.root(), SourceId::new(0));

        let source = fs::read_to_string(&path).unwrap();
        let program = load_source_program_for_run(&source, &path).unwrap();
        let result = execute_program(&program, Environment::default());

        assert!(result.is_ok());
        let output = format_output(&program, &result.unwrap(), OutputFormat::Nx).unwrap();
        assert!(output.contains("name=\"Alice\""));
        // Numbers are emitted unquoted so the output reads back at an int-typed site.
        assert!(output.contains("age=30"));
    }

    #[test]
    fn test_run_boolean_result() {
        let (_dir, path) = create_temp_nx_file("let root() = { true }");

        let parse_result = parse_file(&path).unwrap();
        assert!(parse_result.is_ok());

        let tree = parse_result.tree.unwrap();
        let _module = lower(tree.root(), SourceId::new(0));

        let source = fs::read_to_string(&path).unwrap();
        let program = load_source_program_for_run(&source, &path).unwrap();
        let result = execute_program(&program, Environment::default());

        assert!(result.is_ok());
        let value = result.unwrap();
        assert_eq!(
            format_output(&program, &value, OutputFormat::Nx).unwrap(),
            "true"
        );
    }

    #[test]
    fn test_run_empty_result() {
        let (_dir, path) = create_temp_nx_file("let root(): object* = {}");

        let parse_result = parse_file(&path).unwrap();
        assert!(parse_result.is_ok());

        let tree = parse_result.tree.unwrap();
        let _module = lower(tree.root(), SourceId::new(0));

        let source = fs::read_to_string(&path).unwrap();
        let program = load_source_program_for_run(&source, &path).unwrap();
        let result = execute_program(&program, Environment::default());

        assert!(result.is_ok());
        let value = result.unwrap();
        assert_eq!(
            format_output(&program, &value, OutputFormat::Nx).unwrap(),
            "{}"
        );
    }

    // ===== CLI Integration Tests =====
    // These tests run the actual CLI binary and verify exit codes and output

    /// Helper to run the CLI binary with arguments and capture output
    fn run_cli(args: &[&str]) -> std::process::Output {
        use std::process::Command;
        use std::sync::Once;

        static BUILD: Once = Once::new();

        BUILD.call_once(|| {
            let status = Command::new("cargo")
                .args(["build", "-p", "nx-cli", "--bin", "nxlang"])
                .status()
                .expect("Failed to build nxlang binary");

            assert!(status.success(), "Failed to build nxlang binary");
        });

        // Build the path to the test binary
        // In tests, CARGO_MANIFEST_DIR points to the crate's directory
        let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let target_dir = manifest_dir
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("target")
            .join("debug")
            .join("nxlang");

        Command::new(&target_dir)
            .args(args)
            .output()
            .expect("Failed to execute CLI - ensure 'cargo build' was run first")
    }

    #[test]
    fn test_cli_run_success() {
        let (_dir, path) = create_temp_nx_file("let root() = { 42 }");

        let output = run_cli(&["run", path.to_str().unwrap()]);

        assert!(output.status.success(), "CLI should exit with success");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(stdout.trim(), "42");
    }

    #[test]
    fn test_cli_run_string_output() {
        let (_dir, path) = create_temp_nx_file("let root() = { \"Hello, World!\" }");

        let output = run_cli(&["run", path.to_str().unwrap()]);

        assert!(output.status.success());
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(stdout.trim(), "Hello, World!");
    }

    #[test]
    fn test_cli_run_json_string_output() {
        let (_dir, path) = create_temp_nx_file("let root() = { \"Hello, World!\" }");

        let output = run_cli(&["run", path.to_str().unwrap(), "--format", "json"]);

        assert!(output.status.success());
        let stdout = String::from_utf8_lossy(&output.stdout);
        let value = NxValue::from_json_str(stdout.trim()).unwrap();
        assert_eq!(value, NxValue::String("Hello, World!".to_string()));
    }

    /// An empty result whose type is a standalone `T?` prints as `null`; an empty `T*` stays `[]`.
    #[test]
    fn test_cli_run_json_empty_optional_result_is_null() {
        for (source, expected) in [
            ("let root(): string? = { if false { \"a\" } }", "null"),
            ("let root() = { if false { 1 } }", "null"),
            ("let root(): int* = { if false { 1 } }", "[]"),
        ] {
            let (_dir, path) = create_temp_nx_file(source);
            let output = run_cli(&["run", path.to_str().unwrap(), "--format", "json"]);
            assert!(output.status.success(), "{source}");
            assert_eq!(
                String::from_utf8_lossy(&output.stdout).trim(),
                expected,
                "{source}"
            );
        }
    }

    #[test]
    fn test_cli_run_json_typed_record_output() {
        let source = r#"
            type User = {
              name: string
              age: int = 30
            }

            let root() = { <User name="Bob" /> }
        "#;
        let (_dir, path) = create_temp_nx_file(source);

        let output = run_cli(&["run", path.to_str().unwrap(), "--format", "json"]);

        assert!(output.status.success());
        let stdout = String::from_utf8_lossy(&output.stdout);
        let value = NxValue::from_json_str(stdout.trim()).unwrap();

        let NxValue::Record {
            type_name,
            properties,
        } = value
        else {
            panic!("Expected JSON record. Got: {:?}", value);
        };

        assert_eq!(type_name.as_deref(), Some("User"));
        assert_eq!(
            properties.get("name"),
            Some(&NxValue::String("Bob".to_string()))
        );
        assert_eq!(properties.get("age"), Some(&NxValue::Int(30)));
    }

    #[test]
    fn test_cli_run_json_output_to_file() {
        let (dir, file_path) = create_temp_nx_file("let root() = { 42 }");
        let output_path = dir.path().join("out.json");

        let output = run_cli(&[
            "run",
            file_path.to_str().unwrap(),
            "--format",
            "json",
            "--output",
            output_path.to_str().unwrap(),
        ]);

        assert!(output.status.success());
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(stdout.trim(), "");

        let written = fs::read_to_string(&output_path).unwrap();
        let value = NxValue::from_json_str(written.trim()).unwrap();
        assert_eq!(value, NxValue::Int(42));
    }

    #[test]
    fn test_cli_run_file_not_found() {
        let output = run_cli(&["run", "/nonexistent/path/to/file.nx"]);

        assert!(!output.status.success(), "CLI should fail for missing file");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("File not found"));
    }

    #[test]
    fn test_cli_run_no_root_error() {
        let (_dir, path) =
            create_temp_nx_file("let <Button text:string /> = <button>{text}</button>");

        let output = run_cli(&["run", path.to_str().unwrap()]);

        assert!(!output.status.success(), "CLI should fail when no root");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("No root element found"));
        assert!(stderr.contains("Hint:"));
    }

    #[test]
    fn test_cli_typegen_file_infers_single_file_generation() {
        let source = r#"
            type Hidden = string
            export type Theme = string
            export action SearchRequested = { query:string }
        "#;
        let (_dir, path) = create_temp_nx_file(source);

        let output = run_cli(&[
            "typegen",
            path.to_str().unwrap(),
            "--language",
            "typescript",
        ]);

        assert!(
            output.status.success(),
            "CLI should generate for .nx file input"
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("export type Theme = string;"));
        assert!(stdout
            .contains("export interface SearchRequested extends NxRecord<\"SearchRequested\">"));
        assert!(!stdout.contains("Hidden"));
    }

    #[test]
    fn test_cli_generate_command_is_removed() {
        let (_dir, path) = create_temp_nx_file("export type Theme = string");

        let output = run_cli(&[
            "generate",
            path.to_str().unwrap(),
            "--language",
            "typescript",
        ]);

        assert!(
            !output.status.success(),
            "old generate command should not be accepted"
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("unrecognized subcommand"));
    }

    #[test]
    fn test_cli_types_command_is_removed() {
        let (_dir, path) = create_temp_nx_file("export type Theme = string");

        let output = run_cli(&["types", path.to_str().unwrap(), "--language", "typescript"]);

        assert!(
            !output.status.success(),
            "old types command should not be accepted"
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("unrecognized subcommand"));
    }

    #[test]
    fn test_cli_codegen_file_writes_executable_javascript_output() {
        let (dir, path) = create_temp_nx_file("let root() = { 1 + 2 }");
        let output_path = dir.path().join("codegen-js");

        let output = run_cli(&[
            "codegen",
            path.to_str().unwrap(),
            "--target",
            "javascript",
            "--output",
            output_path.to_str().unwrap(),
        ]);

        assert!(
            output.status.success(),
            "CLI should write executable JavaScript output: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let module = fs::read_to_string(output_path.join("m0_test.js")).unwrap();
        let runtime = fs::read_to_string(output_path.join("nx-runtime.js")).unwrap();
        let index = fs::read_to_string(output_path.join("index.js")).unwrap();

        assert!(module.contains("export function root()"));
        assert!(module.contains("return (1 + 2);"));
        assert!(runtime.contains("export function nxElement"));
        assert!(runtime.contains("export function nxRecordSchema"));
        assert!(index.contains("export { root } from \"./m0_test.js\";"));
    }

    #[test]
    fn test_cli_codegen_js_program_module_writes_single_host_neutral_javascript_module() {
        let (dir, path) = create_temp_nx_file(r#"let root() = { <div class="test" /> }"#);
        let output_path = dir.path().join("codegen-program-module-js");

        let output = run_cli(&[
            "codegen",
            path.to_str().unwrap(),
            "--target",
            "javascript",
            "--format",
            "program-module",
            "--output",
            output_path.to_str().unwrap(),
        ]);

        assert!(
            output.status.success(),
            "CLI should write program-module JavaScript output: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let module = fs::read_to_string(output_path.join("program.js")).unwrap();

        assert!(module.contains("import { nxElement } from \"nx:runtime\";"));
        assert!(module.contains("export function root()"));
        assert!(module.contains("export const nxProgramModuleManifest"));
        assert!(!output_path.join("nx-runtime.js").exists());
        assert!(!output_path.join("index.js").exists());
        assert!(!output_path.join("m0_test.js").exists());
    }

    #[test]
    fn test_cli_codegen_js_program_module_rejects_typescript_target() {
        let (dir, path) = create_temp_nx_file("let root() = { 1 + 2 }");
        let output_path = dir.path().join("codegen-program-module-ts");

        let output = run_cli(&[
            "codegen",
            path.to_str().unwrap(),
            "--target",
            "typescript",
            "--format",
            "program-module",
            "--output",
            output_path.to_str().unwrap(),
        ]);

        assert!(!output.status.success());
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("Program-module codegen is only supported with --target javascript")
        );
    }

    #[test]
    fn test_cli_codegen_source_file_writes_single_nx_ir_artifact() {
        let (dir, path) = create_temp_nx_file("let root() = { 1 + 2 }");
        let output_path = dir.path().join("codegen-nx-ir");

        let output = run_cli(&[
            "codegen",
            path.to_str().unwrap(),
            "--target",
            "nx-ir",
            "--output",
            output_path.to_str().unwrap(),
        ]);

        assert!(
            output.status.success(),
            "CLI should write NX IR output: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let ir_path = output_path.join("test.nxir");
        let bytes = fs::read(&ir_path).unwrap();
        let image = NxIrImage::open(&bytes).unwrap();

        assert_eq!(&bytes[..4], b"NXIR");
        assert_eq!(image.schema_version(), 6);
        let root = image.function_entrypoints().get(0).unwrap();
        assert_eq!(image.declaration_name(root), Some("root"));
        // The CLI's files carry debug data.
        assert!(image.source().unwrap().contains("1 + 2"));
        assert!(!output_path.join("nx-runtime.js").exists());
        assert!(!output_path.join("index.js").exists());
        assert!(!output_path.join("m0_test.js").exists());
    }

    #[test]
    fn test_cli_codegen_workspace_nx_ir_uses_selected_entry() {
        let (dir, workspace_path) = create_temp_library(&[
            ("main.nx", "let root() = { 1 }"),
            ("other.nx", "let root() = { 2 }"),
        ]);
        let output_path = dir.path().join("codegen-workspace-nx-ir");

        let output = run_cli(&[
            "codegen",
            workspace_path.to_str().unwrap(),
            "--target",
            "nx-ir",
            "--entry",
            "other.nx",
            "--output",
            output_path.to_str().unwrap(),
        ]);

        assert!(
            output.status.success(),
            "CLI should write workspace NX IR output: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let bytes = fs::read(output_path.join("other.nxir")).unwrap();
        let image = NxIrImage::open(&bytes).unwrap();

        assert_eq!(image.modules().next().unwrap().identity, "other.nx");
        assert_eq!(image.source(), Some("let root() = { 2 }"));
        // The entry references nothing, so only the entry's artifact is its program; the other
        // module is still part of the workspace and gets its own file.
        assert!(output_path.join("main.nxir").exists());
    }

    /// The prelude is written like any module and read back like any module: its identity is a
    /// legal path on every platform, and `ir explain` renders the image the compiler wrote.
    #[test]
    fn test_cli_codegen_nx_ir_writes_and_re_reads_the_prelude_image() {
        let (dir, workspace_path) =
            create_temp_library(&[("app/main.nx", "let root() = { for i in 0..3 { i } }")]);
        let output_path = dir.path().join("codegen-prelude");

        let output = run_cli(&[
            "codegen",
            workspace_path.to_str().unwrap(),
            "--target",
            "nx-ir",
            "--entry",
            "app/main.nx",
            "--output",
            output_path.to_str().unwrap(),
        ]);
        assert!(
            output.status.success(),
            "CLI should write NX IR output: {}",
            String::from_utf8_lossy(&output.stderr)
        );

        let prelude_path = output_path.join("@nx").join("prelude.nxir");
        assert!(
            prelude_path.exists(),
            "the prelude's image is written beside a program that needs it"
        );
        let bytes = fs::read(&prelude_path).unwrap();
        let image = NxIrImage::open(&bytes).unwrap();
        assert_eq!(
            image.modules().next().unwrap().identity,
            nx_hir::PRELUDE_MODULE_IDENTITY
        );

        let explained = run_cli(&["ir", "explain", prelude_path.to_str().unwrap()]);
        assert!(
            explained.status.success(),
            "ir explain should re-read the prelude image: {}",
            String::from_utf8_lossy(&explained.stderr)
        );
        let text = String::from_utf8_lossy(&explained.stdout);
        assert!(
            text.contains(nx_hir::PRELUDE_MODULE_IDENTITY) && text.contains("record Range"),
            "{text}"
        );
    }

    #[test]
    fn test_cli_codegen_workspace_nx_ir_writes_one_artifact_per_module() {
        let (dir, workspace_path) = create_temp_library(&[
            (
                "app/main.nx",
                "import { answer } from \"../shared/value.nx\"\nlet root() = { answer() }",
            ),
            ("shared/value.nx", "export let answer() = { 42 }"),
        ]);
        let output_path = dir.path().join("codegen-workspace-modules");

        let output = run_cli(&[
            "codegen",
            workspace_path.to_str().unwrap(),
            "--target",
            "nx-ir",
            "--entry",
            "app/main.nx",
            "--output",
            output_path.to_str().unwrap(),
        ]);

        assert!(
            output.status.success(),
            "CLI should write workspace NX IR output: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let entry_bytes = fs::read(output_path.join("app/main.nxir")).unwrap();
        let referenced_bytes = fs::read(output_path.join("shared/value.nxir")).unwrap();
        let entry = NxIrImage::open(&entry_bytes)
            .unwrap()
            .modules()
            .collect::<Vec<_>>();
        let referenced = NxIrImage::open(&referenced_bytes)
            .unwrap()
            .modules()
            .collect::<Vec<_>>();

        assert_eq!(entry[0].identity, "app/main.nx");
        assert_eq!(entry[1].identity, "shared/value.nx");
        assert_eq!(entry[1].fingerprint, referenced[0].fingerprint);
        assert_eq!(referenced.len(), 1);
    }

    #[test]
    fn test_cli_ir_explain_renders_an_artifact_without_indices() {
        let (dir, workspace_path) = create_temp_library(&[
            (
                "drawnui.nx",
                "export external component <SkiaLabel Text:string FontSize:int = 14 />",
            ),
            (
                "input.nx",
                "import \"./drawnui.nx\"\nlet root() = <SkiaLabel Text=\"hi\" />",
            ),
        ]);
        let output_path = dir.path().join("explain");
        let generated = run_cli(&[
            "codegen",
            workspace_path.to_str().unwrap(),
            "--target",
            "nx-ir",
            "--entry",
            "input.nx",
            "--output",
            output_path.to_str().unwrap(),
        ]);
        assert!(
            generated.status.success(),
            "{}",
            String::from_utf8_lossy(&generated.stderr)
        );

        let artifact = output_path.join("input.nxir");
        let output = run_cli(&["ir", "explain", artifact.to_str().unwrap()]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(text.contains("function root() @2:1-2:37 ="), "{text}");
        assert!(
            text.contains("<drawnui.nx:SkiaLabel Text=\"hi\" />"),
            "{text}"
        );
        assert!(text.contains("links drawnui.nx version \"\""), "{text}");
        for marker in [
            "strings[",
            "types[",
            "nodes[",
            "declarations[",
            "constants[",
        ] {
            assert!(!text.contains(marker), "{text}");
        }

        assert!(text.contains("templates\n  template @"), "{text}");

        // `--stats` prints the template statistics in place of the explanation.
        let stats = run_cli(&["ir", "explain", "--stats", artifact.to_str().unwrap()]);
        assert!(
            stats.status.success(),
            "{}",
            String::from_utf8_lossy(&stats.stderr)
        );
        let stats = String::from_utf8_lossy(&stats.stdout);
        assert!(
            stats.starts_with("module input.nx\ntemplates 1\n"),
            "{stats}"
        );
        assert!(stats.contains("static entries 1\n"), "{stats}");
        assert!(!stats.contains("function root()"), "{stats}");

        let mut image = fs::read(&artifact).unwrap();
        image[4..8].copy_from_slice(&3u32.to_le_bytes());
        let old_artifact = dir.path().join("old.nxir");
        fs::write(&old_artifact, &image).unwrap();
        let refused = run_cli(&["ir", "explain", old_artifact.to_str().unwrap()]);
        assert!(!refused.status.success());
        let stderr = String::from_utf8_lossy(&refused.stderr);
        assert!(stderr.contains("schema version 3"), "{stderr}");
        assert!(stderr.contains("schema version 6"), "{stderr}");

        // A truncated file and a file that is not an image are diagnostics, not panics.
        let image = fs::read(&artifact).unwrap();
        let truncated = dir.path().join("truncated.nxir");
        fs::write(&truncated, &image[..image.len() / 2]).unwrap();
        let refused = run_cli(&["ir", "explain", truncated.to_str().unwrap()]);
        assert!(!refused.status.success());
        let stderr = String::from_utf8_lossy(&refused.stderr);
        assert!(stderr.contains("malformed"), "{stderr}");
        assert!(!stderr.contains("panicked"), "{stderr}");

        let not_an_image = dir.path().join("old.nxir.json");
        fs::write(&not_an_image, "{\"format\":\"nx-ir-json\"}").unwrap();
        let refused = run_cli(&["ir", "explain", not_an_image.to_str().unwrap()]);
        assert!(!refused.status.success());
        let stderr = String::from_utf8_lossy(&refused.stderr);
        assert!(stderr.contains("not an NX IR image"), "{stderr}");
    }

    #[test]
    fn test_cli_codegen_nx_ir_static_diagnostics_prevent_output() {
        let (dir, path) = create_temp_nx_file("let root(): int = { \"oops\" }");
        let output_path = dir.path().join("codegen-invalid-nx-ir");

        let output = run_cli(&[
            "codegen",
            path.to_str().unwrap(),
            "--target",
            "nx-ir",
            "--output",
            output_path.to_str().unwrap(),
        ]);

        assert!(!output.status.success());
        assert!(!output_path.join("test.nxir").exists());
    }

    /// A component whose inherited prop goes nowhere, which is a warning, and what uses it.
    const UNUSED_PROP: &str = "abstract component <Base key?: string />
component <Tag extends Base label: string /> = { <p>{label}</p> }
";

    fn codegen_nx_ir(source: &Path, output: &Path) -> (bool, String) {
        let output = run_cli(&[
            "codegen",
            source.to_str().unwrap(),
            "--target",
            "nx-ir",
            "--output",
            output.to_str().unwrap(),
        ]);
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        (output.status.success(), stderr)
    }

    #[test]
    fn test_cli_shows_a_warning_and_succeeds() {
        let (dir, path) = create_temp_nx_file(&format!("{UNUSED_PROP}let root() = {{ 42 }}"));
        let shown = "test.nx:2:24: 'Tag' accepts `key` from 'Base'";
        let check = |succeeded: bool, stderr: &str| {
            assert!(succeeded, "{stderr}");
            assert!(stderr.starts_with("warning "), "{stderr}");
            assert_eq!(stderr.matches(shown).count(), 1, "{stderr}");
            assert!(!stderr.contains("error"), "{stderr}");
        };

        let run = run_cli(&["run", path.to_str().unwrap()]);
        check(run.status.success(), &String::from_utf8_lossy(&run.stderr));
        assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "42");

        let output = TempDir::new().unwrap();
        let (succeeded, stderr) = codegen_nx_ir(&path, &output.path().join("file"));
        check(succeeded, &stderr);
        assert!(output.path().join("file").join("test.nxir").is_file());
        let (succeeded, stderr) = codegen_nx_ir(dir.path(), &output.path().join("workspace"));
        check(succeeded, &stderr);
        assert!(output.path().join("workspace").join("test.nxir").is_file());
    }

    #[test]
    fn test_cli_shows_a_warning_beside_an_error() {
        let source = format!("{UNUSED_PROP}let root(): int = {{ \"oops\" }}");
        let (dir, path) = create_temp_nx_file(&source);
        let output = TempDir::new().unwrap();
        for input in [path.as_path(), dir.path()] {
            let (succeeded, stderr) = codegen_nx_ir(input, output.path());
            assert!(!succeeded, "{stderr}");
            let headers = stderr
                .lines()
                .filter(|line| line.contains("test.nx:"))
                .map(|line| line.split(' ').next().unwrap_or_default())
                .collect::<Vec<_>>();
            assert_eq!(headers, ["warning", "error"], "{stderr}");
        }
        assert!(!output.path().join("test.nxir").exists());
    }

    #[test]
    fn test_cli_codegen_nx_ir_rejects_output_format_override() {
        let (dir, path) = create_temp_nx_file("let root() = { 1 + 2 }");
        let output_path = dir.path().join("codegen-nx-ir-format");

        let output = run_cli(&[
            "codegen",
            path.to_str().unwrap(),
            "--target",
            "nx-ir",
            "--format",
            "program-module",
            "--output",
            output_path.to_str().unwrap(),
        ]);

        assert!(!output.status.success());
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("NX IR codegen does not use --format"));
        assert!(!output_path.join("test.nxir").exists());
    }

    #[test]
    fn test_cli_codegen_nx_ir_is_not_source_output_format() {
        let (dir, path) = create_temp_nx_file("let root() = { 1 + 2 }");
        let output_path = dir.path().join("codegen-old-nx-ir-format");

        let output = run_cli(&[
            "codegen",
            path.to_str().unwrap(),
            "--target",
            "javascript",
            "--format",
            "nx-ir",
            "--output",
            output_path.to_str().unwrap(),
        ]);

        assert!(!output.status.success());
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("invalid value 'nx-ir'"));
        assert!(!output_path.join("test.nxir").exists());
    }

    #[test]
    fn test_cli_codegen_workspace_uses_entry_and_resolved_imports() {
        let (dir, workspace_path) = create_temp_library(&[
            (
                "main.nx",
                r#"import { answer } from "./value.nx"
let root(): int = { answer }"#,
            ),
            ("value.nx", "export let answer: int = 42"),
        ]);
        let output_path = dir.path().join("codegen-workspace-js");

        let output = run_cli(&[
            "codegen",
            workspace_path.to_str().unwrap(),
            "--target",
            "javascript",
            "--entry",
            "main.nx",
            "--output",
            output_path.to_str().unwrap(),
        ]);

        assert!(
            output.status.success(),
            "CLI should write workspace executable output: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let module = fs::read_to_string(output_path.join("m0_main.js")).unwrap();

        assert!(module.contains("import { answer as m1_answer } from \"./m1_value.js\";"));
        assert!(module.contains("return m1_answer;"));
    }

    #[test]
    fn test_cli_codegen_file_writes_component_capable_javascript_output() {
        let (dir, path) = create_temp_nx_file(
            r#"
external component <TextInput value:string />
component <SearchBox placeholder:string = "Find docs" /> = {
  state { query:string = { placeholder } }
  <TextInput value={query} />
}
let root() = { <SearchBox /> }
"#,
        );
        let output_path = dir.path().join("codegen-component-js");

        let output = run_cli(&[
            "codegen",
            path.to_str().unwrap(),
            "--target",
            "javascript",
            "--output",
            output_path.to_str().unwrap(),
        ]);

        assert!(
            output.status.success(),
            "CLI should write component-capable JavaScript output: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let module = fs::read_to_string(output_path.join("m0_test.js")).unwrap();
        let index = fs::read_to_string(output_path.join("index.js")).unwrap();

        assert!(module.contains("export function SearchBox("));
        assert!(module
            .contains("return { $type: \"SearchBox\", placeholder: resolvedProps.placeholder };"));
        assert!(module.contains("export function initialSearchBoxState("));
        assert!(module.contains("export function renderSearchBox("));
        assert!(module.contains("export const SearchBoxSchema"));
        assert!(!module.contains("export class SearchBox"));
        assert!(!module.contains("static initialize("));
        assert!(index.contains(
            "export { SearchBox, SearchBoxSchema, initialSearchBoxState, renderSearchBox } from \"./m0_test.js\";"
        ));
    }

    #[test]
    fn test_cli_codegen_workspace_writes_component_capable_typescript_output() {
        let (dir, workspace_path) = create_temp_library(&[
            (
                "main.nx",
                r#"import { Question } from "./ui.nx"
external component <ShortTextQuestion extends Question placeholder?:string />
let root() = { <ShortTextQuestion /> }"#,
            ),
            (
                "ui.nx",
                r#"export abstract external component <Question label:string = "Untitled" />"#,
            ),
        ]);
        let output_path = dir.path().join("codegen-component-ts");

        let output = run_cli(&[
            "codegen",
            workspace_path.to_str().unwrap(),
            "--target",
            "typescript",
            "--entry",
            "main.nx",
            "--output",
            output_path.to_str().unwrap(),
        ]);

        assert!(
            output.status.success(),
            "CLI should write component-capable TypeScript output: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let module = fs::read_to_string(output_path.join("m0_main.ts")).unwrap();
        let index = fs::read_to_string(output_path.join("index.ts")).unwrap();

        assert!(!module.contains("Question as m1_Question"));
        assert!(module.contains("export type ShortTextQuestionProps"));
        assert!(module.contains("export type ShortTextQuestionElement"));
        assert!(module.contains("export function ShortTextQuestion("));
        assert!(module.contains("export const ShortTextQuestionSchema"));
        assert!(!module.contains("export class ShortTextQuestion"));
        assert!(index.contains(
            "export { ShortTextQuestion, ShortTextQuestionSchema } from \"./m0_main.js\";"
        ));
    }

    #[test]
    fn test_cli_typegen_file_emits_external_component_state_contract() {
        let source = r#"
            export external component <SearchBox /> = {
              state { query:string }
            }
        "#;
        let (_dir, path) = create_temp_nx_file(source);

        let output = run_cli(&[
            "typegen",
            path.to_str().unwrap(),
            "--language",
            "typescript",
        ]);

        assert!(
            output.status.success(),
            "CLI should generate external component state contract for .nx file input"
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("export interface SearchBox_state"));
        assert!(stdout.contains("query: string;"));
        let state_block = stdout
            .split("export interface SearchBox_state")
            .nth(1)
            .and_then(|tail| tail.split("}").next())
            .expect("SearchBox_state block");
        assert!(!state_block.contains("$type"));
    }

    #[test]
    fn test_cli_typegen_file_warns_and_skips_conflicting_external_component_state_contract() {
        let source = r#"
            export type SearchBox_state = string
            export external component <SearchBox /> = {
              state { query:string }
            }
        "#;
        let (_dir, path) = create_temp_nx_file(source);

        let output = run_cli(&[
            "typegen",
            path.to_str().unwrap(),
            "--language",
            "typescript",
        ]);

        assert!(
            output.status.success(),
            "CLI should succeed when generated external component state conflicts with an explicit export"
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);

        assert!(stdout.contains("export type SearchBox_state = string;"));
        assert!(!stdout.contains("export interface SearchBox_state {"));
        assert!(stderr.contains("Warning:"));
        assert!(stderr.contains("SearchBox_state"));
    }

    #[test]
    fn test_cli_typegen_file_maps_typescript_occurrences() {
        let source = r#"
            export type MaybeName = string?
            export type Names = string+
            export type Tags = string*
            export type Payload = {
              names:string+
              tags?:string+
              nick?:string
            }
        "#;
        let (_dir, path) = create_temp_nx_file(source);

        let output = run_cli(&[
            "typegen",
            path.to_str().unwrap(),
            "--language",
            "typescript",
        ]);

        assert!(
            output.status.success(),
            "CLI should map TypeScript occurrences for .nx file input"
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("export type MaybeName = string | null;"));
        assert!(stdout.contains("export type Names = string[];"));
        assert!(stdout.contains("export type Tags = string[];"));
        assert!(stdout.contains("names: string[];"));
        assert!(stdout.contains("tags?: string[];"));
        assert!(stdout.contains("nick?: string;"));
    }

    #[test]
    fn test_cli_typegen_file_maps_csharp_occurrences() {
        let source = r#"
            export type Payload = {
              names:string+
              tags?:string+
              nick?:string
            }
        "#;
        let (_dir, path) = create_temp_nx_file(source);

        let output = run_cli(&[
            "typegen",
            path.to_str().unwrap(),
            "--language",
            "csharp",
            "--csharp-namespace",
            "MyApp.Models",
        ]);

        assert!(
            output.status.success(),
            "CLI should map C# occurrences for .nx file input"
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("public string[] Names { get; set; } = default!;"));
        assert!(stdout.contains("public string[]? Tags { get; set; }"));
        assert!(stdout.contains("public string? Nick { get; set; }"));
    }

    #[test]
    fn test_cli_typegen_file_warns_for_csharp_abstract_root_without_concrete_descendants() {
        let source = r#"
            export abstract type Question = { label:string }
        "#;
        let (_dir, path) = create_temp_nx_file(source);

        let output = run_cli(&[
            "typegen",
            path.to_str().unwrap(),
            "--language",
            "csharp",
            "--csharp-namespace",
            "MyApp.Models",
        ]);

        assert!(
            output.status.success(),
            "CLI should still generate C# output for abstract roots without concrete descendants"
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);

        assert!(stdout.contains("public abstract class Question"));
        assert!(!stdout.contains("[JsonPolymorphic("));
        assert!(!stdout.contains("[JsonDerivedType("));
        assert!(stdout.contains(
            "// No polymorphism metadata (JSON or MessagePack) was generated because this abstract type had"
        ));
        assert!(stdout.contains("// no concrete exported descendants at code-generation time."));
        assert!(stderr.contains("Warning:"));
        assert!(stderr.contains("Question"));
        assert!(stderr.contains("no concrete exported descendants"));
    }

    #[test]
    fn test_cli_typegen_rejects_non_nx_files() {
        let dir = TempDir::new().unwrap();
        let file_path = dir.path().join("README.md");
        fs::write(&file_path, "# Not NX").unwrap();

        let output = run_cli(&[
            "typegen",
            file_path.to_str().unwrap(),
            "--language",
            "typescript",
        ]);

        assert!(!output.status.success(), "CLI should reject non-NX files");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("Unsupported input"));
        assert!(stderr.contains(".nx file or a directory"));
    }

    #[test]
    fn test_cli_typegen_library_requires_output_directory() {
        let (_dir, library_path) =
            create_temp_library(&[("theme.nx", "export type ThemeMode = light | dark")]);

        let output = run_cli(&[
            "typegen",
            library_path.to_str().unwrap(),
            "--language",
            "typescript",
        ]);

        assert!(
            !output.status.success(),
            "CLI should require --output for library generation"
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("Library generation requires an output directory"));
    }

    #[test]
    fn test_cli_typegen_rejects_empty_library_directory() {
        let dir = TempDir::new().unwrap();
        let library_path = dir.path().join("empty-library");
        let output_path = dir.path().join("generated");
        fs::create_dir_all(&library_path).unwrap();

        let output = run_cli(&[
            "typegen",
            library_path.to_str().unwrap(),
            "--language",
            "typescript",
            "--output",
            output_path.to_str().unwrap(),
        ]);

        assert!(
            !output.status.success(),
            "CLI should reject empty library directories"
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("contains no .nx source files"));
    }

    #[test]
    fn test_cli_typegen_surfaces_library_diagnostics() {
        let (_dir, library_path) =
            create_temp_library(&[("broken.nx", r#"export let answer(): int = { "oops" }"#)]);
        let output_path = library_path.parent().unwrap().join("generated");

        let output = run_cli(&[
            "typegen",
            library_path.to_str().unwrap(),
            "--language",
            "typescript",
            "--output",
            output_path.to_str().unwrap(),
        ]);

        assert!(
            !output.status.success(),
            "CLI should fail when library analysis reports errors"
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("error:"));
        assert!(stderr.contains("broken.nx"));
    }

    #[test]
    fn test_cli_typegen_library_writes_typescript_output() {
        let (dir, library_path) = create_temp_library(&[
            ("theme.nx", "export type ThemeMode = light | dark"),
            (
                "forms.nx",
                "export type FormState = { theme: ThemeMode }\nexport type FormTheme = ThemeMode",
            ),
        ]);
        let output_path = dir.path().join("generated-ts");

        let output = run_cli(&[
            "typegen",
            library_path.to_str().unwrap(),
            "--language",
            "typescript",
            "--output",
            output_path.to_str().unwrap(),
        ]);

        assert!(
            output.status.success(),
            "CLI should write TypeScript library output"
        );
        let forms = fs::read_to_string(output_path.join("forms.ts")).unwrap();
        let theme = fs::read_to_string(output_path.join("theme.ts")).unwrap();
        let index = fs::read_to_string(output_path.join("index.ts")).unwrap();

        assert!(forms.contains("import type { ThemeMode } from \"./theme\";"));
        assert!(forms.contains("export interface FormState extends NxRecord<\"FormState\">"));
        assert!(forms.contains("export type FormTheme = ThemeMode;"));
        assert!(theme.contains("export type ThemeMode = \"light\" | \"dark\";"));
        assert!(index.contains("export * from \"./forms\";"));
        assert!(index.contains("export * from \"./theme\";"));
    }

    #[test]
    fn test_cli_typegen_library_writes_typescript_dependency_package_import() {
        let dir = TempDir::new().unwrap();
        let question_flow_path = dir.path().join("question-flow");
        let chat_link_path = dir.path().join("chat-link");
        fs::create_dir_all(&question_flow_path).unwrap();
        fs::create_dir_all(&chat_link_path).unwrap();
        fs::write(
            question_flow_path.join("QuestionFlow.nx"),
            "export type QuestionFlow = { id:string }",
        )
        .unwrap();
        fs::write(
            chat_link_path.join("QuestionFlowInitialExperience.nx"),
            r#"import "../question-flow"

export type QuestionFlowInitialExperience = {
  questionFlow: QuestionFlow
}
"#,
        )
        .unwrap();
        let output_path = dir.path().join("generated-ts");

        let output = run_cli(&[
            "typegen",
            chat_link_path.to_str().unwrap(),
            "--language",
            "typescript",
            "--typescript-package-prefix",
            "@org/nx-",
            "--output",
            output_path.to_str().unwrap(),
        ]);

        assert!(
            output.status.success(),
            "CLI should write TypeScript library output with dependency imports"
        );
        let generated =
            fs::read_to_string(output_path.join("QuestionFlowInitialExperience.ts")).unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);

        assert!(generated.contains("import type { QuestionFlow } from \"@org/nx-question-flow\";"));
        assert!(generated.contains("questionFlow: QuestionFlow;"));
        assert!(stderr.contains("Warning:"));
        assert!(stderr.contains("@org/nx-question-flow"));
    }

    const AGENT_TYPE_NAMES: [&str; 13] = [
        "Agent",
        "Document",
        "AgentLimits",
        "Tool",
        "FunctionTool",
        "WebSearchTool",
        "ToolContext",
        "Connection",
        "HttpConnection",
        "HttpMethod",
        "HttpParam",
        "HttpArguments",
        "HttpTool",
    ];

    #[test]
    fn test_cli_typegen_standard_library_writes_typescript_output() {
        let dir = TempDir::new().unwrap();
        let output_path = dir.path().join("generated-ts");

        let output = run_cli(&[
            "typegen",
            "@nx/agent",
            "--language",
            "typescript",
            "--output",
            output_path.to_str().unwrap(),
        ]);

        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stderr}");
        assert!(!stderr.contains("Warning:"), "{stderr}");
        let agent = fs::read_to_string(output_path.join("agent.ts")).unwrap();
        let index = fs::read_to_string(output_path.join("index.ts")).unwrap();
        assert!(output_path.join("_nx.ts").is_file());
        assert!(index.contains("export * from \"./agent\";"));

        for name in AGENT_TYPE_NAMES {
            assert!(
                agent.contains(&format!("export interface {name} "))
                    || agent.contains(&format!("export type {name} ")),
                "agent.ts declares {name}"
            );
        }
        // The NX documentation travels as doc comments, and both function fields are function
        // references.
        assert!(agent.contains(
            " * A reusable definition of an agent: who answers, with what reference text and which tools."
        ));
        assert!(agent.contains("   * The most model calls one run may make."));
        assert!(agent.contains("function: NxFunctionRef;"));
        assert!(agent.contains("arguments: NxFunctionRef;"));
        assert!(agent.contains("body?: unknown;"));
    }

    #[test]
    fn test_cli_typegen_standard_library_writes_csharp_output() {
        let dir = TempDir::new().unwrap();
        let output_path = dir.path().join("generated-cs");

        let output = run_cli(&[
            "typegen",
            "@nx/agent",
            "--language",
            "csharp",
            "--csharp-namespace",
            "NxLang.Agent",
            "--output",
            output_path.to_str().unwrap(),
        ]);

        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stderr}");
        // The one expected warning: `ToolContext` is abstract and only a host declares a subtype.
        let warnings = stderr
            .lines()
            .filter(|line| line.starts_with("Warning:"))
            .collect::<Vec<_>>();
        assert_eq!(warnings.len(), 1, "{stderr}");
        assert!(warnings[0].contains("'ToolContext'"), "{stderr}");

        let agent = fs::read_to_string(output_path.join("agent.g.cs")).unwrap();
        assert!(agent.contains("namespace NxLang.Agent"));
        assert!(agent.contains("public sealed class Agent"));
        assert!(agent.contains(
            "/// <summary>A reusable definition of an agent: who answers, with what reference text and which tools.</summary>"
        ));
        assert!(agent.contains("global::NxLang.Nx.NxFunctionRef Function"));
    }

    #[test]
    fn test_cli_typegen_standard_library_csharp_defaults_to_its_fixed_namespace() {
        let dir = TempDir::new().unwrap();
        let output_path = dir.path().join("generated-cs");

        let output = run_cli(&[
            "typegen",
            "@nx/agent",
            "--language",
            "csharp",
            "--output",
            output_path.to_str().unwrap(),
        ]);

        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let agent = fs::read_to_string(output_path.join("agent.g.cs")).unwrap();
        assert!(agent.contains("namespace NxLang.Agent"), "{agent}");
    }

    #[test]
    fn test_cli_typegen_standard_library_requires_a_known_name_and_an_output_directory() {
        let dir = TempDir::new().unwrap();
        let output_path = dir.path().join("generated-ts");

        let output = run_cli(&[
            "typegen",
            "@nx/nope",
            "--language",
            "typescript",
            "--output",
            output_path.to_str().unwrap(),
        ]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success());
        assert!(
            stderr.contains("@nx/nope") && stderr.contains("@nx/agent"),
            "{stderr}"
        );
        assert!(
            !output_path.exists(),
            "nothing is written for an unknown library"
        );

        let output = run_cli(&["typegen", "@nx/agent", "--language", "typescript"]);
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("requires an output directory"));
    }

    fn create_agent_host_library(dir: &TempDir) -> PathBuf {
        let chat_link_path = dir.path().join("chat-link");
        fs::create_dir_all(&chat_link_path).unwrap();
        fs::write(
            chat_link_path.join("ChatLink.nx"),
            r#"import "@nx/agent"

export type RecordSearchTool extends Tool = { recordKind:string }
export type AssistantConfig = { agent?:Agent }
"#,
        )
        .unwrap();
        chat_link_path
    }

    #[test]
    fn test_cli_typegen_host_library_imports_standard_library_types_from_the_fixed_package() {
        let dir = TempDir::new().unwrap();
        let chat_link_path = create_agent_host_library(&dir);
        let output_path = dir.path().join("generated-ts");

        let output = run_cli(&[
            "typegen",
            chat_link_path.to_str().unwrap(),
            "--language",
            "typescript",
            "--typescript-package-prefix",
            "@org/nx-",
            "--output",
            output_path.to_str().unwrap(),
        ]);

        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stderr}");
        assert!(!stderr.contains("Warning:"), "{stderr}");
        let generated = fs::read_to_string(output_path.join("ChatLink.ts")).unwrap();
        assert!(generated.contains("import type { Agent, Tool } from \"@nx-lang/agent\";"));
        assert!(generated.contains("export interface RecordSearchTool extends Tool {"));
        assert!(generated.contains("agent?: Agent;"));
        assert!(!generated.contains("@org/nx-"));
    }

    #[test]
    fn test_cli_typegen_host_library_qualifies_standard_library_types_with_the_fixed_namespace() {
        let dir = TempDir::new().unwrap();
        let chat_link_path = create_agent_host_library(&dir);
        let output_path = dir.path().join("generated-cs");

        let output = run_cli(&[
            "typegen",
            chat_link_path.to_str().unwrap(),
            "--language",
            "csharp",
            "--csharp-namespace",
            "Org.ChatLink",
            "--output",
            output_path.to_str().unwrap(),
        ]);

        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stderr}");
        assert!(!stderr.contains("Warning:"), "{stderr}");
        let generated = fs::read_to_string(output_path.join("ChatLink.g.cs")).unwrap();
        assert!(generated.contains("namespace Org.ChatLink"));
        assert!(
            generated.contains("public sealed class RecordSearchTool : global::NxLang.Agent.Tool")
        );
        assert!(generated.contains("public global::NxLang.Agent.Agent? Agent { get; set; }"));
    }

    #[test]
    fn test_cli_run_and_codegen_reach_a_standard_library() {
        let (dir, path) = create_temp_nx_file(
            "import \"@nx/agent\"\nlet root() = { <Agent name=\"support\">Be brief.</Agent> }",
        );

        let output = run_cli(&["run", path.to_str().unwrap()]);
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim(),
            "<Agent instructions=\"Be brief.\" name=\"support\" />"
        );

        let output_path = dir.path().join("ir");
        let output = run_cli(&[
            "codegen",
            path.to_str().unwrap(),
            "--target",
            "nx-ir",
            "--output",
            output_path.to_str().unwrap(),
        ]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let library_image = output_path.join("@nx").join("agent").join("agent.nxir");
        assert!(
            library_image.is_file(),
            "the library image is written beside the entry's"
        );

        let explained = run_cli(&["ir", "explain", library_image.to_str().unwrap()]);
        let text = String::from_utf8_lossy(&explained.stdout);
        assert!(text.contains("module @nx/agent/agent.nx"), "{text}");
        assert!(text.contains("function-reference-type-v1"), "{text}");
    }

    #[test]
    fn test_cli_typegen_help_mentions_the_standard_library_form() {
        let output = run_cli(&["typegen", "--help"]);
        assert!(output.status.success());
        assert!(String::from_utf8_lossy(&output.stdout).contains("@nx/agent"));
    }

    #[test]
    fn test_cli_typegen_design_library_links_its_peer_modules_without_warnings() {
        let dir = TempDir::new().unwrap();
        let ts_path = dir.path().join("generated-ts");
        let output = run_cli(&[
            "typegen",
            "@nx/design",
            "--language",
            "typescript",
            "--output",
            ts_path.to_str().unwrap(),
        ]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stderr}");
        assert!(!stderr.contains("Warning:"), "{stderr}");
        let tokens = fs::read_to_string(ts_path.join("tokens.ts")).unwrap();
        assert!(tokens.contains("from \"./types\""), "{tokens}");
        assert!(
            tokens.contains("export interface SemanticColors "),
            "{tokens}"
        );
    }

    #[test]
    fn test_cli_typegen_visualizer_library_spells_target_property_names() {
        let dir = TempDir::new().unwrap();
        let ts_path = dir.path().join("generated-ts");
        let cs_path = dir.path().join("generated-cs");

        let output = run_cli(&[
            "typegen",
            "@nx/visualizer",
            "--language",
            "typescript",
            "--output",
            ts_path.to_str().unwrap(),
        ]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stderr}");
        assert!(!stderr.contains("Warning:"), "{stderr}");
        let visualizer = fs::read_to_string(ts_path.join("visualizer.ts")).unwrap();
        assert!(
            visualizer.contains("export interface ElementVisualizer<Target> "),
            "{visualizer}"
        );
        assert!(
            visualizer.contains("title?: Extract<keyof Target, string>;"),
            "{visualizer}"
        );
        assert!(
            visualizer.contains("property: Extract<keyof Target, string>;"),
            "{visualizer}"
        );
        assert!(!visualizer.contains("#property-of"), "{visualizer}");

        let output = run_cli(&[
            "typegen",
            "@nx/visualizer",
            "--language",
            "csharp",
            "--output",
            cs_path.to_str().unwrap(),
        ]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stderr}");
        let visualizer = fs::read_to_string(cs_path.join("visualizer.g.cs")).unwrap();
        assert!(
            visualizer.contains("namespace NxLang.Visualizer"),
            "{visualizer}"
        );
        assert!(visualizer.contains("public string? Title"), "{visualizer}");
        assert!(!visualizer.contains("#property-of"), "{visualizer}");
    }

    #[test]
    fn test_cli_typegen_record_type_parameter_property_union() {
        let (dir, library_path) = create_temp_library(&[(
            "sort.nx",
            "export type SortBy = { T:type key:T.Property descending:boolean = false }",
        )]);
        for (language, file, expected) in [
            ("typescript", "sort.ts", "key: Extract<keyof T, string>;"),
            ("csharp", "sort.g.cs", "public string Key"),
        ] {
            let output_path = dir.path().join(format!("generated-{language}"));
            let output = run_cli(&[
                "typegen",
                library_path.to_str().unwrap(),
                "--language",
                language,
                "--output",
                output_path.to_str().unwrap(),
            ]);
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(output.status.success(), "{stderr}");
            assert!(!stderr.contains("T.Property"), "{stderr}");
            let generated = fs::read_to_string(output_path.join(file)).unwrap();
            assert!(generated.contains(expected), "{generated}");
        }
    }

    #[test]
    fn test_cli_typegen_visualizer_declarations_change_nothing() {
        // The import stays: what is compared is the visualizer declaration alone.
        let choice = "import \"@nx/visualizer\"\nexport type Choice = { label:string }\n";
        let (plain_dir, plain_path) = create_temp_library(&[("choice.nx", choice)]);
        let with_visualizer =
            format!("{choice}visualizer Choice = <ElementVisualizer title=label />\n");
        let (visualizer_dir, visualizer_path) =
            create_temp_library(&[("choice.nx", with_visualizer.as_str())]);
        for language in ["typescript", "csharp"] {
            let generate = |dir: &TempDir, library: &Path| {
                let output_path = dir.path().join(format!("generated-{language}"));
                let output = run_cli(&[
                    "typegen",
                    library.to_str().unwrap(),
                    "--language",
                    language,
                    "--output",
                    output_path.to_str().unwrap(),
                ]);
                assert!(
                    output.status.success(),
                    "{}",
                    String::from_utf8_lossy(&output.stderr)
                );
                let mut files = fs::read_dir(&output_path)
                    .unwrap()
                    .map(|entry| {
                        let path = entry.unwrap().path();
                        let text = fs::read_to_string(&path).unwrap();
                        (path.file_name().unwrap().to_owned(), text)
                    })
                    .collect::<Vec<_>>();
                files.sort();
                files
            };
            assert_eq!(
                generate(&plain_dir, &plain_path),
                generate(&visualizer_dir, &visualizer_path),
                "{language}"
            );
        }
    }

    #[test]
    fn test_cli_typegen_rejects_a_props_record_in_an_exported_signature() {
        let (dir, library_path) = create_temp_library(&[(
            "card.nx",
            "export component <Card title:string /> = { <Panel /> }\nexport type Saved = { props:Card.Props }",
        )]);
        let output_path = dir.path().join("generated-ts");
        let output = run_cli(&[
            "typegen",
            library_path.to_str().unwrap(),
            "--language",
            "typescript",
            "--output",
            output_path.to_str().unwrap(),
        ]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{stderr}");
        assert!(
            stderr.contains("'Saved'") && stderr.contains("'Card.Props'"),
            "{stderr}"
        );
    }

    #[test]
    fn test_cli_typegen_accepts_a_namespaced_type_named_props() {
        let (dir, library_path) = create_temp_library(&[(
            "saved.nx",
            "import \"../shared\" as shared\nexport type Saved = { p:shared.Props }",
        )]);
        let shared_path = dir.path().join("shared");
        fs::create_dir_all(&shared_path).unwrap();
        fs::write(
            shared_path.join("shared.nx"),
            "export type Props = { a:string }",
        )
        .unwrap();
        let output_path = dir.path().join("generated-ts");
        let output = run_cli(&[
            "typegen",
            library_path.to_str().unwrap(),
            "--language",
            "typescript",
            "--output",
            output_path.to_str().unwrap(),
        ]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stderr}");
    }

    #[test]
    fn test_cli_typegen_resolves_a_selectively_imported_components_state() {
        let (dir, library_path) = create_temp_library(&[(
            "saved.nx",
            "import { Card } from \"../ui\"\nexport type Saved = { s:Card.State }",
        )]);
        let ui_path = dir.path().join("ui");
        fs::create_dir_all(&ui_path).unwrap();
        fs::write(
            ui_path.join("card.nx"),
            "export external component <Card /> = {\n  state { open:boolean }\n}",
        )
        .unwrap();
        let output_path = dir.path().join("generated-ts");
        let output = run_cli(&[
            "typegen",
            library_path.to_str().unwrap(),
            "--language",
            "typescript",
            "--output",
            output_path.to_str().unwrap(),
        ]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stderr}");
        let saved = fs::read_to_string(output_path.join("saved.ts")).unwrap();
        assert!(
            saved.contains("import type { Card_state as Card_State } from \"ui\";"),
            "{saved}"
        );
        assert!(saved.contains("s: Card_State;"), "{saved}");
    }

    #[test]
    fn test_cli_typegen_library_writes_external_component_state_output() {
        let (dir, library_path) = create_temp_library(&[
            ("theme.nx", "export type ThemeMode = light | dark"),
            (
                "search-box.nx",
                r#"export external component <SearchBox /> = {
  state { theme:ThemeMode }
}"#,
            ),
        ]);
        let output_path = dir.path().join("generated-ts");

        let output = run_cli(&[
            "typegen",
            library_path.to_str().unwrap(),
            "--language",
            "typescript",
            "--output",
            output_path.to_str().unwrap(),
        ]);

        assert!(
            output.status.success(),
            "CLI should write TypeScript external component state output"
        );
        let search_box = fs::read_to_string(output_path.join("search-box.ts")).unwrap();
        let index = fs::read_to_string(output_path.join("index.ts")).unwrap();

        assert!(search_box.contains("import type { ThemeMode } from \"./theme\";"));
        assert!(search_box.contains("export interface SearchBox_state"));
        assert!(search_box.contains("theme: ThemeMode;"));
        let state = search_box
            .split("export interface SearchBox_state {")
            .nth(1)
            .and_then(|rest| rest.split("export ").next())
            .expect("the state contract");
        assert!(!state.contains("$type"));
        assert!(search_box.contains("export interface SearchBox_state_update"));
        assert!(!search_box.contains("SearchBox_update"));
        assert!(index.contains("export * from \"./search-box\";"));
    }

    #[test]
    fn test_cli_typegen_library_writes_csharp_external_component_state_output() {
        let (dir, library_path) = create_temp_library(&[
            ("theme.nx", "export type ThemeMode = light | dark"),
            (
                "search-box.nx",
                r#"export external component <SearchBox /> = {
  state { theme:ThemeMode }
}"#,
            ),
        ]);
        let output_path = dir.path().join("generated-cs");

        let output = run_cli(&[
            "typegen",
            library_path.to_str().unwrap(),
            "--language",
            "csharp",
            "--csharp-namespace",
            "MyApp.Models",
            "--output",
            output_path.to_str().unwrap(),
        ]);

        assert!(
            output.status.success(),
            "CLI should write C# external component state output"
        );
        let search_box = fs::read_to_string(output_path.join("search-box.g.cs")).unwrap();
        let theme = fs::read_to_string(output_path.join("theme.g.cs")).unwrap();

        assert!(search_box.contains("namespace MyApp.Models"));
        assert!(search_box.contains("public sealed class SearchBox_state"));
        assert!(search_box.contains("public ThemeMode Theme { get; set; }"));
        let state_block = search_box
            .split("public sealed class SearchBox_state")
            .nth(1)
            .and_then(|tail| tail.split("}").next())
            .expect("SearchBox_state block");
        assert!(!state_block.contains("__NxType"));
        assert!(theme.contains("namespace MyApp.Models"));
        assert!(theme.contains("public enum ThemeMode"));
    }

    #[test]
    fn test_cli_typegen_library_writes_csharp_output() {
        let (dir, library_path) = create_temp_library(&[
            ("theme.nx", "export type ThemeMode = light | dark"),
            ("forms.nx", "export type FormState = { theme: ThemeMode }"),
        ]);
        let output_path = dir.path().join("generated-cs");

        let output = run_cli(&[
            "typegen",
            library_path.to_str().unwrap(),
            "--language",
            "csharp",
            "--csharp-namespace",
            "MyApp.Models",
            "--output",
            output_path.to_str().unwrap(),
        ]);

        assert!(
            output.status.success(),
            "CLI should write C# library output"
        );
        let forms = fs::read_to_string(output_path.join("forms.g.cs")).unwrap();
        let theme = fs::read_to_string(output_path.join("theme.g.cs")).unwrap();

        assert!(forms.contains("namespace MyApp.Models"));
        assert!(forms.contains("public sealed class FormState"));
        assert!(forms.contains("public ThemeMode Theme { get; set; }"));
        let form_state = forms
            .split("[MessagePackFormatter(typeof(NxUpdateRecordMessagePackFormatter")
            .next()
            .expect("the record");
        assert!(!forms.contains("__NxType"));
        assert!(!form_state.contains("[Key(\"$type\")]"));
        assert!(!form_state.contains("[JsonPropertyName(\"$type\")]"));
        assert!(forms.contains("public sealed class FormState_update"));
        assert!(theme.contains("namespace MyApp.Models"));
        assert!(theme.contains("public enum ThemeMode"));
    }

    #[test]
    fn test_resolve_generated_output_path_rejects_parent_dir_escape() {
        let output_root = Path::new("/tmp/generated");
        let error = resolve_generated_output_path(output_root, Path::new("../escape.ts"))
            .expect_err("parent-dir output path should be rejected");

        assert!(error.contains("escapes the output directory"));
    }

    /// A contextual literal and the qualified form must be indistinguishable after type checking.
    #[test]
    fn test_cli_contextual_literal_matches_qualified_form() {
        let bare = r#"
            type Fit = fill | contain | cover
            type LoadState = idle | loading
            type Box = { fit: Fit  state: LoadState }
            let root() = { <Box fit=cover state=loading /> }
        "#;
        let qualified = r#"
            type Fit = fill | contain | cover
            type LoadState = idle | loading
            type Box = { fit: Fit  state: LoadState }
            let root() = { <Box fit={Fit.cover} state={LoadState.loading} /> }
        "#;

        let (_bare_dir, bare_path) = create_temp_nx_file(bare);
        let (_qual_dir, qual_path) = create_temp_nx_file(qualified);

        let bare_out = run_cli(&["run", bare_path.to_str().unwrap()]);
        let qual_out = run_cli(&["run", qual_path.to_str().unwrap()]);

        assert!(bare_out.status.success(), "bare form should run");
        assert!(qual_out.status.success(), "qualified form should run");
        assert_eq!(
            String::from_utf8_lossy(&bare_out.stdout),
            String::from_utf8_lossy(&qual_out.stdout),
            "the source spelling must not be observable downstream of type checking"
        );
    }

    /// The same equivalence must hold in the generated IR, not only in interpreted output.
    #[test]
    fn test_cli_contextual_literal_codegen_matches_qualified_form() {
        let bare = r#"
            type Fit = fill | contain | cover
            type Box = { fit: Fit }
            let root() = { <Box fit=cover /> }
        "#;
        let qualified = r#"
            type Fit = fill | contain | cover
            type Box = { fit: Fit }
            let root() = { <Box fit={Fit.cover} /> }
        "#;

        let (_bare_dir, bare_path) = create_temp_nx_file(bare);
        let (_qual_dir, qual_path) = create_temp_nx_file(qualified);

        let bare_dest = _bare_dir.path().join("bare-out");
        let qual_dest = _qual_dir.path().join("qual-out");

        let bare_out = run_cli(&[
            "codegen",
            bare_path.to_str().unwrap(),
            "--target",
            "nx-ir",
            "--output",
            bare_dest.to_str().unwrap(),
        ]);
        let qual_out = run_cli(&[
            "codegen",
            qual_path.to_str().unwrap(),
            "--target",
            "nx-ir",
            "--output",
            qual_dest.to_str().unwrap(),
        ]);

        assert!(bare_out.status.success(), "bare form should generate");
        assert!(qual_out.status.success(), "qualified form should generate");

        // The two sources differ in text, so their fingerprints and debug sections differ, and the
        // string table may intern the same names in another order. What must not differ is the
        // meaning, which `ir explain` renders with every index resolved.
        let explain = |dir: &std::path::Path| -> String {
            let path = std::fs::read_dir(dir)
                .expect("generated output directory")
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.path())
                .find(|path| path.extension().is_some_and(|ext| ext == "nxir"))
                .expect("generated IR file");
            let output = run_cli(&["ir", "explain", path.to_str().unwrap()]);
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .skip(1)
                .filter(|line| !line.contains('@'))
                .collect::<Vec<_>>()
                .join("\n")
        };

        assert_eq!(
            explain(&bare_dest),
            explain(&qual_dest),
            "generated IR must not depend on the source spelling"
        );
    }

    #[test]
    fn test_cli_run_typed_record_preserves_name() {
        let source = r#"
            type User = {
              name: string
              age: int = 30
            }

            let root() = { <User name="Bob" /> }
        "#;
        let (_dir, path) = create_temp_nx_file(source);

        let output = run_cli(&["run", path.to_str().unwrap()]);

        assert!(output.status.success());
        let stdout = String::from_utf8_lossy(&output.stdout);
        // Should use "User" as the tag name, not generic "result"
        assert!(stdout.contains("<User"));
        assert!(stdout.contains("name=\"Bob\""));
        // Numbers are emitted unquoted so the output reads back at an int-typed site.
        assert!(stdout.contains("age=30"));
    }

    #[test]
    fn test_cli_run_component_with_action_handler_uses_resolved_program_runtime() {
        let source = r#"
            action SearchSubmitted = { searchString:string }
            action DoSearch = { search:string }

            component <SearchBox emits { SearchSubmitted } /> = {
              <TextInput />
            }

            let root() = { <SearchBox onSearchSubmitted=<DoSearch search={action.searchString} /> /> }
        "#;
        let (_dir, path) = create_temp_nx_file(source);

        // The root executes through the resolved-program runtime — JSON output proves it.
        let json = run_cli(&["run", path.to_str().unwrap(), "--format", "json"]);
        assert!(
            json.status.success(),
            "CLI should execute handler-producing roots"
        );
        let json_stdout = String::from_utf8_lossy(&json.stdout);
        assert!(json_stdout.contains("SearchBox"), "got: {json_stdout}");
        assert!(
            json_stdout.contains("SearchSubmitted"),
            "got: {json_stdout}"
        );

        // Rendering it as NX source does not: an action handler has no source spelling, and the
        // old output put the property name in element-tag position, which never read back.
        let nx = run_cli(&["run", path.to_str().unwrap()]);
        assert!(
            !nx.status.success(),
            "a value with no NX spelling must not be printed as if it had one"
        );
        let stderr = String::from_utf8_lossy(&nx.stderr);
        assert!(stderr.contains("action handler"), "got: {stderr}");
    }

    #[test]
    fn test_cli_help() {
        let output = run_cli(&["--help"]);

        assert!(output.status.success());
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("NX Language CLI"));
        assert!(stdout.contains("run"));
        assert!(stdout.contains("typegen"));
        assert!(stdout.contains("codegen"));
        assert!(!stdout.contains("  types"));
    }

    #[test]
    fn test_cli_version() {
        let output = run_cli(&["--version"]);

        assert!(output.status.success());
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains(env!("CARGO_PKG_VERSION")));
    }

    #[test]
    fn test_cli_run_missing_argument() {
        let output = run_cli(&["run"]);

        assert!(!output.status.success());
        let stderr = String::from_utf8_lossy(&output.stderr);
        // clap reports missing required argument
        assert!(stderr.contains("FILE") || stderr.contains("required"));
    }

    #[test]
    fn test_cli_run_parse_error_shows_line_numbers() {
        // Create a file with a syntax error
        let (_dir, path) = create_temp_nx_file("let x = {");

        let output = run_cli(&["run", path.to_str().unwrap()]);

        assert!(!output.status.success(), "CLI should fail on parse error");
        let stderr = String::from_utf8_lossy(&output.stderr);

        // Should show error with line number (format: "error file.nx:1:1: ...")
        assert!(
            stderr.contains(":1:"),
            "Error should include line number. Got: {}",
            stderr
        );
        // Should show the source line
        assert!(
            stderr.contains("let x = {"),
            "Error should include source line. Got: {}",
            stderr
        );
        // Should include caret indicators
        assert!(
            stderr.contains("^"),
            "Error should include caret indicator. Got: {}",
            stderr
        );
    }

    #[test]
    fn test_cli_run_parse_error_multiline_shows_correct_line() {
        // Create a file with a syntax error on line 3
        let source = r#"let x = 42
let y = 100
let z = {
"#;
        let (_dir, path) = create_temp_nx_file(source);

        let output = run_cli(&["run", path.to_str().unwrap()]);

        assert!(!output.status.success(), "CLI should fail on parse error");
        let stderr = String::from_utf8_lossy(&output.stderr);

        // Should show error on line 3 (format: "error file.nx:3:...")
        assert!(
            stderr.contains(":3:"),
            "Error should be on line 3. Got: {}",
            stderr
        );
        // Should show the problematic source line
        assert!(
            stderr.contains("let z = {"),
            "Error should include the problematic source line. Got: {}",
            stderr
        );
    }

    // --- Value round-tripping (OpenSpec change `replace-enums-with-unions`, task group 1) ---

    /// Builds a program that imports one sibling library, reporting analysis errors instead of
    /// panicking on them, so a round-trip that fails to read back can be asserted on.
    fn build_program_reporting_errors(path: &Path) -> Result<ProgramArtifact, String> {
        let source = fs::read_to_string(path).expect("source file should load");
        let file_name = path.display().to_string();
        let module = lower_source_module(&source, &file_name)
            .map_err(|diagnostics| format!("{diagnostics:?}"))?;
        let registry = LibraryRegistry::new();
        for import in &module.imports {
            let parent = path.parent().expect("main file has a parent");
            registry
                .load_library_from_directory(parent.join(&import.library_path))
                .map_err(|diagnostics| format!("{diagnostics:?}"))?;
        }
        let artifact =
            build_program_artifact_from_source(&source, &file_name, &registry.build_context())
                .map_err(|diagnostics| format!("{diagnostics:?}"))?;
        let errors = artifact
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity() == Severity::Error)
            .map(|diagnostic| {
                format!(
                    "{}: {}",
                    diagnostic.code().unwrap_or("?"),
                    diagnostic.message()
                )
            })
            .collect::<Vec<_>>();
        if errors.is_empty() {
            Ok(artifact)
        } else {
            Err(errors.join("; "))
        }
    }

    struct RoundTrip {
        value: String,
        formatted: String,
        read_back: Result<String, String>,
    }

    /// Evaluates `root`, formats the value it produces, then reads that formatting back at the
    /// same typed site. A value with a correct NX spelling round-trips: `read_back` succeeds and
    /// equals `value`.
    fn round_trip_root(library: &[(&str, &str)], preamble: &str, root_body: &str) -> RoundTrip {
        let dir = TempDir::new().expect("temp dir");
        let app_dir = dir.path().join("app");
        let library_dir = dir.path().join("lib");
        fs::create_dir_all(&app_dir).expect("app dir");
        fs::create_dir_all(&library_dir).expect("library dir");
        for (name, content) in library {
            fs::write(library_dir.join(name), content).expect("library file");
        }

        let main = app_dir.join("main.nx");
        let evaluate = |source: &str| -> Result<(String, String), String> {
            fs::write(&main, source).expect("main file");
            let program = build_program_reporting_errors(&main)?;
            let value = execute_program(&program, Environment::default())?;
            Ok((
                format_output(&program, &value, OutputFormat::Nx)?,
                format_output(&program, &value, OutputFormat::Json)?,
            ))
        };

        let value = evaluate(&format!("{preamble}\nlet root() = {root_body}\n"))
            .expect("the original program should analyze and evaluate");
        let formatted = value.0;
        let read_back =
            evaluate(&format!("{preamble}\nlet root() = {formatted}\n")).map(|output| output.1);
        let value = value.1;

        RoundTrip {
            value,
            formatted,
            read_back,
        }
    }

    /// Evaluates `root` in a single-file program and returns the value it produces.
    fn evaluate_root(source: &str) -> nx_value::NxValue {
        let (_dir, path) = create_temp_nx_file(source);
        let program =
            build_program_reporting_errors(&path).expect("the program should analyze cleanly");
        execute_program(&program, Environment::default())
            .expect("root should evaluate")
            .canonical()
            .clone()
    }

    /// A fieldless case of a base-less union is a constant case, and carries no more information
    /// than its name — so it serializes as a bare string, exactly as an enum member did, rather
    /// than as a `$type` map.
    #[test]
    fn constant_union_case_serializes_as_a_bare_string() {
        let value = evaluate_root(
            r#"type Fit = fill | contain | cover
type Shape =
  | point
  | circle { radius: float64 }
type Box = { fit: Fit  shape: Shape }
let root() = <Box fit=cover shape={<Shape.point />} />
"#,
        );
        let nx_value = value;
        let json: serde_json::Value =
            serde_json::from_str(&nx_value.to_json_string_pretty().expect("json")).expect("parse");

        assert_eq!(
            json["shape"],
            serde_json::Value::String("point".to_string()),
            "a constant case must serialize like an enum member ({}), got {}",
            json["fit"],
            json["shape"]
        );

        let bytes = nx_value.to_msgpack_vec().expect("messagepack");
        let decoded =
            nx_value::NxValue::from_msgpack_slice(&bytes).expect("messagepack round-trip");
        let nx_value::NxValue::Record { properties, .. } = &decoded else {
            panic!("expected a record, got {decoded:?}");
        };
        assert_eq!(
            properties["shape"],
            nx_value::NxValue::String("point".to_string()),
            "MessagePack must carry the same bare string, got {:?}",
            properties["shape"]
        );
    }

    /// A record-valued property must keep its name. Today the value is emitted as element body
    /// content, which discards the property name. This is RF5 in `contextual-literal-binding`'s
    /// `review.md`.
    #[test]
    fn record_valued_property_round_trips() {
        let trip = round_trip_root(
            &[],
            "type Address = { city: string }\nexternal component <div home:Address />",
            "<div home={<Address city=\"Boston\" />} />",
        );

        assert_eq!(
            trip.read_back.as_ref().ok(),
            Some(&trip.value),
            "a record-valued property must read back as itself, but formatted as `{}` \
             and read back as {:?}",
            trip.formatted.trim(),
            trip.read_back
        );
    }

    /// Two properties of the same record type must stay distinguishable. Emitting both as body
    /// content renders them as identical siblings, so which field each belongs to is lost.
    #[test]
    fn two_properties_of_the_same_record_type_stay_distinguishable() {
        let trip = round_trip_root(
            &[],
            "type Address = { city: string }\nexternal component <div home:Address work:Address />",
            "<div home={<Address city=\"Boston\" />} work={<Address city=\"Denver\" />} />",
        );

        assert!(
            trip.formatted.contains("home=") && trip.formatted.contains("work="),
            "both property names must survive formatting, got `{}`",
            trip.formatted.trim()
        );
        assert_eq!(
            trip.read_back.as_ref().ok(),
            Some(&trip.value),
            "read back as {:?}",
            trip.read_back
        );
    }

    /// A value produced through every occurrence form — `name?:T` properties, `T?`, `T+` and
    /// `T*` types, the presence test `x?`, the step `x?.m`, the fallback `x ?? y` (binding above
    /// `+`), the `{}` pattern and the `{}` value — has a spelling that reads back as itself. An
    /// optional property that holds the empty value is not stored, so it is simply not written.
    #[test]
    fn every_occurrence_form_round_trips() {
        let preamble = "type Person = { name:string nick?:string tags?:string+ }\n\
                        type Book = { title:string author?:Person }\n\
                        type Mode = quiet | loud\n\
                        external component <div items:Person+ note?:string mode?:Mode who:string label:string flag:boolean tags?:string+ />\n\
                        let describe(m?:Mode): string = { if m is { {} => \"none\" quiet => \"quiet\" loud => \"loud\" } }\n\
                        let byline(b:Book): string = { \"by \" + b.author?.nick ?? b.title }\n\
                        let nickOf(b:Book): string? = { b.author?.nick }\n\
                        let tagsOf(p:Person): string* = { p.tags }\n\
                        let hasNick(p:Person): boolean = { p.nick? }\n\
                        let a = <Person name=\"a\" nick=\"A\" tags={\"x\" \"y\"} />\n\
                        let b = <Person name=\"b\" />\n\
                        let k = <Book title=\"T\" author={a} />\n\
                        let n = <Book title=\"N\" />";
        let trip = round_trip_root(
            &[],
            preamble,
            "{ <div items={a b} note={nickOf(n)} who={byline(k) + \" \" + byline(n)} \
             label={describe({})} mode={} flag={hasNick(a)} tags={tagsOf(a)} /> }",
        );

        let formatted = trip.formatted.trim();
        assert!(formatted.contains("who=\"by A by N\""), "got `{formatted}`");
        assert!(formatted.contains("label=\"none\""), "got `{formatted}`");
        assert!(formatted.contains("flag=true"), "got `{formatted}`");
        assert!(
            formatted.contains("tags={\"x\" \"y\"}"),
            "got `{formatted}`"
        );
        assert!(
            !formatted.contains("note=") && !formatted.contains("mode="),
            "an absent optional property is not written, got `{formatted}`"
        );
        assert!(
            !formatted.contains("null"),
            "the empty value has no `null` spelling, got `{formatted}`"
        );
        assert!(
            !formatted.contains("*/>"),
            "a `*` is never written up against `/>`, got `{formatted}`"
        );
        assert_eq!(
            trip.read_back.as_ref().ok(),
            Some(&trip.value),
            "the value must read back as itself, but formatted as `{formatted}` and read back as {:?}",
            trip.read_back
        );
    }

    /// A list-valued property must be emitted as a braced sequence, not as an element named after
    /// the property — NX has no property-element syntax, so `<items>` does not read back.
    #[test]
    fn list_valued_property_round_trips() {
        let trip = round_trip_root(
            &[],
            "type Item = { n: int }\nexternal component <div items:Item+ />",
            "<div items={<Item n=1 /> <Item n=2 />} />",
        );

        assert!(
            !trip.formatted.contains("<items>"),
            "the property name must not become an element tag, got `{}`",
            trip.formatted.trim()
        );
        assert_eq!(
            trip.read_back.as_ref().ok(),
            Some(&trip.value),
            "a list-valued property must read back as itself, but formatted as `{}` \
             and read back as {:?}",
            trip.formatted.trim(),
            trip.read_back
        );
    }
}
