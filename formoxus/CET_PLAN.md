# `cet`: value types for plain models, and formoxus's fields for them

Status: 2026-12-04. DONE: A to I decided, boxes 1 to 7 done, merged into `main`.
The constraints of K to Q are built in `MODEL_CONSTRAINTS_PLAN.md`.
K to Q (which constraints live on the model, from `CUSTOM_FIELDS_PLAN.md`
box 10) DECIDED 2026-12-04, recorded here, built in a later plan.
This plan replaces `CUSTOM_FIELDS_PLAN.md` box 11 ("More built-in types").

## Why

A dev who wants an email field writes the same `struct Email(String)`, the
same field for it and the same widget line in every app. Django ships an
`EmailField` for this reason. formoxus should ship one too, but under
"models stay plain" the type cannot live in formoxus: a models crate that
names `formoxus::Email` depends on a form library, and apcsp's `models`
crate does not.

Todd decided on 2026-11-29 that each type comes from a crate the model can
depend on without a form library behind it. For `Email` and `Password` no
existing crate works, because none implements `Facet` (see below), so we
write a small one: **`cet`** (the end of "facet", and French for "this").
It depends only on facet and `htmlmail` (decision D). It is also where box
10's model constraints will
go, so the name `facetous` is retired.

`Email` and `Password` come first, because they are the two a real form
(apcsp's login and change-password) needs now. Other types wait until these
two are settled.

## What exists, checked 2026-11-29

1. **`email_address`** 0.2.10 (released 2026-11-16, 112M downloads) has
   features for serde, sqlx, utoipa and zeroize, but none for facet.
   **`tag_password`** 0.1.3 was last updated 2023-11-25, pulls in argon2,
   and has no facet support. **`secrecy::SecretString`** has no
   `PartialEq` by design, and a formoxus field's `Value` must be
   `Clone + Debug + PartialEq`.
2. **A type without `Facet` cannot sit in a model at all.**
   `#[derive(Facet)]` fails on the field before formoxus is involved.
   formoxus cannot add the impl, because the orphan rule forbids
   implementing a foreign trait for a foreign type. Only facet or the
   type's own crate can provide it.
3. **facet 0.46.5 implements** `url::Url`, `uuid::Uuid`, `jiff`'s,
   `chrono`'s and `time`'s dates and times, `rust_decimal::Decimal`,
   `IpAddr` and `std::time::Duration`, each behind a facet feature. They are
   for later, not this plan.
4. **`#[facet(invariants = f)]`** is a container attribute in 0.46.5. facet
   calls it whenever it builds a value (`Partial::build`), and it walks
   nested values too (`facet-reflect`'s `validate_invariants_recursive`).
   So an `Email` with that attribute cannot be built invalid by facet-json
   or any other facet consumer, not just by formoxus.
5. **formoxus already has both widgets**: `email` (`EmailInput`) and
   `password` (`PasswordInput`). Trimming is decided per field, by
   `Field::trims(password)`.

## The design (draft)

```rust
// a models crate: depends on cet, not on formoxus
#[derive(Facet, Clone, Debug, PartialEq)]
struct Login {
    email: cet::Email,
    password: cet::Password,
}

// a form: nothing else to write
form! { Login { buttons: { log_in: { type: submit } } } }
```

1. **`cet::Email`** wraps a `String` in a private field, so the only way
   to make one is through its check: `Email::new(&str) ->
   Result<Email, EmailError>`, plus `FromStr`, `Display`, `as_str` and
   `into_string`. It derives `Facet` with `transparent` (so facet-json
   writes a plain string) and `invariants` (so facet-json cannot build a
   bad one), and also `Clone`, `Debug`, `PartialEq`, `Eq`, `PartialOrd`,
   `Ord` and `Hash`, so a set of emails works.
2. **`cet::Password`** wraps a `String` in a private field. Its `Debug`
   prints `Password("***")`. It has no `Display`, so it can't end up in a
   `format!` by accident. It is read with `expose()`, so every place that
   reads the text stands out in a review. It derives `Facet` with
   `transparent`, and also `Clone` and `PartialEq` (which formoxus needs),
   but not `Ord` or `Hash`.
3. **formoxus always depends on `cet`, and both are built-in types**: in
   every `types!` list, and, like `String`, never replaceable (decision
   AF). There is no feature to turn on or off.
   Their fields are `formoxus::fields::EmailField` and `PasswordField`:
   1. `EmailField` uses the `email` widget, trims, and checks the text
      with `Email::new`.
   2. `PasswordField` uses the `password` widget, never trims, and is never
      refilled: `format` writes `""`, so neither `form_for` nor a server's
      `WireForm::from_model` ever puts a password into the page.

## Decisions

A. **DECIDED (Todd, 2026-11-29): every `cet` type that can be a field's
   type is a formoxus built-in, with its field and widget, and with no
   feature gate.** formoxus depends on `cet` whatever features are on, so
   a dev who writes `email: cet::Email` in a struct formoxus turns into a
   form gets an email field and nothing more to write. That is a standing
   rule: a type added to `cet` later gets its field in formoxus in the same
   change. Like `String`, a built-in cannot be replaced by any list (AF). A
   dev who wants an email read differently declares a type of their own
   (`struct LooseEmail(String);`), or names a `field:` for one path.

B. **DECIDED with A: there is no `cet` feature**, on formoxus or on
   `formoxus-macros`. `cet` depends only on facet, which formoxus already
   depends on, and `htmlmail`, so it costs two tiny crates.

C. **DECIDED (Todd): the code `form!` and `types!` write names the types
   through formoxus.** That code expands in the dev's crate, which may not
   depend on `cet` directly: an `api` crate can use a `models` crate's
   `Email` without naming `cet` in its own `Cargo.toml`. So the macros
   write `::formoxus::__cet::Email`, from a `#[doc(hidden)] pub use cet as
   __cet;`, never `::cet::Email`. This is the same lesson as
   `facet_reexport_needs_direct_dep.md`. It is hidden, so the "no new
   re-exports" rule is not broken. A public `formoxus::cet` would be a
   publish-time decision.

D. **DECIDED (Todd): what counts as an email is WHATWG's "valid email
   address" rule, through the `htmlmail` crate (below).** It is the rule the browser's `type=email` checks, so the
   browser and the server can never disagree about a value. That means:
   1. `a@b` is accepted, with no dot in the domain, as the browser accepts
      it.
   2. Quoted local parts and IP-literal domains are refused. RFC 5322
      allows them, but the browser refuses them too.
   3. There is no length limit, because WHATWG has none.
   4. The text is kept as typed, after trimming. There is no lowercasing,
      so `Ada@x.org` and `ada@x.org` are different `Email`s. Normalizing is
      the app's business, since whether a mailbox's local part is
      case-sensitive depends on the mail server.

   No regex crate is involved.

   **Where it comes from** (read 2026-11-29, "Last Updated 27 November
   2026"): the HTML Living Standard, section 4.10.5.1.5, "Email state
   (`type=email`)", at
   <https://html.spec.whatwg.org/multipage/input.html#valid-e-mail-address>.
   It defines a valid email address by an ABNF, `email = 1*( atext / "." )
   "@" label *( "." label )`, where `atext` is RFC 5322's, a label is
   RFC 1034's letters, digits and inner hyphens, at most 63 characters. It
   also gives the regex browsers use:
   `^[a-zA-Z0-9.!#$%&'*+/=?^_`{|}~-]+@[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?(?:\.[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?)*$`.
   The spec calls it "a willful violation of RFC 5322", which it finds "too
   strict (before the "@" character), too vague (after the "@" character),
   and too lax (allowing comments, whitespace characters, and quoted
   strings in manners unfamiliar to most users)". Two more facts from the
   same section:
   1. The browser strips newlines and leading and trailing whitespace
      before checking, which matches `EmailField` trimming.
   2. The regex is ASCII-only. A browser should show a punycode domain
      (`xn--…`) as Unicode and send it as punycode, so a Unicode domain the
      user types arrives as ASCII and passes. A non-ASCII local part is
      refused.

   **In Rust: hand-written, or `email_address`?** Todd asked 2026-11-29.
   `email_address` (read at 0.2.9) has no required dependencies (serde is
   optional), so it would keep `cet` small. But it implements a different
   rule, RFC 5322's, and disagrees with the browser both ways:
   1. **It accepts what the browser refuses:** quoted local parts
      (`"a b"@x.org`, which no option turns off), non-ASCII local parts
      (`jörg@x.de`, since it tests `char::is_alphanumeric`), domain
      literals (`a@[1.2.3.4]`, which can be turned off) and display text
      (`Ada <a@x.org>`, which can be turned off). With browser validation
      off, formoxus would store addresses the browser would have blocked.
   2. **It refuses what the browser accepts:** a local part over 64
      characters or a domain over 254. These are real SMTP limits, so they
      are worth having, but the browser does not apply them.

   **What mail servers use** is RFC 5321 (SMTP), not RFC 5322, which is the
   format of a message's headers (`From:` and the rest) and so allows
   comments, folded whitespace and obsolete forms no server accepts on the
   envelope. RFC 5321 limits a local part to 64 octets and a path to 256,
   which leaves 254 for the address. RFC 6531 (SMTPUTF8) later allowed
   UTF-8 local parts, which few systems accept. The "too strict" in
   WHATWG's complaint is about dots: RFC 5322's `dot-atom` forbids a
   leading, trailing or doubled dot, which some real addresses had, so
   WHATWG allows any dots (`1*( atext / "." )`).

   **Keep `<input type="email">`.** formoxus runs the field's own check in
   the browser (in wasm) as well as on the server, so the client and the
   server already agree, whatever rule `Email::new` uses. The browser's
   own check is a third opinion, and it matters in one direction only: a
   rule LOOSER than the browser's would accept an address the browser
   blocks (with its own message, not ours) while browser validation is on.
   A rule that is the browser's or STRICTER is safe: whatever the browser
   lets through, formoxus checks again. The input type is still worth
   having for the email keyboard on a phone, and because the browser
   converts a Unicode domain to punycode for us.

   **DECIDED (Todd, 2026-11-29): `Email::new` calls `htmlmail::is_valid`.**
   `htmlmail` 0.1.1 (read in full 2026-11-29: 104 lines, `no_std`,
   `forbid(unsafe_code)`, MIT or Apache-2.0,
   <https://codeberg.org/aumetra/htmlmail>) is one function, `is_valid(&str)
   -> bool`. It implements exactly WHATWG's rule plus SMTP's limits: a
   local part of at most 64 octets, labels of at most 63, and at most 320
   in all. That is the browser's rule or stricter, so it never meets the
   case above: a too-long address passes the browser's check and is refused
   by formoxus's in the browser, before anything is sent. It runs property
   tests against WHATWG's own regex and was fuzzed for 1.67 billion inputs.
   Its one dependency is `winnow` 1.0 (`parser` feature, no required
   dependencies), which formoxus's lock already holds.

   Accepted risks: it has 184 downloads and one author. At 104 lines it can
   be read whole, and copied into `cet` under its licence if it is ever
   abandoned. It returns only a `bool`, so `EmailError` cannot say what is
   wrong; one message covers every refusal. Rejected: `validator` and
   `garde` (whole validation frameworks pulling in `regex`, `idna`, `url`
   or `serde_json`), `fast_chemail` (last released 2019, and refuses some
   addresses WHATWG allows), and hand-writing it (Todd prefers depending on
   a crate).

E. **DECIDED (Todd): `Email`'s API as in the design:** `new`, `FromStr`,
   `Display`, `as_str` and `into_string`, plus `domain()` and `local()`
   since they are free once the text is known to be valid. `EmailError` is
   a unit struct with a `Display` that reads as a message for the user.

F. **DECIDED (Todd): `Password`'s API as recommended below.** apcsp's own, read 2026-11-29
   (`crates/models/src/users/password.rs`), for comparison:
   1. `#[derive(Debug)] pub struct Password(String)`. The derived `Debug`
      prints the password itself.
   2. The text can be read two ways: `as_str()`, and `Deref<Target =
      String>`, so `pw.len()` or `&*pw` reads it with nothing in the code
      saying so.
   3. It is made by `unvalidated(String)`, by `new_random()`, or by
      `TryFrom<&str>`, which refuses a password zxcvbn scores below 3
      (skipped under `e2e-testing`). All three are server-only.

   The strength check stays in apcsp: zxcvbn is a large dependency, and
   what counts as strong is the app's call. With `cet::Password` it becomes
   a `validator:` (or `check_on_server`) on that path, and apcsp's
   `new_random` and `unvalidated` become plain functions over
   `Password::new`.

   Recommended:
   1. `Password::new(String)`, which is infallible: there is no rule for
      what a password must look like.
   2. `expose(&self) -> &str`, and no `as_str`, because the longer name
      makes every read stand out.
   3. The redacted `Debug` described above, and no `Display`.
   4. `PartialEq` is plain string equality, there for formoxus's
      change detection. It is not a constant-time comparison, and the docs
      say to compare hashes, never `Password`s, when checking a login.

   No zeroize: that would be a second dependency, and the text has
   already passed through the browser and the wire as a plain `String`.
   No `Deref`, unlike apcsp's, for the same reason as `expose`.

G. **DECIDED (Todd): a password is never refilled.** `PasswordField::format`
   writes `""`. This is the one field that breaks the rule that `parse`
   and `format` round-trip, on purpose and documented. Two consequences,
   both what Django's `PasswordInput` does too:
   1. Editing a saved model with a required `Password` means typing it
      again. A model where blank means "keep the old one" uses
      `Option<Password>`.
   2. A rejected login comes back with the password box empty.

H. **DECIDED (Todd): the messages:** `EmailField` refuses with "Enter an email address, like
   name@example.com." A dev who wants other wording declares their own
   type, as for any built-in.

I. **DECIDED (Todd): Claude creates the crate, Todd writes the two types,
   and then the two talk about the attributes** (box 10's constraints,
   decision J) before the rest. Who writes the formoxus side (boxes 4 and
   5) is settled then.

J. **Box 10 moves into `cet` (a note, not a decision to make now;
   where each constraint lives is now decided in K to Q).** The
   neutral constraints probed as `facetous` (`facetous_probe.md`) would be
   written `#[facet(cet::min = 3)]`, and would get their own plan later.
   Nothing in this plan builds them, but nothing here should make them
   harder either: keep `cet`'s root free for both.

## Model constraints: which live on the model (from `CUSTOM_FIELDS_PLAN.md` box 10)

Decided by Todd 2026-12-04, after Claude read every `#[surreal_table(…)]`
attribute apcsp's models use and every per-field key `form!` takes. This
section records WHERE each constraint lives. Building them is a later plan:
nothing in boxes 1 to 7 builds them, but `cet`'s root stays free for them
(decision J). Each is written `#[facet(cet::…)]`, the grammar
`CUSTOM_FIELDS_PLAN.md` 10.1 probed (there under the name `facetous`).
Its decisions R (the crate), S (a model and `form!` setting the same
constraint is a compile error) and T (no `facet-validate`) still hold.

K. **DECIDED: the test.** A constraint goes on the model when it is true of
   the value wherever the value lives, AND a dev or more than one kind of
   consumer (the form, storage, deserialization) acts on it. Anything only
   one layer reads, or that says how one layer stores or shows the value,
   goes in that layer's macro: `form!` or `table!`.

L. **DECIDED: on the model**, as `cet` constraints:
   1. `min` and `max` on a number. The form emits them and checks them;
      storage asserts them. apcsp's two `number: u32` fields with
      `assertion = "$value >= 1"` become `cet::min = 1`.
   2. `min_length` and `max_length` on text.
   3. `pattern` on text, matching the WHOLE value, as HTML's does.
   4. `min_items` and `max_items` on a list or set. Today these are
      `form!` keys; they move.
   5. `check = fn(&T) -> Result<(), String>`, for a rule the others cannot
      say. The form runs it on the server; storage runs it in Rust before a
      write.
   6. `unique`, and `unique_together(a, b)` on the struct (decision M).
   7. `readonly` (decision N).
   8. `computed` (decision O).

   `form!` keeps its own `min`, `max`, `min_length`, `max_length` and
   `pattern` keys, for a form that wants a constraint the model does not
   state. Setting one the model already states is a compile error
   (decision S).

M. **DECIDED (Todd): `unique` is on the model**, because it tells a dev
   that the field finds exactly one record. `unique_together` is on the
   model for the same reason: `(name, parent)` finds one record too. It is
   a struct-level attribute; the probe read a struct-level flag, but not
   one with a list of fields, so that is untested. A form cannot check
   uniqueness alone. The store's refusal comes back as an error on the
   field, or on the form for `unique_together`.

N. **DECIDED (Todd): `readonly` is on the model**, with SurrealDB's
   meaning: set when the record is created, never changed after. So a form
   built by `empty_form` shows it as an ordinary field, and one built by
   `form_for` from an existing record shows it disabled or leaves it out;
   which of those is the form's choice. (Todd first meant something
   simpler, and chose this once it was spelled out.)

O. **DECIDED (Todd): `computed` is on the model.** It means storage sets
   the value and a user never does.
   1. `table!` must give the expression; a `computed` field without one is
      a compile error. `computed` with `readonly` is SurrealDB's `VALUE …
      READONLY`, set once at creation (`created_at`); `computed` alone is
      `VALUE …`, set on every write (`last_modified`). apcsp's
      `primary_for` is `computed` with `unique`.
   2. `form!` refuses a `computed` field named in it, at compile time, so
      a dev cannot put one in a form by mistake.
   3. A form still builds the whole model on submit, so it fills a
      `computed` field with its type's `Default`, and storage replaces it.
      A `computed` field whose type has no `Default` is a compile error.
      Chosen over making every `computed` field an `Option`, which would
      make every reader unwrap a value that is always there once stored.
      Todd's note: since `table!` converts through facet, it may simply
      leave `computed` fields out of what it sends to storage, which has
      the same effect as overwriting them.

P. **DECIDED: already said by the type, so no attribute.**
   1. Required: a field that is not an `Option`.
   2. An integer's range: apcsp's `order: u8` with `assertion = "$value >=
      0 AND $value <= 255"` repeats what `u8` says. `table!` derives the
      assertion from the type.
   3. An email address: apcsp's `email` with `assertion =
      "string::is_email($value)"` becomes `cet::Email`, and `table!` knows
      the type.
   4. A reference: `Ref<T>` says it, so there is no bare `reference` flag.
   5. **Empty text is `None` (Todd).** Good database practice does not
      tell NULL apart from an empty string, so a text field that can be
      empty is an `Option`, and a non-`Option` `String` means non-empty.
      formoxus already works this way: its stores treat an empty value as
      absence, an empty optional field builds `None`, and an empty required
      one reports "This field is required." **`table!` enforces it**
      (Todd), so that seed data, an import or a script cannot store `""`
      either: `ASSERT $value != ""` on a non-optional text field, and
      `ASSERT $value = NONE OR $value != ""` on an optional one.

Q. **DECIDED: in `table!` and `form!`, never on the model.**
   1. **`table!`, per field:** the stored type (`type = "int"`, `type =
      "object", flexible`), `default` and `computed`'s expressions (SurQL),
      `index` (only for speed), `rename` (the `in`/`out` columns), and
      `on_delete`. `on_delete` is allowed only on a `Ref<T>` field (Todd),
      checked at compile time.
   2. **`table!`, per table:** `table_name`, `schema_mode`, `write_mode`,
      `type(relation(enforced))`, and a composite `index`.
      `create_serde` goes away once conversion goes through facet.
   3. **`form!`:** `widget`, `label`, `help_text`, `choices`, `adder`,
      `item`, `feedback`, `sort_by`, `set`, `field`, `newtype`, `no_trim`,
      `omit_value`, `placeholder`, `autocomplete`, classes and the other
      presentation attributes, `validator:` (its messages are a form's),
      `accept` and `max_size` on a file, and `required: true` on a bool
      (the "I agree" box, which is about a form, not stored data).

## Traps

1. **The built-in list has two copies**: `types!`' `built_ins()` in
   `formoxus-macros/src/types.rs` and `is_built_in` in
   `formoxus/src/type_registry.rs`. Both gain the two types. The inline
   test that the two copies agree catches a type added to one alone.
   `formoxus-macros` does not depend on `cet`: it only writes the path.
2. **A built-in has only ever been a scalar until now.** `Email` and
   `Password` are tuple structs, which the walk refuses unless listed
   (decision AP). The lookup that finds a built-in has to run before that
   refusal, and a test pins it.
3. **`transparent` is ignored by formoxus (decision W)**, which reads
   `Email` through its built-in entry. `transparent` is there for other
   facet consumers only.
4. **`PasswordField::trims` returns `false` whatever the widget.** The
   current no-trim rule keys on the password widget's name
   (`FieldNode::is_password`), and a `Password` path given another widget
   (`widget: text`) must still not trim.
5. **A `field:` on a path still beats a built-in (decision H)**, so a dev
   can read one `Email` path differently. That stays safe: `Email`'s field
   is private, so any field whose `Value` is `Email` still has to go
   through `Email::new`.
6. **`Option<Email>` and an `Email` item in a list or set** go through the
   ordinary peeling and item paths. The tests cover each of them, since
   built-ins have only been scalars until now.

## Boxes

- [x] **1.** (Todd) Decide C to I. A and B are decided. All decided
      2026-11-29.

- [x] **2.** (Claude) Tests first, on a branch `cet`, with no
      implementation. A table of addresses the browser accepts and refuses,
      checked against `Email::new`, taken from the WHATWG rule. `Password`'s
      `Debug`. formoxus suite tests: an `Email` renders `type="email"`,
      refuses `nope` with the message, trims, and works as an `Option`, a
      list item and a set item. A `Password` renders `type="password"`, is
      never trimmed (even under `widget: text`), and is never refilled by
      `form_for` or `from_model`. A golden for a `types!` entry trying to
      replace `cet::Email`.

      **Done 2026-12-04, with boxes 4 and 5** (not first: `cet`'s own tests
      came with 3b). `formoxus/tests/suite/cet_types.rs`, 20 tests, as
      listed above, plus: an empty address is "required", not invalid; a
      bad list item gets the message; a set of `Email`s named in `form!`
      needs no `sort_by`; and a dev's own type named `Email` is listed as
      any other. Two goldens: `types_cet_built_in_entry` (a list giving
      `cet::Email` a field) and `form_cet_email_wrong_widget` (`checkbox`
      on an `Email`, refused at compile time). Mutation-checked: a trimming
      `Password`, a refilled `Password`, an untrimmed `Email`, an `Email`
      parse that ignores its input, no set order and no `is_cet_text` each
      fail.

- [x] **3a.** (Claude) The empty crate. Done 2026-11-29: `cet/`, a
      workspace member and default member, versioned and published with the
      rest, depending only on `facet` and with crate docs. The workspace's
      `facet` entry lost its `reflect` feature, which formoxus now asks for
      itself, so a models crate depending on `cet` gets only facet's
      derive. Added to `just msrv` and CLAUDE.md's layout. `just ci` green.

- [x] **3b.** (Todd) `Email`, `EmailError` and `Password` in `cet`, as
      decided in D to G. `htmlmail` is already in `cet/Cargo.toml`.

      **Progress 2026-11-29:** Todd wrote `Email` and `EmailError`
      (`cet/src/email.rs`). Claude wrote its tests, `cet/tests/email.rs`:
      16 of them, all green. They cover the accept and refuse tables, the
      length limits, `local` and `domain`, case kept as typed, a set of
      emails, the message, and facet itself refusing a bad `Email` nested
      in a model. Mutation-checked: splitting at the wrong character,
      dropping `invariants` and trimming in `new` each fail exactly one
      test. `cet` gained a test-only `facet` with `reflect`.

      **Done 2026-12-04:** Todd wrote `Password` (`new`, `expose`, the
      redacted `Debug`, `Facet` + `transparent`, `Clone`, `PartialEq`).
      Claude wrote the docs on every item in both files (with a doctest
      on each type) and `cet/tests/password.rs`: 10 tests on the text kept
      exactly, `Debug` hiding it (in a model's derived `Debug` too),
      equality, facet building one in a model, and `transparent`.
      Mutation-checked: a `Debug` that prints the text, a trimming `new`,
      no `transparent` and a wrong `expose` each fail. What `Password`
      lacks (`Display`, `Deref`, `Ord`, `Hash`) is a compile error, so it
      has no run-time test. Box 2's formoxus suite tests wait for box 5.

- [x] **3c.** (Todd and Claude) Talk about the attributes (decision J)
      before going on. Done 2026-12-04: decisions K to Q.

- [x] **4.** (Claude) The macros: both types in `built_ins()`, written
      through the `__cet` re-export.

      **Done 2026-12-04 by Claude.** `built_ins()` writes
      `::formoxus::__cet::{Email, Password}` with `EmailField` and
      `PasswordField`. `built_in_named` counts a `cet` type only when
      written with `cet` in front (`cet::Email`, `formoxus::__cet::Email`):
      a bare `Email` may be the dev's own, and if it is `cet`'s after all,
      the second `FieldFor<Email>` impl is rustc's conflicting-impls error.
      The AF message names it `cet::Email`. `form!`'s set-order message
      now lists `cet::Email`s.

- [x] **5.** (Todd, per I) formoxus: `cet` as a plain dependency, the
      `__cet` re-export, `EmailField` and `PasswordField` in `fields`, and
      `is_built_in`.

      **Done 2026-12-04 by Claude, at Todd's request.** `cet` is a
      workspace dependency of formoxus; `#[doc(hidden)] pub use cet as
      __cet;` in `lib.rs`. `fields::EmailField` (`email` widget, always
      trims, `Email::new`'s message, `min_length`/`max_length`/`pattern`
      as a `StringField`, which it builds to check them) and
      `fields::PasswordField` (`password` widget, never trims, `format`
      writes `""`, the same three settings). `is_built_in` and its pinning
      test hold both. Two things the plan did not name: `field_kind::kind`
      calls both `Text` (`is_cet_text`, by `decl_id`), so `form!` checks a
      widget or setting on one at compile time as on a `String`; and a set
      of `Email`s sorts by `Email`'s `Ord` with no `sort_by`, at run time
      (`SetOrder::default_for`) and at compile time (`has_default_order`).
      A set of `Password`s still needs one; `Password` has no `Ord`.
      Five goldens gained the two new impls in rustc's lists, and four set
      goldens the new message. `just ci` green: 1839 tests.

- [x] **6.** (Claude) A test form and e2e pair (`/t/login`: a bad address
      blocked by the browser and, with browser validation off, refused by
      the server; the password box empty after a rejected submit), a
      gallery example, the README, CLAUDE.md's workspace layout, and
      memory (`facetous` renamed to `cet`).

      **Done 2026-12-04 by Claude.** `/t/login` and `/t/login-novalidate`
      (`examples/src/test_forms.rs`, `mod login`, a server function that
      answers with `WireForm::from_model`) and `e2e/tests/login.rs`, three
      tests: the browser blocks `nope`; with its check off, formoxus shows
      `EmailError`'s message; and a login reaches the server with the
      password's spaces (8 characters, not 6), `#submitted` shows
      `Password("***")`, and the reply empties the password box while the
      address stays. Mutation-checked: a `PasswordField` that writes the
      password back fails the last. Full e2e 97/97.

      Two places this differs from the box's words. (a) "Refused by the
      server" with browser validation off: formoxus's own client-side check
      refuses first, through the same `EmailField`, so the request is never
      sent; the server's refusal is the suite's
      `the_server_refuses_a_bad_address_too`. (b) "The password box empty
      after a REJECTED submit" is not what happens, and was never what G
      meant in a page that keeps its own state: a rejection replies
      `WireForm::from_errors`, which carries no values, so `absorb` leaves
      the box as typed. Nothing is written INTO the page either way, which
      is G's point. An ACCEPTED reply from `from_model` sends the
      password's path as `""` (pinned in the suite), and that empties it.

      Gallery: "An email address and passwords" (`examples/src/examples/
      account.rs`), a saved account opened with `form_for`: the address
      comes back, both passwords stay blank. README: "Email addresses and
      passwords", before "Types of your own". CLAUDE.md's layout already
      named `cet` (3a). Memory: `facetous_probe.md` became
      `cet_constraints_probe.md`, its text saying `cet`.

- [x] **7.** (Todd) Merge. Done 2026-12-04 by Claude at Todd's request:
      `cet` fast-forwarded into `main` at `f96d024`, not pushed. The model
      constraints (K to Q) continue in `formoxus/MODEL_CONSTRAINTS_PLAN.md`.
