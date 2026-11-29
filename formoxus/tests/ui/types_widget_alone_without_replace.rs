//! A widget alone, with no field, is only for a `replace` line, which keeps
//! the included list's field (decision AY, amended). A type of the dev's own
//! needs a field too.
use facet::Facet;

#[derive(Facet, Clone, Debug, PartialEq)]
struct Note(String);

formoxus::types! {
    struct AppTypes;
    Note => widget textarea,
}

fn main() {}
