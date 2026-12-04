//! The test suite, one module per concern.
//!
//! One integration target rather than one file per concern, which cargo would
//! turn into a dozen separate binaries: the modules share `render_to_html`, the
//! `Harness`, and the models in [`models`], and a dozen binaries would each
//! link dioxus to compile the same helpers again.
//!
//! Everything here is written from a *consumer's* position — `formoxus::`, not
//! `crate::` — which is the point of it living in `tests/`: it exercises the
//! same public surface a dependent crate gets, so an item that is unreachable
//! or un-nameable from outside fails here rather than passing quietly.
//!
//! Every `mod` needs `#[path]`. This file is the test binary's crate ROOT, and
//! a root resolves `mod foo;` to `foo.rs` beside itself — `tests/foo.rs`, which
//! cargo would then also auto-discover as a target of its own. The submodules
//! live in `tests/suite/` to stay out of that way, which costs one attribute
//! each.

use dioxus::prelude::*;

#[path = "suite/models.rs"]
pub mod models;

#[path = "suite/accept_multipart.rs"]
mod accept_multipart;
#[path = "suite/assignment_shape.rs"]
mod assignment_shape;
#[path = "suite/author_attrs.rs"]
mod author_attrs;
#[path = "suite/bound.rs"]
mod bound;
#[path = "suite/browser_validation.rs"]
mod browser_validation;
#[path = "suite/builtin_widgets.rs"]
mod builtin_widgets;
#[path = "suite/buttons.rs"]
mod buttons;
#[path = "suite/cet_types.rs"]
mod cet_types;
#[path = "suite/choices.rs"]
mod choices;
#[path = "suite/classes.rs"]
mod classes;
#[path = "suite/constraint_attrs.rs"]
mod constraint_attrs;
#[path = "suite/custom_fields.rs"]
mod custom_fields;
#[path = "suite/empty_strings.rs"]
mod empty_strings;
#[path = "suite/enums.rs"]
mod enums;
#[path = "suite/errors.rs"]
mod errors;
#[path = "suite/errors_by_path.rs"]
mod errors_by_path;
#[path = "suite/field_validators.rs"]
mod field_validators;
#[path = "suite/file_input.rs"]
mod file_input;
#[path = "suite/files.rs"]
mod files;
#[path = "suite/form_macro.rs"]
mod form_macro;
#[path = "suite/forms.rs"]
mod forms;
#[path = "suite/help_text.rs"]
mod help_text;
#[path = "suite/into_slot.rs"]
mod into_slot;
#[path = "suite/item_counts.rs"]
mod item_counts;
#[path = "suite/label_case.rs"]
mod label_case;
#[path = "suite/live_checks.rs"]
mod live_checks;
#[path = "suite/live_validation.rs"]
mod live_validation;
#[path = "suite/multipart.rs"]
mod multipart;
#[path = "suite/newtypes.rs"]
mod newtypes;
#[path = "suite/optional_containers.rs"]
mod optional_containers;
#[path = "suite/range.rs"]
mod range;
#[path = "suite/raw_items.rs"]
mod raw_items;
#[path = "suite/roundtrip.rs"]
mod roundtrip;
#[path = "suite/set_item_errors.rs"]
mod set_item_errors;
#[path = "suite/sets.rs"]
mod sets;
#[path = "suite/snapshot.rs"]
mod snapshot;
#[path = "suite/spec_constructors.rs"]
mod spec_constructors;
#[path = "suite/specs.rs"]
mod specs;
#[path = "suite/stale_choices.rs"]
mod stale_choices;
#[path = "suite/submissions.rs"]
mod submissions;
#[path = "suite/trim.rs"]
mod trim;
#[path = "suite/type_lists.rs"]
mod type_lists;
#[path = "suite/vecs.rs"]
mod vecs;
#[path = "suite/widgets.rs"]
mod widgets;
#[path = "suite/wire.rs"]
mod wire;

/// Render a component to HTML, with a real Dioxus runtime behind it.
///
/// Every render assertion has to come through here now. `FormState::render` takes
/// a `ValuesStore`, which only `use_store` can mint — and that's a hook, so it
/// needs a live runtime. Rendering stopped being a pure function of the form when
/// the values moved into a store.
/// A regex for a form's random id, as `use_form` picks it: 8 characters from
/// `[A-Za-z0-9]`, the first a letter. For `contains_regex` assertions, which
/// cannot spell out an id that differs on every render, but should still notice
/// if the format changes.
pub const FORM_ID: &str = "[A-Za-z][A-Za-z0-9]{7}";

