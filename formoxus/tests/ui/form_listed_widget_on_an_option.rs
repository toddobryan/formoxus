//! A type's widget from the `types!` list reaches every path of that type,
//! an `Option` too (decision BA): `checkbox` cannot show "no value", so an
//! `Option<Flag>` path the form names is refused. Caught under `cargo check`,
//! with the caret on the path.
use facet::Facet;
use formoxus::{empty_form, form};

#[derive(Facet, Clone, Debug, PartialEq)]
struct Flag(bool);

formoxus::types! {
    struct AppTypes;
    Flag => newtype bool, widget checkbox,
}
use AppTypes as FormoxusTypes;

#[derive(Facet, Clone, Debug, PartialEq)]
struct Settings {
    flag: Option<Flag>,
}

fn main() {
    let _ = empty_form::<Settings>(form! { Settings { flag? => { label: "Flag" } } });
}
