//! A saved value its list no longer offers (`CUSTOM_FIELDS_PLAN.md` decision
//! AW.1): someone changed the list after the model was saved, and the form is
//! now built from that model.
//!
//! The value is dropped when the form is built, never shown as a stale
//! option: its label went with the list, so only a key the user never saw is
//! left, and formoxus submits from its own state, so a value it kept would be
//! submitted and refused while the page seemed to say something else. A
//! notice says why, from the first render: on the field for `select` and
//! `radio_group`, on the set for `select_multiple` and `checkbox_multiple`,
//! since the item it was about is gone.
//!
//! The submit-time half (AW.2), a choice deleted after the page offered it,
//! is in `custom_fields.rs`, where the list is built at run time.

use super::{ONE_SAVED_CHOICE_GONE, SAVED_CHOICE_GONE, render_to_html};
use dioxus::prelude::*;
use facet::Facet;
use formoxus::prelude::*;
use googletest::prelude::*;
use std::collections::BTreeSet;

const STATES: &[(&str, &str)] = &[("AL", "Alabama"), ("AK", "Alaska")];

#[derive(Facet, Clone, Debug, PartialEq)]
struct Address {
    state: String,
}

#[derive(Facet, Clone, Debug, PartialEq)]
struct MaybeAddress {
    state: Option<String>,
}

#[derive(Facet, Clone, Debug, PartialEq)]
struct Trip {
    cities: BTreeSet<String>,
}

/// Saved when `XX` was still a state.
fn stale_address() -> Address {
    Address {
        state: "XX".to_string(),
    }
}

const EUROPE: &[(&str, &str)] = &[("paris", "Paris"), ("rome", "Rome"), ("oslo", "Oslo")];

/// Saved when the list had Atlantis (and, for `n` of 2, Lemuria) too.
fn trip_with_lost_cities(lost: &[&str]) -> Trip {
    Trip {
        cities: ["paris"]
            .iter()
            .chain(lost)
            .map(ToString::to_string)
            .collect(),
    }
}

fn select_spec() -> FormSpec<Address> {
    form! { Address { state => { widget: select, choices: STATES } } }
}

// ── The leaf choosers: select, radio_group ───────────────────────────────

#[component]
fn StaleSelect() -> Element {
    let form = use_form(|| form_for(&stale_address(), select_spec()));
    form.render(using_fns! {})
}

