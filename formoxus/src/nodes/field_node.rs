//! The leaf node: one [`Field`] plus the tree state every field shares.

use std::fmt::Debug;
use std::sync::Arc;

use dioxus::prelude::*;
use facet::{Facet, Partial, Peek, ReflectError, Shape};
use formoxus_spec::Attr;

use crate::bound_field::BoundField;
use crate::error::{FormAccessError, ValidationMessage};
use crate::field::Sealed;
use crate::field::{Field, FieldValue, populate};
use crate::field_attrs::FieldAttrs;
use crate::fields::{Choices, saved_choice_gone};
use crate::form::FieldSpec;
use crate::label_case::LabelCase;
use crate::nodes::{Drafts, FieldValidator, FilesByPath, Shown};
use crate::nodes::{Edit, Node, NodeContext, RawValue, SpecsByPath, ValuesByPath, default_label};
use crate::path::NodePath;
use crate::stores::ErrorsByPath;
use crate::type_registry::TypeRegistry;
use crate::widgets::widget_props::WidgetProps;
use crate::widgets::{AnyWidget, CheckboxInput, Widget};

/// Everything the walk knows about a leaf when it builds one.
///
/// What a [`NodeCtor`] is handed, and what `dispatch!` builds its default
/// leaves from, so both go through [`LeafArgs::node`]. `path` is the leaf's
/// real path (`venues.#3.capacity`), for messages; `spec` was matched on its
/// `[]` form (`venues[].capacity`).
#[derive(Debug)]
pub struct LeafArgs<'a> {
    pub name: &'a str,
    pub path: &'a NodePath,
    pub peek: Option<Peek<'a, 'static>>,
    pub optional: bool,
    /// The spec that names this leaf, if any.
    pub spec: Option<&'a FieldSpec>,
    /// The type the walk is building at this path, which the field's `Value` must be.
    pub shape: &'static Shape,
    pub(crate) errors: &'a mut ErrorsByPath,
    pub(crate) types: Option<&'static TypeRegistry>,
}

impl LeafArgs<'_> {
    /// The leaf node over `field`, with the spec's `label`, `attrs`, widget
    /// and `choices` applied.
    ///
    /// The one place a leaf is assembled, whether `dispatch!` picked the field
    /// or a spec's constructor did, so a constructor cannot forget the rest of
    /// what the spec says. `attrs` is taken whole: nothing derives one, so
    /// there is nothing for the spec's to merge with.
    pub fn node<F: Field>(self, field: F) -> FieldNode<F> {
        assert!(
            F::Value::SHAPE == self.shape,
            "mismatched types at {}, expected {}, given {}",
            self.path,
            self.shape,
            F::Value::SHAPE,
        );
        let spec = self.spec;
        let mut value = populate(&field, self.peek);
        if let FieldValue::Valid(v) = &value
            && let Some(choices) = field.choices_option(Sealed::new())
            && !choices.has_key(&field.format(v))
        {
            value = FieldValue::Empty;
            self.errors
                .insert(self.path.clone(), vec![saved_choice_gone()]);
        }

        let (widget, from) = spec
            .and_then(|s| s.widget.clone())
            .map(|w| (w, WidgetFrom::Path))
            .or_else(|| {
                TypeRegistry::widget_in(self.types, self.shape)
                    .map(|w| (w.clone(), WidgetFrom::Registry))
            })
            .unwrap_or_else(|| (field.default_widget(self.optional), WidgetFrom::Default));

        let mut node = FieldNode {
            name: self.name.to_string(),
            label: spec.and_then(|s| s.label.clone()),
            help_text: spec.and_then(|s| s.help_text.clone()),
            validator: spec.and_then(|s| s.validator.clone()),
            optional: self.optional,
            attrs: spec.map(|s| s.attrs.clone()).unwrap_or_default(),
            widget: widget.clone(),
            value,
            field,
        };
        // `form!`'s `renders`, `optional_is_okay` and `applies`, at build time, so a hand-built
        // spec gets the refusal `form!` gives at compile time, for every leaf,
        // built-in or listed. Through `form!` they fire only for a list's
        // widget the compiler could not see at the path: a path the `form!`
        // leaves out, or an installed widget meeting a library's form (AB.9).
        // Each message says where the widget came from, so a dev is not sent
        // looking for a `widget:` that is not there.
        assert!(
            widget.accepts().contains(F::KIND) || (widget.takes_choices() && F::HAS_CHOICES),
            "{}",
            from.cannot_render::<F>(self.path, &widget, self.shape),
        );
        // `optional` is true only for an `Option`'s inside, which is what a
        // widget must be able to leave blank.
        assert!(
            !self.optional || widget.accepts_optional(),
            "{}",
            from.cannot_be_blank::<F>(self.path, &widget, self.shape),
        );
        // The spec's own attributes only: the field's (`widget_attrs`) are its
        // own to get right.
        if let Some(attr) = node.attrs.first_where(|attr| !attr.applies_to(F::KIND)) {
            panic!(
                "{}: `{}` does not apply to a `{}`, whose field reads {:?}. Leave it out, or \
                 give `{}` a field that reads a type `{}` applies to",
                self.path,
                attr.name(),
                self.shape,
                F::KIND,
                self.shape,
                attr.name(),
            );
        }
        // A field with no value whose widget cannot show "empty" starts at what
        // the widget shows instead (a range's midpoint; `WIDGETS_PLAN.md`
        // decision A). Here, where every leaf is built, so `empty_form`, `reset`
        // and a server's rebuild agree without a special case. The attributes
        // are the ones the widget renders from (`render` below).
        if matches!(node.value, FieldValue::Empty) {
            let attrs = node
                .field
                .widget_attrs()
                .then(&node.attrs)
                .resolve_bounds(F::KIND);
            if let Some(raw) = node.widget.value_when_empty(&attrs) {
                node.take_raw(&raw);
            }
        }
        node
    }
}

