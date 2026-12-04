//! `cet::Password`, from outside the crate: it keeps any text exactly, its
//! `Debug` never shows it, and facet builds one inside a model
//! (`formoxus/CET_PLAN.md` decision F).
//!
//! What it does NOT have (no `Display`, no `Deref`, no `as_str`, no `Ord`,
//! no `Hash`) is not tested here: an absent impl fails to compile rather
//! than fails at run time.

use cet::Password;
use facet::{Facet, Partial};
use googletest::prelude::*;

fn password(text: &str) -> Password {
    Password::new(text.to_string())
}

// ── Making and reading one ───────────────────────────────────────────────

#[gtest]
fn expose_reads_back_the_text() {
    expect_that!(password("correct horse").expose(), eq("correct horse"));
}

/// No rule for what a password looks like, so nothing is refused.
#[gtest]
fn any_text_is_a_password() {
    for text in ["", "a", "🔑", "pa ss", "\t"] {
        expect_that!(password(text).expose(), eq(text));
    }
}

/// Whitespace is part of a password: `new` never trims (and formoxus's
/// field never does either).
#[gtest]
fn surrounding_whitespace_is_kept() {
    expect_that!(password("  secret \n").expose(), eq("  secret \n"));
}

// ── Debug ────────────────────────────────────────────────────────────────

#[gtest]
fn debug_hides_the_text() {
    expect_that!(
        format!("{:?}", password("hunter2")),
        eq(r#"Password("***")"#)
    );
}

/// The same whatever the password, so its length does not leak either.
#[gtest]
fn debug_is_the_same_for_every_password() {
    for text in ["", "a", "a much longer password than the others"] {
        expect_that!(format!("{:?}", password(text)), eq(r#"Password("***")"#));
    }
}

#[derive(Facet, Debug)]
struct Login {
    user: String,
    password: Password,
}

/// The point of the redaction: a model that derives `Debug` can be logged,
/// pretty-printed included.
#[gtest]
fn a_model_deriving_debug_does_not_leak_it() {
    let login = Login {
        user: "ada".to_string(),
        password: password("hunter2"),
    };
    expect_that!(format!("{login:?}"), not(contains_substring("hunter2")));
    expect_that!(format!("{login:#?}"), not(contains_substring("hunter2")));
    expect_that!(
        format!("{login:?}"),
        contains_substring(r#"password: Password("***")"#)
    );
}

// ── Equality and Clone ───────────────────────────────────────────────────

/// Plain string equality, for a form's change detection: case and
/// whitespace both count.
#[gtest]
fn equal_exactly_when_the_text_is() {
    expect_that!(password("secret"), eq(&password("secret")));
    expect_that!(password("secret"), not(eq(&password("Secret"))));
    expect_that!(password("secret"), not(eq(&password("secret "))));
}

#[gtest]
fn a_clone_is_equal() {
    let original = password("secret");
    expect_that!(original.clone(), eq(&original));
}

// ── facet ────────────────────────────────────────────────────────────────

/// Build a `Login` the way any facet consumer would (facet-json, say),
/// setting the `Password`'s one part directly, which `new` never sees.
fn build_login(text: &str) -> std::result::Result<Login, String> {
    // Each step fails with its own error type; the test only reads the text.
    fn fail(e: impl std::fmt::Display) -> String {
        e.to_string()
    }
    Partial::alloc::<Login>()
        .map_err(fail)?
        .set_field("user", "ada".to_string())
        .map_err(fail)?
        .begin_field("password")
        .map_err(fail)?
        .begin_nth_field(0)
        .map_err(fail)?
        .set(text.to_string())
        .map_err(fail)?
        .end()
        .map_err(fail)?
        .end()
        .map_err(fail)?
        .build()
        .map_err(fail)?
        .materialize()
        .map_err(fail)
}

/// No `invariants`, unlike `Email`: facet builds any text, as `new` does,
/// the empty one included.
#[gtest]
fn facet_builds_a_password_inside_a_model() {
    for text in ["hunter2", "", "  spaced  "] {
        expect_that!(
            build_login(text).map(|login| login.password.expose().to_string()),
            ok(eq(text))
        );
    }
}

/// `transparent`, so another facet consumer reads a `Password` as the
/// `String` inside it (a JSON string rather than a one-element array).
#[gtest]
fn password_is_transparent_over_a_string() {
    expect_that!(Password::SHAPE.inner, some(eq(String::SHAPE)));
}
