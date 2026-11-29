//! The app's own types, and the one list that tells every form how to read
//! them.
//!
//! A model derives only `Facet`, so nothing in `struct TimeLimit(u32)` says
//! the user types `1h15m`. The list below says it, once, for every form in
//! the app: a module whose forms meet these types writes
//! `use crate::types::AppTypes as FormoxusTypes;`, and `form!` reads the list
//! from there, at compile time to check widgets and at run time to build the
//! form. The server rebuilds a submitted form from the same `form!`, so it
//! reads the same list without anything being installed.

use facet::Facet;
use formoxus::attrs::FieldType;
use formoxus::error::ValidationMessage;
use formoxus::field::Field;
use formoxus::widgets::{AnyWidget, TextInput};

formoxus::types! {
    /// Every type of this app's own that a form meets.
    pub(crate) struct AppTypes;
    TimeLimit => field TimeLimitField,
    Markdown => newtype String, widget textarea,
}

/// How long a quiz may take, in seconds, and typed as `1h15m`, `1h` or `45m`.
///
/// A plain newtype with nothing on it for formoxus: how it reads and writes
/// is [`TimeLimitField`]'s business, by its entry in [`AppTypes`].
#[derive(Facet, Clone, Debug, PartialEq)]
pub(crate) struct TimeLimit(pub(crate) u32);

/// Text written in Markdown. Read and written as the `String` it holds, and
/// shown in a textarea wherever it sits, by its entry in [`AppTypes`].
#[derive(Facet, Clone, Debug, PartialEq)]
pub(crate) struct Markdown(pub(crate) String);

/// Reads a [`TimeLimit`] as hours and minutes.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct TimeLimitField;

impl TimeLimitField {
    /// The message for text that is not a time, which the user sees as
    /// written.
    fn refusal(text: &str) -> ValidationMessage {
        ValidationMessage(format!(
            "Write the time as hours and minutes, like 1h15m, not \"{text}\"."
        ))
    }
}

impl Field for TimeLimitField {
    type Value = TimeLimit;
    type Context = ();
    // What the user types is text, whatever `TimeLimit` holds.
    const KIND: FieldType = FieldType::Text;

    /// `1h15m`, `1h` or `45m`, and `75m` reads as `1h15m`. A bare number is
    /// refused: `90` could be minutes or seconds, which is the ambiguity the
    /// format exists to avoid.
    fn parse(&self, text: &str) -> Result<TimeLimit, ValidationMessage> {
        let refuse = || Self::refusal(text);
        let (hours, rest) = match text.split_once('h') {
            Some((hours, rest)) => (Some(hours), rest),
            None => (None, text),
        };
        let minutes = match rest {
            "" => None,
            rest => Some(rest.strip_suffix('m').ok_or_else(refuse)?),
        };
        if hours.is_none() && minutes.is_none() {
            return Err(refuse());
        }
        let number = |part: Option<&str>| -> Result<u32, ValidationMessage> {
            part.map_or(Ok(0), |part| part.parse().map_err(|_| refuse()))
        };
        let (hours, minutes) = (number(hours)?, number(minutes)?);
        hours
            .checked_mul(3600)
            .and_then(|h| h.checked_add(minutes.checked_mul(60)?))
            .map(TimeLimit)
            .ok_or_else(refuse)
    }

    /// The reverse of `parse`, in the shortest form: `1h15m`, `1h`, `45m`.
    fn format(&self, limit: &TimeLimit) -> String {
        match (limit.0 / 3600, limit.0 % 3600 / 60) {
            (0, minutes) => format!("{minutes}m"),
            (hours, 0) => format!("{hours}h"),
            (hours, minutes) => format!("{hours}h{minutes}m"),
        }
    }

    fn default_widget(&self, _optional: bool) -> AnyWidget {
        TextInput.into()
    }
}
