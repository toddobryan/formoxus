//! The two layers of a form.
//!
//! [`FormState<T>`] is the plain data: structure, typed values, errors, and the
//! variant answers that live nowhere else. No Dioxus runtime, no reactivity —
//! testable on its own. Lives in `state`, alongside its constructors
//! ([`form_for`]/[`empty_form`]).
//!
//! [`Form<T>`] is what a page holds: a `Signal` of that state, the live value
//! store beside it, and the callback a structural edit travels on. Built by
//! [`use_form`], defined here.
//!
//! [`FormSpec<T>`] is the author's declaration — title, per-field overrides,
//! validator, buttons — that `form!` builds and the shape walk applies as it
//! builds the tree. Lives in `spec`.

use crate::bound_field::{FieldEvent, FieldEventKind, OnFieldEvent};
use crate::buttons::{ButtonFn, ButtonSpec, ButtonType, Fns};
use crate::classes::Classes;
use crate::error::{FormAccessError, ValidationMessage};
use crate::file::{FileMeta, Multipart, MultipartFormData};
use crate::label_case::LabelCase;
use crate::nodes::{Drafts, Edit, FormWide, NodeContext, no_such_path};
use crate::path::{ModelPath, NodePath};
use crate::stores::{
    ErrorsByPath, ErrorsStore, ErrorsView, FilesByPath, FilesSignal, ValuesStore, ValuesView,
};
use crate::wire::WireForm;
use dioxus::html::FileData;
use dioxus::prelude::*;
use facet::Facet;
use formoxus_spec::FixedKey;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::{collections::HashMap, fmt::Debug, future::Future, pin::Pin, rc::Rc};

mod spec;
mod state;

pub use spec::{FieldSpec, FormSpec};
pub use state::{FormState, empty_form, form_for};

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct FormErrors {
    pub form: Vec<ValidationMessage>,
    pub fields: ErrorsByPath,
}

impl FormErrors {
    /// No error at all, form-level or a field's: how [`Form::absorb`] tells a
    /// save the server accepted from one it refused.
    pub(crate) fn is_empty(&self) -> bool {
        self.form.is_empty() && self.fields.is_empty()
    }

    pub fn paths(&self) -> Vec<NodePath> {
        self.fields.keys().cloned().collect()
    }

    /// The form-level messages alone — `messages_at(None)`'s `T` has nothing
    /// to infer it from at a `None` call site, so this is the ergonomic way
    /// to reach the same branch. Mirrors [`WireForm::form_error_messages`].
    ///
    /// [`WireForm::form_error_messages`]: crate::wire::WireForm::form_error_messages
    pub fn form_messages(&self) -> Vec<String> {
        self.form.iter().map(|e| e.0.clone()).collect()
    }

    /// The messages at `path`, or the form's own for `None`. A path is looked
    /// up as written: these errors hold no item keys, so a path naming one
    /// item (`path!(Quiz.answers[i])`, `path!(Post.tags[= "rust"])`) finds
    /// nothing here. Look one up through
    /// [`WireForm::errors_at`](crate::wire::WireForm::errors_at), which has them.
    pub fn messages_at<T>(&self, path: Option<ModelPath<T>>) -> Vec<String> {
        match path {
            None => self.form.iter().map(|e| e.0.clone()).collect(),
            Some(p) => self
                .fields
                .get(&NodePath::new(p.as_str().to_string()))
                .into_iter()
                .flatten()
                .map(|e| e.0.clone())
                .collect(),
        }
    }
}

// ── Button/provider slots ────────────────────────────────────────────────

/// A button handler that receives the form's validated `Model` — only called
/// once [`FormState::validate`] succeeds. `Rc`, not `Box`: the generated
/// `onclick`/`onsubmit` closures run on every click, and each run needs to
/// move an owned copy into a fresh `async move` block, so the handler itself
/// must be cheaply `Clone`. Single-threaded (WASM), so `Rc` over `Arc`.
pub type Handler<M> = Rc<dyn Fn(M) -> Pin<Box<dyn Future<Output = ()>>>>;

/// A button handler that runs unconditionally — no validation attempt, no
/// access to the model. For buttons like Cancel that must work even while the
/// form is invalid.
pub type UncheckedHandler = Rc<dyn Fn() -> Pin<Box<dyn Future<Output = ()>>>>;

/// A re-invokable async fetch a widget calls when it needs external data —
/// e.g. a picker's list of choices — supplied at the render call site rather
/// than baked into the form's declaration.
///
/// **A newtype, not a type alias — this is load-bearing, not stylistic.**
/// `UncheckedHandler` and a bare `Rc<dyn Fn() -> Pin<Box<dyn Future<Output =
/// C>>>>` are both zero-argument closures; the only difference is what the
/// future resolves to. As a type ALIAS, `Provider<()>` would be the exact same type as
/// `UncheckedHandler`, and the blanket impls `IntoSlot<UncheckedHandler> for
/// F` / `IntoSlot<Provider<C>> for F` below would then be the *same impl* at
/// `C = ()` — a hard `E0119` conflicting-implementation error, caught at the
/// two `impl` blocks themselves, not at any call site that might use `C = ()`.
/// Verified directly: writing both impls against the type-alias version fails
/// to compile at all. The newtype makes `Provider<C>` a distinct nominal type
/// regardless of `C`, so the two impls never unify.
pub struct Provider<C>(Rc<dyn Fn() -> Pin<Box<dyn Future<Output = C>>>>);

// Nothing to show: the one field is a boxed closure. This exists so a type
// holding a `Provider` can still derive `Debug` rather than having to
// hand-write one of its own.
impl<C> Debug for Provider<C> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Provider").finish_non_exhaustive()
    }
}

// Hand-written, not derived: `#[derive(Clone)]` on a generic newtype adds a
// spurious `C: Clone` bound — the same trap `Form`'s hand-written `Clone`
// documents — even though `Rc` is `Clone` regardless of what it wraps.
impl<C> Clone for Provider<C> {
    fn clone(&self) -> Self {
        Provider(self.0.clone())
    }
}

impl<C> Provider<C> {
    /// Call the provider. Returns the future directly rather than being
    /// `async fn`, so a caller still writes `provide.call().await` — the same
    /// shape as calling the wrapped `Rc<dyn Fn() -> ...>` directly, which a
    /// plain struct can't support: implementing the `Fn` traits by hand isn't
    /// available on stable.
    pub fn call(&self) -> Pin<Box<dyn Future<Output = C>>> {
        (self.0)()
    }
}

/// Wrap a plain async closure as a [`Handler`].
pub fn handler<M, F, Fut>(f: F) -> Handler<M>
where
    F: Fn(M) -> Fut + 'static,
    Fut: Future<Output = ()> + 'static,
{
    Rc::new(move |m| Box::pin(f(m)))
}

/// Wrap a plain async closure as an [`UncheckedHandler`].
pub fn unchecked_handler<F, Fut>(f: F) -> UncheckedHandler
where
    F: Fn() -> Fut + 'static,
    Fut: Future<Output = ()> + 'static,
{
    Rc::new(move || Box::pin(f()))
}

