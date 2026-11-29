//! Newtypes: `struct Markdown(String)` and its kind.
//!
//! **No newtype is special** (`CUSTOM_FIELDS_PLAN.md` decisions N and W,
//! 2026-11-26). Formoxus does not guess that a one-field tuple struct is its
//! inner value, and ignores `#[facet(transparent)]` too: explicit
//! is less surprising. A newtype gets a field the way any type of the dev's
//! own does, and `formoxus::fields::Newtype<T, F>` makes that one line. It is
//! a `Field<Value = T>` that hands every question to an inner field `F` and
//! wraps and unwraps through facet, so the model needs nothing extra.
//!
//! Listed in this module's `types!` (decision AB) as `Note => newtype String`,
//! which builds a `Newtype<Note, F>` over the list's own field for `String`.
//! `Motto` shows the other kind of entry: a field type of the dev's own,
//! `Newtype<Motto, MottoString>`, whose `Default` carries a setting, since a
//! list has no settings of its own (decision AG).
//!
//! These pin both halves: the string-facing side behaves exactly like the
//! inner field, and the value still rebuilds as the newtype.

use super::{across_the_wire_with, panic_message, render_to_html};
use dioxus::prelude::*;
use facet::Facet;
use formoxus::attrs::{Attr, AttrValue, FieldType};
use formoxus::error::ValidationMessage;
use formoxus::field::Field;
use formoxus::field_attrs::FieldAttrs;
use formoxus::fields::{Newtype, NumberField, ScalarChoices, StringField};
use formoxus::path::NodePath;
use formoxus::prelude::*;
use formoxus::type_registry::TypeRegistry;
use formoxus::widgets::{AnyWidget, Textarea};
use futures::executor::block_on;
use googletest::prelude::*;

// This module's types (`CUSTOM_FIELDS_PLAN.md` decision AB): its forms
// read them through `FormoxusTypes`, and a spec built by hand takes them
// with `with_types`. Nothing is installed.
formoxus::types! {
    struct NewtypeTypes;
    Note => newtype String,
    Count => newtype u32,
    Motto => field Newtype<Motto, MottoString>,
    Span => field SpanField,
}
use NewtypeTypes as FormoxusTypes;

#[derive(Facet, Clone, Debug, PartialEq)]
struct Note(String);

#[derive(Facet, Clone, Debug, PartialEq)]
struct Count(u32);

#[derive(Facet, Clone, Debug, PartialEq)]
struct Doc {
    title: String,
    body: Note,
}

/// A one-field NAMED struct, registered by nothing: still a struct.
#[derive(Facet, Clone, Debug, PartialEq)]
struct Config {
    name: String,
}

#[derive(Facet, Clone, Debug, PartialEq)]
struct Settings {
    config: Config,
}

#[derive(Facet, Clone, Debug, PartialEq)]
struct Tally {
    label: String,
    count: Count,
}

/// A one-field tuple struct around something that ISN'T a scalar, registered
/// by nothing. Walked as a group it would be a fieldset at `pair.0` with no
/// label, so it is refused like any tuple struct no list holds (decision AP).
#[derive(Facet, Clone, Debug, PartialEq)]
struct Pair(Config);

#[derive(Facet, Clone, Debug, PartialEq)]
struct HasPair {
    pair: Pair,
}

fn paths_of(
    form: &FormState<impl Clone + std::fmt::Debug + PartialEq + Facet<'static>>,
) -> Vec<String> {
    form.collect_values()
        .into_iter()
        .map(|(p, _)| p.to_string())
        .collect()
}

fn value_at(
    form: &FormState<impl Clone + std::fmt::Debug + PartialEq + Facet<'static>>,
    path: &str,
) -> Option<String> {
    form.collect_values()
        .into_iter()
        .find(|(p, _)| p == path)
        .map(|(_, v)| v)
}

