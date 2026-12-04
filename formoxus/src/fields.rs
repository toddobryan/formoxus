//! The built-in fields: one [`Field`](crate::field::Field) per value family.

mod bool_field;
mod choice_field;
mod email_field;
mod newtype;
mod number_fields;
mod password_field;
mod string_field;

pub use bool_field::BoolField;
pub use choice_field::{Choice, ChoiceField, ChoiceValue, Choices, IntoChoice, ScalarChoices};
pub(crate) use choice_field::{saved_choice_gone, saved_choices_gone};
pub use email_field::EmailField;
pub use newtype::Newtype;
pub use number_fields::{Number, NumberField};
pub use password_field::PasswordField;
pub use string_field::StringField;
