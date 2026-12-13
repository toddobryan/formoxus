//! An enum-typed node, locked to one variant chosen before the form existed.

use crate::bound_field::BoundField;
use crate::build::{FormMode, Walk, variant_nodes};
use crate::error::{FormAccessError, ValidationMessage};
use crate::field_attrs::FieldAttrs;
use crate::fields::{Choice, Choices};
use crate::label_case::{LabelCase, ToCase};
use crate::nodes::{Drafts, Edit, Node, SpecsByPath, default_label, no_such_path};
use crate::nodes::{NodeContext, RawValue, Shown};
use crate::path::NodePath;
use crate::stores::{ErrorsByPath, FilesByPath, ValuesByPath};
use crate::type_registry::TypeRegistry;
use crate::widgets::field_row::required_marker;
use crate::widgets::widget_props::WidgetProps;
use crate::widgets::{VariantSelect, field_help};
use dioxus::prelude::*;
use facet::{EnumType, Partial, Peek, ReflectError, Variant};
use formoxus_spec::{Attr, AttrValue, FixedKey};
use std::collections::HashMap;

/// The enum variant at a particular point
///
/// Deliberately not a bare `String`: `enum Filter { None, ByDate { .. } }` is a
/// perfectly ordinary model, so a `"None"` sentinel would make "leave this
/// optional field empty" indistinguishable from "pick the `None` variant."
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VariantChoice {
    // May be valid if behind an OptionNode.
    Unchosen,
    /// This variant, by name.
    Named(String),
    /// A name that matched no variant, kept so validate can re-derive the error,
    /// which a pushed error would not survive.
    Unknown(String),
}

/// An enum-typed field: a variant picker plus the chosen variant's fields.
///
/// The choice is an answer the user gives in the form, through the select and
/// an `Edit::ChooseVariant`. For a [`VariantChoice::Named`] answer this holds
/// that variant's fields, plus the name so `write_into` can replay the choice;
/// for [`VariantChoice::Unchosen`] and [`VariantChoice::Unknown`] it holds no
/// nodes at all.
///
/// The choice is NOT a leaf: it never enters the value store, and its fields'
/// paths name it only as a `$Variant` segment. It IS a submitted value, though,
/// a [`RawValue::Structure`] at this enum's own path (`shape` = `Circle`, `""`
/// when unchosen), because a server rebuilds the form from nothing and has no
/// other way to learn which variant's fields to build.
#[derive(Clone, Debug)]
pub struct VariantNode {
    pub field_attrs: FieldAttrs,
    pub name: String,
    pub label: Option<String>,
    /// Its hint (`help_text:`), under the legend, describing the select.
    pub help_text: Option<String>,
    /// Its own check (`validator:`), over the whole enum once a variant is
    /// chosen and its fields are valid; its messages are the select's.
    pub validator: Option<crate::nodes::FieldValidator>,
    pub enum_type: &'static EnumType,
    pub choice: VariantChoice,
    pub nodes: Vec<Box<dyn Node>>,
    pub(crate) types: Option<&'static TypeRegistry>,
}

impl VariantNode {
    /// Where this node's *children* live: its own path plus a `$Variant`
    /// descriptor, so two variants that share a field name can't both claim
    /// `footprint.size`. `None` when unchosen — there are no children then.
    fn child_prefix(&self, prefix: &NodePath) -> Option<NodePath> {
        match &self.choice {
            VariantChoice::Named(variant) => Some(prefix.join(&self.name).join_variant(variant)),
            VariantChoice::Unchosen | VariantChoice::Unknown(_) => None,
        }
    }

