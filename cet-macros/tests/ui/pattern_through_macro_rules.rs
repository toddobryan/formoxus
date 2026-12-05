//! Through a `macro_rules!`, as `cet::__attr!` calls it, the error still
//! points at the caller's literal, not into the macro.
macro_rules! attr {
    ($v:literal) => {
        cet_macros::__pattern!($v)
    };
}

const PATTERN: &str = attr!("(unclosed");

fn main() {}
