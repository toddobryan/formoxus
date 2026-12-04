# Model constraints: `#[facet(cet::…)]` on a plain model

Status: 2026-12-04, DRAFT. Written by Claude at Todd's request, the day `cet`
(Email and Password) merged into `main`. Nothing here is decided except what
`CET_PLAN.md` decisions J to Q already decided, and M below (the
spelling, decided by Todd 2026-12-04). Decisions A to L are open for Todd.
Branch: `constraints`.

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

B. **The messages are `form!`'s words.** A model's `max_length = 30` says
   "length must be at most 30", exactly as `form!`'s does, so a user cannot
   tell where a constraint came from. Recommended. The alternative, messages
   in `cet`, would make the wording a `cet` decision, but it is a form's.

C. **On an `Option`, a constraint applies to the value when there is one.**
   It never makes the field required: `nickname: Option<String>` with
   `max_length = 30` may be blank. The probe already stores the bound
   peeled (`Option<u64>`'s `min` is a `u64`). Recommended.

D. **Field-level only, for now.** A constraint on the TYPE
   (`#[facet(cet::max_length = 40)] struct Tag(String);`) would apply
   wherever the type appears, list and set items included, and the probe
   showed a `const fn` can read type-level attributes. But it raises
   questions this plan need not answer (a type's constraint and a field's on
   the same value, a constraint on a type formoxus reads through a list
   entry). Recommended: refuse it now (the `__attr!` arm without a field is
   a compile error), and plan it later if apcsp wants one.

E. **A `pattern`'s regex syntax is checked when the form is built.** formoxus
   compiles it with `regress` (the `v` flag, as a browser does) and panics,
   naming the model and field, if it does not compile. Checking it at compile
   time would need a proc macro in `cet`, and `syn` with it, which a models
   crate should not get. `cet::pattern`'s docs say the syntax is HTML's
   (ECMAScript), so another reader knows. Recommended.

F. **`min` above `max` (and the same for lengths and item counts) is a
   build-time panic too**, naming the field. A `const` check cannot see both
   attributes, and `form!` cannot walk a model's nested shapes at compile
   time (a field's shape sits behind a function pointer). Recommended.

G. **`check = fn(&T) -> Result<(), String>`** runs on both sides of the
   wire, after the built-in constraints, and its `Err` text is the message.
   One `check` per field. Not on a field of a generic struct (a limit of the
   grammar, documented). Recommended.

H. **`readonly` in formoxus.** `CET_PLAN.md` decision N: "set when the
   record is created, never changed after", so an empty form shows it as an
   ordinary field and a form filled from a record shows it read-only or
   leaves it out, the form's choice. Three things to decide:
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
   with its type's `Default`, which storage replaces or leaves out. Open:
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
   refusal looks like. Recommended.

K. **Where the code that READS the attributes lives.** Recommended: in
   `cet`, as `cet::Constraints::of(field: &facet::Field)` (and `of_struct`
   for `unique_together`), so formoxus and `ithell` share one reader and
   cannot disagree about the grammar. Only if it can be written without
   facet's `reflect` feature, which `cet` deliberately does not turn on
   (box 2 probes it). Failing that, formoxus has its own reader, and
   `ithell` copies it.

L. **Who builds what.** Recommended, as in `CET_PLAN.md` decision I:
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

- [ ] **1.** (Todd) Decide A to L. M is decided.

- [ ] **2.** (Claude) Probe, on facet 0.46.5, in the scratchpad:

  1. A struct-level attribute that lists fields: `unique_together(name,
     parent)`, and a compile error for a name that is not a field.
  2. Bounds on a field of a generic struct.
  3. Bare flags: `unique`, `readonly`, `computed`.
  4. Reading the stored values with `facet` alone, without `reflect`
     (decision K).
  5. Reading a shape's default function in a `const` (decision I.2).
  6. Whether facet 0.50.0-rc's derive calls `__attr!` the same way.

- [ ] **3.** (Claude) Tests first, on `constraints`. In `cet`: the grammar,
  with trybuild goldens for each misuse in "What exists" 1.2 (`cet` gains
  `trybuild` as a dev-dependency). In formoxus's suite: each value
  constraint checked on both sides with `form!`'s message, its HTML
  attribute, an `Option` left blank, a bad pattern and `min` above `max`
  panicking at build, `readonly` and `computed` as decided in H and I, and
  `accept_over`. Goldens for `form!` repeating a model's constraint and
  naming a `computed` field.

- [ ] **4.** (per L) `cet`: the grammar, the payload types, the typing
  traits, the reader if K holds, and docs on each key.

- [ ] **5.** (per L) formoxus: the attributes threaded to the leaf (trap 1),
  the constraint layer (A, B, C, G) with its HTML attributes, and the
  build-time checks (E, F).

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
