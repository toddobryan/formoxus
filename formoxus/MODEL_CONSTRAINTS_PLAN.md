# Model constraints: `#[facet(cet::…)]` on a plain model

Status: 2026-12-04. Written by Claude at Todd's request, the day `cet`
(Email and Password) merged into `main`. M (the spelling) was decided first;
A to L were all decided by Todd later the same day, most as recommended,
with Todd's questions on A, E and F answered under each. Branch: `constraints`.

## Why

A model is plain: it derives `Facet` and nothing else
(`.claude/memory/models_stay_plain.md`). But some facts about its data are
true wherever the data goes, and every consumer needs them: a quantity is at
least 1, a username is at most 30 characters, no two users share one. Today
each layer says them again in its own words. apcsp's `number: u32` carries
`#[surreal_table(type = "int", assertion = "$value >= 1")]` for storage, and a
form over the same model would need `number => { min: 1 }` in `form!`. The two
can drift, and the model, which is where a reader looks, says nothing.

`CET_PLAN.md` decisions K to Q settled WHERE each constraint lives. This plan
builds the ones that live on the model, written in `cet`'s namespace so the
model depends on `cet` and not on formoxus or a storage layer:

```rust
#[derive(Facet, Clone, Debug, PartialEq)]
#[facet(cet::unique_together(name, parent))]
struct Topic {
    #[facet(cet::unique, cet::max_length = 30)]
    name: String,
    parent: Ref<Course>,
    #[facet(cet::min = 1)]
    number: u32,
    #[facet(cet::readonly, cet::computed)]
    created_at: Timestamp,
}
```

formoxus is the first reader. `ithell`'s `table!` will be the second, and is
out of this plan.

## What exists, checked 2026-12-04

1. **The grammar is proven** (2026-11-25, facet 0.46.5, probed under the name
   `facetous`; `.claude/memory/cet_constraints_probe.md`, and
   `CUSTOM_FIELDS_PLAN.md` box 10.1). In short:
   1. The facet derive expands a field's `#[facet(cet::min = 1)]` to
      `cet::__attr!(…)` and hands it the field's TYPE. A hand-written
      `macro_rules! __attr` in `cet` can therefore store each value typed by
      the field: `min = 1` on a `u8` is a `u8`, and on an `Option<u64>` a
      `u64`.
   2. Every misuse is a compile error at the key or value, with no formoxus
      involved: `max = 256` on a `u8`, `min = 0.5` on a `u32`, `min` on a
      `String`, `max_length` on a `u32`, `min_items` on a `String`, a `check`
      function taking the wrong type, and an unknown key.
   3. `check = f` is stored type-erased, so a reader holding only the shape
      can call it. It cannot name a generic struct's type parameters, the
      same limit facet's own `validator` has.
   4. `use cet as rules;` then `rules::min` works; the stored namespace is
      still `"cet"`.
   5. A `const fn` can read a field's attributes off its parent's shape, by
      field name, so `form!`'s `const _` items can see them.
   6. NOT checkable at compile time: a `pattern`'s regex syntax, and `min`
      above `max`, since each attribute expands alone.
2. **Not probed:** a struct-level attribute that lists fields
   (`unique_together(name, parent)`), bounds on a field of a generic struct,
   bare flags (`readonly`), reading the stored values without facet's
   `reflect` feature, and facet 0.50's `__attr!` protocol. Box 2.
3. **formoxus today** takes the same five value constraints from `form!`
   (`min`, `max`, `min_length`, `max_length`, `pattern`) plus `min_items` and
   `max_items`. `form!` writes them into the field's typed settings
   (`__f.min_length = Some(3)`), so they reach only a path `form!` names, and
   only a field that has that setting.
4. **The leaf build cannot see the model's field today.** `build::node_for`
   holds the facet `Field` (and so its attributes) but passes only its shape
   and name on to `node_for_shape`, which builds the leaf.

## The design (draft)

1. **`cet`** gains the grammar: `__attr!`, a payload type per constraint, and
   the traits that type each value by the field (`Numeric`, `Text`,
   `Items`). The keys, from `CET_PLAN.md` decision L:
   1. On a number: `min`, `max`.
   2. On text: `min_length`, `max_length`, `pattern` (HTML's syntax, matching
      the whole value).
   3. On a list or set: `min_items`, `max_items`.
   4. On any field: `check = fn(&T) -> Result<(), String>`.
   5. Flags: `unique`, `readonly`, `computed`.
   6. On the struct: `unique_together(a, b, …)`.
