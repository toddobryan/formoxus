//! `field:` and a widget that takes choices (`radio_group`), where the field
//! offers none (`Field::HAS_CHOICES` is false) and its `KIND` is not one the
//! widget accepts on its own: a text field has nothing for a radio group to
//! offer. A `ChoiceField` beside the same widget is let through (decision
//! AU.2). The error points at the widget, and says the field offers no
//! choices, since choices are what would make it fit.
#![allow(unused_imports)] use facet::Facet;
use formoxus::attrs::FieldType;
use formoxus::error::ValidationMessage;
use formoxus::field::Field;
use formoxus::widgets::{AnyWidget, TextInput};
use formoxus::{FormoxusTypes, empty_form, form};

#[derive(Facet, Clone, Debug, PartialEq)]
struct Span {
    start: u32,
    end: u32,
}

#[derive(Facet, Clone, Debug, PartialEq)]
struct Highlight {
    span: Span,
}

/// Reads a `Span` from text like `3-7`.
#[derive(Clone, Debug, PartialEq)]
struct SpanField;

impl Field for SpanField {
    type Value = Span;
    type Context = ();
    const KIND: FieldType = FieldType::Text;

    fn parse(&self, _raw: &str) -> Result<Span, ValidationMessage> {
        Ok(Span { start: 0, end: 0 })
    }

    fn format(&self, span: &Span) -> String {
        format!("{}-{}", span.start, span.end)
    }

    fn default_widget(&self, _optional: bool) -> AnyWidget {
        TextInput.into()
    }
}

fn main() {
    let _ = empty_form::<Highlight>(form! {
        Highlight {
            span => { field: SpanField, widget: radio_group },
        }
    });
}