fn error_paths(
    form: &FormState<impl Clone + std::fmt::Debug + PartialEq + Facet<'static>>,
) -> Vec<String> {
    form.collect_errors()
        .fields
        .iter()
        .map(|(p, _)| p.to_string())
        .collect()
}

// ── A registered newtype is one leaf ─────────────────────────────────────

#[gtest]
fn a_registered_newtype_is_one_leaf_at_the_fields_own_path() {
    let form = empty_form::<Doc>(FormSpec::default().with_types(NewtypeTypes::registry()));
    expect_that!(
        paths_of(&form),
        elements_are![eq("title"), eq("body")],
        "a newtype must NOT produce `body.0`"
    );
}

#[gtest]
fn a_one_field_named_struct_is_still_a_struct() {
    // Leaf paths are the wire format, so a struct that happens to have one
    // field today must not be renamed to `config` behind the dev's back.
    let form = empty_form::<Settings>(FormSpec::default().with_types(NewtypeTypes::registry()));
    expect_that!(paths_of(&form), elements_are![eq("config.name")]);
}

// ── A tuple struct is never a group (decision AP) ────────────────────────
//
// A group needs names: each of a struct's fields is a label and a path
// segment, and a tuple's parts have neither. So any tuple struct no list
// holds is refused, whatever it wraps and however many parts it has, and a
// plain tuple is refused outright (`CUSTOM_FIELDS_PLAN.md` 12.2).

/// Around a struct, which has no field of its own: the way out is a field of
/// the dev's own, since there is no inner field to wrap.
#[gtest]
fn a_tuple_struct_around_a_struct_is_refused_naming_the_type() {
    let message = panic_message(|| {
        let _ = empty_form::<HasPair>(FormSpec::default().with_types(NewtypeTypes::registry()));
    });
    expect_that!(
        message,
        all![
            starts_with("pair: "),
            contains_substring("`Pair`"),
            contains_substring("types!"),
            contains_substring("Pair => field YourField"),
            not(contains_substring("newtype")),
            contains_substring("field:"),
        ]
    );
}

/// Two parts, no list entry.
#[derive(Facet, Clone, Debug, PartialEq)]
struct Couple(u8, u8);

#[derive(Facet, Clone, Debug, PartialEq)]
struct Dance {
    couple: Couple,
}

#[gtest]
fn a_tuple_struct_of_several_parts_is_refused_naming_the_type() {
    let message = panic_message(|| {
        let _ = empty_form::<Dance>(FormSpec::default().with_types(NewtypeTypes::registry()));
    });
    expect_that!(
        message,
        all![
            starts_with("couple: "),
            contains_substring("`Couple`"),
            contains_substring("Couple => field YourField"),
            not(contains_substring("newtype")),
        ]
    );
}

/// A plain tuple has no name to list, so the way out is to give it one.
#[derive(Facet, Clone, Debug, PartialEq)]
struct Plot {
    point: (u8, u8),
}

#[gtest]
fn a_plain_tuple_is_refused_saying_to_declare_a_tuple_struct() {
    let message = panic_message(|| {
        let _ = empty_form::<Plot>(FormSpec::default().with_types(NewtypeTypes::registry()));
    });
    expect_that!(
        message,
        all![
            starts_with("point: "),
            contains_substring("(u8, u8)"),
            contains_substring("tuple struct"),
            contains_substring("types!"),
        ]
    );
}

/// A path into a tuple struct's part names something that is never built,
/// so it is refused where the spec is written, as a path into a listed
/// type's fields is, rather than silently lost.
#[gtest]
fn a_path_into_a_tuple_structs_part_is_refused() {
    let message = panic_message(|| {
        let _ = FormSpec::<Dance>::default().with_label(&path!(Dance.couple.0), "Lead");
    });
    expect_that!(
        message,
        all![contains_substring("couple"), contains_substring("`Couple`")]
    );
}

