//! Enum fields and optional enums.
//!
//! **Rewritten 2026-09-05** when the variant became an in-form answer rather
//! than a construction parameter. Ten tests were deleted outright, not ported:
//! they exercised `required_variants` / `missing_variants` / the iterative
//! disclosure loop, machinery that exists only if construction has to be *told*
//! the answers up front. Their subject matter didn't vanish, it moved:
//!
//! | deleted test | what now covers it |
//! |---|---|
//! | variants listed in declaration order | the `<select>`'s options (widget layer) |
//! | an unknown variant name reports the real options | `choose_variant` returning `Err` |
//! | `Absent` satisfies an optional enum | `an_untouched_optional_enum_validates_as_none` |
//! | `Absent` rejected where not optional | `an_unchosen_required_enum_is_a_validation_error` |
//! | choosing a variant reveals the enums inside it | `choosing_a_variant_leaves_a_nested_enum_unchosen` |
//!
//! The disclosure *loop* has no successor because it no longer exists: a nested
//! enum simply starts `Unchosen` like any other, and the user answers it in the
//! form. That is the whole point of the change.
//!
//! The RED set that drove this rewrite — `validate()` reporting `Unchosen`, and
//! `FormState::choose_variant` — all passes as of the same commit, and now stands as
//! the regression net for both.

use super::across_the_wire;
use super::models::{Mode, Shape};
use super::{FORM_ID, Harness, new_since, render_to_html};
use dioxus::prelude::*;
use facet::Facet;
use formoxus::nodes::Edit;
use formoxus::path::NodePath;
use formoxus::prelude::*;
use formoxus::stores::ValuesByPath;
use formoxus::widgets::ABSENT_DISPLAY;
use googletest::prelude::*;

#[derive(Facet, Clone, Debug, PartialEq)]
pub(crate) struct Drawing {
    pub name: String,
    pub shape: Shape,
}

#[derive(Facet, Clone, Debug, PartialEq)]
pub(crate) struct Config {
    pub shape: Shape,
    pub mode: Mode,
}

#[derive(Facet, Clone, Debug, PartialEq)]
pub(crate) struct Outer {
    pub title: String,
    pub drawing: Drawing,
}

// An enum reachable only *through* another enum's variant — the shape that
// makes variant discovery iterative rather than one-shot.
#[derive(Facet, Clone, Debug, PartialEq)]
#[repr(u8)]
pub(crate) enum Inner {
    A { x: f64 },
    B { y: f64 },
}

#[derive(Facet, Clone, Debug, PartialEq)]
#[repr(u8)]
pub(crate) enum Outer2 {
    First { inner: Inner },
    Second { n: u32 },
}

#[derive(Facet, Clone, Debug, PartialEq)]
pub(crate) struct Doc {
    pub outer: Outer2,
}

/// An enum behind an `Option` — the case nothing covered until now.
#[derive(Facet, Clone, Debug, PartialEq)]
pub(crate) struct Sketch {
    pub name: String,
    pub shape: Option<Shape>,
}

// ── Edit mode: the value pins the variant, so nothing is ever unchosen ──

#[gtest]
fn form_for_round_trips_an_enum_field() {
    let drawing = Drawing {
        name: "Rect".to_string(),
        shape: Shape::Rectangle {
            width: 2.0,
            height: 4.0,
        },
    };
    let mut form = form_for(&drawing, FormSpec::default());
    expect_that!(form.validate(), some(eq(&drawing)));
    expect_that!(across_the_wire(&drawing), ok(eq(&drawing)));
}

#[gtest]
fn nested_enum_field_round_trips() {
    // The enum lives one struct deep — exercises the qualified path
    // (`drawing.shape.…`) through both construction and write_into.
    let outer = Outer {
        title: "T".to_string(),
        drawing: Drawing {
            name: "N".to_string(),
            shape: Shape::Circle { radius: 1.0 },
        },
    };
    let mut form = form_for(&outer, FormSpec::default());
    expect_that!(form.validate(), some(eq(&outer)));
    expect_that!(across_the_wire(&outer), ok(eq(&outer)));
}

#[gtest]
fn edit_mode_round_trips_an_optional_enum() {
    let sketch = Sketch {
        name: "Doodle".to_string(),
        shape: Some(Shape::Circle { radius: 1.5 }),
    };
    let mut form = form_for(&sketch, FormSpec::default());
    expect_that!(form.validate(), some(eq(&sketch)));
    expect_that!(across_the_wire(&sketch), ok(eq(&sketch)));
}

#[gtest]
fn edit_mode_round_trips_an_absent_optional_enum() {
    let sketch = Sketch {
        name: "Doodle".to_string(),
        shape: None,
    };
    let mut form = form_for(&sketch, FormSpec::default());
    expect_that!(form.validate(), some(eq(&sketch)));
    expect_that!(across_the_wire(&sketch), ok(eq(&sketch)));
}

// ── Blank mode: everything starts Unchosen ──

