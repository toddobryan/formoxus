---
name: cet-constraints-probe
description: "RE-PROBED 2026-12-04 (MODEL_CONSTRAINTS_PLAN box 2): value arrives `| 1` with NO `=`; unique_together via offset_of!(Self, f); @const on generic structs; cet-macros for pattern + spanned errors; reader needs one unsafe; 0.50-rc.7 same. PROVEN 2026-11-25 (facet 0.46.5): a hand-written `cet::__attr!` (probed as `facetous`) types each constraint BY THE FIELD (derive passes `$field:tt : $ty:ty`); misuse = compile errors; const fn reads type- and field-level keys"
metadata:
  type: project
---

The neutral model-constraint grammar (CUSTOM_FIELDS_PLAN box 10, now
`formoxus/CET_PLAN.md` decisions J to Q). Probed 2026-11-25 under the name
`facetous`, in that day's scratchpad (`facetous-probe/`, not kept); the crate
it was for became `cet` on 2026-11-29 ([[cet-crate]]), so the text below says
`cet` where the probe said `facetous`: `#[facet(cet::min = 3)]`, expanding
to `cet::__attr!`. Which constraints it will carry is
[[model-constraints-split]]. Nothing here is built yet.

1. **The facet derive calls `ns::__attr!(@const? @ns { ns } key { field : Type | value })`**
   (CORRECTED 2026-12-04: 0.46.5 sends NO `=`; facet's own arms accept both, which is where `| = value` came from; match `| $(=)? $v:expr`)
   for a field-level `#[facet(ns::key = value)]` (container level: `key { }` /
   `key { | args }`). So the namespace crate may HAND-WRITE `#[macro_export]
   macro_rules! __attr` and see the field's type. `define_attr_grammar!` only
   uses `$ty` for `predicate`/`validator`; its `make_t` `put`s an untyped literal
   (i32 by default), its value kinds are fixed `i64`/`usize`. Don't use it.
2. Store with `::facet::Attr::new(Some("cet"), "min", &const { let v: <$ty as Numeric>::Bound = $v; v })`.
   `Numeric` impl'd for ints/floats and `Option<N>` (Bound peels Option). Read:
   `field.attributes` (`ns == Some("cet")`), `Peek::unchecked_new(attr.data.ptr(), attr.data.shape())`,
   compare with `partial_cmp`. Fn-holding payloads need an opaque hand `Facet`
   impl; read with `OxRef::get_as::<T>(T::SHAPE)` (there is no `get`).
3. Compile errors, all at the value/key: 256 on u8 (overflowing_literals, deny
   by default), 0.5 on u32 (E0308), `min` on String / `max_length` on u32 /
   `min_items` on String (`on_unimplemented` on `Numeric`/`Text`/`Items`),
   `check` fn of the wrong arg type (E0308), unknown key (catch-all arm's
   `compile_error!`).
4. `check = f` stored as `unsafe fn(PtrConst) -> Result<(), String>` via an inner
   wrapper fn; can't use a generic struct's params (same as facet's validator).
5. Alias works: `use cet as rules;` → `rules::min`; stored ns stays "cet".
6. `const fn` reads `shape.attributes` (type-level, e.g. `cet::text`) and
   `st.fields[i].attributes` by field name: so `form!`'s `const _` can see a
   model field's constraints (decision S: duplicate = compile error).
7. NOT compile-time: regex syntax of `pattern` (needs a proc macro), `min > max`.

8. **The spelling is `#[facet(cet::…)]`, DECIDED by Todd 2026-12-04**
   (MODEL_CONSTRAINTS_PLAN decision M). A bare `#[cet(…)]` is rustc's
   "cannot find attribute" (facet's derive declares only the `facet`
   helper), and a key with no namespace, `#[facet(min = 3)]`, goes to
   `::facet::__attr!` by an absolute path, so no import reaches it. A
   rewriting `#[cet::model]` macro would work; Todd ruled it out as not
   worth it. `use cet as c;` + `c::min` works but is not recommended.

Relates to [[facet-validate-crate]], [[models-stay-plain]], [[facet-proxy-hook]].

9. **Re-probed 2026-12-04, MODEL_CONSTRAINTS_PLAN box 2** (details there):
   `unique_together { | name, parent }` (no parens) checked by
   `offset_of!(Self, name)` in the `&const`, rustc's own "no field" error at the
   name; `@const` prefix on every call for a struct with type/const params, so
   every payload is `&const {…}`; flags store `&()`; `pattern` reaches a
   `cet-macros` proc macro inside ONE invisible group; `compile_error!` from
   `__attr!` points at `derive(Facet)`, so a proc-macro `__error!(tok "msg")`
   respans it; `computed` can require `Default` via a `const fn __default<T:
   Default>()`; the reader needs one `unsafe` (`Peek::unchecked_new` on the
   attr's ptr+shape; no safe OxRef→Peek in 0.46.5 or 0.50-rc.7). 0.50.0-rc.7:
   identical `__attr!` calls; `Attr` fields became methods, `TypeOps`
   non-exhaustive.
