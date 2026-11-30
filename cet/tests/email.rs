//! `cet::Email`, from outside the crate: what it accepts, what it refuses,
//! and that facet refuses a bad one too (`formoxus/CET_PLAN.md` decisions D
//! and E).
//!
//! The rule is WHATWG's "valid email address" (HTML 4.10.5.1.5), the one the
//! browser's `type=email` checks, plus SMTP's length limits, through
//! `htmlmail`. The tables below are what that rule says, so a change of
//! crate or rule that moves any of them fails here.

use std::collections::BTreeSet;

use cet::{Email, EmailError};
use facet::{Facet, Partial};
use googletest::prelude::*;

/// `n` copies of `c`.
fn run(c: char, n: usize) -> String {
    std::iter::repeat_n(c, n).collect()
}

// ── What it accepts ──────────────────────────────────────────────────────

#[gtest]
fn accepts_what_the_browser_accepts() {
    for address in [
        "ada@example.org",
        "first.last+tag@mail.example.co.uk",
        "x@localhost",
        // No dot in the domain: the browser accepts it, so `Email` does.
        "a@b",
        "1@2.3",
        "a@ex-ample.org",
        "!#$%&'*+/=?^_`{|}~-@example.org",
        // Any dots before the `@`, which RFC 5322's dot-atom forbids and
        // WHATWG allows on purpose.
        ".a@example.org",
        "a.@example.org",
        "a..b@example.org",
        // Punycode, which is what the browser sends for a Unicode domain.
        "a@xn--bcher-kva.example",
    ] {
        expect_that!(
            Email::new(address),
            ok(anything()),
            "{address:?} should be accepted"
        );
    }
}

// ── What it refuses ──────────────────────────────────────────────────────

#[gtest]
fn refuses_what_the_browser_refuses() {
    for address in [
        "",
        "nope",
        "@example.org",
        "a@",
        "a@@example.org",
        "a@b@example.org",
        "a b@example.org",
        // RFC 5322 allows these; the browser does not.
        "\"a b\"@example.org",
        "a@[192.0.2.1]",
        "Ada <ada@example.org>",
        // Non-ASCII before the `@`, and an unconverted Unicode domain.
        "jörg@example.de",
        "a@bücher.example",
        // A label starts and ends with a letter or digit.
        "a@-example.org",
        "a@example-.org",
        "a@example..org",
        "a@.example.org",
        "a@example.org.",
        "a@ex_ample.org",
    ] {
        expect_that!(
            Email::new(address),
            err(eq(&EmailError)),
            "{address:?} should be refused"
        );
    }
}

/// The browser strips the whitespace before it checks, and formoxus's field
/// trims before it calls `new`. `new` itself takes the text as it is.
#[gtest]
fn refuses_surrounding_whitespace() {
    for address in [" ada@example.org", "ada@example.org ", "ada@example.org\n"] {
        expect_that!(
            Email::new(address),
            err(eq(&EmailError)),
            "{address:?} should be refused"
        );
    }
}

// ── SMTP's length limits ─────────────────────────────────────────────────

#[gtest]
fn a_local_part_may_be_64_characters_and_no_more() {
    expect_that!(
        Email::new(&format!("{}@example.org", run('a', 64))),
        ok(anything())
    );
    expect_that!(
        Email::new(&format!("{}@example.org", run('a', 65))),
        err(eq(&EmailError))
    );
}

#[gtest]
fn a_domain_label_may_be_63_characters_and_no_more() {
    expect_that!(
        Email::new(&format!("a@{}.org", run('b', 63))),
        ok(anything())
    );
    expect_that!(
        Email::new(&format!("a@{}.org", run('b', 64))),
        err(eq(&EmailError))
    );
}

/// A domain of exactly `len` characters, made of valid labels: 63 at a time,
/// one shorter where needed so the last is never empty.
fn domain_of(len: usize) -> String {
    let mut domain = String::new();
    let mut left = len;
    while left > 63 {
        let take = if left == 64 { 62 } else { 63 };
        domain.push_str(&run('b', take));
        domain.push('.');
        left -= take + 1;
    }
    domain.push_str(&run('b', left));
    domain
}

/// `htmlmail` stops at 320 in all (64 + `@` + 255), not the 254 that
/// RFC 5321's path limit implies (decision D).
#[gtest]
fn an_address_may_be_320_characters_and_no_more() {
    let local = run('a', 64);
    let at_limit = format!("{local}@{}", domain_of(255));
    let over = format!("{local}@{}", domain_of(256));
    expect_that!(at_limit.len(), eq(320));
    expect_that!(Email::new(&at_limit), ok(anything()));
    expect_that!(over.len(), eq(321));
    // Every part of `over` is valid on its own, so only its length refuses it.
    expect_that!(Email::new(&format!("a@{}", domain_of(256))), ok(anything()));
    expect_that!(Email::new(&over), err(eq(&EmailError)));
}