#[gtest]
fn a_blank_form_starts_every_enum_unchosen() {
    // No caller supplies choices any more, so this is now infallible — the
    // single biggest consequence of the change.
    let form = empty_form::<Drawing>(FormSpec::default());
    let values = form.collect_values();
    let paths: Vec<String> = values.keys().map(ToString::to_string).collect();
    expect_that!(
        paths,
        elements_are![eq("name"), eq("shape")],
        "an unchosen variant contributes its choice and no fields: {paths:?}"
    );
    expect_that!(
        values.get("shape"),
        some(eq("")),
        "unchosen is sent as an empty choice"
    );
}

#[gtest]
fn an_untouched_optional_enum_validates_as_none() {
    // Unchosen behind an `Option` is a legal, complete answer — `OptionNode`
    // suppresses the inner error exactly as it does for an empty scalar. This is
    // why two states suffice and `Absent` was not needed.
    let mut form = empty_form::<Sketch>(FormSpec::default());
    form.distribute_form_values(&[(NodePath::new("name"), "Doodle".to_string())]);
    expect_that!(
        form.validate(),
        some(eq(&Sketch {
            name: "Doodle".to_string(),
            shape: None
        }))
    );
}

/// A form has to be rendered inside a live runtime now — see
/// [`super::render_to_html`]. Each render test owns a tiny component like this
/// one because neither `FormState<T>` nor `Form<T>` is `PartialEq`, so neither
/// can be a component prop.
#[component]
fn UnchosenSketchForm() -> Element {
    let form = use_form(|| empty_form::<Sketch>(FormSpec::default()));
    form.render(using_fns! {})
}

#[gtest]
fn an_unchosen_optional_enum_offers_none_as_a_real_choice() {
    // Optional, so "leave this out" is something the user can actually pick —
    // a visible, selectable option whose empty value routes back through
    // `Edit::ChooseVariant { variant: None }`. It starts selected, which is what
    // makes an untouched optional enum mean `None` rather than "unanswered".
    let html = render_to_html(UnchosenSketchForm);
    expect_that!(
        html,
        contains_substring(format!(
            r#"<option value="" selected=true>{ABSENT_DISPLAY}</option>"#
        ))
    );
    // Not `required`: HTML5 validation must not block submitting without a shape.
    expect_that!(
        html,
        contains_regex(format!(
            r#"<select class="fx-control fx-select" id="{FORM_ID}-shape" name="shape" aria-labelledby="{FORM_ID}-shape-legend">"#
        ))
    );
}

#[component]
fn UnchosenDrawingForm() -> Element {
    let form = use_form(|| empty_form::<Drawing>(FormSpec::default()));
    form.render(using_fns! {})
}

#[gtest]
fn an_unchosen_required_enum_offers_no_way_back_to_unchosen() {
    // The mirror image, and the reason the two arms of `VariantSelect` aren't
    // the same markup with a flag: a required enum's placeholder is `disabled`
    // and `hidden`, so it shows before the first choice and can never be
    // re-selected afterwards. `required` on the select puts the browser's own
    // validation behind the same rule `validate()` enforces.
    let html = render_to_html(UnchosenDrawingForm);
    expect_that!(
        html,
        contains_regex(format!(
            r#"<select class="fx-control fx-select" id="{FORM_ID}-shape" name="shape" required=true aria-labelledby="{FORM_ID}-shape-legend">"#
        ))
    );
    expect_that!(html, contains_substring("disabled=true hidden=true"));
    expect_that!(
        html,
        not(contains_substring(ABSENT_DISPLAY)),
        "a required enum must not offer a way back to unchosen"
    );
}

#[gtest]
fn the_select_and_the_fields_it_reveals_render_as_one_group() {
    // The picker and the fields it produced belong together, so they share a
    // `fieldset` and the legend carries the label — the same treatment
    // `StructNode` gives a nested struct. The label lives on the legend and NOT
    // beside the select, so it appears exactly once.
    let html = render_to_html(DocWithChosenOuter);
    expect_that!(
        html,
        contains_regex(format!(
            r#"<fieldset class="fx-group fx-variant"><legend class="fx-legend fx-field-label" id="{FORM_ID}-outer-legend">Outer<span class="fx-required" aria-hidden="true"> \*</span></legend><div class="fx-form-field"><select"#
        ))
    );
    expect_that!(
        html,
        contains_regex(
            r#"<legend class="fx-legend fx-field-label" id="[^"]+-legend">Inner<span class="fx-required" aria-hidden="true"> \*</span></legend>"#
        )
    );
    // The star annotates the label, and the label is on the legend — so the
    // select gets no `<label>` of its own in front of it.
    expect_that!(
        html,
        not(contains_substring(
            r#"</legend><div class="fx-form-field"><label"#
        ))
    );
}

#[component]
fn DocWithChosenOuter() -> Element {
    let form = use_form(|| {
        let mut state = empty_form::<Doc>(FormSpec::default());
        state
            .choose_variant(&NodePath::new("outer"), Some("First"))
            .expect("First is a variant of Outer2");
        state
    });
    form.render(using_fns! {})
}