/// Wrap a plain async closure as a [`Provider`].
pub fn provider<C, F, Fut>(f: F) -> Provider<C>
where
    F: Fn() -> Fut + 'static,
    Fut: Future<Output = C> + 'static,
{
    Provider(Rc::new(move || Box::pin(f())))
}

/// Converts a bare closure into whichever slot type a generated slot struct's
/// field asks for, so the macro building that struct never has to know, per
/// field, whether it's a validated handler, an unchecked one, or a provider.
/// The macro emits `IntoSlot::into_slot(expr)` for every slot, and the
/// FIELD'S OWN TYPE — known from the struct definition the macro also
/// generated — selects which blanket impl below applies. The author writes a
/// bare closure and never names a wrapper.
///
/// `impl From<F> for Handler<M>` can't do this instead: `Handler<M>` is
/// `Rc<dyn Fn…>`, foreign on both sides of `From`, so coherence rejects it. A
/// local trait sidesteps that.
pub trait IntoSlot<T> {
    fn into_slot(self) -> T;
}

impl<F, M, Fut> IntoSlot<Handler<M>> for F
where
    F: Fn(M) -> Fut + 'static,
    Fut: Future<Output = ()> + 'static,
{
    fn into_slot(self) -> Handler<M> {
        handler(self)
    }
}

impl<F, Fut> IntoSlot<UncheckedHandler> for F
where
    F: Fn() -> Fut + 'static,
    Fut: Future<Output = ()> + 'static,
{
    fn into_slot(self) -> UncheckedHandler {
        unchecked_handler(self)
    }
}