/// The way in: listed with a field of the dev's own, a tuple struct of any
/// arity is one value, a leaf, read and written as its field's text.
#[derive(Facet, Clone, Debug, PartialEq)]
struct Span(u8, u8);

#[derive(Clone, Debug, Default, PartialEq)]
struct SpanField;

impl Field for SpanField {
    type Value = Span;
    type Context = ();
    const KIND: FieldType = FieldType::Text;

    fn parse(&self, raw: &str) -> std::result::Result<Span, ValidationMessage> {
        let (from, to) = raw
            .split_once('-')
            .ok_or_else(|| ValidationMessage::from("Write it as from-to."))?;
        let number = |part: &str| {
            part.trim()
                .parse()
                .map_err(|_| ValidationMessage::from("Each end is a number."))
        };
        Ok(Span(number(from)?, number(to)?))
    }

    fn format(&self, span: &Span) -> String {
        format!("{}-{}", span.0, span.1)
    }

    fn default_widget(&self, _optional: bool) -> AnyWidget {
        formoxus::widgets::TextInput.into()
    }
}

#[derive(Facet, Clone, Debug, PartialEq)]
struct Shift {
    hours: Span,
}

#[gtest]
fn a_listed_tuple_struct_of_several_parts_is_one_leaf_and_round_trips() {
    let shift = Shift { hours: Span(9, 17) };
    let form = form_for(
        &shift,
        FormSpec::default().with_types(NewtypeTypes::registry()),
    );
    expect_that!(paths_of(&form), elements_are![eq("hours")]);
    expect_that!(value_at(&form, "hours"), some(eq("9-17")));
    expect_that!(
        across_the_wire_with(NewtypeTypes::registry(), &shift),
        ok(eq(&shift))
    );
}

// ── An unregistered newtype is not guessed at (decisions N and W) ────────

/// No registered field, no `field:`.
#[derive(Facet, Clone, Debug, PartialEq)]
struct Headline(String);

#[derive(Facet, Clone, Debug, PartialEq)]
struct Story {
    headline: Headline,
}

/// The type is named, with the ways to give it a field: the line to add to a
/// `types!` list, for every path, and `field:` for this one.
#[gtest]
fn a_plain_newtype_without_a_registered_field_panics_naming_the_type() {
    let message = panic_message(|| {
        let _ = empty_form::<Story>(FormSpec::default().with_types(NewtypeTypes::registry()));
    });
    expect_that!(
        message,
        all![
            contains_substring("Headline"),
            contains_substring("types!"),
            contains_substring("Headline => newtype String"),
            contains_substring("field:")
        ]
    );
}

/// `#[facet(transparent)]` is facet's statement that the type IS its inner
/// value, and formoxus ignores it (W). The message says so, since a
/// dev who wrote it will expect otherwise.
#[derive(Facet, Clone, Debug, PartialEq)]
#[facet(transparent)]
struct Byline(String);

#[derive(Facet, Clone, Debug, PartialEq)]
struct Column {
    byline: Byline,
}

#[gtest]
fn a_transparent_newtype_without_a_registered_field_panics_like_any_other() {
    let message = panic_message(|| {
        let _ = empty_form::<Column>(FormSpec::default().with_types(NewtypeTypes::registry()));
    });
    expect_that!(
        message,
        all![
            contains_substring("Byline"),
            contains_substring("types!"),
            contains_substring("formoxus ignores it")
        ]
    );
}

/// A type formoxus builds no node for, which no list gives a field: the
/// last-resort refusal (5.5.7). It names the path and the type as the
/// newtype refusal does, with the same two ways out, a `types!` line for
/// every path and `field:` for this one.
#[derive(Facet, Clone, Debug, PartialEq)]
struct Netmask {
    octets: [u8; 4],
}