// ── Reading it ───────────────────────────────────────────────────────────

#[gtest]
fn local_and_domain_split_at_the_at_sign() -> Result<()> {
    let email = Email::new("ada.lovelace@example.org")?;
    expect_that!(email.local(), eq("ada.lovelace"));
    expect_that!(email.domain(), eq("example.org"));
    // No `a` anywhere, in case a split ever looks for the wrong character.
    let email = Email::new("bob@x.io")?;
    expect_that!(email.local(), eq("bob"));
    expect_that!(email.domain(), eq("x.io"));
    Ok(())
}

#[gtest]
fn reads_back_as_typed() -> Result<()> {
    let email = Email::new("Ada@Example.org")?;
    expect_that!(email.as_str(), eq("Ada@Example.org"));
    expect_that!(email.to_string(), eq("Ada@Example.org"));
    expect_that!(email.into_string(), eq("Ada@Example.org"));
    Ok(())
}

#[gtest]
fn parses_through_from_str() -> Result<()> {
    let email: Email = "ada@example.org".parse()?;
    expect_that!(email, eq(&Email::new("ada@example.org")?));
    expect_that!("nope".parse::<Email>(), err(eq(&EmailError)));
    Ok(())
}

/// Kept as typed (decision D): no lowercasing, so case makes a different
/// `Email`.
#[gtest]
fn case_is_kept_so_it_makes_a_different_email() -> Result<()> {
    expect_that!(
        Email::new("Ada@example.org")?,
        not(eq(&Email::new("ada@example.org")?))
    );
    Ok(())
}

/// `Ord` and `Hash`, so a set of addresses works (decision E).
#[gtest]
fn a_set_of_emails_holds_each_once_in_order() -> Result<()> {
    let set: BTreeSet<Email> = ["c@x.org", "a@x.org", "c@x.org", "b@x.org"]
        .into_iter()
        .map(Email::new)
        .collect::<std::result::Result<_, _>>()?;
    expect_that!(
        set.iter().map(Email::to_string).collect::<Vec<_>>(),
        elements_are![eq("a@x.org"), eq("b@x.org"), eq("c@x.org")]
    );
    Ok(())
}

// ── The error ────────────────────────────────────────────────────────────

/// The message the user sees (decision H), word for word.
#[gtest]
fn the_error_reads_as_a_message_for_the_user() {
    expect_that!(
        EmailError.to_string(),
        eq("Enter an email address, like name@example.com.")
    );
}

#[gtest]
fn the_error_is_a_std_error() {
    let boxed: Box<dyn std::error::Error> = Box::new(EmailError);
    expect_that!(
        boxed.to_string(),
        eq("Enter an email address, like name@example.com.")
    );
}

// ── facet ────────────────────────────────────────────────────────────────

#[derive(Facet, Debug)]
struct Login {
    email: Email,
}

/// Build a `Login` the way any facet consumer would (facet-json, say),
/// setting the `Email`'s one part directly, which `new` never sees.
fn build_login(text: &str) -> std::result::Result<Login, String> {
    // Each step fails with its own error type; the test only reads the text.
    fn fail(e: impl std::fmt::Display) -> String {
        e.to_string()
    }
    Partial::alloc::<Login>()
        .map_err(fail)?
        .begin_field("email")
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

/// The `invariants` check runs whenever facet builds a value, nested ones
/// included, so no facet consumer can make a bad `Email` either.
#[gtest]
fn facet_builds_a_good_email_inside_a_model() {
    expect_that!(
        build_login("ada@example.org").map(|login| login.email),
        ok(eq(&Email::new("ada@example.org").unwrap()))
    );
}

#[gtest]
fn facet_refuses_a_bad_email_inside_a_model() {
    expect_that!(
        build_login("nope"),
        err(contains_substring("Invariant check failed for 'Email'"))
    );
}

/// `transparent`, so another facet consumer reads an `Email` as the
/// `String` inside it (a JSON string rather than a one-element array).
/// formoxus ignores this (decision W) and reads it as a built-in.
#[gtest]
fn email_is_transparent_over_a_string() {
    expect_that!(Email::SHAPE.inner, some(eq(String::SHAPE)));
}
