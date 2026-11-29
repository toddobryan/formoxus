//! A type gets one `replace` line, field and widget together: two lines for
//! one type would leave a reader to merge them.
formoxus::types! {
    struct AppTypes;
    include formoxus_fixture_lib::FixtureTypes;
    replace formoxus_fixture_lib::Crest => newtype String,
    replace formoxus_fixture_lib::Crest => widget text,
}

fn main() {}
