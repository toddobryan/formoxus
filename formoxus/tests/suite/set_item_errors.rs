//! An error on ONE item of a set, named by its value, `path!(Model.set[= v])`,
//! or by its index, `path!(Model.set[i])`.
//!
//! A set's items are unique by value, so a value names one. An index names
//! one too, for any item type, but a set's order in the model need not be the
//! order it is shown in, so it counts in the order the validator iterates the
//! instance formoxus handed it (decision AR, the last section). The cases are
//! a dev's own checks the field cannot make itself, such as a choice that
//! stopped being legal, a retired tag, or a day with no room. (A value
//! outside a set's static `choices:` is refused by the field; see that
//! section.)

use super::{ONE_SAVED_CHOICE_GONE, render_to_html};
use dioxus::prelude::*;
use facet::Facet;
use formoxus::nodes::{Edit, ItemValue};
use formoxus::path::NodePath;
use formoxus::prelude::*;
use googletest::prelude::*;
use std::cmp::Ordering;
use std::collections::{BTreeSet, HashSet};

#[derive(Facet, Clone, Debug, PartialEq)]
struct Post {
    tags: BTreeSet<String>,
}

fn post(tags: &[&str]) -> Post {
    Post {
        tags: tags.iter().map(ToString::to_string).collect(),
    }
}

/// Tags that have been retired since they were added: a list from somewhere
/// the field cannot see, such as a database.
fn no_retired_tags(p: &Post) -> Vec<ValidationError<Post>> {
    const RETIRED: &[&str] = &["perl", "cobol"];
    p.tags
        .iter()
        .filter(|tag| RETIRED.contains(&tag.as_str()))
        .map(|tag| ValidationError::at(path!(Post.tags[= tag]), format!("“{tag}” is retired.")))
        .collect()
}

fn validated(model: &Post) -> FormState<Post> {
    let mut form = form_for(model, FormSpec::default().with_validator(no_retired_tags));
    expect_that!(form.validate(), none());
    form
}

#[gtest]
fn a_validator_puts_its_error_on_the_item_with_that_value() {
    let form = validated(&post(&["go", "perl", "rust"]));
    let errors = form.collect_errors();
    expect_that!(errors.form, is_empty());
    // Sorted: go #0, perl #1, rust #2.
    expect_that!(
        errors.fields.get("tags.#1"),
        some(elements_are![eq(&ValidationMessage::from(
            "“perl” is retired."
        ))])
    );
    expect_that!(errors.fields.len(), eq(1));
}

/// Keys and places both move as items come and go; the value finds the item
/// wherever it now is.
#[gtest]
fn the_value_finds_its_item_after_adds_and_removes() {
    let mut form = form_for(
        &post(&["go", "rust"]),
        FormSpec::default().with_validator(no_retired_tags),
    );
    form.edit(&Edit::RemoveItem {
        path: NodePath::new("tags"),
        index: 0,
    })
    .expect("go is item 0");
    form.edit(&Edit::AddItem {
        path: NodePath::new("tags"),
        before: None,
        value: Some(ItemValue::new("cobol".to_string())),
    })
    .expect("cobol is a new tag");
    expect_that!(form.validate(), none());
    let keyed: Vec<String> = form
        .collect_errors()
        .fields
        .keys()
        .map(ToString::to_string)
        .collect();
    let added = form
        .collect_values()
        .into_iter()
        .find(|(_, value)| value == "cobol")
        .map(|(path, _)| path)
        .expect("cobol is an item");
    expect_that!(keyed, elements_are![eq(added.as_str())]);
}

/// Shown beside the item, as any of its errors is.
#[component]
fn RetiredTag() -> Element {
    let form = use_form(|| {
        form_for(
            &post(&["go", "perl", "rust"]),
            FormSpec::default().with_validator(no_retired_tags),
        )
    });
    use_hook(|| form.validate());
    form.render(using_fns! {})
}

