use cet::Email;
use formoxus_spec::FieldType;

use crate::fields::StringField;
use crate::widgets::{AnyWidget, EmailInput};
use crate::{error::ValidationMessage, field::Field, field_attrs::FieldAttrs};

/// The field for a [`cet::Email`], which every form has built in
/// (`cet`'s `CET_PLAN.md`).
///
/// It renders an `email` input, trims the text, and reads it with
/// [`Email::new`], so it refuses what the browser's own check refuses, with
/// [`EmailError`](cet::EmailError)'s message: "Enter an email address, like
/// name@example.com." The lengths and pattern are on top of that, as on a
/// [`StringField`], and go out as `minlength`, `maxlength` and `pattern` too.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EmailField {
    /// In characters, not bytes.
    pub min_length: Option<usize>,
    pub max_length: Option<usize>,
    /// HTML `pattern` syntax, as on a [`StringField`]: anchored to the whole
    /// value. An address must match it AND be valid.
    pub pattern: Option<&'static str>,
}

impl EmailField {
    /// The same settings as a [`StringField`], which checks them and writes
    /// their attributes, so the two never disagree.
    fn text(&self) -> StringField {
        StringField {
            min_length: self.min_length,
            max_length: self.max_length,
            pattern: self.pattern,
            no_trim: false,
        }
    }
}

impl Field for EmailField {
    type Value = Email;

    type Context = ();

    const KIND: FieldType = FieldType::Text;

    /// An `email` input, optional or not: an empty one is the absent value.
    fn default_widget(&self, _optional: bool) -> AnyWidget {
        EmailInput.into()
    }

    fn format(&self, value: &Email) -> String {
        value.as_str().to_owned()
    }

    fn parse(&self, raw: &str) -> Result<Email, ValidationMessage> {
        Email::new(raw).map_err(|e| ValidationMessage(e.to_string()))
    }

    fn check(&self, value: &Email) -> Vec<ValidationMessage> {
        self.text().check(&value.as_str().to_owned())
    }

    fn widget_attrs(&self) -> FieldAttrs {
        self.text().widget_attrs()
    }

    /// Always, as the browser strips an `email` input's value before checking
    /// it. `Email::new` refuses surrounding whitespace, so text that was not
    /// trimmed would be refused.
    fn trims(&self, _password: bool) -> bool {
        true
    }
}
