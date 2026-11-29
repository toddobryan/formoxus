//! `[i]` counts the items of a `Vec` or a set (a set in the order the
//! validator iterates it, decision AR). On anything else it names nothing:
//! refused, saying how to name a field instead.
#![allow(unused_imports)]
use facet::Facet;
use formoxus::{FormoxusTypes, path};

#[derive(Facet, Clone, Debug, PartialEq)]
struct Venue {
    city: String,
}

#[derive(Facet, Clone, Debug, PartialEq)]
struct Event {
    venue: Venue,
}

fn main() {
    let i = 0;
    let _ = path!(Event.venue[i]);
}
