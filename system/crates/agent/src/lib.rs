//! aginx-agent — L1 native Agent kernel for baize (NATIVE-AGENT.md).
//!
//! Holds the ReAct loop, structured `/home/sessions/` storage, native
//! sandboxed file/knowledge tools + sanitized `bash`, and the unified
//! UDS NDJSON server consumed by Phone Shell, Terminal Shell, and channels.

pub mod api_leg;
pub mod brain;
pub mod dy_tools;
pub mod evolve;
pub mod experience;
pub mod gzh_tools;
pub mod harness;
pub mod knowledge;
pub mod loop_runner;
pub mod mail_tools;
pub mod pulse;
pub mod research;
pub mod serve;
pub mod session;
pub mod shell;
pub mod shop_tools;
pub mod tools;
pub mod ui;
pub mod workspace;
