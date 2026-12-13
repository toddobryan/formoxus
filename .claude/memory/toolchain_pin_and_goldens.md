---
name: toolchain-pin-and-goldens
description: "2026-12-05: pin is 1.100.1 (was 1.99.1) WITH rust-src, in cet, formoxus AND apcsp, bumped together; goldens flip between machines on a different stable OR a missing rust-src (core snippets vanish). CI pins must match the file"
metadata:
  type: project
---

**`rust-toolchain.toml` pins the toolchain (1.99.1, Todd, 2026-10-21)** with
`rustfmt`, `clippy`, `rust-src` and the `wasm32-unknown-unknown` target.

Two machine differences each made the trybuild goldens in `formoxus/tests/ui/`
flip, and both looked like a regression in `form!`'s diagnostics:

1. **Different `stable`s.** `form_constraint_on_an_optional_enum` was blessed
   on 1.96 (no "required by a bound in `field_for`" note, `8ea7b49`) and on
   1.98 at home (note present, `c151c41`), each undoing the other.
2. **`rust-src` missing.** Without it rustc omits the `core/src/option.rs`
   snippet under "tuple variant defined here", so
   `form_fractional_bound_on_an_integer` and
   `form_integer_bound_too_big_for_f64` lose three lines. A freshly
   auto-installed toolchain has no `rust-src`, hence the pin lists it.

**How to apply:** when a golden mismatches, first check `rustc --version` and
`rustup component list --installed | grep rust-src` before re-blessing. Bump
the pin deliberately: `rust-toolchain.toml` AND the three pinned versions in
`.github/workflows/ci.yml`, with any regenerated goldens, in one commit. The
file overrides a CI job's installed toolchain, so `latest` calls
`cargo +stable`. (There is no `msrv` job since 2026-12-13: the floor rose to
1.100, cet's, which equals the pin, as cet and ithell already did; re-add it
when the pin moves past 1.100.)

**Bumped to 1.100.1 on 2026-12-05 (Todd), all three repos together**: cet
(`main`), formoxus (`constraints`, so `main` gets it on merge) and apcsp,
which got its first `rust-toolchain.toml` then. 1.100 re-rendered 8 of
formoxus's 151 goldens, notes only (drops "required by a bound in this
function" labels, adds the enclosing `impl`/`trait` line); cet's 33 did not
change. New on 1.100: clippy `duplicated_attributes` flags a repeated
`#[facet(cet::min = 1, cet::min = 2)]` key at compile time.
