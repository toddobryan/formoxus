//! Value types for plain [`facet`] models.
//!
//! A model that only derives `Facet` cannot say that a `String` is an email
//! address. A type can: `email: cet::Email` says it to every consumer of the
//! model at once, whether that is a form, a database layer or a serializer,
//! without the model depending on any of them. That is the test for a type
//! here: it means something without a form.
//!
//! The crate depends on `facet` and on as little else as it can, and each
//! type implements `Facet` itself. That is why these types live here rather
//! than in a crate of their own: a type without `Facet` cannot sit in a facet
//! model at all, and the orphan rule lets only facet or the type's own crate
//! add the impl, so an existing crate such as `email_address` cannot be used
//! as it is.
//!
//! [formoxus](https://github.com/toddobryan/formoxus) gives every type here
//! a field and a widget, so a model holding one becomes a form with nothing
//! more to write.
mod email;
mod password;

pub use email::{Email, EmailError};
pub use password::Password;

// Reached as `$crate::__pattern!` and `$crate::__error!` from the
// constraint grammar's `__attr!`, so the model never names `cet-macros`.
#[doc(hidden)]
pub use cet_macros::{__error, __pattern};