/// Where a leaf's widget came from, in `LeafArgs::node`'s order: what its
/// refusals say, since the fix differs for each.
#[derive(Debug, Clone, PartialEq)]
enum WidgetFrom {
    /// The path's own `widget:`.
    Path,
    /// The type's entry in a `types!` list, installed or the form's own.
    Registry,
    /// The field's own `default_widget`.
    Default,
}

impl WidgetFrom {
    /// Why `widget` cannot render `F` at `path`, a value of type `shape`.
    fn cannot_render<F: Field>(
        &self,
        path: &NodePath,
        widget: &AnyWidget,
        shape: &Shape,
    ) -> String {
        let (name, kind) = (widget.name(), F::KIND);
        match self {
            WidgetFrom::Path => format!(
                "{path}: the widget `{name}` cannot render a `{shape}`, whose field reads \
                 {kind:?}. Give this path a widget that renders {kind:?}, or give `{shape}` a \
                 field that reads what `{name}` renders"
            ),
            WidgetFrom::Registry => format!(
                "{path}: the widget `{name}`, which the `types!` list gives `{shape}`, cannot \
                 render this path's field, which reads {kind:?}. Give this path a `widget:` \
                 that renders {kind:?}, or a field that reads what `{name}` renders"
            ),
            WidgetFrom::Default => format!(
                "{path}: `{field}`'s own `default_widget`, `{name}`, cannot render the field, \
                 which reads {kind:?}. That is a mistake in `{field}`, not in the form: its \
                 `default_widget` must return a widget that renders its `KIND`",
                field = std::any::type_name::<F>(),
            ),
        }
    }

    /// Why `widget` cannot render the `Option` at `path`, around a `shape`.
    fn cannot_be_blank<F: Field>(
        &self,
        path: &NodePath,
        widget: &AnyWidget,
        shape: &Shape,
    ) -> String {
        let name = widget.name();
        match self {
            WidgetFrom::Path => format!(
                "{path}: the widget `{name}` cannot render an `Option`, since it has no way to \
                 show no value. Give this path a widget that can, such as `select`, whose \
                 blank option is one, or make the field a `{shape}` rather than an `Option`"
            ),
            WidgetFrom::Registry => format!(
                "{path}: the widget `{name}`, which the `types!` list gives `{shape}`, cannot \
                 render an `Option`, since it has no way to show no value. Give this path a \
                 `widget:` that can, such as `select`, whose blank option is one, or make the \
                 field a `{shape}` rather than an `Option`"
            ),
            WidgetFrom::Default => format!(
                "{path}: `{field}`'s own `default_widget(true)`, `{name}`, cannot render an \
                 `Option`. That is a mistake in `{field}`, not in the form: asked for an \
                 optional field's widget, it must return one that can show no value, such as \
                 `select`",
                field = std::any::type_name::<F>(),
            ),
        }
    }
}

