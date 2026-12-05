//! A literal that is not a string is refused at the literal.
const PATTERN: &str = cet_macros::__pattern!(42);

fn main() {}
