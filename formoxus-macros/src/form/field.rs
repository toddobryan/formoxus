//! `<path> => { … }` — one field's body.

use indexmap::IndexMap;

use formoxus_spec::{Attr, AttrType, FieldType, HtmlElement, Owner, WidgetName};
use heck::{ToSnakeCase, ToUpperCamelCase};
use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{ToTokens, quote, quote_spanned};
use regress::Regex;
use syn::{
    Expr, ExprLit, Ident, Lit, LitStr, Result, Token, braced, bracketed,
    ext::IdentExt,
    parse::{Parse, ParseStream},
    punctuated::Punctuated,
    spanned::Spanned,
};

use super::{SpecPath, WidgetRef, suggest::edit_distance, widget::WidgetKind};

#[derive(Debug)]
pub(crate) struct FieldSpec {
    pub(crate) path: SpecPath,
    pub(crate) body: FieldBody,
}

#[derive(Debug, Default)]
pub(crate) struct FieldBody {
    pub(crate) widget: Option<WidgetRef>,
    pub(crate) label: Option<Expr>,
    /// `help_text: "…"`, the field's hint: any expression a `&str` can be
    /// borrowed from, as `label:`'s is.
    pub(crate) help_text: Option<Expr>,
    pub(crate) choices: Option<(Ident, Expr)>,
    /// `field: SpanField`, the dev's own `Field` for this path, which builds
    /// the leaf in place of the default for the path's type (`CUSTOM_FIELDS_PLAN.md`).
    pub(crate) field: Option<NamedField>,
    /// `adder: SomeComponent`, the component that adds the list's items in
    /// place of the Add button. The key is kept for the list check's span.
    pub(crate) adder: Option<(Ident, syn::Path)>,
    /// `item: SomeComponent`, what shows each item's text in a set (box 9).
    /// The key is kept for the checks' span.
    pub(crate) item: Option<(Ident, syn::Path)>,
    /// The bare flag `set`, rendering a `Vec` of leaves as a set (K). The
    /// key, since a flag has nothing else, is what its checks are spanned on.
    pub(crate) set: Option<Ident>,
    /// `sort_by: order` or `sort_by: (order, name)`, a set's order (L).
    pub(crate) sort_by: Option<SortBy>,
    /// `feedback: closure`, a set's words for what an edit did (I′). The key
    /// is kept for the checks' span.
    pub(crate) feedback: Option<(Ident, Expr)>,
    /// `validator: check`, the field's own check: a `fn` or closure from the
    /// field's value (an `Option`'s inner one) to its messages.
    pub(crate) validator: Option<Expr>,
    /// `min_items: n` and `max_items: n`, a list's or set's fewest and most
    /// items (#14). The keys are kept for the list check's span.
    pub(crate) min_items: Option<(Ident, Expr)>,
    pub(crate) max_items: Option<(Ident, Expr)>,
    /// `max_size: n`, a file field's largest file in bytes (`WIDGETS_PLAN.md`
    /// decision M), any expression of type `u64`. A key of formoxus's own,
    /// not a table attribute, since HTML has no such attribute. The key is
    /// kept for the "only a file field" check's span.
    pub(crate) max_size: Option<(Ident, Expr)>,
    /// The bare flag `no_trim`: read a text field's raw text as typed rather
    /// than trimmed (#16). A setting on the field, so a field without one,
    /// like a number's, does not compile. The key, since a flag has nothing
    /// else, is what that error is spanned on.
    pub(crate) no_trim: Option<Ident>,
    /// The bare flag `omit_value`: a `range` without its `<output>`
    /// (`WIDGETS_PLAN.md` decision B). Parsed into the widget's own prop,
    /// `RangeInput { omit_value: true }`, so nothing past the parse reads it;
    /// kept for the "only on a `range`" check's span.
    pub(crate) omit_value: Option<Ident>,
    pub(crate) attrs: ParsedAttrs,
    /// `sub.path => { … }` entries written inside this body, each relative to
    /// this body's path. `form!`'s parse flattens them into entries of their
    /// own, so nothing past the parse sees one.
    pub(crate) nested: Vec<(SpecPath, FieldBody)>,
}

/// `field:`'s value: the field, written as a struct expression
/// (`ProgramSnippetField { max_lines: 10 }`, `ProgramSnippetField { max_lines }`)
/// or a unit struct (`SpanField`).
///
/// An expression, so a setting can come from where `form!` is written, but
/// only those two forms, because the checks need the field's TYPE and a free
/// `const _` item can name a type but not reach a local's. Both forms start
/// with it, so `ty` is read off the expression rather than written twice.
#[derive(Debug)]
pub(crate) struct NamedField {
    /// The key, for the refusals' span.
    pub(crate) key: Ident,
    pub(crate) expr: Expr,
    pub(crate) ty: syn::Path,
}

impl NamedField {
    fn parse(key: Ident, body: ParseStream<'_>) -> Result<Self> {
        let expr: Expr = body.parse()?;
        let ty = match &expr {
            Expr::Struct(s) => s.path.clone(),
            Expr::Path(p) if p.qself.is_none() => p.path.clone(),
            other => {
                return Err(syn::Error::new_spanned(
                    other,
                    "`field:` takes the field as a struct expression, `MyField { … }`, or a \
                     unit struct, `MyField`, so that `form!` can read its type: the checks \
                     on a `widget:` beside it need the field's `KIND`",
                ));
            }
        };
        Ok(Self { key, expr, ty })
    }

    /// Whether `field:` was given a local, `field: spy`, rather than a type:
    /// one lowercase name. The parser lets it through, since nothing needs
    /// the type until a widget is checked against it, but a `const _` cannot
    /// name a local's type, so the list widget check skips it and leaves it
    /// to the build.
    fn is_a_local(&self) -> bool {
        self.ty.get_ident().is_some_and(|ident| {
            ident
                .to_string()
                .starts_with(|c: char| c.is_lowercase() || c == '_')
        })
    }