/// How a spec builds one leaf, in place of the default for its type.
///
/// An `Arc<dyn Fn>`, not a `fn` pointer: a `fn` pointer could bake in
/// compile-time settings (`min: 3`), but not anything built at runtime, like
/// Step 8's `choices: |ctx| …`.
#[derive(Clone)]
pub struct NodeCtor(
    #[allow(clippy::type_complexity)]
    pub  Arc<dyn for<'a> Fn(LeafArgs<'a>) -> Box<dyn Node> + Send + Sync>,
);

impl NodeCtor {
    pub fn new(f: impl for<'a> Fn(LeafArgs<'a>) -> Box<dyn Node> + Send + Sync + 'static) -> Self {
        Self(std::sync::Arc::new(f))
    }

    pub(crate) fn build(&self, args: LeafArgs<'_>) -> Box<dyn Node> {
        (self.0)(args)
    }

    /// The constructor for a leaf read through `field`, with the spec's
    /// label, attributes and widget applied by [`LeafArgs::node`]: what a
    /// `field:` builds and what a registered field is stored as, so both
    /// assemble a leaf the same way.
    pub(crate) fn for_field<F: Field + Send + Sync>(field: F) -> Self {
        NodeCtor::new(move |args| Box::new(args.node(field.clone())))
    }
}

impl Debug for NodeCtor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NodeCtor(..)")
    }
}

/// Two constructors are equal only when they are the same `Arc`; a closure has
/// no other identity worth comparing.
impl PartialEq for NodeCtor {
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldNode<F: Field> {
    pub name: String,
    pub label: Option<String>,
    pub help_text: Option<String>,
    /// The spec's `validator:`, run once the field's own checks pass.
    pub validator: Option<FieldValidator>,
    pub optional: bool,
    /// The attributes that only render (`placeholder`, `autocomplete`, `class`,
    /// a quoted key). What formoxus checks is a setting of `field` instead, and
    /// `FormSpec::with_attrs` refuses it. They stay on the node rather than the
    /// widget (decision A-1, `FIELDS_PLAN.md` Step 4).
    pub attrs: FieldAttrs,
    pub widget: AnyWidget,
    pub value: FieldValue<F::Value>,
    pub field: F,
}

impl<F: Field> FieldNode<F> {
    /// Whether this field renders as a checkbox, by its widget's name.
    fn is_checkbox(&self) -> bool {
        self.widget.name() == CheckboxInput::NAME
    }

    /// Whether this field renders as a password input, whose text is never
    /// trimmed.
    fn is_password(&self) -> bool {
        self.widget.name() == crate::widgets::PasswordInput::NAME
    }

    fn is_unticked_checkbox(&self) -> bool {
        matches!(self.value, FieldValue::Empty) && self.is_checkbox()
    }

    /// Take `raw` in as this field's value, the way it arrives from an input or
    /// off the wire: what `distribute_values` does with what it finds, and what
    /// a widget's [`value_when_empty`](crate::widgets::LeafWidget::value_when_empty)
    /// goes through in [`LeafArgs::node`], so a starting value is read exactly
    /// as a typed one is.
    fn take_raw(&mut self, raw: &str) {
        // Trimmed here, where the text becomes a value, and nowhere else: the
        // store keeps what was typed, so the input never loses a space the
        // user is still typing past (#16). The server reads the same raw
        // text through here, so it trims the same way.
        let text = if self.field.trims(self.is_password()) {
            raw.trim()
        } else {
            raw
        };

        // An empty input means "unfilled", which is what `Empty` encodes —
        // that's what lets required-validation still fire on a blanked field.
        // After trimming, so a field of spaces is unfilled too.
        if text.is_empty() {
            self.value = FieldValue::Empty;
            return;
        }

        self.value = match self.field.parse(text) {
            Ok(t) => FieldValue::Valid(t),
            Err(error) => FieldValue::Invalid {
                raw: raw.to_string(),
                error,
            },
        };
    }

    /// The raw value `validate` checks: `"false"` for an unticked checkbox,
    /// and [`Node::raw_value`] for everything else.
    ///
    /// An unticked checkbox stays `Empty`, so that `is_present` keeps one
    /// meaning. The places that CONSUME the value know it means `false` instead.
    /// `write_value_into` writes `false` for one, and this is the same rule for
    /// `validate`. That way a rule about a bool sees an untouched box and an
    /// unticked one alike.
    fn raw_value_to_validate(&self) -> String {
        if self.is_unticked_checkbox() {
            "false".to_string()
        } else {
            self.raw_value()
        }
    }
}

impl<F: Field> Node for FieldNode<F> {
    fn name(&self) -> String {
        self.name.clone()
    }

