//! The v3d language: source text to a signed distance field, with diagnostics an agent can act on.

pub mod diag;

pub use diag::{Diagnostic, Span};