    /// Not me, but mine: an enum nested inside my chosen variant's fields. This is
    /// what the iterative disclosure loop used to arrange in advance — `outer.inner`
    /// simply becomes reachable once `outer` is answered.
    fn forward_to_child(
        &mut self,
        prefix: &NodePath,
        edit: &Edit,
        specs: &SpecsByPath,
        errors: &mut ErrorsByPath,
    ) -> Result<Option<NodePath>, FormAccessError> {
        let path = edit.path();
        let Some(child_prefix) = self.child_prefix(prefix) else {
            return Err(no_such_path(path)); // unchosen: no children to be inside
        };
        // Paths are unique, so at most one child can own this one. Dispatching by
        // containment rather than trying each in turn is what lets a child's real
        // error reach the caller intact.
        for m in &mut self.nodes {
            if path.starts_with(&child_prefix.join(&m.name())) {
                return m.edit(&child_prefix, edit, specs, errors);
            }
        }
        Err(no_such_path(path))
    }

    /// Swap to `variant`, or clear back to `Unchosen` with `None`.
    fn set_variant(
        &mut self,
        my_path: &NodePath,
        variant: Option<&str>,
        specs: &SpecsByPath,
    ) -> Result<(), FormAccessError> {
        let Some(name) = variant else {
            // The `--none--` option. Always structurally legal; `validate()` decides
            // whether leaving it unchosen is an error.
            self.choice = VariantChoice::Unchosen;
            self.nodes = Vec::new();
            return Ok(());
        };
        let chosen = self.lookup_variant(name, my_path)?;
        self.choice = VariantChoice::Named(chosen.name.to_string());
        self.nodes = variant_nodes(
            chosen,
            None,
            Walk {
                mode: FormMode::Blank,
                specs,
                types: self.types,
            },
            &my_path.join_variant(chosen.name),
            // As `enum_node` builds them: the enum may be an `Option`'s
            // payload, but its variant's fields are not.
            /* optional */
            false,
            &mut ErrorsByPath::default(),
        );
        Ok(())
    }

    /// Look up a variant by name, returning the failure.
    fn lookup_variant(
        &self,
        name: &str,
        my_path: &NodePath,
    ) -> Result<&'static Variant, FormAccessError> {
        if let Some(found) = self.enum_type.variants.iter().find(|v| v.name == name) {
            return Ok(found);
        }
        let message = self.unknown_variant_message(name);
        // The `Err` is read by a dev, with no select beside it, so it says where.
        Err(FormAccessError(format!("{my_path}: {message}")))
    }

    /// What a user sees for a name that matches no variant, listing the real
    /// ones so the message is actionable.
    ///
    /// Shared by `lookup_variant` (a stale name from a live select) and
    /// `validate` (an `Unknown` that arrived on the wire), so the two cannot
    /// drift. No path: the message is shown beside the select, or keyed by
    /// the enum's path in `FormErrors`, so a path would only repeat that.
    fn unknown_variant_message(&self, name: &str) -> String {
        format!(
            "{name:?} is not a variant (expected one of {:?})",
            self.variants()
        )
    }

    pub fn variants(&self) -> Vec<&'static str> {
        self.enum_type.variants.iter().map(|v| v.name).collect()
    }

    pub fn chosen(&self) -> Option<String> {
        match &self.choice {
            VariantChoice::Unchosen | VariantChoice::Unknown(_) => None,
            VariantChoice::Named(v) => Some(v.clone()),
        }
    }
}

/// The id of a variant node's `<legend>`, which its select names itself by with
/// `aria-labelledby`. One function for both ends, like `errors_id`.
fn legend_id(field_id: &str) -> String {
    format!("{field_id}-legend")
}

impl Node for VariantNode {
    fn name(&self) -> String {
        self.name.clone()
    }

    /// The chosen variant's name, cased as the `<select>` shows it, then its
    /// fields'.
    fn shown(&self) -> Shown {
        Shown::of_values(self).first_is_a_variant()
    }

    fn label(&self, case: LabelCase) -> Option<String> {
        self.label
            .clone()
            .or_else(|| default_label(&self.name, case))
    }