    fn label(&self, case: LabelCase) -> Option<String> {
        self.label
            .clone()
            .or_else(|| default_label(&self.name, case))
    }

    fn raw_value(&self) -> String {
        match &self.value {
            FieldValue::Empty => String::new(),
            FieldValue::Valid(t) => self.field.format(t),
            FieldValue::Invalid { raw, .. } => raw.clone(),
        }
    }

    /// The choice's label for a value that is one of the choices; the value
    /// itself otherwise, which includes one that is no longer a choice, so
    /// the user still sees what it was.
    fn shown(&self) -> Shown {
        let raw = self.raw_value();
        Shown::plain(
            self.field
                .choices_option(Sealed::new())
                .and_then(|choices| {
                    choices
                        .iter()
                        .find(|choice| choice.key == raw)
                        .map(|choice| choice.display.clone())
                })
                .unwrap_or(raw),
        )
    }

    fn collect_values(&self, prefix: &NodePath, out: &mut Vec<RawValue>) {
        out.push(RawValue::Leaf {
            path: prefix.join(&self.name),
            data: self.raw_value(),
        });
    }

    fn distribute_values(
        &mut self,
        prefix: &NodePath,
        _specs: &SpecsByPath,
        values: &ValuesByPath,
    ) {
        let Some(raw) = values.get(&prefix.join(&self.name)) else {
            return; // nothing supplied for this field; leave it as it stands
        };
        self.take_raw(raw);
    }

    fn distribute_files(&mut self, _prefix: &NodePath, _files: &FilesByPath) {
        // do nothing for a non-File field
    }

    fn paths(&self, prefix: &NodePath, _drafts: Drafts, out: &mut Vec<NodePath>) {
        out.push(prefix.join(&self.name));
    }

    fn absent_owner(&self, _prefix: &NodePath, _path: &NodePath) -> Option<NodePath> {
        None
    }

    fn render(&self, ctx: &NodeContext) -> Element {
        // The field's own attributes (`min`, `pattern`, …), so the browser
        // checks what `check` does, then the author's, which only render.
        // Bounds resolved to the field's kind here, so no widget needs it.
        // In a set's draft, only `maxlength` of the field's own: see
        // `NodeContext::in_draft`.
        //
        // And only those the widget's element takes (#4): a `String` field's
        // `pattern` is its own whatever renders it, but a `<textarea>` has no
        // `pattern`, and emitting one is invalid HTML. Dropped from the
        // markup only: `check` still judges the value by it. A dev's own
        // attributes need no such filter, since `form!` refuses one the
        // widget does not take.
        let extends = self.widget.extends();
        let own = self.field.widget_attrs();
        let own = if ctx.in_draft {
            own.keeping(|attr| attr == Attr::MaxLength && extends.contains(attr))
        } else {
            own.keeping(|attr| extends.contains(attr))
        };
        let base_attrs =
            FieldAttrs::with_owned_attrs(self.is_checkbox(), ctx.required, &own.then(&self.attrs))
                .resolve_bounds(F::KIND);

        self.widget.render(WidgetProps {
            base_attrs,
            extra_attrs: Vec::new(),
            choices: self.field.choices_option(Sealed::new()),
            field: BoundField::new(
                ctx.id(&self.name),
                ctx.path(&self.name),
                self.label(ctx.label_case)
                    .or_else(|| ctx.label_if_unnamed.clone()),
                self.help_text.clone(),
                ctx.form.clone(),
            ),
        })
    }

