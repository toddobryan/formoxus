//! One module per example. To add one: write a component, then list it below.

use dioxus::prelude::*;

mod account;
mod app_types;
mod basics;
mod lists;
mod live;
mod select;
mod sets;
mod sliders;
mod uploads;

/// Every example, in the order they appear on the page.
///
/// A plain list rather than a router: an example is a few dozen lines and the
/// whole value is seeing several at once, so paging between them would cost
/// more than it saves. Add a route later if the page ever gets long.
#[component]
pub fn Gallery() -> Element {
    rsx! {
        Example {
            title: "A basic form",
            note: "Scalars, a widget override, and buttons — the parts that already work.",
            basics::Basics {},
        }

        Example {
            title: "Checked as you go",
            note: "Nothing shows while you first type. Leave a field and it is checked; once it shows an error, every keystroke checks it again, so the error goes the moment it is fixed. Tab through without typing and nothing is said. Submit as \"admin\": the server's answer stays until you change the name.",
            live::LiveSignup {},
        }

        Example {
            title: "An address form",
            note: "Select for state (which I hate), and some formatting",
            select::AddressForm {},
        }

        Example {
            title: "Sliders",
            note: "A range for a whole number, one for a float in half steps, and one without its number. Each starts where the browser draws an empty slider, so sending the form untouched sends what it shows.",
            sliders::Sliders {},
        }

        Example {
            title: "Files",
            note: "A required essay and an optional figure, each with its own size limit and types. A pick that is too large or of the wrong type is refused at once and never sent; the server checks every file again as it arrives, stores it, and says what it stored.",
            uploads::HandIn {},
        }

        Example {
            title: "A set the user types into",
            note: "Tags: no order of their own and no duplicates (a BTreeSet). Type one and press Add or Enter; Edit puts one back in the box, Replace swaps it. Shown as chips by one class.",
            sets::FreeTags {},
        }

        Example {
            title: "A set chosen from a list",
            note: "Meeting days: a unit enum, so the box is a select over the week. Each day once, kept in week order.",
            sets::ChosenDays {},
        }

        Example {
            title: "A set ticked from checkboxes",
            note: "The same days as checkboxes (widget: checkbox_multiple), at least one and at most three. Tick three and the rest lock; untick the last and the set says so at once.",
            sets::TickedDays {},
        }

        Example {
            title: "A set picked in a multi-select",
            note: "Cities as a select_multiple, its choices beside the widget. The set holds the codes; ctrl- or shift-click to pick several.",
            sets::PickedCities {},
        }

        Example {
            title: "A list the user types into",
            note: "Recipe steps: in the user's order, duplicates allowed (a Vec). Add a step, then move it with ↑/↓.",
            lists::FreeSteps {},
        }

        Example {
            title: "A list chosen from a list",
            note: "Trip stops: each picked from the cities, in travel order. Unlike a set, the same city can come twice. A validator on the whole list wants at least two: remove one and Save.",
            lists::ChosenStops {},
        }

        Example {
            title: "Lists inside a list",
            note: "Quiz sections: a list of enums, each kind holding a list of questions. Move a section and its questions go with it; each list has its own ↑/↓ and Add.",
            lists::NestedSections {},
        }

        Example {
            title: "An email address and passwords",
            note: "A saved account opened for editing. The model holds a cet::Email and two cet::Passwords and says nothing else; each renders its own input. The address comes back filled in, the passwords never do, though the saved account has one. Blank for the new password keeps the old one (an Option). Try a bad address, or spaces around a password, and Save.",
            account::AccountSettings {},
        }

        Example {
            title: "Types of the app's own",
            note: "A time limit held in seconds and typed as 1h15m, and Markdown in a textarea. The model only derives Facet; one list in the app says how each type reads, and every form that meets the type, in a field, an Option or a list item, reads it that way. Try 75m, or a bare 90, and Save.",
            app_types::TimedQuiz {},
        }
    }
}

/// The frame every example sits in, so they line up without each one repeating
/// the markup.
#[component]
fn Example(title: String, note: String, children: Element) -> Element {
    rsx! {
        section { class: "example",
            h2 { "{title}" }
            p { class: "note", "{note}" }
            {children}
        }
    }
}