    fn render(&self, ctx: &NodeContext) -> Element {
        let path = ctx.path(&self.name);
        // A `fieldset` so the picker and the fields it revealed read as one
        // thing — same treatment `StructNode` gives a nested struct, and the
        // legend carries the label so the select doesn't repeat it.
        //
        // Both arms build the SAME rsx template: the select is unconditional
        // and `nodes` is simply empty when unchosen. That is deliberate — a
        // conditional wrapper would give the two arms different templates, and
        // dioxus would tear the `<select>` down and rebuild it on every change,
        // losing keyboard focus mid-interaction.
        let nodes: Vec<Element> = match &self.choice {
            VariantChoice::Unchosen | VariantChoice::Unknown(_) => Vec::new(),
            VariantChoice::Named(variant) => {
                let nested = ctx.nested(&self.name).nested_variant(variant);
                self.nodes.iter().map(|m| m.render(&nested)).collect()
            }
        };

        let id = ctx.id(&self.name);
        // A set's draft names its select through the context (box 7), as a
        // leaf's draft does: items have no labels of their own.
        let label = self
            .label(ctx.label_case)
            .or_else(|| ctx.label_if_unnamed.clone());
        // The legend is the select's ONLY label, and a `<legend>` names its
        // fieldset, not the controls inside it. Without this the select has no
        // accessible name: a screen reader announces a nameless combo box, and
        // axe fails it (`select-name`). Only when there is a legend to point
        // at, and only as a default: an author's own `aria_labelledby` on the
        // field replaces it rather than being emitted beside it.
        let field_attrs = match label {
            Some(_) => self
                .field_attrs
                .with_default(Attr::AriaLabelledby, AttrValue::String(legend_id(&id))),
            None => self.field_attrs.clone(),
        };
        // The error attributes go on HERE, not in `VariantSelect` through
        // `current_attrs`, which is the one exception to that rule. The hint
        // renders under the legend, so the select's props carry `help_text:
        // None`, and `current_attrs` would leave the hint out of
        // `aria-describedby`. So the name is not quite true: `VariantSelect`
        // spreads this as is. Reading the errors in the form's scope is fine,
        // as the enum's own errors only change on a submit.
        let base_attrs = FieldAttrs::with_owned_attrs(false, ctx.required, &field_attrs)
            .with_error_attrs(
                &id,
                self.help_text.as_deref(),
                ctx.errors.validity_at(&path),
            );

        // Never invalid, unlike a struct's, a list's or a set's fieldset. The
        // enum's own errors ("required" while unchosen, an unknown variant name)
        // belong to its select, which marks them through `base_attrs` above and
        // lists them, so marking the fieldset too would say it twice. A bad field
        // inside the variant marks only that field, as in a struct. The preset
        // agrees: `FixedKey::Variant`'s slot has no invalid class (`classes.rs`).
        let fieldset_class = ctx.classes.fixed_class(FixedKey::Variant, false);
        let legend_class = ctx.classes.fixed_class(FixedKey::VariantLegend, false);
        rsx! {
            fieldset { class: fieldset_class,
                if let Some(text) = label {
                    legend {
                        class: legend_class,
                        id: legend_id(&id),
                        "{text}"
                        if ctx.required {
                            {required_marker(&ctx.classes)}
                        }
                    }
                }
                // Here, after the legend, rather than through the select's
                // props: the legend is the select's caption, and the hint
                // belongs under it, not between it and nothing.
                {field_help(&id, self.help_text.as_deref(), &ctx.classes)}
                VariantSelect {
                    variants: self.variants(),
                    selected: self.chosen(),
                    label_case: ctx.label_case,
                    props: WidgetProps {
                        base_attrs,
                        extra_attrs: Vec::new(),
                        choices: None,
                        field: BoundField::new(
                            id,
                            ctx.path(&self.name),
                            // No label: the legend above already names this
                            // group; a second copy beside the select would
                            // just be the same word twice.
                            None,
                            // No help text: rendered above, under the legend;
                            // the select's `aria-describedby`, applied to
                            // `base_attrs` above, names it.
                            None,
                            ctx.form.clone(),
                        )
                    }
                }
                { nodes.into_iter() }
            }
        }
    }

