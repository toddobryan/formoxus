//! Reflection-based forms for Dioxus: build a form at runtime from a model's
//! [`facet`] shape, instead of from a hand-written form struct.
//!
//! A model needs only `#[derive(Facet)]`. [`form!`](macro@form) declares the
//! form over it — title, labels, widgets, validators, buttons — and
//! [`use_form`] turns that declaration into a live, reactive form. Values
//! convert through facet's own vtables, so there is no `FromStr`/`Display`
//! bound to satisfy and no per-form type to write.
//!
//! ```ignore
//! #[derive(Facet, Clone, Debug, PartialEq)]
//! struct Signup {
//!     email: String,
//!     password: String,
//! }
//!
//! #[component]
//! fn SignupForm() -> Element {
//!     let form = use_form(|| empty_form(form! {
//!         Signup {
//!             title: "Sign up",
//!             email => { widget: email },
//!             password => { widget: password },
//!             buttons: { create: { type: submit } }
//!         }
//!     }));
//!
//!     // Arity picks the contract: `|model|` runs only once validation passes.
//!     form.render(using_fns! {
//!         create: |model| async move { save(model).await },
//!     })
//! }
//! ```
//!
//! # How the pieces fit
//!
//! - [`FormSpec`] is the **declaration** — what `form!` produces. It is a
//!   schema, not state, and it never crosses a server-fn boundary.
//! - [`FormState`] is the **built tree**: plain data, no signals, testable with
//!   no Dioxus runtime. [`Form`] is the reactive handle over it.
//! - A [`WireForm`] is what crosses: the values by path
//!   (`x.y`, or `x.#0.z` for one item of a list) and the errors, as plain data.
//!   The server rebuilds against the same [`FormSpec`] and replies with one —
//!   see [`Submission`], which packages that side.
//!
//! The design reasoning behind all of this — including the parts that were
//! tried and abandoned — lives in `.claude/memory/`, starting from its
//! `MEMORY.md` index.

/// The HTML facts `formoxus-spec` holds, which `form!` and a hand-built
/// `FormSpec` name: the attribute table, the elements and the input types.
///
/// An explicit list, not a glob of `formoxus_spec::*`, so a type added there
/// is public here only when someone decides it should be. `SlotKey` is the one
/// deliberately left out (it keys `Classes`, which a consumer edits through
/// its builders), and the button types and `FixedKey` live at their own homes,
/// `formoxus::buttons` and `formoxus::classes`.
pub mod attrs {
    pub use formoxus_spec::{
        Attr, AttrKey, AttrSet, AttrType, AttrValue, Bound, FieldType, FieldTypeSet,
        FieldTypeWithOptional, HtmlElement, InputType, Owner, Step, Tag,
    };
}

pub mod bound_field;
pub mod build;
pub mod buttons;
pub mod classes;
pub mod defaults;
pub mod error;
// Support for `form!`'s compile-time constraint checks, which name it from
// the consumer's crate. Not API.
pub mod field;
pub mod field_attrs;
#[doc(hidden)]
pub mod field_kind;
pub mod fields;
pub mod file;
pub mod form;
pub mod label_case;
pub mod nodes;
pub mod path;
pub mod stores;
pub mod submission;
pub mod type_registry;
pub mod widgets;
pub mod wire;

/// The `facet` formoxus is built against, so a crate using formoxus can name it
/// as `formoxus::facet` and always get the version formoxus's own bounds use.
///
/// The goal is for a model crate to need no `facet` dependency of its own,
/// deriving through `#[facet(crate = ::formoxus::facet)]`. That does not work
/// yet. The attribute redirects the derive's own output, but in facet 0.46.5
/// and 0.50.0-rc.7 attributes such as `rename` and `transparent` still expand
/// to a hard-coded `::facet::…`. facet-rs/facet#2662 fixes that and is not yet
/// released. Until then, depend on `facet` directly, at a version compatible
/// with formoxus's, or the two `Facet` traits are different traits.
///
/// `form!` does not need this. Its compile-time checks name `Facet` only inside
/// formoxus, through `field_kind::shape_of`.
pub use facet;

