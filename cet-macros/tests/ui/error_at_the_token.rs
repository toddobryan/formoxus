//! `__error!` reports at the token it is handed, here through a
//! `macro_rules!` as `cet::__attr!` uses it: at `mni`, not at the macro.
macro_rules! attr {
    ($key:ident = $value:expr) => {
        cet_macros::__error!($key "unknown `cet` constraint")
    };
}

const ATTR: () = attr!(mni = 1);

fn main() {}