2. **formoxus reads them when it builds a form**, from the model field the
   leaf comes from, and applies them beside the field's own check (decision
   A). Each also goes out as its HTML attribute, as `form!`'s do.
3. **`form!`** refuses a constraint the model already states (decision S,
   `CUSTOM_FIELDS_PLAN.md`) and a `computed` field it names, both at compile
   time.
4. **`readonly` and `computed`** change how formoxus renders and accepts a
   form (decisions H and I). **`unique` and `unique_together`** are carried
   and read by nothing in formoxus yet (decision J).

## Decisions

A. **How formoxus applies a model constraint.** Two ways:
   1. **A constraint layer on the leaf, beside the field** (recommended). The
      leaf holds the model field's constraints and checks the value against
      them after the field's own `check`, through facet: `partial_cmp` for a
      bound, a character count for a length, `regress` for a pattern. It adds
      their HTML attributes to the field's.
   2. **Folded into the field's typed settings**, as `form!`'s are. That
      only works for a field that HAS the setting (`StringField` has
      `min_length`, a dev's `TimeLimitField` does not), and settings are
      written by `form!` at compile time, for paths `form!` names. Most model
      fields are never named in `form!`, so this would mean a second,
      run-time way to write typed settings.

   The layer works for every field the same way, built-in or not, and needs
   nothing from a field's author.

   **Todd asked: can we check that the field allows the constraint?** Yes,
   at compile time, against the field's Rust TYPE rather than its formoxus
   `Field`. The probe proved it: facet's derive hands `cet::__attr!` the
   field's type, and each key needs a `cet` trait on it, so a misfit is a
   compile error at the key, with an `on_unimplemented` message:

   1. `min`, `max` need `cet::Numeric`: the integers and floats.
   2. `min_length`, `max_length`, `pattern` need `cet::Text`: `String`,
      `Email`, `Password`.
   3. `min_items`, `max_items` need `cet::Items`: `Vec`, `BTreeSet`,
      `HashSet`.
   4. Each also on an `Option` of those (decision C).

   `form!` today asks a different question: does this `Field` have the
   setting? (`StringField` has `min_length`; a dev's `TimeLimitField` does
   not.) With the layer, every `Field` can apply every constraint the type
   allows, because the layer checks the parsed value (a bound) or the
   submitted text (a length, a pattern), never the field's settings; there
   is nothing further for formoxus to refuse. A dev's own type takes `min`
   by implementing `cet::Numeric` for it (they own the type, so the orphan
   rule allows it); the trait requires `PartialOrd`, which facet records and
   the layer compares through. The widget matters only for the HTML
   attribute: the layer emits one only where `formoxus-spec`'s table says the
   widget's element takes it (trap 5 is one case).

   **Todd then asked: does `cet` implement the traits for the standard
   types?** Yes, the ones formoxus renders, and an `Option` of each:

   1. `Numeric`: `i8`, `i16`, `i32`, `i64`, `u8`, `u16`, `u32`, `u64`,
      `f32`, `f64`. `Bound` is the type itself (the `Option` peeled).
   2. `Text`: `String`, `Email`, `Password`. The bound is a `usize`, a
      character count, whatever the type.
   3. `Items`: `Vec<T>`, `BTreeSet<T>`, `HashSet<T, S>`, for any `T`. The
      bound is a `usize`.

   Left out for now, each addable later without breaking anything:
   `usize`, `isize`, `i128`, `u128` (not renderable, `CLAUDE.md`), and
   `&str`, `Box<str>`, `Cow<str>`, arrays. A dev's own type opts in with
   an impl in their crate (`impl cet::Text for Markdown`), and a `Numeric`
   bound on it must then be a `const` expression of that type, since
   `__attr!` stores the value in a `const`. A third-party type in a model
   (say `rust_decimal::Decimal`) cannot be opted in by the dev (orphan
   rule): `cet` would impl it behind a feature, or the dev wraps it.
   Recommended.

B. **The messages are `form!`'s words.** A model's `max_length = 30` says
   "length must be at most 30", exactly as `form!`'s does, so a user cannot
   tell where a constraint came from. **DECIDED (Todd, 2026-12-04), as recommended.** The alternative, messages
   in `cet`, would make the wording a `cet` decision, but it is a form's.

C. **On an `Option`, a constraint applies to the value when there is one.**
   It never makes the field required: `nickname: Option<String>` with
   `max_length = 30` may be blank. The probe already stores the bound
   peeled (`Option<u64>`'s `min` is a `u64`). **DECIDED (Todd, 2026-12-04), as recommended.**

D. **Field-level only, for now.** A constraint on the TYPE
   (`#[facet(cet::max_length = 40)] struct Tag(String);`) would apply
   wherever the type appears, list and set items included, and the probe
   showed a `const fn` can read type-level attributes. But it raises
   questions this plan need not answer (a type's constraint and a field's on
   the same value, a constraint on a type formoxus reads through a list
   entry). **DECIDED (Todd, 2026-12-04), as recommended.** Refuse it now (the `__attr!` arm without a
   field is a compile error), and plan it later if apcsp wants one.

E. **When a `pattern`'s regex syntax is checked. DECIDED (Todd,
   2026-12-04): E.1, at compile time, through `cet-macros`.**

   **Todd asked: how does formoxus do this?** `form!` is a proc macro, so it
   hands the pattern literal to `regress` while it runs (`checked_pattern` in
   `formoxus-macros/src/form/field.rs`), with the `v` flag a browser uses,
   and a bad pattern is a compile error at the literal. `cet` cannot do that
   in `__attr!` itself: facet's derive calls `cet::__attr!` by name, so it is
   a `macro_rules!`, which matches tokens but cannot run code. Two ways:

   1. **A proc macro behind the `pattern` arm** (recommended; the draft
      recommended 2). `__attr!`'s `pattern` arm forwards the literal to
      `cet::__pattern!`, in a new crate `cet-macros` that depends on
      `regress` and `litrs` (to read the string literal). No `syn`, which the
      draft wrongly said it would need. The error then matches `form!`'s, at
      the literal. Cost: one small proc-macro crate, run at compile time and
      absent at runtime, and no extra line on any struct (the extra line is
      what sank `#[cet::model]`, decision M). Box 2 probes the forwarding: a
      `macro_rules!` hands a captured fragment to a proc macro wrapped in an
      invisible group, which `__pattern!` must unwrap. `cet-macros` must use
      the same `regress` version formoxus checks values with.
   2. **When the form is built** (the draft): formoxus compiles the pattern
      and panics, naming the model and field. No new crate, but the mistake
      shows only once a form over the model is built, and `ithell` needs a
      check of its own.

   Either way formoxus compiles the pattern again at runtime to use it, and
   `cet::pattern`'s docs say the syntax is HTML's (ECMAScript).

F. **`min` above `max`** (and the same for lengths and item counts).
   DECIDED (Todd, 2026-12-04): F.1, a panic when the form is built, written
   as one function on a model field that #18's walk reuses; #18 is the next
   plan.

   **Todd asked: didn't formoxus check this at compile time?** It does,
   because one `form!` entry holds both keys. `form!` emits
   `const _: () = assert!((min as f64) <= (max as f64), …)` beside the
   field (`formoxus-macros/src/form/field.rs`),
   which works for any constant expression, and compares `min_items` with
   `max_items` as literals in the macro. `cet` cannot, for a structural
   reason: facet's derive calls `__attr!` once per key, so no expansion ever
   sees both `min = 1` and `max = 10`. A proc macro behind it (E.1) is called
   once per key too, and the calls cannot leave each other a named item (a
   `macro_rules!` cannot build a per-field name, and each call expands inside
   its own expression). Nor can `form!` check a model's bounds: its `const _`
   items can find a top-level field's attributes, but the values sit behind
   type-erased pointers a `const` reads only with `unsafe`, and a nested
   field's shape sits behind a function pointer. Two ways:

   1. **A build-time panic** (the draft, recommended), naming the model and
      field, the first time a form over the model is built, so any suite test
      that renders one catches it. Keeps the keys `form!`'s and HTML's
      (`CET_PLAN.md` decision L).
   2. **One key per pair, written as a Rust range**: `cet::range = 1..=120`,
      `cet::length = 3..=30`, `cet::items = 1..`, and `..=30` for a maximum
      alone. One call then sees both ends, and a `const` assert refuses
      `5..=2` at compile time. Costs: the model's spelling differs from
      `form!`'s `min: 1, max: 120` (unless `form!` changes to match), it
      reopens `CET_PLAN.md` decision L, an exclusive end (`1..10`) has to be
      refused, and box 2 would have to probe a `const` comparison of bounds
      typed through `<T as Numeric>::Bound`.

   **Todd then asked: is this where we finally check everything at
   startup?** Yes: that is issue #18 ("Check a model's whole shape up
   front, not when a lazy subtree is first built"). Its proposal: `form!`
   adds an `inventory::submit!` entry (the model's `SHAPE`, the paths
   carrying `sort_by` or `set`, `file!()`/`line!()`), and a walk over every
   registered model's shape, visited set and all, collects EVERY problem and
   panics once with the list. It runs on the first `form_for` anywhere
   (so the first SSR render checks every form in the binary, library
   crates' too) and from a public `formoxus::check_all()` for a dev's own
   test or `main`; `TypeRegistry::install`, which an app with a `types!`
   list already calls at the top of `main`, is a third natural place. A
   compile-time walk stays impossible (`const_shape_walk_blocked.md`).
   `inventory` 0.3.24 is already in the lock through `dioxus-fullstack`.

   Today a top-level field's constraints are checked as soon as a form is
   first built, but one inside an empty list's items, a `None` option or an
   unpicked variant only when a user reaches it, in the browser: exactly
   #18's problem. So with F.1, the constraint checks are written as one
   function on a model field, which the leaf build calls now and #18's walk
   calls for every field. #18 has open questions of its own (a hand-built
   `FormSpec` is not registered; a `form!` in a generic fn cannot register;
   debug builds only or always), so it is cleaner as the next plan than as
   boxes here.

G. **`check = fn(&T) -> Result<(), String>`** runs on both sides of the
   wire, after the built-in constraints, and its `Err` text is the message.
   One `check` per field. Not on a field of a generic struct (a limit of the
   grammar, documented). **DECIDED (Todd, 2026-12-04), as recommended.**

H. **`readonly` in formoxus.** `CET_PLAN.md` decision N: "set when the
   record is created, never changed after", so an empty form shows it as an
   ordinary field and a form filled from a record shows it read-only or
   leaves it out, the form's choice. **DECIDED (Todd, 2026-12-04), as recommended.** Three things:
   1. **Which is the default when filled from a record.** Recommended:
      shown, with HTML's `readonly` attribute. Not `disabled`: a disabled
      input is left out of the submit, so a required field would come back
      missing.
   2. **How a form chooses the other.** Recommended: a form-level `form!`
      key, `readonly: hide` (default `show`).
   3. **The server must not trust the submitted value.** A user can edit a
      `readonly` attribute away. Recommended: a new
      `Submission::accept_over(existing: &T, spec, values)` that builds the
      model from the wire but takes every `readonly` and `computed` field
      from `existing`, the stored record. Plain `accept` stays for a create,
      where there is no record yet and `readonly` means nothing.

   This needs formoxus to know that a form was filled from a record:
   `form_for` would mark the state, and `empty_form` would not.

I. **`computed` in formoxus.** Already decided (`CET_PLAN.md` decision O):
   `form!` refuses a `computed` field named in it, and the form fills one
   with its type's `Default`, which storage replaces or leaves out. **DECIDED (Todd, 2026-12-04), as recommended.**
   1. **Rendering.** Recommended: nothing at all, not even a hidden input,
      so a computed value never travels.
   2. **Where "has no `Default`" is caught.** Recommended: at compile time
      if `form!` can read the shape's default function in a `const` (box 2
      probes it), otherwise when the form is built, naming the field.
   3. **`accept_over`** takes the stored value, as for `readonly` (H.3).