    fn validate(&self, prefix: &NodePath, out: &mut ErrorsByPath) -> bool {
        let mut errors: Vec<ValidationMessage> = Vec::new();

        // An `Invalid` value carries its own parse error, and this is the only
        // route that error has to the screen: the widget boundary is
        // `(path, label, required, errors)`, so a widget cannot reach into
        // `FieldValue` to find it. Hoisting here rather than merging in
        // `render` also keeps one answer to "what is wrong with this field".
        //
        // The `match` is what keeps a parse error from collecting a spurious
        // "required" on top of it — exactly one error either way.
        let error = match &self.value {
            FieldValue::Empty if !self.is_unticked_checkbox() => {
                Some(ValidationMessage("This field is required.".to_string()))
            }
            FieldValue::Invalid { error, .. } => Some(error.clone()),
            _ => None,
        };
        // An invalid value or a missing one stops here: it gets exactly one
        // error, and an empty field cannot fail a constraint.
        if let Some(error) = error {
            errors.push(error);
        } else {
            // What is left is a `Valid` value or an unticked checkbox, the only
            // `Empty` the match above lets through. An unticked checkbox means
            // `false`, so the field checks it as `false`, parsed the field's way.
            let raw = self.raw_value_to_validate();
            if let FieldValue::Valid(value) = &self.value {
                errors.extend(self.field.check(value));
            } else {
                let value = self
                    .field
                    .parse(&raw)
                    .expect("`Boolean` input kind is only ever derived from a `bool` shape");
                errors.extend(self.field.check(&value));
            }
            // The dev's own check, last, and only on a value the field's own
            // checks passed: Django's validators run after `clean`, the same way.
            if errors.is_empty() {
                let messages = self
                    .validator
                    .as_ref()
                    .map(|validator| validator.messages_for(self))
                    .unwrap_or_default();
                errors.extend(messages);
            }
        }
        let path: NodePath = prefix.join(&self.name);
        let is_valid = errors.is_empty();
        out.insert(path, errors);
        is_valid
    }

    fn clone_box(&self) -> Box<dyn Node> {
        Box::new(self.clone())
    }

