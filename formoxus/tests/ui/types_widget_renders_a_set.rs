//! A `types!` entry's widget renders one value of its type, so a widget
//! that renders a whole set is refused, pointing at the set's path in
//! `form!` instead.
use facet::Facet;

#[derive(Facet, Clone, Debug, PartialEq)]
struct Note(String);

formoxus::types! {
    struct AppTypes;
    Note => newtype String, widget checkbox_multiple,
}

fn main() {}