J. **`unique` and `unique_together` are carried, and formoxus reads
   neither.** A form cannot check uniqueness alone; the store refuses a
   clash, and the dev turns that into an error with `reject_field` (or
   `reject` for `unique_together`). The docs show how. A hook that does
   this automatically waits until `ithell` exists to say what a store's
   refusal looks like. **DECIDED (Todd, 2026-12-04), as recommended.** Todd: formoxus ignores them;
   `ithell` respects them.

K. **DECIDED (Todd, 2026-12-04): the reader lives in `cet`, with facet's
   `reflect`.** `cet::Constraints::of(field: &facet::Field)` (and `of_struct`
   for `unique_together`), so formoxus and `ithell` share one reader and
   cannot disagree about the grammar. The draft made that conditional on
   writing it without `reflect`; Todd: `ithell` will likely need `reflect`
   too, so `cet` turns it on and the condition (and its probe) is dropped.
   The workspace `Cargo.toml` comment saying a models crate should not get
   reflection changes with it. In an app with formoxus or `ithell`,
   `reflect` was compiled anyway (cargo unifies features), so only a model
   crate built alone pays. Todd, the same day: `reflect` always on, no
   `cet` feature.

L. **Who builds what.** **DECIDED (Todd, 2026-12-04), as recommended.** As in `CET_PLAN.md` decision I:
   Claude probes and writes the tests first; Todd writes the `cet` grammar
   (box 4) and the formoxus layer (box 5); Claude writes the `form!` checks
   (box 6); `readonly` and `computed` (box 7) are split once H and I are
   decided.

