//! A `replace` that changes only the widget keeps the included field, and
//! the new widget is checked against it (decision AY, amended): the
//! fixture's `Crest` reads as text, and a `checkbox` renders a bool.
formoxus::types! {
    struct AppTypes;
    include formoxus_fixture_lib::FixtureTypes;
    replace formoxus_fixture_lib::Crest => widget checkbox,
}

fn main() {}
