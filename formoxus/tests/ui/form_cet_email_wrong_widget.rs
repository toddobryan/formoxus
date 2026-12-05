//! `cet::Email` is text to `form!`'s compile-time checks, as `String` is, so
//! a widget that cannot render text is refused here rather than when the form
//! is built (`cet`'s `CET_PLAN.md`; `field_kind::is_cet_text`).
#![allow(unused_imports)] use formoxus::FormoxusTypes;
use facet::Facet;

#[derive(Facet, Clone, Debug, PartialEq)]
struct Login {
    email: cet::Email,
}

fn main() {
    let _ = formoxus::form! { Login { email => { widget: checkbox } } };
}