#[gtest]
fn a_type_formoxus_cannot_build_panics_naming_the_path_and_the_type() {
    let message = panic_message(|| {
        let _ = empty_form::<Netmask>(FormSpec::default().with_types(NewtypeTypes::registry()));
    });
    expect_that!(
        message,
        all![
            contains_substring("octets"),
            contains_substring("[u8; 4]"),
            contains_substring("types!"),
            contains_substring("field:")
        ]
    );
}

// ── Round trips ──────────────────────────────────────────────────────────

#[gtest]
fn a_registered_newtype_round_trips_through_edit_mode() {
    // Populating reads THROUGH the newtype, and writing rebuilds it.
    let doc = Doc {
        title: "Unit 1".to_string(),
        body: Note("hello **there**".to_string()),
    };
    let mut form = form_for(
        &doc,
        FormSpec::default().with_types(NewtypeTypes::registry()),
    );
    expect_that!(form.validate(), some(eq(&doc)));
    expect_that!(
        across_the_wire_with(NewtypeTypes::registry(), &doc),
        ok(eq(&doc))
    );
}

#[gtest]
fn a_populated_newtype_shows_its_inner_value_in_the_input() {
    let doc = Doc {
        title: "Unit 1".to_string(),
        body: Note("hello".to_string()),
    };
    let form = form_for(
        &doc,
        FormSpec::default().with_types(NewtypeTypes::registry()),
    );
    expect_that!(
        value_at(&form, "body"),
        some(eq("hello")),
        "the raw value is the INNER string, not a Debug of the newtype"
    );
}

#[gtest]
fn a_newtype_builds_from_submitted_values() {
    let mut form = empty_form::<Doc>(FormSpec::default().with_types(NewtypeTypes::registry()));
    form.distribute_form_values(&[
        (NodePath::new("title"), "Unit 1".to_string()),
        (NodePath::new("body"), "typed by hand".to_string()),
    ]);
    expect_that!(
        form.validate(),
        some(eq(&Doc {
            title: "Unit 1".to_string(),
            body: Note("typed by hand".to_string()),
        }))
    );
}

/// `trims` is the inner field's: a `StringField` trims, where `Field`'s
/// default would not.
#[gtest]
fn a_string_newtype_trims_as_a_string_does() {
    let mut form = empty_form::<Doc>(FormSpec::default().with_types(NewtypeTypes::registry()));
    form.distribute_form_values(&[
        (NodePath::new("title"), "Unit 1".to_string()),
        (NodePath::new("body"), "  padded  ".to_string()),
    ]);
    expect_that!(
        form.validate(),
        some(eq(&Doc {
            title: "Unit 1".to_string(),
            body: Note("padded".to_string()),
        }))
    );
}

// ── The inner field's rules still apply ──────────────────────────────────

#[gtest]
fn a_numeric_newtype_parses_through_the_inner_field() {
    let mut form = empty_form::<Tally>(FormSpec::default().with_types(NewtypeTypes::registry()));
    form.distribute_form_values(&[
        (NodePath::new("label"), "Votes".to_string()),
        (NodePath::new("count"), "42".to_string()),
    ]);
    expect_that!(
        form.validate(),
        some(eq(&Tally {
            label: "Votes".to_string(),
            count: Count(42)
        }))
    );
}

#[gtest]
fn a_bad_inner_value_is_rejected_rather_than_defaulted() {
    // The failure mode worth pinning: parsing goes through the INNER field,
    // so `Count("abc")` fails exactly as a bare `u32` would instead of
    // quietly becoming `Count(0)`.
    let mut form = empty_form::<Tally>(FormSpec::default().with_types(NewtypeTypes::registry()));
    form.distribute_form_values(&[
        (NodePath::new("label"), "Votes".to_string()),
        (NodePath::new("count"), "not-a-number".to_string()),
    ]);
    expect_that!(form.validate(), none());
    expect_that!(error_paths(&form), elements_are![eq("count")]);
}

