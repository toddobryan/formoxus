//! A widget in `types!` is spelled as `form!`'s `widget:` spells it, and a
//! near miss gets the same suggestion (decision AX.1).
use facet::Facet;

#[derive(Facet, Clone, Debug, PartialEq)]
struct Note(String);

formoxus::types! {
    struct AppTypes;
    Note => newtype String, widget texarea,
}

fn main() {}
