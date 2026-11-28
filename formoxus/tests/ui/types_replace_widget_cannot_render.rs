//! A `replace` line's widget is checked as an entry's is (decision AB.8):
//! the replacement keeps the included field's kind, so one check covers
//! both. `Stamp` reads as text, and a `checkbox` renders a bool.
formoxus::types! {
    struct AppTypes;
    include formoxus_fixture_lib::FixtureTypes;
    replace formoxus_fixture_lib::Stamp => newtype String, widget checkbox,
}

fn main() {}