M. **DECIDED (Todd, 2026-12-04): constraints are spelled
   `#[facet(cet::…)]`**, several on one field sharing one attribute:
   `#[facet(cet::unique, cet::max_length = 30)]`. Todd asked whether it could
   be shorter; neither shorter spelling works at a price worth paying:
   1. **`#[cet(min = 3)]` alone is refused by rustc** ("cannot find
      attribute `cet`"). A field attribute must be a helper some derive on
      the struct declares, and facet's declares only `facet`
      (`#[proc_macro_derive(Facet, attributes(facet))]` in facet-macros
      0.46.5). A `cet` derive could declare it, but could not put the
      values into the shape, which only facet's derive writes and which is
      the only place a reader walking a model's nested types can find them.
      Rust has no attribute macros on fields, so `#[cet::min(3)]` is out
      too. What would work is a struct-level `#[cet::model]` above the
      derive that rewrites `#[cet(…)]` into `#[facet(cet::…)]`; Todd ruled
      it out as not worth a proc-macro crate in `cet` and one more line on
      every struct.
   2. **`#[facet(min = 3)]`, with no namespace, cannot be made to reach
      `cet`.** facet's derive sends a key without a namespace to
      `::facet::__attr!` by an absolute path (`emit_attr_for_field` in
      facet-macros-impl 0.46.5's `extension.rs`), so no import can step in,
      and facet's own grammar refuses `min`. `#[facet(crate = ::cet)]` would
      reroute every key without a namespace, facet's own `rename` and
      `transparent` included, to `cet`, which would then have to re-export
      all of facet and forward the keys it does not know. That ties `cet` to
      facet's internal routing, costs a line per struct anyway, and puts
      `cet`'s keys in facet's namespace, where a future facet `min` would
      collide.
   3. **An alias does work** (the probe showed the stored namespace stays
      `"cet"`): `use cet as c;` then `#[facet(c::min = 1)]`. Allowed, not
      recommended: `cet::` tells a reader which crate the rule comes from.

## Traps

1. **Thread the field's attributes to the leaf.** `node_for` has the facet
   `Field`; `node_for_shape` does not. An `Option` field goes through
   `option_node` and back into `node_for_shape` with the same path, and must
   keep them. A list's or set's items have no `Field` and get none
   (decision D), but the list itself carries `min_items` and `max_items`.
   A struct variant's fields are fields too.
2. **A bound is stored as the field's type with `Option` peeled**, so on an
   `Option<u64>` field it is a `u64`; compare it with the value inside the
   `Option`, never with the `Option`.
3. **The namespace is matched as the string `"cet"`**, whatever alias the
   model wrote (`use cet as rules;`).
4. **facet 0.50 may change the `__attr!` protocol.** formoxus stays on
   0.46.5 until 0.50 is stable (`facet_050_compatibility.md`); box 2 checks
   the release candidate so the upgrade is not a surprise.
5. **`pattern` and a textarea.** HTML has no `pattern` on a `<textarea>`,
   and `form!` refuses one there. A model's `pattern` on a field rendered as
   a textarea is still checked by formoxus on both sides, and simply not
   sent as an attribute.
6. **An empty value is never checked against a constraint.** Empty is
   absence: "This field is required." for a required field, `None` for an
   `Option`.
7. **A hand-built `FormSpec`** (no `form!`) gets the model's constraints
   too, since they are read at build. It does not get decision S's
   duplicate check, which is `form!`'s; there, the spec's own setting and
   the model's both apply.

## Boxes

- [x] **1.** (Todd) Decide A to L. All decided 2026-12-04; A with the
  trait impls listed under it.

- [x] **2.** (Claude) Probe, on facet 0.46.5, in the scratchpad:

  1. A struct-level attribute that lists fields: `unique_together(name,
     parent)`, and a compile error for a name that is not a field.
  2. Bounds on a field of a generic struct.
  3. Bare flags: `unique`, `readonly`, `computed`.
  4. `__attr!`'s `pattern` arm forwarding the literal to a proc macro in
     `cet-macros` (decision E.1), unwrapping the invisible group.
  5. Reading a shape's default function in a `const` (decision I.2).
  6. Whether facet 0.50.0-rc's derive calls `__attr!` the same way.
  7. Only if F.2: a range value through the derive, and a `const` assert
     comparing its ends typed as `<T as Numeric>::Bound`.

  **DONE 2026-12-04**, all six working, on 0.46.5 and on 0.50.0-rc.7
  alike. Item 7 was not needed (F.1). The probe was a scratch workspace
  (`cet`, `cet-macros`, a `model` crate with one passing binary and one
  binary per misuse), not kept in the repo. What box 4 needs from it:

  1. **The protocol, exactly.** A field key arrives as
     `@ns { cet } min { number : u32 | 1 }`: the value follows `|` with NO
     `=` in 0.46.5. `cet_constraints_probe.md` said `| = value`, taken from
     facet's own arms, which accept both; match `| $(=)? $v:expr`. A flag
     arrives as `unique { name : String }`. A struct-level key with a list
     arrives as `unique_together { | name, parent }`, with no parentheses.
     A struct with type or const parameters gets an `@const` prefix on every
     call, and its payloads must be `&const { … }` (no `static` can name the
     parameters); one arm, `(@const $($rest:tt)*) => { $crate::__attr!($($rest)*) }`,
     plus `&const` in every arm, covers both cases.
  2. **`unique_together` checks its names** with
     `let _ = ::core::mem::offset_of!(Self, name);` inside the `&const`:
     `Self` is the model there, and a wrong name is rustc's own "no field
     `nme` on type `T`" at the name, with its "a field with a similar name
     exists" suggestion. It works on a generic struct too. Stored as a
     `Fields(&'static [&'static str])` payload deriving `Facet`.
  3. **A generic struct works** for every key on a field whose type does not
     mention the parameters, and for `max_items` on a `Vec<T>`. `min` on a
     field of type `X` is the `Numeric` refusal ("`X` is not one"), as it
     should be.
  4. **Flags** store `&()`. A value on one is refused at the value.
  5. **`pattern` through `cet-macros` works.** The literal reaches the proc
     macro inside exactly ONE invisible group, which it unwraps. A bad regex
     is "`pattern` is not a valid regular expression: …" at the literal, the
     same words as `form!`. A non-literal (`pattern = PAT`) is refused at
     `PAT`. `cet-macros` needs `regress` and `litrs` only.
  6. **A bonus from `cet-macros`: errors at the right token.** A
     `compile_error!` from `__attr!` itself points at `#[derive(Facet)]`,
     not at the key. A second proc macro, `__error!(token "message")`,
     emits it at the token's span instead, so an unknown key, a type-level
     key (decision D) and a value on a flag all point at the key or value.
     Every other misuse already pointed at the key, value or field type
     (`on_unimplemented`, `overflowing_literals`, E0308).
  7. **`computed` can demand `Default` in `cet` itself**:
     `const { cet::__default::<$ty>() }` where
     `pub const fn __default<T: Default>() {}`. A type without one is
     rustc's "the trait bound `Stamp: Default` is not satisfied" at the
     field's type. A `const fn` can also read a shape's default function
     (`shape.type_ops` → `default_in_place.is_some()`; a derived
     `Default` shows up there), but `form!` cannot reach a field's shape in
     a `const` (a function pointer), so the check belongs in `cet`. Open
     question for Todd below.
  8. **The reader (K) needs one `unsafe`.** Comparing a stored bound with a
     value goes through a `Peek` of the attribute's data, and facet has no
     safe way to make one from an `Attr`'s `OxRef`, in 0.46.5 or in
     0.50.0-rc.7: `Peek::unchecked_new(attr.data.ptr(), attr.data.shape())`.
     It is sound (`Attr::new` paired the pointer with its type's shape), and
     `Peek::partial_cmp` then gives `Less`/`Equal`/`Greater` against
     `Peek::new(&value)`. Open question for Todd below.
  9. **facet 0.50.0-rc.7**: the derive calls `__attr!` exactly the same way;
     every arm and every misuse message is unchanged. Two changes reach the
     reader only: `Attr`'s fields became methods (`ns()`, `key()`,
     `data()`), and `TypeOps` is `#[non_exhaustive]`. One more reason for
     ONE reader in `cet` (K).

  **Decided after the probe:**

  1. **`computed` requires `Default` in `cet`, for every reader?**
     DECIDED (Todd, 2026-12-04): yes; "it doesn't have to be the real value,
     just a reasonable default". A computed field is one whoever creates the record
     does not supply, so any reader that builds the model before the value
     exists needs a placeholder; it answers decision I.2 at compile time, at
     the model. `ithell` reading a stored record loses nothing.
  2. **The reader's one `unsafe`.** DECIDED (Todd, 2026-12-04), as
     recommended: allow it in that one
     function in `cet`, with a SAFETY comment, and ask facet upstream for a
     safe `Peek` from an `OxRef` (or from an `Attr`); the workspace denies
     `unsafe_code`, which an `#[allow]` on one item overrides.

- [ ] **3.** (Claude) Tests first, on `constraints`. In `cet`: the grammar,
  with trybuild goldens for each misuse in "What exists" 1.2 (`cet` gains
  `trybuild` as a dev-dependency). In formoxus's suite: each value
  constraint checked on both sides with `form!`'s message, its HTML
  attribute, an `Option` left blank, a bad pattern and `min` above `max`
  panicking at build, `readonly` and `computed` as decided in H and I, and
  `accept_over`. Goldens for `form!` repeating a model's constraint and
  naming a `computed` field.

- [ ] **4.** (per L) `cet-macros` DONE 2026-12-04 by Claude (Todd asked):
  `__pattern!` and `__error!`, re-exported hidden from `cet`, with unit
  tests, `tests/pattern.rs` (fragments unwrapped; mutation-checked) and 7
  trybuild goldens. Left for Todd: `cet`: the grammar, the payload types, the typing
  traits, the reader (K, with `reflect` on), and docs on each key.

- [ ] **5.** (per L) formoxus: the attributes threaded to the leaf (trap 1),
  the constraint layer (A, B, C, G) with its HTML attributes, and the
  build-time checks (F), as one function on a model field so #18's walk
  can call it.

- [ ] **6.** (per L) `form!`: decision S's compile-time duplicate check, and
  `computed` refused.

- [ ] **7.** (per L) `readonly` and `computed`: rendering, the `Default`
  fill, `form_for` marking the state, and `Submission::accept_over`.

- [ ] **8.** (Claude) `unique` and `unique_together`: a test that they are
  carried and ignored, and the docs showing `reject_field` for a store's
  refusal.

- [ ] **9.** (Claude) A test form and e2e pair (a model's `min` and
  `max_length` blocked by the browser and, with its check off, reported by
  formoxus; a `readonly` field read-only on an edit form), a gallery
  example, the README, and memory.

- [ ] **10.** (Todd) Merge. Then an apcsp note: which of its
  `#[surreal_table(assertion = …)]` become `cet` constraints, to do when
  `ithell` reads them.