#[gtest]
fn the_error_renders_beside_its_item() {
    let html = render_to_html(RetiredTag);
    let item = html
        .find(r#"<li class="fx-set-item">perl"#)
        .expect("perl renders");
    let message = html.find("“perl” is retired.").expect("the error renders");
    let next = html
        .find(r#"<li class="fx-set-item">rust"#)
        .expect("rust renders");
    expect_that!(item < message && message < next, eq(true));
}

/// A value no item holds names nothing: the message is kept, with the form's.
#[gtest]
fn a_value_no_item_holds_becomes_a_form_error() {
    fn about_java(_: &Post) -> Vec<ValidationError<Post>> {
        vec![ValidationError::at(
            path!(Post.tags[= "java"]),
            "No java here.",
        )]
    }
    let mut form = form_for(
        &post(&["go"]),
        FormSpec::default().with_validator(about_java),
    );
    expect_that!(form.validate(), none());
    let errors = form.collect_errors();
    expect_that!(errors.fields, is_empty());
    expect_that!(
        errors.form_messages(),
        elements_are![contains_substring("No java here.")]
    );
}

/// A server's verdict on one item, and read back by the same path.
#[gtest]
fn a_server_can_reject_one_set_item_by_value() {
    let model = post(&["go", "perl"]);
    let wire = WireForm::from_model(&model, FormSpec::default());
    let submission =
        Submission::accept(FormSpec::default(), wire.values()).expect("the post is valid");
    let rejected = submission.reject_field(&path!(Post.tags[= "perl"]), "Not allowed here.");
    expect_that!(
        rejected.error_messages_at(&path!(Post.tags[= "perl"])),
        elements_are![eq("Not allowed here.")]
    );
    expect_that!(
        rejected.error_messages_at(&path!(Post.tags[= "go"])),
        is_empty()
    );
}

// ── Other kinds of item ──────────────────────────────────────────────────
//
// A value's text has to be the one its item writes, which differs by kind:
// a unit enum writes its variant's name, a newtype its inner value.

#[derive(Facet, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
enum Weekday {
    Monday,
    Wednesday,
    Friday,
}

#[derive(Facet, Clone, Debug, PartialEq)]
struct Meeting {
    days: BTreeSet<Weekday>,
}

#[gtest]
fn a_unit_enum_item_is_found_by_its_variant() {
    fn not_on_friday(m: &Meeting) -> Vec<ValidationError<Meeting>> {
        m.days
            .iter()
            .filter(|day| **day == Weekday::Friday)
            .map(|day| ValidationError::at(path!(Meeting.days[= day]), "No room on Fridays."))
            .collect()
    }
    let meeting = Meeting {
        days: [Weekday::Monday, Weekday::Friday].into(),
    };
    let mut form = form_for(
        &meeting,
        form! { Meeting { days => { sort_by: Weekday::cmp } } }.with_validator(not_on_friday),
    );
    expect_that!(form.validate(), none());
    expect_that!(
        form.collect_errors().fields.get("days.#1"),
        some(elements_are![eq(&ValidationMessage::from(
            "No room on Fridays."
        ))])
    );
}

#[derive(Facet, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Tag(String);

// This module's types (`CUSTOM_FIELDS_PLAN.md` decision AB): its forms
// read them through `FormoxusTypes`, and a spec built by hand takes them
// with `with_types`. Nothing is installed.
formoxus::types! {
    struct SetItemTypes;
    Tag => newtype String,
}
use SetItemTypes as FormoxusTypes;

#[derive(Facet, Clone, Debug, PartialEq)]
struct Shelf {
    labels: HashSet<Tag>,
}

/// A `HashSet` too, which has no order of its own at all.
#[gtest]
fn a_newtype_item_is_found_by_its_inner_value() {
    fn no_empty_shelf(s: &Shelf) -> Vec<ValidationError<Shelf>> {
        let old = Tag("old".to_string());
        if s.labels.contains(&old) {
            vec![ValidationError::at(
                path!(Shelf.labels[= &old]),
                "Relabel it.",
            )]
        } else {
            Vec::new()
        }
    }
    let shelf = Shelf {
        labels: [Tag("new".to_string()), Tag("old".to_string())].into(),
    };
    let mut form = form_for(
        &shelf,
        form! { Shelf { labels => { sort_by: Tag::cmp } } }.with_validator(no_empty_shelf),
    );
    expect_that!(form.validate(), none());
    let errors = form.collect_errors();
    let at = form
        .collect_values()
        .into_iter()
        .find(|(_, value)| value == "old")
        .map(|(path, _)| path)
        .expect("old is an item");
    expect_that!(
        errors.fields.get(&at),
        some(elements_are![eq(&ValidationMessage::from("Relabel it."))])
    );
}

// ── Static choices need none of this ─────────────────────────────────────

const CITIES: &[(&str, &str)] = &[("BOS", "Boston"), ("ORD", "Chicago")];

#[derive(Facet, Clone, Debug, PartialEq)]
struct Picked {
    cities: BTreeSet<String>,
}

/// A saved item that is no longer one of the set's `choices:` is dropped when
/// the form is built (decision AW.1), and the set says so: on the set, since
/// the item is gone. What is left is a set the user can submit.
#[gtest]
fn a_saved_item_outside_the_choices_is_dropped_with_a_notice_on_the_set() {
    let picked = Picked {
        cities: ["BOS", "XXX"].map(String::from).into(),
    };
    let mut form = form_for(
        &picked,
        form! { Picked { cities[] => { widget: select, choices: CITIES } } },
    );
    let errors = form.collect_errors();
    expect_that!(
        errors.fields.get("cities"),
        some(elements_are![eq(&ValidationMessage::from(
            ONE_SAVED_CHOICE_GONE
        ))])
    );
    expect_that!(errors.fields.len(), eq(1), "nothing left at an item's path");
    expect_that!(
        form.validate(),
        some(eq(&Picked {
            cities: ["BOS"].map(String::from).into(),
        }))
    );
}

// ── By index, in the validator's own order (decision AR) ─────────────────
//
// `[i]` counts the items as the validator iterates them, in the instance
// formoxus built and handed it, which formoxus records as it builds it
// (`CUSTOM_FIELDS_PLAN.md` 12.3). Every crew here is SHOWN by rank, highest
// first (bob #0, cy #1, ada #2), while a `BTreeSet` iterates by `Ord`, which
// is by name (ada, bob, cy): so an index counted in shown order names the
// wrong member, and these fail until the recording exists.

/// Ordered by name first, as the derive orders by field.
#[derive(Facet, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Member {
    name: String,
    rank: u8,
}

fn member(name: &str, rank: u8) -> Member {
    Member {
        name: name.to_string(),
        rank,
    }
}

fn by_rank(a: &Member, b: &Member) -> Ordering {
    b.rank.cmp(&a.rank)
}

#[derive(Facet, Clone, Debug, PartialEq)]
struct Crew {
    members: BTreeSet<Member>,
}

fn crew() -> Crew {
    Crew {
        members: [member("ada", 1), member("bob", 3), member("cy", 2)]
            .into_iter()
            .collect(),
    }
}

/// Ada is on leave: found by iterating, as a validator does, and named by
/// her position in that iteration.
fn ada_on_leave(c: &Crew) -> Vec<ValidationError<Crew>> {
    c.members
        .iter()
        .enumerate()
        .filter(|(_, m)| m.name == "ada")
        .map(|(i, _)| ValidationError::at(path!(Crew.members[i].name), "Ada is on leave."))
        .collect()
}

fn crew_spec() -> FormSpec<Crew> {
    form! { Crew { members => { sort_by: by_rank } } }
}

fn on_leave() -> ValidationMessage {
    ValidationMessage::from("Ada is on leave.")
}

/// In the browser: `validate` builds the model, then runs the validator over
/// that instance.
#[gtest]
fn an_index_into_a_btree_set_counts_in_its_iteration_order() {
    let mut form = form_for(&crew(), crew_spec().with_validator(ada_on_leave));
    expect_that!(form.validate(), none());
    let errors = form.collect_errors();
    expect_that!(
        errors.fields.get("members.#2.name"),
        some(elements_are![eq(&on_leave())])
    );
    expect_that!(errors.fields.len(), eq(1));
    expect_that!(errors.form, is_empty());
}

/// On the server: `Submission::accept` builds the model from the wire, and
/// the validator iterates that one.
#[gtest]
fn an_index_into_a_set_lands_on_its_item_in_submission_accept() {
    let wire = WireForm::from_model(&crew(), crew_spec());
    let refused = Submission::accept(crew_spec().with_validator(ada_on_leave), wire.values())
        .expect_err("ada is on leave");
    expect_that!(
        refused.fields.get("members.#2.name"),
        some(elements_are![eq(&on_leave())])
    );
    expect_that!(refused.fields.len(), eq(1));
}

/// An index may end the path, naming the item itself.
#[gtest]
fn an_index_may_name_the_whole_set_item() {
    fn ada_is_whole(c: &Crew) -> Vec<ValidationError<Crew>> {
        let i = c
            .members
            .iter()
            .position(|m| m.name == "ada")
            .expect("ada is in the crew");
        vec![ValidationError::at(
            path!(Crew.members[i]),
            "Ada is on leave.",
        )]
    }
    let mut form = form_for(&crew(), crew_spec().with_validator(ada_is_whole));
    expect_that!(form.validate(), none());
    expect_that!(
        form.collect_errors().fields.get("members.#2"),
        some(elements_are![eq(&on_leave())])
    );
}

/// A `HashSet` iterates in an order of its own, which the recording follows
/// whatever it is. Six members, two flagged, so an index counted in shown
/// order is unlikely to land right by chance.
#[derive(Facet, Clone, Debug, PartialEq)]
struct Squad {
    members: HashSet<Member>,
}

fn squad_spec() -> FormSpec<Squad> {
    form! { Squad { members => { sort_by: by_rank } } }
}

fn odd_ranks_on_leave(s: &Squad) -> Vec<ValidationError<Squad>> {
    s.members
        .iter()
        .enumerate()
        .filter(|(_, m)| m.rank % 2 == 1)
        .map(|(i, m)| {
            ValidationError::at(
                path!(Squad.members[i].name),
                format!("{} is on leave.", m.name),
            )
        })
        .collect()
}

#[gtest]
fn an_index_into_a_hash_set_counts_in_its_iteration_order() {
    let squad = Squad {
        members: [6, 5, 4, 3, 2, 1]
            .map(|rank| member(&format!("m{rank}"), rank))
            .into_iter()
            .collect(),
    };
    let mut form = form_for(&squad, squad_spec().with_validator(odd_ranks_on_leave));
    expect_that!(form.validate(), none());
    // Shown by rank, highest first: m6 #0, m5 #1, … m1 #5.
    let errors = form.collect_errors();
    for (key, name) in [("#1", "m5"), ("#3", "m3"), ("#5", "m1")] {
        expect_that!(
            errors.fields.get(format!("members.{key}.name").as_str()),
            some(elements_are![eq(&ValidationMessage::from(format!(
                "{name} is on leave."
            )))]),
            "{name}"
        );
    }
    expect_that!(errors.fields.len(), eq(3));
}

/// A set inside a list item counts too: each item's set is recorded under
/// that item's key.
#[derive(Facet, Clone, Debug, PartialEq)]
struct Fleet {
    crews: Vec<Crew>,
}

#[gtest]
fn an_index_into_a_set_inside_a_list_item_counts_in_that_sets_order() {
    fn ada_on_leave_in_the_second_crew(f: &Fleet) -> Vec<ValidationError<Fleet>> {
        let i = f.crews[1]
            .members
            .iter()
            .position(|m| m.name == "ada")
            .expect("ada is in the second crew");
        vec![ValidationError::at(
            path!(Fleet.crews[1].members[i].name),
            "Ada is on leave.",
        )]
    }
    let fleet = Fleet {
        crews: vec![crew(), crew()],
    };
    let mut form = form_for(
        &fleet,
        form! { Fleet { crews[].members => { sort_by: by_rank } } }
            .with_validator(ada_on_leave_in_the_second_crew),
    );
    expect_that!(form.validate(), none());
    let errors = form.collect_errors();
    expect_that!(
        errors.fields.get("crews.#1.members.#2.name"),
        some(elements_are![eq(&on_leave())])
    );
    expect_that!(errors.fields.len(), eq(1));
}

/// A server that iterates the accepted model and rejects one member by index
/// names the item the form shows, as a validator does.
#[gtest]
fn a_server_can_reject_one_set_item_by_index() {
    let wire = WireForm::from_model(&crew(), crew_spec());
    let submission = Submission::accept(crew_spec(), wire.values()).expect("the crew is valid");
    let i = submission
        .model()
        .members
        .iter()
        .position(|m| m.name == "ada")
        .expect("ada is in the crew");
    let rejected = submission.reject_field(&path!(Crew.members[i].name), "Ada is on leave.");
    expect_that!(
        rejected.errors().fields.get("members.#2.name"),
        some(elements_are![eq(&on_leave())])
    );
}

/// A set of scalars, through their default order: shown sorted, iterated in
/// the `HashSet`'s own order.
#[derive(Facet, Clone, Debug, PartialEq)]
struct Words {
    words: HashSet<String>,
}

#[gtest]
fn an_index_into_a_hash_set_of_strings_counts_in_its_iteration_order() {
    fn no_b_d_or_f(w: &Words) -> Vec<ValidationError<Words>> {
        w.words
            .iter()
            .enumerate()
            .filter(|(_, word)| ["b", "d", "f"].contains(&word.as_str()))
            .map(|(i, word)| ValidationError::at(path!(Words.words[i]), format!("Not {word}.")))
            .collect()
    }
    let words = Words {
        words: ["a", "b", "c", "d", "e", "f"]
            .map(ToString::to_string)
            .into(),
    };
    let mut form = form_for(&words, FormSpec::default().with_validator(no_b_d_or_f));
    expect_that!(form.validate(), none());
    let errors = form.collect_errors();
    for (key, word) in [("#1", "b"), ("#3", "d"), ("#5", "f")] {
        expect_that!(
            errors.fields.get(format!("words.{key}").as_str()),
            some(elements_are![eq(&ValidationMessage::from(format!(
                "Not {word}."
            )))]),
            "{word}"
        );
    }
    expect_that!(errors.fields.len(), eq(3));
}

/// A set of a unit enum, through its declared order: shown Monday,
/// Wednesday, Friday, iterated in the `HashSet`'s own order.
#[derive(Facet, Clone, Debug, PartialEq)]
struct Rota {
    days: HashSet<Weekday>,
}

#[gtest]
fn an_index_into_a_hash_set_of_a_unit_enum_counts_in_its_iteration_order() {
    fn not_on_friday(r: &Rota) -> Vec<ValidationError<Rota>> {
        r.days
            .iter()
            .enumerate()
            .filter(|(_, day)| **day == Weekday::Friday)
            .map(|(i, _)| ValidationError::at(path!(Rota.days[i]), "No room on Fridays."))
            .collect()
    }
    let rota = Rota {
        days: [Weekday::Monday, Weekday::Wednesday, Weekday::Friday].into(),
    };
    let mut form = form_for(&rota, FormSpec::default().with_validator(not_on_friday));
    expect_that!(form.validate(), none());
    expect_that!(
        form.collect_errors().fields.get("days.#2"),
        some(elements_are![eq(&ValidationMessage::from(
            "No room on Fridays."
        ))])
    );
}

/// A set inside an `Option` counts the same.
#[derive(Facet, Clone, Debug, PartialEq)]
struct Roster {
    reserve: Option<BTreeSet<Member>>,
}

#[gtest]
fn an_index_into_a_set_inside_an_option_counts_in_its_iteration_order() {
    fn ada_on_leave_in_reserve(r: &Roster) -> Vec<ValidationError<Roster>> {
        let reserve = r.reserve.as_ref().expect("the reserve is filled");
        let i = reserve
            .iter()
            .position(|m| m.name == "ada")
            .expect("ada is in reserve");
        vec![ValidationError::at(
            path!(Roster.reserve?[i].name),
            "Ada is on leave.",
        )]
    }
    let roster = Roster {
        reserve: Some(crew().members),
    };
    let mut form = form_for(
        &roster,
        form! { Roster { reserve? => { sort_by: by_rank } } }
            .with_validator(ada_on_leave_in_reserve),
    );
    expect_that!(form.validate(), none());
    expect_that!(
        form.collect_errors().fields.get("reserve.#2.name"),
        some(elements_are![eq(&on_leave())])
    );
}

/// A set inside an enum's chosen variant counts the same.
#[derive(Facet, Clone, Debug, PartialEq)]
#[repr(u8)]
enum Duty {
    Crewed { members: BTreeSet<Member> },
    Idle,
}

#[derive(Facet, Clone, Debug, PartialEq)]
struct Ship {
    duty: Duty,
}

#[gtest]
fn an_index_into_a_set_inside_a_variant_counts_in_its_iteration_order() {
    fn ada_on_leave_aboard(s: &Ship) -> Vec<ValidationError<Ship>> {
        let Duty::Crewed { members } = &s.duty else {
            return Vec::new();
        };
        let i = members
            .iter()
            .position(|m| m.name == "ada")
            .expect("ada is aboard");
        vec![ValidationError::at(
            path!(Ship.duty.$Duty::Crewed.members[i].name),
            "Ada is on leave.",
        )]
    }
    let ship = Ship {
        duty: Duty::Crewed {
            members: crew().members,
        },
    };
    let mut form = form_for(
        &ship,
        form! { Ship { duty.$Duty::Crewed.members => { sort_by: by_rank } } }
            .with_validator(ada_on_leave_aboard),
    );
    expect_that!(form.validate(), none());
    expect_that!(
        form.collect_errors()
            .fields
            .get("duty.$Crewed.members.#2.name"),
        some(elements_are![eq(&on_leave())])
    );
}
