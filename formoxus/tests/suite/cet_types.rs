//! `cet`'s types as built-ins (`cet`'s `CET_PLAN.md`): a model holding a
//! `cet::Email` or a `cet::Password` becomes a form with nothing listed.
//!
//! An `Email` renders an `email` input, is trimmed, and is read with
//! `Email::new`, so it refuses what the browser refuses, with `EmailError`'s
//! message (decisions D and H). A `Password` renders a `password` input, is
//! never trimmed whatever the widget, and is never written back into a page
//! (decision G). Both take a `String`'s lengths and pattern, and both work as
//! an `Option`, a list item and a set item.

use cet::{Email, Password};
use dioxus::prelude::*;
use facet::Facet;
use formoxus::FormoxusTypes;
use formoxus::path::NodePath;
use formoxus::stores::ValuesByPath;
use formoxus::{
    FormSpec, FormState, Submission, ValidationMessage, WireForm, empty_form, form, form_for,
    use_form, using_fns,
};
use googletest::prelude::*;
use std::collections::BTreeSet;

use super::{across_the_wire, render_to_html};

const EMAIL_MESSAGE: &str = "Enter an email address, like name@example.com.";

fn email(text: &str) -> Email {
    Email::new(text).expect("a valid address")
}

fn password(text: &str) -> Password {
    Password::new(text.to_string())
}

/// Raw text by path: what a browser sends and the server reads.
fn raw(pairs: &[(&str, &str)]) -> ValuesByPath {
    pairs
        .iter()
        .map(|(path, value)| (NodePath::new(*path), (*value).to_string()))
        .collect()
}

fn read<T>(spec: FormSpec<T>, pairs: &[(&str, &str)]) -> FormState<T>
where
    T: Clone + std::fmt::Debug + PartialEq + Facet<'static>,
{
    let mut form = empty_form(spec);
    form.distribute_values(&raw(pairs));
    form
}

fn messages(text: &str) -> Vec<ValidationMessage> {
    vec![ValidationMessage::from(text)]
}

#[derive(Facet, Clone, Debug, PartialEq)]
struct Login {
    email: Email,
    password: Password,
}

fn login() -> Login {
    Login {
        email: email("ada@example.org"),
        password: password("hunter2"),
    }
}

// ── Rendering ────────────────────────────────────────────────────────────

