//! `cet`'s `Email` and `Password`, which every form reads as built-ins
//! (`cet`'s `CET_PLAN.md`): the model names the types, and nothing else is written.
//! Opened from a saved account, so the page shows what is refilled and what
//! never is.

use cet::{Email, Password};
use dioxus::prelude::*;
use facet::Facet;
use formoxus::prelude::*;

#[derive(Facet, Clone, Debug, PartialEq)]
struct Account {
    email: Email,
    /// Blank keeps the current one.
    new_password: Option<Password>,
    /// Asked for again on every change.
    current_password: Password,
}

fn spec() -> FormSpec<Account> {
    form! {
        Account {
            title: "Account settings",
            new_password? => { min_length: 12, help_text: "At least 12 characters. Leave blank to keep your current one." },
            buttons: { save: { type: submit } }
        }
    }
}

/// The saved account: the passwords are in the model, and still the page
/// never shows them.
fn saved() -> Account {
    Account {
        email: Email::new("ada@example.org").expect("a valid address"),
        new_password: None,
        current_password: Password::new("correct horse battery staple".to_string()),
    }
}

#[component]
pub fn AccountSettings() -> Element {
    let mut submitted = use_signal(|| None::<String>);
    let form = use_form(|| form_for(&saved(), spec()));
    rsx! {
        {form.render(using_fns! {
            // `Password`'s `Debug` is `Password("***")`, so printing the
            // model shows that a password arrived without showing it.
            save: move |model: Account| async move {
                submitted.set(Some(format!("{model:?}")));
            },
        })}
        if let Some(text) = submitted() {
            article { "Validated model: " code { "{text}" } }
        }
    }
}
