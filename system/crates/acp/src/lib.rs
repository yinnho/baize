//! Shared ACP v1.1 (`agent://`, mandatory TLS) protocol primitives for the `baize` monorepo.
//!
//! Consumed directly by `aginx-gateway`, `agc`, `aginx-term` (建木), and `aginx-agent`.

pub mod client;
pub mod registry;
pub mod types;
pub mod url;

#[cfg(test)]
mod golden;

pub use client::*;
pub use registry::*;
pub use types::*;
pub use url::*;