/// What a choice field says for a key its list does not offer (decision
/// AW.2), from the page or forged. One copy, so the tests that pin it change
/// together.
pub const NOT_A_CHOICE: &str = "The choice you selected is not one of the allowed choices. It \
                                may have been deleted after your page showed it, but before \
                                you submitted.";

/// The notice on a field whose saved value its list no longer offers, when
/// the form is built from a model (decision AW.1): the value was dropped.
pub const SAVED_CHOICE_GONE: &str = "The choice saved here is no longer available. Choose another.";

/// The notice on a set that dropped ONE saved item for the same reason.
pub const ONE_SAVED_CHOICE_GONE: &str =
    "One of your saved choices is no longer available. It has been removed from the set.";

/// What a server handler sees of `model`: its wire form, accepted afresh by
/// an empty form, as `Submission::accept` does on every request.
///
/// The check `form_for(&m, …).validate() == Some(m)` cannot make: that path
/// keeps typed values and never rebuilds anything, so it "holds by
/// construction" (see `roundtrip`) and stayed green through #13, where every
/// enum's choice and every list's items were lost on the way to a server. So
/// every test that round-trips a model in memory also sends it across here.
pub fn across_the_wire<T>(model: &T) -> Result<T, formoxus::FormErrors>
where
    T: Clone + std::fmt::Debug + PartialEq + facet::Facet<'static>,
{
    let wire = formoxus::WireForm::from_model(model, formoxus::FormSpec::default());
    formoxus::Submission::accept(formoxus::FormSpec::default(), wire.values())
        .map(formoxus::Submission::into_model)
}

/// [`across_the_wire`] for a model holding types from a list: both sides of
/// the round trip build their spec with `types`, as a form from `form!` does
/// with its module's `FormoxusTypes`.
pub fn across_the_wire_with<T>(
    types: &'static formoxus::type_registry::TypeRegistry,
    model: &T,
) -> Result<T, formoxus::FormErrors>
where
    T: Clone + std::fmt::Debug + PartialEq + facet::Facet<'static>,
{
    let wire =
        formoxus::WireForm::from_model(model, formoxus::FormSpec::default().with_types(types));
    formoxus::Submission::accept(
        formoxus::FormSpec::default().with_types(types),
        wire.values(),
    )
    .map(formoxus::Submission::into_model)
}

// The suite's overrides: what an app's `main` would install (decisions AB.6
// and AF). `install` is once per process and the suite is one process, so this
// is the ONLY list installed, by every test that relies on it, through
// `install_overrides`. Everything else is found through each form's own list,
// which needs nothing installed.
//
// It includes the fixture library and replaces two of its types, which only
// `type_lists`' override tests build: `Stamp` with a field and a widget, and
// `Crest` with a field alone, which keeps the library's widget (decision AY). It also lists `Seal`, from a
// fixture list it does NOT include: an entry that is not a `replace` must not
// be installed, so the fixture's sealed card is untouched (AF.3). Not `pub`,
// so it has no replay macro (AI.3).
formoxus::types! {
    struct SuiteOverrides;
    include formoxus_fixture_lib::FixtureTypes;
    replace formoxus_fixture_lib::Stamp => field type_lists::LoudStamp, widget textarea,
    replace formoxus_fixture_lib::Crest => field type_lists::LoudCrest,
    formoxus_fixture_lib::Seal => field type_lists::LoudSeal,
}

/// Install the suite's overrides, once for the whole binary. A test whose
/// result depends on them calls this first; a test that must NOT see them
/// uses types they never name, because another test may have installed them
/// already.
pub fn install_overrides() {
    static INSTALLED: std::sync::Once = std::sync::Once::new();
    INSTALLED.call_once(SuiteOverrides::install);
}

/// The message `f` panics with. For a test that pins more than one part of a
/// message, which `#[should_panic(expected = …)]` cannot.
pub fn panic_message(f: impl FnOnce()) -> String {
    let payload =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).expect_err("expected a panic");
    payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| {
            payload
                .downcast_ref::<&str>()
                .map(std::string::ToString::to_string)
        })
        .unwrap_or_default()
}

