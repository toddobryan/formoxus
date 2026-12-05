//! `__pattern!` hands back a valid pattern's literal unchanged, however it
//! arrives. The refusals, and where they point, are pinned by the goldens in
//! `tests/ui/`.
use googletest::prelude::*;

/// How `cet::__attr!` calls it: the value captured as a fragment, which a
/// `macro_rules!` passes on inside a group with no delimiters.
macro_rules! through_a_literal_fragment {
    ($v:literal) => {
        cet_macros::__pattern!($v)
    };
}

macro_rules! through_an_expr_fragment {
    ($v:expr) => {
        cet_macros::__pattern!($v)
    };
}

#[gtest]
fn a_valid_pattern_comes_back_as_written() {
    const PATTERN: &str = cet_macros::__pattern!("[a-z]+");
    expect_that!(PATTERN, eq("[a-z]+"));
}

#[gtest]
fn a_raw_string_keeps_its_backslashes() {
    const PATTERN: &str = cet_macros::__pattern!(r"\d{3}-\d{4}");
    expect_that!(PATTERN, eq(r"\d{3}-\d{4}"));
}

#[gtest]
fn an_escaped_string_is_checked_by_its_value() {
    const PATTERN: &str = cet_macros::__pattern!("\\d+");
    expect_that!(PATTERN, eq(r"\d+"));
}

#[gtest]
fn a_literal_fragment_from_a_macro_rules_is_unwrapped() {
    const PATTERN: &str = through_a_literal_fragment!("[0-9]+");
    expect_that!(PATTERN, eq("[0-9]+"));
}

#[gtest]
fn an_expr_fragment_from_a_macro_rules_is_unwrapped() {
    const PATTERN: &str = through_an_expr_fragment!("[0-9]+");
    expect_that!(PATTERN, eq("[0-9]+"));
}