impl<F, C, Fut> IntoSlot<Provider<C>> for F
where
    F: Fn() -> Fut + 'static,
    Fut: Future<Output = C> + 'static,
{
    fn into_slot(self) -> Provider<C> {
        provider(self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Contents {
    /// Live raw values by qualified path. Changes on every keystroke, and
    /// survives a schema rebuild because paths are stable under one.
    pub(crate) values: ValuesStore,
    /// The files the user picked, by qualified path; the store holds only
    /// their names. A kept file from the server (`FileUpload::Existing`) is
    /// never here, which is how a widget tells it from a pick.
    pub(crate) files: FilesSignal,
    /// How many times the form has been reset, which every file input uses
    /// as its `key`, so a reset makes a fresh element that has forgotten the
    /// user's pick. Read through
    /// [`BoundField::resets`](crate::bound_field::BoundField::resets).
    pub(crate) resets: Signal<u32>,
}

impl Contents {
    /// The file table as `distribute_files` takes it: each picked file's size
    /// and content type, with `stored: None`, which is what makes a pick
    /// `FileUpload::Chosen` rather than `Received` (the server's, which has
    /// the bytes). A kept file has no entry, so it stays `Existing`.
    ///
    /// Read with `peek`: a check runs in an event handler, and must not
    /// subscribe anything if it is ever called while rendering.
    pub(crate) fn files_by_path(&self) -> FilesByPath {
        self.files
            .peek()
            .iter()
            .map(|(path, file)| {
                (
                    path.clone(),
                    FileMeta {
                        content_type: file.content_type(),
                        size: file.size(),
                        stored: None,
                    },
                )
            })
            .collect()
    }

    /// Put `raw` in the value store at `path`, and nothing else. Telling the
    /// form is the caller's job: this sends no field event, so no live check
    /// follows, and a clean result is not made stale.
    ///
    /// **Two kinds of caller.** A widget writes through its bound field, whose
    /// [`input`](crate::bound_field::BoundField::input),
    /// [`change`](crate::bound_field::BoundField::change) and
    /// [`pick_file`](crate::bound_field::BoundField::pick_file) call this and
    /// then report the write. That is why this is `pub(crate)`: a widget
    /// writing here directly would go unchecked until submit. The form's own
    /// writes call this directly. `absorb`, `reset` and `apply_edit` each
    /// settle the field's errors themselves, and [`Form::write`] reports its
    /// write by sending `Written`.
    ///
    /// **`set` when the key is there, `insert` only when it is not.** Both wake
    /// this field's own readers, but `insert` also marks the map's keys as
    /// changed (dioxus-stores 0.7.10, `HashMap` `insert`). That wakes anything
    /// that read the whole map, as a custom adder counting its list's entries
    /// does, on every keystroke. Only a new key changes the keys.
    pub(crate) fn write_value(&self, path: &NodePath, raw: String) {
        let mut values = self.values;
        let populated = values.peek().contains_key(path);
        if populated {
            values.get_unchecked(path.clone()).set(raw);
        } else {
            values.insert(path.clone(), raw);
        }
    }
}

/// A live form: the state, the values beside it, and where a structural edit
/// goes.
///
/// `Copy`, so it drops into event handlers without ceremony.
#[derive(Debug)]
pub struct Form<T: Clone + Debug + PartialEq + Facet<'static> + 'static> {
    /// Structure, typed values, errors — and *answers*. Every enum's chosen
    /// variant and every list's items live here and only here, never in the
    /// store: they change through an [`Edit`], and they reach the wire from
    /// this state, as structure values ([`FormState::collect_values`]). That's
    /// why it's `FormState` and not `FormSchema`, and why it's a `Signal`: a
    /// structural edit rebuilds it and the page has to re-render.
    state_signal: Signal<FormState<T>>,
    /// What the form holds right now, wherever it came from (typed or picked
    /// by the user, loaded by `form_for`, absorbed from the wire): the value
    /// store, with each leaf's raw string, and the file table, with each
    /// picked file. One pair, made once in [`use_form`] and copied into every
    /// [`NodeContext`] and from there into every
    /// [`BoundField`](crate::bound_field::BoundField), so a widget's writes
    /// and the form's reads can never be two different stores. A file's NAME is in the value store like any leaf's value, and
    /// only the file itself is in the table. See [`Contents`].
    contents: Contents,
    /// Field errors by qualified path. See [`ErrorsView`].
    errors: ErrorsStore,
    /// The paths typed into since they were last checked (`ERRORS_PLAN.md`
    /// decision E). A blur checks only these, so tabbing through an empty
    /// field says nothing, and clicking in and out of one leaves a server's
    /// error standing.
    ///
    /// **Only event handlers touch it,** with `peek` and `write`. Nothing
    /// subscribes, so a write on every keystroke wakes nothing. Never `read()`
    /// it while rendering: whatever made that read would then re-render on
    /// every keystroke, and no test would fail.
    changed_paths: Signal<HashSet<NodePath>>,
    /// Where a structural edit goes. Closes over `state`, which is what lets the
    /// widget layer stay ignorant of `T` — [`NodeContext`] can't be generic
    /// without making every node type generic too.
    on_edit: Callback<Edit>,
    /// Where a widget reports a write or a blur, for the live check; see
    /// [`apply_field_event`]. Made once, by `use_callback` in [`use_form`],
    /// never by [`root_ctx`](Self::root_ctx): a `Callback` compares by
    /// identity, so a new one each render would make every widget's props
    /// unequal and re-render every field on every render.
    on_field_event: Callback<FieldEvent>,
    /// What [`Self::reset`] goes back to: the state as [`use_form`] first built
    /// it, before any edit, until a successful [`absorb`](Self::absorb) moves
    /// it to what the server saved (#25).
    ///
    /// A whole `FormState`, not just its leaves, because a reset has to undo
    /// STRUCTURAL edits too — items added to a `Vec`, a variant chosen. Those
    /// live in the state and nowhere else, so restoring only the raw strings
    /// would leave a form with the right values in the wrong shape.
    initial_signal: Signal<FormState<T>>,
    id: Signal<String>,
}

// Hand-written, not derived: `#[derive(Copy)]` would add a spurious `T: Copy`
// bound — the same trap `crate::fields` documents for `Default` — even though
// `Signal`, `Store` and `Callback` are each `Copy` regardless of what they wrap.
#[allow(clippy::expl_impl_clone_on_copy)]
impl<T: Clone + Debug + PartialEq + Facet<'static> + 'static> Clone for Form<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T: Clone + Debug + PartialEq + Facet<'static> + 'static> Copy for Form<T> {}

impl<T: Clone + Debug + PartialEq + Facet<'static> + 'static> Form<T> {
    /// Whether the browser's own constraint validation gates this form, with
    /// the whole cascade applied: what the form stated, else the app-wide
    /// [`Formoxus`](crate::defaults::Formoxus), else the built-in (`true`).
    ///
    /// When this is false the `<form>` renders `novalidate`, which is what
    /// lets formoxus's own validation and error rendering actually run — the
    /// browser would otherwise gate submit first and `onsubmit` would never
    /// fire. See [the `defaults` module](mod@crate::defaults).
    pub fn use_browser_validation(&self) -> bool {
        self.state_signal
            .peek()
            .use_browser_validation()
            .unwrap_or_else(|| crate::defaults::defaults().use_browser_validation)
    }

    /// Whether this form checks a field as the user goes, with the whole
    /// cascade applied: what the form stated, else the app-wide
    /// [`Formoxus`](crate::defaults::Formoxus), else the built-in (`true`).
    ///
    /// **Off is "only on submit", not "never stale".** A widget still reports
    /// every write, so a field checked clean drops its `aria-invalid="false"`
    /// the moment it changes; what turns off is the check that would follow.
    pub fn live_validation(&self) -> bool {
        self.state_signal
            .peek()
            .live_validation()
            .unwrap_or_else(|| crate::defaults::defaults().live_validation)
    }

    /// The casing this form's derived labels actually use, with the whole
    /// cascade applied: what the form stated, else the app-wide
    /// [`Formoxus`](crate::defaults::Formoxus), else the built-in.
    ///
    /// `peek`, not `read`, here and in the other settings: each is fixed for
    /// the life of the form, so subscribing a render scope to the whole state
    /// for it would re-render on every unrelated structural edit.
    pub fn label_case(&self) -> LabelCase {
        self.state_signal
            .peek()
            .label_case()
            .unwrap_or_else(|| crate::defaults::defaults().label_case)
    }

    /// The classes this form renders with: its own `classes:` if it gave
    /// one, else the app's, then each of its `classes_plus:` edits in order.
    /// Resolved here, at the `Form` boundary, like [`Self::label_case`].
    pub fn classes(&self) -> Classes {
        let state = self.state_signal.peek();
        let base = state
            .classes()
            .unwrap_or_else(|| crate::defaults::defaults().classes);
        state
            .class_edits()
            .iter()
            .fold(base, crate::classes::Classes::with_edit)
    }

    /// The live value store, keyed by qualified path.
    pub fn values(&self) -> ValuesView {
        ValuesView(self.contents.values)
    }

    pub fn errors(&self) -> ErrorsView {
        ErrorsView(self.errors)
    }

    /// Whether this form shows any error, form-level or on a field.
    pub fn has_errors(&self) -> bool {
        let errors = self.state_signal.read().ordered_errors(&self.errors.read());
        !errors.form.is_empty() || !errors.fields.is_empty()
    }

    /// The state as it currently stands. Reading this subscribes the caller to
    /// *structural* changes.
    pub fn state(&self) -> ReadSignal<FormState<T>> {
        self.state_signal.into()
    }

    /// The whole form — title, fields, errors, button row — with the handlers
    /// for this render.
    ///
    /// Handlers come in here rather than living in the `FormSpec` because they
    /// need what only the call site has: the `Form` itself (for `push_error`),
    /// current props, a `Navigator`. A form with no buttons passes
    /// `Fns::new()`.
    ///
    /// The shell lives here rather than on [`FormState`] because every button
    /// needs this handle to validate — `FormState` has the button *specs* but
    /// no way to run one.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "`using_fns!` builds this at the call site for this one call; taking it by value is the honest signature even though the body only reads it"
    )]
    pub fn render(&self, fns: Fns<T>) -> Element {
        let ctx = self.root_ctx();
        let state = self.state_signal.read();
        let buttons = state.buttons().to_vec();
        let problems = fns.reconcile(&buttons);

        // The submit button gets no `onclick`: native `type="submit"` already
        // routes both a click on it AND Enter-in-a-field through the form's
        // `onsubmit`, so one handler covers both. Wiring a click as well would
        // run it twice.
        let on_submit = buttons
            .iter()
            .find(|b| b.ty == ButtonType::Submit)
            .and_then(|b| fns.get(&b.name).cloned());
        let handle = *self;

        let rendered_buttons = self.render_buttons(&ctx, &buttons, &fns);

        rsx! {
            div {
                class: ctx.classes.fixed_class(FixedKey::Form, false),
                { state.render_title(&ctx) }
                form {
                    // Dioxus omits a boolean attribute whose value is false,
                    // so this is absent exactly when validation stays on —
                    // which matters, because in HTML a boolean attribute that
                    // is merely PRESENT is true, `novalidate="false"` included.
                    novalidate: !self.use_browser_validation(),
                    // Named by the title when there is one, which makes the
                    // form a landmark; see `FormState::render_title`.
                    aria_labelledby: state.title().map(|_| ctx.title_id()),
                    onsubmit: move |e: FormEvent| {
                        // Without this the browser navigates and the handler's
                        // future is dropped mid-flight.
                        e.prevent_default();
                        let on_submit = on_submit.clone();
                        async move {
                            if let Some(f) = on_submit {
                                run_button(&handle, f).await;
                            }
                        }
                    },
                    { state.render_fields(&ctx) }
                    { state.render_errors(&ctx) }
                    { render_problems(&ctx, &problems) }
                    { rendered_buttons }
                }
            }
        }
    }

    /// The button row, in declaration order. Nothing at all when the form
    /// declares none, so a view that hand-writes its own buttons is unaffected.
    fn render_buttons(&self, ctx: &NodeContext, buttons: &[ButtonSpec], fns: &Fns<T>) -> Element {
        if buttons.is_empty() {
            return rsx! {};
        }
        let handle = *self;
        // Resolved once for the item, not per button: it is the same cascade
        // answer for all of them, and `defaults()` needs a runtime.
        let label_case = self.label_case();
        let rendered = buttons
            .iter()
            .map(|b| {
                let f = fns.get(&b.name).cloned();
                let is_submit = b.ty == ButtonType::Submit;
                rsx! {
                    button {
                        key: "{b.name}",
                        r#type: "{b.ty.html_type()}",
                        class: ctx.classes.fixed_class(FixedKey::Button(b.ty), false),
                        // A button with nothing behind it is inert rather than
                        // absent: omitting it would hide the mistake, and a
                        // live `submit` with no handler would reload the page.
                        disabled: f.is_none(),
                        onclick: move |_| {
                            let f = f.clone();
                            async move {
                                if let Some(f) = f
                                    && !is_submit
                                {
                                    run_button(&handle, f).await;
                                }
                            }
                        },
                        "{b.label(label_case)}"
                    }
                }
            })
            .collect::<Vec<_>>();
        rsx! {
            // A grouping element so the button row is addressable as one
            // thing: `.fx-buttons` is the hook for laying it out, and
            // for opting its buttons out of any full-width rule a consumer's
            // stylesheet applies to form widgets.
            div { class: ctx.classes.fixed_class(FixedKey::ButtonRow, false), { rendered.into_iter() } }
        }
    }

    fn root_ctx(&self) -> NodeContext {
        NodeContext::root(FormWide {
            form_id: self.id.peek().clone(),
            contents: self.contents,
            on_edit: self.on_edit,
            on_field_event: OnFieldEvent {
                callback: Some(self.on_field_event),
                is_live: self.live_validation(),
            },
            label_case: self.label_case(),
            classes: Rc::new(self.classes()),
            errors: self.errors(),
        })
    }

    /// Add a form-level error — one that belongs to the form as a whole rather
    /// than to any field.
    ///
    /// The case this exists for is an answer that only the server has: "invalid
    /// credentials", "that username is taken". A field validator cannot produce
    /// it, because nothing local is wrong.
    ///
    /// **Cleared by the next [`validate`](Self::validate).** That is the intended
    /// lifetime, not a caveat: an error from the last round trip should not
    /// outlive the next submit. It also means a pushed error never blocks
    /// `validate`, since the clear happens first.
    ///
    /// Writing through a copy of the `Signal` keeps `&self` here, which is what
    /// lets `Form` stay `Copy` and drop into an event handler.
    pub fn push_error(&self, error: ValidationMessage) {
        let mut state = self.state_signal;
        state.write().errors.push(error);
    }

    /// Attach an error to one field by path — the per-field counterpart to
    /// [`push_error`](Self::push_error).
    ///
    /// For a server verdict that DOES know which field is wrong: "that
    /// username is taken" names the field, unlike "invalid credentials",
    /// which can't (nothing local says whether it was the username or the
    /// password). `Err` means `path` isn't a field this form has — a caller
    /// bug (a typo, or a path that assumes a shape the model doesn't have),
    /// not something a user's input can trigger.
    ///
    /// **Cleared by the next [`validate`](Self::validate)**, same lifetime as
    /// `push_error` and for the same reason — inherited for free, not
    /// special-cased here: [`FormState::validate`] empties `field_errors` before
    /// it checks anything, so a stale server-pushed error cannot outlive the
    /// next submit.
    ///
    /// **Takes a [`ModelPath`], not a `&str`**, so a misspelled field is a compile
    /// error rather than this `Err`. One item is named as `path!` spells it, by
    /// index (`path!(M.venues[i].city)`) or by value (`path!(Post.tags[= "rust"])`),
    /// and resolved to that item's key here. The `Err` remains for what the type
    /// cannot know: an index past the end, a value no item holds, a field of a
    /// variant that is not the chosen one, or a part of the model this form
    /// does not cover.
    pub fn push_field_error(
        &self,
        path: &ModelPath<T>,
        message: &str,
    ) -> Result<(), FormAccessError> {
        with_errors(
            self.state_signal,
            self.errors,
            self.changed_paths,
            |state| state.push_field_error(path, message),
        )
    }

    /// Put a server's validation back onto the form — the return leg of a submit.
    ///
    /// The counterpart to [`FormState::collect_errors`].
    ///
    /// Its paths are [`NodePath`]s that came off the
    /// wire, where they are plain strings, so this is the
    /// one error path that a `ModelPath<T>` cannot protect — an `Err` here means the
    /// server (or a malicious user) named a field this form does not have,
    /// which is a mismatch between the two sides' specs rather than anything
    /// a normal user did.
    ///
    /// **Cleared by the next [`validate`](Self::validate)**, like every other
    /// pushed error.
    pub fn distribute_errors(&self, errors: &FormErrors) -> Result<(), FormAccessError> {
        let unclaimed = with_errors(
            self.state_signal,
            self.errors,
            self.changed_paths,
            |state| {
                state.errors.clone_from(&errors.form);
                state.field_errors.clear();
                state.distribute_errors(errors.fields.clone())
            },
        );

        if unclaimed.is_empty() {
            Ok(())
        } else {
            let paths: String = unclaimed
                .keys()
                .map(NodePath::as_str)
                .collect::<Vec<_>>()
                .join(", ");
            Err(FormAccessError(format!(
                "Errors appeared for form paths that don't exist: {paths}"
            )))
        }
    }

    /// This form as plain data, ready to cross a server-fn boundary.
    ///
    /// Carries the live values and whatever errors currently stand. Neither
    /// [`Form`] nor [`FormState`] can cross one — see [`crate::wire`] for why
    /// the spec travels as code instead.
    pub fn to_wire(&self) -> WireForm<T> {
        // From the STORE, not from `state.collect_values()`. The store is what the
        // user has typed; the state holds whatever the last `apply` put there,
        // so reading the state would ship a payload missing every edit since.
        let state = self.state_signal.read();
        WireForm::new(
            state.ordered_values(&self.contents.values.read()),
            state.ordered_errors(&self.errors.read()),
        )
    }

    /// This form as one multipart request: [`to_wire`](Self::to_wire)'s
    /// [`WireForm`] first, then each file the user picked. A form with a
    /// [`FileUpload`](crate::file::FileUpload) sends this in place of
    /// `to_wire()`: `form.absorb(submit(form.to_multipart()).await?)`.
    ///
    /// Only files the form still has are sent. The file table keeps a file
    /// picked inside a list item since removed, or under a variant since
    /// switched away from, so this walks the form's own paths and looks each
    /// up, rather than walking the table. That also puts the files in the
    /// form's order, so the same form sends the same request whatever the
    /// user picked first. A kept file (`Existing`) is not sent: the wire part
    /// carries its name, which is all there is.
    pub fn to_multipart(&self) -> Multipart<T> {
        let state = self.state_signal.read();
        let mut wire_form = self.to_wire();
        let form_files = self.contents.files.peek();
        let mut files: Vec<(NodePath, FileData)> = Vec::new();
        let mut file_sizes: IndexMap<NodePath, u64> = IndexMap::default();
        for path in state.paths(Drafts::Exclude) {
            let maybe_file = form_files.get(&path);
            if let Some(f) = maybe_file {
                files.push((path.clone(), f.clone()));
                file_sizes.insert(path, f.size());
            }
        }
        wire_form.set_file_sizes(file_sizes);

        Multipart(MultipartFormData::OnClient { wire_form, files })
    }

    /// Take a server's reply back into the live form: its values, then its
    /// errors.
    ///
    /// **Empty values mean "leave the values alone."** A rejection normally
    /// sends errors only, since the client still holds what it submitted; a
    /// server that normalized something sends values back too.
    ///
    /// **A reply with no errors is a save, and moves what [`reset`](Self::reset)
    /// returns to.** From then on a reset goes back to the form as it stood
    /// once the reply was applied: the values on screen, the server's where it
    /// sent any, and the items and variants the user added or chose, with no
    /// errors. A reply with any error, a field's or a form-level one, is a
    /// save the server refused, and a reset still goes back to the version from
    /// before it, not to the values it refused. A dev's code is the same
    /// either way: `form.absorb(save(form.to_wire()).await?)`.
    ///
    /// **After a save, each picked file is the form's kept file at once**, not
    /// only after a reset: the view says `Current file: …`, the browser's file
    /// input is made again (as on a reset, the only way to clear it), and a
    /// second submit sends no file, since the server already has it. The name
    /// it shows is the one in the store, so a server that stores a file under
    /// another name (`IfExists::Version`'s `essay (1).pdf`) should reply with
    /// [`WireForm::from_model`] of the saved record, whose name then wins. A
    /// reply with no values keeps the name the user's file had.
    ///
    /// Values are written per path rather than by replacing the map, for the
    /// reason [`reset`](Self::reset) documents: each input's own subscription
    /// has to fire. Expect every field whose value changed to re-render, which
    /// is a broader invalidation than a keystroke and exactly what a
    /// round-trip should produce.
    ///
    /// **Structure is not rebuilt.** Values land in the map, but which paths
    /// get *rendered* is decided by the state's schema, so a server cannot add
    /// an item or choose a variant this way — only change what is already there.
    /// A reply from [`WireForm::from_model`] does CARRY structure (each enum's
    /// variant name, each list's item keys), and those entries are written into
    /// the store like any other, deliberately: nothing reads a structure path
    /// from the store ([`to_wire`](Self::to_wire) and [`validate`](Self::validate)
    /// take structure from the state), so they sit there unread, and a key that
    /// turns up where one should have been read is easier to debug present than
    /// filtered away.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "the caller is done with it: a `WireForm` arrives from a server fn and is consumed here, so `form.absorb(create_account(form.to_wire()).await?)` reads straight through. A reference would force every caller to bind it first"
    )]
    pub fn absorb(&self, wire: WireForm<T>) -> Result<(), FormAccessError> {
        for (path, raw) in wire.values() {
            self.contents.write_value(path, raw.clone());
        }
        self.distribute_errors(wire.errors())?;
        // Decided from the reply, not the form: a reply with an error at a
        // path that doesn't exist has already returned above, and was no save.
        if wire.errors().is_empty() {
            let mut initial = self.initial_signal;
            initial.set(self.saved_state());
            self.forget_picks();
        }
        Ok(())
    }

    /// The state a successful [`absorb`](Self::absorb) makes the new reset
    /// snapshot: the live state, for its structure (the items added and the
    /// variants chosen live only there), with the store's values distributed
    /// into it, which by then include the server's.
    ///
    /// Through `ordered_values`, the bridge `validate` crosses, which leaves
    /// out drafts: a draft is never sent, so it was never saved, and keeps the
    /// state's own text, which is empty, since a draft's text lives only in the
    /// store.
    ///
    /// Taken after the store's writes and before [`forget_picks`](Self::forget_picks),
    /// which doesn't touch the store: each file's name is already there.
    fn saved_state(&self) -> FormState<T> {
        let mut saved = self.state_signal.peek().clone();
        let values = saved.ordered_values(&self.contents.values.peek());
        saved.distribute_values(&values);
        // Every file is now kept, so `Existing`. The clone can still carry the
        // size and type the last `validate` gave a pick; nothing reads them
        // before `distribute_files` replaces them, but the snapshot shouldn't
        // hold a pick that no longer exists.
        saved.distribute_files(&FilesByPath::new());
        // `reset` restores these through `with_errors`. The working state's
        // are already empty (`with_errors` takes `field_errors` back out, and
        // the reply had no form-level ones); cleared so nothing rests on it.
        saved.errors.clear();
        saved.field_errors.clear();
        saved
    }

    /// Forget every file the user picked: empty the table, and make every file
    /// input again. What [`reset`](Self::reset) and a successful
    /// [`absorb`](Self::absorb) both end with.
    fn forget_picks(&self) {
        // The whole table, not path by path: nothing is picked anywhere now,
        // and a stale pick under a removed item goes with the rest.
        let mut files = self.contents.files;
        files.write().clear();
        // A new number is a new `key` on every file input, so Dioxus drops
        // each one and makes it again, empty: a script cannot clear what a
        // file input shows any other way.
        let mut resets = self.contents.resets;
        resets.with_mut(|n| *n = n.wrapping_add(1));
    }

    /// Apply a structural edit from code: add, remove or move an item, or choose
    /// a variant. It goes the way formoxus's own buttons send theirs, so an item
    /// added with a [`ItemValue`](crate::nodes::ItemValue) has its values in the
    /// store, where `validate` and `to_wire` read them, as well as in the tree.
    ///
    /// Unlike a button, which can only log a rejected edit, this returns it.
    /// `Ok(Some(path))` is an item it created (`answers.#3`), so a caller can find
    /// it; `Ok(None)` is every other edit.
    pub fn edit(&self, edit: &Edit) -> Result<Option<NodePath>, FormAccessError> {
        apply_edit(
            self.state_signal,
            self.contents,
            self.errors,
            self.changed_paths,
            self.live_validation(),
            edit,
        )
    }

    /// Put the form back the way [`use_form`] built it, or the way the last
    /// successful [`absorb`](Self::absorb) left it.
    ///
    /// Everything since goes: edited values, validation errors, and structural
    /// edits like added items or a chosen variant. A form built with
    /// [`form_for`] returns to that model's values; one built with
    /// [`empty_form`] goes back to empty. Once a reply with no errors has been
    /// absorbed, the form returns to what was saved instead: a dev who keeps
    /// the form on screen after a save gets a reset to the saved values, not
    /// to the ones from before it.
    ///
    /// **A `type="reset"` button does not do this on its own.** Native reset
    /// restores the DOM's own idea of each widget's initial value, but every
    /// formoxus input is controlled — its value comes from the store on the
    /// next render — so the old values would reappear immediately. The state
    /// is the thing that has to change.
    ///
    /// **Picked files go too,** and every file input is made again. An edit
    /// form shows the server's file once more (`Current file: …`), and the
    /// browser's file input forgets the user's pick, which a script cannot
    /// clear any other way.
    pub fn reset(&self) {
        let fresh = self.initial_signal.peek().clone();
        let leaves = fresh.leaf_values();
        with_errors(
            self.state_signal,
            self.errors,
            self.changed_paths,
            |state| *state = fresh,
        );
        // Written per path rather than by replacing the map, so each input's
        // own subscription fires. Paths that only existed because of an edit
        // being undone are left behind as stale keys; nothing reads them, since
        // the restored schema is what decides which paths get rendered, and
        // `distribute_values` treats an absent path as empty either way.
        for (path, raw) in leaves {
            self.contents.write_value(&path, raw);
        }
        self.forget_picks();
    }

    pub fn validate(&self) -> Option<T> {
        // The argument comes from the STORE. `state.collect_values()` would be the
        // state applied to itself — a no-op that discards every keystroke, and
        // then validates the stale values it kept.
        with_errors(
            self.state_signal,
            self.errors,
            self.changed_paths,
            |state| {
                let values = state.ordered_values(&self.contents.values.read());
                state.distribute_values(&values);
                state.distribute_files(&self.contents.files_by_path());
                state.validate()
            },
        )
    }

    /// Put `raw` in the field at `path`, as if the user had typed it: a value
    /// set from code, such as a button that fills in a default, or a test.
    ///
    /// ```ignore
    /// form.write(&path!(Signup.name), "Grace")?;
    /// ```
    ///
    /// **Raw, not typed.** The store holds what a user would type, and a
    /// `ModelPath` knows its model but not its leaf's type, so there is
    /// nothing to convert a typed value with. `raw` goes through the field's
    /// own parsing when the form is next validated, as a keystroke would.
    ///
    /// **Never runs a live check.** A clean result goes stale, so the field
    /// stops claiming `aria-invalid="false"` about a value it has not checked.
    /// Errors the field is showing stay until the next
    /// [`validate`](Self::validate), and the field does not count as typed
    /// into, so leaving it later checks nothing. For a structural change (an
    /// item added, a variant chosen), use [`edit`](Self::edit).
    ///
    /// A path with an index (`path!(Quiz.answers[i])`) is resolved to that
    /// item's key, as [`push_field_error`](Self::push_field_error) does.
    ///
    /// # Errors
    ///
    /// When no field renders `path` now: an index past the end, a path ending
    /// at a struct or list rather than a value, or a field of a variant that
    /// is not the chosen one. Nothing is written then.
    pub fn write(
        &self,
        path: &ModelPath<T>,
        raw: impl Into<String>,
    ) -> Result<(), FormAccessError> {
        // Two `peek()`s, not one guard bound to a `let`: the guard would still
        // be held below, and `apply_field_event` is free to write the state.
        let key = self.state_signal.peek().key_for(path, None);
        if !self.state_signal.peek().leaf_values().contains_key(&key) {
            return Err(no_such_path(path));
        }
        self.contents.write_value(&key, raw.into());
        OnFieldEvent {
            callback: Some(self.on_field_event),
            is_live: false,
        }
        .send(&key, FieldEventKind::Written);
        Ok(())
    }
}