pub fn render_to_html(app: fn() -> Element) -> String {
    let mut dom = VirtualDom::new(app);
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

/// The form, then `<pre id="store">` holding the store's keys, sorted: how a
/// test sees what a structural edit left in the value store.
pub fn with_store_keys<T>(form: formoxus::Form<T>) -> Element
where
    T: Clone + std::fmt::Debug + PartialEq + facet::Facet<'static> + 'static,
{
    let mut keys: Vec<String> = form
        .values()
        .paths_under(&formoxus::path::NodePath::root())
        .iter()
        .map(ToString::to_string)
        .collect();
    keys.sort();
    let keys = keys.join(" ");
    rsx! {
        {form.render(formoxus::using_fns! {})}
        pre { id: "store", "{keys}" }
    }
}

/// The keys `with_store_keys` rendered.
pub fn store_keys(html: &str) -> &str {
    let open = r#"<pre id="store">"#;
    let start = html.find(open).expect("the probe renders #store") + open.len();
    &html[start..start + html[start..].find("</pre>").unwrap()]
}

/// `html` with its form's random id replaced by `FORMID`, so two renders of
/// one form compare equal.
///
/// The id is read off the first `id="…"` that starts with one: 8 characters
/// and a `-`, as `NodeContext::id` builds them. Replacing that exact string,
/// rather than anything id-shaped, cannot touch a class or a value.
pub fn without_form_id(html: &str) -> String {
    let form_id = html.split("id=\"").skip(1).find_map(|rest| {
        let candidate = rest.get(..9)?;
        let (id, dash) = candidate.split_at(8);
        let mut chars = id.chars();
        let looks_like_one = dash == "-"
            && chars.next().is_some_and(|c| c.is_ascii_alphabetic())
            && chars.all(|c| c.is_ascii_alphanumeric());
        looks_like_one.then(|| id.to_string())
    });
    match form_id {
        Some(id) => html.replace(&id, "FORMID"),
        None => html.to_string(),
    }
}

// ── Driving a real interaction ───────────────────────────────────────────
//
// Rendering to HTML proves what a form *looks* like. These prove what it
// *does*: a DOM event goes in, an `Edit` travels through `use_form`'s callback
// into `FormState`, the schema rebuilds, and the new subtree comes back out.

use dioxus::core::{AttributeValue, ElementId, Mutation, Mutations};
use dioxus_html::{
    PlatformEventData, SerializedFocusData, SerializedFormData, SerializedHtmlEventConverter,
    SerializedKeyboardData, SerializedMouseData, set_event_converter,
};
use std::any::Any;
use std::rc::Rc;

/// A mounted app you can fire events at more than once.
///
/// The reason this is a struct and not a function: a structural edit rebuilds
/// part of the tree, so the second event's target may not be the element the
/// *first* rebuild registered. Listener ids are therefore accumulated across
/// every render rather than read once — `Harness` tracks registrations and
/// removals so `listeners()` always describes the tree as it stands now.
pub struct Harness {
    dom: VirtualDom,
    listeners: Vec<(String, ElementId)>,
    /// Each element's `aria-label`, for the ones whose label is dynamic (a
    /// formatted string, as every item button's is). A static attribute lives
    /// in the template and never crosses as a mutation, so it is not here.
    labels: Vec<(ElementId, String)>,
    /// Every listener ever registered, by event name, never pruned: how a test
    /// sees that an element was made again, since dioxus recycles element ids
    /// and the new one can have the old one's. See
    /// [`times_registered`](Self::times_registered).
    registered: Vec<String>,
}

// `VirtualDom` is not `Debug`, so it is left out rather than the whole impl
// being skipped. The listeners are the part a failing assertion is about
// anyway: `listeners()` is what these tests read.
impl std::fmt::Debug for Harness {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Harness")
            .field("listeners", &self.listeners)
            .field("labels", &self.labels)
            .field("registered", &self.registered)
            .finish_non_exhaustive()
    }
}

impl Harness {
    pub fn mount(app: fn() -> Element) -> Self {
        // A platform (web, desktop) normally installs this; a bare `VirtualDom`
        // has none, and without it a listener's `PlatformEventData -> FormData`
        // conversion has nothing to convert with. Idempotent, so every mount
        // can call it.
        set_event_converter(Box::new(SerializedHtmlEventConverter));
        let mut dom = VirtualDom::new(app);
        let mutations = dom.rebuild_to_vec();
        let mut harness = Harness {
            dom,
            listeners: Vec::new(),
            labels: Vec::new(),
            registered: Vec::new(),
        };
        harness.absorb(&mutations);
        harness
    }

