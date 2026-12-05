//! A list cannot give `cet`'s types a field of their own: `Email` and
//! `Password` are built in and read the same in every form (`cet`'s `CET_PLAN.md`
//! decision A, and decision AF for every built-in).
use formoxus::fields::StringField;

formoxus::types! {
    struct AppTypes;
    cet::Email => field StringField,
}

fn main() {}
