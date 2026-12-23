//! The v3d language: source text to a signed distance field, with diagnostics an agent can act on.

mod ast;
pub mod builtins;
pub mod diag;
mod docs;
mod eval;
mod lexer;
mod parser;
mod suggest;
mod value;

pub use diag::{Diagnostic, Span};
pub use docs::reference_markdown;
pub use eval::{compile, Program};

/// Diagnostics only: empty when the source compiles.
pub fn check(src: &str) -> Vec<Diagnostic> {
    compile(src).err().unwrap_or_default()
}