    fn absorb(&mut self, mutations: &Mutations) {
        for edit in &mutations.edits {
            match edit {
                Mutation::NewEventListener { name, id } => {
                    self.listeners.push((name.clone(), *id));
                    self.registered.push(name.clone());
                }
                Mutation::RemoveEventListener { name, id } => {
                    self.listeners.retain(|(n, i)| !(n == name && i == id));
                }
                // A torn-down element takes its listeners with it, and dioxus
                // recycles the id — so dropping these matters for correctness,
                // not tidiness: a stale entry could name an element that is now
                // something else entirely. A keyed swap (a file input made
                // again on reset) tears its old element down with
                // `ReplaceWith`, not `Remove`.
                Mutation::Remove { id } | Mutation::ReplaceWith { id, .. } => {
                    self.listeners.retain(|(_, i)| i != id);
                    self.labels.retain(|(i, _)| i != id);
                }
                Mutation::SetAttribute {
                    name: "aria-label",
                    value,
                    id,
                    ..
                } => {
                    self.labels.retain(|(i, _)| i != id);
                    if let AttributeValue::Text(label) = value {
                        self.labels.push((*id, label.clone()));
                    }
                }
                _ => {}
            }
        }
    }

    /// Every element currently listening for `event`, in registration order —
    /// which for a fresh subtree is document order.
    pub fn listeners(&self, event: &str) -> Vec<ElementId> {
        self.listeners
            .iter()
            .filter(|(name, _)| name == event)
            .map(|(_, id)| *id)
            .collect()
    }

    /// The sole listener for `event`, asserting there is exactly one. Keeps a
    /// test from silently firing at the wrong widget when the markup grows.
    pub fn only_listener(&self, event: &str) -> ElementId {
        let found = self.listeners(event);
        assert_eq!(
            found.len(),
            1,
            "expected exactly one `{event}` listener, found {}",
            found.len()
        );
        found[0]
    }

    /// The one element listening for `event` whose `aria-label` is `label`.
    ///
    /// How a test picks one of several buttons a single edit revealed, which
    /// registration order cannot do: a list item brings ↑, ↓ and Remove at once.
    pub fn labelled(&self, event: &str, label: &str) -> ElementId {
        let found: Vec<ElementId> = self
            .listeners(event)
            .into_iter()
            .filter(|id| self.labels.iter().any(|(i, l)| i == id && l == label))
            .collect();
        assert_eq!(
            found.len(),
            1,
            "expected exactly one `{event}` listener labelled {label:?}, found {}",
            found.len()
        );
        found[0]
    }

    /// The elements listening for `event` that have no dynamic `aria-label`,
    /// in registration order: a button named by its own text ("Add",
    /// "Cancel") among others named by a label ("Remove item 1").
    pub fn unlabelled(&self, event: &str) -> Vec<ElementId> {
        self.listeners(event)
            .into_iter()
            .filter(|id| !self.labels.iter().any(|(i, _)| i == id))
            .collect()
    }

    /// Fire `event` at `id` with `value` as the widget's value, then flush the
    /// re-render so the next assertion sees the result. Returns how many DOM
    /// edits that re-render produced — see
    /// [`switching_variants_actually_edits_the_dom`] for why the count matters.
    ///
    /// Listeners register against `PlatformEventData`, not `FormData` — the
    /// event attribute macro does that conversion itself, inside the handler.
    /// Handing it a `FormData` directly fails the downcast at dispatch.
    pub fn fire(&mut self, event: &str, id: ElementId, value: &str) -> usize {
        let payload = PlatformEventData::new(Box::new(SerializedFormData::new(
            value.to_string(),
            Vec::new(),
        )));
        let dom_event: Event<dyn Any> = Event::new(Rc::new(payload), true);
        self.dom.runtime().handle_event(event, dom_event, id);
        let mutations = self.dom.render_immediate_to_vec();
        self.absorb(&mutations);
        mutations.edits.len()
    }

    /// Change the `<select multiple>` at `id` so `picked` is what is selected,
    /// then flush. Returns the edit count, like [`fire`](Self::fire).
    ///
    /// Its own method because a multi-select's handler reads `values()`, one
    /// pair per selected option, where `fire` sends only a `value`. Each pair
    /// is keyed `""`, as `dioxus-web` keys them by the select's `name` and
    /// `SelectMultiple` renders none.
    pub fn select(&mut self, id: ElementId, picked: &[&str]) -> usize {
        let values = picked
            .iter()
            .map(|entry| dioxus_html::SerializedFormObject {
                key: String::new(),
                text: Some((*entry).to_string()),
                file: None,
            })
            .collect();
        let payload = PlatformEventData::new(Box::new(SerializedFormData::new(
            picked.first().map_or(String::new(), ToString::to_string),
            values,
        )));
        let dom_event: Event<dyn Any> = Event::new(Rc::new(payload), true);
        self.dom.runtime().handle_event("change", dom_event, id);
        let mutations = self.dom.render_immediate_to_vec();
        self.absorb(&mutations);
        mutations.edits.len()
    }

