//! A set may hold lists (decision AQ), compared by value, but a `Vec` has no
//! order of its own to keep the set sorted by, so `set` on a list of lists
//! needs a `sort_by`, as a set of structs does.
#![allow(unused_imports)] use facet::Facet;
use formoxus::{FormoxusTypes, empty_form, form};

#[derive(Facet, Clone, Debug, PartialEq)]
struct Grid {
    rows: Vec<Vec<String>>,
}

fn main() {
    let _ = empty_form::<Grid>(form! {
        Grid {
            rows => { set },
        }
    });
}