    fn record_iteration_orders(
        &self,
        prefix: &NodePath,
        value: Peek<'_, 'static>,
        out: &mut HashMap<NodePath, String>,
    ) {
        let (Some(var_path), Ok(chosen)) = (self.child_prefix(prefix), value.into_enum()) else {
            return;
        };
        for n in &self.nodes {
            if let Ok(Some(field)) = chosen.field_by_name(&n.name()) {
                n.record_iteration_orders(&var_path, field, out);
            }
        }
    }

    fn paths(&self, prefix: &NodePath, drafts: Drafts, out: &mut Vec<NodePath>) {
        let my_path = prefix.join(&self.name);
        out.push(my_path);
        if let Some(var_path) = self.child_prefix(prefix) {
            for n in &self.nodes {
                n.paths(&var_path, drafts, out);
            }
        }
    }

    fn absent_owner(&self, prefix: &NodePath, path: &NodePath) -> Option<NodePath> {
        let nested = prefix.join(&self.name);
        if path.starts_with(&nested) {
            self.child_prefix(prefix).and_then(|var_path| {
                self.nodes
                    .iter()
                    .find_map(|n| n.absent_owner(&var_path, path))
            })
        } else {
            None
        }
    }

    fn validate(&self, prefix: &NodePath, out: &mut ErrorsByPath) -> bool {
        let my_path = prefix.join(&self.name);
        match &self.choice {
            VariantChoice::Unchosen => {
                out.insert(
                    my_path,
                    vec![ValidationMessage(
                        "You must choose a variant for this field.".to_string(),
                    )],
                );
                false
            }
            VariantChoice::Unknown(name) => {
                let message = self.unknown_variant_message(name);
                out.insert(my_path, vec![ValidationMessage(message)]);
                false
            }
            VariantChoice::Named(_) => {
                let mut is_valid = true;
                for m in &self.nodes {
                    is_valid = m.validate(&self.child_prefix(prefix).expect("should be Some"), out)
                        && is_valid;
                }
                if is_valid {
                    let errors = self
                        .validator
                        .as_ref()
                        .map_or_default(|validator| validator.messages_for(self));
                    is_valid = errors.is_empty();
                    out.insert(my_path, errors);
                }
                is_valid
            }
        }
    }

    fn edit(
        &mut self,
        prefix: &NodePath,
        edit: &Edit,
        specs: &SpecsByPath,
        errors: &mut ErrorsByPath,
    ) -> Result<Option<NodePath>, FormAccessError> {
        // Two paths are in play, and they are NOT the same: this node sits at
        // `my_path`, where the `<select>` lives, but its children sit one segment
        // deeper under the chosen variant's descriptor. `forward_to_child` owns
        // that second one, via `child_prefix`.
        let path = edit.path();
        let my_path = prefix.join(&self.name);
        path.ensure_starts_with(&my_path)?;

        if *path != my_path {
            return self.forward_to_child(prefix, edit, specs, errors);
        }
        match edit {
            Edit::ChooseVariant { variant, .. } => {
                let chosen = self.set_variant(&my_path, variant.as_deref(), specs);
                match (&chosen, variant) {
                    (Ok(()), _) => {
                        errors.shift_remove(&my_path);
                    }
                    (Err(_), Some(name)) => {
                        let message = ValidationMessage(self.unknown_variant_message(name));
                        errors.entry(my_path).or_default().push(message);
                    }
                    (Err(_), None) => {}
                }
                chosen.map(|()| None)
            }
            _ => Err(FormAccessError(format!("{my_path} is an enum, not a list"))),
        }
    }

    fn clone_box(&self) -> Box<dyn Node> {
        Box::new(self.clone())
    }

    fn raw_value(&self) -> String {
        // Not a scalar — the choice is fixed, not a widget of its own.
        String::new()
    }

    fn collect_values(&self, prefix: &NodePath, out: &mut Vec<RawValue>) {
        // The choice goes out even when unchosen, as `""`, so a list item that
        // holds an unchosen optional enum still has an entry to be rebuilt from.
        // An `Unknown` sends its bad name back, so a reply shows what was rejected.
        let data = match &self.choice {
            VariantChoice::Unchosen => String::new(),
            VariantChoice::Named(name) | VariantChoice::Unknown(name) => name.clone(),
        };
        out.push(RawValue::Structure {
            path: prefix.join(&self.name),
            data,
        });
        let Some(nested) = self.child_prefix(prefix) else {
            return; // unchosen or unknown: no nodes, so no leaves
        };
        for m in &self.nodes {
            m.collect_values(&nested, out);
        }
    }

