//! The NX value stream: a versioned binary format for changes to an NX value, and the actions a
//! host sends back.
//!
//! <para>A session is one producer talking to one host. The producer sends batches of
//! little-endian u32 cells that define strings, types and templates and change the host's value
//! by node and field; the host sends dispatch batches back. The format is specified in
//! `docs/nx-value-stream.md`.</para>
//!
//! <para>This crate holds the wire model with its encoder and structural decoder ([`wire`]), the
//! schema built from linked IR modules ([`schema`]), the host mirror that validates semantics and
//! reads values back ([`mirror`]), the positional reference producer ([`producer`]), the node id
//! allocator ([`alloc`]), the host-side dispatch encoder ([`dispatch`]) and the stream-template
//! derivation ([`templates`]).
//! </para>

pub mod alloc;
pub mod dispatch;
pub mod mirror;
pub mod producer;
pub mod schema;
pub mod templates;
pub mod wire;

pub use alloc::NodeRuns;
pub use dispatch::{encode_dispatch, HostValue};
pub use mirror::HostMirror;
pub use producer::{diff_values, DispatchOutcome, ReferenceProducer};
pub use schema::{link_order, Schema, SchemaField, SchemaType, TypeKey};
pub use wire::{decode_batch, decode_dispatch, split_batches, Batch, StreamError};

/// The README's example, compiled as a doc test.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