/// The `cet` formoxus is built against, for the code `form!` and `types!`
/// write: they name `::formoxus::__cet::Email`, never `::cet::Email`,
/// because the crate they expand in may reach `Email` through a models crate
/// without depending on `cet` itself (`cet`'s `CET_PLAN.md` decision C). Hidden: a
/// dev names the types through `cet`.
#[doc(hidden)]
pub use cet as __cet;

/// `form! { Model { … } }` — build a [`FormSpec`] for `Model`.
///
/// A function-like macro, not a derive: it expands in the *consuming* crate, so
/// it can name the model's own type and capture runtime values from the scope
/// it sits in. Every field path it names is checked against the model's real
/// shape at compile time.
pub use formoxus_macros::form;

/// `using_fns! { save: |m| async move { … }, … }` — the handlers for one
/// [`Form::render`], keyed by button name.
///
/// Which closures validate first is read from their **arity**: `|m| …` receives
/// the model and only runs once it validates, `|| …` takes nothing and runs
/// regardless. Names are checked against the form's declared buttons at render,
/// not at compile time — there is no per-form type to hang a struct literal on.
pub use formoxus_macros::using_fns;

/// `path!(Model.field)` — one compile-checked [`ModelPath`] into `Model`.
///
/// The witness trick `form!` uses on its own field entries, available for any
/// field: it emits a borrow of the field beside the path's string form, so a
/// typo is a compile error rather than a `no_such_path` at runtime. Nested
/// paths (`Model.venue.city`), item paths (`Model.answers[].text`) and variant
/// paths (`Model.shape.$Shape::Circle.radius`) work the same way, and an
/// `Option` field takes a `?` (`Model.address?.city`, `Model.nickname?`),
/// which the path's string drops. A variant
/// names its enum so the check can match on it; the path's string keeps only
/// `$Circle`.
pub use formoxus_macros::path;

/// The common surface: `use formoxus::prelude::*;`.
///
/// **The one list.** The crate root re-exports exactly this module and nothing
/// else, so a name is either here — reachable as `formoxus::X` and through the
/// glob — or only at its defining module (`formoxus::nodes::Node`,
/// `formoxus::buttons::ButtonSpec`). Two hand-kept lists drifted the first time
/// an export changed, which is why there is no second one.
///
/// Glob THIS, not the crate root. `use formoxus::*` would also import every
/// `pub mod` — `form`, `path`, `error`, `widgets` — into the caller's scope.
///
/// Writing a custom widget is a different audience with its own glob:
/// `use formoxus::widgets::*`.
// `types!` writes `::formoxus::…` paths, and formoxus declares `BuiltIns`
// with it, so those paths must resolve inside formoxus too.
extern crate self as formoxus;

pub mod prelude {
    // `Classes` alone: a `form!` author writes `classes: Classes::bare()`. The
    // `Slot` and `FixedKey` that build a custom one are in `formoxus::classes`.
    pub use crate::classes::Classes;
    pub use crate::defaults::{Formoxus, defaults, provide_defaults};
    pub use crate::error::{ValidationError, ValidationMessage};
    pub use crate::form::{
        Form, FormErrors, FormSpec, FormState, Provider, empty_form, form_for, handler, provider,
        unchecked_handler, use_form,
    };
    // What a dev writes after `sort_by:` for a set of strings, and matches on
    // in `feedback:`.
    pub use crate::nodes::{SetEvent, ascii_case_insensitive, unicode_case_insensitive};
    pub use crate::path::ModelPath;
    pub use crate::submission::Submission;
    pub use crate::wire::WireForm;
    // Straight from the macro crate, not `crate::{form, …}`: `crate::form` names
    // both the module and the macro, so re-exporting it that way would put the
    // MODULE into every glob import of this prelude too. `formoxus_macros::form`
    // is only ever the macro.
    pub use formoxus_macros::{form, path, types, using_fns};
    // The list `form!` and `path!` read in a module that names none of its
    // own: a glob import, so `use AppTypes as FormoxusTypes;` shadows it
    // (decision AC, an agreed exception to "no new re-exports").
    pub use crate::type_registry::BuiltIns as FormoxusTypes;
}

pub use prelude::*;