    fn distribute_values(&mut self, prefix: &NodePath, specs: &SpecsByPath, values: &ValuesByPath) {
        let my_path = prefix.join(&self.name);

        // Apply the choice, if one was sent. Absent means "leave it alone": a
        // leaves-only map (a native form submit) has no entry here, and must
        // not unchoose what the user picked.
        if let Some(raw) = values.get(&my_path) {
            let already_chosen =
                matches!(&self.choice, VariantChoice::Named(current) if current == raw);
            if !already_chosen {
                if raw.is_empty() {
                    self.set_variant(&my_path, None, specs)
                        .expect("clearing a choice cannot fail");
                } else if self
                    .enum_type
                    .variants
                    .iter()
                    .any(|v| v.name == raw.as_str())
                {
                    self.set_variant(&my_path, Some(raw.as_str()), specs)
                        .expect("the name was just checked against the variants");
                } else {
                    // Kept, not reported: `validate` turns it into the error.
                    self.choice = VariantChoice::Unknown(raw.clone());
                    self.nodes = Vec::new();
                }
            }
        }

        // Then fill the chosen variant's fields, exactly as before. This has to
        // come second: on the server, the above is what builds these nodes.
        let Some(nested) = self.child_prefix(prefix) else {
            return; // unchosen or unknown: no nodes to fill
        };
        for n in &mut self.nodes {
            n.distribute_values(&nested, specs, values);
        }
    }

    fn distribute_files(&mut self, prefix: &NodePath, files: &FilesByPath) {
        let Some(nested) = self.child_prefix(prefix) else {
            return; // unchosen or unknown: no nodes to fill
        };
        for n in &mut self.nodes {
            n.distribute_files(&nested, files);
        }
    }

    fn is_present(&self) -> bool {
        match self.choice {
            VariantChoice::Unchosen => false,
            // `Unknown` is present so `OptionNode` validates it rather than
            // skipping it, which would let a bad name pass as `None`.
            VariantChoice::Unknown(_) | VariantChoice::Named(_) => true,
        }
    }

    fn write_value_into<'p>(&self, mut partial: Partial<'p>) -> Result<Partial<'p>, ReflectError> {
        match &self.choice {
            VariantChoice::Named(variant) => {
                // The one thing a plain struct node doesn't do: lock in the
                // variant before writing its fields, so `Partial::build`
                // materializes the right one.
                //
                // formoxus names a variant by its Rust name (`Single`), but
                // `select_variant_named` matches facet's effective name, the
                // one `#[facet(rename_all = …)]` or `rename` gives it
                // (`single`). So translate: find the variant by the name we
                // hold, and select it by its effective name. A name matching
                // no variant can't reach here (`choose_variant` and the wire
                // both check it), but if one did, facet's own error says so.
                let facet_name = self
                    .enum_type
                    .variants
                    .iter()
                    .find(|v| v.name == variant.as_str())
                    .map_or(variant.as_str(), |v| v.effective_name());
                partial = partial.select_variant_named(facet_name)?;
                for m in &self.nodes {
                    partial = m.write_into(partial)?;
                }
            }
            VariantChoice::Unchosen => {
                unreachable!(
                    "validate() rejects an unchosen required enum, and OptionNode writes None for an unchosen optional one, so write_value_into never sees Unchosen"
                )
            }
            VariantChoice::Unknown(_) => {
                unreachable!(
                    "validate() reports an unknown variant, so write_value_into never sees Unknown"
                )
            }
        }
        Ok(partial)
    }

    fn choices(&self, case: LabelCase) -> Option<Choices> {
        Some(Choices::new(self.variants().iter().map(|v| Choice {
            key: v.to_string(),
            display: v.to_case(case),
        })))
    }
}
