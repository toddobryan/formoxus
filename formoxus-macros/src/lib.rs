//! Proc-macro crate for **formoxus**. Consumers depend on the `formoxus` facade
//! crate, which re-exports both macros from here — they don't depend on this
//! crate directly.
//!
//! Two function-like macros, no derives. That's the whole design: a derive runs
//! on a type *definition*, so it can only ever expand in the crate that owns the
//! type. These expand at the **call site**, in the consuming crate, which is what
//! lets a form name a model from one crate and a widget from another without
//! tripping the orphan rule — see `.claude/memory/facet_form_design_decisions.md`.
//!
//! - [`macro@form`] builds a `FormSpec` for a model from a declarative block:
//!   title, per-field labels and widgets, `[]` item selectors for `Vec` fields,
//!   `?` on an `Option` field (required, so a path spells every container),
//!   `$Enum::Variant` segments for a variant's fields, nested `path => { … }`
//!   blocks sharing a prefix, a form-wide validator, and a `buttons:` block.
//!   Every field path it names is
//!   checked against the model's real shape at compile time, by emitting a
//!   witness expression per path — a typo is a compile error, not a runtime
//!   `no_such_path`.
//! - [`macro@path`] builds one compile-checked `ModelPath<Model>`, by the same
//!   witness trick, for any field — whether or not a form mentions it. It is
//!   what keeps `reject_field` and friends from taking a bare `&str`.
//! - [`macro@using_fns`] supplies the handlers for one `render`, keyed by button
//!   name. It's a runtime-reconciled map rather than a struct because the
//!   reflection path has no per-form type to hang a struct literal on; which
//!   handlers validate first is read from their **arity**.
//!
//! Emitted code must reference formoxus items by fully-qualified,
//! module-canonical path (`::formoxus::form::FormSpec`, `::formoxus::error::ValidationError`,
//! …) — NOT via `::formoxus::prelude::…`. The defining module is a stabler
//! contract for generated code than the human-facing prelude.

use proc_macro::TokenStream;

mod form;
mod path;
mod types;
mod using_fns;

// TODO: document the whole grammar here — the form-level keywords (`title`,
// `label_case`, `browser_validation`, `live_validation`, `classes`,
// `classes_plus`, `validator`, `buttons`) and every
// field-body key (`widget`, `label`, `min`, `max`, `min_length`, `max_length`,
// `pattern`, `required`, `adder` on a list's own path), including
// which constraints are legal on which value kinds.
// This is the only place a user can learn it: `FieldBody` holds the key table
// but is `pub(crate)`, and a one-line summary is no substitute. Wait until the
// constraint work is finished so the list is not documented mid-flight.
/// `form! { Model { … } }` — build a `FormSpec` for `Model`.
#[proc_macro]
pub fn form(input: TokenStream) -> TokenStream {
    form::impl_form(input.into()).into()
}

/// Emits a witness borrow of the field beside the path's string form, so a
/// typo is `E0609` at the call site instead of a runtime `no_such_path`. Works
/// for any field, nested (`Model.venue.city`), items (`Model.answers[].text`),
/// through an `Option` (`Model.address?.city`, keyed `address.city`) or inside a
/// variant (`Model.shape.$Shape::Circle.radius`, keyed
/// `shape.$Circle.radius`), whether or not a `form!` names it.
///
/// **One item of a `Vec` or a set, by index:**
/// `Model.groups[g].$Group::Random.set[q]`, where each index is any `usize`
/// expression, evaluated where the path is written. For an error about that
/// one item, from a `validator:` or a server: the index counts the items as
/// the model has them, and the form turns it into the item's key when it
/// places the error, wherever moves and removals have left the item. An index
/// past the end names no item, so the error is shown with the form's own.
///
/// For a `Vec`, the model's order is the order shown. A set's need not be
/// (a `HashSet` iterates in no fixed order, a `BTreeSet` by `Ord`, and its
/// `sort_by` can show it in another), so for a set the index counts in the
/// order the model formoxus built iterates: the one a `validator:` is handed,
/// and the one `Submission::model` returns. **Count in that instance.** A
/// validator that iterates a copy of a `HashSet` it made itself may count in
/// another order and name the wrong item; a `BTreeSet` iterates by `Ord`, so
/// any copy of one agrees.
///
/// **One item of a set, by value:** `Model.tags[= "rust"]` or
/// `Model.days[= &day]`, a reference to the value (or to what the items
/// borrow as: `&str` for a set of `String`s). A set's items are unique by
/// value, so a value names one; the form finds it by the text its item
/// holds, wherever it is. Last in the path, since a set's item is a leaf; a
/// value no item holds names none, so the error is shown with the form's
/// own. Only on a set: a `Vec` can hold a value twice. `form!` takes only
/// `[]`, since its settings apply to every item.
///
/// For a set of anything but leaves (structs, lists, sets), an index is the
/// way to name one item, and it may go on into it: `Model.crew[i].name`.
///
/// ```ignore
/// fn one_group_per_question(a: &Assignment) -> Vec<ValidationError<Assignment>> {
///     // … for the second copy of a question, at group g, position q:
///     vec![ValidationError::at(
///         path!(Assignment.groups[g].$Group::All.questions[q]),
///         "Already in group 1.",
///     )]
/// }
/// ```
#[proc_macro]
pub fn path(input: TokenStream) -> TokenStream {
    path::impl_path(input.into()).into()
}

/// `types! { pub struct AppTypes; include lib::LibTypes; T => newtype V, … }`:
/// one list of a crate's types, which `form!` reads at compile time through
/// the `FormoxusTypes` in scope and each form carries at run time. An entry
/// may end with `, widget W`, its type's widget. See
/// `formoxus::type_registry` for what a list is and what wins.
#[proc_macro]
pub fn types(input: TokenStream) -> TokenStream {
    types::impl_types(input.into()).into()
}

/// The handlers for one `render`, keyed by button name — see
/// [`using_fns`](macro@using_fns) for why this is a map and not a struct.
#[proc_macro]
pub fn using_fns(input: TokenStream) -> TokenStream {
    using_fns::impl_using_fns(input.into()).into()
}