    /// Pick `files` in the file input at `id`, as its `change`, then flush.
    /// Returns the edit count, like [`fire`](Self::fire). An empty `files` is
    /// the event a browser may send when the user cancels the dialog.
    ///
    /// The files ride in `values`, which is where the serialized event's
    /// `files()` reads them. The `value` is what a browser gives a file input,
    /// `C:\fakepath\` and the first file's name, so a widget that read it
    /// instead of `files()` would write the fake path to the store.
    ///
    /// **Never pass `SerializedFileData::empty()`:** its `name()` unwraps the
    /// file name of an empty path, and panics.
    pub fn pick_files(
        &mut self,
        id: ElementId,
        files: &[dioxus_html::SerializedFileData],
    ) -> usize {
        let values = files
            .iter()
            .map(|file| dioxus_html::SerializedFormObject {
                key: String::new(),
                text: None,
                file: Some(file.clone()),
            })
            .collect();
        let value = files.first().map_or(String::new(), |file| {
            format!(r"C:\fakepath\{}", file.path.display())
        });
        let payload = PlatformEventData::new(Box::new(SerializedFormData::new(value, values)));
        let dom_event: Event<dyn Any> = Event::new(Rc::new(payload), true);
        self.dom.runtime().handle_event("change", dom_event, id);
        let mutations = self.dom.render_immediate_to_vec();
        self.absorb(&mutations);
        mutations.edits.len()
    }

    /// How many listeners for `event` have ever been registered, counting
    /// removed ones. When it goes up, an element listening for `event` was
    /// made (or made again): what an element's id cannot say, since dioxus
    /// recycles ids.
    pub fn times_registered(&self, event: &str) -> usize {
        self.registered.iter().filter(|name| *name == event).count()
    }

    /// Click the element at `id`, then flush. Returns the edit count, like
    /// [`fire`](Self::fire).
    ///
    /// Separate from `fire` because the payload type has to match what the
    /// handler will convert to: a listener registers against `PlatformEventData`
    /// and the attribute macro downcasts inside, so handing an `onclick` a
    /// `SerializedFormData` fails the downcast at dispatch rather than at
    /// compile time.
    pub fn click(&mut self, id: ElementId) -> usize {
        let payload = PlatformEventData::new(Box::new(SerializedMouseData::default()));
        let dom_event: Event<dyn Any> = Event::new(Rc::new(payload), true);
        self.dom.runtime().handle_event("click", dom_event, id);
        let mutations = self.dom.render_immediate_to_vec();
        self.absorb(&mutations);
        mutations.edits.len()
    }

    /// Move focus off the element at `id`, as a `blur`, then flush. Returns the
    /// edit count, like [`fire`](Self::fire). A `blur` carries no value, so
    /// type into the field with `fire("input", …)` first.
    pub fn blur(&mut self, id: ElementId) -> usize {
        let payload = PlatformEventData::new(Box::new(SerializedFocusData::default()));
        let dom_event: Event<dyn Any> = Event::new(Rc::new(payload), true);
        self.dom.runtime().handle_event("blur", dom_event, id);
        let mutations = self.dom.render_immediate_to_vec();
        self.absorb(&mutations);
        mutations.edits.len()
    }

    /// Press `key` while the element at `id` has focus, as a `keydown`, then
    /// flush. Returns the edit count, like [`fire`](Self::fire).
    pub fn press(&mut self, id: ElementId, key: Key) -> usize {
        let payload = PlatformEventData::new(Box::new(SerializedKeyboardData::new(
            key,
            Code::Unidentified,
            Location::Standard,
            false,
            Modifiers::empty(),
            false,
        )));
        let dom_event: Event<dyn Any> = Event::new(Rc::new(payload), true);
        self.dom.runtime().handle_event("keydown", dom_event, id);
        let mutations = self.dom.render_immediate_to_vec();
        self.absorb(&mutations);
        mutations.edits.len()
    }

    pub fn html(&self) -> String {
        dioxus_ssr::render(&self.dom)
    }
}

/// The listeners in `after` that weren't in `before`.
///
/// How a test identifies a widget that an edit just revealed. Position won't
/// do it: registration order is the order dioxus creates dynamic nodes, not
/// document order, so "the second `change` listener" is not "the nested select."
pub fn new_since(before: &[ElementId], after: Vec<ElementId>) -> Vec<ElementId> {
    after
        .into_iter()
        .filter(|id| !before.contains(id))
        .collect()
}