/// Nothing is shown as chosen: the required field gets its "Choose..."
/// placeholder, as an unanswered one does, rather than the browser falling
/// back to the first state while the form still held `XX`.
#[gtest]
fn a_select_whose_saved_value_is_gone_shows_nothing_chosen_and_says_why() {
    let html = render_to_html(StaleSelect);
    expect_that!(
        html,
        all![
            contains_substring(r#"<option value="" selected=true disabled=true"#),
            not(contains_substring(r#"value="AL" selected"#)),
            not(contains_substring(r#"value="AK" selected"#)),
            not(contains_substring("XX")),
            contains_substring(SAVED_CHOICE_GONE),
        ]
    );
}

#[component]
fn StaleRadios() -> Element {
    let form = use_form(|| {
        form_for(
            &stale_address(),
            form! { Address { state => { widget: radio_group, choices: STATES } } },
        )
    });
    form.render(using_fns! {})
}

#[gtest]
fn a_radio_group_whose_saved_value_is_gone_checks_nothing_and_says_why() {
    let html = render_to_html(StaleRadios);
    expect_that!(
        html,
        all![
            not(contains_substring("checked")),
            not(contains_substring("XX")),
            contains_substring(SAVED_CHOICE_GONE),
        ]
    );
}

/// The key is gone from what the form would send, not just from what it
/// shows: nothing is left to be submitted and refused.
#[gtest]
fn the_dropped_key_is_not_among_the_forms_values() {
    let form = form_for(&stale_address(), select_spec());
    expect_that!(
        form.collect_values()
            .get("state")
            .map(String::as_str)
            .unwrap_or_default(),
        eq("")
    );
    expect_that!(
        form.collect_values().into_values().collect::<Vec<String>>(),
        not(contains(eq("XX")))
    );
}

/// The notice is there before anything is checked, and it is the only error.
#[gtest]
fn the_notice_is_there_when_the_form_is_built() {
    let form = form_for(&stale_address(), select_spec());
    let errors = form.collect_errors();
    expect_that!(
        errors.fields.get("state"),
        some(elements_are![eq(&ValidationMessage::from(
            SAVED_CHOICE_GONE
        ))])
    );
    expect_that!(errors.fields.len(), eq(1));
    expect_that!(errors.form, is_empty());
}

/// On a required field the first check replaces the notice with the field's
/// own refusal: it is unanswered now, which the user can fix by choosing.
#[gtest]
fn on_a_required_field_the_first_check_says_it_is_unanswered() {
    let mut form = form_for(&stale_address(), select_spec());
    expect_that!(form.validate(), none());
    expect_that!(
        form.collect_errors().fields.get("state"),
        some(all![
            not(is_empty()),
            not(contains(eq(&ValidationMessage::from(SAVED_CHOICE_GONE)))),
        ])
    );
}

/// On an optional field the dropped value is `None`, which is valid: the
/// notice never blocks a submit, and is why the user is told at all, since
/// otherwise saving without looking would lose the reference silently.
#[gtest]
fn on_an_optional_field_the_value_becomes_none_and_still_says_why() {
    let mut form = form_for(
        &MaybeAddress {
            state: Some("XX".to_string()),
        },
        form! { MaybeAddress { state? => { widget: select, choices: STATES } } },
    );
    expect_that!(
        form.collect_errors().fields.get("state"),
        some(elements_are![eq(&ValidationMessage::from(
            SAVED_CHOICE_GONE
        ))])
    );
    expect_that!(form.validate(), some(eq(&MaybeAddress { state: None })));
}

/// A saved value the list still offers is untouched: no notice, and it is
/// the chosen option.
#[gtest]
fn a_saved_value_still_offered_is_kept_without_a_notice() {
    let form = form_for(
        &Address {
            state: "AK".to_string(),
        },
        select_spec(),
    );
    expect_that!(form.collect_errors().fields, is_empty());
    expect_that!(
        form.collect_values().get("state").map(String::as_str),
        some(eq("AK"))
    );
}

// ── The set choosers: select_multiple, checkbox_multiple ─────────────────

#[component]
fn StaleSelectMultiple() -> Element {
    let form = use_form(|| {
        form_for(
            &trip_with_lost_cities(&["atlantis"]),
            form! { Trip { cities => { widget: select_multiple, choices: EUROPE } } },
        )
    });
    form.render(using_fns! {})
}

#[gtest]
fn a_select_multiple_drops_the_lost_item_and_the_set_says_why() {
    let html = render_to_html(StaleSelectMultiple);
    expect_that!(
        html,
        all![
            contains_substring(r#"<option value="paris" selected=true>Paris</option>"#),
            not(contains_substring("atlantis")),
            contains_substring(ONE_SAVED_CHOICE_GONE),
        ]
    );
}

#[component]
fn StaleCheckboxes() -> Element {
    let form = use_form(|| {
        form_for(
            &trip_with_lost_cities(&["atlantis"]),
            form! { Trip { cities => { widget: checkbox_multiple, choices: EUROPE } } },
        )
    });
    form.render(using_fns! {})
}

#[gtest]
fn a_checkbox_multiple_drops_the_lost_item_and_the_set_says_why() {
    let html = render_to_html(StaleCheckboxes);
    expect_that!(
        html,
        all![
            contains_substring(r#"value="paris" checked=true"#),
            not(contains_substring("atlantis")),
            contains_substring(ONE_SAVED_CHOICE_GONE),
        ]
    );
    expect_that!(html.matches("checked=true").count(), eq(1));
}

/// What is left validates as the set without the lost item, and checking
/// clears the notice, which was only ever news.
#[gtest]
fn the_set_that_is_left_validates() {
    let mut form = form_for(
        &trip_with_lost_cities(&["atlantis"]),
        form! { Trip { cities => { widget: checkbox_multiple, choices: EUROPE } } },
    );
    expect_that!(
        form.collect_errors().fields.get("cities"),
        some(elements_are![eq(&ValidationMessage::from(
            ONE_SAVED_CHOICE_GONE
        ))])
    );
    expect_that!(form.validate(), some(eq(&trip_with_lost_cities(&[]))));
    expect_that!(form.collect_errors().fields, is_empty());
}

/// Two lost items are counted in one notice, not two.
#[gtest]
fn two_lost_items_are_counted_in_one_notice() {
    let form = form_for(
        &trip_with_lost_cities(&["atlantis", "lemuria"]),
        form! { Trip { cities => { widget: checkbox_multiple, choices: EUROPE } } },
    );
    expect_that!(
        form.collect_errors().fields.get("cities"),
        some(elements_are![eq(&ValidationMessage::from(
            "2 of your saved choices are no longer available. They have been removed from the \
             set."
        ))])
    );
}

/// The items that are kept have gapless keys, so the first render shows what
/// will be saved (`SETS_PLAN.md` 5c): `atlantis` sorts between the two, and
/// leaves no hole where it was.
#[gtest]
fn the_kept_items_keys_have_no_gap() {
    let form = form_for(
        &Trip {
            cities: ["atlantis", "oslo", "paris"]
                .map(ToString::to_string)
                .into(),
        },
        form! { Trip { cities => { widget: checkbox_multiple, choices: EUROPE } } },
    );
    expect_that!(
        form.collect_values().get("cities").map(String::as_str),
        some(eq("#0,#1"))
    );
}