    fn write_value_into<'p>(&self, partial: Partial<'p>) -> Result<Partial<'p>, ReflectError> {
        let set = |p: Partial<'p>, t: F::Value| -> Result<Partial<'p>, ReflectError> { p.set(t) };
        let partial = match &self.value {
            FieldValue::Valid(t) => set(partial, t.clone())?,
            // An unticked checkbox is `Empty` like any other unfilled input, and
            // stays that way so `is_present` keeps one meaning. `false` is
            // synthesised here instead, at the last possible moment. Going
            // through the field's `parse` rather than `partial.set(false)` is
            // what keeps this generic: nothing in scope can prove
            // `F::Value == bool`, but the parse resolves the real shape at
            // runtime and doesn't need to be told.
            FieldValue::Empty if self.is_unticked_checkbox() => set(
                partial,
                self.field
                    .parse("false")
                    .expect("`Boolean` input kind is only ever derived from a `bool` shape"),
            )?,
            // Required-vs-optional was decided from the Model's own shape at
            // construction time (`Def::Option` — see the earlier discussion):
            // `required == false` means the Model's field is really
            // `Option<T>`, so the value written back has to be wrapped/`None`
            // to match, not the bare `T` the `required` branch writes.
            _ => {
                unreachable!("write_into should only run after validate() has confirmed no errors")
            }
        };
        Ok(partial)
    }

    fn peek_value(&self) -> Option<Peek<'_, 'static>> {
        match &self.value {
            FieldValue::Valid(t) => Some(Peek::new(t)),
            FieldValue::Empty | FieldValue::Invalid { .. } => None,
        }
    }

    fn is_present(&self) -> bool {
        self.value != FieldValue::Empty
    }

    fn edit(
        &mut self,
        prefix: &NodePath,
        edit: &Edit,
        _specs: &SpecsByPath,
        _errors: &mut ErrorsByPath,
    ) -> Result<Option<NodePath>, FormAccessError> {
        // A leaf can only ever be the wrong answer, but which wrong answer is
        // worth saying: hitting a real field means the caller's path was right
        // and its *expectation* was wrong.
        let path = edit.path();
        Err(if *path == prefix.join(&self.name) {
            // The article has to travel with the noun, so this carries both.
            let wanted = match edit {
                Edit::ChooseVariant { .. } => "an enum",
                Edit::AddItem { .. } | Edit::RemoveItem { .. } | Edit::MoveItem { .. } => "a list",
                Edit::EditItem { .. } => "a set",
            };
            FormAccessError(format!("{path} is a field, not {wanted}"))
        } else {
            FormAccessError(format!("{path} is a field, so edits cannot be applied"))
        })
    }

    fn choices(&self, _case: LabelCase) -> Option<Choices> {
        self.field.choices_option(Sealed::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::AnyWidget;
    use crate::{
        fields::{BoolField, NumberField, StringField},
        widgets::Select,
    };
    use googletest::prelude::*;

    // What each field's `check` allows is tested beside the field. These test
    // the NODE: that `validate` hands the field its value, and the cases only
    // the node can decide, like what an empty bool means.

    fn node<F: Field>(value: FieldValue<F::Value>, field: F) -> FieldNode<F> {
        FieldNode {
            name: "f".to_string(),
            label: None,
            help_text: None,
            validator: None,
            optional: false,
            attrs: FieldAttrs::default(),
            widget: field.default_widget(false),
            value,
            field,
        }
    }

    fn validation_messages<F: Field>(node: &FieldNode<F>) -> Vec<String> {
        let mut errors = ErrorsByPath::default();
        node.validate(&NodePath::root(), &mut errors);
        errors.into_values().flatten().map(|e| e.0).collect()
    }

    // ── Settings reach the check ─────────────────────────────────────────

    /// Through `validate` with a real value, the way a submitted form is.
    ///
    /// `Valid`, never `Empty`: `validate` returns early on an `Empty` or
    /// `Invalid` value, before the field's `check`, and a test that tripped
    /// that early return would read exactly like a setting that was checked
    /// and satisfied. So the precondition is asserted, not trusted.
    fn validated<F: Field>(value: F::Value, field: F) -> Vec<String> {
        let node = node(FieldValue::Valid(value), field);
        assert!(
            !node.raw_value().is_empty(),
            "an empty raw value is absence, which validate handles before the check"
        );
        validation_messages(&node)
    }

    #[gtest]
    fn a_length_setting_reaches_the_check() {
        let short = StringField {
            max_length: Some(3),
            ..StringField::default()
        };
        expect_that!(validated("abc".to_string(), short.clone()), is_empty());
        expect_that!(validated("hello".to_string(), short), len(eq(1)));
    }

    #[gtest]
    fn bounds_reach_the_check() {
        let between = NumberField {
            min: Some(1_i32),
            max: Some(10),
        };
        expect_that!(validated(0, between.clone()), len(eq(1)));
        expect_that!(validated(5, between.clone()), is_empty());
        expect_that!(validated(11, between), len(eq(1)));
    }

    // ── `required_true` on a bool, through `validate` ───────────────────
    //
    // An unticked checkbox is `Empty`, and `Empty` returns early for every
    // other field, so this is where one could slip past `BoolField`.

    /// A non-optional bool field, holding `value`, rendered by `widget`
    fn a_bool_field(
        value: FieldValue<bool>,
        widget: AnyWidget,
        required_true: bool,
    ) -> FieldNode<BoolField> {
        FieldNode {
            name: "agreed".to_string(),
            widget,
            ..node(value, BoolField { required_true })
        }
    }

    /// The case issue #6 is about. A box nobody touched is `Empty`, and so is
    /// every unticked box that reaches the server, since an unticked checkbox
    /// is left out of the form data. The node hands it to the field as `false`.
    #[gtest]
    fn an_untouched_required_true_checkbox_is_rejected() {
        let field = a_bool_field(FieldValue::Empty, CheckboxInput.into(), true);
        expect_that!(
            validation_messages(&field),
            elements_are![eq("this value must be true")]
        );
    }

    /// Ticked and then unticked arrives as `Valid(false)`, not `Empty`. Both
    /// must get the same answer, or whether the rule holds would depend on how
    /// the user got there.
    #[gtest]
    fn a_ticked_then_unticked_required_true_checkbox_is_rejected_the_same_way() {
        let field = a_bool_field(FieldValue::Valid(false), CheckboxInput.into(), true);
        expect_that!(
            validation_messages(&field),
            elements_are![eq("this value must be true")]
        );
    }

    #[gtest]
    fn a_ticked_required_true_checkbox_passes() {
        let field = a_bool_field(FieldValue::Valid(true), CheckboxInput.into(), true);
        expect_that!(validation_messages(&field), is_empty());
    }

    /// Without the rule, an unticked box is a complete answer: no "required"
    /// error and no other either.
    #[gtest]
    fn an_untouched_plain_checkbox_passes() {
        let field = a_bool_field(FieldValue::Empty, CheckboxInput.into(), false);
        expect_that!(validation_messages(&field), is_empty());
    }

    /// On a `select` an empty bool really is missing, so it gets the presence
    /// error and nothing else. It gets one error, not that plus "must be true".
    #[gtest]
    fn an_empty_required_true_select_gets_only_the_required_error() {
        let field = a_bool_field(FieldValue::Empty, Select.into(), true);
        expect_that!(
            validation_messages(&field),
            elements_are![eq("This field is required.")]
        );
    }

    #[gtest]
    fn a_required_true_select_rejects_false() {
        let field = a_bool_field(FieldValue::Valid(false), Select.into(), true);
        expect_that!(
            validation_messages(&field),
            elements_are![eq("this value must be true")]
        );
    }
}