#[gtest]
fn each_renders_its_own_input_with_nothing_listed() {
    #[component]
    fn App() -> Element {
        let form = use_form(|| empty_form(form! { Login {} }));
        form.render(using_fns! {})
    }
    let html = render_to_html(App);
    expect_that!(html, contains_substring(r#"type="email""#));
    expect_that!(html, contains_substring(r#"type="password""#));
}

/// `max_length` and `min_length` are a `String`'s settings, checked by
/// `form!` at compile time as on a `String`, and sent to the browser too.
#[gtest]
fn a_strings_settings_reach_the_browser() {
    #[component]
    fn App() -> Element {
        let form = use_form(|| {
            empty_form(form! {
                Login {
                    email => { max_length: 40 },
                    password => { min_length: 12 },
                }
            })
        });
        form.render(using_fns! {})
    }
    let html = render_to_html(App);
    expect_that!(html, contains_substring("maxlength=40"));
    expect_that!(html, contains_substring("minlength=12"));
}

// ── Email ────────────────────────────────────────────────────────────────

#[gtest]
fn a_valid_address_is_read() {
    let mut form = read(
        form! { Login {} },
        &[("email", "ada@example.org"), ("password", "hunter2")],
    );
    expect_that!(form.validate(), some(eq(&login())));
}

/// The browser strips an `email` input's value before it checks it, so the
/// field trims too; `Email::new` alone would refuse the spaces.
#[gtest]
fn an_address_is_trimmed() {
    let mut form = read(
        form! { Login {} },
        &[("email", "  ada@example.org \t"), ("password", "hunter2")],
    );
    expect_that!(
        form.validate().map(|login| login.email),
        some(eq(&email("ada@example.org")))
    );
}

#[gtest]
fn a_bad_address_is_refused_with_the_message() {
    let mut form = read(
        form! { Login {} },
        &[("email", "nope"), ("password", "hunter2")],
    );
    expect_that!(form.validate(), none());
    expect_that!(
        form.collect_errors().fields.get("email"),
        some(eq(&messages(EMAIL_MESSAGE)))
    );
}

/// What the browser would block, the server refuses too, for a request that
/// skipped it.
#[gtest]
fn the_server_refuses_a_bad_address_too() {
    let refused = Submission::accept(
        form! { Login {} },
        &raw(&[("email", "a@b@c"), ("password", "hunter2")]),
    )
    .expect_err("a bad address is refused on the server");
    expect_that!(
        refused.fields.get("email"),
        some(eq(&messages(EMAIL_MESSAGE)))
    );
}

#[gtest]
fn an_empty_address_is_required_not_invalid() {
    let mut form = read(
        form! { Login {} },
        &[("email", "   "), ("password", "hunter2")],
    );
    expect_that!(form.validate(), none());
    expect_that!(
        form.collect_errors().fields.get("email"),
        some(eq(&messages("This field is required.")))
    );
}

/// A setting is checked on top of the address: a valid address too long for
/// `max_length` is refused with the length's message.
#[gtest]
fn a_setting_is_checked_on_a_valid_address() {
    let mut form = read(
        form! { Login { email => { max_length: 10 } } },
        &[("email", "ada@example.org"), ("password", "hunter2")],
    );
    expect_that!(form.validate(), none());
    expect_that!(
        form.collect_errors().fields.get("email"),
        some(eq(&messages("length must be at most 10")))
    );
}

// ── Password ─────────────────────────────────────────────────────────────

/// A space is part of a password, so a password of spaces is a password,
/// not a field left blank.
#[gtest]
fn a_password_is_never_trimmed() {
    for typed in [" s3cret ", "   "] {
        let mut form = read(
            form! { Login {} },
            &[("email", "ada@example.org"), ("password", typed)],
        );
        expect_that!(
            form.validate()
                .map(|login| login.password.expose().to_string()),
            some(eq(typed))
        );
    }
}

/// Trimming is the field's choice, not the widget's: under a text input a
/// `Password` still keeps its spaces (`cet`'s `CET_PLAN.md` trap 4).
#[gtest]
fn a_password_is_never_trimmed_under_another_widget() {
    let mut form = read(
        form! { Login { password => { widget: text } } },
        &[("email", "ada@example.org"), ("password", " s3cret ")],
    );
    expect_that!(
        form.validate()
            .map(|login| login.password.expose().to_string()),
        some(eq(" s3cret "))
    );
}

#[gtest]
fn a_passwords_setting_is_checked() {
    let mut form = read(
        form! { Login { password => { min_length: 12 } } },
        &[("email", "ada@example.org"), ("password", "hunter2")],
    );
    expect_that!(form.validate(), none());
    expect_that!(
        form.collect_errors().fields.get("password"),
        some(eq(&messages("length must be at least 12")))
    );
}

/// A form filled from a saved model shows its address and not its password.
#[gtest]
fn form_for_never_writes_a_password_into_the_page() {
    #[component]
    fn App() -> Element {
        let form = use_form(|| form_for(&login(), form! { Login {} }));
        form.render(using_fns! {})
    }
    let html = render_to_html(App);
    expect_that!(html, contains_substring(r#"value="ada@example.org""#));
    expect_that!(html, not(contains_substring("hunter2")));
}

/// Nor does a server's reply, which is the model's wire form. It sends the
/// password's path as `""`, not nothing, so `Form::absorb` empties a box the
/// user typed into.
#[gtest]
fn from_model_never_sends_a_password() {
    let wire = WireForm::from_model(&login(), form! { Login {} });
    expect_that!(
        wire.values().get(&NodePath::new("email")),
        some(eq("ada@example.org"))
    );
    expect_that!(wire.values().get(&NodePath::new("password")), some(eq("")));
    expect_that!(
        wire.values()
            .values()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        not(contains(eq(&"hunter2")))
    );
}

/// The cost of never refilling (decision G.1): a required password comes
/// back across the wire as missing, so it must be typed again.
#[gtest]
fn a_required_password_must_be_typed_again() {
    let refused = across_the_wire(&login()).expect_err("the password is not sent back");
    expect_that!(
        refused.fields.get("password"),
        some(eq(&messages("This field is required.")))
    );
}

#[derive(Facet, Clone, Debug, PartialEq)]
struct ChangeEmail {
    email: Email,
    /// Blank keeps the old one.
    password: Option<Password>,
}

/// An `Option<Password>` is how a model says "blank keeps the old one": it
/// comes back `None`, and the rest of the model comes back whole.
#[gtest]
fn an_optional_password_comes_back_none() {
    let model = ChangeEmail {
        email: email("ada@example.org"),
        password: Some(password("hunter2")),
    };
    expect_that!(
        across_the_wire(&model),
        ok(eq(&ChangeEmail {
            email: email("ada@example.org"),
            password: None,
        }))
    );
}

// ── Option, list and set ─────────────────────────────────────────────────

#[derive(Facet, Clone, Debug, PartialEq)]
struct Contacts {
    primary: Option<Email>,
    others: Vec<Email>,
    cc: BTreeSet<Email>,
}

#[gtest]
fn an_email_round_trips_as_an_option_a_list_item_and_a_set_item() {
    let filled = Contacts {
        primary: Some(email("ada@example.org")),
        others: vec![email("b@x.org"), email("a@x.org")],
        cc: [email("c@x.org"), email("d@x.org")].into_iter().collect(),
    };
    expect_that!(across_the_wire(&filled), ok(eq(&filled)));
    let empty = Contacts {
        primary: None,
        others: Vec::new(),
        cc: BTreeSet::new(),
    };
    expect_that!(across_the_wire(&empty), ok(eq(&empty)));
}

/// Named in `form!`, the set passes its compile-time check for an order
/// with no `sort_by`, and sorts by `Email`'s own `Ord`.
#[gtest]
fn a_set_of_emails_needs_no_sort_by() {
    let model = Contacts {
        primary: None,
        others: Vec::new(),
        cc: [email("b@x.org"), email("a@x.org")].into_iter().collect(),
    };
    let mut form = form_for(&model, form! { Contacts { cc => { label: "Copy to" } } });
    expect_that!(form.validate(), some(eq(&model)));
}

#[gtest]
fn an_empty_optional_email_is_none() {
    let mut form = read(form! { Contacts {} }, &[("primary", "  ")]);
    expect_that!(
        form.validate().map(|contacts| contacts.primary),
        some(none())
    );
}

#[gtest]
fn a_bad_list_item_is_refused_with_the_message() {
    // The list's own entry names its items' keys, as a browser sends it.
    let mut form = read(
        form! { Contacts {} },
        &[("others", "#0"), ("others.#0", "nope")],
    );
    expect_that!(form.validate(), none());
    expect_that!(
        form.collect_errors().fields.get("others.#0"),
        some(eq(&messages(EMAIL_MESSAGE)))
    );
}

// ── A type of the app's own named `Email` ────────────────────────────────

/// Only `cet::Email` is built in. A dev's own `Email` is an ordinary type,
/// listed like any other; `types!` does not mistake it for `cet`'s.
mod own_email {
    use facet::Facet;
    use formoxus::{empty_form, form};
    use googletest::prelude::*;

    #[derive(Facet, Clone, Debug, PartialEq)]
    struct Email(String);

    formoxus::types! {
        struct OwnTypes;
        Email => newtype String,
    }
    use OwnTypes as FormoxusTypes;

    #[derive(Facet, Clone, Debug, PartialEq)]
    struct Contact {
        email: Email,
    }

    /// Read as a `String`, so text `cet::Email` would refuse is accepted.
    #[gtest]
    fn is_read_through_its_own_entry() {
        let mut form = empty_form(form! { Contact {} });
        form.distribute_values(&super::raw(&[("email", "nope")]));
        expect_that!(
            form.validate(),
            some(eq(&Contact {
                email: Email("nope".to_string()),
            }))
        );
    }
}
