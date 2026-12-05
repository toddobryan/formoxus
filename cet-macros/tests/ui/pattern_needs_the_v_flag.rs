//! `[a-]` compiles without the `v` flag, and a browser uses `v`.
const PATTERN: &str = cet_macros::__pattern!("[a-]");

fn main() {}
