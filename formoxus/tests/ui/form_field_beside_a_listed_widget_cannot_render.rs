//! A path's `field:` keeps its type's widget from the `types!` list (decision
//! AZ), so the list's widget is checked against the field the path names
//! (BA): `textarea` renders text, and this field reads `Note` as a number.
//! Caught under `cargo check`, with the caret on the field.
use facet::Facet;
use formoxus::attrs::FieldType;
use formoxus::error::ValidationMessage;
use formoxus::field::Field;
use formoxus::widgets::{AnyWidget, NumberInput};
use formoxus::{empty_form, form};

#[derive(Facet, Clone, Debug, PartialEq)]
struct Note(String);

#[derive(Clone, Debug, Default, PartialEq)]
struct NoteNumber;

impl Field for NoteNumber {
    type Value = Note;
    type Context = ();
    const KIND: FieldType = FieldType::Int;

    fn parse(&self, raw: &str) -> Result<Note, ValidationMessage> {
        Ok(Note(raw.to_string()))
    }

    fn format(&self, value: &Note) -> String {
        value.0.clone()
    }

    fn default_widget(&self, _optional: bool) -> AnyWidget {
        NumberInput.into()
    }
}

formoxus::types! {
    struct AppTypes;
    Note => newtype String, widget textarea,
}
use AppTypes as FormoxusTypes;

#[derive(Facet, Clone, Debug, PartialEq)]
struct Memo {
    note: Note,
}

fn main() {
    let _ = empty_form::<Memo>(form! { Memo { note => { field: NoteNumber } } });
}
