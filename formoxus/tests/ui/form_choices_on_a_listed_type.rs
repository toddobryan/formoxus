//! `choices:` is for a built-in type (decision AT): a listed type's values
//! are chosen through a `ChoiceField` of the dev's own, given with `field:`.
//! Reported at `choices`, pointing at `field:` and `ChoiceField`.
use facet::Facet;
use formoxus::attrs::FieldType;
use formoxus::error::ValidationMessage;
use formoxus::field::Field;
use formoxus::widgets::{AnyWidget, TextInput};
use formoxus::{empty_form, form};

#[derive(Facet, Clone, Debug, PartialEq)]
struct Ref {
    key: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct RefField;

impl Field for RefField {
    type Value = Ref;
    type Context = ();
    const KIND: FieldType = FieldType::Text;

    fn parse(&self, raw: &str) -> Result<Ref, ValidationMessage> {
        Ok(Ref { key: raw.to_string() })
    }

    fn format(&self, value: &Ref) -> String {
        value.key.clone()
    }

    fn default_widget(&self, _optional: bool) -> AnyWidget {
        TextInput.into()
    }
}

formoxus::types! {
    struct AppTypes;
    Ref => field RefField,
}
use AppTypes as FormoxusTypes;

#[derive(Facet, Clone, Debug, PartialEq)]
struct Assignment {
    question: Ref,
}

const QUESTIONS: &[(&str, &str)] = &[("q1", "One")];

fn main() {
    let _ = empty_form::<Assignment>(form! {
        Assignment { question => { widget: select, choices: QUESTIONS } }
    });
}
