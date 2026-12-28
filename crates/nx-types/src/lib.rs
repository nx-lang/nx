//! NX type system - type checking and inference.
//!
//! This crate provides comprehensive type checking and inference for the NX language,
//! including:
//!
//! - **Type representation** ([`Type`] enum with primitives, sequences, functions, and named types)
//! - **Type inference** for expressions, function calls, and control flow
//! - **Type checking** with compatibility rules and error recovery
//! - **Type environment** for symbol resolution and scope management
//!
//! # Architecture
//!
//! The type checker operates in several phases:
//!
//! 1. **Parsing** (via `nx-syntax`) - Convert source code to CST
//! 2. **Lowering** (via `nx-hir`) - Convert CST to typed HIR
//! 3. **Scope building** (via `nx-hir`) - Build symbol tables and resolve names
//! 4. **Type inference** - Infer types for all expressions
//! 5. **Type checking** - Validate type compatibility and report errors
//!
//! # Quick Start
//!
//! The simplest way to type check NX code is using [`check_str`]:
//!
//! ```
//! use nx_types::check_str;
//!
//! let source = "let <Button text:string /> = <button>{text}</button>";
//! let result = check_str(source, "example.nx");
//!
//! // Check if type checking succeeded
//! if result.is_ok() {
//!     println!("✓ Type checking passed!");
//! } else {
//!     for error in result.errors() {
//!         eprintln!("Error: {}", error.message());
//!     }
//! }
//! ```
//!
//! If you need the lowered module and aggregated static diagnostics for reuse in another layer,
//! call [`analyze_str`] directly:
//!
//! ```
//! use nx_types::analyze_str;
//!
//! let result = analyze_str("let root(): int = \"oops\"", "example.nx");
//! assert!(result.lowered_module.is_some());
//! assert!(!result.is_ok());
//! ```
//!
//! Import resolution is intentionally outside this crate's public analysis surface. Callers that
//! need library-aware analysis should prepare a module via a higher-level resolver and then use
//! the prepared-module entry points exposed from [`check`].
//!
//! For checking files:
//!
//! ```no_run
//! use nx_types::check_file;
//!
//! let result = check_file("app.nx").expect("Failed to read file");
//! if !result.is_ok() {
//!     for error in result.errors() {
//!         // Pretty-print errors (note: Diagnostic doesn't have eprint method)
//!         eprintln!("Error: {}", error.message());
//!     }
//! }
//! ```
//!
//! # Batch Type Checking
//!
//! For checking multiple files efficiently, use [`TypeCheckSession`]:
//!
//! ```
//! use nx_types::TypeCheckSession;
//!
//! let mut session = TypeCheckSession::new();
//! session.add_file("button.nx", "let <Button /> = <button />");
//! session.add_file("app.nx", "let <App /> = <Button />");
//!
//! // Check all files
//! for (name, result) in session.check_all() {
//!     if !result.is_ok() {
//!         println!("{}: {} errors", name, result.errors().len());
//!     }
//! }
//! ```
//!
//! # Type System Features
//!
//! ## Primitive Types
//!
//! - `int` - the default integer, exact over ±(2^53−1) on every backend
//! - `int32` - 32-bit integers
//! - `int64` - 64-bit integers
//! - `float32` - 32-bit floating point
//! - `float64` - 64-bit floating point
//! - `string` - UTF-8 strings
//! - `boolean` - Booleans
//! - `void` - Unit type (no value)
//!
//! ## Compound Types
//!
//! - **Occurrences**: `int?`, `int+`, `int*` — one suffix per type, so never `int+?`; a
//!   sequence is flat, and `{}` is the empty value every `?` and `*` type admits
//! - **Functions**: `<function a:int b:string />: boolean`
//! - **Named types**: User-defined types and element names
//!
//! ## Type Compatibility
//!
//! The type system uses structural compatibility with these rules:
//!
//! - Exact types are compatible: `int` ≅ `int`
//! - Any integer width is compatible with any other: `int32` ≅ `int` ≅ `int64`
//! - An occurrence satisfies every occurrence above it in the lattice: `int` fits `int?`, `int+`
//!   and `int*`; `int?` and `int+` each fit `int*` and nothing narrower
//! - Sequences are covariant in their item type
//! - Functions are contravariant in parameters, covariant in return
//! - Error types are compatible with everything (for error recovery)
//!
//! # Error Recovery
//!
//! The type checker continues checking after encountering errors, allowing it to
//! report multiple errors in a single pass. Error types (`Type::Error`) are used
//! to prevent cascading errors.
//!
//! # Performance
//!
//! The type checker is designed for interactive use:
//!
//! - Type checking completes in <100ms for typical files
//! - Memory usage stays under 100MB for large files (10,000+ lines)
//! - Incremental checking is supported via the session API

pub mod check;
pub mod doc_links;
pub mod env;
mod graph;
pub mod infer;
mod inferred;
mod order;
pub mod semantics;
mod spread_rewrite;
pub mod ty;
mod units;
mod with_rewrite;

// Re-export main types
pub use check::{
    analyze_prepared_module, analyze_prepared_modules, analyze_str, check_file, check_str,
    ModuleArtifact, ModuleInput, SourceAnalysisResult, TypeCheckResult, TypeCheckSession,
};
pub use doc_links::{
    doc_link_candidates, resolve_doc_links, DocLinkCandidate, DocLinkMember, DocLinkTarget,
    ResolvedDocLink,
};
pub use env::{TypeBinding, TypeEnvironment};
pub use graph::connected_groups;
pub use infer::{
    pattern_interval_at, ConstraintCheckSite, Construction, ConstructionTarget,
    ContextualResolution, FieldPresence, FunctionValueCall, ImplicitCase, InferenceContext,
    LoopKey, SpreadField, SpreadSite, UnitLiteral, UnitMeaning,
};
pub use inferred::{InferredTypes, ModuleInferredTypes};
pub use semantics::{
    common_supertype, is_object_type, numeric_literal_target, resolve_type_ref_with,
    resolve_type_ref_with_seen, type_satisfies_expected,
};
pub use ty::{
    check_function_satisfies, check_function_types, display_type_pair, read_type, DeclaringOrigin,
    FunctionMismatch, FunctionParam, Interval, IntervalEnd, Occurrence, Primitive, Type,
    UnionCaseType, UnionType,
};
pub use units::{Decimal, Unit, Units};