/// Run one button's handler.
///
/// **The `ButtonFn` variant decides how it is called, not the spec's
/// `invocation`** — it is the only thing that *can* decide, since a validated
/// handler takes a model and an unchecked one takes nothing, and no amount of
/// declared intent conjures the right arity at runtime. A spec that disagrees
/// with the closure it was given is reported by [`Fns::reconcile`] instead, so
/// the disagreement is visible rather than silently resolved.
async fn run_button<T>(form: &Form<T>, f: ButtonFn<T>)
where
    T: Clone + Debug + PartialEq + Facet<'static> + 'static,
{
    match f {
        ButtonFn::Validated(h) => {
            // No model, no call: the errors `validate` just wrote are already
            // on the fields, so the page explains itself.
            if let Some(model) = form.validate() {
                h(model).await;
            }
        }
        ButtonFn::Unchecked(h) => h().await,
    }
}

/// Handler/spec mismatches, rendered beside the form's own errors and marked
/// apart from them — these are a programming mistake, not something the person
/// filling in the form did.
fn render_problems(ctx: &NodeContext, problems: &[String]) -> Element {
    if problems.is_empty() {
        return rsx! {};
    }
    let problems = problems.to_vec();
    rsx! {
        ul {
            class: ctx.classes.fixed_class(FixedKey::ButtonProblems, false),
            for p in problems {
                li { class: ctx.classes.fixed_class(FixedKey::ButtonProblem, false), "{p}" }
            }
        }
    }
}

