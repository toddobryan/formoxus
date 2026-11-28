//! A `types!` entry's widget must render the entry's field (decision AM): a
//! `checkbox` renders a bool, and `Note` reads as text through its inner
//! `String`. Caught under `cargo check`, with the caret on the widget.
use facet::Facet;

#[derive(Facet, Clone, Debug, PartialEq)]
struct Note(String);

formoxus::types! {
    struct AppTypes;
    Note => newtype String, widget checkbox,
}

fn main() {}
