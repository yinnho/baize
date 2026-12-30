//! Shared ACP v1.1 (`agent://` & `agents://`) protocol primitives for the `baize` monorepo.
//!
//! Consumed directly by `aginx-gateway`, `agc`, `aginx-term` (建木), and `aginx-agent`.

pub mod client;
pub mod types;
pub mod url;

#[cfg(test)]
mod golden;

pub use client::*;
pub use types::*;
pub use url::*;