// ── The whole loop: a DOM event that rebuilds the schema ─────────────────
//
// Everything above drives `FormState` directly. These go in through the
// `<select>`, so they cover the parts nothing else does: the `onchange`
// handler, the `Edit` it builds, `use_form`'s callback, the `Signal<FormState>`
// write, and the re-render that follows.

#[gtest]
fn choosing_a_variant_in_the_select_reveals_its_fields() {
    let mut app = Harness::mount(UnchosenDrawingForm);
    expect_that!(
        app.html(),
        not(contains_substring("radius")),
        "an unchosen enum contributes no fields"
    );

    app.fire("change", app.only_listener("change"), "Circle");

    expect_that!(
        app.html(),
        contains_substring(r#"name="shape.$Circle.radius""#)
    );
}

#[component]
fn UnchosenDocForm() -> Element {
    let form = use_form(|| empty_form::<Doc>(FormSpec::default()));
    form.render(using_fns! {})
}

#[gtest]
fn a_nested_enum_dispatches_under_its_qualified_path() {
    // Proved by *use*, which the select's `name` (#17, below) cannot do: a
    // `name` is only markup, and this is the path the edit is routed by.
    //
    // It has to be a NESTED enum to mean anything. `Sketch.shape` sits at the
    // root, where `qualify("", "shape")` and the bare name are the same string,
    // so a double-qualified prefix would pass unnoticed. `Doc` gives us
    // `outer.$First.inner`, which differs — and if `VariantNode` handed the
    // select the wrong path, `ensure_owned` would reject the edit and no fields
    // would appear at all.
    let mut app = Harness::mount(UnchosenDocForm);
    let outer = app.only_listener("change");
    app.fire("change", outer, "First");

    // Identify the nested select by the fact that it *appeared*, rather than by
    // its position: listener registration order is the order dioxus creates
    // dynamic nodes, which is not document order.
    let after = app.listeners("change");
    expect_that!(
        after,
        contains(eq(&outer)),
        "the outer select must survive its own edit, not be torn down and rebuilt — \
         both arms of `VariantNode::render` are one template so the browser keeps focus"
    );
    let inner = new_since(&[outer], after);
    expect_that!(
        inner,
        elements_are![anything()],
        "choosing First reveals exactly one enum"
    );

    // `A` is a variant of `Inner` alone, so this also pins which select is
    // which: fired at the outer one it would be rejected and nothing would
    // change.
    app.fire("change", inner[0], "A");

    expect_that!(
        app.html(),
        contains_substring(r#"name="outer.$First.inner.$A.x""#)
    );
}

#[gtest]
fn picking_none_clears_an_optional_enums_subtree() {
    // The `--none--` round trip: `""` from the select becomes
    // `ChooseVariant { variant: None }`, which puts the node back to
    // `Unchosen` and drops its fields. The reverse of the test above, and the
    // reason `set_variant` takes an `Option<&str>` rather than a sentinel name.
    let mut app = Harness::mount(UnchosenSketchForm);
    app.fire("change", app.only_listener("change"), "Circle");
    expect_that!(
        app.html(),
        contains_substring(r#"name="shape.$Circle.radius""#)
    );

    app.fire("change", app.only_listener("change"), "");

    let html = app.html();
    expect_that!(html, not(contains_substring("radius")));
    expect_that!(
        html,
        contains_substring(format!(
            r#"<option value="" selected=true>{ABSENT_DISPLAY}</option>"#
        )),
        "--none-- is selected again"
    );
}

// ── RED: validate() must report an unchosen REQUIRED enum ──

#[gtest]
fn an_unchosen_required_enum_is_a_validation_error() {
    // The other half of "two states suffice": unchosen is an ordinary validation
    // failure, exactly as `Empty` is for a required scalar. Without this, a blank
    // form silently validates into a model with no variant selected — which it
    // can't, so it would panic in `write_value_into` instead.
    let mut form = empty_form::<Drawing>(FormSpec::default());
    form.distribute_form_values(&[(NodePath::new("name"), "My Drawing".to_string())]);
    expect_that!(
        form.validate(),
        none(),
        "an unchosen `shape` must not validate"
    );
    expect_that!(form.has_errors(), eq(true));
}

// ── RED: choose_variant, the schema rebuild the select will trigger ──

#[gtest]
fn choosing_a_variant_reveals_its_fields() {
    let mut form = empty_form::<Drawing>(FormSpec::default());
    form.choose_variant(&NodePath::new("shape"), Some("Circle"))
        .expect("Circle is a variant of Shape");

    let paths: Vec<String> = form
        .collect_values()
        .into_iter()
        .map(|(p, _)| p.to_string())
        .collect();
    expect_that!(paths, contains(eq("shape.$Circle.radius")));

    form.distribute_form_values(&[
        (NodePath::new("name"), "My Drawing".to_string()),
        (NodePath::new("shape.$Circle.radius"), "3.5".to_string()),
    ]);
    expect_that!(
        form.validate(),
        some(eq(&Drawing {
            name: "My Drawing".to_string(),
            shape: Shape::Circle { radius: 3.5 },
        }))
    );
}

#[gtest]
fn choosing_a_variant_behind_an_option_builds_a_some() {
    // The `begin_some` frame still has to happen, but `OptionNode` owns it now
    // rather than `VariantNode` knowing it is optional.
    let mut form = empty_form::<Sketch>(FormSpec::default());
    form.choose_variant(&NodePath::new("shape"), Some("Circle"))
        .expect("Circle is a variant of Shape");

    form.distribute_form_values(&[
        (NodePath::new("name"), "Doodle".to_string()),
        (NodePath::new("shape.$Circle.radius"), "2.5".to_string()),
    ]);
    expect_that!(
        form.validate(),
        some(eq(&Sketch {
            name: "Doodle".to_string(),
            shape: Some(Shape::Circle { radius: 2.5 }),
        }))
    );
}

#[gtest]
fn choosing_an_unknown_variant_is_an_error() {
    // The successor to `an_unknown_variant_name_reports_the_real_options`. It has
    // to be an error rather than a panic: with a reactive select the name can
    // arrive from a stale client, not just from our own bug.
    let mut form = empty_form::<Drawing>(FormSpec::default());
    expect_that!(
        form.choose_variant(&NodePath::new("shape"), Some("Hexagon")),
        err(anything())
    );
}

#[gtest]
fn choosing_a_variant_leaves_a_nested_enum_unchosen() {
    // What the disclosure loop used to test, minus the loop. `outer.inner` does
    // not exist until `outer` is answered — but now it simply appears, unchosen,
    // and the user answers it in the form. No pre-flight, no second round trip.
    let mut form = empty_form::<Doc>(FormSpec::default());
    form.choose_variant(&NodePath::new("outer"), Some("First"))
        .expect("First is a variant of Outer2");

    // `inner` is now reachable and unanswered, so it contributes no leaves yet…
    let paths: Vec<String> = form
        .collect_values()
        .into_iter()
        .map(|(p, _)| p.to_string())
        .collect();
    expect_that!(paths, not(contains(starts_with("outer.$First.inner."))));

    // …and answering it reveals its fields.
    form.choose_variant(&NodePath::new("outer.$First.inner"), Some("A"))
        .expect("A is a variant of Inner");
    form.distribute_form_values(&[(NodePath::new("outer.$First.inner.$A.x"), "1.5".to_string())]);
    expect_that!(
        form.validate(),
        some(eq(&Doc {
            outer: Outer2::First {
                inner: Inner::A { x: 1.5 }
            }
        }))
    );
}

#[gtest]
fn switching_a_variant_replaces_the_subtree() {
    // The destructive switch, which is now a UX rule rather than something the
    // type system prevents: the old variant's fields are gone, not merged.
    let mut form = empty_form::<Drawing>(FormSpec::default());
    form.choose_variant(&NodePath::new("shape"), Some("Circle"))
        .expect("Circle is a variant");
    form.distribute_form_values(&[(NodePath::new("shape.$Circle.radius"), "3.5".to_string())]);

    form.choose_variant(&NodePath::new("shape"), Some("Rectangle"))
        .expect("Rectangle is a variant");
    let paths: Vec<String> = form
        .collect_values()
        .into_iter()
        .map(|(p, _)| p.to_string())
        .collect();
    expect_that!(paths, not(contains(eq("shape.$Circle.radius"))));
    expect_that!(paths, contains(eq("shape.$Rectangle.width")));
}

// ── Reaching the enum through other containers ──
//
// The tests above all reach a `VariantNode` that is either a direct node of the
// `FormState` or nested in another `VariantNode`. These cover the two remaining
// dispatchers, which are otherwise never exercised.

#[derive(Facet, Clone, Debug, PartialEq)]
struct Gallery {
    shapes: Vec<Shape>,
}

#[gtest]
fn choosing_a_variant_through_a_struct_node() {
    // `drawing.shape` — the path crosses a `StructNode` on its way down.
    let mut form = empty_form::<Outer>(FormSpec::default());
    form.choose_variant(&NodePath::new("drawing.shape"), Some("Circle"))
        .expect("Circle is a variant of Shape");

    form.distribute_form_values(&[
        (NodePath::new("title"), "T".to_string()),
        (NodePath::new("drawing.name"), "N".to_string()),
        (
            NodePath::new("drawing.shape.$Circle.radius"),
            "1.0".to_string(),
        ),
    ]);
    expect_that!(
        form.validate(),
        some(eq(&Outer {
            title: "T".to_string(),
            drawing: Drawing {
                name: "N".to_string(),
                shape: Shape::Circle { radius: 1.0 },
            },
        }))
    );
}

/// **The picker is named by its enum's path** (#17), as every other control
/// is by its field's: where `collect_values` sends the variant's name, so a
/// native post would carry the choice, and a test can find it by `name`.
/// Nested and in a list item, where the path differs from the bare name.
#[gtest]
fn the_variant_picker_is_named_by_its_enums_path() {
    let mut app = Harness::mount(UnchosenDocForm);
    let outer = app.only_listener("change");
    app.fire("change", outer, "First");
    expect_that!(
        app.html(),
        all![
            contains_regex(r#"<select [^>]*name="outer""#),
            contains_regex(r#"<select [^>]*name="outer\.\$First\.inner""#),
        ]
    );

    #[component]
    fn ShapesForm() -> Element {
        let gallery = Gallery {
            shapes: vec![Shape::Circle { radius: 1.0 }, Shape::Circle { radius: 2.0 }],
        };
        let form = use_form(move || form_for(&gallery, FormSpec::default()));
        form.render(using_fns! {})
    }
    let html = render_to_html(ShapesForm);
    expect_that!(
        html,
        all![
            contains_regex(r#"<select [^>]*name="shapes\.#0""#),
            contains_regex(r#"<select [^>]*name="shapes\.#1""#),
        ]
    );
}

#[gtest]
fn choosing_a_variant_on_one_list_item_leaves_the_others_alone() {
    // `shapes.#1` — the path crosses a `ListNode`, whose items are named by key.
    // Edit mode, because a blank form has no items until create-mode lengths land.
    let gallery = Gallery {
        shapes: vec![Shape::Circle { radius: 1.0 }, Shape::Circle { radius: 2.0 }],
    };
    let mut form = form_for(&gallery, FormSpec::default());
    form.choose_variant(&NodePath::new("shapes.#1"), Some("Rectangle"))
        .expect("Rectangle is a variant of Shape");

    let paths: Vec<String> = form
        .collect_values()
        .into_iter()
        .map(|(p, _)| p.to_string())
        .collect();
    expect_that!(
        paths,
        elements_are![
            eq("shapes"),
            eq("shapes.#0"),
            eq("shapes.#0.$Circle.radius"),
            eq("shapes.#1"),
            eq("shapes.#1.$Rectangle.width"),
            eq("shapes.#1.$Rectangle.height"),
        ],
        "item 0 keeps its variant and its value; only item 1 was rebuilt"
    );

    form.distribute_form_values(&[
        (
            NodePath::new("shapes.#1.$Rectangle.width"),
            "3.0".to_string(),
        ),
        (
            NodePath::new("shapes.#1.$Rectangle.height"),
            "4.0".to_string(),
        ),
    ]);
    expect_that!(
        form.validate(),
        some(eq(&Gallery {
            shapes: vec![
                Shape::Circle { radius: 1.0 },
                Shape::Rectangle {
                    width: 3.0,
                    height: 4.0
                },
            ],
        }))
    );
}

#[gtest]
fn a_bad_path_is_an_error_not_a_panic() {
    let mut form = empty_form::<Drawing>(FormSpec::default());
    expect_that!(
        form.choose_variant(&NodePath::new("nope"), Some("Circle")),
        err(anything())
    );
    // A real field, but not an enum — worth distinguishing, since it means the
    // caller's path was right and its expectation wasn't.
    expect_that!(
        form.choose_variant(&NodePath::new("name"), Some("Circle")),
        err(anything())
    );
}

// ── Variants that share a field name ─────────────────────────────────────

/// Two variants with a field of the same name. Without a variant segment in the
/// path they would both own `footprint.size`, and the value map — which
/// deliberately survives a structural edit — would hand the Circle's number to
/// the Square.
#[derive(Facet, Clone, Debug, PartialEq)]
#[repr(u8)]
enum Footprint {
    Circle { size: f64 },
    Square { size: f64 },
}

#[derive(Facet, Clone, Debug, PartialEq)]
struct Plot {
    footprint: Footprint,
}

#[gtest]
fn a_variants_fields_are_namespaced_under_a_variant_segment() {
    // `$` can't begin a Rust identifier, so a descriptor segment can never
    // collide with a field name. Strip the `$` segments and the path mirrors
    // the model again: `footprint.size`.
    let mut form = empty_form::<Plot>(FormSpec::default());
    form.choose_variant(&NodePath::new("footprint"), Some("Circle"))
        .expect("Circle is a variant of Footprint");

    // The choice itself sits at the enum's own path, its fields one `$` segment
    // below it.
    let paths: Vec<String> = form
        .collect_values()
        .into_iter()
        .map(|(p, _)| p.to_string())
        .collect();
    expect_that!(
        paths,
        elements_are![eq("footprint"), eq("footprint.$Circle.size")]
    );
}

#[gtest]
fn switching_variants_does_not_inherit_a_same_named_field() {
    // Deliberately written without hard-coded paths, so it states the *bug*
    // rather than the fix: whatever the paths are, a value typed into Circle
    // must not reappear in Square.
    let mut form = empty_form::<Plot>(FormSpec::default());
    form.choose_variant(&NodePath::new("footprint"), Some("Circle"))
        .expect("Circle is a variant of Footprint");

    // Type into every leaf Circle offers, then snapshot the value map. Leaves
    // only, for both: `collect_values` also carries the choice at `footprint`,
    // which the real store never holds. Typing "5" there would make an unknown
    // variant, and a snapshot holding `Circle` would switch the form back.
    let variant_leaves = |values: ValuesByPath| -> ValuesByPath {
        values
            .into_iter()
            .filter(|(p, _)| p.as_str().contains(".$"))
            .collect()
    };
    let typed: ValuesByPath = variant_leaves(form.collect_values())
        .into_iter()
        .map(|(p, _)| (p, "5".to_string()))
        .collect();
    form.distribute_values(&typed);
    let store: ValuesByPath = variant_leaves(form.collect_values());

    // Switch. The store is keyed by path and survives structural edits by
    // design, so the Circle's entry is still sitting in it.
    form.choose_variant(&NodePath::new("footprint"), Some("Square"))
        .expect("Square is a variant of Footprint");
    form.distribute_values(&store);

    // Nothing was ever typed into Square's `size`, so the form must not build.
    expect_that!(form.validate(), none());
}

#[component]
fn PlotForm() -> Element {
    let form = use_form(|| empty_form::<Plot>(FormSpec::default()));
    form.render(using_fns! {})
}

#[gtest]
fn switching_variants_keeps_each_ones_values_apart() {
    // The payoff for `$Variant` path segments, end to end. Without them both
    // variants' `size` would claim `footprint.size`, and switching to Square
    // would hand it Circle's number — silent data corruption, which is exactly
    // what this reproduced before the fix.
    //
    // It also shows why switching is no longer destructive: the schema rebuild
    // throws away the *nodes*, but the value store is keyed by path and
    // survives it, so a value comes back when its variant does.
    let mut app = Harness::mount(PlotForm);
    app.fire("change", app.only_listener("change"), "Circle");
    app.fire("input", app.only_listener("input"), "5");
    expect_that!(
        app.html(),
        contains_substring(r#"name="footprint.$Circle.size" value="5""#)
    );

    app.fire("change", app.only_listener("change"), "Square");
    expect_that!(
        app.html(),
        contains_substring(r#"name="footprint.$Square.size" value="""#),
        "Square's `size` is a different path, so it must start empty"
    );

    app.fire("change", app.only_listener("change"), "Circle");
    expect_that!(
        app.html(),
        contains_substring(r#"name="footprint.$Circle.size" value="5""#),
        "the value store outlives a schema rebuild"
    );
}

// ── Paths still mirror the model, modulo `$` segments ────────────────────

// The unit cases (`footprint.$Circle.size` is `footprint.size`, and so on) are
// `NodePath::without_variants`' inline tests in `path.rs`; this is the property
// they are examples of, against a real form.

#[gtest]
fn every_leaf_path_maps_back_onto_the_model() {
    // The property the unit cases above are examples of, checked against a real
    // form: no model path retains a descriptor, and each one names a chain of
    // real fields — here `shape.radius`, which is exactly how you'd reach the
    // value in `Drawing` itself.
    let mut form = empty_form::<Drawing>(FormSpec::default());
    form.choose_variant(&NodePath::new("shape"), Some("Circle"))
        .expect("Circle is a variant");

    let model: Vec<String> = form
        .collect_values()
        .into_iter()
        .map(|(p, _)| p.without_variants())
        .collect();

    expect_that!(model, each(not(contains_substring("$"))));
    expect_that!(model, contains(eq("shape.radius")));
}

// ── Edits aimed at the wrong kind of node ──────────────────────────────

#[gtest]
fn an_item_edit_aimed_at_an_enum_is_rejected() {
    // New with `Edit`: previously `choose_variant` was the only edit, so
    // "right path, wrong kind of node" couldn't be expressed at all.
    let mut form = empty_form::<Drawing>(FormSpec::default());
    let error = form
        .edit(&Edit::AddItem {
            path: NodePath::new("shape"),
            before: None,
            value: None,
        })
        .expect_err("an enum has no items");
    expect_that!(error.0, contains_substring("shape is an enum, not a list"));
}

#[gtest]
fn a_variant_edit_aimed_at_a_scalar_is_rejected() {
    // Reaching a real field means the caller's path was right and its
    // *expectation* was wrong — worth saying differently from "no such path".
    let mut form = empty_form::<Drawing>(FormSpec::default());
    let error = form
        .choose_variant(&NodePath::new("name"), Some("Circle"))
        .expect_err("a String field is not an enum");
    expect_that!(error.0, contains_substring("name is a field, not an enum"));
}

// ── Unsetting a variant ──────────────────────────────────────────────────

#[gtest]
fn an_optional_enum_can_be_unset_after_being_chosen() {
    // `choose_variant(path, None)` is the `--none--` option of an optional
    // enum's `<select>`. Without it there was no way back to `Unchosen` — you
    // could answer the question but never un-answer it.
    let mut form = empty_form::<Sketch>(FormSpec::default());
    form.choose_variant(&NodePath::new("shape"), Some("Circle"))
        .expect("Circle is a variant of Shape");
    form.distribute_form_values(&[
        (NodePath::new("name"), "Doodle".to_string()),
        (NodePath::new("shape.$Circle.radius"), "2.5".to_string()),
    ]);
    expect_that!(
        form.validate(),
        some(eq(&Sketch {
            name: "Doodle".to_string(),
            shape: Some(Shape::Circle { radius: 2.5 }),
        }))
    );

    form.choose_variant(&NodePath::new("shape"), None)
        .expect("an optional enum can be cleared");
    expect_that!(
        form.validate(),
        some(eq(&Sketch {
            name: "Doodle".to_string(),
            shape: None,
        }))
    );
}

#[gtest]
fn unsetting_drops_the_subtree_from_the_form() {
    // The nodes go, so the enum contributes no leaves and `is_present` reads
    // false — which is what lets `OptionNode` write a `None`.
    let mut form = empty_form::<Sketch>(FormSpec::default());
    form.choose_variant(&NodePath::new("shape"), Some("Circle"))
        .expect("Circle is a variant of Shape");
    let chosen: Vec<String> = form
        .collect_values()
        .into_iter()
        .map(|(p, _)| p.to_string())
        .collect();
    expect_that!(chosen, contains(eq("shape.$Circle.radius")));

    form.choose_variant(&NodePath::new("shape"), None)
        .expect("an optional enum can be cleared");
    let cleared = form.collect_values();
    let cleared_paths: Vec<String> = cleared.keys().map(ToString::to_string).collect();
    expect_that!(cleared_paths, elements_are![eq("name"), eq("shape")]);
    expect_that!(
        cleared.get("shape"),
        some(eq("")),
        "only the empty choice is left"
    );
}

#[gtest]
fn unsetting_a_required_enum_is_structurally_legal_but_fails_validation() {
    // Clearing is always allowed on the way through — `validate()` is what
    // decides whether leaving it unanswered is an error, exactly as it does for
    // an enum that was never answered at all. `Drawing.shape` is a bare `Shape`,
    // with no `Option` around it.
    let mut form = empty_form::<Drawing>(FormSpec::default());
    form.choose_variant(&NodePath::new("shape"), Some("Circle"))
        .expect("Circle is a variant");
    form.distribute_form_values(&[
        (NodePath::new("name"), "My Drawing".to_string()),
        (NodePath::new("shape.$Circle.radius"), "3.5".to_string()),
    ]);
    // Fully answered first, so the `none()` below can only be the clearing —
    // otherwise this would pass just as well against an unset that did nothing.
    expect_that!(form.validate(), some(anything()));

    form.choose_variant(&NodePath::new("shape"), None)
        .expect("clearing is structurally legal");
    expect_that!(form.validate(), none());
}

#[gtest]
fn unsetting_then_rechoosing_restores_what_was_typed() {
    // The payoff of the `$Variant` segment. The value map survives structural
    // edits, and clearing doesn't touch it, so the radius is still sitting under
    // `shape.$Circle.radius` when the user changes their mind.
    let mut form = empty_form::<Sketch>(FormSpec::default());
    form.choose_variant(&NodePath::new("shape"), Some("Circle"))
        .expect("Circle is a variant of Shape");
    form.distribute_form_values(&[
        (NodePath::new("name"), "Doodle".to_string()),
        (NodePath::new("shape.$Circle.radius"), "2.5".to_string()),
    ]);
    let store: ValuesByPath = form.collect_values();

    form.choose_variant(&NodePath::new("shape"), None)
        .expect("an optional enum can be cleared");
    // Pin the intermediate state, so this can't pass against an unset that
    // silently did nothing.
    expect_that!(
        form.validate(),
        some(eq(&Sketch {
            name: "Doodle".to_string(),
            shape: None
        }))
    );

    form.choose_variant(&NodePath::new("shape"), Some("Circle"))
        .expect("and chosen again");
    form.distribute_values(&store);

    expect_that!(
        form.validate(),
        some(eq(&Sketch {
            name: "Doodle".to_string(),
            shape: Some(Shape::Circle { radius: 2.5 }),
        }))
    );
}

#[gtest]
fn switching_variants_actually_edits_the_dom() {
    // Every other render assertion in this file reads the VIRTUAL dom, via
    // `dioxus_ssr::render`. A browser doesn't — it applies the mutation stream.
    // So a correct VDOM paired with an empty or wrong edit list looks perfect to
    // every one of them and is broken on the page.
    //
    // That is not hypothetical: before the select and its nodes shared one
    // `fieldset`, switching between two *fielded* variants produced a correct
    // VDOM and ZERO mutations, because the two arms of `render` were different
    // templates and the diff never reached the nodes. This test is the guard
    // for that whole class, so it asserts on edit counts rather than markup.
    let mut app = Harness::mount(PlotForm);
    let select = app.only_listener("change");

    for variant in ["Circle", "Square", "Circle"] {
        let before = app.html();
        let edits = app.fire("change", select, variant);
        expect_that!(
            app.html(),
            not(eq(&before)),
            "choosing {variant} should change what the form renders"
        );
        expect_that!(
            edits,
            gt(0),
            "...and the browser only learns about it through mutations"
        );
    }
}

// ── Whose error is it ────────────────────────────────────────────────────

#[component]
fn DrawingWithABadRadius() -> Element {
    let mut state = empty_form::<Drawing>(FormSpec::default());
    state
        .choose_variant(&NodePath::new("shape"), Some("Circle"))
        .expect("Circle is a variant of Shape");
    state.distribute_form_values(&[
        (NodePath::new("name"), "Doodle".to_string()),
        (NodePath::new("shape.$Circle.radius"), "abc".to_string()),
    ]);
    let _ = state.validate();
    let form = use_form(|| state);
    form.render(using_fns! {})
}

/// **A bad field INSIDE the chosen variant does not mark the variant
/// `<select>` invalid.** The choice itself is fine; it is `radius` that is
/// wrong, and it carries its own `aria-invalid`. So the select reads the
/// enum's own path only, never the paths under it.
#[gtest]
fn a_bad_field_in_the_variant_does_not_mark_the_choice_invalid() {
    let html = render_to_html(DrawingWithABadRadius);
    let tag_with = |needle: &str| {
        html.split_inclusive('>')
            .find(|tag| tag.contains(needle))
            .unwrap_or_else(|| panic!("no tag containing {needle} in:\n{html}"))
            .to_string()
    };
    expect_that!(
        tag_with(r#"name="shape.$Circle.radius""#),
        contains_substring(r#"aria-invalid="true""#)
    );
    expect_that!(tag_with("<select"), not(contains_substring("aria-invalid")));
}

// ── The select is named by the legend ────────────────────────────────────

/// **A variant select is named by its legend, through `aria-labelledby`.** The
/// legend is the field's only label, and a `<legend>` names its fieldset, not
/// the controls inside; without the reference the select has no accessible
/// name (axe `select-name`). The e2e test
/// `an_enums_variant_select_is_named_by_its_legend` proves the browser agrees;
/// this pins that the two ids MATCH, within one render.
#[gtest]
fn a_variant_select_points_at_its_legend() {
    let html = render_to_html(UnchosenDrawingForm);
    let legend_id = html
        .split(r#"<legend class="fx-legend fx-field-label" id=""#)
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .expect("the variant node renders a legend with an id");
    expect_that!(legend_id, ends_with("-shape-legend"));
    expect_that!(
        html,
        contains_substring(format!(r#"aria-labelledby="{legend_id}""#))
    );
}

/// **An author's `aria_labelledby` replaces formoxus's, never joins it.** The
/// attribute is an author key, and an enum field takes author keys a `<select>`
/// can carry; a second copy would leave which one wins up to the renderer.
#[gtest]
fn an_authors_aria_labelledby_replaces_the_legend_reference() {
    #[component]
    fn App() -> Element {
        let form = use_form(|| {
            empty_form(form! { Drawing { shape => { aria_labelledby: "my-heading" } } })
        });
        form.render(using_fns! {})
    }
    let html = render_to_html(App);
    expect_that!(html, contains_substring(r#"aria-labelledby="my-heading""#));
    expect_that!(html.matches("aria-labelledby").count(), eq(1));
}

// ── Renamed enums: facet's names are not the Rust names ──
//
// `#[facet(rename_all = …)]` gives each variant an effective name (`single`)
// beside its Rust name (`Single`). formoxus names variants by their Rust
// names throughout (choices, paths, the wire), but facet's
// `Partial::select_variant_named` matches effective names, so selecting a
// renamed variant by its Rust name failed in `validate()`. Found in apcsp,
// whose `SelectType` gained a facet `rename_all` for its storage.

/// A fieldless enum facet renames, like apcsp's `SelectType`.
#[derive(Facet, Clone, Debug, PartialEq)]
#[facet(rename_all = "snake_case")]
#[repr(u8)]
pub(crate) enum Select {
    Single,
    Multiple,
}

/// An enum facet renames whose variants carry fields, and whose Rust and
/// effective names differ in more than case.
#[derive(Facet, Clone, Debug, PartialEq)]
#[facet(tag = "type", rename_all = "snake_case")]
#[repr(u8)]
pub(crate) enum Figure {
    BigCircle { radius: f64 },
    Square { side: f64 },
}

#[derive(Facet, Clone, Debug, PartialEq)]
pub(crate) struct Quiz {
    pub select: Select,
    pub figure: Figure,
}

#[gtest]
fn a_renamed_enum_round_trips() {
    let quiz = Quiz {
        select: Select::Multiple,
        figure: Figure::BigCircle { radius: 2.5 },
    };
    let mut form = form_for(&quiz, FormSpec::default());
    expect_that!(form.validate(), some(eq(&quiz)));
    expect_that!(across_the_wire(&quiz), ok(eq(&quiz)));
}

#[gtest]
fn a_renamed_variant_is_chosen_by_its_rust_name() {
    let mut form = empty_form::<Quiz>(FormSpec::default());
    form.choose_variant(&NodePath::new("select"), Some("Single"))
        .expect("Single is a variant of Select");
    form.choose_variant(&NodePath::new("figure"), Some("Square"))
        .expect("Square is a variant of Figure");
    form.distribute_form_values(&[(NodePath::new("figure.$Square.side"), "3".to_string())]);
    expect_that!(
        form.validate(),
        some(eq(&Quiz {
            select: Select::Single,
            figure: Figure::Square { side: 3.0 },
        }))
    );
}