#[gtest]
fn an_empty_newtype_field_is_required_like_any_other() {
    let mut form = empty_form::<Doc>(FormSpec::default().with_types(NewtypeTypes::registry()));
    form.distribute_form_values(&[(NodePath::new("title"), "Unit 1".to_string())]);
    expect_that!(form.validate(), none());
    expect_that!(error_paths(&form), elements_are![eq("body")]);
}

/// Listed with a field of its own, `Newtype<Motto, MottoString>`, whose
/// `MottoString` defaults to `max_length: 5`: the setting checks the value and
/// reaches the input as `maxlength`.
#[derive(Facet, Clone, Debug, PartialEq)]
struct Motto(String);

/// A `StringField` whose default carries `max_length: Some(5)`. A list names
/// a field TYPE and builds it with `Default` (decision AG), so a setting for
/// every `Motto` lives in a field of the dev's own. Each method is the inner
/// field's.
#[derive(Clone, Debug, PartialEq)]
struct MottoString(StringField);

impl Default for MottoString {
    fn default() -> Self {
        Self(StringField {
            max_length: Some(5),
            ..StringField::default()
        })
    }
}

impl Field for MottoString {
    type Value = String;
    type Context = ();
    const KIND: FieldType = FieldType::Text;

    fn format(&self, value: &String) -> String {
        self.0.format(value)
    }

    fn parse(&self, raw: &str) -> std::result::Result<String, ValidationMessage> {
        self.0.parse(raw)
    }

    fn check(&self, value: &String) -> Vec<ValidationMessage> {
        Field::check(&self.0, value)
    }

    fn widget_attrs(&self) -> FieldAttrs {
        self.0.widget_attrs()
    }

    fn default_widget(&self, optional: bool) -> AnyWidget {
        self.0.default_widget(optional)
    }

    fn trims(&self, password: bool) -> bool {
        self.0.trims(password)
    }
}

#[derive(Facet, Clone, Debug, PartialEq)]
struct Crest {
    motto: Motto,
}

#[gtest]
fn a_registered_inner_fields_settings_check_the_value() {
    let mut form = empty_form::<Crest>(FormSpec::default().with_types(NewtypeTypes::registry()));
    form.distribute_form_values(&[(NodePath::new("motto"), "far too long".to_string())]);
    expect_that!(form.validate(), none());
    expect_that!(error_paths(&form), elements_are![eq("motto")]);

    let mut form = empty_form::<Crest>(FormSpec::default().with_types(NewtypeTypes::registry()));
    form.distribute_form_values(&[(NodePath::new("motto"), "brief".to_string())]);
    expect_that!(
        form.validate(),
        some(eq(&Crest {
            motto: Motto("brief".to_string())
        }))
    );
}

#[component]
fn EmptyCrest() -> Element {
    use_form(|| empty_form::<Crest>(FormSpec::default().with_types(NewtypeTypes::registry())))
        .render(using_fns! {})
}

