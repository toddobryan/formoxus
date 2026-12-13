# formoxus

Reflection-based forms for [Dioxus](https://dioxuslabs.com), built at runtime
from a model's [`facet`](https://facet.rs) shape instead of from a hand-written
form struct.

Your model derives `Facet` and nothing else. `form!` declares the form over its
shape — labels, widgets, validators, buttons — and `use_form` makes it live.
There is no parallel "form" type to keep in sync with the model, and no
`FromStr`/`Display` bounds to satisfy: values convert through facet's own
vtables.

> **Status: pre-release.** Not yet published to crates.io, and the API is
> still moving — see [What isn't done](#what-isnt-done) before adopting it.

## Example

```rust
use dioxus::prelude::*;
use facet::Facet;
use formoxus::prelude::*;

#[derive(Facet, Clone, Debug, PartialEq)]
struct Signup {
    email: String,
    password: String,
}

fn signup_spec() -> FormSpec<Signup> {
    form! {
        Signup {
            title: "Create an account",
            email => { widget: email },
            password => { widget: password },
            buttons: {
                create: { type: submit, text: "Sign up" },
            }
        }
    }
}

#[component]
fn SignupForm() -> Element {
    let form = use_form(|| empty_form(signup_spec()));

    form.render(using_fns! {
        // Arity picks the contract: `|model|` runs only once validation passes.
        create: |model| async move {
            let _ = model;
        },
    })
}
```

Every field path named in `form!` is checked against the model's real shape at
compile time, so `emial` is a compile error rather than a runtime
`no_such_path`.

## Checked as you go

A field is checked as the user goes, by the same rules a submit uses:

- not while they first type into it, but when they leave it;
- then on every keystroke while it shows an error, so the error goes the
  moment it is fixed;
- at once when a select, checkbox or radio changes.

Tabbing through a form without typing says nothing, and a server's verdict
("that name is taken") stays until the user changes the field. A field checked
and found clean renders `aria-invalid="false"`; one never checked renders no
`aria-invalid` at all.

To check only on submit, write `live_validation: off` in one form's `form!`,
or turn it off for the whole app with
`provide_defaults(Formoxus::new().with_live_validation(false))`.

## Crossing the wire

This is the part that's usually painful, so it's worth showing directly.

A form does **not** cross a server-function boundary — `FormState` holds
`Box<dyn Node>` and isn't serializable. What crosses is a `WireForm`: the
form's values and its errors as plain data. The server rebuilds the form from
the *same* `FormSpec` and validates it there, so cross-field rules live in one
place instead of being duplicated on both sides.

Client side, send the form and take the reply back into it:

```rust,ignore
let reply = change_password(form.to_wire()).await?; // `?`: a transport failure
let ok = reply.is_clean();
// The server's errors back onto their fields, plus any value it normalized.
// `Err` names a path this form doesn't have: the two sides' specs disagree.
form.absorb(reply)?;
if ok { /* success */ }
```

Server side, `Submission` packages the rebuild-and-validate boilerplate:

```rust,ignore
#[server]
async fn change_password(
    form: WireForm<ChangePassword>,
) -> ServerFnResult<WireForm<ChangePassword>> {
    // Runs the spec's own validators, including cross-field ones.
    let submission = match Submission::accept(change_password_spec(), form.values()) {
        Ok(s) => s,
        Err(errors) => return Ok(errors.into()),
    };

    if !current_password_matches(submission.model()).await {
        // `reject_field` CONSUMES the submission, so "don't validate again
        // after pushing a server error" is a compile error, not a comment.
        return Ok(submission.reject_field(
            &path!(ChangePassword.current),
            "That isn't your password",
        ));
    }

    apply(submission.into_model()).await;
    Ok(WireForm::empty())
}
```

`is_clean()` rather than `errors().fields.is_empty()`, because a cross-field
failure has no path: it lands in `errors().form`, and would otherwise read as
success.

## Email addresses and passwords

A model that says `email: String` can't say it holds an address, so formoxus
reads two types from
[`cet`](https://github.com/toddobryan/formoxus/tree/main/cet), a small crate
that depends only on facet, which a models crate can depend on without
pulling in a form library:

```rust,ignore
#[derive(Facet, Clone, Debug, PartialEq)]
struct Login {
    email: cet::Email,
    password: cet::Password,
}

let spec = form! { Login { buttons: { log_in: { type: submit } } } };
```

Both are built in, so nothing is listed:

- **`Email`** renders `type="email"`, is trimmed, and is checked by the rule
  the browser uses, so a bad address is refused with "Enter an email address,
  like name@example.com." on both sides. Its `String` is private, so an
  `Email` that exists is valid, even one facet-json built.
- **`Password`** renders `type="password"`, is never trimmed, and is never
  written back into a page: neither `form_for` nor `WireForm::from_model`
  fills its box. Editing a saved model means typing it again, so a model
  where blank keeps the old one holds an `Option<Password>`. It prints as
  `Password("***")` and is read with `expose()`.

Both take a `String`'s `min_length`, `max_length` and `pattern`.

## Types of your own

Nothing in `struct TimeLimit(u32)` says the user types `1h15m`, and the model
stays plain, so the app says it once, in a list:

```rust,ignore
formoxus::types! {
    pub struct AppTypes;
    TimeLimit => field TimeLimitField,           // your own `Field`: parse, format, kind
    Markdown => newtype String, widget textarea, // read as the `String` it holds
}

// in each module whose forms meet them
use crate::types::AppTypes as FormoxusTypes;
```

Every `form!` in that module then reads a `TimeLimit` through
`TimeLimitField`, wherever it sits: a field, an `Option`, a list or set item,
a variant's field. `form!` checks each widget against the field's kind at
compile time, and the spec carries the list, so the server rebuilding a
submitted form reads it too, with nothing installed. A library declares its
own `pub` list, and an app `include`s it and may `replace` an entry. One path
can still name its own field, `limit => { field: MinutesOnly }`, which wins
over the list. The full guide is the `type_registry` module's docs.

## What isn't done

Being explicit, since this is pre-release:

- **Not every `(value kind, widget)` pair renders**, and `form!` refuses
  the ones that don't at compile time, pointing at the widget's name:
  `checkbox` goes only on a `bool`, `textarea` only on a string, no
  `<input type=…>` on a `bool`, `select` and `radio_group` on anything but a
  `bool` only with `choices:`, and neither `checkbox` nor `radio_group` on an
  `Option`. `range` goes only on a number, never on an `Option` (a slider
  cannot be unset), and needs `min:` and `max:`, plus `step:` on a float; an
  empty one starts where the browser draws it, halfway between them, and
  `omit_value` drops the number shown beside it. `checkbox_multiple` and
  `select_multiple` go only on a set (a `BTreeSet`, a `HashSet`, or a `Vec`
  written with `set`), render the whole set, and need `choices:` on the set's
  own line unless its items are an enum without data, whose variants are the
  choices; beside one, `adder:`, `item:` and `feedback:` are refused. A
  widget for a single value on a set is refused too, and says to write `tags[]`
  to give every item one. `file` goes only on a `FileUpload`, and a
  `FileUpload` takes no other widget. A `FormSpec` built by hand, without
  `form!`, gets the same refusals when the form is built: a widget that cannot
  render its field's type or an `Option`, and an attribute that does not
  apply.
- **An error that appears as a field loses focus moves what is below it.**
  Clicking a button just below a field with a bad value blurs the field on
  the press, and its error renders before the release, so the button can move
  out from under the click, which then has to be repeated
  ([#24](https://github.com/toddobryan/formoxus/issues/24)).
- Error rendering is not yet configurable; `FieldErrors` is the component to
  swap when it becomes so.

A widget of your own is the escape hatch in the meantime: any type
implementing `formoxus::widgets::Widget` (its name, parts and the attributes it
passes through) and `formoxus::widgets::LeafWidget` (what it renders), named by
its path after `widget:`. One that renders a whole set implements
`formoxus::widgets::SetWidget` instead, and goes after `widget:` on the set the
same way; `form!` sends each kind to the field it fits, and refuses the other.
Props go in its braces and the rest come from `Default`, so
`widget: ui::Markdown { rows: 8 }` sets one field. The type and the impl are
both in your crate, so there is no orphan-rule problem, and `form!` checks
each attribute on the field against the widget's `EXTENDS`.

## Minimum supported Rust version

**1.100**, inherited from `cet` (whose floor comes from `smallvec`
2.0.0-rc.1, which `facet-reflect` pulls in). It equals the toolchain this
repo is pinned to, so every CI build checks it. It is not currently treated
as a semver-stable guarantee.

## License

Dual-licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in this work by you, as defined in the Apache-2.0 license, shall
be dual licensed as above, without any additional terms or conditions.
