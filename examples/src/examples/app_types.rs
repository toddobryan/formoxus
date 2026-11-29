//! Types of the app's own: a `TimeLimit` typed as `1h15m` and a `Markdown`
//! shown in a textarea, read through the app's list in `crate::types`. The
//! model says nothing about either, and neither does this form, past the one
//! `use` that names the list.

use crate::types::{Markdown, TimeLimit};
use dioxus::prelude::*;
use facet::Facet;
use formoxus::prelude::*;

// Shadows the prelude's `FormoxusTypes`, which holds only the built-in types,
// so every `form!` in this module reads the app's list.
use crate::types::AppTypes as FormoxusTypes;

#[derive(Facet, Clone, Debug, PartialEq)]
struct Quiz {
    title: String,
    instructions: Markdown,
    time_limit: TimeLimit,
    /// For a student with extra time; blank is none.
    extended_limit: Option<TimeLimit>,
    sections: Vec<Section>,
}

#[derive(Facet, Clone, Debug, PartialEq)]
struct Section {
    name: String,
    limit: TimeLimit,
}

fn quiz_spec() -> FormSpec<Quiz> {
    form! {
        Quiz {
            title: "A quiz",
            buttons: { save: { type: submit } }
        }
    }
}

/// A saved quiz, opened for editing: each time shows as the field writes it.
#[component]
pub fn TimedQuiz() -> Element {
    let mut submitted = use_signal(|| None::<String>);
    let form = use_form(|| {
        form_for(
            &Quiz {
                title: "Unit 3".to_string(),
                instructions: Markdown("Answer **every** question.".to_string()),
                time_limit: TimeLimit(4500),
                extended_limit: None,
                sections: vec![
                    Section {
                        name: "Multiple choice".to_string(),
                        limit: TimeLimit(2700),
                    },
                    Section {
                        name: "Free response".to_string(),
                        limit: TimeLimit(1800),
                    },
                ],
            },
            quiz_spec(),
        )
    });
    rsx! {
        {form.render(using_fns! {
            save: move |model: Quiz| async move {
                submitted.set(Some(format!("{model:?}")));
            },
        })}
        if let Some(text) = submitted() {
            article { "Validated model: " code { "{text}" } }
        }
    }
}