#[gtest]
fn a_registered_inner_fields_settings_reach_the_input() {
    let html = render_to_html(EmptyCrest);
    expect_that!(
        html,
        all![
            contains_substring(r#"name="motto""#),
            // An `Int` attribute renders unquoted, like `required=true`.
            contains_substring("maxlength=5")
        ]
    );
}

/// A setting on a listed newtype's path configures its inner field, typed at
/// compile time through the list (AB.1): `Note => newtype String` makes
/// `body => { max_length: 3 }` a `StringField` setting, which is what Y's
/// `newtype` key was going to be for.
#[gtest]
fn a_setting_on_a_listed_newtypes_path_reaches_its_inner_field() {
    let mut form = empty_form(form! { Doc { body => { max_length: 3 } } });
    form.distribute_form_values(&[
        (NodePath::new("title"), "Unit 1".to_string()),
        (NodePath::new("body"), "far too long".to_string()),
    ]);
    expect_that!(form.validate(), none());
    expect_that!(error_paths(&form), elements_are![eq("body")]);
}

// ── Optional ─────────────────────────────────────────────────────────────

#[derive(Facet, Clone, Debug, PartialEq)]
struct MaybeDoc {
    title: String,
    body: Option<Note>,
}

#[gtest]
fn an_absent_optional_newtype_round_trips_as_none() {
    let mut form = empty_form::<MaybeDoc>(FormSpec::default().with_types(NewtypeTypes::registry()));
    form.distribute_form_values(&[(NodePath::new("title"), "Unit 1".to_string())]);
    expect_that!(
        form.validate(),
        some(eq(&MaybeDoc {
            title: "Unit 1".to_string(),
            body: None
        }))
    );
}

#[gtest]
fn a_present_optional_newtype_round_trips_as_some() {
    let doc = MaybeDoc {
        title: "Unit 1".to_string(),
        body: Some(Note("here".to_string())),
    };
    let mut form = form_for(
        &doc,
        FormSpec::default().with_types(NewtypeTypes::registry()),
    );
    expect_that!(form.validate(), some(eq(&doc)));
    expect_that!(
        across_the_wire_with(NewtypeTypes::registry(), &doc),
        ok(eq(&doc))
    );
}

// ── `Newtype` hands every question to its inner field ────────────────────
//
// Every `Field` method with a default body is the trap: one `Newtype` leaves
// out silently answers with `Field`'s default instead of the inner field's.
// `Loud` overrides each of them with something no default would say, so a
// missing delegation fails here, one method per test.

#[derive(Facet, Clone, Debug, PartialEq)]
struct Shout(String);

/// Reads text upper-cased and writes it lower-cased; refuses "BAD", and on
/// the server "TAKEN"; never trims; offers two choices; renders a textarea.
#[derive(Clone, Debug, Default, PartialEq)]
struct Loud;

impl Field for Loud {
    type Value = String;
    type Context = ();
    const KIND: FieldType = FieldType::Text;

    fn parse(&self, raw: &str) -> std::result::Result<String, ValidationMessage> {
        if raw == "nope" {
            Err("Loud refuses nope.".into())
        } else {
            Ok(raw.to_uppercase())
        }
    }

    fn format(&self, value: &String) -> String {
        value.to_lowercase()
    }

    fn check(&self, value: &String) -> Vec<ValidationMessage> {
        if value == "BAD" {
            vec!["Loud refuses BAD.".into()]
        } else {
            Vec::new()
        }
    }

    fn widget_attrs(&self) -> FieldAttrs {
        FieldAttrs::default().with_default(Attr::MaxLength, AttrValue::Int(9))
    }

    fn default_widget(&self, _optional: bool) -> AnyWidget {
        Textarea.into()
    }

    // A ready future, not an `async fn`: nothing here awaits, and the test
    // is that `Newtype` hands back the inner field's future, whatever it is.
    fn check_on_server(
        &self,
        value: &String,
        _ctx: &(),
    ) -> impl Future<Output = Vec<ValidationMessage>> + Send {
        std::future::ready(if value == "TAKEN" {
            vec!["Loud says TAKEN is taken.".into()]
        } else {
            Vec::new()
        })
    }

    fn trims(&self, _password: bool) -> bool {
        true
    }
}

fn shout() -> Newtype<Shout, Loud> {
    Newtype::new(Loud)
}

#[gtest]
fn newtype_takes_its_kind_from_the_inner_field() {
    expect_that!(<Newtype<Shout, Loud> as Field>::KIND, eq(FieldType::Text));
    expect_that!(
        <Newtype<Count, NumberField<u32>> as Field>::KIND,
        eq(FieldType::Int)
    );
}

#[gtest]
fn newtype_parses_through_the_inner_field_and_wraps() {
    expect_that!(shout().parse("hey"), ok(eq(&Shout("HEY".to_string()))));
    expect_that!(
        shout().parse("nope"),
        err(eq(&ValidationMessage::from("Loud refuses nope.")))
    );
}

#[gtest]
fn newtype_formats_through_the_inner_field() {
    expect_that!(shout().format(&Shout("HEY".to_string())), eq("hey"));
}

#[gtest]
fn newtype_checks_through_the_inner_field() {
    expect_that!(
        Field::check(&shout(), &Shout("BAD".to_string())),
        elements_are![eq(&ValidationMessage::from("Loud refuses BAD."))]
    );
    expect_that!(
        Field::check(&shout(), &Shout("FINE".to_string())),
        is_empty()
    );
}

#[gtest]
fn newtype_checks_on_the_server_through_the_inner_field() {
    expect_that!(
        block_on(shout().check_on_server(&Shout("TAKEN".to_string()), &())),
        elements_are![eq(&ValidationMessage::from("Loud says TAKEN is taken."))]
    );
}

#[gtest]
fn newtype_takes_its_attrs_from_the_inner_field() {
    expect_that!(shout().widget_attrs(), eq(&Loud.widget_attrs()));
}

#[gtest]
fn newtype_takes_its_default_widget_from_the_inner_field() {
    expect_that!(
        shout().default_widget(false),
        eq(&AnyWidget::from(Textarea))
    );
}

/// `Field::choices` is sealed (decision AU), so a field outside formoxus can
/// neither offer choices nor be asked for them: `Loud` cannot test this
/// delegation. A `Newtype` over a choice field can, by what it says and what
/// its widget renders.
#[gtest]
fn newtype_takes_its_choices_from_the_inner_field() {
    expect_that!(
        <Newtype<Shout, ScalarChoices<String>> as Field>::HAS_CHOICES,
        eq(true)
    );
    expect_that!(<Newtype<Shout, Loud> as Field>::HAS_CHOICES, eq(false));
    let html = render_to_html(MegaphoneWithChoices);
    expect_that!(html, contains_substring(r#"<option value="a""#));
    expect_that!(html, contains_substring(r#"<option value="b""#));
}

#[derive(Facet, Clone, Debug, PartialEq)]
struct Megaphone {
    shout: Shout,
}

#[component]
fn MegaphoneWithChoices() -> Element {
    let form = use_form(|| {
        empty_form(FormSpec::<Megaphone>::default().with_node(
            &path!(Megaphone.shout),
            formoxus::field_kind::named_field(
                |m: &Megaphone| &m.shout,
                Newtype::<Shout, ScalarChoices<String>>::new(ScalarChoices::new([
                    ("a", "A"),
                    ("b", "B"),
                ])),
            ),
        ))
    });
    form.render(using_fns! {})
}

#[gtest]
fn newtype_trims_as_the_inner_field_does() {
    expect_that!(shout().trims(false), eq(true));
}

// ── Pairing a newtype with a field ───────────────────────────────────────

/// The inner field must read the newtype's own field type, which only the
/// run time can see (a field's shape is out of reach of const code), so
/// `new` checks it and names both types.
#[gtest]
fn a_newtype_over_a_field_of_the_wrong_type_panics_naming_both() {
    let message = panic_message(|| {
        let _ = Newtype::<Note, NumberField<u32>>::new(NumberField::default());
    });
    expect_that!(
        message,
        all![contains_substring("Note"), contains_substring("u32")]
    );
}

/// A `Newtype`'s kind is its inner field's, so a registered widget that
/// cannot render it is refused as for any registered field. (A type listed
/// twice in `types!` is a compile error now, pinned in `tests/ui-pending/`.)
#[gtest]
fn a_registered_newtypes_kind_is_checked_against_its_widget() {
    let message = panic_message(|| {
        let _ = TypeRegistry::new()
            .field_for(Newtype::<Count, NumberField<u32>>::new(
                NumberField::default(),
            ))
            .widget_for::<Count>(Textarea);
    });
    expect_that!(
        message,
        all![contains_substring("Count"), contains_substring("textarea")]
    );
}
