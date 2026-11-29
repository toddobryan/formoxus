//! A plain tuple is not listable (decision AP.1): it has no name, so a list
//! entry and a field for it would be awkward to write. Refused at the type,
//! saying to declare a tuple struct and list that.
formoxus::types! {
    struct AppTypes;
    (u8, String) => field PairField,
}

fn main() {}