    /// The field's `KIND`, as a const expression.
    fn kind(&self) -> TokenStream2 {
        let ty = &self.ty;
        quote_spanned! { self.ty.span()=> <#ty as ::formoxus::field::Field>::KIND }
    }

    /// Whether the field offers its own choices (`Field::HAS_CHOICES`, true
    /// for a `ChoiceField`), as a const expression: what lets a widget that
    /// takes choices through whatever the field's `KIND` (decision AU.2).
    fn has_choices(&self) -> TokenStream2 {
        let ty = &self.ty;
        quote_spanned! { self.ty.span()=> <#ty as ::formoxus::field::Field>::HAS_CHOICES }
    }
}

/// `sort_by:`'s value: any expression of type `fn(&T, &T) -> Ordering`, and
/// the name `SetOrder`'s `Debug` shows. The key is kept for the checks' span.
#[derive(Debug)]
pub(crate) struct SortBy {
    pub(crate) key: Ident,
    pub(crate) order: Expr,
    /// What `(order, name)` wrote; `None` for a bare order, which is named by
    /// `stringify!` of itself.
    pub(crate) name: Option<Expr>,
}

impl SortBy {
    /// A two-element tuple is always `(order, name)`: a tuple is never a `fn`
    /// pointer, so it cannot be an order itself. Any other tuple is a mistake
    /// rather than an order rustc should be left to reject.
    fn parse(key: Ident, body: ParseStream<'_>) -> Result<Self> {
        let value: Expr = body.parse()?;
        let (order, name) = match value {
            Expr::Tuple(tuple) if tuple.elems.len() == 2 => {
                let mut elems = tuple.elems.into_iter();
                (elems.next(), elems.next())
            }
            Expr::Tuple(tuple) => {
                return Err(syn::Error::new_spanned(
                    tuple,
                    "`sort_by` takes an order, or a pair `(order, name)`",
                ));
            }
            order => (Some(order), None),
        };
        Ok(Self {
            key,
            order: order.expect("matched above"),
            name,
        })
    }

    /// The name as an expression `with_sort_by`'s `&str` takes.
    pub(crate) fn name_tokens(&self) -> TokenStream2 {
        let Some(name) = &self.name else {
            let written = written_order(&self.order);
            return quote!(#written);
        };
        quote!(&#name)
    }
}

/// The order as the dev wrote it, near enough: `String::cmp`, not the
/// `String :: cmp` that a token stream prints, and that `stringify!` prints
/// too once the tokens have passed through a proc macro.
fn written_order(order: &Expr) -> String {
    let mut written = order.to_token_stream().to_string();
    for (spaced, tight) in [
        (" :: ", "::"),
        (" . ", "."),
        (" (", "("),
        ("( ", "("),
        (" )", ")"),
        (" ,", ","),
        ("& ", "&"),
    ] {
        written = written.replace(spaced, tight);
    }
    written
}

#[derive(Debug, Default)]
pub(crate) struct ParsedAttrs(IndexMap<AttrId, ParsedAttr>);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum AttrId {
    Std(Attr),
    NonStd(String),
}

#[derive(Debug)]
pub(crate) struct ParsedAttr {
    key_span: Span,
    source: AttrSource,
}

impl ParsedAttrs {
    /// The expression written for a table attribute, if the body has it and
    /// its value is one. What the bound and length cross-checks read.
    fn expr(&self, attr: Attr) -> Option<&Expr> {
        match &self.0.get(&AttrId::Std(attr))?.source {
            AttrSource::Expr(e) => Some(e),
            _ => None,
        }
    }
}

/// The field types an attribute applies to, as an error message names them:
/// `MinLength` → "a String field", `Min` → "a number field".
///
/// Generated from the row's `for:` rather than written per key, so a new row
/// gets a message for free. `Int | Float` is "number", the word authors use;
/// either alone is named for what it is.
fn field_types_phrase(attr: Attr) -> String {
    let int = attr.applies_to(FieldType::Int);
    let float = attr.applies_to(FieldType::Float);
    let words: Vec<&str> = [
        (attr.applies_to(FieldType::Text), "String"),
        (int && float, "number"),
        (int && !float, "integer"),
        (float && !int, "float"),
        (attr.applies_to(FieldType::Bool), "bool"),
        (attr.applies_to(FieldType::File), "FileUpload"),
    ]
    .into_iter()
    .filter_map(|(applies, word)| applies.then_some(word))
    .collect();
    let joined = match words.as_slice() {
        [] => unreachable!("`{attr:?}` applies to no field type"),
        [one] => (*one).to_string(),
        [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
    };
    format!("a {joined} field")
}

/// Why `attr` cannot go on an enum field, whose one element is its variant
/// `<select>`. Mirrors the `Kind::Enum` arm of `formoxus::field_kind::applies`;
/// the last arm is for an attribute that arm refuses for a reason not listed
/// here, so a refusal always has a message.
fn enum_refusal(attr: Attr) -> String {
    let name = attr.variant_name().to_snake_case();
    if attr.validated() {
        format!(
            "`{name}` cannot go on an enum field: it renders a variant picker, which submits \
            no value to check"
        )
    } else if !attr.is_valid_on(HtmlElement::Select) {
        format!("`{name}` cannot go on an enum field: its variant `<select>` does not take it")
    } else {
        format!("`{name}` cannot go on an enum field")
    }
}

impl ParsedAttr {
    /// The `(AttrKey, AttrValue)` tuple this attribute contributes to the
    /// field's map, spanned onto the author's key.
    ///
    /// A table attribute's value variant comes from its row's `attr_type()`;
    /// a quoted key's is always `AttrValue::String`. `Parse` only builds the
    /// source a row's type asks for, so any other pairing is a bug in this
    /// file, not something an author can write.
    /// Where a compile-time check about this attribute points: the value, so
    /// the caret lands on `500` in `max_length: 500`, or the key for a bare
    /// flag, which has no value.
    fn value_span(&self) -> Span {
        match &self.source {
            AttrSource::Expr(e) => e.span(),
            AttrSource::Regex(s) | AttrSource::Any(s) => s.span(),
            AttrSource::Flag => self.key_span,
            AttrSource::List(items) => items.first().map_or(self.key_span, LitStr::span),
        }
    }

    /// The assignment a validated attribute contributes to the field's
    /// settings closure: `__f.min = Some(13);`, `__f.required_true = true;`.
    ///
    /// The setting's name is the key's, so `min_length` sets `min_length`. A
    /// field without that setting is rustc's "no field" error at the key; a
    /// value of the wrong type is its type error at the value.
    fn setting_tokens(&self, attr: Attr) -> TokenStream2 {
        let name = Ident::new(&attr.variant_name().to_snake_case(), self.key_span);
        let span = self.value_span();
        match &self.source {
            AttrSource::Flag => quote_spanned! { span=> __f.#name = true; },
            AttrSource::Expr(e) => {
                quote_spanned! { span=> __f.#name = ::core::option::Option::Some(#e); }
            }
            AttrSource::Regex(s) => {
                quote_spanned! { span=> __f.#name = ::core::option::Option::Some(#s); }
            }
            AttrSource::List(_) => unreachable!("`{attr:?}` is validated but parsed as a list"),
            AttrSource::Any(_) => unreachable!("`{attr:?}` is validated but parsed as `\"any\"`"),
        }
    }

    fn entry_tokens(&self, attr_id: &AttrId) -> TokenStream2 {
        let attrs = quote! { ::formoxus::attrs };
        let (key, attr_type) = match attr_id {
            AttrId::Std(attr) => {
                let variant = Ident::new(attr.variant_name(), self.key_span);
                (
                    quote! { #attrs::AttrKey::Std(#attrs::Attr::#variant) },
                    attr.attr_type(),
                )
            }
            AttrId::NonStd(name) => (quote! { #attrs::AttrKey::NonStd(#name) }, AttrType::String),
        };
        // `(#e).into()` — parenthesized because `#e` may be any expression.
        // For a bound, the literal's own type is what picks `Bound::Int` over
        // `Bound::Float`; for a string, it accepts `"off"` and `format!(…)`
        // alike.
        let value = match (attr_type, &self.source) {
            (AttrType::String, AttrSource::Expr(e)) => {
                quote! { #attrs::AttrValue::String((#e).into()) }
            }
            (AttrType::Int, AttrSource::Expr(e)) => quote! { #attrs::AttrValue::Int(#e) },
            (AttrType::Bound, AttrSource::Expr(e)) => {
                quote! { #attrs::AttrValue::Bound((#e).into()) }
            }
            (AttrType::Step, AttrSource::Expr(e)) => {
                quote! { #attrs::AttrValue::Step(#attrs::Step::By((#e).into())) }
            }
            (AttrType::Step, AttrSource::Any(_)) => {
                quote! { #attrs::AttrValue::Step(#attrs::Step::Any) }
            }
            (AttrType::Regex, AttrSource::Regex(s)) => quote! { #attrs::AttrValue::Regex(#s) },
            (AttrType::Flag, AttrSource::Flag) => quote! { #attrs::AttrValue::Flag },
            (AttrType::TokenList | AttrType::Declarations, AttrSource::List(items)) => {
                quote! { #attrs::AttrValue::List(&[#(#items),*]) }
            }
            (attr_type, source) => {
                unreachable!("`{attr_id:?}` is {attr_type:?} but was parsed as {source:?}")
            }
        };
        quote_spanned! { self.key_span=> (#key, #value) }
    }
}

#[derive(Debug)]
pub(crate) enum AttrSource {
    Expr(Box<Expr>),
    Regex(LitStr),
    Flag,
    List(Vec<LitStr>),
    /// `step: "any"`, the one string a `step` takes; any other value is a
    /// number, so an `Expr`.
    Any(LitStr),
}

/// Whether formoxus validates this attribute, which makes it a setting of the
/// field rather than an attribute to render.
fn is_validated(attr_id: &AttrId) -> bool {
    matches!(attr_id, AttrId::Std(attr) if attr.validated())
}

/// Lints the `min <= max` check allows, whatever type the bounds are.
///
/// It compares both as `f64`, so that one check serves every number type, and
/// it carries the author's span, so a lint on it lands in THEIR crate: an
/// `f64` bound `as f64` is a trivial cast, a literal `as f64` an unnecessary
/// one, a `u32` a lossless one, and a `u64` a cast that may lose precision.
fn cast_lints() -> TokenStream2 {
    quote! {
        trivial_numeric_casts,
        clippy::unnecessary_cast,
        clippy::cast_precision_loss,
        clippy::cast_lossless
    }
}

impl FieldBody {
    /// The `FieldAttrs` this body declares, or `None` when it declares
    /// none — in which case no `.with_attrs` call is emitted at all and a
    /// form without attributes expands exactly as it did before they existed.
    ///
    /// One call taking the whole map, not one setter per key: each key the
    /// body has becomes one `(AttrKey, AttrValue)` entry, in the order
    /// written, and a key it lacks contributes nothing, so the expansion holds
    /// exactly what was written.
    pub(crate) fn attrs_tokens(&self) -> Option<TokenStream2> {
        let entries: Vec<TokenStream2> = self
            .attrs
            .0
            .iter()
            .filter(|(attr_id, _)| !is_validated(attr_id))
            .map(|(attr_id, parsed_attr)| parsed_attr.entry_tokens(attr_id))
            .collect();

        if entries.is_empty() {
            return None;
        }
        Some(quote! { ::formoxus::field_attrs::FieldAttrs::from([ #(#entries), * ]) })
    }

    /// The field's settings, as the closure `field_kind::field_for` runs on
    /// the field the model's type picks: `|__f| { __f.min = Some(13); }`.
    /// `None` when the body has no validated attribute, so no `with_node` is
    /// emitted and the field keeps the default `dispatch!` builds.
    ///
    /// `span` is the field's path: the closure's own tokens carry it, so an
    /// error about the closure as a whole lands on the path.
    pub(crate) fn settings_tokens(&self, span: Span) -> Option<TokenStream2> {
        let mut sets: Vec<TokenStream2> = self
            .attrs
            .0
            .iter()
            .filter_map(|(attr_id, parsed_attr)| match attr_id {
                // `accept` is a file field's, which has no settings struct:
                // `file_tokens` gives it to `with_accept` instead.
                AttrId::Std(Attr::Accept) => None,
                AttrId::Std(attr) if attr.validated() => Some(parsed_attr.setting_tokens(*attr)),
                _ => None,
            })
            .collect();
        // Spanned on the key, so a field with no `no_trim` (a number's, a
        // `bool`'s) is "no field `no_trim`" right there.
        if let Some(key) = &self.no_trim {
            sets.push(quote_spanned! { key.span()=> __f.no_trim = true; });
        }
        (!sets.is_empty()).then(|| quote_spanned! { span=> |__f| { #(#sets)* } })
    }

    /// Free `const _` assertions that the field at `place` can take what this
    /// body declares: one per table attribute (two for `required_true`),
    /// `min <= max` and `min_length <= max_length`, a `step` above zero and
    /// whole on an int field, whether the widget can render it (see
    /// `WidgetRef::checks`) and pass each attribute through (see
    /// `extends_checks`). Whether a bound fits the field's
    /// type is rustc's question, since `settings_tokens` assigns it to the
    /// field's own setting.
    ///
    /// Free const items rather than anything in `__paths_exist`, because only
    /// a free const item is evaluated by `cargo check` or when nothing calls
    /// it. `formoxus::field_kind` has the details. Each assertion is spanned
    /// onto the author's value, so the caret lands on `500` in
    /// `max_length: 500` rather than on the whole `form!`.
    ///
    /// A const panic takes a fixed `&'static str`, so the messages cannot
    /// name the field or the values; the span has to do that.
    ///
    /// `key` is the field's spec key, for a message that depends on how the
    /// path was written rather than on the field's type.
    pub(crate) fn type_checks(
        &self,
        model: &impl ToTokens,
        place: &TokenStream2,
        key: &str,
        path_span: Span,
        index: usize,
    ) -> TokenStream2 {
        let kinds = crate::form::widget::kinds();
        let shape = quote! { ::formoxus::field_kind::shape_of(|__m: &#model| &#place) };
        let takes = |span: Span, test: TokenStream2, message: &str| {
            quote_spanned! { span=>
                const _: () = ::core::assert!(#test, #message);
            }
        };
        let cast_lints = cast_lints();
        if let Some(named) = &self.field {
            return self.named_field_checks(named, &shape, key, path_span);
        }

        let mut checks = Vec::new();
        // One check per table attribute, asking the table whether its row's
        // `for:` covers the field. A quoted key is not in the table, so there
        // is nothing to ask.
        for (attr_id, parsed_attr) in &self.attrs.0 {
            let AttrId::Std(attr) = attr_id else { continue };
            let variant = Ident::new(attr.variant_name(), Span::call_site());
            let test = quote! {
                ::formoxus::field_kind::applies(#kinds, ::formoxus::attrs::Attr::#variant, #shape)
            };
            let span = parsed_attr.value_span();
            if *attr == Attr::RequiredTrue {
                // Two asserts, because a const panic takes one fixed message
                // and the two mistakes want different ones.
                // `required_is_not_optional` is `true` for a non-bool, so each
                // mistake reports once.
                let msg = "`required_true` applies only to a bool field, where it means the \
                    value must be true; every other field is already required unless its type \
                    is an `Option`";
                checks.push(takes(span, test, msg));
                let msg = "`required_true` cannot apply to an `Option<bool>`: an optional field \
                    may be left unanswered, so it cannot also be required to be true";
                checks.push(takes(
                    span,
                    quote!(::formoxus::field_kind::required_is_not_optional(#kinds, #shape)),
                    msg,
                ));
            } else {
                // Two asserts for the same reason: an enum is refused for its
                // own reasons, which the generic message does not give. Each
                // is `true` where the other one speaks.
                let is_enum = quote!(::formoxus::field_kind::is_enum(#kinds, #shape));
                let msg = format!(
                    "`{}` applies only to {}",
                    attr.variant_name().to_snake_case(),
                    field_types_phrase(*attr),
                );
                checks.push(takes(span, quote!(#is_enum || #test), &msg));
                checks.push(takes(
                    span,
                    quote!(!#is_enum || #test),
                    &enum_refusal(*attr),
                ));
            }
        }
        // Whether each bound fits the field's type is rustc's question now:
        // the settings closure types it as the field's own `T`, so `min: 300`
        // on a `u8` is its out-of-range error and `min: 2.5` its type error.
        // `as f64` on both sides is what lets `min: 3, max: 120.5` compare at
        // all.
        if let (Some(min), Some(max)) = (self.attrs.expr(Attr::Min), self.attrs.expr(Attr::Max)) {
            checks.push(quote_spanned! { max.span()=>
                #[allow(#cast_lints, clippy::assertions_on_constants)]
                const _: () = ::core::assert!(
                    ((#min) as f64) <= ((#max) as f64),
                    "`min` must not exceed `max`"
                );
            });
        }
        if let (Some(min), Some(max)) = (
            self.attrs.expr(Attr::MinLength),
            self.attrs.expr(Attr::MaxLength),
        ) {
            checks.push(quote_spanned! { max.span()=>
                #[allow(clippy::assertions_on_constants)]
                const _: () = ::core::assert!(
                    (#min) <= (#max),
                    "`min_length` must not exceed `max_length`"
                );
            });
        }
        // `step` is a pass-through attribute, not a setting, so nothing types
        // it as the field's `T` the way `min` is; a fractional one on an int
        // field is refused here instead. HTML ignores a step that is not
        // above zero, so that is refused too. `"any"` is not an `Expr`, so it
        // is never asked.
        if let Some(step) = self.attrs.expr(Attr::Step) {
            checks.push(quote_spanned! { step.span()=>
                #[allow(#cast_lints, clippy::assertions_on_constants)]
                const _: () = ::core::assert!(
                    ((#step) as f64) > 0.0,
                    "`step` must be greater than zero"
                );
            });
            checks.push(quote_spanned! { step.span()=>
                #[allow(#cast_lints, clippy::assertions_on_constants)]
                const _: () = ::core::assert!(
                    !::formoxus::field_kind::is_int(#kinds, #shape) || ((#step) as f64) % 1.0 == 0.0,
                    "`step` on an integer field must be a whole number"
                );
            });
        }
        checks.push(self.list_checks(&shape, key));
        checks.push(self.max_size_checks(&shape));
        checks.push(self.set_checks(&shape));
        checks.push(self.at_most_one_checks(&shape));
        checks.push(self.order_checks(&shape, path_span));
        checks.push(self.feedback_checks(&shape));
        checks.push(self.item_checks(&shape));
        checks.push(self.range_type_checks(&shape));
        checks.push(self.widget_checks(&shape, key, index));
        checks.push(self.listed_widget_checks(&shape, None, key, path_span));
        quote! { #(#checks)* }
    }
}

impl FieldBody {
    /// [`type_checks`](Self::type_checks) for a body with `field:`, where the
    /// named field's `KIND` answers what the path's type answers otherwise: a
    /// dev's field may read a struct from text, so the path's own type says
    /// nothing about what is typed. Whether each attribute applies, whether a
    /// `step` must be whole, and whether the widget renders the field all ask
    /// the `KIND`. Whether the widget can render an `Option` is still the
    /// path's question, and so is passing each attribute through. Everything
    /// else `type_checks` asks is about a key `named_field_refusals` refuses.
    fn named_field_checks(
        &self,
        named: &NamedField,
        shape: &TokenStream2,
        key: &str,
        path_span: Span,
    ) -> TokenStream2 {
        let kind = named.kind();
        let has_choices = named.has_choices();
        let cast_lints = cast_lints();
        let mut checks = Vec::new();
        for (attr_id, parsed_attr) in &self.attrs.0 {
            let AttrId::Std(attr) = attr_id else { continue };
            let variant = Ident::new(attr.variant_name(), Span::call_site());
            let message = format!(
                "`{}` applies only to {}, and the field `field:` names is not one",
                attr.variant_name().to_snake_case(),
                field_types_phrase(*attr),
            );
            checks.push(quote_spanned! { parsed_attr.value_span()=>
                const _: () = ::core::assert!(
                    ::formoxus::attrs::Attr::#variant.applies_to(#kind),
                    #message
                );
            });
        }
        if let Some(step) = self.attrs.expr(Attr::Step) {
            checks.push(quote_spanned! { step.span()=>
                #[allow(#cast_lints, clippy::assertions_on_constants)]
                const _: () = ::core::assert!(
                    ((#step) as f64) > 0.0,
                    "`step` must be greater than zero"
                );
            });
            checks.push(quote_spanned! { step.span()=>
                #[allow(#cast_lints, clippy::assertions_on_constants)]
                const _: () = ::core::assert!(
                    !::core::matches!(#kind, ::formoxus::attrs::FieldType::Int)
                        || ((#step) as f64) % 1.0 == 0.0,
                    "`step` on an integer field must be a whole number"
                );
            });
        }
        if let Some(widget) = &self.widget {
            checks.push(widget.named_field_checks(shape, &kind, &has_choices));
            checks.push(self.extends_checks(widget));
        }
        checks.push(self.listed_widget_checks(shape, Some(named), key, path_span));
        quote! { #(#checks)* }
    }

    /// With no `widget:`, the path still gets its type's widget from the
    /// `types!` list (decision AZ), which judged that widget against its own
    /// field and never saw this path. So, decision BA, free `const _`
    /// assertions, through the list's `WIDGETS`, that the list's widget can
    /// render what the path ended up with: the field `field:` names, and an
    /// `Option`. Each holds for a type the list gives no widget, and nothing
    /// is asked when the path names one. No `choices:` check: a listed type
    /// takes none (decision AT).
    ///
    /// Only for a path the `form!` names: a const fn cannot walk the model's
    /// fields, so a path it leaves out meets the list's widget only at build,
    /// in `LeafArgs::node`, as a hand-built spec does. So does a `field:`
    /// given a local ([`NamedField::is_a_local`]).
    fn listed_widget_checks(
        &self,
        shape: &TokenStream2,
        named: Option<&NamedField>,
        key: &str,
        path_span: Span,
    ) -> TokenStream2 {
        if self.widget.is_some() {
            return TokenStream2::new();
        }
        let fk = quote! { ::formoxus::field_kind };
        let widgets = quote! { <FormoxusTypes as ::formoxus::type_registry::TypeKinds>::WIDGETS };
        let optional = format!(
            "`{key}` is an `Option`, and the widget the `types!` list gives its type cannot \
             render an optional field: give `{key}` a `widget:` that can, such as `select`, \
             or list a widget for the type that can"
        );
        let mut checks = vec![quote_spanned! { path_span=>
            const _: () = ::core::assert!(
                #fk::listed_widget_is_optional_okay(#widgets, #shape),
                #optional
            );
        }];
        if let Some(named) = named.filter(|named| !named.is_a_local()) {
            let (kind, has_choices) = (named.kind(), named.has_choices());
            let message = format!(
                "the widget the `types!` list gives `{key}`'s type cannot render the field \
                 `field:` names: its `KIND` is not one that widget accepts. Give `{key}` a \
                 `widget:` that renders this field, or name a field the list's widget renders"
            );
            checks.push(quote_spanned! { named.expr.span()=>
                const _: () = ::core::assert!(
                    #fk::listed_widget_renders(#widgets, #shape, #kind, #has_choices),
                    #message
                );
            });
        }
        quote! { #(#checks)* }
    }

    /// The widget's own checks (`WidgetRef::checks`), whether it passes each
    /// attribute through (`extends_checks`), and whether it takes the
    /// `choices` written beside it. Nothing without a `widget:`.
    fn widget_checks(&self, shape: &TokenStream2, key: &str, index: usize) -> TokenStream2 {
        let Some(widget) = &self.widget else {
            return TokenStream2::new();
        };
        let mut checks = Vec::new();
        let marked_set = self.set.is_some();
        checks.push(widget.checks(
            shape,
            self.choices.as_ref().map(|(choices_key, _)| choices_key),
            marked_set,
            key,
            index,
        ));
        checks.push(self.extends_checks(widget));
        if let Some((choices_key, _)) = &self.choices {
            checks.push(widget.choices_check(choices_key, shape, marked_set));
        }
        quote! { #(#checks)* }
    }

    /// The one rule for `widget: range` that needs the field's type, which only
    /// rustc knows: a float range must be given `step:`, because a range steps
    /// by 1 unless told otherwise. The rest is `range_checks`, at parse time.
    /// Spanned on the widget's name.
    fn range_type_checks(&self, shape: &TokenStream2) -> TokenStream2 {
        let kinds = crate::form::widget::kinds();
        let Some(WidgetKind::Named {
            name,
            widget: WidgetName::RangeInput,
        }) = self.widget.as_ref().map(|w| &w.kind)
        else {
            return quote! {};
        };
        if self.attrs.0.contains_key(&AttrId::Std(Attr::Step)) {
            return quote! {};
        }
        quote_spanned! { name.span()=>
            const _: () = ::core::assert!(
                !::formoxus::field_kind::is_float(#kinds, #shape),
                "a float `range` needs `step:` — a range steps by 1 unless told otherwise, \
                 so without one it offers only whole numbers"
            );
        }
    }

    /// One `const _` assertion per key that only a list or set takes
    /// (`adder`, `min_items`, `max_items`): that the field is one. Spanned on
    /// the key.
    fn list_checks(&self, shape: &TokenStream2, key: &str) -> TokenStream2 {
        // A path ending in `[]` is every item, which is where a label for the
        // items goes, so putting the collection's key there too is the likely
        // mistake.
        // The path is known here, so only one message is ever emitted, unlike
        // `required_true`'s pair.
        let list_keys = self.adder.as_ref().map(|(key, _)| key).into_iter().chain(
            [&self.min_items, &self.max_items]
                .into_iter()
                .flatten()
                .map(|(key, _)| key),
        );
        let checks = list_keys.map(|list_key| {
            let message = if key.ends_with("[]") {
                format!(
                    "`{list_key}` applies only to list or set fields, and a path ending in \
                     `[]` is every ITEM of one: put it on the field's own path, without the `[]`"
                )
            } else {
                format!("`{list_key}` applies only to list or set fields")
            };
            quote_spanned! { list_key.span()=>
                const _: () = ::core::assert!(
                    ::formoxus::field_kind::is_list(#shape) || ::formoxus::field_kind::is_set(#shape),
                    #message
                );
            }
        });
        quote! { #(#checks)* }
    }

    /// `set`'s three `const _` assertions, spanned on the key: that the field
    /// is not already a set, that it is a list, and that a set can hold its
    /// items (`field_kind::is_list_of_set_items`): the items a `BTreeSet`
    /// field holds, structs included. Written so only the first that fails
    /// reports: a set passes the second and third, and a non-list the third.
    /// An item type with no default order also needs `sort_by`
    /// (`order_checks`), and one with a field formoxus cannot build is
    /// refused when the form is built, by the set's draft.
    fn set_checks(&self, shape: &TokenStream2) -> TokenStream2 {
        let kinds = crate::form::widget::kinds();
        let Some(set) = &self.set else {
            return TokenStream2::new();
        };
        let fk = quote! { ::formoxus::field_kind };
        quote_spanned! { set.span()=>
            const _: () = ::core::assert!(
                !#fk::is_set(#shape),
                "`set` is for a list field, and this one is already a set: leave `set` out"
            );
            const _: () = ::core::assert!(
                #fk::is_set(#shape) || #fk::is_list(#shape),
                "`set` applies only to list fields"
            );
            const _: () = ::core::assert!(
                !#fk::is_list(#shape) || #fk::is_list_of_set_items(#kinds, #shape),
                "`set` applies only to a list whose items a set can hold: a single value (a \
                 string, number, bool, enum without data, or a type the list holds) or a group \
                 of them (a struct, or an enum with data), but not an `Option`, a list or a set"
            );
        }
    }

    /// A literal `max_items: 1` on a list or set, spanned on that key: one
    /// that holds at most one item is not a collection. Exactly one
    /// (`min_items` at least 1) is the item type itself, and none or one is an
    /// `Option` of it. A field marked `set` is a set whatever its type, so it
    /// gets the set's message and never the list's.
    ///
    /// Literals only, as the `min > max` check above is: a `max_items: LIMIT`
    /// might be any expression, which a `const` cannot read, so a non-literal
    /// reaches the build's own panic instead (`refuse_at_most_one`).
    fn at_most_one_checks(&self, shape: &TokenStream2) -> TokenStream2 {
        let Some((max_key, max)) = &self.max_items else {
            return TokenStream2::new();
        };
        if int_literal(max) != Some(1) {
            return TokenStream2::new();
        }
        let exactly_one = match &self.min_items {
            None => false,
            Some((_, min)) => match int_literal(min) {
                Some(min) => min >= 1,
                None => return TokenStream2::new(),
            },
        };
        let message = |what: &str| {
            if exactly_one {
                format!(
                    "a {what} of exactly one item is one value, not a {what}: make the field \
                     the item's own type"
                )
            } else {
                format!(
                    "a {what} of at most one item is an optional value, not a {what}: make the \
                     field an `Option` of the item's type"
                )
            }
        };
        let set_message = format!(
            "{}, which a `select` or `radio_group` picks",
            message("set")
        );
        let list_message = message("list");
        let fk = quote! { ::formoxus::field_kind };
        let marked_set = self.set.is_some();
        quote_spanned! { max_key.span()=>
            #[allow(clippy::assertions_on_constants, clippy::nonminimal_bool)]
            const _: () = ::core::assert!(!(#marked_set || #fk::is_set(#shape)), #set_message);
            #[allow(clippy::assertions_on_constants, clippy::nonminimal_bool)]
            const _: () = ::core::assert!(#marked_set || !#fk::is_list(#shape), #list_message);
        }
    }

    /// The order's `const _` assertions. With `sort_by` and no `set`: that
    /// the field is not a list, spanned on the key, since a list's order is
    /// the user's. Anything else that is not a set is `field_kind::SetLike`'s
    /// error, and an order over the wrong type is rustc's, both from the
    /// builder call.
    ///
    /// Without `sort_by`: that a set's items have a default order, which only
    /// scalars and unit enums do, spanned on `set` if it is there and on the path otherwise.
    /// Beside `set`, asked only of a list of leaves, so a list `set` already
    /// refuses is not refused twice. A set field no `form!` names reaches only
    /// `SetOrder::default_for`'s panic.
    ///
    /// Each message is interpolated rather than written in the
    /// `quote_spanned!`, so it keeps the call site's span: on the path's span,
    /// clippy reads a field named `r#type` as a raw string literal.
    fn order_checks(&self, shape: &TokenStream2, path_span: Span) -> TokenStream2 {
        let kinds = crate::form::widget::kinds();
        let fk = quote! { ::formoxus::field_kind };
        match (&self.sort_by, &self.set) {
            (Some(_), Some(_)) => TokenStream2::new(),
            (Some(sort_by), None) => {
                let message = "`sort_by` on a list needs `set` beside it, since a list's order \
                               is the user's: write `set, sort_by: …`";
                quote_spanned! { sort_by.key.span()=>
                    const _: () = ::core::assert!(!#fk::is_list(#shape), #message);
                }
            }
            (None, set) => {
                let span = set.as_ref().map_or(path_span, Ident::span);
                let marked_set = set.is_some();
                let message = "this set's items have no default order (only strings, numbers, \
                               bools and enums without data have one): give it `sort_by: …`, which for an `Ord` \
                               type is `sort_by: Type::cmp`";
                // Asked only once `set`'s own checks pass, so a list `set`
                // refuses reports once, from `set`.
                let applies = if marked_set {
                    quote!(!#fk::is_list_of_set_items(#kinds, #shape) ||)
                } else {
                    TokenStream2::new()
                };
                quote_spanned! { span=>
                    const _: () = ::core::assert!(
                        #applies #fk::items_have_default_order(#shape, #marked_set),
                        #message
                    );
                }
            }
        }
    }

    /// `feedback`'s `const _` assertion, as `sort_by`'s: without `set`, that
    /// the field is not a list, spanned on the key. Anything else that is not
    /// a set is `field_kind::SetLike`'s error at the builder call, and a
    /// closure over the wrong item type is rustc's.
    fn feedback_checks(&self, shape: &TokenStream2) -> TokenStream2 {
        let (Some((key, _)), None) = (&self.feedback, &self.set) else {
            return TokenStream2::new();
        };
        let message = "`feedback` on a list needs `set` beside it, since only a set says what \
                       its edits did: write `set, feedback: …`";
        quote_spanned! { key.span()=>
            const _: () = ::core::assert!(!::formoxus::field_kind::is_list(#shape), #message);
        }
    }

    /// `item`'s two `const _` assertions, spanned on the key: that the field
    /// is a set, or a list `set` makes one. Written so only one reports: a
    /// list fails the first, anything else that is not a set the second.
    fn item_checks(&self, shape: &TokenStream2) -> TokenStream2 {
        let (Some((key, _)), None) = (&self.item, &self.set) else {
            return TokenStream2::new();
        };
        let fk = quote! { ::formoxus::field_kind };
        let on_a_list = "`item` on a list needs `set` beside it, since only a set shows its \
                         items as text: write `set, item: …`";
        let on_anything_else = "`item` applies only to set fields";
        quote_spanned! { key.span()=>
            const _: () = ::core::assert!(!#fk::is_list(#shape), #on_a_list);
            const _: () = ::core::assert!(
                #fk::is_list(#shape) || #fk::is_set(#shape),
                #on_anything_else
            );
        }
    }

    /// One `const _` assertion per attribute the widget must pass through:
    /// every table attribute but the validated ones, which are the field's
    /// settings and never reach the widget. Spanned on the key, since the
    /// value is not what is wrong.
    ///
    /// Only with a `widget:`. Without one the widget is
    /// `Field::default_widget`'s, chosen at run time, so there is no type here
    /// to ask; the table's `for:` check is what catches most of those.
    fn extends_checks(&self, widget: &WidgetRef) -> TokenStream2 {
        let ty = widget.type_tokens();
        let written = widget.written();
        let checks = self.attrs.0.iter().filter_map(|(attr_id, parsed_attr)| {
            let AttrId::Std(attr) = attr_id else {
                return None;
            };
            if attr.validated() {
                return None;
            }
            let variant = Ident::new(attr.variant_name(), Span::call_site());
            let msg = format!(
                "`{}` is not an attribute `{written}` passes through",
                attr.variant_name().to_snake_case(),
            );
            Some(quote_spanned! { parsed_attr.key_span=>
                const _: () = ::core::assert!(
                    <#ty as ::formoxus::widgets::Widget>::EXTENDS
                        .contains(::formoxus::attrs::Attr::#variant),
                    #msg
                );
            })
        });
        quote! { #(#checks)* }
    }
}

impl Parse for FieldBody {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        if !input.peek(syn::token::Brace) {
            return Err(input.error("expected a field specification surrounded by braces"));
        }
        let body;
        let braces = braced!(body in input);
        let mut fb = FieldBody::default();
        while !body.is_empty() {
            fb.parse_entry(&body)?;
            if body.peek(Token![,]) {
                body.parse::<Token![,]>()?;
            }
        }

        // Asks "were there any keys?" directly, which cannot go stale when a
        // key is added.
        if fb.is_empty() && fb.nested.is_empty() {
            return Err(syn::Error::new(braces.span.join(), "empty field body"));
        }
        fb.named_field_refusals()?;
        if let (Some((_, min)), Some((max_key, max))) = (&fb.min_items, &fb.max_items)
            && let (Some(min), Some(max)) = (int_literal(min), int_literal(max))
            && min > max
        {
            return Err(syn::Error::new(
                max_key.span(),
                format!("`max_items` is {max}, fewer than `min_items`, {min}"),
            ));
        }
        fb.range_checks()?;
        fb.accept_checks()?;
        fb.beside_widget_checks()?;
        if let (Some(_), Some(key)) = (&fb.choices, &fb.no_trim) {
            return Err(syn::Error::new(
                key.span(),
                "`no_trim` cannot be combined with `choices`: a choice's value is written by the \
                 control formoxus renders, and is already read exactly as sent",
            ));
        }
        if fb.choices.is_some()
            && let Some((AttrId::Std(attr), parsed)) =
                fb.attrs.0.iter().find(|(attr_id, _)| is_validated(attr_id))
        {
            return Err(syn::Error::new(
                parsed.key_span,
                format!(
                    "`choices` cannot be combined with other constraints (like `{}`), \
                    so you must make sure each choice meets these constraints yourself",
                    attr.variant_name().to_snake_case()
                ),
            ));
        }
        Ok(fb)
    }
}

impl FieldBody {
    /// One `key: value` (or bare flag) entry: `widget`, `label`, `help_text`, `validator`,
    /// `choices`, `field`, `adder`, `set`, `sort_by`, `feedback`, `item`, a table attribute by its
    /// `snake_case` variant name, or a quoted key passed through as written.
    fn parse_entry(&mut self, body: ParseStream<'_>) -> Result<()> {
        if starts_nested(body) {
            let path: SpecPath = body.parse()?;
            if !body.peek(Token![=>]) {
                return Err(body.error("Expected => after a field name"));
            }
            body.parse::<Token![=>]>()?;
            self.nested.push((path, body.parse()?));
            return Ok(());
        }
        if body.peek(LitStr) {
            let key: LitStr = body.parse()?;
            let id = AttrId::NonStd(quoted_key(&key)?);
            body.parse::<Token![:]>()?;
            let source = AttrSource::Expr(body.parse()?);
            return self.attrs.insert(id, key.span(), source);
        }

        // `parse_any`, so that `type:` reaches the "set by formoxus" message
        // instead of syn's "expected identifier".
        let key = Ident::parse_any(body)?;
        let name = key.to_string();
        match name.as_str() {
            "widget" | "label" | "help_text" | "validator" | "choices" | "adder" | "feedback"
            | "item" | "min_items" | "max_items" | "max_size" => self.parse_keyed(&key, body),
            "field" => {
                body.parse::<Token![:]>()?;
                if self.field.is_some() {
                    return Err(syn::Error::new_spanned(&key, "`field` is given twice"));
                }
                self.field = Some(NamedField::parse(key, body)?);
                Ok(())
            }
            "sort_by" => {
                body.parse::<Token![:]>()?;
                if self.sort_by.is_some() {
                    return Err(syn::Error::new_spanned(&key, "`sort_by` is given twice"));
                }
                self.sort_by = Some(SortBy::parse(key, body)?);
                Ok(())
            }
            // The bare flags: a key alone, kept for the span of what checks it.
            "set" | "no_trim" | "omit_value" => {
                if body.peek(Token![:]) {
                    return Err(flag_with_value(&key));
                }
                let flag = match name.as_str() {
                    "set" => &mut self.set,
                    "no_trim" => &mut self.no_trim,
                    _ => &mut self.omit_value,
                };
                if flag.is_some() {
                    return Err(syn::Error::new_spanned(
                        &key,
                        format!("`{name}` is given twice"),
                    ));
                }
                *flag = Some(key);
                Ok(())
            }
            _ => {
                let attr = table_key(&key)?;
                let source = parse_value(attr, &key, body)?;
                self.attrs.insert(AttrId::Std(attr), key.span(), source)
            }
        }
    }

    /// A `key: value` entry whose key is formoxus's own rather than an
    /// attribute's: `widget`, `label`, `help_text`, `validator`, `choices`,
    /// `adder`, `feedback`, `item`, `min_items`, `max_items` and `max_size`.
    /// Each may be given once.
    fn parse_keyed(&mut self, key: &Ident, body: ParseStream<'_>) -> Result<()> {
        let name = key.to_string();
        body.parse::<Token![:]>()?;
        let given_twice = || syn::Error::new_spanned(key, format!("`{name}` is given twice"));
        if name == "widget" {
            if self.widget.is_some() {
                return Err(given_twice());
            }
            self.widget = Some(body.parse()?);
        } else if name == "label" {
            if self.label.is_some() {
                return Err(given_twice());
            }
            self.label = Some(body.parse()?);
        } else if name == "help_text" {
            if self.help_text.is_some() {
                return Err(given_twice());
            }
            self.help_text = Some(body.parse()?);
        } else if name == "validator" {
            if self.validator.is_some() {
                return Err(given_twice());
            }
            self.validator = Some(body.parse()?);
        } else if name == "min_items" || name == "max_items" {
            let slot = if name == "min_items" {
                &mut self.min_items
            } else {
                &mut self.max_items
            };
            if slot.is_some() {
                return Err(given_twice());
            }
            *slot = Some((key.clone(), body.parse()?));
        } else if name == "max_size" {
            if self.max_size.is_some() {
                return Err(given_twice());
            }
            self.max_size = Some((key.clone(), body.parse()?));
        } else if name == "adder" {
            if self.adder.is_some() {
                return Err(given_twice());
            }
            self.adder = Some((key.clone(), body.parse()?));
        } else if name == "item" {
            if self.item.is_some() {
                return Err(given_twice());
            }
            self.item = Some((key.clone(), body.parse()?));
        } else if name == "feedback" {
            if self.feedback.is_some() {
                return Err(given_twice());
            }
            self.feedback = Some((key.clone(), body.parse()?));
        } else {
            assert!(name == "choices", "did you add another name to the match?");
            if self.choices.is_some() {
                return Err(given_twice());
            }
            self.choices = Some((key.clone(), body.parse()?));
        }
        Ok(())
    }

    /// A literal `accept:` parsed as the browser and `FileNode::validate` will
    /// read it, so a malformed list (`"pdf"`, `"image/"`, a duplicate) is an
    /// error on the string rather than a panic when the form is built. Any
    /// other expression is parsed at run time, by `file_tokens`' builder call.
    fn accept_checks(&self) -> Result<()> {
        let Some(Expr::Lit(ExprLit {
            lit: Lit::Str(list),
            ..
        })) = self.attrs.expr(Attr::Accept)
        else {
            return Ok(());
        };
        formoxus_spec::FileType::parse_list(&list.value())
            .map(|_| ())
            .map_err(|e| syn::Error::new(list.span(), format!("`accept`: {e}")))
    }

    /// A file field's two settings, as `FormSpec` builder calls:
    /// `with_max_size` for `max_size:` and `with_accept` for `accept:`. They
    /// are `FieldSpec`'s own fields, not a settings closure's, because a
    /// `FileUpload` is a `FileNode`, which no `field_for` builds.
    ///
    /// `accept:` is parsed again here, at run time, since only a literal was
    /// parsed by `accept_checks`; for a literal the `expect` cannot fire.
    pub(crate) fn file_tokens(&self, key: &TokenStream2) -> TokenStream2 {
        let max_size = self.max_size.as_ref().map(|(max_key, n)| {
            quote_spanned! { max_key.span()=> .with_max_size(#key, #n) }
        });
        let accept = self.attrs.expr(Attr::Accept).map(|list| {
            quote_spanned! { list.span()=>
                .with_accept(
                    #key,
                    ::formoxus::file::FileType::parse_list(&(#list))
                        .unwrap_or_else(|e| ::core::panic!("`accept`: {e}")),
                )
            }
        });
        quote! { #max_size #accept }
    }

    /// `max_size:`'s `const _` assertion, spanned on the key: that the field
    /// is a `FileUpload` (or an `Option` of one).
    fn max_size_checks(&self, shape: &TokenStream2) -> TokenStream2 {
        let Some((key, _)) = &self.max_size else {
            return TokenStream2::new();
        };
        quote_spanned! { key.span()=>
            const _: () = ::core::assert!(
                ::formoxus::field_kind::is_file(#shape),
                "`max_size` applies only to a FileUpload field"
            );
        }
    }

    /// What a `widget:` leaves nothing for (`WIDGETS_PLAN.md` decision H): a
    /// widget renders the whole field, so beside one, `adder:`, `item:` and
    /// `feedback:` would each do nothing. On a set that is because the widget
    /// replaces the set's body, adder, items and status region all; on any
    /// other field none of the three applies anyway. Reported at the key.
    fn beside_widget_checks(&self) -> Result<()> {
        if self.widget.is_none() {
            return Ok(());
        }
        let refusal = |key: &Ident, what: &str| {
            Err(syn::Error::new(
                key.span(),
                format!(
                    "`{key}` does nothing beside `widget:` — the widget renders the whole field, \
                     {what}"
                ),
            ))
        };
        if let Some((key, _)) = &self.adder {
            return refusal(key, "so there is no adder to replace");
        }
        if let Some((key, _)) = &self.item {
            return refusal(key, "so no item is shown on its own");
        }
        if let Some((key, _)) = &self.feedback {
            return refusal(
                key,
                "and a ticked box or a selected option announces its own change",
            );
        }
        Ok(())
    }

    /// What `field:` leaves nothing for, reported at the key that is refused.
    ///
    /// The named field is the whole leaf: it parses, checks and trims its own
    /// text. So a setting formoxus gives the DEFAULT field (`min:`, `no_trim`)
    /// has no field to go on, and neither has `choices:`, which picks a field
    /// of formoxus's own. And the path is one leaf, so a list's, a set's or a
    /// file's keys have nothing to apply to, nor has a path written inside
    /// its body.
    fn named_field_refusals(&self) -> Result<()> {
        let Some(named) = &self.field else {
            return Ok(());
        };
        let refuse = |span: Span, message: String| Err(syn::Error::new(span, message));
        let one_leaf = |key: &Ident, what: &str| {
            refuse(
                key.span(),
                format!(
                    "`{key}` cannot be combined with `field:`, which makes this path one leaf: \
                     there is no {what} for it to apply to"
                ),
            )
        };
        if let Some((key, _)) = &self.choices {
            return refuse(
                key.span(),
                "`choices` cannot be combined with `field:`: the named field decides which \
                 values it takes. To choose among a list with a field of your own, implement \
                 `formoxus::fields::ChoiceField` on it, holding the list; for a built-in type, \
                 drop `field:` and `choices` builds one"
                    .to_string(),
            );
        }
        for (attr_id, parsed) in &self.attrs.0 {
            match attr_id {
                AttrId::Std(Attr::Accept) => {
                    return refuse(
                        parsed.key_span,
                        "`accept` cannot be combined with `field:`, which makes this path one \
                         leaf: there is no file for it to apply to"
                            .to_string(),
                    );
                }
                AttrId::Std(attr) if attr.validated() => {
                    return refuse(
                        parsed.key_span,
                        format!(
                            "`{}` cannot be combined with `field:`: formoxus checks it as a \
                             setting of the default field, which the named field replaces, so \
                             give the setting to the field itself",
                            attr.variant_name().to_snake_case()
                        ),
                    );
                }
                _ => {}
            }
        }
        if let Some(key) = &self.no_trim {
            return refuse(
                key.span(),
                "`no_trim` cannot be combined with `field:`: whether the text is trimmed is \
                 the named field's own `trims`"
                    .to_string(),
            );
        }
        if let Some(key) = &self.set {
            return one_leaf(key, "list to render as a set");
        }
        if let Some(sort_by) = &self.sort_by {
            return one_leaf(&sort_by.key, "set");
        }
        let list_keys = [
            self.adder.as_ref().map(|(key, _)| key),
            self.item.as_ref().map(|(key, _)| key),
            self.feedback.as_ref().map(|(key, _)| key),
            self.min_items.as_ref().map(|(key, _)| key),
            self.max_items.as_ref().map(|(key, _)| key),
        ];
        if let Some(key) = list_keys.into_iter().flatten().next() {
            return one_leaf(key, "list or set");
        }
        if let Some((key, _)) = &self.max_size {
            return one_leaf(key, "file");
        }
        if let Some(widget) = &self.widget
            && let WidgetKind::Named { name, widget } = &widget.kind
        {
            if widget.renders_a_set() {
                return refuse(
                    name.span(),
                    format!("`{name}` renders a whole set, and `field:` makes this path one leaf"),
                );
            }
            if *widget == WidgetName::RangeInput {
                return refuse(
                    name.span(),
                    "`range` cannot be combined with `field:`: it needs `min:` and `max:`, \
                     which formoxus sets on the default field, and the named field replaces it"
                        .to_string(),
                );
            }
        }
        if !self.nested.is_empty() {
            return refuse(
                named.key.span(),
                "`field:` makes this path one leaf, so its body cannot hold a path below it"
                    .to_string(),
            );
        }
        Ok(())
    }

    /// What `widget: range` needs and what only it takes (`WIDGETS_PLAN.md`
    /// decisions A and B), checked at parse time because the macro can see
    /// both: the widget's name and which keys were written. A float range's
    /// `step:` is the one rule that needs the field's type, so it is a
    /// `const _` in `type_checks` instead.
    ///
    /// Then `omit_value` goes into the widget's props, where `RangeInput`
    /// reads it.
    fn range_checks(&mut self) -> Result<()> {
        let range_name = match self.widget.as_ref().map(|w| &w.kind) {
            Some(WidgetKind::Named {
                name,
                widget: WidgetName::RangeInput,
            }) => Some(name.clone()),
            _ => None,
        };
        if let Some(name) = &range_name {
            let missing: Vec<&str> = [(Attr::Min, "min"), (Attr::Max, "max")]
                .into_iter()
                .filter(|(attr, _)| self.attrs.expr(*attr).is_none())
                .map(|(_, key)| key)
                .collect();
            if !missing.is_empty() {
                let missing = missing
                    .iter()
                    .map(|key| format!("`{key}:`"))
                    .collect::<Vec<_>>()
                    .join(" or ");
                return Err(syn::Error::new(
                    name.span(),
                    format!(
                        "`range` needs both `min:` and `max:`, and this has no {missing} — a \
                         slider cannot show \"empty\", so an empty one starts halfway between \
                         them, where the browser draws it"
                    ),
                ));
            }
        }
        if let Some(key) = &self.omit_value {
            if range_name.is_none() {
                return Err(syn::Error::new(
                    key.span(),
                    "`omit_value` applies only to `widget: range`, whose `<output>` it leaves out",
                ));
            }
            let prop: syn::FieldValue = syn::parse_quote_spanned! { key.span()=> omit_value: true };
            self.widget
                .as_mut()
                .expect("a range was matched above")
                .props
                .push(prop);
        }
        Ok(())
    }

    /// Whether the body has no keys of its own. Nested entries are not its
    /// own: they are about other paths.
    pub(crate) fn is_empty(&self) -> bool {
        self.widget.is_none()
            && self.label.is_none()
            && self.help_text.is_none()
            && self.validator.is_none()
            && self.no_trim.is_none()
            && self.omit_value.is_none()
            && self.min_items.is_none()
            && self.max_items.is_none()
            && self.max_size.is_none()
            && self.attrs.0.is_empty()
            && self.choices.is_none()
            && self.field.is_none()
            && self.adder.is_none()
            && self.set.is_none()
            && self.sort_by.is_none()
            && self.feedback.is_none()
            && self.item.is_none()
    }
}

/// Whether the next entry in a body is a nested `path => { … }` rather than a
/// key.
///
/// A key is a name followed by `:`, or a bare flag followed by `,` or nothing,
/// and a quoted key is a string. A path is anything else a path can start
/// with: a `$` variant, a tuple index, or a name followed by what can follow
/// one in a path (`=>`, `.`, `?` or `[`). So a field named `widget` nests as
/// `widget => { … }` without being taken for the `widget:` key.
fn starts_nested(body: ParseStream<'_>) -> bool {
    body.peek(Token![$])
        || body.peek(syn::LitInt)
        || body.peek(syn::LitFloat)
        || (body.peek(Ident::peek_any)
            && (body.peek2(Token![=>])
                || body.peek2(Token![.])
                || body.peek2(Token![?])
                || body.peek2(syn::token::Bracket)))
}

/// The table attribute an identifier key names, or the error explaining why
/// it names none an author may write.
fn table_key(key: &Ident) -> Result<Attr> {
    let name = key.to_string();
    // The round trip is what makes the key exactly the `snake_case` variant
    // name: `MaxLength` comes back from `max_length`, but also from
    // `maxLength` or `Max_Length`, which are not keys.
    let attr = Attr::from_variant_name(&name.to_upper_camel_case())
        .filter(|attr| attr.variant_name().to_snake_case() == name);
    let Some(attr) = attr else {
        return Err(syn::Error::new_spanned(key, unknown_key(&name)));
    };
    if attr.owner() == Owner::Formoxus {
        return Err(syn::Error::new_spanned(key, owned(attr)));
    }
    Ok(attr)
}

/// A quoted key's attribute name, refused if the table knows it, because then
/// it has a key of its own, which is checked.
fn quoted_key(key: &LitStr) -> Result<String> {
    let name = key.value();
    match Attr::from_name(&name) {
        None => Ok(name),
        Some(attr) if attr.owner() == Owner::Formoxus => {
            Err(syn::Error::new_spanned(key, owned(attr)))
        }
        Some(attr) => Err(syn::Error::new_spanned(
            key,
            format!(
                "`\"{name}\"` is an attribute formoxus knows: write `{}:`, which is checked",
                attr.variant_name().to_snake_case()
            ),
        )),
    }
}

/// Parses the value an attribute's row asks for: an expression, a literal
/// pattern, nothing at all for a flag, or a bracketed list of strings.
///
/// **Why `Expr` for most and `LitStr` for a pattern.** A bound may be any
/// expression (`min: 13`, `min: MIN_AGE`, `min: 2 * N`), passed through as
/// written: `settings_tokens` assigns it to the field's setting, so the
/// field's own type types it. A pattern cannot be an expression: the macro
/// has to hand the string to `regress` to check it compiles, and only a
/// literal is readable at macro time. It also lands in
/// `StringField::pattern`, which holds a `&'static str`.
fn parse_value(attr: Attr, key: &Ident, body: ParseStream<'_>) -> Result<AttrSource> {
    if attr.attr_type() == AttrType::Flag {
        if body.peek(Token![:]) {
            return Err(flag_with_value(key));
        }
        return Ok(AttrSource::Flag);
    }
    body.parse::<Token![:]>()?;
    Ok(match attr.attr_type() {
        AttrType::String | AttrType::Int | AttrType::Bound => AttrSource::Expr(body.parse()?),
        AttrType::Step => step_value(body.parse()?)?,
        AttrType::Regex => AttrSource::Regex(checked_pattern(body.parse()?)?),
        AttrType::TokenList => {
            let empty = (attr == Attr::ClassPlus)
                .then_some("`class_plus` with an empty list should be omitted");
            AttrSource::List(class_list(body, empty)?)
        }
        AttrType::Declarations => {
            let list;
            braced!(list in body);
            let declarations = style_declarations(&list)?;
            if attr == Attr::StylePlus && declarations.is_empty() {
                return Err(list.error("`style_plus` with an empty block should be omitted"));
            }
            AttrSource::List(declarations)
        }
        AttrType::Flag => unreachable!("handled above"),
    })
}

/// The refusal for a flag written with a value, as `required_true: true`.
/// Shared by every flag, the table's and `set`, so each refuses a value in
/// the same words.
/// An integer literal's value, for a check that can be made only when both
/// sides are written out.
fn int_literal(expr: &Expr) -> Option<u64> {
    match expr {
        Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Int(int),
            ..
        }) => int.base10_parse().ok(),
        _ => None,
    }
}

fn flag_with_value(key: &Ident) -> syn::Error {
    syn::Error::new_spanned(
        key,
        format!("`{key}` is a flag: write it alone, with no `:` or value"),
    )
}

/// `[a, "b"]`: a bracketed list of class names, bare (`_` becomes `-`) or
/// quoted (verbatim). The one way `form!` writes classes, shared by a field's
/// `class:`/`class_plus:` and the form's `classes_plus:`.
///
/// `empty` is the error for an empty list where one means nothing, as on
/// `class_plus`; `None` where `[]` is meaningful, as on a replace, where it
/// clears.
pub(crate) fn class_list(input: ParseStream<'_>, empty: Option<&str>) -> Result<Vec<LitStr>> {
    let list;
    let brackets = bracketed!(list in input);
    let items = Punctuated::<CssClassName, Token![,]>::parse_terminated(&list)?;
    // On the brackets, not `list.error`: an empty buffer's error reads
    // "unexpected end of input, …" and points past the `]`.
    if let Some(message) = empty
        && items.is_empty()
    {
        return Err(syn::Error::new(brackets.span.join(), message));
    }
    Ok(items.into_iter().map(|ccn| ccn.0).collect())
}

struct CssClassName(LitStr);

impl Parse for CssClassName {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        css_name(
            input,
            "class name",
            " Separate classes need a comma between them.",
        )
        .map(CssClassName)
    }
}

/// A class name or a style property: quoted and verbatim, or bare with `_`
/// turned into `-`. `what` names it in the errors, and `hyphen_tail` ends the
/// hyphen error, where a class list has a second reading to cover.
fn css_name(input: ParseStream<'_>, what: &str, hyphen_tail: &str) -> Result<LitStr> {
    if input.peek(LitStr) {
        input.parse()
    } else if input.peek(Ident::peek_any) {
        let token = input.call(Ident::parse_any)?;
        let as_str = bare_css(&token);
        if input.peek(Token![-]) {
            return Err(hyphenated(&token, &as_str, input, what, hyphen_tail));
        }
        Ok(LitStr::new(&as_str, token.span()))
    } else if input.peek(Token![-]) {
        let (name, tokens) = hyphen_run(String::new(), TokenStream2::new(), input);
        Err(syn::Error::new_spanned(
            tokens,
            format!("a {what} starting with `-` must be quoted: `\"{name}\"`"),
        ))
    } else {
        Err(input.error(format!("expected {what}, either bare or quoted")))
    }
}

/// The one rule for a bare name: `_` becomes `-`.
fn bare_css(ident: &Ident) -> String {
    ident.unraw().to_string().replace('_', "-")
}

/// The error for a bare name with a `-` in it, as in `text-center`.
///
/// Whitespace is not a token, so `[text -mt-4]` (two classes, comma missing)
/// arrives exactly like `[text-mt-4]`. Rather than guess, a class list's
/// message reads right either way: the fix for one name, then a reminder
/// about commas (its `tail`). The underscore spelling is offered only when it
/// is an identifier (`text-1.5` has no bare form).
fn hyphenated(
    first: &Ident,
    first_name: &str,
    input: ParseStream<'_>,
    what: &str,
    tail: &str,
) -> syn::Error {
    let (name, tokens) = hyphen_run(first_name.to_string(), first.to_token_stream(), input);
    let bare = name.replace('-', "_");
    let fix = if syn::parse_str::<Ident>(&bare).is_ok() {
        format!("write `{bare}`, or quote it: `\"{name}\"`")
    } else {
        format!("quote it: `\"{name}\"`")
    };
    syn::Error::new_spanned(
        tokens,
        format!("`-` cannot appear in a bare {what}: {fix}.{tail}"),
    )
}

/// Reads `-part-part…` onto `name`, where a part is an identifier or a
/// number (`mt`, `4`, `2xl`), stopping at anything else. A `-` straight after
/// a `-` is read too, so `--gap` comes out whole. Returns the hyphenated name
/// and the tokens read, so the error can span all of them.
fn hyphen_run(
    mut name: String,
    mut tokens: TokenStream2,
    input: ParseStream<'_>,
) -> (String, TokenStream2) {
    while let Ok(dash) = input.parse::<Token![-]>() {
        name.push('-');
        dash.to_tokens(&mut tokens);
        if input.peek(Ident::peek_any) {
            let Ok(part) = input.call(Ident::parse_any) else {
                break;
            };
            name.push_str(&bare_css(&part));
            part.to_tokens(&mut tokens);
        } else if input.peek(syn::LitInt) || input.peek(syn::LitFloat) {
            let Ok(part) = input.parse::<syn::Lit>() else {
                break;
            };
            name.push_str(&part.to_token_stream().to_string());
            part.to_tokens(&mut tokens);
        } else if !input.peek(Token![-]) {
            break;
        }
    }
    (name, tokens)
}

/// One `property: value` in a `style:` block. `written` is the property as
/// the author wrote it (`font_size`, `"--gap"`), for messages that show
/// their own code.
struct StyleStatement {
    written: String,
    key: LitStr,
    value: LitStr,
}

/// A `style:` block's declarations, each written out whole
/// (`"font-size: 20px"`) and spanned on its property, so that a style list
/// and a class list are the same `AttrSource::List` from here on.
///
/// A loop rather than `Punctuated`: the missing-colon message depends on
/// whether a declaration came before, and the duplicate check on which did.
fn style_declarations(input: ParseStream<'_>) -> Result<Vec<LitStr>> {
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    while !input.is_empty() {
        let StyleStatement {
            written,
            key,
            value,
        } = style_statement(input, !out.is_empty())?;
        // CSS lets the last one win; a `form!` key given twice is an error,
        // and a property reads the same way.
        if seen.contains(&key.value()) {
            return Err(syn::Error::new(
                key.span(),
                format!("`{written}` is given twice"),
            ));
        }
        seen.push(key.value());
        out.push(LitStr::new(
            &format!("{}: {}", key.value(), value.value()),
            key.span(),
        ));
        if input.is_empty() {
            break;
        }
        input.parse::<Token![,]>()?;
    }
    Ok(out)
}

fn style_statement(input: ParseStream<'_>, after_another: bool) -> Result<StyleStatement> {
    let fork = input.fork();
    let written = match fork.call(Ident::parse_any) {
        Ok(ident) => ident.to_string(),
        Err(_) => fork
            .parse::<LitStr>()
            .map(|s| format!("\"{}\"", s.value()))
            .unwrap_or_default(),
    };
    let key = css_name(input, "style property", "")?;
    // `font_family: Inter, serif` ends the declaration at the comma, so
    // `serif` arrives as a property with no colon. Say so, on `serif`.
    if !input.peek(Token![:]) {
        let hint = if after_another {
            format!(". If `{written}` belongs to the value before it, quote that whole value")
        } else {
            String::new()
        };
        return Err(syn::Error::new(
            key.span(),
            format!("expected `:` after `{written}`{hint}"),
        ));
    }
    input.parse::<Token![:]>()?;
    let value = style_value(input, &written)?;
    Ok(StyleStatement {
        written,
        key,
        value,
    })
}

/// A quoted string, verbatim, or a run of bare items up to the next `,`,
/// joined with single spaces.
fn style_value(input: ParseStream<'_>, written: &str) -> Result<LitStr> {
    let span = input.span();
    if input.peek(LitStr) {
        let value: LitStr = input.parse()?;
        if !end_of_value(input) {
            return Err(not_whole(input, written, true));
        }
        return Ok(value);
    }
    let mut items = Vec::new();
    while !end_of_value(input) {
        items.push(style_item(input, written)?);
    }
    if items.is_empty() {
        return Err(syn::Error::new(span, format!("`{written}` needs a value")));
    }
    Ok(LitStr::new(&items.join(" "), span))
}

fn end_of_value(input: ParseStream<'_>) -> bool {
    input.is_empty() || input.peek(Token![,])
}

/// One bare item of a style value: a name, a number (`20px`, `-1px`, `50%`),
/// or a final `!important`. Anything else is an error asking for quotes.
fn style_item(input: ParseStream<'_>, written: &str) -> Result<String> {
    if input.peek(Token![-]) && (input.peek2(syn::LitInt) || input.peek2(syn::LitFloat)) {
        input.parse::<Token![-]>()?;
        return Ok(format!("-{}", css_number(input)?));
    }
    if input.peek(syn::LitInt) || input.peek(syn::LitFloat) {
        return css_number(input);
    }
    if input.peek(Ident::peek_any) {
        let token = input.call(Ident::parse_any)?;
        let as_str = bare_css(&token);
        // Only a `-` before a NAME joins it: `auto -1px` is two items.
        if input.peek(Token![-]) && input.peek2(Ident::peek_any) {
            return Err(hyphenated(&token, &as_str, input, "style value", ""));
        }
        return Ok(as_str);
    }
    if input.peek(Token![!]) {
        let bang: Token![!] = input.parse()?;
        return match input.call(Ident::parse_any) {
            Ok(word) if word == "important" && end_of_value(input) => Ok("!important".into()),
            Ok(word) if word == "important" => {
                Err(input.error("`!important` must come last in a value"))
            }
            _ => Err(syn::Error::new(bang.span(), quote_it(written))),
        };
    }
    Err(not_whole(input, written, false))
}

/// `20px`, `1.5rem`, `0`, with a `%` written straight after (`50%`) glued
/// on. A unit starting with `e` (`2em`) never gets here: Rust's lexer reads
/// it as an exponent and fails before the macro runs.
fn css_number(input: ParseStream<'_>) -> Result<String> {
    let lit: syn::Lit = input.parse()?;
    let mut number = lit.to_token_stream().to_string();
    if input.parse::<Option<Token![%]>>()?.is_some() {
        number.push('%');
    }
    Ok(number)
}

/// The error at a token a style value cannot take bare, or at whatever
/// follows a quoted value (`after_quoted`).
fn not_whole(input: ParseStream<'_>, written: &str, after_quoted: bool) -> syn::Error {
    if input.peek(Token![;]) {
        input.error("separate declarations with `,`, not `;`")
    } else if after_quoted || input.peek(LitStr) {
        input.error(format!(
            "a quoted value must be the whole value: `{written}: \"…\"`"
        ))
    } else {
        input.error(quote_it(written))
    }
}

fn quote_it(written: &str) -> String {
    format!("quote the whole value: `{written}: \"…\"`")
}

/// Checked here, while the macro parses, rather than in the const witness
/// with the other constraints: compiling a regex allocates, and const
/// evaluation cannot.
///
/// Bare, then wrapped, both with `v`, as HTML's "compiled pattern regular
/// expression" does: `a)|(b` fails alone but compiles as `^(?:a)|(b)$`, and a
/// browser ignores it, so we must reject it too.
fn checked_pattern(pattern: LitStr) -> Result<LitStr> {
    let patt_str = pattern.value();
    if let Err(e) = Regex::with_flags(&patt_str, "v")
        .and_then(|_| Regex::with_flags(&format!("^(?:{patt_str})$"), "v"))
    {
        return Err(syn::Error::new_spanned(
            pattern,
            format!("`pattern` is not a valid regular expression: {e}"),
        ));
    }
    Ok(pattern)
}

/// A `step`: `"any"`, or a number as any expression, which `Bound`'s `From`
/// impls then type. A string literal can only be `"any"`; one that is not
/// is refused here, at the literal, since `Bound` would only say that `&str`
/// does not convert.
fn step_value(value: Expr) -> Result<AttrSource> {
    match value {
        Expr::Lit(ExprLit {
            lit: Lit::Str(s), ..
        }) => {
            if s.value() == "any" {
                Ok(AttrSource::Any(s))
            } else {
                Err(syn::Error::new_spanned(
                    s,
                    "`step` takes a number or `\"any\"`; for a number, write it unquoted",
                ))
            }
        }
        value => Ok(AttrSource::Expr(Box::new(value))),
    }
}

/// The refusal for an attribute formoxus sets itself.
fn owned(attr: Attr) -> String {
    let hint = if attr == Attr::Required {
        " (it follows from the model's type); for a bool that must be ticked, write \
        `required_true`"
    } else {
        ""
    };
    format!(
        "`{}` is set by formoxus and cannot be given in `form!`{hint}",
        attr.name()
    )
}

/// Every identifier key a field body accepts: `widget`, `label`, `help_text`, `validator`,
/// `choices`, `field`, `adder`, `set`, `sort_by`, `feedback`, `item`, then each table
/// attribute an author may set, in table order.
pub(crate) fn legal_keys() -> Vec<String> {
    [
        "widget".to_string(),
        "label".to_string(),
        "help_text".to_string(),
        "validator".to_string(),
        "no_trim".to_string(),
        "omit_value".to_string(),
        "min_items".to_string(),
        "max_items".to_string(),
        "max_size".to_string(),
        "choices".to_string(),
        "field".to_string(),
        "adder".to_string(),
        "set".to_string(),
        "sort_by".to_string(),
        "feedback".to_string(),
        "item".to_string(),
    ]
    .into_iter()
    .chain(
        Attr::ALL
            .iter()
            .filter(|attr| attr.owner() != Owner::Formoxus)
            .map(|attr| attr.variant_name().to_snake_case()),
    )
    .collect()
}

/// The message for an identifier key that is not one: the HTML spelling of a
/// table attribute (only `maxlength` and `minlength` can be written as an
/// identifier and still differ from their key), a near miss, or else the
/// quoting rule.
///
/// No list of legal keys: with the ARIA rows it is about ninety long, and the
/// mistake it was guarding against, a custom attribute written bare, is
/// better answered by the rule itself.
fn unknown_key(name: &str) -> String {
    if let Some(attr) = Attr::from_name(name).filter(|attr| attr.owner() != Owner::Formoxus) {
        return format!(
            "unknown key `{name}`: write `{}`",
            attr.variant_name().to_snake_case()
        );
    }
    // A near miss is most likely a typo, so the full rule, whose example would
    // quote the typo, shrinks to a reminder.
    if let Some(near) = legal_keys()
        .into_iter()
        .filter(|k| edit_distance(name, k) <= 2)
        .min_by_key(|k| edit_distance(name, k))
    {
        return format!(
            "unknown key `{name}`. Did you mean `{near}`? (A custom attribute must be quoted.)"
        );
    }
    format!(
        "unknown key `{name}`. A standard HTML attribute is written unquoted, \
         in snake_case (`max_length`, `aria_label`); any other must be quoted \
         (`\"{}\": …`)",
        name.replace('_', "-")
    )
}

impl ParsedAttrs {
    /// Adds one attribute, refusing a key given twice and a replace/append
    /// pair (`class` with `class_plus`, `style` with `style_plus`).
    fn insert(&mut self, id: AttrId, key_span: Span, source: AttrSource) -> Result<()> {
        if let AttrId::Std(attr) = &id
            && let Some(other) = conflicting(*attr)
            && self.0.contains_key(&AttrId::Std(other))
        {
            let (replace, append) = if matches!(attr, Attr::Class | Attr::Style) {
                (*attr, other)
            } else {
                (other, *attr)
            };
            return Err(syn::Error::new(
                key_span,
                format!(
                    "`{}` and `{}` cannot both be given: `{0}` replaces formoxus's own, \
                    `{1}` adds to them",
                    replace.variant_name().to_snake_case(),
                    append.variant_name().to_snake_case(),
                ),
            ));
        }
        let written = match &id {
            AttrId::Std(attr) => attr.variant_name().to_snake_case(),
            AttrId::NonStd(name) => format!("\"{name}\""),
        };
        if self.0.insert(id, ParsedAttr { key_span, source }).is_some() {
            return Err(syn::Error::new(
                key_span,
                format!("`{written}` is given twice"),
            ));
        }
        Ok(())
    }
}

/// The attribute that may not appear alongside this one: each of `class` and
/// `style` either replaces formoxus's value or appends to it, never both.
fn conflicting(attr: Attr) -> Option<Attr> {
    match attr {
        Attr::Class => Some(Attr::ClassPlus),
        Attr::ClassPlus => Some(Attr::Class),
        Attr::Style => Some(Attr::StylePlus),
        Attr::StylePlus => Some(Attr::Style),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{AttrSource, FieldBody, legal_keys, parse_value, written_order};
    use crate::form::tests::{err_of, parse};
    use googletest::prelude::*;
    use quote::quote;
    use syn::Expr;

    // ── Field-body errors ─────────────────────────────────────────────────

    #[gtest]
    fn an_empty_field_body_is_rejected() {
        expect_that!(
            err_of(quote! { Source { notes => {} } }),
            contains_substring("empty field body")
        );
    }

    #[gtest]
    fn an_unknown_key_names_itself() {
        let msg = err_of(quote! { Source { notes => { contrl: textarea } } });
        expect_that!(msg, contains_substring("unknown key `contrl`"));
    }

    /// Worded to match the form-level message, so the same mistake reads the
    /// same at both levels.
    #[gtest]
    fn a_duplicate_key_is_rejected() {
        expect_that!(
            err_of(quote! { Source { notes => { label: "a", label: "b" } } }),
            contains_substring("`label` is given twice")
        );
    }

    /// One duplicate check covers every key, so this is not `label`'s test
    /// repeated — it is the evidence that a new key needs no new check.
    #[gtest]
    fn the_duplicate_check_covers_a_constraint_key_too() {
        expect_that!(
            err_of(quote! { Source { notes => { max_length: 1, max_length: 2 } } }),
            contains_substring("`max_length` is given twice")
        );
    }

    /// A label is any expression, not just a literal, so a shared const or a
    /// translation call works.
    /// `help_text:` expands as `label:` does: any expression a `&str` can be
    /// borrowed from, after the label's call.
    #[gtest]
    fn help_text_expands_to_with_help_text() {
        let spec = parse(quote! {
            Source { notes => { label: "Notes", help_text: NOTES_HELP } }
        })
        .unwrap();
        expect_that!(
            spec.expand().to_string(),
            contains_substring(
                ". with_label (& :: formoxus :: path :: ModelPath :: < Source > :: __new (\"notes\") , & \"Notes\") . with_help_text (& :: formoxus :: path :: ModelPath :: < Source > :: __new (\"notes\") , & NOTES_HELP)"
            )
        );
    }

    /// `validator:` expands to the check over the field's type, through the
    /// `?` of an `Option` field, so its check takes what the `Option` holds.
    #[gtest]
    fn a_validator_expands_through_the_option() {
        let spec = parse(quote! { Source { age? => { validator: must_be_adult } } }).unwrap();
        let out = spec.expand().to_string();
        expect_that!(
            out,
            contains_substring(
                ". with_field_validator (& :: formoxus :: path :: ModelPath :: < Source > :: __new (\"age\") ,"
            )
        );
        expect_that!(
            out,
            contains_substring(":: formoxus :: field_kind :: validator_for")
        );
        expect_that!(out, contains_substring(". validator (must_be_adult)"));
    }

    #[gtest]
    fn item_counts_expand_to_their_builders() {
        let spec = parse(quote! { Source { tags => { min_items: 1, max_items: LIMIT } } }).unwrap();
        let out = spec.expand().to_string();
        expect_that!(
            out,
            contains_substring(
                ". with_min_items (& :: formoxus :: path :: ModelPath :: < Source > :: __new (\"tags\") , 1)"
            )
        );
        expect_that!(
            out,
            contains_substring(
                ". with_max_items (& :: formoxus :: path :: ModelPath :: < Source > :: __new (\"tags\") , LIMIT)"
            )
        );
    }

    /// Written out on both sides, a minimum above the maximum is a mistake
    /// `form!` can see.
    #[gtest]
    fn crossed_item_counts_are_refused() {
        expect_that!(
            err_of(quote! { Source { tags => { min_items: 5, max_items: 2 } } }),
            contains_substring("`max_items` is 2, fewer than `min_items`, 5")
        );
    }

    #[gtest]
    fn an_item_count_given_twice_is_refused() {
        expect_that!(
            err_of(quote! { Source { tags => { max_items: 2, max_items: 3 } } }),
            contains_substring("`max_items` is given twice")
        );
    }

    /// `no_trim` is a setting on the field, so it rides `field_for`'s closure
    /// like `max_length` does.
    #[gtest]
    fn no_trim_expands_to_a_setting() {
        let spec = parse(quote! { Source { notes => { no_trim } } }).unwrap();
        let out = spec.expand().to_string();
        expect_that!(
            out,
            contains_substring(":: formoxus :: field_kind :: field_for")
        );
        expect_that!(out, contains_substring("__f . no_trim = true ;"));
    }

    #[gtest]
    fn no_trim_given_twice_is_refused() {
        expect_that!(
            err_of(quote! { Source { notes => { no_trim, no_trim } } }),
            contains_substring("`no_trim` is given twice")
        );
    }

    /// A flag, like `set`: it takes no value.
    #[gtest]
    fn no_trim_with_a_value_is_refused() {
        expect_that!(
            err_of(quote! { Source { notes => { no_trim: true } } }),
            contains_substring("no_trim")
        );
    }

    #[gtest]
    fn no_trim_beside_choices_is_refused() {
        expect_that!(
            err_of(quote! { Source { state => { choices: STATES, no_trim } } }),
            contains_substring("`no_trim` cannot be combined with `choices`")
        );
    }

    #[gtest]
    fn a_validator_given_twice_is_refused() {
        expect_that!(
            err_of(quote! { Source { notes => { validator: a, validator: b } } }),
            contains_substring("`validator` is given twice")
        );
    }

    #[gtest]
    fn help_text_given_twice_is_refused() {
        expect_that!(
            err_of(quote! { Source { notes => { help_text: "a", help_text: "b" } } }),
            contains_substring("`help_text` is given twice")
        );
    }

    #[gtest]
    fn a_label_may_be_any_expression() {
        let spec = parse(quote! { Source { notes => { label: NOTES_LABEL } } }).unwrap();
        expect_that!(
            spec.expand().to_string(),
            contains_substring(
                ". with_label (& :: formoxus :: path :: ModelPath :: < Source > :: __new (\"notes\") , & NOTES_LABEL)"
            )
        );
    }

    #[gtest]
    fn a_field_body_must_be_braced() {
        expect_that!(
            err_of(quote! { Source { notes => textarea } }),
            contains_substring("braces")
        );
    }

    // ── The keys are the table ───────────────────────────────────────────

    /// Not a drift guard — the keys come from the table, so they cannot
    /// drift. What this earns is the parsing by `attr_type()`: it proves each
    /// key accepts the shape of value someone will actually write. `pattern:
    /// "x"` passing is the evidence that `LitStr` was the right choice there,
    /// and a bare `required_true` that a flag takes no value.
    #[gtest]
    fn every_legal_key_parses() {
        for key in legal_keys() {
            let ident = syn::Ident::new(&key, proc_macro2::Span::call_site());
            let entry = match key.as_str() {
                "widget" => quote!(#ident: textarea),
                "label" => quote!(#ident: "A label"),
                "help_text" => quote!(#ident: "A hint"),
                "validator" => quote!(#ident: no_rust_please),
                "choices" => quote!(#ident: STATES),
                "field" => quote!(#ident: SpanField),
                "adder" => quote!(#ident: SearchToAdd),
                "set" | "no_trim" => quote!(#ident),
                // Only on a `range`, which needs its bounds.
                "omit_value" => quote!(widget: range, min: 0, max: 10, #ident),
                "min_items" | "max_items" => quote!(#ident: 2),
                "max_size" => quote!(#ident: 2_000_000),
                // A literal `accept` is parsed, so `"x"` would be refused.
                "accept" => quote!(#ident: ".pdf"),
                "sort_by" => quote!(#ident: String::cmp),
                "feedback" => quote!(#ident: |_| None),
                "item" => quote!(#ident: TagChip),
                _ => {
                    let attr = formoxus_spec::Attr::ALL
                        .iter()
                        .find(|a| heck::ToSnakeCase::to_snake_case(a.variant_name()) == key)
                        .unwrap();
                    match attr.attr_type() {
                        formoxus_spec::AttrType::Flag => quote!(#ident),
                        formoxus_spec::AttrType::String | formoxus_spec::AttrType::Regex => {
                            quote!(#ident: "x")
                        }
                        formoxus_spec::AttrType::Int
                        | formoxus_spec::AttrType::Bound
                        | formoxus_spec::AttrType::Step => quote!(#ident: 1),
                        formoxus_spec::AttrType::TokenList => quote!(#ident: [x, "y"]),
                        formoxus_spec::AttrType::Declarations => quote!(#ident: { x: y }),
                    }
                }
            };
            let parsed = parse(quote! { Source { notes => { #entry } } });
            expect_that!(
                parsed.is_ok(),
                eq(true),
                "`{key}` should be an accepted key: {:?}",
                parsed.err()
            );
        }
    }

    /// The only two attributes whose HTML name is an identifier other than
    /// their key, so the only two this branch can ever fire for.
    #[gtest]
    fn the_html_spelling_of_a_key_gets_the_form_spelling() {
        for (html, key) in [("maxlength", "max_length"), ("minlength", "min_length")] {
            let ident = syn::Ident::new(html, proc_macro2::Span::call_site());
            expect_that!(
                err_of(quote! { Source { notes => { #ident: 3 } } }),
                eq(&format!("unknown key `{html}`: write `{key}`"))
            );
        }
    }

    #[gtest]
    fn a_near_miss_suggests_the_key_it_missed() {
        expect_that!(
            err_of(quote! { Source { notes => { max_lenght: 3 } } }),
            eq("unknown key `max_lenght`. Did you mean `max_length`? \
                (A custom attribute must be quoted.)")
        );
    }

    /// No list of every key: the rule answers the likelier mistake, a custom
    /// attribute written bare, and its example is the author's own name,
    /// hyphenated the way HTML would write it.
    #[gtest]
    fn an_unknown_key_gets_the_quoting_rule() {
        let msg = err_of(quote! { Source { notes => { hx_get: "/x" } } });
        expect_that!(msg, contains_substring("any other must be quoted"));
        expect_that!(msg, contains_substring("`\"hx-get\": …`"));
        expect_that!(msg, not(contains_substring("Did you mean")));
        expect_that!(msg, not(contains_substring("aria_valuetext")));
    }

    // ── Class lists ──────────────────────────────────────────────────────

    /// What a list attribute's value parses to, or the error's message.
    fn list_value(
        attr: formoxus_spec::Attr,
        value: &proc_macro2::TokenStream,
    ) -> std::result::Result<Vec<String>, String> {
        use syn::parse::Parser;
        let key = syn::Ident::new(
            &heck::ToSnakeCase::to_snake_case(attr.variant_name()),
            proc_macro2::Span::call_site(),
        );
        let parser = |input: syn::parse::ParseStream<'_>| parse_value(attr, &key, input);
        match parser.parse2(quote!(: #value)) {
            Ok(AttrSource::List(items)) => Ok(items.iter().map(syn::LitStr::value).collect()),
            Ok(other) => panic!("{attr:?} parsed as {other:?}"),
            Err(e) => Err(e.to_string()),
        }
    }

    fn class_names(value: &proc_macro2::TokenStream) -> std::result::Result<Vec<String>, String> {
        list_value(formoxus_spec::Attr::ClassPlus, value)
    }

    fn style(value: &proc_macro2::TokenStream) -> std::result::Result<Vec<String>, String> {
        list_value(formoxus_spec::Attr::Style, value)
    }

    /// One rule: bare names turn `_` into `-`; quoted names are verbatim.
    /// Keywords and raw identifiers are names like any other.
    #[gtest]
    fn a_class_list_takes_bare_and_quoted_names() {
        expect_that!(
            class_names(&quote!([dark, my_class, "real_underscore", static, r#type,])),
            ok(elements_are![
                eq("dark"),
                eq("my-class"),
                eq("real_underscore"),
                eq("static"),
                eq("type")
            ])
        );
    }

    #[gtest]
    fn a_hyphenated_bare_class_gets_both_spellings() {
        expect_that!(
            class_names(&quote!([text - center])),
            err(eq(
                "`-` cannot appear in a bare class name: write `text_center`, \
                    or quote it: `\"text-center\"`. Separate classes need a comma \
                    between them."
            ))
        );
    }

    /// Whitespace is not a token, so a missing comma before `-mt-4` looks
    /// exactly like one name. The comma reminder is what covers this reading.
    #[gtest]
    fn a_missing_comma_reads_like_one_hyphenated_name() {
        expect_that!(
            class_names(&quote!([text - mt - 4])),
            err(all![
                contains_substring("write `text_mt_4`"),
                contains_substring("Separate classes need a comma")
            ])
        );
    }

    /// `2xl` is one token, a number with the suffix `xl`.
    #[gtest]
    fn a_hyphen_run_takes_numbers() {
        expect_that!(
            class_names(&quote!([text - 2xl])),
            err(contains_substring(
                "write `text_2xl`, or quote it: `\"text-2xl\"`"
            ))
        );
    }

    /// The bare-name rule holds past the first `-` too, so the two suggested
    /// spellings name the same class.
    #[gtest]
    fn both_spellings_name_the_same_class() {
        expect_that!(
            class_names(&quote!([text - my_size])),
            err(contains_substring(
                "write `text_my_size`, or quote it: `\"text-my-size\"`"
            ))
        );
    }

    #[gtest]
    fn a_name_with_no_bare_spelling_is_only_offered_quoted() {
        expect_that!(
            class_names(&quote!([text - 1.5])),
            err(all![
                contains_substring("quote it: `\"text-1.5\"`"),
                not(contains_substring("write `"))
            ])
        );
    }

    /// Tailwind's negative utilities. Unambiguous, unlike a `-` after a name.
    #[gtest]
    fn a_class_starting_with_a_hyphen_must_be_quoted() {
        expect_that!(
            class_names(&quote!([text, -mt - 4])),
            err(eq(
                "a class name starting with `-` must be quoted: `\"-mt-4\"`"
            ))
        );
    }

    #[gtest]
    fn a_class_list_refuses_anything_else() {
        expect_that!(
            class_names(&quote!([1])),
            err(eq("expected class name, either bare or quoted"))
        );
    }

    /// `class: []` is legal (it strips formoxus's classes); the `_plus`
    /// forms with nothing in them do nothing, so they are refused.
    #[gtest]
    fn an_empty_plus_list_is_refused() {
        expect_that!(
            class_names(&quote!([])),
            err(contains_substring(
                "`class_plus` with an empty list should be omitted"
            ))
        );
        expect_that!(
            list_value(formoxus_spec::Attr::StylePlus, &quote!({})),
            err(contains_substring(
                "`style_plus` with an empty block should be omitted"
            ))
        );
        expect_that!(
            list_value(formoxus_spec::Attr::Class, &quote!([])),
            ok(len(eq(0)))
        );
    }

    // ── Style blocks ─────────────────────────────────────────────────────

    /// Every bare form at once. Each declaration is written out whole, so a
    /// style list and a class list are the same `AttrSource::List`.
    #[gtest]
    fn a_style_block_takes_bare_and_quoted_values() {
        expect_that!(
            style(&quote!({
                color: red,
                font_size: 20px,
                justify_content: space_between,
                position: static,
                margin: -1px 0,
                width: 50%,
                line_height: 1.5,
                border: 1px solid black,
                display: none !important,
                font_family: "'Inter', sans-serif",
                "--gap": "4px",
            })),
            ok(elements_are![
                eq("color: red"),
                eq("font-size: 20px"),
                eq("justify-content: space-between"),
                eq("position: static"),
                eq("margin: -1px 0"),
                eq("width: 50%"),
                eq("line-height: 1.5"),
                eq("border: 1px solid black"),
                eq("display: none !important"),
                eq("font-family: 'Inter', sans-serif"),
                eq("--gap: 4px")
            ])
        );
    }

    /// Only a `-` before a NAME joins it to the name before; before a number
    /// it starts a negative one.
    #[gtest]
    fn a_name_then_a_negative_number_is_two_items() {
        expect_that!(
            style(&quote!({ margin: auto -1px })),
            ok(elements_are![eq("margin: auto -1px")])
        );
    }

    #[gtest]
    fn a_hyphenated_bare_property_gets_both_spellings() {
        expect_that!(
            style(&quote!({ font-size: 20px })),
            err(eq(
                "`-` cannot appear in a bare style property: write `font_size`, \
                    or quote it: `\"font-size\"`."
            ))
        );
    }

    /// Custom properties and vendor prefixes, with `--` read whole.
    #[gtest]
    fn a_property_starting_with_a_hyphen_must_be_quoted() {
        expect_that!(
            style(&quote!({ --gap: 4px })),
            err(eq(
                "a style property starting with `-` must be quoted: `\"--gap\"`"
            ))
        );
        expect_that!(
            style(&quote!({ -webkit-appearance: none })),
            err(eq(
                "a style property starting with `-` must be quoted: `\"-webkit-appearance\"`"
            ))
        );
    }

    #[gtest]
    fn a_hyphenated_bare_value_gets_both_spellings() {
        expect_that!(
            style(&quote!({ justify_content: space-between })),
            err(eq(
                "`-` cannot appear in a bare style value: write `space_between`, \
                    or quote it: `\"space-between\"`."
            ))
        );
    }

    /// The likeliest way to hit a missing colon: a comma inside a value ends
    /// the declaration, so the rest reads as the next property.
    #[gtest]
    fn a_comma_inside_a_value_says_to_quote_it() {
        expect_that!(
            style(&quote!({ font_family: Inter, serif })),
            err(eq(
                "expected `:` after `serif`. If `serif` belongs to the value \
                    before it, quote that whole value"
            ))
        );
    }

    /// With no declaration before it, there is no value it could belong to.
    #[gtest]
    fn a_first_property_without_a_colon_gets_no_comma_hint() {
        expect_that!(
            style(&quote!({ color red })),
            err(eq("expected `:` after `color`"))
        );
    }

    #[gtest]
    fn a_property_given_twice_is_refused() {
        expect_that!(
            style(&quote!({ color: red, font_size: 2px, color: blue })),
            err(eq("`color` is given twice"))
        );
    }

    /// Two spellings of one property are still one property.
    #[gtest]
    fn a_property_given_twice_is_refused_across_spellings() {
        expect_that!(
            style(&quote!({ font_size: 2px, "font-size": 3px })),
            err(eq("`\"font-size\"` is given twice"))
        );
    }

    #[gtest]
    fn what_a_bare_value_cannot_hold_must_be_quoted() {
        // `#fff` built from a string: inside `quote!`, `#fff` interpolates.
        let hex: proc_macro2::TokenStream = "#fff".parse().unwrap();
        for value in [hex, quote!(rgb(0, 0, 0)), quote!(12px / 1.5)] {
            expect_that!(
                style(&quote!({ color: #value })),
                err(eq("quote the whole value: `color: \"…\"`")),
                "{value}"
            );
        }
    }

    #[gtest]
    fn a_quoted_value_must_be_the_whole_value() {
        for value in [quote!(Inter "x"), quote!("Inter" serif)] {
            expect_that!(
                style(&quote!({ font_family: #value })),
                err(eq(
                    "a quoted value must be the whole value: `font_family: \"…\"`"
                )),
                "{value}"
            );
        }
    }

    #[gtest]
    fn important_must_come_last() {
        expect_that!(
            style(&quote!({ color: red !important blue })),
            err(eq("`!important` must come last in a value"))
        );
        expect_that!(
            style(&quote!({ color: red !imp })),
            err(eq("quote the whole value: `color: \"…\"`"))
        );
    }

    /// CSS habit.
    #[gtest]
    fn a_semicolon_gets_told_to_be_a_comma() {
        for value in [
            quote!({ color: red; width: 2px }),
            quote!({ color: "red"; }),
        ] {
            expect_that!(
                style(&value),
                err(eq("separate declarations with `,`, not `;`")),
                "{value}"
            );
        }
    }

    #[gtest]
    fn a_property_needs_a_value() {
        expect_that!(
            style(&quote!({ color: , width: 2px })),
            err(eq("`color` needs a value"))
        );
    }

    // ── Constraints reach the expansion ──────────────────────────────────

    /// The validated keys become the field's settings: ONE `with_node`, whose
    /// closure assigns each, in the order written. None of them is an
    /// attribute any more, so no `with_attrs` call is emitted.
    #[gtest]
    fn validated_keys_become_one_with_node_call() {
        let spec = parse(quote! {
            Source { notes => { min_length: 3, max_length: 500, pattern: "\\w+" } }
        })
        .unwrap();
        let tokens = spec.expand().to_string();

        expect_that!(tokens.matches("with_node").count(), eq(1));
        expect_that!(tokens.matches("with_attrs").count(), eq(0));
        expect_that!(
            tokens,
            contains_substring(":: formoxus :: field_kind :: field_for")
        );
        expect_that!(
            tokens,
            contains_substring("__f . min_length = :: core :: option :: Option :: Some (3) ;")
        );
        expect_that!(
            tokens,
            contains_substring("__f . max_length = :: core :: option :: Option :: Some (500) ;")
        );
        expect_that!(tokens, contains_substring("__f . pattern ="));
    }

    /// A field with both kinds splits: its settings go to `with_node`, and the
    /// attributes that only render go to `with_attrs`, without the settings.
    #[gtest]
    fn settings_and_render_only_attributes_split() {
        let spec = parse(quote! {
            Source { zip => { pattern: "[0-9]+", placeholder: "12345" } }
        })
        .unwrap();
        let tokens = spec.expand().to_string();
        expect_that!(tokens.matches("with_node").count(), eq(1));
        expect_that!(tokens.matches("with_attrs").count(), eq(1));
        // `Attr :: Pattern` also appears in the `applies` const checks, so only
        // the `with_attrs` call, which comes last, is searched.
        let attrs_call = &tokens[tokens.find("with_attrs").expect("one `with_attrs`")..];
        expect_that!(attrs_call, contains_substring("Attr :: Placeholder"));
        expect_that!(attrs_call, not(contains_substring("Attr :: Pattern")));
    }

    /// A bound is assigned as written. The field the model's type picks gives
    /// it its type, so `13` is a `u8` on a `u8` field and `120.5` refuses one;
    /// the macro never inspects the token.
    #[gtest]
    fn a_bound_is_assigned_as_written() {
        let spec = parse(quote! { Source { age => { min: 13, max: 120.5 } } }).unwrap();
        let tokens = spec.expand().to_string();
        expect_that!(
            tokens,
            contains_substring("__f . min = :: core :: option :: Option :: Some (13) ;")
        );
        expect_that!(
            tokens,
            contains_substring("__f . max = :: core :: option :: Option :: Some (120.5) ;")
        );
    }

    /// An expression, not just a literal — the reason these are held as `Expr`.
    #[gtest]
    fn a_bound_may_be_any_expression() {
        let spec = parse(quote! { Source { age => { min: MIN_AGE, max: 2 * LIMIT } } }).unwrap();
        let tokens = spec.expand().to_string();
        expect_that!(tokens, contains_substring("MIN_AGE"));
        expect_that!(tokens, contains_substring("2 * LIMIT"));
    }

    /// `required_true` is a flag, so its setting is a plain `true`.
    #[gtest]
    fn required_true_becomes_a_setting() {
        let spec = parse(quote! { Source { agreed => { required_true } } }).unwrap();
        let tokens = spec.expand().to_string();
        expect_that!(tokens.matches("with_attrs").count(), eq(0));
        expect_that!(tokens, contains_substring("__f . required_true = true ;"));
    }

    /// A flag is written bare. Its presence is the whole value, so there is
    /// no `false` to write and nothing for `true` to add.
    #[gtest]
    fn a_flag_takes_no_value() {
        expect_that!(
            err_of(quote! { Source { agreed => { required_true: true } } }),
            contains_substring("`required_true` is a flag: write it alone")
        );
    }

    /// Presence comes from the model's type alone, so `required` is
    /// formoxus's. The old spelling of "must be ticked" was `required: true`,
    /// so the refusal points at the new one.
    #[gtest]
    fn presence_required_is_owned_and_points_at_required_true() {
        let msg = err_of(quote! { Source { agreed => { required: true } } });
        expect_that!(msg, contains_substring("`required` is set by formoxus"));
        expect_that!(msg, contains_substring("write `required_true`"));
    }

    // ── item ─────────────────────────────────────────────────────────────

    /// The component goes into an `ItemView` on the set's own path, and, like
    /// `adder`, may be named by a path.
    #[gtest]
    fn item_becomes_a_builder_call() {
        let spec = parse(quote! { Source { tags => { item: ui::TagChip } } }).unwrap();
        expect_that!(
            spec.expand().to_string(),
            contains_substring(
                ". with_item_view (& :: formoxus :: path :: ModelPath :: < Source > :: __new (\"tags\") , :: formoxus :: widgets :: ItemView (ui :: TagChip))"
            )
        );
    }

    /// After `.treat_as_set`, whose run-time check `with_item_view` relies on
    /// for a `Vec`.
    #[gtest]
    fn item_comes_after_set() {
        let spec = parse(quote! { Source { tags => { item: TagChip, set } } }).unwrap();
        let tokens = spec.expand().to_string();
        let set = tokens.find(". treat_as_set").expect("set is emitted");
        let item = tokens.find(". with_item_view").expect("item is emitted");
        expect_that!(item, gt(set));
    }

    /// Without `set`, two checks: a list needs `set`, and anything else must
    /// be a set.
    #[gtest]
    fn item_asks_whether_the_field_is_a_set() {
        let spec = parse(quote! { Source { tags => { item: TagChip } } }).unwrap();
        let tokens = spec.expand().to_string();
        expect_that!(
            tokens,
            contains_substring("`item` on a list needs `set` beside it")
        );
        expect_that!(
            tokens,
            contains_substring("`item` applies only to set fields")
        );
    }

    /// With `set`, `set`'s own checks say whether the field can be one.
    #[gtest]
    fn item_beside_set_has_no_checks_of_its_own() {
        let spec = parse(quote! { Source { tags => { set, item: TagChip } } }).unwrap();
        expect_that!(spec.expand().to_string(), not(contains_substring("`item`")));
    }

    #[gtest]
    fn item_given_twice_is_refused() {
        let msg = err_of(quote! { Source { tags => { item: A, item: B } } });
        expect_that!(msg, contains_substring("`item` is given twice"));
    }

    // ── adder ────────────────────────────────────────────────────────────

    /// The component goes into an `ItemAdder` on the list's own path. A path,
    /// not just a name, so an adder from another crate can be named.
    #[gtest]
    fn adder_becomes_a_builder_call() {
        let spec = parse(quote! { Source { answers => { adder: ui::SearchToAdd } } }).unwrap();
        expect_that!(
            spec.expand().to_string(),
            contains_substring(
                ". with_adder (& :: formoxus :: path :: ModelPath :: < Source > :: __new (\"answers\") , :: formoxus :: widgets :: ItemAdder (ui :: SearchToAdd))"
            )
        );
    }

    /// `rows[]` is every item of the outer list, which for a `Vec<Vec<_>>` is
    /// each inner list: the key the spec gets is the path as written.
    #[gtest]
    fn adder_on_every_item_keeps_the_items_path() {
        let spec = parse(quote! { Source { rows[] => { adder: SearchToAdd } } }).unwrap();
        expect_that!(
            spec.expand().to_string(),
            contains_substring(
                ". with_adder (& :: formoxus :: path :: ModelPath :: < Source > :: __new (\"rows[]\")"
            )
        );
    }

    #[gtest]
    fn adder_asks_whether_the_field_is_a_list_or_set() {
        let spec = parse(quote! { Source { answers => { adder: SearchToAdd } } }).unwrap();
        let tokens = spec.expand().to_string();
        expect_that!(tokens, contains_substring("field_kind :: is_list"));
        expect_that!(tokens, contains_substring("field_kind :: is_set"));
        expect_that!(
            tokens,
            contains_substring("`adder` applies only to list or set fields")
        );
    }

    /// On `x[]`, the likely mistake is putting it with the items' label, so
    /// the refusal says where it goes instead. Only that message: the path is
    /// known at expansion, so the plain one is not emitted beside it.
    #[gtest]
    fn adder_on_every_item_says_to_drop_the_brackets() {
        let spec = parse(quote! { Source { answers[] => { adder: SearchToAdd } } }).unwrap();
        let tokens = spec.expand().to_string();
        expect_that!(
            tokens,
            contains_substring(
                "`adder` applies only to list or set fields, and a path ending in `[]` is every ITEM"
            )
        );
        expect_that!(
            tokens,
            not(contains_substring(
                "\"`adder` applies only to list or set fields\""
            ))
        );
    }

    /// Not a flag: an adder names a component.
    #[gtest]
    fn adder_needs_a_component() {
        expect_that!(
            err_of(quote! { Source { answers => { adder } } }),
            contains_substring("expected `:`")
        );
    }

    #[gtest]
    fn adder_given_twice_is_rejected() {
        expect_that!(
            err_of(quote! { Source { answers => { adder: A, adder: B } } }),
            eq("`adder` is given twice")
        );
    }

    /// In `legal_keys`, so a near miss is suggested like any other key.
    #[gtest]
    fn a_near_miss_of_adder_suggests_it() {
        expect_that!(
            err_of(quote! { Source { answers => { addder: SearchToAdd } } }),
            contains_substring("Did you mean `adder`?")
        );
    }

    // ── `set` ────────────────────────────────────────────────────────────

    #[gtest]
    fn set_is_a_bare_flag() {
        let body: FieldBody = syn::parse2(quote! { { set } }).unwrap();
        expect_that!(body.set, some(anything()));
    }

    #[gtest]
    fn set_with_a_value_is_refused() {
        expect_that!(
            err_of(quote! { Source { tags => { set: true } } }),
            eq("`set` is a flag: write it alone, with no `:` or value")
        );
    }

    #[gtest]
    fn set_given_twice_is_rejected() {
        expect_that!(
            err_of(quote! { Source { tags => { set, set } } }),
            eq("`set` is given twice")
        );
    }

    /// A field named `set` still nests: only a bare `set` is the flag.
    #[gtest]
    fn a_field_named_set_still_nests() {
        let body: FieldBody = syn::parse2(quote! { { set => { label: "Set" } } }).unwrap();
        expect_that!(body.set, none());
        expect_that!(body.nested.len(), eq(1));
    }

    #[gtest]
    fn set_asks_the_three_questions() {
        let spec = parse(quote! { Source { tags => { set } } }).unwrap();
        let tokens = spec.expand().to_string();
        expect_that!(
            tokens,
            contains_substring("! :: formoxus :: field_kind :: is_set")
        );
        expect_that!(
            tokens,
            contains_substring("field_kind :: is_list_of_set_items")
        );
        expect_that!(tokens, contains_substring("this one is already a set"));
        expect_that!(
            tokens,
            contains_substring("`set` applies only to list fields")
        );
        expect_that!(
            tokens,
            contains_substring("but not an `Option`, a list or a set")
        );
    }

    #[gtest]
    fn without_set_none_are_asked() {
        let spec = parse(quote! { Source { tags => { label: "Tags" } } }).unwrap();
        expect_that!(spec.expand().to_string(), not(contains_substring("is_set")));
    }

    /// In `legal_keys`, so a near miss is suggested like any other key.
    #[gtest]
    fn a_near_miss_of_set_suggests_it() {
        expect_that!(
            err_of(quote! { Source { tags => { sett } } }),
            contains_substring("Did you mean `set`?")
        );
    }

    // ── `sort_by` ────────────────────────────────────────────────────────

    /// `set_items_of` infers the item type from the set; the order goes to a
    /// method on its result, and a bare order is named as written.
    #[gtest]
    fn sort_by_becomes_a_builder_call() {
        let spec = parse(quote! { Source { tags => { sort_by: by_length } } }).unwrap();
        expect_that!(
            spec.expand().to_string(),
            contains_substring(
                ". with_sort_by (& :: formoxus :: path :: ModelPath :: < Source > :: __new (\"tags\") , :: formoxus :: field_kind :: set_items_of (| __m : & \
                 Source | & __m . tags) . sort_by (by_length , \"by_length\"))"
            )
        );
    }

    /// A pair is `(order, name)`, and the name is any expression, borrowed
    /// as `label:`'s is.
    #[gtest]
    fn sort_by_takes_an_order_and_a_name() {
        let spec =
            parse(quote! { Source { tags => { sort_by: (String::cmp, "byte order") } } }).unwrap();
        expect_that!(
            spec.expand().to_string(),
            contains_substring(". sort_by (String :: cmp , & \"byte order\"))")
        );
    }

    /// `project` keeps a path's last `?`, which would make the "set" the
    /// `Option`; the order's projection peels it.
    #[gtest]
    fn sort_by_on_an_optional_set_reaches_inside_the_option() {
        let spec = parse(quote! { Source { tags? => { sort_by: String::cmp } } }).unwrap();
        let tokens = spec.expand().to_string();
        let call = &tokens[tokens.find("set_items_of").expect("a sort_by call")..];
        expect_that!(
            call,
            contains_substring("& (* { let __p = & __m . tags ; :: formoxus :: field_kind :: some")
        );
    }

    /// Unnamed, the name is the order as written, without the spaces a
    /// token stream prints.
    #[gtest]
    fn an_unnamed_order_is_named_as_written() {
        for (order, written) in [
            (quote!(String::cmp), "String::cmp"),
            (quote!(sets::by_length), "sets::by_length"),
            (
                quote!(|a, b| a.len().cmp(&b.len())),
                "| a, b | a.len().cmp(&b.len())",
            ),
        ] {
            let order: Expr = syn::parse2(order).unwrap();
            expect_that!(written_order(&order), eq(written));
        }
    }

    #[gtest]
    fn sort_by_with_a_tuple_of_three_is_refused() {
        expect_that!(
            err_of(quote! { Source { tags => { sort_by: (String::cmp, "a", "b") } } }),
            eq("`sort_by` takes an order, or a pair `(order, name)`")
        );
    }

    /// `(order,)` is a tuple, not a parenthesized order.
    #[gtest]
    fn sort_by_with_a_tuple_of_one_is_refused() {
        expect_that!(
            err_of(quote! { Source { tags => { sort_by: (String::cmp,) } } }),
            eq("`sort_by` takes an order, or a pair `(order, name)`")
        );
    }

    #[gtest]
    fn sort_by_needs_an_order() {
        expect_that!(
            err_of(quote! { Source { tags => { sort_by } } }),
            contains_substring("expected `:`")
        );
    }

    #[gtest]
    fn sort_by_given_twice_is_rejected() {
        expect_that!(
            err_of(quote! { Source { tags => { sort_by: A::cmp, sort_by: B::cmp } } }),
            eq("`sort_by` is given twice")
        );
    }

    #[gtest]
    fn a_near_miss_of_sort_by_suggests_it() {
        expect_that!(
            err_of(quote! { Source { tags => { sortby: String::cmp } } }),
            contains_substring("Did you mean `sort_by`?")
        );
    }

    /// Whether the field is a set at all is `SetLike`'s question, at the
    /// builder call; the `const` check is for the one non-set `SetLike`
    /// lets through, a `Vec` without `set`.
    #[gtest]
    fn sort_by_asks_whether_the_field_is_a_list() {
        let spec = parse(quote! { Source { tags => { sort_by: String::cmp } } }).unwrap();
        let tokens = spec.expand().to_string();
        expect_that!(
            tokens,
            contains_substring("! :: formoxus :: field_kind :: is_list")
        );
        expect_that!(
            tokens,
            contains_substring("`sort_by` on a list needs `set` beside it")
        );
    }

    /// Beside `set`, whether the field is a list is `set`'s own question, so
    /// `sort_by` asks nothing more.
    #[gtest]
    fn sort_by_beside_set_leaves_the_question_to_set() {
        let spec = parse(quote! { Source { tags => { set, sort_by: String::cmp } } }).unwrap();
        let tokens = spec.expand().to_string();
        expect_that!(tokens, not(contains_substring("needs `set` beside it")));
        expect_that!(tokens, not(contains_substring("items_have_default_order")));
    }

    #[gtest]
    fn set_becomes_a_builder_call() {
        let spec = parse(quote! { Source { tags => { set } } }).unwrap();
        expect_that!(
            spec.expand().to_string(),
            contains_substring(
                ". treat_as_set (& :: formoxus :: path :: ModelPath :: < Source > :: __new (\"tags\"))"
            )
        );
    }

    /// `with_sort_by` on a `Vec` panics unless the list is already treated as
    /// a set, so the order of the two calls is load-bearing, whichever order
    /// the keys were written in.
    #[gtest]
    fn set_is_emitted_before_sort_by() {
        let spec = parse(quote! { Source { tags => { sort_by: String::cmp, set } } }).unwrap();
        expect_that!(
            spec.expand().to_string(),
            contains_substring(
                ". treat_as_set (& :: formoxus :: path :: ModelPath :: < Source > :: __new (\"tags\")) . with_sort_by (& :: formoxus :: path :: ModelPath :: < Source > :: __new (\"tags\")"
            )
        );
    }

    /// Every named field is asked, since `form!` cannot see which are sets.
    #[gtest]
    fn without_sort_by_a_field_is_asked_for_a_default_order() {
        let spec = parse(quote! { Source { tags => { label: "Tags" } } }).unwrap();
        expect_that!(
            spec.expand().to_string(),
            contains_substring(
                "items_have_default_order (:: formoxus :: field_kind :: shape_of (| __m : & Source \
                 | & __m . tags) , false)"
            )
        );
    }

    // ── `feedback` ───────────────────────────────────────────────────────

    /// Through the same builder as `sort_by`, after it and after `set`, so a
    /// `Vec`'s run-time check sees the mark.
    #[gtest]
    fn feedback_becomes_a_builder_call_after_set_and_sort_by() {
        let spec = parse(quote! {
            Source { tags => { feedback: |_| None, sort_by: String::cmp, set } }
        })
        .unwrap();
        expect_that!(
            spec.expand().to_string(),
            contains_substring(
                ". treat_as_set (& :: formoxus :: path :: ModelPath :: < Source > :: __new (\"tags\")) . with_sort_by (& :: formoxus :: path :: ModelPath :: < Source > :: __new (\"tags\") , :: formoxus :: field_kind :: \
                 set_items_of (| __m : & Source | & __m . tags) . sort_by (String :: cmp , \
                 \"String::cmp\")) . with_feedback (& :: formoxus :: path :: ModelPath :: < Source > :: __new (\"tags\") , :: formoxus :: field_kind :: \
                 set_items_of (| __m : & Source | & __m . tags) . feedback (| _ | None))"
            )
        );
    }

    #[gtest]
    fn feedback_needs_a_closure() {
        expect_that!(
            err_of(quote! { Source { tags => { feedback } } }),
            contains_substring("expected `:`")
        );
    }

    #[gtest]
    fn feedback_given_twice_is_rejected() {
        expect_that!(
            err_of(quote! { Source { tags => { feedback: |_| None, feedback: |_| None } } }),
            eq("`feedback` is given twice")
        );
    }

    #[gtest]
    fn a_near_miss_of_feedback_suggests_it() {
        expect_that!(
            err_of(quote! { Source { tags => { feedbak: |_| None } } }),
            contains_substring("Did you mean `feedback`?")
        );
    }

    /// As `sort_by`'s: a `Vec` without `set` is the one non-set `SetLike`
    /// lets through.
    #[gtest]
    fn feedback_asks_whether_the_field_is_a_list() {
        let tokens = parse(quote! { Source { tags => { feedback: |_| None } } })
            .unwrap()
            .expand()
            .to_string();
        expect_that!(
            tokens,
            contains_substring("`feedback` on a list needs `set` beside it")
        );
    }

    #[gtest]
    fn feedback_beside_set_leaves_the_question_to_set() {
        let tokens = parse(quote! { Source { tags => { set, feedback: |_| None } } })
            .unwrap()
            .expand()
            .to_string();
        expect_that!(tokens, not(contains_substring("`feedback` on a list")));
    }

    /// `set` makes a list a set, so its items are asked for a default order,
    /// a list of structs included, but only once `set`'s own checks pass: a
    /// list of lists is refused once, by `set`.
    #[gtest]
    fn with_set_and_no_sort_by_the_list_is_asked_as_a_set() {
        let tokens = parse(quote! { Source { tags => { set } } })
            .unwrap()
            .expand()
            .to_string();
        expect_that!(
            tokens,
            contains_substring(
                "! :: formoxus :: field_kind :: is_list_of_set_items (< FormoxusTypes as :: \
                 formoxus :: type_registry :: TypeKinds > :: KINDS , :: formoxus :: field_kind \
                 :: shape_of (| __m : & Source | & __m . tags)) || :: formoxus :: field_kind :: \
                 items_have_default_order"
            )
        );
        expect_that!(tokens, contains_substring("| & __m . tags) , true)"));
    }

    /// A form that declares no constraint expands exactly as it did before
    /// they existed.
    #[gtest]
    fn a_body_without_constraints_emits_no_call() {
        let spec = parse(quote! { Source { notes => { label: "Notes" } } }).unwrap();
        expect_that!(
            spec.expand().to_string(),
            not(contains_substring("with_attrs"))
        );
    }

    /// `pattern` is a `LitStr`, not an `Expr`, because the macro has to read
    /// the string to check it compiles as a regex. A const would parse as an
    /// expression and defeat that, so it is rejected here instead.
    #[gtest]
    fn a_pattern_must_be_a_literal() {
        expect_that!(
            err_of(quote! { Source { zip => { pattern: ZIP_RE } } }),
            contains_substring("expected string literal")
        );
    }

    // ── The widget must pass each attribute through ──────────────────────

    /// One assert per pass-through attribute, asking the widget's own type,
    /// with a message naming both as the dev wrote them.
    #[gtest]
    fn a_pass_through_attribute_is_checked_against_the_widgets_extends() {
        let tokens = parse(quote! { Source { notes => { widget: textarea, rows: 5 } } })
            .unwrap()
            .expand()
            .to_string();
        expect_that!(
            tokens,
            contains_substring(
                "< :: formoxus :: widgets :: Textarea as :: formoxus :: widgets :: Widget > \
                 :: EXTENDS . contains (:: formoxus :: attrs :: Attr :: Rows)"
            )
        );
        expect_that!(
            tokens,
            contains_substring("\"`rows` is not an attribute `textarea` passes through\"")
        );
    }

    #[gtest]
    fn a_path_widget_is_asked_by_its_path_and_named_by_its_last_segment() {
        let tokens = parse(quote! { Source { notes => { widget: ui::Markdown, rows: 5 } } })
            .unwrap()
            .expand()
            .to_string();
        expect_that!(
            tokens,
            contains_substring("< ui :: Markdown as :: formoxus :: widgets :: Widget > :: EXTENDS")
        );
        expect_that!(
            tokens,
            contains_substring("`rows` is not an attribute `Markdown` passes through")
        );
    }

    /// Validated keys are the field's settings and never reach the widget, and
    /// a quoted key is not in the table.
    #[gtest]
    fn settings_and_quoted_keys_are_not_asked() {
        let tokens = parse(quote! {
            Source { notes => { widget: textarea, max_length: 500, "data-x": "y" } }
        })
        .unwrap()
        .expand()
        .to_string();
        expect_that!(tokens, not(contains_substring("EXTENDS")));
    }

    /// With no `widget:`, the widget is chosen at run time, so there is no type
    /// to ask.
    #[gtest]
    fn no_widget_means_no_extends_check() {
        let tokens = parse(quote! { Source { notes => { rows: 5 } } })
            .unwrap()
            .expand()
            .to_string();
        expect_that!(tokens, not(contains_substring("EXTENDS")));
    }

    // ── A pattern must compile ───────────────────────────────────────────

    #[gtest]
    fn a_pattern_that_does_not_compile_is_rejected() {
        let msg = err_of(quote! { Source { zip => { pattern: "(\\d{5}" } } });
        expect_that!(
            msg,
            contains_substring("`pattern` is not a valid regular expression")
        );
        // `regress`'s own reason is passed through.
        expect_that!(msg, contains_substring("Unbalanced parenthesis"));
    }

    #[gtest]
    fn a_pattern_that_compiles_is_accepted() {
        expect_that!(
            parse(quote! { Source { zip => { pattern: "\\d{5}(-\\d{4})?" } } }).is_ok(),
            eq(true)
        );
    }

    /// `a)|(b` compiles once wrapped as `^(?:a)|(b)$`, and so would pass
    /// `Field::check`, but not alone. HTML compiles the bare pattern first
    /// and drops the constraint if that fails, so accepting it would leave the
    /// browser checking nothing while the server checks something.
    #[gtest]
    fn a_pattern_must_compile_before_it_is_wrapped() {
        expect_that!(
            err_of(quote! { Source { code => { pattern: "a)|(b" } } }),
            contains_substring("`pattern` is not a valid regular expression")
        );
    }

    /// Legal with no flags, illegal under `v`, which is the flag HTML compiles
    /// a `pattern` with — an unescaped `-` is a class-set syntax character.
    #[gtest]
    fn a_pattern_is_checked_with_the_v_flag() {
        expect_that!(
            err_of(quote! { Source { code => { pattern: "[a-z-]" } } }),
            contains_substring("Invalid class set character")
        );
    }

    /// Checked even when `pattern` is not the last key, so the check sits after
    /// the key loop rather than inside the `pattern` arm.
    #[gtest]
    fn a_bad_pattern_is_caught_among_other_keys() {
        expect_that!(
            err_of(quote! { Source { zip => { pattern: "[", max_length: 10 } } }),
            contains_substring("`pattern` is not a valid regular expression")
        );
    }

    // ── A step is a number or "any" ──────────────────────────────────────

    #[gtest]
    fn a_step_of_any_becomes_step_any() {
        let tokens = parse(quote! { Source { weight => { step: "any" } } })
            .unwrap()
            .expand()
            .to_string();
        expect_that!(tokens, contains_substring("Step :: Any"));
    }

    /// A number goes through `Bound`'s `From` impls, like a bound, so a named
    /// const works as well as a literal.
    #[gtest]
    fn a_numeric_step_becomes_step_by() {
        let tokens = parse(quote! { Source { weight => { step: STEP } } })
            .unwrap()
            .expand()
            .to_string();
        expect_that!(tokens, contains_substring("Step :: By ((STEP) . into ())"));
    }

    /// Refused at the literal, rather than left to `Bound`'s "`&str` does not
    /// convert", which would not say what a `step` takes.
    #[gtest]
    fn a_step_string_other_than_any_is_refused() {
        expect_that!(
            err_of(quote! { Source { weight => { step: "0.5" } } }),
            contains_substring("`step` takes a number or `\"any\"`")
        );
    }

    // ── `field:` ─────────────────────────────────────────────────────────

    #[gtest]
    fn a_field_is_a_struct_expression_or_a_unit_struct() {
        expect_that!(
            parse(quote! { Lesson { snippet => { field: ProgramSnippetField { max_lines } } } }),
            ok(anything())
        );
        expect_that!(
            parse(quote! { Highlight { span => { field: fields::SpanField } } }),
            ok(anything())
        );
    }

    #[gtest]
    fn a_field_written_as_a_call_is_refused() {
        expect_that!(
            err_of(quote! { Lesson { snippet => { field: SnippetField::new(10) } } }),
            contains_substring("`field:` takes the field as a struct expression")
        );
    }

    #[gtest]
    fn a_field_given_twice_is_refused() {
        expect_that!(
            err_of(quote! { Lesson { snippet => { field: A, field: B } } }),
            eq("`field` is given twice")
        );
    }

    /// `field:` builds the leaf through `named_field`, from the path through
    /// its last `?`, and nothing through `field_for`.
    #[gtest]
    fn a_field_expands_to_named_field() {
        let tokens = parse(quote! { Highlights { maybe? => { field: SpanField } } })
            .unwrap()
            .expand()
            .to_string();
        expect_that!(tokens, contains_substring("field_kind :: named_field"));
        expect_that!(tokens, not(contains_substring("field_kind :: field_for")));
    }

    #[gtest]
    fn a_field_refuses_choices_beside_it() {
        expect_that!(
            err_of(quote! { Order { size => { field: SizeField, choices: SIZES } } }),
            contains_substring("`choices` cannot be combined with `field:`")
        );
    }

    #[gtest]
    fn a_field_refuses_a_setting_of_the_default_field() {
        for setting in [quote!(min: 1), quote!(max_length: 5), quote!(pattern: "x")] {
            expect_that!(
                err_of(quote! { Venue { city => { field: CityField, #setting } } }),
                contains_substring("cannot be combined with `field:`: formoxus checks it")
            );
        }
    }

    #[gtest]
    fn a_field_refuses_no_trim() {
        expect_that!(
            err_of(quote! { Lesson { snippet => { field: SnippetField, no_trim } } }),
            contains_substring("`no_trim` cannot be combined with `field:`")
        );
    }

    /// The path is one leaf, so a list's, a set's or a file's keys have
    /// nothing to apply to.
    #[gtest]
    fn a_field_refuses_the_keys_of_a_list_a_set_or_a_file() {
        for (key, entry) in [
            ("set", quote!(set)),
            ("sort_by", quote!(sort_by: Tag::cmp)),
            ("adder", quote!(adder: SearchToAdd)),
            ("item", quote!(item: TagChip)),
            ("feedback", quote!(feedback: |_| None)),
            ("min_items", quote!(min_items: 1)),
            ("max_items", quote!(max_items: 3)),
            ("max_size", quote!(max_size: 1000)),
            ("accept", quote!(accept: ".pdf")),
        ] {
            expect_that!(
                err_of(quote! { Post { tags => { field: TagsField, #entry } } }),
                contains_substring(format!(
                    "`{key}` cannot be combined with `field:`, which makes this path one leaf"
                ))
            );
        }
    }

    #[gtest]
    fn a_field_refuses_a_set_widget() {
        expect_that!(
            err_of(quote! { Post { tags => { field: TagsField, widget: checkbox_multiple } } }),
            contains_substring("`checkbox_multiple` renders a whole set")
        );
    }

    #[gtest]
    fn a_field_refuses_a_range() {
        expect_that!(
            err_of(quote! { Venue { capacity => { field: CapacityField, widget: range } } }),
            contains_substring("`range` cannot be combined with `field:`")
        );
    }

    #[gtest]
    fn a_field_refuses_a_path_inside_its_body() {
        expect_that!(
            err_of(quote! { Highlight { span => { field: SpanField, start => { label: "S" } } } }),
            contains_substring("its body cannot hold a path below it")
        );
    }

    /// What it leaves alone: a label, a hint, a check of the dev's own, a
    /// widget, and an attribute that only renders.
    #[gtest]
    fn a_field_takes_what_only_describes_or_renders_it() {
        expect_that!(
            parse(quote! {
                Lesson {
                    snippet => {
                        field: SnippetField,
                        label: "Code",
                        help_text: "Python",
                        validator: no_rust_please,
                        widget: textarea,
                        placeholder: "print()",
                    }
                }
            }),
            ok(anything())
        );
    }
}
