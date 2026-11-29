//! A `replace` that changes only the field keeps the included widget, which
//! is checked against the new field (decision AY.2): the fixture's `Grade`
//! is under `select`, which renders it only through `GradeChoice`'s choices,
//! and this field has none.
use formoxus::attrs::FieldType;
use formoxus::error::ValidationMessage;
use formoxus::field::Field;
use formoxus::widgets::{AnyWidget, TextInput};
use formoxus_fixture_lib::Grade;

#[derive(Clone, Debug, Default, PartialEq)]
struct TypedGrade;

impl Field for TypedGrade {
    type Value = Grade;
    type Context = ();
    const KIND: FieldType = FieldType::Text;

    fn parse(&self, raw: &str) -> Result<Grade, ValidationMessage> {
        Ok(Grade(raw.to_string()))
    }

    fn format(&self, value: &Grade) -> String {
        value.0.clone()
    }

    fn default_widget(&self, _optional: bool) -> AnyWidget {
        TextInput.into()
    }
}

formoxus::types! {
    struct AppTypes;
    include formoxus_fixture_lib::FixtureTypes;
    replace formoxus_fixture_lib::Grade => field TypedGrade,
}

fn main() {}