/// Make a [`FormState`] live.
///
/// ```ignore
/// use_form(|| empty_form(question_form()))       // create
/// use_form(|| form_for(&question, question_form()))  // edit
/// ```
///
/// **A thunk, not a value.** Building a `FormState` means walking `T`'s facet
/// shape and allocating a `Vec<Box<dyn Node>>`, and `use_signal`'s
/// initializer runs exactly once — so a value argument would be constructed on
/// every render of the calling component and thrown away every time but the
/// first. Deferring it costs one `||` and means the walk happens once.
///
/// One hook rather than a create/edit pair, because the branch happens *inside*
/// the closure, which isn't a hook call, so the rules of hooks don't care:
///
/// ```ignore
/// let form = use_form(|| match existing.as_ref() {
///     Some(model) => form_for(model, question_form()),
///     None => empty_form(question_form()),
/// });
/// ```
///
/// **The state is built once and never tracked.** The closure running once looks
/// like the form follows its input, and it does not. For a model arriving from a
/// `use_server_future`, put the form in its own component that takes the model
/// as a prop — it then can't mount before the data exists — and give it a `key:`
/// so a *different* model remounts it.
pub fn use_form<T: Clone + Debug + PartialEq + Facet<'static> + 'static>(
    state: impl FnOnce() -> FormState<T>,
) -> Form<T> {
    // The snapshot `reset` returns to, until a successful `absorb` moves it.
    // It comes first because the state
    // handed in can already hold errors: those belong in the snapshot and the
    // store, while the working state starts with `field_errors` empty, and
    // clearing a copy here avoids writing to a signal during render.
    let initial = use_signal(state);
    let state = use_signal(move || {
        let mut working = initial.peek().clone();
        working.field_errors.clear();
        working
    });
    let mut new_blank_item = use_signal(|| None::<NodePath>);
    let changed_paths = use_signal(HashSet::new);
    let contents: Contents = Contents {
        // `peek`, not `read`: seeding the store must not subscribe this component to
        // the state, or every structural edit would re-run the initializer's scope
        // for nothing.
        // Re-collected into a `HashMap`: the store cannot hold the `IndexMap`
        // `collect_values` returns — see `ValuesStore`.
        values: use_store(move || {
            state
                .peek()
                .leaf_values()
                .into_iter()
                .collect::<HashMap<_, _>>()
        }),
        files: use_signal(IndexMap::new),
        resets: use_signal(|| 0),
    };
    let errors = use_store(move || {
        initial
            .peek()
            .field_errors
            .iter()
            .map(|(path, messages)| (path.clone(), Some(messages.clone())))
            .collect::<HashMap<_, _>>()
    });
    // Resolved here, at the form's boundary, as `Form::live_validation`
    // resolves it, so the callback never reads context from inside an event.
    let is_live = state
        .peek()
        .live_validation()
        .unwrap_or_else(|| crate::defaults::defaults().live_validation);
    let on_edit = use_callback(move |edit: Edit| {
        match apply_edit(state, contents, errors, changed_paths, is_live, &edit) {
            // Not in a set: its Add made an item from the draft, and focus
            // stays in the draft for the next one (`DraftAdder`).
            Ok(Some(item))
                if matches!(edit, Edit::AddItem { value: None, .. })
                    && !state.peek().is_set(edit.path()) =>
            {
                new_blank_item.set(Some(item));
            }
            // Editing a set's item, or stopping, hands back its draft, where
            // the user goes on typing.
            Ok(Some(draft)) if matches!(edit, Edit::EditItem { .. }) => {
                new_blank_item.set(Some(draft));
            }
            Ok(_) => {}
            Err(e) => {
                // An unknown variant name has already been recorded at the enum's path, in
                // the store, so it renders beside the select. Anything else is a bug or a
                // forged event — log rather than panic, since on wasm a panic aborts instead
                // of reaching an `ErrorBoundary`.
                warn!("rejected form edit: {e}");
            }
        }
    });

    let on_field_event = use_callback(move |event: FieldEvent| {
        apply_field_event(state, contents, errors, changed_paths, &event);
    });

    let form_id = dioxus_fullstack_core::use_server_cached(new_form_id);
    let id = form_id.clone();
    use_effect(move || {
        if let Some(item) = new_blank_item() {
            document::eval(&format!(
                "document.querySelector(`[id^='{id}-'][name='{item}'], \
                [id^='{id}-'][name^='{item}.']`)?.focus()"
            ));
        }
    });

    Form {
        state_signal: state,
        contents,
        errors,
        changed_paths,
        on_edit,
        on_field_event,
        initial_signal: initial,
        id: use_signal(|| form_id),
    }
}

