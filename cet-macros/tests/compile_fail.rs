//! Compile-fail tests for `cet-macros`' diagnostics: each `tests/ui/*.rs`
//! is a deliberately broken call, and its `.stderr` pins rustc's output,
//! span included. The span is the point of `__error!`, and `__pattern!`'s
//! error must sit on the literal.
//!
//! To regenerate after an intentional change:
//!
//! ```text
//! TRYBUILD=overwrite cargo test -p cet-macros --test compile_fail
//! ```
//!
//! then read the diff before committing.

#[test]
fn ui() {
    trybuild::TestCases::new().compile_fail("tests/ui/*.rs");
}
