//! Authentication module
//!
//! Two-level auth:
//! - Binding: exclusive, full permissions (device pairing)
//! - Authorization: multiple clients, restricted permissions (JWT-based)

pub mod jwt;
pub mod manager;

pub use jwt::*;
pub use manager::*;

/// Auth level after successful authentication
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthLevel {
    /// Bound device — full permissions (verified via pairing token)
    Bound,
    /// Public-mode blanket grant — NOT a real credential. Carries no
    /// owner authority: admin methods reject it, principal = anon.
    /// Exists so loopback-local anonymous bridges can prompt agents
    /// through the roster ACL without impersonating the owner.
    PseudoBound,
    /// Authorized client — restricted by claims
    Authorized(AuthorizedClient),
}
