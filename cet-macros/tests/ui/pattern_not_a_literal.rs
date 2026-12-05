//! A constant cannot be read while the model compiles, so it is refused at
//! the name.
const SOURCE: &str = "x";
const PATTERN: &str = cet_macros::__pattern!(SOURCE);

fn main() {}
