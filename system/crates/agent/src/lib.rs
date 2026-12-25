//! aginx-agent — L1 native Agent kernel for baize (NATIVE-AGENT.md).
//!
//! Holds the ReAct loop, structured `/home/sessions/` storage, native
//! sandboxed tools (direct-linked `aginx-file` / `aginx-mem` + sanitized
//! `bash`), and the unified UDS NDJSON server consumed by Phone Shell,
//! Terminal Shell, and channels.

pub mod api_leg;
pub mod brain;
pub mod evolve;
pub mod experience;
pub mod harness;
pub mod loop_runner;
pub mod research;
pub mod serve;
pub mod session;
pub mod shell;
pub mod tools;
pub mod ui;
pub mod workspace;
