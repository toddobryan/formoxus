//! A pattern that does not compile is refused at its literal, in `form!`'s
//! words.
const PATTERN: &str = cet_macros::__pattern!("[a-");

fn main() {}
