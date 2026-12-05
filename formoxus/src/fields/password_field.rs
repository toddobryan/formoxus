use cet::Password;
use formoxus_spec::FieldType;

use crate::fields::StringField;
use crate::widgets::{AnyWidget, PasswordInput};
use crate::{error::ValidationMessage, field::Field, field_attrs::FieldAttrs};

/// The field for a [`cet::Password`], which every form has built in
/// (`cet`'s `CET_PLAN.md`).
///
/// It renders a `password` input and reads the text exactly as typed: never
/// trimmed, whatever the widget, because a space is part of a password. Any
/// text is a password, so it refuses nothing but what its lengths and pattern
/// refuse, which work as on a [`StringField`].
///
/// **It is never refilled** (decision G). [`format`](Field::format) writes
/// `""`, which formoxus reads as no value, so neither `form_for` nor a
/// server's `WireForm::from_model` ever puts a password into the page. It is
/// the one built-in field whose `parse` and `format` do not round-trip, on
/// purpose, as Django's `PasswordInput` does by default. Two consequences:
///
/// 1. Editing a saved model with a required `Password` means typing it
///    again. A model where blank means "keep the old one" holds an
///    `Option<Password>`.
/// 2. A rejected submit comes back with the password box empty.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PasswordField {
    /// In characters, not bytes.
    pub min_length: Option<usize>,
    pub max_length: Option<usize>,
    /// HTML `pattern` syntax, as on a [`StringField`]: anchored to the whole
    /// value.
    pub pattern: Option<&'static str>,
}

impl PasswordField {
    /// The same settings as a [`StringField`], which checks them and writes
    /// their attributes, so the two never disagree.
    fn text(&self) -> StringField {
        StringField {
            min_length: self.min_length,
            max_length: self.max_length,
            pattern: self.pattern,
            no_trim: true,
        }
    }
}

impl Field for PasswordField {
    type Value = Password;

    type Context = ();

    const KIND: FieldType = FieldType::Text;

    /// A `password` input, optional or not: an empty one is the absent value.
    fn default_widget(&self, _optional: bool) -> AnyWidget {
        PasswordInput.into()
    }

    /// Always `""`, so a password is never written into the page.
    fn format(&self, _value: &Password) -> String {
        String::new()
    }

    /// Any text, exactly as typed.
    fn parse(&self, raw: &str) -> Result<Password, ValidationMessage> {
        Ok(Password::new(raw.to_owned()))
    }

    fn check(&self, value: &Password) -> Vec<ValidationMessage> {
        self.text().check(&value.expose().to_owned())
    }

    fn widget_attrs(&self) -> FieldAttrs {
        self.text().widget_attrs()
    }

    /// Never, whatever the widget: `widget: text` on a `Password` path still
    /// keeps its spaces.
    fn trims(&self, _password: bool) -> bool {
        false
    }
}
