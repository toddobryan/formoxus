# Model constraints in formoxus: applying `cet`'s

**Note, 2026-12-07:** `unique`, `unique_together`, `readonly` and
`computed` moved out of `cet` into a sibling crate, `cet-storage`, in the
`cet` repo (its `CET_STORAGE_DECISIONS.md`): a model writes
`#[facet(cet_storage::readonly)]` and the rest, and they are read with
`cet_storage::StorageDescriptor`, not `cet`'s reader, which is now
`cet::FieldDescriptor`. What they mean, and decisions H, I and J below,
did not change. So box 5 makes formoxus depend on `cet-storage` too, and
`form!`'s refusal of a `computed` field (box 4) reads it there. Nothing
built yet reads any of them, so no code changed.

Status: 2026-12-04. Split the same day from the plan of the same name, which
moved with `cet` into its own repo (github.com/toddobryan/cet, checked out
beside this one as `../cet`, `MODEL_CONSTRAINTS_PLAN.md` at its root, with
this plan's history up to the split). That half is the grammar a model
writes, `#[facet(cet::min = 1)]` and the rest, and the reader. This half is
how formoxus applies what the reader returns. Branch: `constraints`.

The two halves share one set of decision letters, A to M, all decided by
Todd on 2026-12-04. Each decision's text lives with the work it shapes: D,
E, K and M are `cet`'s alone and are only there; A, C, G, I and L are split,
each half in its repo; B, F, H and J are here alone.

## Why

A model's constraints should be written once, on the model, and every
consumer should honour them; `cet`'s plan says why, and what the grammar
looks like. formoxus is the first consumer. Today a form over a model with
`number: u32` that must be at least 1 needs `number => { min: 1 }` in
`form!`, beside whatever storage says. With this plan, `#[facet(cet::min =
1)]` on the model is enough: formoxus reads it, checks it on both sides of
the wire with `form!`'s words, and sends the HTML attribute.

## What exists, checked 2026-12-04

1. **formoxus today** takes the same five value constraints from `form!`
   (`min`, `max`, `min_length`, `max_length`, `pattern`) plus `min_items` and
   `max_items`. `form!` writes them into the field's typed settings
   (`__f.min_length = Some(3)`), so they reach only a path `form!` names, and
   only a field that has that setting.
2. **The leaf build cannot see the model's field today.** `build::node_for`
   holds the facet `Field` (and so its attributes) but passes only its shape
   and name on to `node_for_shape`, which builds the leaf.
3. **`cet`'s reader does not exist yet.** It is `cet`'s box 4 (Todd):
   `cet::Constraints::of(field: &facet::Field)` and `of_struct`. Until it
   exists, this half can be planned and its tests written, but not built.

## The design

1. **formoxus reads the constraints when it builds a form**, from the model
   field the leaf comes from, through `cet`'s reader, and applies them beside
   the field's own check (decision A). Each also goes out as its HTML
   attribute, as `form!`'s do.
2. **`form!`** refuses a constraint the model already states (decision S,
   `CUSTOM_FIELDS_PLAN.md`) and a `computed` field it names, both at compile
   time.
3. **`readonly` and `computed`** change how formoxus renders and accepts a
   form (decisions H and I). **`unique` and `unique_together`** are carried
   and read by nothing in formoxus (decision J). All four are
   `cet-storage`'s since 2026-12-07, read with `StorageDescriptor`.

## Decisions

A. **(formoxus's half.) How formoxus applies a model constraint.** Two ways:
   1. **A constraint layer on the leaf, beside the field** (DECIDED, Todd,
      2026-12-04). The leaf holds the model field's constraints and checks
      the value against them after the field's own `check`, through facet:
      `partial_cmp` for a bound, a character count for a length, `regress`
      for a pattern. It adds their HTML attributes to the field's.
   2. **Folded into the field's typed settings**, as `form!`'s are. That
      only works for a field that HAS the setting (`StringField` has
      `min_length`, a dev's `TimeLimitField` does not), and settings are
      written by `form!` at compile time, for paths `form!` names. Most model
      fields are never named in `form!`, so this would mean a second,
      run-time way to write typed settings.

   The layer works for every field the same way, built-in or not, and needs
   nothing from a field's author.

   Todd asked whether formoxus can check that the field allows the
   constraint. `cet` checks it at compile time against the field's Rust TYPE
   (its `Numeric`, `Text` and `Items` traits; `cet`'s half of A lists the
   impls). `form!` today asks a different question, whether this `Field` has
   the setting, but with the layer every `Field` can apply every constraint
   the type allows, because the layer checks the parsed value (a bound) or
   the submitted text (a length, a pattern), never the field's settings. So
   there is nothing further for formoxus to refuse. The widget matters only
   for the HTML attribute: the layer emits one only where `formoxus-spec`'s
   table says the widget's element takes it (trap 3 is one case).

B. **The messages are `form!`'s words.** A model's `max_length = 30` says
   "length must be at most 30", exactly as `form!`'s does, so a user cannot
   tell where a constraint came from. DECIDED (Todd, 2026-12-04), as
   recommended. The alternative, messages in `cet`, would make the wording a
   `cet` decision, but it is a form's.

C. **(formoxus's half.) On an `Option`, a constraint never makes the field
   required**: `nickname: Option<String>` with `max_length = 30` may be
   blank, and a value is checked when there is one. DECIDED (Todd,
   2026-12-04), as recommended.

F. **`min` above `max`** (and the same for lengths and item counts) is a
   panic when the form is built, naming the model and field, written as ONE
   function on a model field that issue #18's walk reuses; #18 is the next
   plan. DECIDED (Todd, 2026-12-04).

   Todd asked whether formoxus didn't check this at compile time. It does,
   because one `form!` entry holds both keys. `form!` emits
   `const _: () = assert!((min as f64) <= (max as f64), …)` beside the
   field (`formoxus-macros/src/form/field.rs`), which works for any
   constant expression, and compares `min_items` with `max_items` as
   literals in the macro. `cet` cannot, for a structural reason: facet's
   derive calls `__attr!` once per key, so no expansion ever sees both
   `min = 1` and `max = 10`. A proc macro behind it is called once per key
   too, and the calls cannot leave each other a named item (a `macro_rules!`
   cannot build a per-field name, and each call expands inside its own
   expression). Nor can `form!` check a model's bounds: its `const _` items
   can find a top-level field's attributes, but the values sit behind
   type-erased pointers a `const` reads only with `unsafe`, and a nested
   field's shape sits behind a function pointer. Two ways were offered:

   1. **A build-time panic** (chosen), the first time a form over the model
      is built, so any suite test that renders one catches it. Keeps the
      keys `form!`'s and HTML's (`CET_PLAN.md` decision L).
   2. **One key per pair, written as a Rust range**: `cet::range = 1..=120`,
      `cet::length = 3..=30`, `cet::items = 1..`. One call then sees both
      ends, and a `const` assert refuses `5..=2` at compile time. Rejected:
      the model's spelling would differ from `form!`'s `min: 1, max: 120`,
      and it reopens `CET_PLAN.md` decision L.

   Todd then asked whether this is where we finally check everything at
   startup. Yes: that is issue #18 ("Check a model's whole shape up front,
   not when a lazy subtree is first built"). Its proposal: `form!` adds an
   `inventory::submit!` entry (the model's `SHAPE`, the paths carrying
   `sort_by` or `set`, `file!()`/`line!()`), and a walk over every
   registered model's shape, visited set and all, collects EVERY problem and
   panics once with the list. It runs on the first `form_for` anywhere (so
   the first SSR render checks every form in the binary, library crates'
   too) and from a public `formoxus::check_all()` for a dev's own test or
   `main`; `TypeRegistry::install`, which an app with a `types!` list
   already calls at the top of `main`, is a third natural place. A
   compile-time walk stays impossible (`const_shape_walk_blocked.md`).
   `inventory` 0.3.24 is already in the lock through `dioxus-fullstack`.

   Today a top-level field's constraints are checked as soon as a form is
   first built, but one inside an empty list's items, a `None` option or an
   unpicked variant only when a user reaches it, in the browser: exactly
   #18's problem. #18 has open questions of its own (a hand-built
   `FormSpec` is not registered; a `form!` in a generic fn cannot register;
   debug builds only or always), so it is the next plan rather than boxes
   here.

G. **(formoxus's half.) A model's `check`** runs on both sides of the wire,
   after the built-in constraints, and its `Err` text is the message.
   DECIDED (Todd, 2026-12-04), as recommended.

H. **`readonly` in formoxus.** `CET_PLAN.md` decision N: "set when the
   record is created, never changed after", so an empty form shows it as an
   ordinary field and a form filled from a record shows it read-only or
   leaves it out, the form's choice. DECIDED (Todd, 2026-12-04), as
   recommended:
   1. **The default when filled from a record**: shown, with HTML's
      `readonly` attribute. Not `disabled`: a disabled input is left out of
      the submit, so a required field would come back missing.
   2. **How a form chooses the other**: a form-level `form!` key,
      `readonly: hide` (default `show`).
   3. **The server must not trust the submitted value.** A user can edit a
      `readonly` attribute away. A new
      `Submission::accept_over(existing: &T, spec, values)` builds the model
      from the wire but takes every `readonly` and `computed` field from
      `existing`, the stored record. Plain `accept` stays for a create,
      where there is no record yet and `readonly` means nothing.

   This needs formoxus to know that a form was filled from a record:
   `form_for` would mark the state, and `empty_form` would not.

I. **(formoxus's half.) `computed` in formoxus.** Already decided
   (`CET_PLAN.md` decision O): `form!` refuses a `computed` field named in
   it, and the form fills one with its type's `Default`, which storage
   replaces or leaves out. `cet` guarantees the `Default` exists at compile
   time (`cet`'s half of I). DECIDED (Todd, 2026-12-04), as recommended:
   1. **Rendering**: nothing at all, not even a hidden input, so a computed
      value never travels.
   2. **`accept_over`** takes the stored value, as for `readonly` (H.3).

J. **`unique` and `unique_together` are carried, and formoxus reads
   neither.** A form cannot check uniqueness alone; the store refuses a
   clash, and the dev turns that into an error with `reject_field` (or
   `reject` for `unique_together`). The docs show how. A hook that does
   this automatically waits until `ithell` exists to say what a store's
   refusal looks like. DECIDED (Todd, 2026-12-04), as recommended. Todd:
   formoxus ignores them; `ithell` respects them.

L. **(formoxus's half.) Who builds what.** DECIDED (Todd, 2026-12-04), as in
   `CET_PLAN.md` decision I: Claude writes the tests first; Todd writes the
   formoxus layer (box 3); Claude writes the `form!` checks (box 4);
   `readonly` and `computed` (box 5) are split between us when we get there.

## Traps

1. **Thread the field's attributes to the leaf.** `node_for` has the facet
   `Field`; `node_for_shape` does not. An `Option` field goes through
   `option_node` and back into `node_for_shape` with the same path, and must
   keep them. A list's or set's items have no `Field` and get none (`cet`'s
   decision D), but the list itself carries `min_items` and `max_items`.
   A struct variant's fields are fields too.
2. **A bound is stored as the field's type with `Option` peeled**, so on an
   `Option<u64>` field it is a `u64`; compare it with the value inside the
   `Option`, never with the `Option`.
3. **`pattern` and a textarea.** HTML has no `pattern` on a `<textarea>`,
   and `form!` refuses one there. A model's `pattern` on a field rendered as
   a textarea is still checked by formoxus on both sides, and simply not
   sent as an attribute.
4. **An empty value is never checked against a constraint.** Empty is
   absence: "This field is required." for a required field, `None` for an
   `Option`.
5. **A hand-built `FormSpec`** (no `form!`) gets the model's constraints
   too, since they are read at build. It does not get decision S's
   duplicate check, which is `form!`'s; there, the spec's own setting and
   the model's both apply.

## Boxes

Numbered afresh at the split. Before it, the one plan had boxes 1 to 10:
its 1 is this 1, its 2 (the probe) and 4 (the grammar) are `cet`'s, its 3
is split (this 2 is formoxus's part), and its 5 to 10 are this 3 to 8.

- [x] **1.** (Todd) Decide A to M. All decided 2026-12-04.

- [ ] **2.** (Claude) Tests first, on `constraints`. In the suite: each
  value constraint checked on both sides with `form!`'s message, its HTML
  attribute, an `Option` left blank, `min` above `max` panicking at build,
  `readonly` and `computed` as decided in H and I, and `accept_over`.
  Goldens for `form!` repeating a model's constraint and naming a
  `computed` field. They compile once `cet`'s box 4 exists.

- [ ] **3.** (Todd) The attributes threaded to the leaf (trap 1), the
  constraint layer (A, B, C, G) with its HTML attributes, and the
  build-time checks (F), as one function on a model field so #18's walk
  can call it.

- [ ] **4.** (Claude) `form!`: decision S's compile-time duplicate check,
  and `computed` refused.

- [ ] **5.** (split per L) `readonly` and `computed`: rendering, the
  `Default` fill, `form_for` marking the state, and
  `Submission::accept_over`. Read with `cet_storage::StorageDescriptor`,
  so formoxus gains `cet-storage` as a dependency here.

- [ ] **6.** (Claude) `unique` and `unique_together`: a test that they are
  carried and ignored, and the docs showing `reject_field` for a store's
  refusal.

- [ ] **7.** (Claude) A test form and e2e pair (a model's `min` and
  `max_length` blocked by the browser and, with its check off, reported by
  formoxus; a `readonly` field read-only on an edit form), a gallery
  example, the README, and memory.

- [ ] **8.** (Todd) Merge. Then an apcsp note: which of its
  `#[surreal_table(assertion = …)]` become `cet` constraints, to do when
  `ithell` reads them.
