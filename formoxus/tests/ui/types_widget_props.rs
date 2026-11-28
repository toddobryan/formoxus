//! A `types!` entry names a widget TYPE, built with `Default`, so it takes no
//! props (decision AX.2): a widget set up differently is a type of the dev's
//! own.
use facet::Facet;

#[derive(Facet, Clone, Debug, PartialEq)]
struct Note(String);

formoxus::types! {
    struct AppTypes;
    Note => newtype String, widget textarea { rows: 5 },
}

fn main() {}