/// Apply `edit` to the live form: the state, and then the store where the edit
/// leaves the two apart. Shared by `use_form`'s `on_edit`, which formoxus's own
/// buttons call and which can only log a failure, and [`Form::edit`], which
/// returns it.
///
/// `is_live` is the form's resolved `live_validation`: with it on, an edit
/// that changes how many items a list or set holds re-checks the container's
/// own errors (see [`check_item_count`]).
fn apply_edit<T: Clone + Debug + PartialEq + Facet<'static> + 'static>(
    mut state: Signal<FormState<T>>,
    mut contents: Contents,
    errors: ErrorsStore,
    changed_paths: Signal<HashSet<NodePath>>,
    is_live: bool,
    edit: &Edit,
) -> Result<Option<NodePath>, FormAccessError> {
    // Found before the edit, while the item is still there to look up.
    let removed = match edit {
        Edit::RemoveItem { path, index } => item_path_at(&state.peek(), path, *index),
        _ => None,
    };
    // A set's Add makes an item of its draft, whose values only the store has
    // (`SETS_PLAN.md` 7c). For a list there are no drafts, so nothing.
    if let Edit::AddItem {
        path, value: None, ..
    } = edit
    {
        let drafts = state.peek().draft_values(path, &contents.values.read());
        if !drafts.is_empty() {
            state.write().distribute_values(&drafts);
        }
    }
    // Its own statement, so the write guard is dropped before `peek` below.
    let created = with_errors(state, errors, changed_paths, |state| state.edit(edit))?;
    // A removed item's leaves would otherwise outlive it in the store. Nothing
    // reads them back by path, since a key is never reused and `to_wire` reads
    // only the items the state still has. But a widget reading the store WHOLE
    // would see what the user deleted: an adder leaving out the choices already
    // in its list would go on leaving out a removed one. By prefix rather than
    // the item's current leaves, so an unchosen variant's values go too.
    if let Some(item) = removed {
        contents.values.retain(|path, _| !path.starts_with(&item));
    }
    // A filled item was built from its value, so the TREE has its values, but
    // widgets, `validate` and `to_wire` read the STORE. Copy the new item's
    // leaves across, overwriting, so nothing stale can shadow them. A blank item
    // needs nothing: absent is already `""`.
    //
    // The same for a set's draft, refilled with an item's values or emptied
    // when an edit starts or stops (box 8): only the tree has them.
    if let (Some(item), Edit::AddItem { value: Some(_), .. } | Edit::EditItem { .. }) =
        (&created, edit)
    {
        for (path, raw) in state.peek().leaf_values() {
            if path.starts_with(item) {
                contents.write_value(&path, raw);
            }
        }
    }
    // Last, once the store holds what the edit left: the count check reads it.
    if matches!(edit, Edit::AddItem { .. } | Edit::RemoveItem { .. }) {
        check_item_count(state, contents, errors, edit.path(), is_live);
    }
    Ok(created)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum AtPath {
    ShowsErrors, // get(path) is Some(Some(non_empty_list))
    Clean,       // get(path) is Some(Some(empty_list))
    Nothing,     // get(path) is Some(None) or None
}

/// Apply one [`FieldEvent`] to the live form, deciding whether `path` is
/// checked now (`ERRORS_PLAN.md` decisions A and E: reward early, punish
/// late).
///
/// 1. **Written**, to a field showing errors: check it at once, so an error
///    goes on the keystroke that fixes it, and take it out of
///    `changed_paths`, since it has just been checked.
/// 2. **Written**, to a field checked and clean: write `None` over that
///    result, because it judged the value before this keystroke and would
///    otherwise render as `aria-invalid="false"`, a claim that the new value
///    passed. Then mark the field typed into.
/// 3. **Written**, to a field never checked or cleared: mark it typed into,
///    and nothing else, so nobody is scolded mid-word.
/// 4. **Blurred**: check the field only if it was typed into since its last
///    check. Tabbing through an empty required field then says nothing, and
///    clicking in and out of a field leaves a server's error standing.
///
/// **A free function, not a `Form` method,** for the reason `apply_edit` is
/// one: the `Callback` that calls it is made in `use_form` before the `Form`
/// exists, so it closes over the signals and stores instead.
///
/// Writes only the error store and `changed_paths`, never the state, so the
/// form does not re-render; see [`check_live`].
fn apply_field_event<T>(
    state: Signal<FormState<T>>,
    contents: Contents,
    mut errors: ErrorsStore,
    mut changed_paths: Signal<HashSet<NodePath>>,
    event: &FieldEvent,
) where
    T: Clone + Debug + PartialEq + Facet<'static> + 'static,
{
    let path: &NodePath = &event.path;
    let at_path = match errors.peek().get(path) {
        Some(Some(v)) if !v.is_empty() => AtPath::ShowsErrors,
        Some(Some(_)) => AtPath::Clean,
        _ => AtPath::Nothing,
    };

    // Not live (`live_validation: false`): nothing is checked until submit,
    // and the typed-into set is not kept, since nothing would read it. A
    // keystroke still makes a clean result stale, though: `aria-invalid="false"`
    // is a claim about the value, and the value just changed.
    if !event.is_live {
        if at_path == AtPath::Clean {
            errors.insert(path.clone(), None);
        }
        return;
    }

    match event.kind {
        FieldEventKind::Written => match at_path {
            AtPath::ShowsErrors => {
                check_live(state, contents, errors, path);
                changed_paths.write().remove(path);
            }
            AtPath::Clean => {
                errors.insert(path.clone(), None);
                changed_paths.write().insert(path.clone());
            }
            AtPath::Nothing => {
                changed_paths.write().insert(path.clone());
            }
        },
        FieldEventKind::Blurred => {
            if changed_paths.write().remove(path) {
                check_live(state, contents, errors, path);
            }
        }
    }
}

/// After an edit that added or removed an item, re-check the list's or
/// set's OWN errors, at `container`: `min_items` and `max_items`.
///
/// A leaf is checked on blur, once the user has finished typing. An Add or a
/// Remove is finished the moment it happens, a tick of a set widget's box
/// included, so it is a write and a blur at once and is checked right away:
/// meeting `min_items` clears a submit's "Add at least 1 item.", and going
/// under it says so then, not at the next submit. Only the container's path is
/// written, so a blank item just added shows no errors of its own yet.
///
/// One place, rather than in each widget, so every set widget a dev writes,
/// and a list's own Add and Remove buttons, get it without doing anything.
///
/// Not live: nothing is checked until submit, but a clean result is dropped,
/// as a leaf's is on a write, since `aria-invalid="false"` was a claim about a
/// count that just changed.
fn check_item_count<T>(
    state: Signal<FormState<T>>,
    contents: Contents,
    mut errors: ErrorsStore,
    container: &NodePath,
    is_live: bool,
) where
    T: Clone + Debug + PartialEq + Facet<'static> + 'static,
{
    if is_live {
        check_live(state, contents, errors, container);
    } else if errors
        .peek()
        .get(container)
        .is_some_and(|messages| messages.as_ref().is_some_and(Vec::is_empty))
    {
        errors.insert(container.clone(), None);
    }
}

/// Check one field as the user edits it, writing only the error store, so
/// only the widgets whose errors changed re-render, never the form.
/// [`FormState::check_live`] does the checking, on a clone of the node that
/// owns `path`; this writes what it found: `path`'s own result, and `None`
/// to each path under an option the edit left absent.
///
/// Not through `with_errors`, and never `state.write()`: either re-renders
/// the whole form, which is what this exists to avoid. Everything is read
/// with `peek`, so even a call from a render would subscribe nothing.
///
/// Each write is skipped when it would change nothing, so a field whose
/// result is the same on this keystroke as the last does not wake.
fn check_live<T>(
    state: Signal<FormState<T>>,
    contents: Contents,
    mut errors: ErrorsStore,
    path: &NodePath,
) where
    T: Clone + Debug + PartialEq + Facet<'static> + 'static,
{
    let check = {
        let state = state.peek();
        let values = state.ordered_values(&contents.values.peek());
        state.check_live(path, &values, &contents.files_by_path())
    };
    // No key reads as `None`, as `ErrorsView::at` reads it, so writing `None`
    // to a path never checked is skipped too.
    let unchanged = errors.peek().get(path).unwrap_or(&None) == &check.errors_at_path;
    if !unchanged {
        errors.insert(path.clone(), check.errors_at_path);
    }
    for cleared in check.paths_to_clear {
        // `Some` of an empty `Vec` too: "checked and clean" stops applying
        // under an absent option as well.
        let shows_something = errors.peek().get(&cleared).is_some_and(Option::is_some);
        if shows_something {
            errors.insert(cleared, None);
        }
    }
}

fn with_errors<T, R>(
    mut state: Signal<FormState<T>>,
    mut errors: ErrorsStore,
    mut changed_paths: Signal<HashSet<NodePath>>,
    operation: impl FnOnce(&mut FormState<T>) -> R,
) -> R
where
    T: Clone + Debug + PartialEq + Facet<'static> + 'static,
{
    let mut state = state.write();
    state.field_errors = errors
        .peek()
        .iter()
        .filter_map(|(path, messages)| Some((path.clone(), messages.clone()?)))
        .collect();
    let result = operation(&mut state);
    let after = std::mem::take(&mut state.field_errors);
    // A key is never removed (trap 1): what left the map becomes `None`.
    let gone: Vec<NodePath> = errors
        .peek()
        .iter()
        .filter(|(path, messages)| messages.is_some() && !after.contains_key(*path))
        .map(|(path, _)| path.clone())
        .collect();
    for path in gone {
        errors.insert(path, None);
    }
    for (path, messages) in after {
        let messages = Some(messages);
        let changed = errors.peek().get(&path) != Some(&messages);
        if changed {
            errors.insert(path, messages);
        }
    }
    // Every operation here decides errors for the whole form, so "typed into
    // since its last check" starts over. Two cases need it. Enter submits
    // without a blur, so a field typed into before it would otherwise still be
    // here, and clicking in and out of it later would check it and wipe the
    // server's reply ("that username is taken"). And `reset` restores
    // `Items::next_key`, so a key used before it (`tags.#2`) comes back as a
    // different item, which nobody has typed into.
    changed_paths.write().clear();
    result
}

/// The full path of item `index` of the list at `path`: the KEY the item has
/// (`answers.#2`), not its place, read from the list's structure entry
/// (`#0,#2,#1`). `None` if there is no such item, which the edit then reports.
fn item_path_at<T: Clone + Debug + PartialEq + Facet<'static> + 'static>(
    state: &FormState<T>,
    path: &NodePath,
    index: usize,
) -> Option<NodePath> {
    let keys = state.collect_values().shift_remove(path)?;
    let key = keys.split(',').nth(index).filter(|key| !key.is_empty())?;
    Some(path.join(key))
}

const ALPHANUMERIC: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

fn new_form_id() -> String {
    let mut id = String::with_capacity(8);
    let rand_alpha = (RandomState::new().build_hasher().finish() % 52) as usize;
    let alpha = &ALPHANUMERIC[rand_alpha..=rand_alpha];
    id.push_str(alpha);
    for _ in 0..7 {
        let rand_char = (RandomState::new().build_hasher().finish() % 62) as usize;
        id.push_str(&ALPHANUMERIC[rand_char..=rand_char]);
    }
    id
}
